"""Полная проверка библиотеки по папкам — оракул задачи 020."""

from __future__ import annotations

import subprocess
from pathlib import Path

ORACLE = "bin/check-library-folders.sh"


def test_library_folders_oracle_is_green(project_root: Path):
    """Оракул задачи 020 проходит: сборка, тесты, дерево папок, дубликаты, права."""
    result = subprocess.run(
        ["bash", ORACLE],
        cwd=project_root,
        capture_output=True,
        text=True,
        timeout=1800,
    )
    assert result.returncode == 0, (
        f"оракул не прошёл (код {result.returncode}):\n{result.stdout}\n{result.stderr}"
    )
