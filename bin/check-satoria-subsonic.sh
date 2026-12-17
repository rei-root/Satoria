#!/usr/bin/env bash
# Оракул задачи 019-satoria-subsonic.
#
# Проверяет связь с сервером Subsonic без окна:
#   1. релизная сборка;
#   2. все тесты зелёные;
#   3. вход по токену: сервер принимает u + t + s и отдаёт исполнителей;
step "5/13 поиск на сервере находит трек по названию, исполнителю и альбому"
step "6/13 плейлисты сервера: создать, прочитать, переименовать, удалить"
step "7/13 отметки: «в избранное» и прослушивание уходят на сервер"
step "8/13 очередь сохраняется на сервере и читается обратно"
#   8. обложка и поток приходят с сервера;
#   9. неверный пароль даёт понятное сообщение, без повторов;
#  10. офлайн-кэш и выгрузка в папку раскладкой как на сервере;
#  11. файлы и теги на сервере плеер не меняет;
#  12. формат, который плеер не декодирует, сервер отдаёт в mp3;
#  13. пароль сервера не попадает в файл настроек.
#
# Стенд: локальный макет протокола tests/fixtures/subsonic-mock.py.
# Живой Navidrome с 2026-12-16 недоступен, поэтому проверка идёт по макету
# с тем же протоколом (Subsonic API 1.16.1, JSON, вход по токену).
#
# Контракт `satoria --subsonic <АДРЕС> --user <ЛОГИН> --password <ПАРОЛЬ> --action <ЧТО>`:
#   action=library   — обзор: artists[], у каждого albums[];
#   action=search    — поиск: query, artists[], albums[], songs[];
#   action=playlists — плейлисты сервера: playlists[];
#   action=star      — отметка «в избранное»: id;
#   action=queue     — очередь сервера: ids[];
#   action=cover     — обложка: bytes, content_type;
#   action=stream    — поток аудио: bytes, content_type.
# При ошибке входа — код возврата 2 и сообщение в stderr.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

MOCK_USER="test"
MOCK_PASSWORD="satori-mock-pass"
MOCK_SCRIPT="tests/fixtures/subsonic-mock.py"

step() {
    printf '\n=== %s ===\n' "$1"
}

MOCK_PID=""
MOCK_PORT=""
cleanup() {
    [ -n "$MOCK_PID" ] && kill "$MOCK_PID" 2>/dev/null || true
    [ -n "$MOCK_PID" ] && wait "$MOCK_PID" 2>/dev/null || true
    [ -n "${TMPDIR_SATORIA:-}" ] && rm -rf "$TMPDIR_SATORIA"
    return 0
}
trap cleanup EXIT

start_mock() {
    TMPDIR_SATORIA="$(mktemp -d)"
    local port_file="$TMPDIR_SATORIA/port"
    MOCK_LOG="$TMPDIR_SATORIA/calls.jsonl"
    export MOCK_LOG
    python3 "$MOCK_SCRIPT" --port 0 >"$port_file" 2>"$TMPDIR_SATORIA/mock.log" &
    MOCK_PID=$!
    local waited=0
    while [ ! -s "$port_file" ]; do
        sleep 0.1
        waited=$((waited + 1))
        if [ "$waited" -gt 100 ]; then
            echo "макет протокола не поднялся" >&2
            exit 1
        fi
    done
    MOCK_PORT="$(cat "$port_file")"
    printf 'макет на порту %s\n' "$MOCK_PORT"
}

subsonic() {
    local action="$1"
    shift
    local output errors
    errors="$(mktemp)"
    # stdout — это JSON ответа, stderr — предупреждения и сообщения об
    # ошибке; смешивать их нельзя, JSON разбирается не на месте.
    if ! output="$(./target/release/satoria \
            --subsonic "http://127.0.0.1:$MOCK_PORT" \
            --user "$MOCK_USER" \
            --password "$MOCK_PASSWORD" \
            --action "$action" \
            "$@" 2>"$errors")"; then
        printf 'обращение к серверу не удалось: %s\n' "$(cat "$errors")" >&2
        rm -f "$errors"
        return 1
    fi
    cat "$errors" >&2
    rm -f "$errors"
    printf '%s' "$output"
}

mock_state() {
    python3 - "$MOCK_PORT" <<'PY'
import json
import sys
import urllib.request

with urllib.request.urlopen(f"http://127.0.0.1:{sys.argv[1]}/_state") as response:
    print(response.read().decode())
PY
}

step "1/13 релизная сборка"
cargo build --release --quiet

