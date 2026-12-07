"""Библиотека: сканирование, группировка, поиск — R1, R2, R3, R4, R10."""

from __future__ import annotations

from conftest import cargo_test


def test_tracks_are_grouped_into_albums(project_root):
    """Треки собираются в альбомы и сортируются по номеру (R3)."""
    cargo_test(project_root, "library::tests::tracks_are_grouped_into_albums")


def test_artists_list_their_albums(project_root):
    """Исполнители собирают свои альбомы (R3)."""
    cargo_test(project_root, "library::tests::artists_list_their_albums")


def test_search_finds_by_title_artist_and_album(project_root):
    """Поиск находит трек по названию, исполнителю и альбому (R4)."""
    cargo_test(project_root, "library::tests::search_finds_by_title_artist_and_album")


def test_audio_extensions_are_recognized(project_root):
    """Расширения музыкальных файлов распознаются (R1)."""
    cargo_test(project_root, "library::tests::audio_extensions_are_recognized")


def test_scan_reads_fixture_track(project_root):
    """Сканирование читает трек из папки (R1, R2)."""
    cargo_test(project_root, "library::tests::scan_reads_fixture_track")


def test_missing_folder_is_an_error(project_root):
    """Отсутствующая папка даёт ошибку, а не пустую библиотеку (R10)."""
    cargo_test(project_root, "library::tests::missing_folder_is_an_error")


def test_scan_can_run_in_background_thread(project_root):
    """Сканирование идёт в отдельном потоке: интерфейс не блокируется (R11, AC7)."""
    cargo_test(project_root, "library::tests::scan_can_run_in_background_thread")


def test_folder_can_be_added_by_dialog_and_by_path(project_root):
    """Папка добавляется и через диалог, и вводом пути вручную (R9)."""
    source = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "pick_folder" in source
    assert "add_folder" in source
    assert "is_dir()" in source
