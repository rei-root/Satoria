"""Полная проверка задачи 005: оракул собирает, тестирует и проверяет звук.

Требования: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC9, AC10 и проверки,
не требующие дисплея.
"""

from __future__ import annotations

import subprocess
from pathlib import Path

ORACLE = "bin/check-satoria-defects.sh"


def test_oracle_script_is_green(project_root: Path):
    """Оракул задачи проходит целиком: сборка, тесты, звук, обложки, иконки."""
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