step "2/13 тесты"
cargo test --all-targets --quiet

step "3/13 макет протокола"
start_mock

step "4/13 вход по токену и обзор"
subsonic library | python3 -c '
import json
import sys

data = json.load(sys.stdin)
artists = data["artists"]
names = [a["name"] for a in artists]
assert "Neon" in names, names
neon = next(a for a in artists if a["name"] == "Neon")
assert [al["name"] for al in neon["albums"]] == ["City Lights", "Night Drive"], neon
print("исполнителей:", len(artists), "альбомов у Neon:", len(neon["albums"]))
'
subsonic library | python3 -c '
import json
import sys

data = json.load(sys.stdin)
folders = data["music_folders"]
assert folders == ["Основная", "Винил"], folders
print("библиотек сервера:", len(folders))
'

step "5/13 поиск на сервере"
subsonic search --query neon | python3 -c '
import json
import sys

data = json.load(sys.stdin)
songs = [s["title"] for s in data["songs"]]
assert songs == ["Neon Rain"], songs
assert data["artists"] == [], data["artists"]
print("найдено треков:", len(songs))
'

step "6/13 плейлисты сервера"
subsonic playlists --name "Оракул" --add tr-1,tr-2 | python3 -c '
import json
import sys

data = json.load(sys.stdin)
playlists = data["playlists"]
assert len(playlists) == 1, playlists
assert playlists[0]["name"] == "Оракул", playlists
assert playlists[0]["songCount"] == 2, playlists
print("плейлистов:", len(playlists))
'
PLAYLIST_ID="$(subsonic playlists | python3 -c '
import json
import sys

print(json.load(sys.stdin)["playlists"][0]["id"])
')"
subsonic playlist-rename --id "$PLAYLIST_ID" --name "Переименованный" | python3 -c '
import json
import sys

playlists = json.load(sys.stdin)["playlists"]
assert playlists[0]["name"] == "Переименованный", playlists
print("плейлист переименован:", playlists[0]["name"])
'
subsonic playlist-delete --id "$PLAYLIST_ID" | python3 -c '
import json
import sys

assert json.load(sys.stdin)["playlists"] == []
print("плейлист удалён")
'

step "7/13 отметки уходят на сервер"
subsonic star --id tr-1 >/dev/null
mock_state | python3 -c '
import json
import sys

state = json.load(sys.stdin)
assert state["starred"] == ["tr-1"], state["starred"]
methods = [c["method"] for c in state["calls"]]
assert "star" in methods, methods
print("отмечено:", state["starred"])
'

step "8/13 очередь сохраняется на сервере"
subsonic queue --set tr-1,tr-3 | python3 -c '
import json
import sys

data = json.load(sys.stdin)
assert data["ids"] == ["tr-1", "tr-3"], data
print("в очереди:", len(data["ids"]))
'

step "9/13 обложка, поток и неверный пароль"
subsonic cover --id al-1 | python3 -c '
import json
import sys

data = json.load(sys.stdin)
assert data["bytes"] > 0, data
assert data["content_type"].startswith("image/"), data
print("обложка:", data["bytes"], "байт")
'
subsonic track --id tr-1 | python3 -c '
import json
import sys

data = json.load(sys.stdin)
assert data["title"] == "Chrome Rain", data
assert data["path"] == "Neon/City Lights/Chrome Rain.mp3", data
print("трек:", data["title"], "| путь на сервере:", data["path"])
'
subsonic stream --id tr-1 | python3 -c '
import json
import sys

data = json.load(sys.stdin)
assert data["bytes"] > 0, data
assert data["content_type"].startswith("audio/"), data
print("поток:", data["bytes"], "байт")
'
subsonic download --id tr-1 | python3 -c '
import json
import sys

data = json.load(sys.stdin)
assert data["bytes"] > 0, data
print("выгрузка оригинала:", data["bytes"], "байт")
'
subsonic scrobble --id tr-1 | python3 -c '
import json
import sys

assert json.load(sys.stdin)["id"] == "tr-1"
print("прослушивание отмечено")
'

step "10/13 офлайн-кэш и выгрузка в папку"
CACHE_ROOT="${XDG_DATA_HOME:-$HOME/.local/share}/satoria/cache"
rm -rf "$CACHE_ROOT"
export XDG_DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"

subsonic cache --id tr-1 | python3 -c '
import json
import sys

