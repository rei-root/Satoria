"""Правки владельца от 2026-12-08, часть 3: кадры, диск, кольцо, панель.

Требования: R1, R2, R3, R4, R5, R6, R7.
Критерии приёмки: AC1–AC11.
"""

from __future__ import annotations

from conftest import cargo_test


def test_idle_animation_is_smooth(project_root):
    """В простое анимация идёт не реже 30 кадров в секунду (R1, AC1)."""
    cargo_test(project_root, "app::tests::idle_animation_is_smooth")


def test_quality_survives_the_apps_own_tick(project_root):
    """Собственный редкий тик не роняет качество картинки (R1, AC2)."""
    cargo_test(project_root, "app::tests::quality_survives_the_apps_own_tick")


def test_cover_turns_into_a_disc(project_root):
    """Обложка — диск против часовой стрелки, кольцо по часовой (R2, AC4)."""
    cargo_test(project_root, "app::tests::cover_turns_into_a_disc")


def test_cover_fits_the_disc(project_root):
    """Обложка вписана в круг целиком, пропорции не сломаны (R2, AC5)."""
    cargo_test(project_root, "render::tests::cover_fits_the_disc")


def test_ring_icon_is_embedded(project_root):
    """Растр нового кольца встроен в бинарь и непустой (R3, AC6)."""
    cargo_test(project_root, "icons::tests::ring_icon_is_embedded")


def test_next_track_button_crosses_to_the_next_album(project_root):
    """Кнопка «вперёд» на последнем треке ведёт в следующий альбом (R5, AC8)."""
    cargo_test(project_root, "app::tests::next_track_button_crosses_to_the_next_album")


def test_library_toggle_is_noticeable(project_root):
    """Элемент сворачивания панели заметен и кликабелен (R4, AC7)."""
    cargo_test(project_root, "app::tests::library_toggle_is_noticeable")


def test_tempo_estimate_does_not_drift(project_root):
    """Оценка темпа не ползёт по треку (R6, R7, AC9)."""
    cargo_test(project_root, "audio::analysis::tests::tempo_estimate_does_not_drift")
