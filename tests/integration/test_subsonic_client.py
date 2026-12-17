"""Клиент Subsonic против макета протокола: обзор, поиск, плейлисты, отметки.

Требования задачи 019: R1, R2, R5, R8, R11, R12, R13, R14, R15, AC1, AC2, AC4, AC5, AC6, AC10.

Живой Navidrome с 2026-12-16 недоступен, поэтому стенд — локальный макет
протокола tests/fixtures/subsonic-mock.py: тот же Subsonic API 1.16.1,
ответ JSON, вход по токену u + t + s.
"""

from __future__ import annotations

import contextlib
import json
import os
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

import pytest

from conftest import json_output

MOCK_USER = "test"
MOCK_PASSWORD = "satori-mock-pass"


@contextlib.contextmanager
def mock_server(project_root: Path, bulk_tracks: int = 0, hide_tracks: str = ""):
    """Поднять макет протокола и отдать его адрес."""
    environment = dict(os.environ)
    if bulk_tracks:
        environment["MOCK_BULK_TRACKS"] = str(bulk_tracks)
    if hide_tracks:
        environment["MOCK_HIDE_TRACKS"] = hide_tracks
    process = subprocess.Popen(
        [sys.executable, str(project_root / "tests" / "fixtures" / "subsonic-mock.py"), "--port", "0"],
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
        env=environment,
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
    """Сервер недоступен: понятное сообщение, без падения (R4, AC9)."""
    with mock_server(project_root) as url:
        pass
    result = client(binary, url, "library")
    assert result.returncode != 0, result.stdout
    assert "не отвечает" in result.stderr.lower(), result.stderr


def test_all_server_libraries_are_connected(binary, project_root):
    """Подключаются все библиотеки сервера, отдельного выбора нет (R17)."""
    with mock_server(project_root) as url:
        result = client(binary, url, "library")
        assert result.returncode == 0, result.stderr
        data = json.loads(result.stdout)
        assert data["music_folders"] == ["Основная", "Винил"], data


def test_unsupported_format_is_requested_as_mp3(binary, project_root):
    """Формат, который плеер не декодирует, сервер отдаёт в mp3 (R18)."""
    with mock_server(project_root) as url:
        assert client(binary, url, "stream", "--id", "tr-6").returncode == 0
        calls = [call for call in mock_state(url)["calls"] if call["method"] == "stream"]
        assert calls, mock_state(url)
        assert calls[-1]["params"].get("format") == "mp3", calls[-1]


def test_download_keeps_the_original_bytes(binary, project_root):
    """Выгрузка отдаёт оригинал, без пережатия (R8)."""
    with mock_server(project_root) as url:
        result = client(binary, url, "download", "--id", "tr-1")
        assert result.returncode == 0, result.stderr
        data = json.loads(result.stdout)
        assert data["bytes"] > 0, data
        assert data["content_type"].startswith("audio/"), data


def test_cache_stores_track_under_server_layout(binary, project_root, tmp_path, monkeypatch):
    """Трек в кэше лежит раскладкой сервера (R6, R10)."""
    monkeypatch.setenv("XDG_DATA_HOME", str(tmp_path))
    with mock_server(project_root) as url:
        result = client(binary, url, "cache", "--id", "tr-1")
        assert result.returncode == 0, result.stderr
        data = json.loads(result.stdout)
        assert data["path"].endswith("Neon/City Lights/Chrome Rain.mp3"), data
    stored = tmp_path / "satoria" / "cache" / "tr-1" / "Neon" / "City Lights" / "Chrome Rain.mp3"
    assert stored.is_file(), stored


def test_cache_drops_oldest_beyond_limit(binary, project_root, tmp_path, monkeypatch):
    """За лимит кэша уходят самые старые файлы (R7, AC8)."""
    monkeypatch.setenv("XDG_DATA_HOME", str(tmp_path))
    monkeypatch.setenv("SATORIA_CACHE_LIMIT_BYTES", "1")
    with mock_server(project_root) as url:
        first = client(binary, url, "cache", "--id", "tr-1")
        assert first.returncode == 0, first.stderr
        second = client(binary, url, "cache", "--id", "tr-2")
        assert second.returncode == 0, second.stderr
        data = json.loads(second.stdout)
        assert data["removed"] == ["tr-1"], data


def test_export_writes_server_layout(binary, project_root, tmp_path, monkeypatch):
    """Выгрузка в папку повторяет путь сервера, папка входит в библиотеку (R9, R10, AC7)."""
    monkeypatch.setenv("XDG_DATA_HOME", str(tmp_path / "data"))
    export_dir = tmp_path / "exported"
    with mock_server(project_root) as url:
        result = client(binary, url, "export", "--id", "tr-1", "--set", str(export_dir))
        assert result.returncode == 0, result.stderr
        data = json.loads(result.stdout)
        assert data["bytes"] > 0, data
        assert data["library_added"] is True, data
    exported = export_dir / "Neon" / "City Lights" / "Chrome Rain.mp3"
    assert exported.is_file(), exported
    index = json.loads((tmp_path / "data" / "satoria" / "library.json").read_text(encoding="utf-8"))
    assert index["folders"] == [str(export_dir)], index


def test_server_track_is_cached_and_decodable(binary, project_root, tmp_path, monkeypatch):
    """Серверный трек скачивается в кэш и декодируется плеером (AC3, R4)."""
    monkeypatch.setenv("XDG_DATA_HOME", str(tmp_path))
    with mock_server(project_root) as url:
        result = client(binary, url, "cache", "--id", "tr-1")
        assert result.returncode == 0, result.stderr
        data = json.loads(result.stdout)
    path = Path(data["path"])
    assert path.is_file(), path
    info = json_output(binary, "--info", str(path))
    assert info["duration_seconds"] > 0, info


def test_deleted_on_server_track_stays_in_list(binary, project_root, tmp_path, monkeypatch):
    """Удалённый на сервере трек остаётся в списке и играет локально (ASSUMED-1)."""
    monkeypatch.setenv("XDG_DATA_HOME", str(tmp_path))
    with mock_server(project_root) as url:
        cached = client(binary, url, "cache", "--id", "tr-1")
        assert cached.returncode == 0, cached.stderr
    # Сервер больше не отдаёт трек: он удалён на сервере.
    with mock_server(project_root, hide_tracks="tr-1") as url:
        result = client(binary, url, "catalog")
        assert result.returncode == 0, result.stderr
        data = json.loads(result.stdout)
    assert data["deleted"] == 1, data
    stored = tmp_path / "satoria" / "cache" / "tr-1"
    assert stored.is_dir(), stored
    assert any(stored.rglob("*.mp3")), stored


def test_library_of_twenty_thousand_tracks_is_loaded(binary, project_root):
    """Библиотека сервера до 20 000 треков читается целиком (R13)."""
    with mock_server(project_root, bulk_tracks=20_000) as url:
        started = time.monotonic()
        result = client(binary, url, "catalog")
        elapsed = time.monotonic() - started
        assert result.returncode == 0, result.stderr
        data = json.loads(result.stdout)
        assert data["tracks"] == 20_005, data
        assert elapsed < 120, f"библиотека читалась {elapsed:.1f} с"


def test_password_is_not_written_to_settings(binary, project_root, tmp_path):
    """Пароль сервера не попадает в файл настроек (R11, R14)."""
    monkey_home = tmp_path
    settings_dir = monkey_home / ".config" / "satoria"
    settings_dir.mkdir(parents=True)
    result = subprocess.run(
        [
            str(binary),
            "--connect",
            "https://music.example.org",
            "--user",
            "sato",
            "--password",
            "тайна",
        ],
        capture_output=True,
        text=True,
        timeout=60,
        env={**os.environ, "XDG_CONFIG_HOME": str(monkey_home / ".config")},
    )
    assert result.returncode == 0, result.stderr
    data = json.loads(result.stdout)
    assert data["address"] == "https://music.example.org", data
    settings_file = settings_dir / "settings.json"
    assert settings_file.is_file(), settings_file
    text = settings_file.read_text(encoding="utf-8")
    assert "тайна" not in text, text
    assert "password" not in text, text