data = json.load(sys.stdin)
assert data["bytes"] > 0, data
assert data["path"].endswith("Neon/City Lights/Chrome Rain.mp3"), data
# В кэше лежит и сам трек, и его метаданные — на них идёт пометка
# «удалено с сервера», поэтому кэш чуть больше файла.
assert data["cache_bytes"] >= data["bytes"], data
print("кэш:", data["path"])
'
test -f "$CACHE_ROOT/tr-1/Neon/City Lights/Chrome Rain.mp3" || {
  echo "трек не лёг в кэш по раскладке сервера" >&2
  exit 1
}

EXPORT_DIR="$(mktemp -d)"
EXPORT_DATA="$(mktemp -d)"
XDG_DATA_HOME="$EXPORT_DATA" subsonic export --id tr-1 --set "$EXPORT_DIR" | python3 -c '
import json
import sys

data = json.load(sys.stdin)
assert data["bytes"] > 0, data
assert data["path"].endswith("Neon/City Lights/Chrome Rain.mp3"), data
assert data["library_added"] is True, data
print("выгружено:", data["path"])
'
test -f "$EXPORT_DIR/Neon/City Lights/Chrome Rain.mp3" || {
  echo "файл выгрузки лёг не по пути сервера" >&2
  exit 1
}
python3 - "$EXPORT_DATA" "$EXPORT_DIR" <<'PY'
import json
import pathlib
import sys

data_dir = pathlib.Path(sys.argv[1])
export_dir = pathlib.Path(sys.argv[2])
index = json.loads((data_dir / "satoria" / "library.json").read_text(encoding="utf-8"))
assert index["folders"] == [str(export_dir)], index
print("папка выгрузки добавлена в локальную библиотеку")
PY
rm -rf "$EXPORT_DIR" "$EXPORT_DATA"

step "11/13 сервер не получает изменений файлов и тегов"
python3 - <<'PY'
import json
import pathlib
import sys

log = pathlib.Path(__import__("os").environ["MOCK_LOG"])
methods = []
for line in log.read_text(encoding="utf-8").splitlines():
    if line.strip():
        methods.append(json.loads(line)["method"])
forbidden = {"updateSong", "deleteSong", "deleteAlbum", "updateAlbum", "deleteArtist"}
assert not (forbidden & set(methods)), sorted(forbidden & set(methods))
print("изменений файлов на сервере не было:", len(methods), "вызовов")
PY

step "12/13 формат, который плеер не декодирует, сервер отдаёт в mp3"
subsonic stream --id tr-6 >/dev/null 2>&1
python3 - <<'PY'
import json
import os
import pathlib

log = pathlib.Path(os.environ["MOCK_LOG"])
calls = [json.loads(line) for line in log.read_text(encoding="utf-8").splitlines() if line.strip()]
streams = [call for call in calls if call["method"] == "stream"]
assert streams, calls
assert streams[-1].get("params", {}).get("format") == "mp3", streams[-1]
print("opus запрошен в mp3")
PY

step "13/13 пароль сервера не попадает в файл настроек"
CONFIG_DIR="$(mktemp -d)"
XDG_CONFIG_HOME="$CONFIG_DIR" ./target/release/satoria \
    --connect "http://127.0.0.1:$MOCK_PORT" \
    --user "$MOCK_USER" \
    --password "тайна-не-в-настройках" >/dev/null 2>&1
SETTINGS_FILE="$CONFIG_DIR/satoria/settings.json"
test -f "$SETTINGS_FILE" || {
  echo "файл настроек не создан" >&2
  exit 1
}
if grep -q "тайна-не-в-настройках\|password" "$SETTINGS_FILE"; then
  echo "пароль сервера попал в файл настроек" >&2
  cat "$SETTINGS_FILE" >&2
  exit 1
fi
rm -rf "$CONFIG_DIR"
echo "пароля в настройках нет"

set +e
WRONG_OUTPUT="$(./target/release/satoria \
    --subsonic "http://127.0.0.1:$MOCK_PORT" \
    --user "$MOCK_USER" \
    --password "неверный" \
    --action library 2>&1)"
WRONG_CODE=$?
set -e
if [ "$WRONG_CODE" -eq 0 ]; then
    echo "неверный пароль принят как верный — это ошибка" >&2
    exit 1
fi
printf '%s' "$WRONG_OUTPUT" | grep -qi "парол" || {
    echo "в сообщении об ошибке нет упоминания пароля: $WRONG_OUTPUT" >&2
    exit 1
}
mock_state | python3 -c '
import json
import sys

state = json.load(sys.stdin)
failed = state["failed_logins"]
assert len(failed) == 1, failed
print("неудачных попыток входа:", len(failed))
'

printf '\nоракул задачи 019: все проверки пройдены\n'
