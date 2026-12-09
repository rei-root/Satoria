"""Проверка собранного плеера после замечаний 2026-12-09 (часть 11).

Требования: R1–R3. Критерии приёмки: AC1–AC3.
"""

from __future__ import annotations

import re
from pathlib import Path


def test_the_speed_menu_item_can_be_chosen(project_root: Path):
    """Пункт меню скорости выбирается: меню не закрывается по нажатию (R1, AC1)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    body = app.split("fn draw_transport")[1].split("\n    fn ")[0]
    assert "clicked_elsewhere" not in body, "меню скорости закрывается по нажатию"
    assert "any_released()" in body, "меню скорости должно закрываться по отпусканию"
    assert "pub fn speed_menu_closes" in app, "нет правила закрытия меню"


def test_there_are_more_particles(project_root: Path):
    """Частичек от линий волны не меньше восьмидесяти (R2, AC2)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    match = re.search(r"pub const FLOOR_PARTICLES: usize = (\d+);", app)
    assert match, "нет числа частичек от линий волны"
    assert int(match.group(1)) >= 80, f"частичек мало: {match.group(1)}"
