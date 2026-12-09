"""Нижний визуализатор: две синусоиды (правка от 2026-12-08, часть 9).

Требования: R1–R4. Критерии приёмки: AC1–AC5.
"""

from __future__ import annotations

from conftest import cargo_test


def test_the_waves_are_two_sines(project_root):
    """Внизу две синусоиды: сплошные, со свечением, задняя смещена (R1, R2, AC1, AC2, AC3)."""
    cargo_test(project_root, "app::tests::the_waves_are_two_sines")


def test_the_waves_vanish_without_signal(project_root):
    """Без сигнала волн нет вовсе (R3, AC4)."""
    cargo_test(project_root, "app::tests::the_waves_vanish_without_signal")
