"""Правки визуальных багов от 2026-12-08, часть 5.

Требования: R1, R2, R3, R4, R5. Критерии приёмки: AC1–AC6.
"""

from __future__ import annotations

from conftest import cargo_test


def test_the_cover_fits_inside_the_disc(project_root):
    """Обложка в диске уменьшена: виден винил и вся обложка (R1, AC1)."""
    cargo_test(project_root, "app::tests::the_cover_fits_inside_the_disc")


def test_the_panel_content_fades_out_with_it(project_root):
    """Панель гаснет при сворачивании: обложки и названия не остаются (R2, AC2)."""
    cargo_test(project_root, "app::tests::the_panel_content_fades_out_with_it")


def test_the_speed_menu_hides_at_once(project_root):
    """Меню скорости скрывается сразу, без висящих «скоростей» (R3, AC3)."""
    cargo_test(project_root, "app::tests::the_speed_menu_hides_at_once")


def test_the_visualizer_fades_out_instead_of_freezing(project_root):
    """Визуализация гаснет при остановке трека, а не замирает (R4, AC4)."""
    cargo_test(project_root, "audio::analysis::tests::the_visualizer_fades_out_instead_of_freezing")


def test_a_new_track_replaces_the_waveform_at_once(project_root):
    """Новый трек даёт свою волну: визуализация не остаётся пустой (R4, AC4)."""
    cargo_test(project_root, "audio::analysis::tests::a_new_track_replaces_the_waveform_at_once")


def test_the_waveform_has_two_waves(project_root):
    """Визуализатор — две волны, как в референсе (R5, AC5)."""
    cargo_test(project_root, "viz::tests::the_waveform_has_two_waves")
