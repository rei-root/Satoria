"""Замечания владельца от 2026-12-09: меню скорости и частички.

Требования: R1–R3. Критерии приёмки: AC1–AC3.
"""

from __future__ import annotations

from conftest import cargo_test


def test_the_speed_menu_closes_on_release(project_root):
    """Меню скорости закрывается по отпусканию — пункт выбирается (R1, AC1)."""
    cargo_test(project_root, "app::tests::the_speed_menu_closes_on_release")


def test_the_wave_has_more_particles(project_root):
    """Частичек от линий волны вдвое больше (R2, AC2)."""
    cargo_test(project_root, "app::tests::the_wave_has_more_particles")
