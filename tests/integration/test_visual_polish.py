"""Проверки собранного бинаря: палитра и границы продукта.

Требования: R2, R5, R6. Критерии приёмки: AC2, AC8.
"""

from __future__ import annotations

import tomllib
from pathlib import Path

from conftest import json_output, run_binary

# Список зависимостей зафиксирован: приложение должно остаться лёгким,
# а новые зависимости без нужды не заводятся.
EXPECTED_DEPENDENCIES = {
    "eframe",
    "egui",
    "winit",
    "cpal",
    "symphonia",
    "rustfft",
    "ignore",
    "serde_json",
    "rfd",
    "image",
}


def _dependencies(project_root: Path) -> set[str]:
    data = tomllib.loads((project_root / "Cargo.toml").read_text(encoding="utf-8"))
    return set(data.get("dependencies", {}))


def test_dependency_list_is_unchanged(project_root: Path):
    """Новых зависимостей нет: бинарь остаётся лёгким (R6, AC8)."""
    assert _dependencies(project_root) == EXPECTED_DEPENDENCIES


def test_palette_stays_readable_after_the_theme_change(binary: Path):
    """Новая палитра не сломала контраст акцента и текста (R2, AC2)."""
    data = json_output(binary, "--palette", "tests/fixtures/cover.png")
    assert data["accent_contrast_with_background"] >= 3.0
    assert data["text_contrast_with_background"] >= 4.5
    assert len(data["accent"]) == 3


def test_background_layers_are_part_of_the_build(project_root: Path):
    """Фоновые слои по спецификации — часть приложения (R5, AC6)."""
    source = (project_root / "src" / "backdrop.rs").read_text(encoding="utf-8")
    for marker in ("SymbolKind", "Streak", "Blob"):
        assert marker in source, f"в фоне нет слоя {marker}"
    render = (project_root / "src" / "render.rs").read_text(encoding="utf-8")
    assert "hud_contours" in render, "в фоне нет слабых контуров"
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "backdrop.draw" in app, "фон не рисуется"
    assert "hud_contours" in app, "контуры фона не рисуются"


def test_clip_areas_are_never_replaced(project_root: Path):
    """Обрезка в интерфейсе всегда пересечение, а не замена (R1, AC1).

    Замена clip-области снимала бы обрезку списка: текст уехавшей вверх
    строки рисовался бы поверх поиска и вкладок.
    """
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "set_clip_rect" not in app, "clip-область заменяется вместо пересечения"


def test_binary_still_answers_without_display(binary: Path):
    """Бинарь работает без графики: справка на месте (R6)."""
    version = run_binary(binary, "--version")
    assert version.returncode == 0
    assert "satoria" in version.stdout
