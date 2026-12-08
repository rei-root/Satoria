"""Правки шести дефектов, найденных владельцем 2026-12-08, часть 6.

Требования: R1–R7. Критерии приёмки: AC1–AC8.
"""

from __future__ import annotations

from conftest import cargo_test


def test_the_visualizer_fades_to_zero(project_root):
    """Визуализация гаснет до нуля при конце трека и на паузе (R1, AC1)."""
    cargo_test(project_root, "app::tests::the_visualizer_fades_to_zero")


def test_the_library_panel_moves_smoothly(project_root):
    """Панель едет плавно: за кадр — малый шаг (R2, AC2)."""
    cargo_test(project_root, "app::tests::the_library_panel_moves_smoothly")


def test_the_library_header_hides_at_once(project_root):
    """Поиск и иконки исчезают сразу при сворачивании (R2, AC3)."""
    cargo_test(project_root, "app::tests::the_library_header_hides_at_once")


def test_the_speed_menu_closes_smoothly(project_root):
    """Меню скорости закрывается плавно, как открывается (R3, AC4)."""
    cargo_test(project_root, "app::tests::the_speed_menu_closes_smoothly")


def test_the_speed_menu_items_stay_inside_the_panel(project_root):
    """В закрывающемся меню нет пунктов вне подложки (R3, AC4)."""
    cargo_test(project_root, "app::tests::the_speed_menu_items_stay_inside_the_panel")


def test_the_floor_has_no_amplitude_line(project_root):
    """Внизу две сплошные волны, линии амплитуды нет (R4, AC5)."""
    cargo_test(project_root, "app::tests::the_floor_has_no_amplitude_line")


def test_the_oscillogram_has_no_envelope(project_root):
    """Вверху осцилограмма: белые столбики без огибающей амплитуды (R4, AC5)."""
    cargo_test(project_root, "viz::tests::the_oscillogram_has_no_envelope")


def test_the_accent_pair_follows_the_cover(project_root):
    """Акцент и сопутствующий цвет следуют за обложкой (R5, AC6)."""
    cargo_test(project_root, "theme::tests::the_accent_pair_follows_the_cover")


def test_the_cover_is_shown_whole_inside_the_disc(project_root):
    """Картинка обложки — круг, но срезанный меньше: видна большая часть
    обложки, а не маленький кусок (R6, AC7)."""
    cargo_test(project_root, "app::tests::the_cover_is_cropped_less_inside_the_disc")
