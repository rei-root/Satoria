"""Библиотека по папкам через бинарь — R1, R5, R8, R9, AC1, AC2, AC9."""

from __future__ import annotations

import shutil

from conftest import json_output

FIXTURE = "tests/fixtures/tone.wav"


def test_scan_two_folders_keeps_albums_apart(binary, tmp_path):
    """Две папки с одноимёнными альбомами не смешаны (R1, R5, AC1)."""
    first = tmp_path / "A"
    second = tmp_path / "B"
    (first / "Rock").mkdir(parents=True)
    (second / "Rock").mkdir(parents=True)
    shutil.copy(FIXTURE, first / "Rock" / "01.wav")
    shutil.copy(FIXTURE, second / "Rock" / "01.wav")

    data = json_output(binary, "--scan", str(first), str(second))

    assert [folder["path"] for folder in data["folders"]] == [str(first), str(second)]
    assert [folder["tracks"] for folder in data["folders"]] == [1, 1]
    rock = [
        (album["folder"], album["subfolder"])
        for album in data["albums"]
        if album["name"] == "Rock"
    ]
    assert rock == [(str(first), "Rock"), (str(second), "Rock")]


def test_scan_reports_folder_tree(binary, tmp_path):
    """Отчёт содержит дерево: подпапки и группа «в корне папки» (R1, R8, AC2)."""
    folder = tmp_path / "A"
    (folder / "Rock").mkdir(parents=True)
    (folder / "Jazz").mkdir()
    shutil.copy(FIXTURE, folder / "Rock" / "01.wav")
    shutil.copy(FIXTURE, folder / "Jazz" / "01.wav")
    shutil.copy(FIXTURE, folder / "root.wav")

    data = json_output(binary, "--scan", str(folder))

    tree = [
        (
            subfolder["path"],
            [(album["name"], album["tracks"]) for album in subfolder["albums"]],
        )
        for subfolder in data["folders"][0]["subfolders"]
    ]
    assert tree == [
        (".", [("A", ["root"])]),
        ("Jazz", [("Jazz", ["01"])]),
        ("Rock", [("Rock", ["01"])]),
    ]


def test_scan_nested_folder_has_no_duplicates(binary, tmp_path):
    """Вложенная добавленная папка не даёт дубликатов (R9)."""
    folder = tmp_path / "A"
    (folder / "Rock").mkdir(parents=True)
    shutil.copy(FIXTURE, folder / "Rock" / "01.wav")
    shutil.copy(FIXTURE, folder / "root.wav")

    data = json_output(binary, "--scan", str(folder), str(folder / "Rock"))

    assert len(data["tracks"]) == 2
    assert {track["folder"] for track in data["tracks"]} == {str(folder)}


def test_scan_keeps_broken_file_out_of_folder_tree(binary, tmp_path):
    """Битый файл не попадает в дерево и не роняет сканирование (AC9)."""
    folder = tmp_path / "A"
    folder.mkdir()
    shutil.copy(FIXTURE, folder / "01.wav")
    (folder / "broken.mp3").write_bytes(b"\x00\x01\x02\x03")

    data = json_output(binary, "--scan", str(folder))

    assert data["folders"][0]["tracks"] == 1
    assert len(data["skipped"]) == 1
    assert "broken.mp3" in data["skipped"][0]["path"]
