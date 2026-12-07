"""Плейлисты пользователя — R6."""

from __future__ import annotations

from conftest import cargo_test


def test_playlist_is_created_and_renamed(project_root):
    """Плейлист создаётся и переименовывается (R6)."""
    cargo_test(project_root, "playlist::tests::playlist_is_created_and_renamed")


def test_tracks_are_added_and_removed(project_root):
    """В плейлист добавляются и убираются треки (R6)."""
    cargo_test(project_root, "playlist::tests::tracks_are_added_and_removed")


def test_json_round_trip_keeps_playlists(project_root):
    """Состав плейлистов переживает сохранение и чтение (R6)."""
    cargo_test(project_root, "playlist::tests::json_round_trip_keeps_playlists")


def test_broken_json_gives_empty_list(project_root):
    """Битый файл плейлистов не ломает приложение (R10)."""
    cargo_test(project_root, "playlist::tests::broken_json_gives_empty_list")


def test_config_path_follows_xdg(project_root):
    """Файл плейлистов лежит в каталоге конфигурации пользователя (R11)."""
    cargo_test(project_root, "playlist::tests::config_path_follows_xdg")
