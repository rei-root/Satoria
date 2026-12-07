"""Полная проверка библиотеки, плейлистов и очереди — оракул задачи 003."""

from __future__ import annotations

import subprocess
from pathlib import Path

ORACLE = "bin/check-library.sh"


def test_library_oracle_is_green(project_root: Path):
    """Оракул задачи 003 проходит: сборка, тесты, сканирование, битые файлы."""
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
