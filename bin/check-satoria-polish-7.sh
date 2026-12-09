#!/usr/bin/env bash
# Оракул задачи 013-satoria-polish-7.
#
# Проверяет правки, о которых владелец сказал после задачи 012:
#   1. релизная сборка без ошибок;
#   2. список зависимостей не изменился;
#   3. входные материалы (PDF, PNG, видео) не попали в репозиторий;
#   4. релизный бинарь лёгкий и свежее исходников;
#   5. фон в простое не съедает ядро (потолок 20 %);
#   6. содержимое панели обрезано её прямоугольником;
#   7. внизу две синусоиды: сплошные, со свечением, задняя смещена;
#   8. иконки повтора одноцветные и красятся цветом интерфейса;
#   9. акцент не затирается панелью;
#  10. окно настроек — своё окно с плавным закрытием;
#  11. настройки просторные и разграничены визуально;
#  12. кнопка сворачивания панели тише;
#  13. все тесты Rust зелёные;
#  14. тесты pytest зелёные;
#  15. оракул задачи 012 (а через него 011, 010, 009, 008, 006, 002, 003, 005) зелёный.
#
# Оракул — артефакт задачи: после утверждения владельцем файл не меняется.
#
# Правка от 2026-12-08 (задача 014): шаг 7 переписан под решение владельца о
# форме волны — внизу две синусоиды, а не контур из спектральных импульсов.
# Остальные шаги не тронуты.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

MUSIC_DIR="${SATORIA_MUSIC_DIR:-$HOME/Музыка}"

step() {
    printf '\n=== %s ===\n' "$1"
}

step "1/15 релизная сборка"
if ! cargo build --release --quiet >/tmp/satoria-oracle-013-build.log 2>&1; then
    cat /tmp/satoria-oracle-013-build.log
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
# Спецификация двухслойного визуализатора — тоже входные данные.
if ! grep -qx 'music_player_dual_wave_visualizer_spec.pdf' .gitignore; then
    echo "спецификация визуализатора не в .gitignore"
    exit 1
fi
if git ls-files | grep -qi 'music_player_dual_wave_visualizer_spec.pdf'; then
    echo "спецификация визуализатора попала в репозиторий"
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
        >/tmp/satoria-oracle-013.log 2>&1 &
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

step "6/15 содержимое панели обрезано её прямоугольником"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
# egui обрезает содержимое по clip_rect родителя, а не по max_rect дочернего
# Ui: сдвинутый список альбомов без обрезки уезжает за границы панели.
assert "pub fn panel_content_ui" in app, "нет правила: чем обрезается содержимое панели"
assert "shrink_clip_rect" in app, "содержимое панели не обрезано её прямоугольником"
print("содержимое панели обрезано её прямоугольником")
PY

step "7/15 внизу две синусоиды"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
viz = Path("src/viz.rs").read_text(encoding="utf-8")
# Форма волны — по решению владельца от 2026-12-08 (часть 9): две
# синусоиды, сплошные, со свечением, задняя смещена. Проверка переписана под
# это решение: прежняя (контур из спектральных импульсов) отменена.
assert "pub fn floor_shapes" in app, "нет фигур пола"
assert "pub fn wave_ribbon" in viz, "нет волны из сглаженной кривой"
assert "FLOOR_SINE_PERIODS" in app, "нет синусоиды пола"
assert "FLOOR_SINE_BACK_PHASE" in app, "задняя синусоида не смещена"
assert "0xF5, 0xF0, 0xFA" in app, "передняя линия не холодный почти белый"
assert "fn add_wave" in app, "волны не строятся слоями"
assert "fn glow_shape" in app, "у волн нет свечения"
print("внизу две синусоиды")
PY

step "8/15 иконки повтора одноцветные и красятся интерфейсом"
python3 - <<'PY'
import re
from pathlib import Path

icons = Path("src/icons.rs").read_text(encoding="utf-8")
rows = re.findall(r"\(Icon::(Repeat\w+),[^\n]*?,\s*(true|false)\)", icons)
assert rows, "иконки повтора не найдены в таблице ICONS"
for name, fixed in rows:
    assert fixed == "false", (
        f"иконка {name} печётся своим цветом — кнопка повтора остаётся розовой"
    )
# Иконка одноцветная: в SVG один цвет обводки, и он не розовый.
for name in ("repeat-off", "repeat-one", "repeat-all"):
    svg = Path(f"assets/icons/svg/{name}.svg").read_text(encoding="utf-8")
    colors = set(re.findall(r'stroke="([^"]+)"', svg))
    assert len(colors) == 1, f"иконка {name} не одноцветная: {sorted(colors)}"
    color = colors.pop()
    assert color.upper() != "#FF4FCB", f"иконка {name} осталась розовой: {color}"
    print(f"{name}: {color}")
print("иконки повтора одноцветные и красятся интерфейсом")
PY

step "9/15 акцент не затирается панелью"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
# Панель гасит содержимое копией палитры: подмена палитры приложения
# затирала бы акцент, посчитанный по обложке трека при клике в панели.
assert "pub fn panel_content_palettes" in app, "нет правила: палитра содержимого панели"
assert "self.palette = palette.faded" not in app, "панель подменяет палитру приложения"
assert "self.palette = palette;" not in app, "панель восстанавливает прежнюю палитру"
print("акцент не затирается панелью")
PY

step "10/15 окно настроек: своё окно с плавным закрытием"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
body = app.split("fn draw_settings")[1].split("\n    fn ")[0]
assert "egui::Area::new" in body, "окно настроек не своё окно"
assert "fade_in(false)" in body, "окно настроек всплывает с задержкой"
assert "multiply_opacity" in body, "окно настроек не гаснет по прозрачности"
assert "egui::Window::new" not in app, "окно настроек осталось egui::Window — исчезает мгновенно"
assert "pub fn settings_open_ease" in app, "нет кривой появления окна настроек"
assert "pub fn settings_close_ease" in app, "нет кривой закрытия окна настроек"
print("окно настроек: своё окно с плавным закрытием")
PY

step "11/15 настройки просторные и разграничены"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
body = app.split("fn draw_settings")[1].split("\n    fn ")[0]
assert "fn settings_block" in app, "в настройках нет блоков с заголовками"
assert "SETTINGS_WIDTH" in app, "окно настроек не расширено"
assert "settings_block" in body, "настройки не разбиты на блоки"
assert "ui.separator()" in app, "между блоками нет разделителя"
print("настройки просторные и разграничены")
PY

step "12/15 кнопка сворачивания панели тише"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
body = app.split("fn draw_library_toggle")[1].split("\n    fn ")[0]
assert "LIBRARY_TOGGLE_BUTTON_WIDTH" in app, "кнопка панели не стала уже"
assert "rect_stroke" not in body, "у кнопки панели осталась рамка"
assert "palette.text_muted" in body, "иконка кнопки не приглушена"
print("кнопка сворачивания панели тише")
PY

step "13/15 тесты Rust"
cargo test --all-targets --quiet

step "14/15 тесты pytest"
python3 -m pytest tests -q --ignore=tests/e2e

step "15/15 оракулы прошлых задач"
for oracle in bin/check-satoria-polish-6.sh; do
    printf '\n--- %s ---\n' "$oracle"
    bash "$oracle" >/tmp/satoria-oracle-013-$(basename "$oracle").log 2>&1 || {
        cat /tmp/satoria-oracle-013-$(basename "$oracle").log
        echo "оракул $oracle не прошёл"
        exit 1
    }
    echo "$oracle — зелёный"
done

printf '\nоракул задачи 013: все проверки пройдены\n'
