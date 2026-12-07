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
