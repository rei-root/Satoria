"""Собранный плеер: диагностика темпа и новый растр кольца.

Требования: R3, R7. Критерии приёмки: AC6, AC9, AC12.
"""

from __future__ import annotations

import json
from pathlib import Path

from conftest import run_binary

FIXTURE = "tests/fixtures/tone.wav"


def test_play_reports_the_tempo_and_the_energy(binary: Path):
    """В отчёте --play видны оценка темпа и энергия музыки (R7, AC9)."""
    data = json.loads(run_binary(binary, "--play", FIXTURE, "--seconds", "2").stdout)
    assert "tempo_bpm" in data, f"в отчёте нет оценки темпа: {sorted(data)}"
    assert "energy" in data, f"в отчёте нет энергии: {sorted(data)}"
    assert data["tempo_bpm"] >= 0.0
    assert 0.0 <= data["energy"] <= 1.0


def test_ring_svg_and_raster_are_in_the_repository(project_root: Path):
    """Авторский SVG кольца и его растр лежат в репозитории (R3, AC6, AC12)."""
    svg = project_root / "assets" / "icons" / "svg" / "satoria_ring_frame.svg"
    png = project_root / "assets" / "icons" / "png" / "satoria_ring_frame.png"
    assert svg.exists(), "нет авторского SVG кольца в assets/icons/svg"
    assert png.exists(), "нет растра кольца в assets/icons/png"
    assert png.stat().st_size > 0, "растр кольца пустой"


def test_ring_raster_is_big_enough_to_be_readable(project_root: Path):
    """Растр кольца не мелкий: засечки и штрихи должны читаться (R3, AC6)."""
    png = project_root / "assets" / "icons" / "png" / "satoria_ring_frame.png"
    assert png.exists(), "нет растра кольца в assets/icons/png"
    header = png.read_bytes()[:33]
    assert header[:8] == b"\x89PNG\r\n\x1a\n", "файл не PNG"
    width = int.from_bytes(header[16:20], "big")
    height = int.from_bytes(header[20:24], "big")
    assert width >= 256 and height >= 256, (
        f"растр кольца слишком мелкий: {width}×{height}, рисунок с деталями не читается"
    )


def test_no_new_dependencies_were_added(project_root: Path):
    """Новых зависимостей нет: приложение остаётся лёгким (R8, AC12)."""
    import tomllib

    expected = {
        "eframe", "egui", "winit", "cpal", "symphonia",
        "rustfft", "ignore", "serde_json", "rfd", "image",
    }
    data = tomllib.loads((project_root / "Cargo.toml").read_text(encoding="utf-8"))
    actual = set(data.get("dependencies", {}))
    assert actual == expected, f"список зависимостей изменился: {sorted(actual ^ expected)}"
