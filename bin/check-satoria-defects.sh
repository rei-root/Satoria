#!/usr/bin/env bash
# Оракул задачи 005-satoria-defects.
#
# Проверяет всё, что можно проверить без дисплея:
#   1. релизная сборка без ошибок;
#   2. все тесты Rust зелёные;
#   3. тесты pytest зелёные;
#   4. звук играет непрерывно: позиция идёт, потерь данных нет;
#   5. встроенная обложка находится и в mp3, и в m4a;
#   6. в растре иконки есть голова ноты (знак не обрезан);
#   7. визуальная спецификация и скрин не попали в репозиторий.
#
# Оракул — артефакт задачи: после утверждения владельцем файл не меняется.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

step() {
    printf '\n=== %s ===\n' "$1"
}

step "1/7 релизная сборка"
cargo build --release --quiet

step "2/7 тесты Rust"
cargo test --all-targets --quiet

step "3/7 тесты pytest"
# Слой e2e не запускается: он сам прогоняет этот оракул (иначе выходит
# рекурсия — оракул зовёт pytest, pytest зовёт оракул).
python3 -m pytest tests -q --ignore=tests/e2e

step "4/7 воспроизведение непрерывно"
PLAY_JSON="$(./target/release/satoria --play tests/fixtures/tone.wav --seconds 3)"
python3 - "$PLAY_JSON" <<'PY'
import json
import sys

data = json.loads(sys.argv[1])
assert data["state"] == "воспроизведение", data
assert data["position_seconds"] >= 1.9, f"позиция не идёт: {data}"
assert data["underruns"] <= 1, f"потери данных: {data}"
assert data["device_rate"] == 48000, f"частота устройства: {data}"
assert data["file_rate"] == 44100, f"частота файла: {data}"
print(
    "позиция:", round(data["position_seconds"], 2), "с,",
    "потерь данных:", data["underruns"],
)
PY

step "5/7 встроенная обложка"
for fixture in tests/fixtures/tone-with-cover.mp3 tests/fixtures/tone-with-cover.m4a; do
    INFO_JSON="$(./target/release/satoria --info "$fixture")"
    python3 - "$INFO_JSON" "$fixture" <<'PY'
import json
import sys

data = json.loads(sys.argv[1])
assert data["artwork"] == "в файле", f"{sys.argv[2]}: {data}"
print(sys.argv[2], "— обложка в файле")
PY
done

step "6/7 нота в растре иконки"
python3 - <<'PY'
import struct
import zlib

# В мини-иконке голова ноты — эллипс в левой нижней части. Раньше
# растеризатор его терял, и знак выглядел обрезанным.
data = open("assets/icons/png/satoria_no_cover-mini.png", "rb").read()
pos = 8
idat = b""
width = height = 0
colour = 0
while pos < len(data):
    length = struct.unpack(">I", data[pos:pos + 4])[0]
    kind = data[pos + 4:pos + 8]
    chunk = data[pos + 8:pos + 8 + length]
    if kind == b"IHDR":
        width, height, _, colour = struct.unpack(">IIBB", chunk[:10])
    if kind == b"IDAT":
        idat += chunk
    pos += 12 + length
raw = zlib.decompress(idat)
step = 4 if colour == 6 else 3
stride = width * step
previous = bytearray(stride)
rows = []
index = 0
for _ in range(height):
    kind = raw[index]
    index += 1
    line = bytearray(raw[index:index + stride])
    index += stride
    for x in range(stride):
        left = line[x - step] if x >= step else 0
        up = previous[x]
        corner = previous[x - step] if x >= step else 0
        if kind == 1:
            line[x] = (line[x] + left) & 0xFF
        elif kind == 2:
            line[x] = (line[x] + up) & 0xFF
        elif kind == 3:
            line[x] = (line[x] + (left + up) // 2) & 0xFF
        elif kind == 4:
            p = left + up - corner
            pa, pb, pc = abs(p - left), abs(p - up), abs(p - corner)
            near = left if (pa <= pb and pa <= pc) else (up if pb <= pc else corner)
            line[x] = (line[x] + near) & 0xFF
    rows.append(bytes(line))
    previous = line
# Область головы ноты: x 8..17, y 18..26 в координатах 32x32.
bright = 0
for y in range(int(18 / 32 * height), int(26 / 32 * height)):
    for x in range(int(8 / 32 * width), int(17 / 32 * width)):
        pixel = rows[y][x * step:x * step + 3]
        if max(pixel) > 100:
            bright += 1
assert bright > 20, f"голова ноты не нарисована: ярких пикселей {bright}"
print("ярких пикселей в голове ноты:", bright)
PY

step "7/7 репозиторий без входных материалов"
if git ls-files | grep -qiE '\.pdf$|music_player_visual_specification|screen_player'; then
    echo "в репозитории найдены входные материалы — они не должны туда попадать"
    git ls-files | grep -iE '\.pdf$|music_player_visual_specification|screen_player'
    exit 1
fi
echo "входных материалов в репозитории нет"

printf '\nоракул задачи 005: все проверки пройдены\n'
