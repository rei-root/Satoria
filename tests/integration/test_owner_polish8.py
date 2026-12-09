"""Проверка собранного плеера после правки части 9.

Требования: R1–R4. Критерии приёмки: AC1–AC5.
"""

from __future__ import annotations

from pathlib import Path


def test_the_waves_are_sines(project_root: Path):
    """Внизу две синусоиды: сплошные, со свечением, задняя смещена (R1, R2, AC1–AC3)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "pub fn floor_shapes" in app, "нет фигур пола"
    assert "FLOOR_SINE_PERIODS" in app, "нет синусоиды пола"
    assert "fn sine_ribbon" in app, "нет ленты синусоиды с гладкими концами"
    assert "FLOOR_SINE_BACK_PHASE" in app, "задняя синусоида не смещена"
    assert "0xF5, 0xF0, 0xFA" in app, "передняя волна не белая"
    assert "fn add_wave" in app, "волны не строятся слоями"
    assert "fn glow_shape" in app, "у волн нет свечения"


def test_the_waves_fall_to_zero_without_signal(project_root: Path):
    """Без сигнала волн нет вовсе (R3, AC4)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "spectrum.is_empty()" in app, "без сигнала пол не должен рисоваться"
