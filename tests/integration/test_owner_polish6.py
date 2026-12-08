"""Проверка собранного плеера после правок части 7.

Требования: R1–R8. Критерии приёмки: AC1–AC8.
"""

from __future__ import annotations

from pathlib import Path


def test_the_waves_are_built_from_the_spectrum(project_root: Path):
    """Внизу две волны из кривой спектра, со свечением (R1, AC1)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    viz = (project_root / "src" / "viz.rs").read_text(encoding="utf-8")
    assert "pub fn floor_shapes" in app, "пол не собран из фигур"
    assert "pub fn wave_ribbon" in viz, "нет волны из сглаженной кривой"
    assert "fn add_wave" in app, "волны не заливаются сплошным цветом"


def test_the_speed_menu_has_no_delay(project_root: Path):
    """Меню скоростей открывается сразу: своё окно без задержки (R2, AC2)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "pub fn speed_menu_ease" in app, "нет кривой хода меню скорости"
    assert "fade_in(false)" in app, "окно меню всплывает с задержкой"


def test_the_disc_is_bigger(project_root: Path):
    """Диск с обложкой увеличен (R3, AC3)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "pub const COVER_DISC_RATIO: f32 = 0.9" in app, "диск не увеличен"


def test_the_accent_is_recomputed_per_track(project_root: Path):
    """Акцент пересчитывается на каждый трек (R4, AC4)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "fn refresh_accent" in app, "нет правила пересчёта акцента"
    assert "pub fn accent_for_source" in app, "нет правила выбора источника акцента"
    assert "self.refresh_accent();" in app, "акцент не пересчитывается при смене трека"


def test_the_settings_are_a_floating_window(project_root: Path):
    """Настройки — плавающее окно с выбором акцента (R6, AC6).

    Проверка переписана 2026-12-08 (задача 013): у egui::Window анимации
    закрытия нет, и окно исчезало мгновенно, поэтому оно сделано на egui::Area.
    """
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    theme = (project_root / "src" / "theme.rs").read_text(encoding="utf-8")
    assert "egui::Area::new" in app, "настройки не своё окно"
    assert "PRESET_ACCENTS" in theme, "нет готовых акцентных цветов"
    assert "PRESET_ACCENTS" in app, "готовые цвета не выбрать в настройках"
    assert "egui::Slider::new" in app, "нет ручной настройки цвета"


def test_the_album_slide_is_animated(project_root: Path):
    """Список панели ходит: альбомы ↔ треки (R5, AC5)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "pub fn album_slide_offsets" in app, "нет правила хода списка"
    assert "ALBUM_SLIDE_DURATION" in app, "нет длительности хода списка"


def test_the_viz_picker_has_name_icon_and_description(project_root: Path):
    """Переключатель визуализации: название, иконка и описание (R7, AC7)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    state = (project_root / "src" / "state.rs").read_text(encoding="utf-8")
    assert "pub fn title" in state, "у режима визуализации нет названия"
    assert "pub fn description" in state, "у режима визуализации нет описания"
    assert "mode.title()" in app, "название режима не показывается"
    assert "mode.description()" in app, "описание режима не показывается"
    assert "FontId::proportional(14.0)" in app, "название должно быть крупным шрифтом"
    assert "FontId::proportional(11.0)" in app, "описание должно быть мелким шрифтом"
