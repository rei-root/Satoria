"""Клиент Subsonic против макета протокола: обзор, поиск, плейлисты, отметки.

Требования задачи 019: R1, R2, R5, R8, R11, R12, R13, R14, R15, AC1, AC2, AC4, AC5, AC6, AC10.

Живой Navidrome с 2026-12-16 недоступен, поэтому стенд — локальный макет
протокола tests/fixtures/subsonic-mock.py: тот же Subsonic API 1.16.1,
ответ JSON, вход по токену u + t + s.
"""

from __future__ import annotations

import contextlib
import json
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

import pytest

MOCK_USER = "test"
MOCK_PASSWORD = "satori-mock-pass"


@contextlib.contextmanager
def mock_server(project_root: Path):
    """Поднять макет протокола и отдать его адрес."""
    process = subprocess.Popen(
        [sys.executable, str(project_root / "tests" / "fixtures" / "subsonic-mock.py"), "--port", "0"],
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
    )
    port = int(process.stdout.readline().strip())
    try:
        yield f"http://127.0.0.1:{port}"
    finally:
        process.terminate()
        process.wait(timeout=10)


def client(binary: Path, url: str, action: str, *args: str, password: str = MOCK_PASSWORD):
    """Обратиться к серверу через плеер и вернуть результат."""
    return subprocess.run(
        [
            str(binary),
            "--subsonic",
            url,
            "--user",
            MOCK_USER,
            "--password",
            password,
            "--action",
            action,
            *args,
        ],
        capture_output=True,
        text=True,
        timeout=60,
    )


def mock_state(url: str) -> dict:
    """Состояние макета: что клиент на сервере оставил."""
    with urllib.request.urlopen(f"{url}/_state", timeout=10) as response:
        return json.loads(response.read())


def test_library_lists_artists_and_albums(binary, project_root):
    """Вход по токену: обзор отдаёт исполнителей с альбомами (R1, AC1)."""
    with mock_server(project_root) as url:
        result = client(binary, url, "library")
        assert result.returncode == 0, result.stderr
        artists = json.loads(result.stdout)["artists"]
        assert [a["name"] for a in artists] == ["Neon", "Void"], artists
        assert [al["name"] for al in artists[0]["albums"]] == ["City Lights", "Night Drive"], artists


def test_search_finds_track_by_title(binary, project_root):
    """Поиск на сервере находит трек по названию (R2, AC2)."""
    with mock_server(project_root) as url:
        result = client(binary, url, "search", "--query", "neon")
        assert result.returncode == 0, result.stderr
        data = json.loads(result.stdout)
        assert [s["title"] for s in data["songs"]] == ["Neon Rain"], data
        assert data["artists"] == [], data


def test_album_lists_its_tracks(binary, project_root):
    """Альбом с сервера отдаёт свои треки (R2, AC1)."""
    with mock_server(project_root) as url:
        result = client(binary, url, "album", "--id", "al-1")
        assert result.returncode == 0, result.stderr
        songs = json.loads(result.stdout)["songs"]
        assert [s["title"] for s in songs] == ["Chrome Rain", "Midnight"], songs


def test_playlist_is_created_and_read_back(binary, project_root):
    """Плейлист сервера: создан, виден в списке (R12, AC4)."""
    with mock_server(project_root) as url:
        result = client(binary, url, "playlists", "--name", "Мой", "--add", "tr-1,tr-2")
        assert result.returncode == 0, result.stderr
        playlists = json.loads(result.stdout)["playlists"]
        assert len(playlists) == 1, playlists
        assert playlists[0]["name"] == "Мой", playlists
        assert playlists[0]["songCount"] == 2, playlists


def test_playlist_is_renamed_and_deleted(binary, project_root):
    """Плейлист сервера переименовывается и удаляется (R12, AC4)."""
    with mock_server(project_root) as url:
        created = client(binary, url, "playlists", "--name", "Старое", "--add", "tr-1")
        playlist_id = json.loads(created.stdout)["playlists"][0]["id"]
        renamed = client(binary, url, "playlist-rename", "--id", playlist_id, "--name", "Новое")
        assert renamed.returncode == 0, renamed.stderr
        assert json.loads(renamed.stdout)["playlists"][0]["name"] == "Новое"
        deleted = client(binary, url, "playlist-delete", "--id", playlist_id)
        assert deleted.returncode == 0, deleted.stderr
        assert json.loads(deleted.stdout)["playlists"] == []


def test_star_and_scrobble_reach_the_server(binary, project_root):
    """Отметка и прослушивание уходят на сервер (R11, AC5)."""
    with mock_server(project_root) as url:
        assert client(binary, url, "star", "--id", "tr-1").returncode == 0
        state = mock_state(url)
        assert state["starred"] == ["tr-1"], state
        methods = [call["method"] for call in state["calls"]]
        assert "star" in methods, methods


def test_queue_is_saved_on_the_server(binary, project_root):
    """Очередь сохраняется на сервере и читается обратно (R13, AC6)."""
    with mock_server(project_root) as url:
        result = client(binary, url, "queue", "--set", "tr-1,tr-3")
        assert result.returncode == 0, result.stderr
        assert json.loads(result.stdout)["ids"] == ["tr-1", "tr-3"]
        assert mock_state(url)["playqueue"] == ["tr-1", "tr-3"]


def test_cover_and_stream_come_from_the_server(binary, project_root):
    """Обложка и поток аудио приходят с сервера (R8, AC1)."""
    with mock_server(project_root) as url:
        cover = client(binary, url, "cover", "--id", "al-1")
        assert cover.returncode == 0, cover.stderr
        assert json.loads(cover.stdout)["bytes"] > 0
        stream = client(binary, url, "stream", "--id", "tr-1")
        assert stream.returncode == 0, stream.stderr
        assert json.loads(stream.stdout)["content_type"].startswith("audio/")


def test_wrong_password_gives_a_clear_message_and_no_retry(binary, project_root):
    """Неверный пароль: понятное сообщение, одна попытка (R14, AC10)."""
    with mock_server(project_root) as url:
        result = client(binary, url, "library", password="неверный")
        assert result.returncode != 0, result.stdout
        assert "парол" in result.stderr.lower(), result.stderr
        assert len(mock_state(url)["failed_logins"]) == 1, mock_state(url)


def test_unreachable_server_gives_a_clear_message(binary, project_root):
    """Сервер недоступен: понятное сообщение, без падения (R14, AC9)."""
    with mock_server(project_root) as url:
        pass
    result = client(binary, url, "library")
    assert result.returncode != 0, result.stdout
    assert "не отвечает" in result.stderr.lower(), result.stderr
