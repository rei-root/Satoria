#!/usr/bin/env bash
# Оракул задачи 020-satoria-library-folders.
#
# Проверяет библиотеку по папкам без дисплея:
#   1. релизная сборка;
#   2. все тесты зелёные;
#   3. две добавленные папки с одноимёнными альбомами не смешаны;
#   4. подпапки внутри папки лежат отдельно, треки из корня — в своей группе;
#   5. вложенная добавленная папка не даёт дубликатов;
#   6. папка без прав не роняет сканирование.
#
# Контракт `satoria --scan <ПАПКА> [<ПАПКА>...]`:
#   folders[]        — добавленные папки по порядку добавления:
#     path           — абсолютный путь папки
#     tracks         — число треков в папке
#     subfolders[]   — подпапки с треками, по возрастанию относительного пути:
#       path         — путь относительно добавленной папки, "." для её корня
#       albums[]     — альбомы подпапки по имени:
#         name       — название альбома
#         tracks[]   — названия треков по порядку
#   albums[]         — все альбомы; у каждого folder и subfolder
#   tracks[]         — все треки; у каждого folder и subfolder

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

step() {
    printf '\n=== %s ===\n' "$1"
}

scan() {
    # Сканировать папки и напечатать JSON; при отказе — понятная причина.
    local output
    if ! output="$(./target/release/satoria --scan "$@" 2>&1)"; then
        printf 'сканирование не выполнено: %s\n' "$output" >&2
        return 1
    fi
    printf '%s' "$output"
}

step "1/6 релизная сборка"
cargo build --release --quiet

step "2/6 тесты"
cargo test --all-targets --quiet

FIXTURE="$ROOT/tests/fixtures/tone.wav"
TREE="$(mktemp -d)"
cleanup() {
    # Вернуть права папке, закрытой в шаге 6, и убрать дерево.
    [ -d "$TREE/C/Locked" ] && chmod 700 "$TREE/C/Locked" 2>/dev/null
    rm -rf "$TREE" 2>/dev/null || true
}
trap cleanup EXIT
mkdir -p "$TREE/A/Rock" "$TREE/A/Jazz" "$TREE/B/Rock" "$TREE/B/Best/Rock"
cp "$FIXTURE" "$TREE/A/Rock/01.wav"
cp "$FIXTURE" "$TREE/A/Jazz/01.wav"
cp "$FIXTURE" "$TREE/A/root.wav"
cp "$FIXTURE" "$TREE/B/Rock/01.wav"
cp "$FIXTURE" "$TREE/B/Best/Rock/01.wav"

step "3/6 две папки с одноимёнными альбомами"
scan "$TREE/A" "$TREE/B" | python3 -c '
import json
import sys

data = json.load(sys.stdin)
assert "folders" in data, f"в отчёте нет дерева папок, ключи отчёта: {sorted(data)}"
folders = data["folders"]
assert [f["path"] for f in folders] == [sys.argv[1] + "/A", sys.argv[1] + "/B"], folders
assert [f["tracks"] for f in folders] == [3, 2], folders
rock = [(a["folder"], a["subfolder"]) for a in data["albums"] if a["name"] == "Rock"]
assert rock == [
    (sys.argv[1] + "/A", "Rock"),
    (sys.argv[1] + "/B", "Best/Rock"),
    (sys.argv[1] + "/B", "Rock"),
], rock
print("папок:", len(folders), "альбомов «Rock»:", len(rock))
' "$TREE"

step "4/6 подпапки внутри папки"
scan "$TREE/A" | python3 -c '
import json
import sys

data = json.load(sys.stdin)
tree = [
    (
        sub["path"],
        [(album["name"], album["tracks"]) for album in sub["albums"]],
    )
    for sub in data["folders"][0]["subfolders"]
]
assert tree == [
    (".", [("A", ["root"])]),
    ("Jazz", [("Jazz", ["01"])]),
    ("Rock", [("Rock", ["01"])]),
], tree
assert all(t["folder"] == sys.argv[1] + "/A" for t in data["tracks"]), data["tracks"]
print("подпапок:", len(tree))
' "$TREE"

step "5/6 вложенная папка не даёт дубликатов"
scan "$TREE/A" "$TREE/A/Rock" | python3 -c '
import json
import sys

data = json.load(sys.stdin)
assert len(data["tracks"]) == 3, data["tracks"]
assert all(t["folder"] == sys.argv[1] + "/A" for t in data["tracks"]), data["tracks"]
print("треков:", len(data["tracks"]))
' "$TREE"

step "6/6 папка без прав"
if [ "$(id -u)" -eq 0 ]; then
    printf 'пропущено: под root права не мешают чтению\n'
else
    mkdir -p "$TREE/C/Locked"
    cp "$FIXTURE" "$TREE/C/Locked/01.wav"
    cp "$FIXTURE" "$TREE/C/open.wav"
    chmod 000 "$TREE/C/Locked"
    scan "$TREE/C" | python3 -c '
import json
import sys

data = json.load(sys.stdin)
titles = [t["title"] for t in data["tracks"]]
assert titles == ["open"], titles
assert data["skipped"], data["skipped"]
print("треков:", len(titles), "пропущено:", len(data["skipped"]))
'
fi

printf '\nоракул задачи 020: все проверки пройдены\n'
