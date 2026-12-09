"""Полная проверка задачи 018: оракул собирает, тестирует и меряет.

Требования: R1–R6 и критерии AC1–AC5.
"""

from __future__ import annotations

import subprocess
from pathlib import Path

ORACLE = "bin/check-satoria-readme-v2.sh"


def test_oracle_script_is_green(project_root: Path):
    """Оракул задачи проходит целиком: README, CONTRIBUTING, сборка, тесты, нагрузка."""
    result = subprocess.run(
        ["bash", ORACLE],
        cwd=project_root,
        capture_output=True,
        text=True,
        timeout=3600,
    )
    assert result.returncode == 0, (
        f"оракул не прошёл (код {result.returncode}):\n{result.stdout}\n{result.stderr}"
    )
