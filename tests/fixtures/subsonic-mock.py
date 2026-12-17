#!/usr/bin/env python3
"""Макет сервера Subsonic: отвечает по протоколу без живого Navidrome.

Задача 019-satoria-subsonic. Живой стенд music.satoo.su с 2026-12-16
недоступен, поэтому проверка клиента идёт по этому макету: он говорит
на том же протоколе (Subsonic API 1.16.1, ответ JSON, вход по токену
u + t + s), что и Navidrome.

Запуск:
    python3 tests/fixtures/subsonic-mock.py --port 4711

Печатает в stdout порт, на котором поднялся, и держит сервер, пока
не придёт SIGTERM. Ответы на запросы пишутся в stderr — по ним тесты
проверяют, какие методы и с какими параметрами звал клиент.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import json
import signal
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

VERSION = "1.16.1"
CLIENT = "Satoria"

ALBUM_ART = b"\x89PNG\r\n\x1a\n" + b"\x00" * 64

# Настоящий звуковой файл из репозитория: сервер отдаёт его в потоке и при
# выгрузке, чтобы скачанный трек можно было декодировать (AC3).
TONE_PATH = os.path.join(os.path.dirname(os.path.abspath(__file__)), "tone.wav")
try:
    with open(TONE_PATH, "rb") as handle:
        TONE = handle.read()
except OSError:
    TONE = b""


def _album(album_id: str, name: str, artist: str, year: int) -> dict:
    return {
        "id": album_id,
        "name": name,
        "artist": artist,
        "artistId": f"ar-{artist.lower()}",
        "songCount": 2,
        "duration": 240,
        "created": "2026-01-01T00:00:00.000Z",
        "year": year,
        "coverArt": album_id,
    }


def _song(song_id: str, title: str, artist: str, album: str, album_id: str) -> dict:
    return {
        "id": song_id,
        "title": title,
        "artist": artist,
        "album": album,
        "albumId": album_id,
        "duration": 120,
        "track": 1,
        "year": 2026,
        "size": 4096,
        "contentType": "audio/mpeg",
        "suffix": "mp3",
        "path": f"{artist}/{album}/{title}.mp3",
        "coverArt": album_id,
    }


ARTISTS = [
    {"id": "ar-neon", "name": "Neon", "albumCount": 2, "coverArt": "al-1"},
    {"id": "ar-void", "name": "Void", "albumCount": 1, "coverArt": "al-3"},
]

# R17: у пользователя несколько библиотек, и подключаться надо ко всем.
MUSIC_FOLDERS = [
    {"id": 1, "name": "Основная"},
    {"id": 2, "name": "Винил"},
]

ALBUMS = [
    _album("al-1", "City Lights", "Neon", 2025),
    _album("al-2", "Night Drive", "Neon", 2026),
    _album("al-3", "Static", "Void", 2024),
]

SONGS = [
    _song("tr-1", "Chrome Rain", "Neon", "City Lights", "al-1"),
    _song("tr-2", "Midnight", "Neon", "City Lights", "al-1"),
    _song("tr-3", "Neon Rain", "Neon", "Night Drive", "al-2"),
    _song("tr-4", "Empty Road", "Neon", "Night Drive", "al-2"),
    _song("tr-5", "Static", "Void", "Static", "al-3"),
]

# ASSUMED-1: по MOCK_HIDE_TRACKS макет прячет треки — как будто их удалили
# на сервере. Локальная копия при этом остаётся.
HIDDEN_TRACKS = {
    track.strip()
    for track in os.environ.get("MOCK_HIDE_TRACKS", "").split(",")
    if track.strip()
}

# Трек в формате, который плеер не декодирует: opus не входит в сборку
# symphonia, поэтому такой трек сервер отдаёт в mp3 (R18).
OPUS_SONG = {
    **_song("tr-6", "Analog Heart", "Void", "Static", "al-3"),
    "suffix": "opus",
    "contentType": "audio/ogg",
    "path": "Vinyl/Old Records/Analog Heart.opus",
}

# R13: по MOCK_BULK_TRACKS макет отдаёт ещё и большую библиотеку — столько
# треков, сколько просят. Проверка 20 000 треков идёт по ней.
BULK_TRACKS = int(os.environ.get("MOCK_BULK_TRACKS", "0"))
if BULK_TRACKS > 0:
    ARTISTS.append({"id": "ar-bulk", "name": "Bulk", "albumCount": 1, "coverArt": "al-bulk"})
    ALBUMS.append(
        {
            "id": "al-bulk",
            "name": "Mass",
            "artist": "Bulk",
            "artistId": "ar-bulk",
            "songCount": BULK_TRACKS,
            "duration": BULK_TRACKS * 120,
            "created": "2026-01-01T00:00:00.000Z",
            "year": 2026,
            "coverArt": "al-bulk",
        }
    )


class State:
    """Состояние макета: плейлисты, отметки, очередь."""

    def __init__(self) -> None:
        self.lock = threading.Lock()
        self.playlists: dict[str, dict] = {}
        self.starred: set[str] = set()
        self.scrobbles: list[dict] = []
        self.playqueue: list[str] = []
        self.calls: list[dict] = []
        self.failed_logins: list[dict] = []
        self.next_playlist = 1

    def record(self, method: str, params: dict) -> None:
        with self.lock:
            self.calls.append({"method": method, "params": params})
            log_path = os.environ.get("MOCK_LOG")
            if log_path:
                # В журнал идут только те параметры, по которым видно
                # поведение клиента; пароль и токен входа не пишутся.
                visible = {
                    key: value
                    for key, value in params.items()
                    if key in ("id", "format", "time", "submission")
                }
                with open(log_path, "a", encoding="utf-8") as handle:
                    handle.write(
                        json.dumps({"method": method, "params": visible}, ensure_ascii=False) + "\n"
                    )

    def record_failed_login(self, method: str) -> None:
        with self.lock:
            self.failed_logins.append({"method": method})


STATE = State()


def _ok(payload: dict) -> dict:
    body = {"subsonic-response": dict(payload)}
    body["subsonic-response"].update({"status": "ok", "version": VERSION, "type": "satori-mock"})
    return body


def _error(code: int, message: str) -> dict:
    return {
        "subsonic-response": {
            "status": "failed",
            "version": VERSION,
            "type": "satori-mock",
            "error": {"code": code, "message": message},
        }
    }


def _token_ok(params: dict) -> bool:
    """Вход по токену: t = md5(пароль + salt)."""
    user = params.get("u", "")
    token = params.get("t", "")
    salt = params.get("s", "")
    if not user or not token or not salt:
        return False
    expected = hashlib.md5((MOCK_PASSWORD + salt).encode()).hexdigest()
    return user == MOCK_USER and token == expected


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, fmt: str, *args) -> None:
        sys.stderr.write("mock: " + (fmt % args) + "\n")

    def _send(self, payload: dict, status: int = 200) -> None:
        body = json.dumps(payload).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def _bytes(self, data: bytes, content_type: str) -> None:
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self) -> None:
        parsed = urlparse(self.path)
        if parsed.path == "/_state":
            # Служебный адрес макета: состояние для проверок теста.
            with STATE.lock:
                payload = {
                    "playlists": list(STATE.playlists.values()),
                    "starred": sorted(STATE.starred),
                    "scrobbles": list(STATE.scrobbles),
                    "playqueue": list(STATE.playqueue),
                    "calls": list(STATE.calls),
                    "failed_logins": list(STATE.failed_logins),
                }
            self._send(payload)
            return
        method = parsed.path.rsplit("/", 1)[-1].removesuffix(".view")
        params = {k: v[0] for k, v in parse_qs(parsed.query).items()}

        if not _token_ok(params):
            STATE.record_failed_login(method)
            self._send(_error(40, "Wrong username or password."))
            return
        STATE.record(method, params)

        if method == "ping":
            self._send(_ok({}))
            return

        if method == "getMusicFolders":
            self._send(_ok({"musicFolders": {"musicFolder": MUSIC_FOLDERS}}))
            return
        if method == "getArtists":
            # R17: клиент забирает исполнителей всех библиотек сразу — отдельного
            # выбора библиотеки в протоколе нет, а фильтр по musicFolderId
            # оставил бы часть музыки за бортом.
            self._send(_ok({"artists": {"index": [{"name": "A", "artist": ARTISTS}]}}))
            return
        if method == "getArtist":
            artist_id = params.get("id", "")
            albums = [a for a in ALBUMS if a["artistId"] == artist_id]
            self._send(_ok({"artist": {"id": artist_id, "album": albums}}))
            return
        if method == "getAlbum":
            album_id = params.get("id", "")
            album = next((a for a in ALBUMS if a["id"] == album_id), None)
            if album is None:
                self._send(_error(70, "Album not found."))
                return
            songs = [
                s for s in SONGS if s["albumId"] == album_id and s["id"] not in HIDDEN_TRACKS
            ]
            if album_id == "al-bulk":
                songs = [
                    _song(f"bulk-{index}", f"Bulk {index}", "Bulk", "Mass", "al-bulk")
                    for index in range(BULK_TRACKS)
                ]
            self._send(_ok({"album": {**album, "song": songs}}))
            return
        if method == "getSong":
            song_id = params.get("id", "")
            if song_id in HIDDEN_TRACKS:
                self._send(_error(70, "Song not found."))
                return
            song = next((s for s in SONGS if s["id"] == song_id), None)
            if song is None and song_id == OPUS_SONG["id"]:
                song = OPUS_SONG
            if song is None:
                self._send(_error(70, "Song not found."))
                return
            self._send(_ok({"song": song}))
            return
        if method == "search3":
            query = params.get("query", "").lower()
            songs = [s for s in SONGS if query in s["title"].lower() or query in s["album"].lower()]
            albums = [a for a in ALBUMS if query in a["name"].lower()]
            self._send(_ok({"searchResult3": {"artist": [], "album": albums, "song": songs}}))
            return
        if method == "getCoverArt":
            self._bytes(ALBUM_ART, "image/png")
            return
        if method in ("stream", "download"):
            self._bytes(TONE or (b"ID3" + b"\x00" * 32), "audio/wav")
            return
        if method == "getPlaylists":
            with STATE.lock:
                playlists = list(STATE.playlists.values())
            self._send(_ok({"playlists": {"playlist": playlists}}))
            return
        if method == "createPlaylist":
            with STATE.lock:
                playlist_id = f"pl-{STATE.next_playlist}"
                STATE.next_playlist += 1
                entries = [s for s in SONGS if s["id"] in params.get("songId", "").split(",")]
                STATE.playlists[playlist_id] = {
                    "id": playlist_id,
                    "name": params.get("name", ""),
                    "owner": MOCK_USER,
                    "public": False,
                    "songCount": len(entries),
                    "duration": 0,
                    "created": "2026-01-01T00:00:00.000Z",
                    "changed": "2026-01-01T00:00:00.000Z",
                    "song": entries,
                }
            self._send(_ok({"playlist": STATE.playlists[playlist_id]}))
            return
        if method == "updatePlaylist":
            playlist_id = params.get("playlistId", "")
            with STATE.lock:
                playlist = STATE.playlists.get(playlist_id)
                if playlist is None:
                    self._send(_error(70, "Playlist not found."))
                    return
                if "name" in params:
                    playlist["name"] = params["name"]
                if "songId" in params:
                    playlist["song"] = [s for s in SONGS if s["id"] in params["songId"].split(",")]
                    playlist["songCount"] = len(playlist["song"])
            self._send(_ok({}))
            return
        if method == "deletePlaylist":
            with STATE.lock:
                STATE.playlists.pop(params.get("id", ""), None)
            self._send(_ok({}))
            return
        if method in ("star", "unstar"):
            ids = params.get("id", "").split(",")
            with STATE.lock:
                if method == "star":
                    STATE.starred.update(ids)
                else:
                    STATE.starred.difference_update(ids)
            self._send(_ok({}))
            return
        if method == "getStarred2":
            with STATE.lock:
                songs = [s for s in SONGS if s["id"] in STATE.starred]
            self._send(_ok({"starred2": {"song": songs, "album": [], "artist": []}}))
            return
        if method == "scrobble":
            with STATE.lock:
                for song_id in params.get("id", "").split(","):
                    STATE.scrobbles.append(
                        {"id": song_id, "time": params.get("time", "0"), "submission": True}
                    )
            self._send(_ok({}))
            return
        if method == "getPlayQueue":
            with STATE.lock:
                current = list(STATE.playqueue)
            self._send(_ok({"playQueue": {"current": current, "position": 0}}))
            return
        if method == "savePlayQueue":
            with STATE.lock:
                STATE.playqueue = [s for s in params.get("id", "").split(",") if s]
            self._send(_ok({}))
            return
        if method == "getUser":
            self._send(
                _ok(
                    {
                        "user": {
                            "username": MOCK_USER,
                            "email": "test@example.invalid",
                            "roles": ["stream"],
                            "scrobblingEnabled": True,
                        }
                    }
                )
            )
            return
        self._send(_error(0, f"Method {method} not implemented in mock."))

    def do_POST(self) -> None:
        length = int(self.headers.get("Content-Length", "0"))
        raw = self.rfile.read(length).decode()
        params = {k: v[0] for k, v in parse_qs(raw).items()}
        parsed = urlparse(self.path)
        method = parsed.path.rsplit("/", 1)[-1].removesuffix(".view")
        if not _token_ok(params):
            STATE.record_failed_login(method)
            self._send(_error(40, "Wrong username or password."))
            return
        STATE.record(method, params)
        self._send(_ok({}))


MOCK_USER = "test"
MOCK_PASSWORD = "satori-mock-pass"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=0, help="порт; 0 — любой свободный")
    parser.add_argument("--tls-cert", help="сертификат для HTTPS")
    parser.add_argument("--tls-key", help="ключ для HTTPS")
    args = parser.parse_args()

    server = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    if args.tls_cert:
        import ssl

        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(args.tls_cert, args.tls_key)
        server.socket = context.wrap_socket(server.socket, server_side=True)
    port = server.server_address[1]

    # serve_forever крутится в отдельном потоке: shutdown() нельзя звать из
    # потока, который обслуживает сервер, — иначе он ждёт сам себя.
    serving = threading.Thread(target=server.serve_forever, daemon=True)
    serving.start()

    stopped = threading.Event()

    def stop(_signum, _frame) -> None:
        stopped.set()

    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGINT, stop)

    print(port, flush=True)
    try:
        while not stopped.wait(0.2):
            pass
    except KeyboardInterrupt:
        pass
    finally:
        server.shutdown()
        server.server_close()
        with STATE.lock:
            for call in STATE.calls:
                sys.stderr.write(f"mock call: {json.dumps(call, ensure_ascii=False)}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
