"""Правки владельца от 2026-12-08, часть 4: пол, анимации, повтор, кнопки.

Требования: R1, R2, R3, R4, R5.
Критерии приёмки: AC1–AC7.
"""

from __future__ import annotations

from conftest import cargo_test


def test_the_floor_takes_the_free_space(project_root):
    """Под плеером полоса спектра: пустого места больше нет (R1, AC1)."""
    cargo_test(project_root, "app::tests::the_floor_takes_the_free_space")


def test_spectrum_value_spreads_the_bass(project_root):
    """Полосы пола разложены по частоте логарифмически (R1, AC1)."""
    cargo_test(project_root, "app::tests::spectrum_value_spreads_the_bass")


def test_the_panel_folds_smoothly(project_root):
    """Панель библиотеки сворачивается плавно, а не скачком (R2, AC2)."""
    cargo_test(project_root, "app::tests::the_panel_folds_smoothly")


def test_the_speed_menu_opens_smoothly(project_root):
    """Меню скорости открывается и закрывается плавно (R2, AC3)."""
    cargo_test(project_root, "app::tests::the_speed_menu_opens_smoothly")


def test_the_previous_button_crosses_to_the_previous_album(project_root):
    """Кнопка «назад» с первого трека ведёт в предыдущий альбом (R3, AC4)."""
    cargo_test(project_root, "app::tests::the_previous_button_crosses_to_the_previous_album")


def test_albums_before_are_nearest_first(project_root):
    """Обратная цепочка альбомов — зеркало прямой (R3, AC4)."""
    cargo_test(project_root, "app::tests::albums_before_are_nearest_first")


def test_repeat_one_repeats_the_same_track(project_root):
    """Повтор одного трека работает (R4, AC5)."""
    cargo_test(project_root, "queue::tests::repeat_one_repeats_the_same_track")


def test_repeat_all_starts_the_queue_over(project_root):
    """Повтор альбома начинает очередь сначала (R4, AC5)."""
    cargo_test(project_root, "queue::tests::repeat_all_starts_the_queue_over")


def test_without_repeat_the_queue_ends(project_root):
    """Без повтора очередь кончается — дальше решает приложение (R4, AC5)."""
    cargo_test(project_root, "queue::tests::without_repeat_the_queue_ends")


def test_repeat_album_is_named_by_what_it_repeats(project_root):
    """Повтор альбома назван понятно (R4, AC5)."""
    cargo_test(project_root, "queue::tests::repeat_album_is_named_by_what_it_repeats")


def test_the_notification_fades_in_and_out(project_root):
    """Уведомление появляется и исчезает плавно (R5, AC6)."""
    cargo_test(project_root, "app::tests::the_notification_fades_in_and_out")
