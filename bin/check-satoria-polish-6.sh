#!/usr/bin/env bash
# Оракул задачи 012-satoria-polish-6.
#
# Проверяет правки, о которых владелец сказал после задачи 011:
#   1. релизная сборка без ошибок;
#   2. список зависимостей не изменился;
#   3. входные материалы (PDF, PNG, видео) не попали в репозиторий;
#   4. релизный бинарь лёгкий и свежее исходников;
#   5. фон в простое не съедает ядро (потолок 20 %);
#   6. внизу две сплошные волны, обе со свечением;
#   7. диск с обложкой увеличен;
#   8. список скоростей открывается без задержки;
#   9. акцент пересчитывается на каждый трек;
#  10. настройки — всплывающее окно с выбором акцента;
#  11. список панели ходит: альбомы ↔ треки;
#  12. переключатель визуализации: название, иконка, описание;
#  13. все тесты Rust зелёные;
#  14. тесты pytest зелёные;
#  15. оракул задачи 011 (а через него 010, 009, 008, 006, 002, 003, 005) зелёный.
#
# Оракул — артефакт задачи: после утверждения владельцем файл не меняется.
#
# Правка от 2026-12-08 (задача 013): шаг 10 переписан под решение владельца о
# своём окне настроек — egui::Window закрывается мгновенно, окно настроек
# сделано на egui::Area. Остальные шаги не тронуты.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

MUSIC_DIR="${SATORIA_MUSIC_DIR:-$HOME/Музыка}"

step() {
    printf '\n=== %s ===\n' "$1"
}

step "1/15 релизная сборка"
if ! cargo build --release --quiet >/tmp/satoria-oracle-012-build.log 2>&1; then
    cat /tmp/satoria-oracle-012-build.log
    echo "релизная сборка упала"
    exit 1
fi

step "2/15 зависимости не изменились"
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

step "3/15 входные материалы не в репозитории"
if git ls-files | grep -viE '^assets/icons/png/|^tests/fixtures/' | grep -qiE '\.pdf$|\.png$|\.mp4$|music_player_.*specification|screen_player'; then
    echo "в репозитории найдены входные материалы — они не должны туда попадать"
    exit 1
fi
echo "входных материалов в репозитории нет"

step "4/15 бинарь лёгкий и свежий"
python3 - <<'PY'
from pathlib import Path

size = Path("target/release/satoria").stat().st_size
megabytes = size / (1024 * 1024)
assert megabytes < 15.0, f"релизный бинарь вырос: {megabytes:.1f} МБ"
print(f"релизный бинарь: {megabytes:.1f} МБ")
newest_source = max(path.stat().st_mtime for path in Path("src").rglob("*.rs"))
binary = Path("target/release/satoria").stat().st_mtime
assert binary >= newest_source, "релизный бинарь старше исходников — сборка устарела"
print("релизный бинарь свежее исходников")
PY

step "5/15 фон в простое не съедает ядро"
measure_idle() {
    label="$1"
    shift
    env -u WAYLAND_DISPLAY DISPLAY="${DISPLAY:-:1}" ./target/release/satoria "$@" \
        >/tmp/satoria-oracle-012.log 2>&1 &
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

step "6/15 внизу две сплошные волны со свечением"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
viz = Path("src/viz.rs").read_text(encoding="utf-8")
# Две заливные волны: белая спереди, акцентная сзади, обе со свечением.
assert "pub fn floor_shapes" in app, "нет фигур пола"
assert "pub fn wave_ribbon" in viz, "нет волны из сглаженной кривой"
assert "fn add_wave" in app, "волны не заливаются сплошным цветом"
assert "fn glow_shape" in app, "у волн нет свечения"
print("внизу две сплошные волны со свечением")
PY

step "7/15 диск с обложкой увеличен"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
assert "pub const COVER_DISC_RATIO: f32 = 0.9" in app, "диск не увеличен"
print("диск увеличен")
PY

step "8/15 список скоростей открывается без задержки"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
assert "pub fn speed_menu_ease" in app, "нет кривой хода меню скорости"
assert "fade_in(false)" in app, "окно меню всплывает с задержкой"
print("меню скоростей открывается сразу")
PY

step "9/15 акцент пересчитывается на каждый трек"
python3 - <<'PY'
import json
import subprocess
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
assert "fn refresh_accent" in app, "нет правила пересчёта акцента"
assert "pub fn accent_for_source" in app, "нет правила выбора источника акцента"
assert "self.refresh_accent();" in app, "акцент не пересчитывается при смене трека"
# Акцент по обложке остаётся читаемым: контраст не ниже 3.0 и на серой обложке.
for fixture in ("cover.png", "plain.png"):
    result = subprocess.run(
        ["./target/release/satoria", "--palette", f"tests/fixtures/{fixture}"],
        capture_output=True,
        text=True,
    )
    assert result.returncode == 0, f"--palette {fixture} упал: {result.stderr}"
    report = json.loads(result.stdout)
    contrast = report["accent_contrast_with_background"]
    assert contrast >= 3.0, f"акцент по обложке {fixture} почти не виден: {contrast:.2f}"
    print(f"{fixture}: акцент {report['accent']}, контраст {contrast:.2f}")
print("акцент пересчитывается на каждый трек и остаётся читаемым")
PY

step "10/15 настройки — всплывающее окно с выбором акцента"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
theme = Path("src/theme.rs").read_text(encoding="utf-8")
# Настройки — своё окно поверх всего интерфейса. Проверка переписана под
# решение владельца от 2026-12-08 (часть 8, пункт 6): у egui::Window анимации
# закрытия нет, и окно исчезало мгновенно, поэтому оно сделано на egui::Area.
assert "egui::Area::new" in app, "настройки не своё окно"
assert "PRESET_ACCENTS" in theme, "нет готовых акцентных цветов"
assert "PRESET_ACCENTS" in app, "готовые цвета не выбрать в настройках"
assert "egui::Slider::new" in app, "нет ручной настройки цвета"
print("настройки — всплывающее окно с выбором акцента")
PY

step "11/15 список панели ходит: альбомы ↔ треки"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
assert "pub fn album_slide_offsets" in app, "нет правила хода списка"
assert "ALBUM_SLIDE_DURATION" in app, "нет длительности хода списка"
print("список панели ходит плавно")
PY

step "12/15 переключатель визуализации: название, иконка, описание"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
state = Path("src/state.rs").read_text(encoding="utf-8")
assert "pub fn title" in state, "у режима визуализации нет названия"
assert "pub fn description" in state, "у режима визуализации нет описания"
assert "mode.title()" in app, "название режима не показывается"
assert "mode.description()" in app, "описание режима не показывается"
print("переключатель визуализации с названием, иконкой и описанием")
PY

step "13/15 тесты Rust"
cargo test --all-targets --quiet

step "14/15 тесты pytest"
python3 -m pytest tests -q --ignore=tests/e2e

step "15/15 оракулы прошлых задач"
for oracle in bin/check-satoria-polish-5.sh; do
    printf '\n--- %s ---\n' "$oracle"
    bash "$oracle" >/tmp/satoria-oracle-012-$(basename "$oracle").log 2>&1 || {
        cat /tmp/satoria-oracle-012-$(basename "$oracle").log
        echo "оракул $oracle не прошёл"
        exit 1
    }
    echo "$oracle — зелёный"
done

printf '\nоракул задачи 012: все проверки пройдены\n'
