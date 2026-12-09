"""Проверка собранного плеера после замечаний 2026-12-09.

Требования: R1–R4. Критерии приёмки: AC1–AC4.
"""

from __future__ import annotations

from pathlib import Path


def test_no_color_button_next_to_the_viz_styles(project_root: Path):
    """Рядом со стилями визуализации нет кнопки выбора цвета (R1, AC1)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    body = app.split("fn draw_transport")[1].split("\n    fn ")[0]
    assert 'with("theme")' not in body, "кнопка выбора цвета рядом со стилями осталась"
    assert "Icon::Theme" not in body, "иконка выбора цвета рядом со стилями осталась"


def test_the_wave_lives(project_root: Path):
    """Волны плывут, и от их линий идут частички (R2, R3, AC2, AC3)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "FLOOR_SINE_DRIFT" in app, "волна не плывёт"
    assert "fn wave_particles" in app, "от линий волны не идут частички"
    assert "FLOOR_PARTICLE_RISE" in app, "нет подъёма частичек от линии"
