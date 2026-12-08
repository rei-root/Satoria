#!/usr/bin/env bash
# Оракул задачи 006-satoria-polish.
#
# Проверяет всё, что можно проверить без дисплея:
#   1. релизная сборка без ошибок;
#   2. все тесты Rust зелёные;
#   3. тесты pytest зелёные;
#   4. входные материалы (PDF спецификации) не попали в репозиторий;
#   5. список зависимостей не изменился;
#   6. релизный бинарь лёгкий и отвечает без дисплея;
#   7. фон в простое не съедает ядро (если есть дисплей);
#   8. оракулы задач 002, 003 и 005 ещё зелёные.
#
# Оракул — артефакт задачи: после утверждения владельцем файл не меняется.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

step() {
    printf '\n=== %s ===\n' "$1"
}

step "1/8 релизная сборка"
cargo build --release --quiet

step "2/8 тесты Rust"
cargo test --all-targets --quiet

step "3/8 тесты pytest"
# Слой e2e не запускается: он сам прогоняет этот оракул (иначе выходит
# рекурсия — оракул зовёт pytest, pytest зовёт оракул).
python3 -m pytest tests -q --ignore=tests/e2e

step "4/8 входные материалы не в репозитории"
if git ls-files | grep -qiE '\.pdf$|music_player_.*specification|screen_player'; then
    echo "в репозитории найдены входные материалы — они не должны туда попадать"
    git ls-files | grep -iE '\.pdf$|music_player_.*specification|screen_player'
    exit 1
fi
echo "входных материалов в репозитории нет"

step "5/8 зависимости не изменились"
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

step "6/8 бинарь лёгкий и живой"
python3 - <<'PY'
from pathlib import Path

size = Path("target/release/satoria").stat().st_size
megabytes = size / (1024 * 1024)
assert megabytes < 15.0, f"релизный бинарь вырос: {megabytes:.1f} МБ"
print(f"релизный бинарь: {megabytes:.1f} МБ")
PY
./target/release/satoria --version
./target/release/satoria --help >/dev/null

step "7/8 фон в простое не съедает ядро"
# Замер в простое: без звука и без библиотеки — только декоративный слой.
# Потолок нагрузки — 20 %: владелец 2026-12-08 (часть 4) разрешил поднять
# прежние 2,5 % ради плавности и чёткости анимации. Запись решения —
# docs/ba/interviews/008-satoria-polish-2-amendment.yaml, исследование
# SRC-008-13 в tasks/008-satoria-polish-2/research.yaml.
env -u WAYLAND_DISPLAY DISPLAY="${DISPLAY:-:1}" ./target/release/satoria \
    >/tmp/satoria-oracle.log 2>&1 &
APP_PID=$!
sleep 8
if ! kill -0 "$APP_PID" 2>/dev/null; then
    echo "дисплея нет — замер нагрузки в простое пропущен"
    wait "$APP_PID" 2>/dev/null || true
else
    CPU_START=$(awk '{print $14 + $15}' "/proc/$APP_PID/stat")
    sleep 10
    CPU_END=$(awk '{print $14 + $15}' "/proc/$APP_PID/stat")
    kill "$APP_PID" 2>/dev/null || true
    wait "$APP_PID" 2>/dev/null || true
    python3 - "$CPU_START" "$CPU_END" <<'PY'
import os
import sys

start, end = float(sys.argv[1]), float(sys.argv[2])
ticks = os.sysconf("SC_CLK_TCK")
used = (end - start) / ticks / 10.0 * 100.0
assert used < 20.0, f"фон в простое съел {used:.1f}% ядра (потолок 20 %)"
print(f"фон в простое: {used:.2f}% ядра")
PY
fi

step "8/8 оракулы прошлых задач"
for oracle in bin/check-visual-core.sh bin/check-library.sh bin/check-satoria-defects.sh; do
    printf '\n--- %s ---\n' "$oracle"
    bash "$oracle" >/tmp/satoria-oracle-$(basename "$oracle").log 2>&1 || {
        cat /tmp/satoria-oracle-$(basename "$oracle").log
        echo "оракул $oracle не прошёл"
        exit 1
    }
    echo "$oracle — зелёный"
done

printf '\nоракул задачи 006: все проверки пройдены\n'
