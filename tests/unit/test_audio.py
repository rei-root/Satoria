"""Звуковой путь: декодирование, метаданные, обложка, ошибки — R5, R6, R11."""

from __future__ import annotations

from conftest import cargo_test


def test_decoder_produces_samples(project_root):
    """Файл декодируется в реальные сэмплы (R5)."""
    cargo_test(project_root, "audio::decode::tests::decoder_produces_samples")


def test_wav_probe_reads_duration_and_rate(project_root):
    """Метаданные читаются из файла (R5, R6)."""
    cargo_test(project_root, "audio::decode::tests::wav_probe_reads_duration_and_rate")


def test_missing_file_is_reported_as_error(project_root):
    """Битый или отсутствующий файл даёт ошибку, а не падение (R11)."""
    cargo_test(project_root, "audio::decode::tests::missing_file_is_an_error_not_a_panic")


def test_cover_resolution_order(project_root):
    """Обложка: встроенная важнее файла рядом, плейсхолдер — всегда (R6)."""
    cargo_test(project_root, "cover::tests::embedded_cover_wins")


def test_cover_without_source_is_placeholder(project_root):
    """Без обложки показывается плейсхолдер, а не пустота (R6)."""
    cargo_test(project_root, "cover::tests::without_cover_comes_placeholder")


def test_analysis_reacts_to_signal(project_root):
    """Анализ сигнала даёт непустой спектр и пики волны (R7)."""
    cargo_test(project_root, "audio::analysis::tests::tone_gives_nonzero_spectrum")


def test_engine_clamps_volume_and_speed(project_root):
    """Громкость и скорость ограничены допустимым диапазоном (R5)."""
    cargo_test(project_root, "audio::engine::tests::volume_and_speed_are_clamped")


def test_motion_setting_is_read(project_root):
    """Системная настройка уменьшения анимации читается (R10)."""
    cargo_test(project_root, "motion::tests::gtk_settings_are_parsed")
