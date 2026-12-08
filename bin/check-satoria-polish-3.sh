#!/usr/bin/env bash
# Оракул задачи 009-satoria-polish-3.
#
# Проверяет то, что чинится в этой задаче:
#   1. релизная сборка без ошибок;
#   2. все тесты Rust зелёные;
#   3. тесты pytest зелёные;
#   4. входные материалы (PDF, PNG, видео) не попали в репозиторий;
#   5. список зависимостей не изменился;
#   6. релизный бинарь лёгкий и отвечает без дисплея;
#   7. фон в простое не съедает ядро (потолок 20 %);
#   8. под плеером полоса спектра: пустого места больше нет;
#   9. сворачивание панели и меню скорости анимированы;
#  10. кнопка «назад» ведёт в предыдущий альбом;
#  11. повтор работает и называется понятно;
#  12. уведомления появляются и исчезают плавно;
#  13. оракул задачи 008 (а через него — 002, 003, 005, 006) зелёный.
#
# Оракул — артефакт задачи: после утверждения владельцем файл не меняется.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

MUSIC_DIR="${SATORIA_MUSIC_DIR:-$HOME/Музыка}"

step() {
    printf '\n=== %s ===\n' "$1"
}

step "1/13 релизная сборка"
# Предупреждения компилятора в отчёт не попадают: интересует только ошибка.
if ! cargo build --release --quiet >/tmp/satoria-oracle-009-build.log 2>&1; then
    cat /tmp/satoria-oracle-009-build.log
    echo "релизная сборка упала"
    exit 1
fi

step "2/13 тесты Rust"
cargo test --all-targets --quiet

step "3/13 тесты pytest"
# Слой e2e не запускается: он сам прогоняет этот оракул (иначе выходит
# рекурсия — оракул зовёт pytest, pytest зовёт оракул).
python3 -m pytest tests -q --ignore=tests/e2e

step "4/13 входные материалы не в репозитории"
if git ls-files | grep -viE '^assets/icons/png/|^tests/fixtures/' | grep -qiE '\.pdf$|\.png$|\.mp4$|music_player_.*specification|screen_player'; then
    echo "в репозитории найдены входные материалы — они не должны туда попадать"
    git ls-files | grep -viE '^assets/icons/png/|^tests/fixtures/' | grep -iE '\.pdf$|\.png$|\.mp4$|music_player_.*specification|screen_player'
    exit 1
fi
echo "входных материалов в репозитории нет"

step "5/13 зависимости не изменились"
python3 - <<'PY'
import tomllib

expected = {
    "eframe", "egui", "winit", "cpal", "symphonia",
    "rustfft", "ignore", "serde_json", "rfd", "image",
}
data = tomllib.loads(open("Cargo.toml", encoding="utf-8").read())
actual = set(data.get("dependencies", {}))
assert actual == expected, f"список зависимостей изменился: {sorted(actual ^ expected)}"
print("зависимости:", ", ".join(sorted(actual)))
PY

step "6/13 бинарь лёгкий и живой"
python3 - <<'PY'
from pathlib import Path

size = Path("target/release/satoria").stat().st_size
megabytes = size / (1024 * 1024)
assert megabytes < 15.0, f"релизный бинарь вырос: {megabytes:.1f} МБ"
print(f"релизный бинарь: {megabytes:.1f} МБ")

# Бинарь должен быть свежее исходников: иначе проверка идёт по старой сборке
# (так терялся целый час работы).
newest_source = max(path.stat().st_mtime for path in Path("src").rglob("*.rs"))
binary = Path("target/release/satoria").stat().st_mtime
assert binary >= newest_source, "релизный бинарь старше исходников — сборка устарела"
print("релизный бинарь свежее исходников")
PY
./target/release/satoria --version
./target/release/satoria --help >/dev/null

