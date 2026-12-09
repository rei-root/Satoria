"""README: команды и пути из текста совпадают с репозиторием.

Требования: R3–R4, критерии AC3–AC4.
"""

from __future__ import annotations

import re
from pathlib import Path

README = "README.md"
MAKEFILE = "Makefile"


def read_text(project_root: Path) -> str:
    """Текст README."""
    return (project_root / README).read_text(encoding="utf-8")


def test_readme_commands_exist_in_makefile(project_root: Path):
    """Команды make, упомянутые в README, есть в Makefile."""
    makefile = (project_root / MAKEFILE).read_text(encoding="utf-8")
    commands = set(re.findall(r"\bmake\s+([a-z][a-z-]+)", read_text(project_root)))
    assert commands, "в README нет ни одной команды make"
    for command in sorted(commands):
        assert re.search(
            rf"^{command}:", makefile, re.M
        ), f"цели {command} нет в Makefile"


def test_readme_paths_exist(project_root: Path):
    """Пути репозитория, упомянутые в README, существуют."""
    text = read_text(project_root)
    paths = set(re.findall(r"(?<![\w/])(assets/[A-Za-z0-9_./-]+|docs/[A-Za-z0-9_./-]+)", text))
    paths = {path.rstrip(".,;:") for path in paths}
    assert paths, "в README нет ссылок на файлы репозитория"
    for path in sorted(paths):
        assert (project_root / path).exists(), f"пути {path} нет в репозитории"


def test_readme_sections_present(project_root: Path):
    """В README есть разделы про возможности, сборку, установку и лицензию."""
    headings = [
        heading.lower()
        for heading in re.findall(r"^#{1,2}\s+(.+)$", read_text(project_root), re.M)
    ]
    expected = ("возможност", "сборк", "установ", "лиценз")
    for word in expected:
        assert any(word in heading for heading in headings), (
            f"в README нет раздела про «{word}»"
        )
