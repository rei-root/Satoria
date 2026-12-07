"""Полная проверка задачи: оракул собирает, тестирует и проверяет установку.

Требования: AC1, AC9, AC12 и проверки, не требующие дисплея.
"""

from __future__ import annotations

import subprocess
from pathlib import Path

ORACLE = "bin/check-visual-core.sh"


def test_oracle_script_is_green(project_root: Path):
    """Оракул задачи проходит целиком: сборка, тесты, headless-проверки, установка."""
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
