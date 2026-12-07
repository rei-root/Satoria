"""Границы продукта: только музыка, без сети, русский интерфейс, шрифты.

Требования: R2, R3, R12, R13, R14, R16.
"""

from __future__ import annotations

import tomllib
from pathlib import Path

from conftest import run_binary

VIDEO_HINTS = ("gstreamer", "ffmpeg", "libav", "videotoolbox", "video", "avcodec")
NETWORK_HINTS = ("reqwest", "hyper", "curl", "ureq", "surf", "tungstenite", "socket2")


def _dependencies(project_root: Path) -> dict[str, dict]:
    data = tomllib.loads((project_root / "Cargo.toml").read_text(encoding="utf-8"))
    return data.get("dependencies", {})


def test_no_video_dependencies(project_root: Path):
    """В зависимостях нет видеокодеков: приложение только про музыку (R2)."""
    for name in _dependencies(project_root):
        assert not any(hint in name.lower() for hint in VIDEO_HINTS), (
            f"видеозависимость в проекте: {name}"
        )


def test_no_network_dependencies(project_root: Path):
    """Прямых сетевых зависимостей нет: приложение работает офлайн (R3, R16)."""
    for name in _dependencies(project_root):
        assert not any(hint in name.lower() for hint in NETWORK_HINTS), (
            f"сетевая зависимость в проекте: {name}"
        )


def test_window_backends_cover_x11_and_wayland(project_root: Path):
    """Сборка поддерживает и X11, и Wayland (R16)."""
    manifest = (project_root / "Cargo.toml").read_text(encoding="utf-8")
    assert '"x11"' in manifest
    assert '"wayland"' in manifest


def test_fonts_are_bundled_with_licenses(project_root: Path):
    """Шрифты лежат в репозитории вместе с лицензиями (R12)."""
    fonts = project_root / "assets" / "fonts"
    names = {path.name for path in fonts.iterdir()}
    assert "Jura[wght].ttf" in names
    assert "Manrope[wght].ttf" in names
    assert "OFL-jura.txt" in names
    assert "OFL-manrope.txt" in names


def test_ui_language_is_russian(binary: Path):
    """Интерфейс и справка — на русском (R16, AC10)."""
    help_text = run_binary(binary, "--help").stdout
    assert "Использование" in help_text
    assert "музыкальный плеер" in help_text
    source = (binary.parents[2] / "src" / "app.rs").read_text(encoding="utf-8")
    for label in ("Настройки", "Ничего не играет", "скорость", "устройство"):
        assert label in source, f"русская подпись «{label}» не найдена"


def test_manual_path_input_is_available(project_root: Path):
    """Рядом с системным диалогом есть ручной ввод пути (R13)."""
    source = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "путь к файлу" in source
    assert "Открыть" in source


def test_music_source_contract_is_documented(project_root: Path):
    """Контракт источника описан в документации (R14, AC11)."""
    document = (project_root / "docs" / "architecture" / "music-source.md").read_text(
        encoding="utf-8"
    )
    assert "MusicSource" in document
    assert "TrackReader" in document
    assert "Navidrome" in document
    assert "Subsonic" in document
