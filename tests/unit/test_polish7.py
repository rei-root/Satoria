"""Правки от 2026-12-08, часть 8: панель, волны, иконки, акцент, окно, кнопка.

Требования: R1–R8. Критерии приёмки: AC1–AC8.
"""

from __future__ import annotations

from conftest import cargo_test


def test_the_panel_clips_its_content(project_root):
    """Содержимое панели обрезано её прямоугольником (R1, AC1)."""
    cargo_test(project_root, "app::tests::the_panel_clips_its_content")


def test_the_waves_are_thin_impulses(project_root):
    """Внизу два слоя из тонких импульсов по спецификации (R2, AC2)."""
    cargo_test(project_root, "app::tests::the_waves_are_thin_impulses")


def test_the_waves_vanish_without_signal(project_root):
    """Без сигнала обе волны доходят до нуля (R2, AC2)."""
    cargo_test(project_root, "app::tests::the_waves_vanish_without_signal")


def test_the_repeat_icon_is_tinted(project_root):
    """Иконка повтора одноцветная и красится цветом интерфейса (R3, AC3)."""
    cargo_test(project_root, "icons::tests::the_repeat_icons_are_tinted")


def test_the_accent_survives_the_panel(project_root):
    """Панель не затирает акцент, посчитанный по обложке (R5, AC5)."""
    cargo_test(project_root, "app::tests::the_accent_survives_the_panel")


def test_the_settings_close_is_animated(project_root):
    """Окно настроек появляется и исчезает плавно (R6, AC6)."""
    cargo_test(project_root, "app::tests::the_settings_close_is_animated")


def test_the_library_toggle_is_quiet(project_root):
    """Кнопка сворачивания панели тише прежней (R7, AC7)."""
    cargo_test(project_root, "app::tests::the_library_toggle_is_quiet")
