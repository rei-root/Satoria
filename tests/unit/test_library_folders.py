"""Библиотека по папкам: дерево, разделение альбомов, управление папками, сохранение.

Требования задачи 020: R1–R12, AC1–AC9.
"""

from __future__ import annotations

from conftest import cargo_test


def test_same_named_albums_stay_in_their_folders(project_root):
    """Одноимённые альбомы из разных папок остаются разными (R1, R5, AC1, AC3)."""
    cargo_test(project_root, "library::tests::same_named_albums_stay_in_their_folders")


def test_subfolders_are_listed_with_their_albums(project_root):
    """Дерево: добавленная папка → подпапки → альбомы (R1, AC2)."""
    cargo_test(project_root, "library::tests::subfolders_are_listed_with_their_albums")


def test_tracks_in_folder_root_form_their_own_group(project_root):
    """Треки из корня папки — в группе «в корне папки» (R8, AC2)."""
    cargo_test(project_root, "library::tests::tracks_in_folder_root_form_their_own_group")


def test_subfolder_tracks_are_scanned_and_hidden_folders_are_skipped(project_root):
    """Обход рекурсивный, скрытые папки пропускаются (R3)."""
    cargo_test(
        project_root,
        "library::tests::subfolder_tracks_are_scanned_and_hidden_folders_are_skipped",
    )


def test_nested_added_folder_does_not_duplicate_tracks(project_root):
    """Вложенная добавленная папка не даёт дубликатов (R9)."""
    cargo_test(project_root, "library::tests::nested_added_folder_does_not_duplicate_tracks")


def test_folder_list_counts_its_tracks(project_root):
    """У каждой добавленной папки видно число треков (R2, AC4)."""
    cargo_test(project_root, "library::tests::folder_list_counts_its_tracks")


def test_rescan_replaces_folder_contents(project_root):
    """Пересканирование обновляет состав папки (R2, AC4)."""
    cargo_test(project_root, "library::tests::rescan_replaces_folder_contents")


def test_removed_folder_leaves_no_tracks(project_root):
    """Удаление папки убирает её треки, файлы на диске остаются (R2, R11, R12, AC5)."""
    cargo_test(project_root, "library::tests::removed_folder_leaves_no_tracks")


def test_removed_folder_tracks_leave_playlists_and_queue(project_root):
    """Треки удалённой папки уходят из плейлистов и очереди (R11, AC5)."""
    cargo_test(project_root, "library::tests::removed_folder_tracks_leave_playlists_and_queue")


def test_library_survives_save_and_load(project_root):
    """Папки и библиотека переживают сохранение и загрузку (R2, R10, AC6)."""
    cargo_test(project_root, "library::tests::library_survives_save_and_load")


def test_search_reports_the_folder(project_root):
    """Поиск ищет по всем папкам и показывает папку найденного трека (R4, AC7)."""
    cargo_test(project_root, "library::tests::search_reports_the_folder")


def test_broken_file_does_not_stop_folder_scan(project_root):
    """Битый файл не роняет сканирование папки (AC9)."""
    cargo_test(project_root, "library::tests::broken_file_does_not_stop_folder_scan")


def test_view_switcher_offers_folders_and_all_albums(project_root):
    """В панели есть переключатель «по папкам» / «все альбомы» (R1, R5, AC3)."""
    source = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "по папкам" in source
    assert "все альбомы" in source


def test_folder_list_offers_rescan_and_remove(project_root):
    """Список папок в панели: пересканировать и удалить (R2, AC4)."""
    source = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "rescan_folder" in source
    assert "remove_folder" in source


def test_library_is_loaded_and_rescanned_on_start(project_root):
    """При запуске библиотека загружается и папки пересканировываются в фоне (R6, AC6)."""
    source = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "library::load(" in source
    assert "rescan_folder" in source
