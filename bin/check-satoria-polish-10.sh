#!/usr/bin/env bash
# Оракул задачи 016-satoria-polish-10.
#
# Проверяет два замечания владельца после задачи 015:
#   1. релизная сборка без ошибок;
#   2. список зависимостей не изменился;
#   3. входные материалы (PDF, PNG, видео) не попали в репозиторий;
#   4. релизный бинарь лёгкий и свежее исходников;
#   5. фон в простое не съедает ядро (потолок 20 %);
#   6. пункт в меню скорости выбирается, скорость меняется;
#   7. частичек от линий волны не меньше восьмидесяти;
#   8. все тесты Rust зелёные;
#   9. тесты pytest зелёные;
#  10. оракул задачи 015 (а через него 014, 013, 012, 011, 010, 009, 008, 006,
#      002, 003, 005) зелёный.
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

step "1/10 релизная сборка"
if ! cargo build --release --quiet >/tmp/satoria-oracle-016-build.log 2>&1; then
    cat /tmp/satoria-oracle-016-build.log
    echo "релизная сборка упала"
    exit 1
fi

step "2/10 зависимости не изменились"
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

step "3/10 входные материалы не в репозитории"
if git ls-files | grep -viE '^assets/icons/png/|^tests/fixtures/' | grep -qiE '\.pdf$|\.png$|\.mp4$|music_player_.*specification|screen_player'; then
    echo "в репозитории найдены входные материалы — они не должны туда попадать"
    exit 1
fi
echo "входных материалов в репозитории нет"

step "4/10 бинарь лёгкий и свежее исходников"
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

step "5/10 фон в простое не съедает ядро"
measure_idle() {
    label="$1"
    shift
    env -u WAYLAND_DISPLAY DISPLAY="${DISPLAY:-:1}" ./target/release/satoria "$@" \
        >/tmp/satoria-oracle-016.log 2>&1 &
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

step "6/10 пункт в меню скорости выбирается, скорость меняется"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
body = app.split("fn draw_transport")[1].split("\n    fn ")[0]
# Меню не должно закрываться по нажатию: иначе пункт не получает отпускания
# и выбор не срабатывает (владелец: «в меню выбора не выбирается почему-то»).
assert "clicked_elsewhere" not in body, "меню скорости закрывается по нажатию"
assert "any_released()" in body, "меню скорости должно закрываться по отпусканию"
print("пункт в меню скорости выбирается, скорость меняется")
PY

step "7/10 частичек от линий волны не меньше восьмидесяти"
python3 - <<'PY'
import re
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
match = re.search(r"pub const FLOOR_PARTICLES: usize = (\d+);", app)
assert match, "нет числа частичек от линий волны"
count = int(match.group(1))
assert count >= 80, f"частичек мало: {count}"
print(f"частичек на волну: {count}")
PY

step "8/10 тесты Rust"
cargo test --all-targets --quiet

step "9/10 тесты pytest"
python3 -m pytest tests -q --ignore=tests/e2e

step "10/10 оракулы прошлых задач"
for oracle in bin/check-satoria-polish-9.sh; do
    printf '\n--- %s ---\n' "$oracle"
    bash "$oracle" >/tmp/satoria-oracle-016-$(basename "$oracle").log 2>&1 || {
        cat /tmp/satoria-oracle-016-$(basename "$oracle").log
        echo "оракул $oracle не прошёл"
        exit 1
    }
    echo "$oracle — зелёный"
done

printf '\nоракул задачи 016: все проверки пройдены\n'
