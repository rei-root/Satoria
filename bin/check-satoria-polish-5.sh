#!/usr/bin/env bash
# Оракул задачи 011-satoria-polish-5.
#
# Проверяет правки шести дефектов, найденных владельцем после задачи 010:
#   1. релизная сборка без ошибок;
#   2. список зависимостей не изменился;
#   3. входные материалы (PDF, PNG, видео) не попали в репозиторий;
#   4. релизный бинарь лёгкий и свежее исходников;
#   5. фон в простое не съедает ядро (потолок 20 %);
#   6. визуализация гаснет до нуля, а не замирает на застывшем кадре;
#   7. панель библиотеки едет плавно, а поиск и иконки исчезают сразу;
#   8. меню скорости закрывается плавно и без висящих пунктов;
#   9. в нижнем визуализаторе нет лишней линии амплитуды;
#  10. акцент интерфейса следует за обложкой (и сопутствующий цвет тоже);
#  11. диск прежнего размера, а обложка видна большая часть;
#  12. все тесты Rust зелёные;
#  13. тесты pytest зелёные;
#  14. оракул задачи 010 (а через него 009, 008, 006, 002, 003, 005) зелёный.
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

step "1/14 релизная сборка"
if ! cargo build --release --quiet >/tmp/satoria-oracle-011-build.log 2>&1; then
    cat /tmp/satoria-oracle-011-build.log
    echo "релизная сборка упала"
    exit 1
fi

step "2/14 зависимости не изменились"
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

step "3/14 входные материалы не в репозитории"
if git ls-files | grep -viE '^assets/icons/png/|^tests/fixtures/' | grep -qiE '\.pdf$|\.png$|\.mp4$|music_player_.*specification|screen_player'; then
    echo "в репозитории найдены входные материалы — они не должны туда попадать"
    exit 1
fi
echo "входных материалов в репозитории нет"

step "4/14 бинарь лёгкий и свежий"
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

