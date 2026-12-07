"""Настройки и состояние — задача 004, R5."""

from __future__ import annotations

from conftest import cargo_test


def test_settings_json_round_trip(project_root):
    """Настройки переживают сохранение и чтение (R5)."""
    cargo_test(project_root, "settings::tests::json_round_trip_keeps_settings")


def test_broken_settings_give_defaults(project_root):
    """Битый файл настроек не ломает запуск (R5)."""
    cargo_test(project_root, "settings::tests::broken_json_gives_defaults")


def test_partial_settings_keep_defaults(project_root):
    """Неизвестные и отсутствующие поля не ломают разбор (R5)."""
    cargo_test(project_root, "settings::tests::partial_json_keeps_defaults_for_the_rest")


def test_accent_source_defaults_to_the_cover(project_root):
    """По умолчанию акцент берётся с обложки трека (R7)."""
    cargo_test(project_root, "settings::tests::accent_source_defaults_to_the_cover")


def test_accent_source_is_read_by_name(project_root):
    """Источник акцента читается по имени и переживает перезапуск (R7)."""
    cargo_test(project_root, "settings::tests::accent_source_is_read_by_name")
