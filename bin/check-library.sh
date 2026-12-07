#!/usr/bin/env bash
# Оракул задачи 003-satoria-library.
#
# Проверяет библиотеку, плейлисты и очередь без дисплея:
#   1. релизная сборка;
#   2. все тесты зелёные;
#   3. папка сканируется в индекс (треки, альбомы, исполнители);
#   4. битый файл пропускается и попадает в список пропущенных;
#   5. пустая папка не ломает сканирование.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

step() {
    printf '\n=== %s ===\n' "$1"
}

step "1/5 релизная сборка"
cargo build --release --quiet

step "2/5 тесты"
cargo test --all-targets --quiet

step "3/5 индекс библиотеки"
SCAN_JSON="$(./target/release/satoria --scan tests/fixtures)"
python3 - "$SCAN_JSON" <<'PY'
import json
import sys

data = json.loads(sys.argv[1])
titles = [track["title"] for track in data["tracks"]]
assert "tone" in titles, f"треки: {titles}"
assert len(data["albums"]) >= 1, f"альбомы: {data['albums']}"
assert isinstance(data["skipped"], list), "список пропущенных"
print("треков:", len(data["tracks"]), "альбомов:", len(data["albums"]))
PY

step "4/5 битые файлы не ломают сканирование"
BROKEN_DIR="$(mktemp -d)"
trap 'rm -rf "$BROKEN_DIR"' EXIT
printf '\x00\x01\x02\x03' > "$BROKEN_DIR/broken.mp3"
BROKEN_JSON="$(./target/release/satoria --scan "$BROKEN_DIR")"
python3 - "$BROKEN_JSON" <<'PY'
import json
import sys

data = json.loads(sys.argv[1])
assert data["tracks"] == [], f"треки: {data['tracks']}"
assert len(data["skipped"]) == 1, f"пропущенные: {data['skipped']}"
assert "broken.mp3" in data["skipped"][0]["path"], data["skipped"]
print("пропущено файлов:", len(data["skipped"]))
PY

step "5/5 пустая папка"
EMPTY_DIR="$(mktemp -d)"
EMPTY_JSON="$(./target/release/satoria --scan "$EMPTY_DIR")"
python3 - "$EMPTY_JSON" <<'PY'
import json
import sys

data = json.loads(sys.argv[1])
assert data["tracks"] == []
assert data["albums"] == []
print("пустая папка: пустой индекс")
PY

printf '\nоракул задачи 003: все проверки пройдены\n'
