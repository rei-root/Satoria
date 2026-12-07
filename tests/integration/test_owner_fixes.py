"""Проверка собранного плеера: потери данных и диагностика.

Требования: R2, R3. Критерии приёмки: AC2, AC3.
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

from conftest import run_binary

FIXTURE = "tests/fixtures/tone.wav"


def test_play_reports_no_data_loss(binary: Path):
    """На фикстуре потерь данных нет, а диагностика пустая (R2, AC2)."""
    data = json.loads(run_binary(binary, "--play", FIXTURE, "--seconds", "2").stdout)
    assert data["underruns"] == 0, f"потери данных: {data['underrun_report']}"
    assert data["underrun_report"] == []


def test_play_reports_the_loss_position(binary: Path):
    """В отчёте есть позиция потери — видно, где именно пропало (R2, AC2)."""
    data = json.loads(run_binary(binary, "--play", FIXTURE, "--seconds", "1").stdout)
    assert "underrun_report" in data
    for record in data["underrun_report"]:
        assert "position_seconds" in record
        assert "frames" in record
        assert "queued" in record


def test_play_reports_the_device_and_the_position(binary: Path):
    """Режим --play отчитывается о позиции и устройстве (R2, AC2)."""
    data = json.loads(run_binary(binary, "--play", FIXTURE, "--seconds", "1").stdout)
    assert data["position_seconds"] > 0.0
    assert data["device_rate"] > 0
    assert data["file_rate"] > 0
