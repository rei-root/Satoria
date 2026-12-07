#!/usr/bin/env bash
# Оракул задачи 002-satoria-visual-core.
#
# Проверяет всё, что можно проверить без дисплея:
#   1. релизная сборка без ошибок;
#   2. все тесты зелёные (код возврата — признак успеха);
#   3. метаданные трека читаются;
#   4. акцент по обложке считается и проходит проверку контраста;
#   5. установка кладёт бинарь, .desktop и иконку;
#   6. визуальная спецификация и скрин не попали в репозиторий.
#
# Оракул — артефакт задачи: после утверждения владельцем файл не меняется.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

step() {
    printf '\n=== %s ===\n' "$1"
}

step "1/6 релизная сборка"
cargo build --release --quiet

step "2/6 тесты"
cargo test --all-targets --quiet

step "3/6 метаданные трека"
INFO_JSON="$(./target/release/satoria --info tests/fixtures/tone.wav)"
python3 - "$INFO_JSON" <<'PY'
import json
import sys

data = json.loads(sys.argv[1])
assert data["sample_rate"] == 44100, f"частота: {data}"
assert data["channels"] == 1, f"каналы: {data}"
assert data["duration_seconds"] > 1.9, f"длительность: {data}"
assert data["artwork"] == "плейсхолдер", f"обложка: {data}"
print("метаданные:", data["sample_rate"], "Гц,", data["duration_seconds"], "с")
PY

step "4/6 палитра по обложке"
PALETTE_JSON="$(./target/release/satoria --palette tests/fixtures/cover.png)"
python3 - "$PALETTE_JSON" <<'PY'
import json
import sys

data = json.loads(sys.argv[1])
assert data["accent_contrast_with_background"] >= 3.0, f"контраст акцента: {data}"
assert data["text_contrast_with_background"] >= 4.5, f"контраст текста: {data}"
print("акцент:", data["accent"], "контраст:", round(data["accent_contrast_with_background"], 2))
PY

step "5/6 установка"
DEST_DIR="$(mktemp -d)"
trap 'rm -rf "$DEST_DIR"' EXIT
make install DESTDIR="$DEST_DIR" PREFIX=/usr >/dev/null
test -x "$DEST_DIR/usr/bin/satoria" || { echo "бинарь не установлен"; exit 1; }
test -f "$DEST_DIR/usr/share/applications/Satoria.desktop" || { echo ".desktop не установлен"; exit 1; }
test -f "$DEST_DIR/usr/share/icons/hicolor/scalable/apps/Satoria.svg" || { echo "иконка не установлена"; exit 1; }
echo "установлено: бинарь, .desktop, иконка"

step "6/6 репозиторий без входных материалов"
if git ls-files | grep -qiE '\.pdf$|music_player_visual_specification|screen_player'; then
    echo "в репозитории найдены входные материалы — они не должны туда попадать"
    git ls-files | grep -iE '\.pdf$|music_player_visual_specification|screen_player'
    exit 1
fi
echo "входных материалов в репозитории нет"

printf '\nоракул задачи 002: все проверки пройдены\n'
