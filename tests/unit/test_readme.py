"""README: шапка с иконкой и раздел со скриншотами.

Требования: R1–R3, критерии AC1–AC3.
"""

from __future__ import annotations

import re
from pathlib import Path

README = "README.md"
ICON = "assets/icons/Satoria.svg"
SHOTS_DIR = "docs/screenshots"
SHOTS = [f"satoria_{index}.webp" for index in range(1, 7)]


def read_text(project_root: Path) -> str:
    """Текст README."""
    return (project_root / README).read_text(encoding="utf-8")


def test_readme_exists(project_root: Path):
    """README лежит в корне репозитория."""
    assert (project_root / README).is_file(), "README.md не найден"


def test_readme_starts_with_centered_icon_and_name(project_root: Path):
    """В самом верху — отцентрованная иконка, под ней название плеера."""
    head = "\n".join(read_text(project_root).splitlines()[:20])
    assert 'align="center"' in head, "в начале README нет блока с центрированием"
    assert ICON in head, f"в начале README нет иконки {ICON}"
    icon_at = head.index(ICON)
    name_at = head.index("Satoria", icon_at)
    assert name_at > icon_at, "название должно стоять под иконкой"


def test_readme_icon_file_exists(project_root: Path):
    """Иконка, на которую ссылается README, лежит в репозитории."""
    assert (project_root / ICON).is_file(), f"нет файла иконки {ICON}"


def test_readme_ends_with_screenshots_section(project_root: Path):
    """Последний раздел README — скриншоты."""
    headings = re.findall(r"^#{1,2}\s+(.+)$", read_text(project_root), re.M)
    assert headings, "в README нет заголовков"
    assert "скриншот" in headings[-1].lower(), (
        f"последний раздел — «{headings[-1]}», а должен быть со скриншотами"
    )


def test_readme_shows_every_screenshot(project_root: Path):
    """Все шесть снимков показаны в README и лежат в репозитории."""
    text = read_text(project_root)
    for shot in SHOTS:
        assert shot in text, f"снимок {shot} не показан в README"
        assert (project_root / SHOTS_DIR / shot).is_file(), (
            f"нет файла {SHOTS_DIR}/{shot}"
        )


def test_readme_is_written_in_russian(project_root: Path):
    """Текст README русский."""
    text = read_text(project_root)
    assert re.search(r"[А-Яа-яЁё]", text), "в README нет кириллицы"
