#!/usr/bin/env bash
# Пересборка растра иконок из исходных SVG.
#
# Нужен ImageMagick; в сборку приложения он не входит — растр лежит в
# репозитории. Заглушки обложки перекрашиваются в белый: их цвет в
# интерфейсе задаёт акцент темы.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SVG_DIR="$ROOT/assets/icons/svg"
PNG_DIR="$ROOT/assets/icons/png"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

mkdir -p "$PNG_DIR"

for file in "$SVG_DIR"/*.svg; do
    name="$(basename "$file" .svg)"
    source="$file"
    size="96x96"
    case "$name" in
        satoria_ring_frame)
            # Рисунок кольца тонкий: на 96×96 засечки и штрихи сливаются,
            # поэтому кольцо растрируется крупнее.
            size="512x512"
            ;;
        satoria_no_cover)
            sed -e 's/#FF4FCB/#FFFFFF/g' -e 's/#F4F2FA/#FFFFFF/g' "$file" > "$TMP_DIR/$name.svg"
            source="$TMP_DIR/$name.svg"
            size="512x512"
            ;;
        satoria_no_cover-mini)
            sed -e 's/#FF4FCB/#FFFFFF/g' -e 's/#F4F2FA/#FFFFFF/g' "$file" > "$TMP_DIR/$name.svg"
            source="$TMP_DIR/$name.svg"
            ;;
    esac
    # Повёрнутые эллипсы превращаются в пути: иначе ImageMagick их не рисует
    # (см. bin/normalize-svg.py).
    python3 "$ROOT/bin/normalize-svg.py" "$source" "$TMP_DIR/$name.norm.svg"
    magick -background none "$TMP_DIR/$name.norm.svg" -resize "$size" "$PNG_DIR/$name.png"
done

echo "иконки пересобраны: $PNG_DIR"
