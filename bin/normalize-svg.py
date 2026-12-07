#!/usr/bin/env python3
"""Привести SVG к виду, который умеет растеризовать ImageMagick.

Внутренний SVG-рендерер ImageMagick не понимает `transform="rotate(a cx cy)"`
на элементе: эллипс просто не рисуется. Так терялась голова ноты в
заглушках обложки — знак выглядел обрезанным.

Поэтому повёрнутый эллипс заменяется равным ему контуром-путем: две дуги с
тем же поворотом дают ту же фигуру, а `transform` не нужен вовсе.

Исходные SVG автора не меняются: правится только то, что уходит в
растеризатор.

Использование: normalize-svg.py <вход.svg> <выход.svg>
"""

from __future__ import annotations

import math
import re
import sys

ELLIPSE = re.compile(r"<ellipse\b[^>]*/>")
ATTRIBUTE = re.compile(r"([\w-]+)=\"([^\"]*)\"")
ROTATE = re.compile(r"rotate\(\s*([-\d.]+)\s+([-\d.]+)\s+([-\d.]+)\s*\)")


def rotated_path(cx: float, cy: float, rx: float, ry: float, angle: float) -> str:
    """Контур повёрнутого эллипса: две дуги с тем же поворотом."""
    phi = math.radians(angle)
    x1 = cx + rx * math.cos(phi)
    y1 = cy + rx * math.sin(phi)
    x2 = cx - rx * math.cos(phi)
    y2 = cy - rx * math.sin(phi)
    return (
        f"M{x1:.3f},{y1:.3f}"
        f"A{rx:.3f},{ry:.3f} {angle:.3f} 1 0 {x2:.3f},{y2:.3f}"
        f"A{rx:.3f},{ry:.3f} {angle:.3f} 1 0 {x1:.3f},{y1:.3f}Z"
    )


def replace_ellipse(match: re.Match[str]) -> str:
    """Повёрнутый эллипс — равным ему путём; остальные — как были."""
    tag = match.group(0)
    attributes = dict(ATTRIBUTE.findall(tag))
    rotation = ROTATE.match(attributes.get("transform", ""))
    if rotation is None:
        return tag
    angle, cx, cy = (float(value) for value in rotation.groups())
    rx = float(attributes.get("rx", "0"))
    ry = float(attributes.get("ry", "0"))
    data = rotated_path(cx, cy, rx, ry, angle)
    keep = {
        name: value
        for name, value in attributes.items()
        if name not in ("transform", "cx", "cy", "rx", "ry")
    }
    rest = " ".join(f'{name}="{value}"' for name, value in keep.items())
    return f'<path d="{data}" {rest}/>'


def normalize(text: str) -> str:
    """Заменить повёрнутые эллипсы на пути."""
    return ELLIPSE.sub(replace_ellipse, text)


def main() -> int:
    if len(sys.argv) != 3:
        print("usage: normalize-svg.py <вход.svg> <выход.svg>", file=sys.stderr)
        return 2
    source = open(sys.argv[1], encoding="utf-8").read()
    with open(sys.argv[2], "w", encoding="utf-8") as target:
        target.write(normalize(source))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
