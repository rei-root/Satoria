"""README после переписывания: порядок разделов, тон и перенос служебного.

Требования: R2–R5, критерии AC2–AC4.
"""

from __future__ import annotations

import re
from pathlib import Path

README = "README.md"
CONTRIBUTING = "CONTRIBUTING.md"
SHOTS = [f"satoria_{index}.webp" for index in range(1, 7)]

# Разделы README в том порядке, который утвердил владелец.
SECTIONS = [
    "Возможности",
    "Требования",
    "Установка",
    "Сборка из исходников",
    "Лицензия",
    "Скриншоты",
]

# Слова описания устройства картинки — их в README быть не должно.
DEVICE_WORDS = ("синусоид", "ленты", "частиц", "свечением")


def read_text(project_root: Path, name: str) -> str:
    """Текст файла репозитория."""
    return (project_root / name).read_text(encoding="utf-8")


def headings(text: str) -> list[str]:
    """Заголовки второго уровня."""
    return re.findall(r"^##\s+(.+)$", text, re.M)


def test_readme_sections_are_in_agreed_order(project_root: Path):
    """Разделы README идут в том порядке, который утвердил владелец."""
    assert headings(read_text(project_root, README)) == SECTIONS


def test_readme_has_no_developer_sections(project_root: Path):
    """Служебных разделов в README не осталось — они в CONTRIBUTING.md."""
    names = [heading.lower() for heading in headings(read_text(project_root, README))]
    for word in ("проверк", "структур"):
        assert not any(word in name for name in names), (
            f"в README остался служебный раздел со словом «{word}»"
        )


def test_readme_features_speak_to_the_user(project_root: Path):
    """В «Возможностях» нет описаний устройства картинки."""
    text = read_text(project_root, README)
    features = text.split("## Возможности", 1)[1].split("\n## ", 1)[0]
    for word in DEVICE_WORDS:
        assert word not in features.lower(), (
            f"в «Возможностях» осталось описание устройства: «{word}»"
        )


def test_readme_has_showcase_under_the_header(project_root: Path):
    """Под шапкой — витрина: картинка из docs/screenshots."""
    head = read_text(project_root, README).split("\n## ", 1)[0]
    assert "docs/screenshots/" in head, "под шапкой нет картинки-витрины"


def test_readme_shows_every_screenshot_with_a_caption(project_root: Path):
    """Все шесть снимков показаны, и у каждого есть подпись."""
    text = read_text(project_root, README)
    gallery = text.split("## Скриншоты", 1)[1]
    lines = gallery.splitlines()
    shown = 0
    for index, line in enumerate(lines):
        match = re.search(r"!\[[^\]]*\]\((docs/screenshots/satoria_\d\.webp)\)", line)
        if not match:
            continue
        shown += 1
        previous = next((item for item in reversed(lines[:index]) if item.strip()), "")
        assert "**" in previous, f"у снимка {match.group(1)} нет подписи"
    assert shown == len(SHOTS), f"в галерее {shown} снимков вместо {len(SHOTS)}"


def test_contributing_holds_the_moved_sections(project_root: Path):
    """Служебные разделы переехали в CONTRIBUTING.md."""
    path = project_root / CONTRIBUTING
    assert path.is_file(), "CONTRIBUTING.md не найден в корне репозитория"
    names = [heading.lower() for heading in headings(path.read_text(encoding="utf-8"))]
    assert any("проверк" in name for name in names), "в CONTRIBUTING.md нет раздела «Проверки»"
    assert any("структур" in name for name in names), (
        "в CONTRIBUTING.md нет раздела «Структура репозитория»"
    )
