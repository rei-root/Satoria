"""Замечания владельца от 2026-12-09: кнопка и живая волна.

Требования: R1–R4. Критерии приёмки: AC1–AC4.
"""

from __future__ import annotations

from conftest import cargo_test


def test_the_wave_drifts_with_time(project_root):
    """Волны плывут: рисунок идёт по времени (R2, AC2)."""
    cargo_test(project_root, "app::tests::the_wave_drifts_with_time")


def test_the_wave_has_particles(project_root):
    """От линий волн идут частички и шлейфы (R3, AC3)."""
    cargo_test(project_root, "app::tests::the_wave_has_particles")
