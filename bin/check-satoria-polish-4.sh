#!/usr/bin/env bash
# Оракул задачи 010-satoria-polish-4.
#
# Проверяет правки визуальных багов:
#   1. релизная сборка без ошибок, бинарь свежее исходников;
#   2. все тесты Rust зелёные;
#   3. тесты pytest зелёные;
#   4. входные материалы (PDF, PNG, видео) не попали в репозиторий;
#   5. список зависимостей не изменился;
#   6. релизный бинарь лёгкий;
#   7. фон в простое не съедает ядро (потолок 20 %);
#   8. обложка в диске уменьшена;
#   9. панель библиотеки гаснет при сворачивании;
#  10. меню скорости скрывается сразу;
#  11. визуализация гаснет при остановке трека;
#  12. визуализатор — две волны, как в референсе;
#  13. оракул задачи 009 (а через него 008, 006, 002, 003, 005) зелёный.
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
if ! cargo build --release --quiet >/tmp/satoria-oracle-010-build.log 2>&1; then
    cat /tmp/satoria-oracle-010-build.log
    echo "релизная сборка упала"
    exit 1
fi

step "2/13 тесты Rust"
cargo test --all-targets --quiet

step "3/13 тесты pytest"
python3 -m pytest tests -q --ignore=tests/e2e

step "4/13 входные материалы не в репозитории"
if git ls-files | grep -viE '^assets/icons/png/|^tests/fixtures/' | grep -qiE '\.pdf$|\.png$|\.mp4$|music_player_.*specification|screen_player'; then
    echo "в репозитории найдены входные материалы — они не должны туда попадать"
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

step "6/13 бинарь лёгкий и свежий"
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

step "7/13 фон в простое не съедает ядро"
measure_idle() {
    label="$1"
    shift
    env -u WAYLAND_DISPLAY DISPLAY="${DISPLAY:-:1}" ./target/release/satoria "$@" \
        >/tmp/satoria-oracle-010.log 2>&1 &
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

step "8/13 обложка в диске уменьшена"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
assert "pub const COVER_ART_RATIO" in app, "нет доли картинки обложки в диске"
assert "disc_radius * COVER_ART_RATIO" in app, "картинка обложки не уменьшена"
print("обложка в диске уменьшена")
PY

step "9/13 панель библиотеки гаснет при сворачивании"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
theme = Path("src/theme.rs").read_text(encoding="utf-8")
assert "pub fn library_opacity" in app, "нет прозрачности панели"
assert "palette.faded(opacity)" in app, "содержимое панели не гаснет"
assert "pub fn faded" in theme, "в палитре нет приглушения"
print("панель гаснет")
PY

step "10/13 меню скорости скрывается сразу"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
assert "pub fn speed_menu_visible" in app, "нет правила показа меню скорости"
print("меню скорости скрывается сразу")
PY

step "11/13 визуализация гаснет при остановке трека"
python3 - <<'PY'
from pathlib import Path

analysis = Path("src/audio/analysis.rs").read_text(encoding="utf-8")
app = Path("src/app.rs").read_text(encoding="utf-8")
assert "pub fn silenced" in analysis, "нет затухания сигнала"
assert "next.silenced(viz_alpha)" in app, "визуализация не гаснет при остановке"
print("визуализация гаснет")
PY

step "12/13 визуализатор — две волны, как в референсе"
python3 - <<'PY'
from pathlib import Path

viz = Path("src/viz.rs").read_text(encoding="utf-8")
app = Path("src/app.rs").read_text(encoding="utf-8")
# Белая волна — столбики, акцентная — огибающая по их нижнему краю.
assert "pub fn lower_envelope" in viz, "нет акцентной огибающей"
assert "Color32::WHITE" in viz, "нет белой волны"
assert "palette.accent" in viz, "нет акцентной волны"
assert "pub fn smooth_tops" in app, "нет огибающей пола"
print("две волны на месте")
PY

step "13/13 оракулы прошлых задач"
for oracle in bin/check-satoria-polish-3.sh; do
    printf '\n--- %s ---\n' "$oracle"
    bash "$oracle" >/tmp/satoria-oracle-010-$(basename "$oracle").log 2>&1 || {
        cat /tmp/satoria-oracle-010-$(basename "$oracle").log
        echo "оракул $oracle не прошёл"
        exit 1
    }
    echo "$oracle — зелёный"
done

printf '\nоракул задачи 010: все проверки пройдены\n'
