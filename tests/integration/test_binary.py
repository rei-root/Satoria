"""Проверки собранного бинаря без графики — R5, R6, R8, R9, R11, R13."""

from __future__ import annotations

from conftest import json_output, run_binary


def test_info_reads_track_metadata(binary):
    """Метаданные трека читаются из файла (R5)."""
    data = json_output(binary, "--info", "tests/fixtures/tone.wav")
    assert data["sample_rate"] == 44100
    assert data["channels"] == 1
    assert data["duration_seconds"] > 1.9
    assert data["artwork"] == "плейсхолдер"


def test_info_reports_missing_file(binary):
    """Отсутствующий файл даёт понятную ошибку, а не падение (R11)."""
    result = run_binary(binary, "--info", "tests/fixtures/нет-такого.wav")
    assert result.returncode == 2
    assert "satoria:" in result.stderr


def test_palette_computes_accent_and_contrast(binary):
    """Акцент по обложке считается и проверяется на контраст (R8, R9)."""
    data = json_output(binary, "--palette", "tests/fixtures/cover.png")
    assert data["accent_contrast_with_background"] >= 3.0
    assert data["text_contrast_with_background"] >= 4.5
    assert len(data["accent"]) == 3


def test_version_and_help_are_available(binary):
    """Справка и версия доступны без запуска окна (R16)."""
    version = run_binary(binary, "--version")
    assert version.returncode == 0
    assert "satoria" in version.stdout
    help_text = run_binary(binary, "--help")
    assert help_text.returncode == 0
    assert "--palette" in help_text.stdout


def test_playback_is_continuous(binary):
    """Файл играет непрерывно: позиция идёт, потерь данных нет (R6)."""
    data = json_output(binary, "--play", "tests/fixtures/tone.wav", "--seconds", "3")
    assert data["state"] == "воспроизведение"
    # Позиция дошла до конца двухсекундной фикстуры.
    assert data["position_seconds"] >= 1.9, f"позиция: {data}"
    # Последнему сэмплу файла не на чем интерполироваться: допускаем один
    # кадр тишины в самом конце, больше — уже разрыв звука.
    assert data["underruns"] <= 1, f"потери данных: {data}"
    # Частота файла и устройства различаются — значит ресемплинг работает.
    assert data["device_rate"] == 48000, f"частота устройства: {data}"
    assert data["file_rate"] == 44100, f"частота файла: {data}"


def test_embedded_cover_is_found(binary):
    """Встроенная обложка находится и в mp3, и в m4a (R3)."""
    for name in ("tone-with-cover.mp3", "tone-with-cover.m4a"):
        data = json_output(binary, "--info", f"tests/fixtures/{name}")
        assert data["artwork"] == "в файле", f"{name}: {data}"