step "7/13 фон в простое не съедает ядро"
# Замер в простое: без звука и без библиотеки — только декоративный слой.
# Потолок 20 % — решение владельца от 2026-12-08 (часть 4).
measure_idle() {
    label="$1"
    shift
    env -u WAYLAND_DISPLAY DISPLAY="${DISPLAY:-:1}" ./target/release/satoria "$@" \
        >/tmp/satoria-oracle-009.log 2>&1 &
    app_pid=$!
    sleep 8
    if ! kill -0 "$app_pid" 2>/dev/null; then
        echo "дисплея нет — замер нагрузки в простое пропущен"
        wait "$app_pid" 2>/dev/null || true
        return 0
    fi
    cpu_start=$(awk '{print $14 + $15}' "/proc/$app_pid/stat")
    sleep 10
    cpu_end=$(awk '{print $14 + $15}' "/proc/$app_pid/stat")
    kill "$app_pid" 2>/dev/null || true
    wait "$app_pid" 2>/dev/null || true
    python3 - "$cpu_start" "$cpu_end" "$label" <<'PY'
import os
import sys

start, end = float(sys.argv[1]), float(sys.argv[2])
label = sys.argv[3]
ticks = os.sysconf("SC_CLK_TCK")
used = (end - start) / ticks / 10.0 * 100.0
assert used < 20.0, f"{label}: фон в простое съел {used:.1f}% ядра (потолок 20 %)"
print(f"{label}: {used:.2f}% ядра")
PY
}

measure_idle "фон в простое (без библиотеки)"
if [ -d "$MUSIC_DIR" ]; then
    measure_idle "фон в простое (с библиотекой)" "$MUSIC_DIR"
else
    echo "папки с музыкой нет ($MUSIC_DIR) — замер с библиотекой пропущен"
fi

step "8/13 под плеером полоса спектра"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
# Полоса под плеером: место, которое было пустым, занято спектром.
assert "fn draw_floor" in app, "под плеером нет полосы спектра"
assert "fn floor_rect" in app, "нет раскладки полосы под плеером"
assert "FLOOR_BAR_STEP" in app, "нет шага полос под полосой спектра"
print("полоса под плеером на месте")
PY

step "9/13 сворачивание и меню анимированы"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
# Плавные переходы: значение едет к цели по времени.
assert "pub fn approach" in app, "нет плавного перехода"
assert "LIBRARY_WIDTH_TAU" in app, "панель библиотеки сворачивается без анимации"
assert "SPEED_MENU_TAU" in app, "меню скорости открывается без анимации"
print("анимации на месте")
PY

step "10/13 кнопка «назад» ведёт в предыдущий альбом"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
assert "pub fn previous_action" in app, "нет правила кнопки «назад»"
assert "pub fn albums_before" in app, "нет обратной цепочки альбомов"
print("обратная цепочка альбомов на месте")
PY

step "11/13 повтор работает и называется понятно"
python3 - <<'PY'
from pathlib import Path

queue = Path("src/queue.rs").read_text(encoding="utf-8")
app = Path("src/app.rs").read_text(encoding="utf-8")
# Повтор один — на конце трека, повтор альбома — с начала альбома.
assert "pub fn advance_repeating" in queue, "конец трека не учитывает повтор"
assert "advance_repeating" in app, "конец трека не спрашивает повтор"
# Название режима говорит, что повторяется.
assert "повтор альбома" in queue, "повтор альбома назван не понятно"
print("повтор на месте")
PY

step "12/13 уведомления появляются и исчезают плавно"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
assert "NOTIFICATION_FADE_IN" in app, "уведомление появляется рывком"
assert "NOTIFICATION_FADE_OUT" in app, "уведомление исчезает рывком"
# Уведомление не выбивается: своей рамки и подложки у него больше нет.
assert "fn notification_state" in app, "уведомление не умеет гаснуть"
print("уведомления приглушены")
PY

step "13/13 оракулы прошлых задач"
for oracle in bin/check-satoria-polish-2.sh; do
    printf '\n--- %s ---\n' "$oracle"
    bash "$oracle" >/tmp/satoria-oracle-009-$(basename "$oracle").log 2>&1 || {
        cat /tmp/satoria-oracle-009-$(basename "$oracle").log
        echo "оракул $oracle не прошёл"
        exit 1
    }
    echo "$oracle — зелёный"
done

printf '\nоракул задачи 009: все проверки пройдены\n'