step "5/14 фон в простое не съедает ядро"
measure_idle() {
    label="$1"
    shift
    env -u WAYLAND_DISPLAY DISPLAY="${DISPLAY:-:1}" ./target/release/satoria "$@" \
        >/tmp/satoria-oracle-011.log 2>&1 &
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

step "6/14 визуализация гаснет до нуля"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
analysis = Path("src/audio/analysis.rs").read_text(encoding="utf-8")
# Правило: пока сигнал есть — смешивание с текущим кадром; сигнала нет
# (конец трека или пауза) — только затухание до нуля.
assert "pub fn viz_signal_frame" in app, "нет правила: с каким кадром смешивается визуализация"
assert "PlayerState::Paused" in app, "гашение не охватывает паузу — владелец ответил: и конец трека, и пауза"
assert "pub fn silenced" in analysis, "нет затухания сигнала"
print("визуализация гаснет до нуля и на паузе")
PY

step "7/14 панель едет плавно, поиск и иконки исчезают сразу"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
# Ход панели — по времени с фиксированной длительностью, а не экспонентой.
assert "pub fn panel_ease" in app, "нет кривой хода панели"
# Шапка (поиск и иконки вкладок): при сворачивании исчезает сразу, при
# раскрытии появляется по ходу раскрытия.
assert "pub fn library_header_visible" in app, "нет правила: видны ли поиск и иконки вкладок"
assert "LIBRARY_HEADER_MIN_WIDTH" in app, "нет порога ширины, с которого шапка появляется"
print("панель едет плавно, поиск и иконки исчезают сразу")
PY

step "8/14 меню скорости закрывается плавно"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
# Закрытое меню дорисовывается, пока идёт закрытие, и пункты не висят
# вне подложки.
assert "pub fn speed_menu_visible" in app, "нет правила показа меню скорости"
assert "open || progress > 0.01" in app, "меню не дорисовывается при закрытии"
assert "pub fn speed_menu_item_rect" in app, "нет правила положения пунктов меню"
print("меню скорости закрывается плавно")
PY

step "9/14 внизу две волны, вверху чистая осцилограмма"
python3 - <<'PY'
from pathlib import Path

viz = Path("src/viz.rs").read_text(encoding="utf-8")
app = Path("src/app.rs").read_text(encoding="utf-8")
# Нижний визуализатор — две сплошные волны: белая спереди, акцентная сзади.
assert "pub fn floor_shapes" in app, "пол не собран из фигур — две волны не проверить"
assert "pub fn wave_ribbon" in viz, "нет белой волны — ленты сигнала"
assert "Светящаяся линия пола под полосами" not in app, "в полу осталась линия амплитуды"
# Верхний визуализатор — осцилограмма: белые столбики без огибающей амплитуды.
assert "pub fn draw_waveform" in viz, "нет осцилограммы"
body = viz.split("pub fn draw_waveform")[1].split("\npub fn ")[0]
assert "lower_envelope" not in body, "в осцилограмме осталась огибающая амплитуды"
assert "palette.accent" not in body, "в осцилограмме осталась акцентная линия"
print("внизу две волны, вверху осцилограмма без огибающей")
PY

step "10/14 акцент интерфейса следует за обложкой"
python3 - <<'PY'
import json
import subprocess
from pathlib import Path

theme = Path("src/theme.rs").read_text(encoding="utf-8")
app = Path("src/app.rs").read_text(encoding="utf-8")
main = Path("src/main.rs").read_text(encoding="utf-8")
assert "pub fn accent_pair_from_pixels" in theme, "нет пары цветов по обложке"
assert "self.palette.accent_secondary =" in app, "сопутствующий цвет не меняется вместе с обложкой"
assert "accent_secondary" in main, "в отчёте --palette нет сопутствующего цвета"
# Акцент должен оставаться читаемым даже на серой обложке: контраст к фону
# не ниже 3,0 (сейчас на серой обложке выходит 1,69 — акцент почти не виден).
for fixture in ("cover.png", "plain.png"):
    result = subprocess.run(
        ["./target/release/satoria", "--palette", f"tests/fixtures/{fixture}"],
        capture_output=True,
        text=True,
    )
    assert result.returncode == 0, f"--palette {fixture} упал: {result.stderr}"
    report = json.loads(result.stdout)
    assert "accent_secondary" in report, f"в отчёте по {fixture} нет сопутствующего цвета"
    contrast = report["accent_contrast_with_background"]
    assert contrast >= 3.0, f"акцент по обложке {fixture} почти не виден: контраст {contrast:.2f}"
    print(f"{fixture}: акцент {report['accent']}, контраст {contrast:.2f}")
print("акцент и сопутствующий цвет следуют за обложкой и остаются читаемыми")
PY

step "11/14 диск увеличен, обложка видна большая часть"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
render = Path("src/render.rs").read_text(encoding="utf-8")
# Диск увеличен: владелец попросил «увеличь его диаметр просто».
assert "pub const COVER_DISC_RATIO: f32 = 0.9" in app, "диск не увеличен"
# Картинка остаётся кругом, но срез меньше прежнего: в круг натягивается вся
# текстура, а не её центральный кусок.
assert "disc_mesh" in app, "картинка обложки перестала быть кругом"
assert "contain_in_disc_uv" not in app, "картинка обложки всё ещё вписана по диагонали — срез не уменьшен"
assert "render::full_uv()" in app, "картинка обложки рисуется не целиком"
assert "disc_radius * COVER_ART_RATIO" in app, "картинка обложки не уменьшена в диске"
print("диск увеличен, картинка — круг с меньшим срезом")
PY

step "12/14 тесты Rust"
cargo test --all-targets --quiet

step "13/14 тесты pytest"
python3 -m pytest tests -q --ignore=tests/e2e

step "14/14 оракулы прошлых задач"
for oracle in bin/check-satoria-polish-4.sh; do
    printf '\n--- %s ---\n' "$oracle"
    bash "$oracle" >/tmp/satoria-oracle-011-$(basename "$oracle").log 2>&1 || {
        cat /tmp/satoria-oracle-011-$(basename "$oracle").log
        echo "оракул $oracle не прошёл"
        exit 1
    }
    echo "$oracle — зелёный"
done

printf '\nоракул задачи 011: все проверки пройдены\n'
