"""README и CONTRIBUTING.md: команды и пути совпадают с репозиторием.

Требования: R5–R6, критерии AC4–AC5.
"""

from __future__ import annotations

import re
from pathlib import Path

README = "README.md"
CONTRIBUTING = "CONTRIBUTING.md"
MAKEFILE = "Makefile"


def read_text(project_root: Path, name: str) -> str:
    """Текст файла репозитория."""
    return (project_root / name).read_text(encoding="utf-8")


def test_readme_does_not_keep_the_moved_commands(project_root: Path):
    """Служебные команды уехали из README в CONTRIBUTING.md."""
    text = read_text(project_root, README)
    for command in ("make test", "make icons"):
        assert command not in text, f"команда «{command}» осталась в README"


def test_contributing_commands_exist_in_makefile(project_root: Path):
    """Команды make, упомянутые в CONTRIBUTING.md, есть в Makefile."""
    makefile = (project_root / MAKEFILE).read_text(encoding="utf-8")
    commands = set(re.findall(r"\bmake\s+([a-z][a-z-]+)", read_text(project_root, CONTRIBUTING)))
    assert commands, "в CONTRIBUTING.md нет ни одной команды make"
    for command in sorted(commands):
        assert re.search(rf"^{command}:", makefile, re.M), f"цели {command} нет в Makefile"


def test_contributing_paths_exist(project_root: Path):
    """Пути репозитория, упомянутые в CONTRIBUTING.md, существуют."""
    text = read_text(project_root, CONTRIBUTING)
    paths = set(
        re.findall(r"(?<![\w/])((?:src|assets|bin|tests|docs|tasks)/[A-Za-z0-9_./-]*)", text)
    )
    paths = {path.rstrip(".,;:") for path in paths}
    assert paths, "в CONTRIBUTING.md нет ссылок на каталоги репозитория"
    for path in sorted(paths):
        assert (project_root / path).exists(), f"пути {path} нет в репозитории"


def test_readme_sections_present(project_root: Path):
    """В README есть разделы про возможности, сборку, установку и лицензию."""
    names = [heading.lower() for heading in re.findall(r"^#{1,2}\s+(.+)$", read_text(project_root, README), re.M)]
    for word in ("возможност", "сборк", "установ", "лиценз"):
        assert any(word in name for name in names), f"в README нет раздела про «{word}»"
