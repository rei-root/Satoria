"""Общие помощники тестового слоя задачи 002.

Продукт написан на Rust, а слой тестов орка — pytest. Поэтому pytest
проверяет продукт двумя способами:

* unit — прогон точечного теста Rust (`cargo test --bin satoria <путь>`);
* integration — вызов собранного бинаря в режимах без графики
  (`--info`, `--palette`) на фикстурах репозитория.

Общие помощники живут здесь, чтобы каждый тест был коротким и читал его
намерение, а не настройку окружения.
"""

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
CARGO = os.environ.get("CARGO", "cargo")


@pytest.fixture(scope="session")
def project_root() -> Path:
    """Корень репозитория."""
    return ROOT


@pytest.fixture(scope="session")
def binary(project_root: Path) -> Path:
    """Собранный бинарь плеера (debug-сборка достаточно для проверок)."""
    subprocess.run(
        [CARGO, "build", "--quiet"],
        cwd=project_root,
        check=True,
    )
    return project_root / "target" / "debug" / "satoria"


def cargo_test(project_root: Path, test_path: str) -> str:
    """Прогнать один точечный тест Rust и вернуть его вывод.

    Имя — полный путь теста (`модуль::тест`), чтобы pytest-проверка
    соответствовала ровно одному проверяемому утверждению.
    """
    result = subprocess.run(
        [CARGO, "test", "--bin", "satoria", "--quiet", test_path],
        cwd=project_root,
        capture_output=True,
        text=True,
    )
    assert result.returncode == 0, (
        f"cargo test {test_path} упал:\n{result.stdout}\n{result.stderr}"
    )
    assert "1 passed" in result.stdout, (
        f"тест {test_path} не выполнен:\n{result.stdout}\n{result.stderr}"
    )
    return result.stdout


def run_binary(binary: Path, *args: str) -> subprocess.CompletedProcess:
    """Запустить бинарь в режиме без графики и вернуть результат."""
    return subprocess.run(
        [str(binary), *args],
        capture_output=True,
        text=True,
        timeout=60,
    )


def json_output(binary: Path, *args: str) -> dict:
    """Запустить бинарь в JSON-режиме и разобрать вывод."""
    result = run_binary(binary, *args)
    assert result.returncode == 0, (
        f"бинарь завершился с кодом {result.returncode}: {result.stderr}"
    )
    return json.loads(result.stdout)
