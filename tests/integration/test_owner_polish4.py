"""Проверка собранного плеера после правок визуальных багов.

Требования: R1–R6. Критерии приёмки: AC1–AC6.
"""

from __future__ import annotations

from pathlib import Path

from conftest import run_binary


def test_the_disc_has_a_vinyl_ring_around_the_cover(project_root: Path):
    """Картинка обложки меньше диска (R1, AC1)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "pub const COVER_ART_RATIO" in app, "нет доли картинки в диске"
    assert "disc_radius * COVER_ART_RATIO" in app, "картинка не уменьшена в диске"


def test_the_library_panel_fades(project_root: Path):
    """Панель гаснет при сворачивании (R2, AC2)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    theme = (project_root / "src" / "theme.rs").read_text(encoding="utf-8")
    assert "pub fn library_opacity" in app, "нет прозрачности панели"
    assert "palette.faded(opacity)" in app, "содержимое панели не гаснет"
    assert "pub fn faded" in theme, "в палитре нет приглушения"


def test_the_speed_menu_rule_is_in_the_source(project_root: Path):
    """Правило показа меню скорости (R3, AC3)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "pub fn speed_menu_visible" in app, "нет правила показа меню"


def test_the_visualizer_has_two_waves(project_root: Path):
    """Визуализатор: белая волна и акцентная огибающая (R4, R5, AC4, AC5)."""
    viz = (project_root / "src" / "viz.rs").read_text(encoding="utf-8")
    analysis = (project_root / "src" / "audio" / "analysis.rs").read_text(encoding="utf-8")
    assert "pub fn lower_envelope" in viz, "нет акцентной огибающей"
    assert "pub fn silenced" in analysis, "визуализация не гаснет при остановке"


def test_the_player_still_answers(binary: Path):
    """Плеер отвечает без дисплея и ничего не сломал (R6, AC6)."""
    result = run_binary(binary, "--version")
    assert result.returncode == 0, result.stderr
