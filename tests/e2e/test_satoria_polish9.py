"""Полная проверка задачи 015: оракул собирает, тестирует и меряет.

Требования: R1–R4 и критерии AC1–AC4.
"""

from __future__ import annotations

import subprocess
from pathlib import Path

ORACLE = "bin/check-satoria-polish-9.sh"


def test_oracle_script_is_green(project_root: Path):
    """Оракул задачи проходит целиком: сборка, тесты, репозиторий, нагрузка."""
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
