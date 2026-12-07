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


def test_resampler_keeps_equal_rates(project_root):
    """Одинаковые частоты: сэмплы проходят без изменений (R6)."""
    cargo_test(project_root, "audio::resample::tests::equal_rates_pass_samples_unchanged")


def test_resampler_interpolates_when_upsampling(project_root):
    """Файл медленнее устройства: между сэмплами интерполяция (R6)."""
    cargo_test(project_root, "audio::resample::tests::upsampling_interpolates_between_neighbours")


def test_resampler_halves_samples_when_downsampling(project_root):
    """Файл быстрее устройства: сэмплов вдвое меньше (R6)."""
    cargo_test(project_root, "audio::resample::tests::downsampling_halves_the_number_of_samples")


def test_resampler_gives_silence_without_data(project_root):
    """Нет данных — тишина, а не мусор (R6)."""
    cargo_test(project_root, "audio::resample::tests::missing_data_yields_silence_not_noise")


def test_resampler_accounts_for_speed(project_root):
    """Скорость воспроизведения меняет шаг ресемплинга (R6)."""
    cargo_test(project_root, "audio::resample::tests::speed_changes_the_step")


def test_resampler_keeps_tone_pitch(project_root):
    """Тон после ресемплинга звучит на той же частоте (R6)."""
    cargo_test(project_root, "audio::resample::tests::tone_keeps_its_pitch_after_resampling")


def test_decode_thread_stops_on_request(project_root):
    """Поток декодирования выходит по остановке — смена трека не вешает (R6)."""
    cargo_test(project_root, "audio::engine::tests::decode_thread_stops_on_request")


def test_id3v2_picture_is_found(project_root):
    """Встроенная обложка mp3 (фрейм APIC) находится (R3)."""
    cargo_test(project_root, "audio::artwork::tests::id3v2_picture_is_found")


def test_mp4_picture_is_found(project_root):
    """Встроенная обложка m4a (атом covr) находится (R3)."""
    cargo_test(project_root, "audio::artwork::tests::mp4_picture_is_found")


def test_file_without_picture_has_none(project_root):
    """Файл без обложки не выдумывает её (R3)."""
    cargo_test(project_root, "audio::artwork::tests::file_without_picture_has_none")


def test_extracted_picture_is_a_decodable_cover(project_root):
    """Найденная обложка декодируется как картинка (R3)."""
    cargo_test(project_root, "audio::artwork::tests::extracted_picture_is_a_decodable_cover")


def test_jpeg_cover_is_decoded(project_root):
    """JPEG-обложка декодируется: в mp3 и m4a картинка именно JPEG (R3)."""
    cargo_test(project_root, "cover::tests::jpeg_cover_is_decoded")


def test_click_track_gives_its_tempo(project_root):
    """Темп трека определяется по сигналу: щелчки раз в 0,5 с — это 120 BPM (R8)."""
    cargo_test(project_root, "audio::analysis::tests::click_track_gives_its_tempo")


def test_tempo_factor_scales_with_speed(project_root):
    """Быстрый трек — быстрее визуал (R8)."""
    cargo_test(project_root, "audio::analysis::tests::tempo_factor_scales_with_speed")
