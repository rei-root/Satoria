#!/usr/bin/env bash
# Снимок окна плеера — для визуальной проверки при разработке.
#
# Использование:
#   bin/screenshot.sh [файл-трека] [выходной.png]
#
# Скрипт запускает плеер на X11 (Wayland-снимки spectacle), ждёт отрисовки
# и сохраняет снимок окна. Нужен только для ручного просмотра: в сборку
# и в оракул задачи не входит.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TRACK="${1:-$ROOT/tests/fixtures/tone.wav}"
OUTPUT="${2:-$ROOT/screenshot.png}"
WIDTH="${SATORIA_WINDOW_WIDTH:-1280}"
HEIGHT="${SATORIA_WINDOW_HEIGHT:-760}"

cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --quiet

# X11 вместо Wayland: окно должно попасть в дерево X, чтобы найти его
# координаты для снимка.
env -u WAYLAND_DISPLAY DISPLAY="${DISPLAY:-:1}" \
    ./target/debug/satoria "$TRACK" >/tmp/satoria-screenshot.log 2>&1 &
APP_PID=$!
trap 'kill $APP_PID 2>/dev/null || true' EXIT

sleep 6

WINDOW_ID=$(xwininfo -root -tree | grep '"Satoria"' | head -1 | awk '{print $1}')
if [ -z "${WINDOW_ID:-}" ]; then
    echo "окно Satoria не найдено" >&2
    exit 1
fi
GEOMETRY=$(xwininfo -id "$WINDOW_ID" | awk '/-geometry/ {print $2}' | cut -d+ -f1)
X=$(xwininfo -id "$WINDOW_ID" | awk '/Absolute upper-left X/ {print $4}')
Y=$(xwininfo -id "$WINDOW_ID" | awk '/Absolute upper-left Y/ {print $4}')

spectacle --background --nonotify --output "$OUTPUT" >/dev/null 2>&1
magick "$OUTPUT" -crop "${GEOMETRY}+${X}+${Y}" +repage "$OUTPUT"
echo "снимок: $OUTPUT (окно ${GEOMETRY} в точке ${X},${Y})"
