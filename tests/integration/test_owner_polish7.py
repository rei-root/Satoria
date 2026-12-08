"""Проверка собранного плеера после правок части 8.

Требования: R1–R8. Критерии приёмки: AC1–AC8.
"""

from __future__ import annotations

import re
from pathlib import Path


def _body(source: str, marker: str) -> str:
    """Тело функции: от маркера до следующей функции того же уровня."""
    return source.split(marker)[1].split("\n    fn ")[0]


def test_the_panel_content_is_clipped(project_root: Path):
    """Содержимое панели обрезано её прямоугольником (R1, AC1)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "pub fn panel_content_ui" in app, "нет правила: чем обрезается панель"
    assert "shrink_clip_rect" in app, "содержимое панели не обрезано"


def test_the_waves_follow_the_specification(project_root: Path):
    """Внизу два слоя из тонких импульсов по спецификации (R2, AC2)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    viz = (project_root / "src" / "viz.rs").read_text(encoding="utf-8")
    assert "pub fn floor_shapes" in app, "нет фигур пола"
    assert "pub fn wave_ribbon" in viz, "нет волны из сглаженной кривой"
    assert "FLOOR_IMPULSE_STEP" in app, "нет плотных тонких импульсов"
    assert "0xF5, 0xF0, 0xFA" in app, "передняя линия не холодный почти белый"
    assert "fn add_wave" in app, "волны не строятся слоями"
    assert "fn glow_shape" in app, "у волн нет свечения"


def test_the_repeat_icons_are_one_color(project_root: Path):
    """Иконки повтора одноцветные и красятся интерфейсом (R3, AC3)."""
    icons = (project_root / "src" / "icons.rs").read_text(encoding="utf-8")
    rows = re.findall(r"\(Icon::(Repeat\w+),[^\n]*?,\s*(true|false)\)", icons)
    assert rows, "иконки повтора не найдены в таблице ICONS"
    for name, fixed in rows:
        assert fixed == "false", f"иконка {name} печётся своим цветом"
    for name in ("repeat-off", "repeat-one", "repeat-all"):
        svg = (project_root / "assets" / "icons" / "svg" / f"{name}.svg").read_text(
            encoding="utf-8"
        )
        colors = set(re.findall(r'stroke="([^"]+)"', svg))
        assert len(colors) == 1, f"иконка {name} не одноцветная: {sorted(colors)}"
        assert colors.pop().upper() != "#FF4FCB", f"иконка {name} осталась розовой"


def test_the_accent_is_not_lost_in_the_panel(project_root: Path):
    """Панель гасит содержимое копией палитры (R5, AC5)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "pub fn panel_content_palettes" in app, "нет правила: палитра панели"
    assert "self.palette = palette.faded" not in app, "панель подменяет палитру"
    assert "self.palette = palette;" not in app, "панель восстанавливает палитру"


def test_the_settings_window_is_its_own_area(project_root: Path):
    """Окно настроек — своё окно с плавным закрытием (R6, AC6)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    body = _body(app, "fn draw_settings")
    assert "egui::Area::new" in body, "окно настроек не своё окно"
    assert "fade_in(false)" in body, "окно настроек всплывает с задержкой"
    assert "multiply_opacity" in body, "окно настроек не гаснет по прозрачности"
    assert "egui::Window::new" not in app, "окно настроек осталось egui::Window"
    assert "pub fn settings_open_ease" in app, "нет кривой появления окна"
    assert "pub fn settings_close_ease" in app, "нет кривой закрытия окна"


def test_the_settings_are_spaced_and_split(project_root: Path):
    """Настройки просторные и разграничены визуально (R4, AC4)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    body = _body(app, "fn draw_settings")
    assert "fn settings_block" in app, "в настройках нет блоков"
    assert "SETTINGS_WIDTH" in app, "окно настроек не расширено"
    assert "settings_block" in body, "настройки не разбиты на блоки"
    assert "Separator" in body or "separator" in body, "нет разделителя между блоками"


def test_the_library_toggle_is_quiet(project_root: Path):
    """Кнопка сворачивания панели тише прежней (R7, AC7)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    body = _body(app, "fn draw_library_toggle")
    assert "LIBRARY_TOGGLE_BUTTON_WIDTH" in app, "кнопка не стала уже"
    assert "rect_stroke" not in body, "у кнопки осталась рамка"
    assert "palette.text_muted" in body, "иконка кнопки не приглушена"
