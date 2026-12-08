"""Правки от 2026-12-08, часть 7: волны, диск, меню, акцент, анимации.

Требования: R1–R8. Критерии приёмки: AC1–AC8.
"""

from __future__ import annotations

from conftest import cargo_test


def test_the_waves_are_two_solid_humps(project_root):
    """Внизу две сплошные волны — белая спереди, акцентная сзади (R1, AC1)."""
    cargo_test(project_root, "app::tests::the_waves_are_two_solid_humps")


def test_the_speed_menu_opens_without_delay(project_root):
    """Список скоростей открывается сразу, а не с задержкой (R2, AC2)."""
    cargo_test(project_root, "app::tests::the_speed_menu_opens_without_delay")


def test_the_disc_is_bigger(project_root):
    """Диск с обложкой увеличен (R3, AC3)."""
    cargo_test(project_root, "app::tests::the_disc_is_bigger")


def test_the_accent_follows_every_track(project_root):
    """Акцент считается на каждый трек заново (R4, AC4)."""
    cargo_test(project_root, "app::tests::the_accent_follows_every_track")


def test_the_album_list_slides(project_root):
    """Альбомы уезжают влево, треки выезжают справа (R5, AC5)."""
    cargo_test(project_root, "app::tests::the_album_list_slides")
