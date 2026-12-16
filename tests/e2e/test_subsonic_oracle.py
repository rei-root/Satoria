"""Оракул задачи 019: клиент Subsonic против макета протокола.

Живой Navidrome с 2026-12-16 недоступен, поэтому стенд оракула — локальный
макет протокола tests/fixtures/subsonic-mock.py.
"""

from __future__ import annotations

import subprocess
from pathlib import Path

ORACLE = "bin/check-satoria-subsonic.sh"


def test_subsonic_oracle_is_green(project_root: Path):
    """Оракул задачи проходит целиком: сборка, тесты, протокол, ошибки."""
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
