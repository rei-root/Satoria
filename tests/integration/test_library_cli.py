"""Сканирование библиотеки через бинарь — R1, R2, R3, R4, R10."""

from __future__ import annotations

from conftest import json_output, run_binary


def test_scan_builds_library_index(binary):
    """Папка сканируется в индекс: треки, альбомы, исполнители (R1, R3)."""
    data = json_output(binary, "--scan", "tests/fixtures")
    titles = [track["title"] for track in data["tracks"]]
    assert "tone" in titles
    assert len(data["albums"]) >= 1
    assert "skipped" in data


def test_scan_reports_missing_folder(binary):
    """Отсутствующая папка даёт ошибку, а не пустой отчёт (R10)."""
    result = run_binary(binary, "--scan", "tests/fixtures/нет-такой-папки")
    assert result.returncode == 2
    assert "satoria:" in result.stderr


def test_scan_reports_broken_files(binary, tmp_path):
    """Битый файл пропускается и попадает в список пропущенных (R10)."""
    broken = tmp_path / "broken.mp3"
    broken.write_bytes(b"\x00\x01\x02\x03")
    data = json_output(binary, "--scan", str(tmp_path))
    assert data["tracks"] == []
    assert len(data["skipped"]) == 1
    assert "broken.mp3" in data["skipped"][0]["path"]
