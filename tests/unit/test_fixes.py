"""Правки владельца от 2026-12-08, часть 2: футер, звук, темп, компоновка.

Требования: R1, R2, R3, R4, R5, R6, R7, R8, R9, R10, R11.
Критерии приёмки: AC1–AC12.
"""

from __future__ import annotations

from conftest import cargo_test


def test_footer_has_no_status_zone(project_root):
    """Зона статуса в футере исчезла, поле пути получило её место (R1, AC1)."""
    cargo_test(project_root, "app::tests::footer_has_no_status_zone_and_gives_room_to_the_path")


def test_footer_path_input_stays_bounded(project_root):
    """В узкой колонке поле ввода не наезжает на кнопки (R1, AC1)."""
    cargo_test(project_root, "app::tests::footer_path_input_stays_bounded_in_a_narrow_column")


def test_resampler_keeps_the_whole_block(project_root):
    """Ресемплер не теряет сэмпл на границе блока (R2, AC2)."""
    cargo_test(project_root, "audio::resample::tests::missing_covers_the_neighbour_of_the_last_frame")


def test_analysis_publishes_on_its_own_clock(project_root):
    """Кадры анализа публикуются по часам, а не по темпу декодирования (R3, AC3)."""
    cargo_test(project_root, "audio::engine::tests::analysis_thread_publishes_frames_on_its_own_clock")


def test_analysis_thread_stops(project_root):
    """Поток анализа выходит по флагу остановки (R3, AC3)."""
    cargo_test(project_root, "audio::engine::tests::analysis_thread_stops_on_request")


def test_buffer_holds_two_seconds(project_root):
    """В буфере вывода две секунды запаса (R2, AC2)."""
    cargo_test(project_root, "audio::engine::tests::buffer_holds_two_seconds_of_sound")


def test_volume_wheel_step_is_proportional(project_root):
    """Колесо мыши меняет громкость пропорционально прокрутке (R4, AC4)."""
    cargo_test(project_root, "app::tests::volume_wheel_step_is_proportional_and_soft")


def test_spectrum_bands_come_from_the_layout(project_root):
    """Число полос не зависит от качества (R10, AC10)."""
    cargo_test(project_root, "app::tests::spectrum_bands_come_from_the_layout_not_from_quality")


def test_quality_keeps_the_visualization_structure(project_root):
    """Качество не меняет структуру визуализации (R10, AC10)."""
    cargo_test(
        project_root,
        "state::tests::quality_does_not_change_the_structure_of_the_visualization",
    )


def test_cover_is_contained(project_root):
    """Обложка вписывается целиком, кадр подстраивается под картинку (R6, AC6)."""
    cargo_test(project_root, "render::tests::contain_rect_keeps_the_whole_picture")


def test_next_album_follows_the_library_order(project_root):
    """После альбома играет следующий по порядку панели (R9, AC9)."""
    cargo_test(project_root, "app::tests::next_album_follows_the_library_order")


def test_visible_albums_follow_the_search(project_root):
    """Порядок перехода к альбомам — тот же, что и в панели (R9, AC9)."""
    cargo_test(project_root, "app::tests::visible_albums_follow_the_search")


def test_tempo_speed_is_calm_and_fast(project_root):
    """Темп заметно меняет скорость фона в обе стороны (R7, AC7)."""
    cargo_test(project_root, "app::tests::tempo_speed_is_calm_without_tempo_and_fast_with_it")


def test_tempo_factor_range(project_root):
    """Диапазон множителя темпа widened: эмбиент медленно, рок быстро (R7, AC7)."""
    cargo_test(project_root, "audio::analysis::tests::tempo_factor_scales_with_speed")


def test_particles_follow_the_tempo_phase(project_root):
    """Частицы движутся в темпе: фаза задаёт скорость (R7, AC7)."""
    cargo_test(project_root, "particles::tests::tempo_phase_makes_particles_move_at_the_music_speed")


def test_background_is_dense(project_root):
    """Фоновых эффектов достаточно, и они заметны (R5, AC5)."""
    cargo_test(project_root, "backdrop::tests::background_is_dense_enough_to_be_seen")


def test_background_elements_come_and_go(project_root):
    """Символы фона появляются и гаснут, фон не пустой (R5, AC5)."""
    cargo_test(project_root, "backdrop::tests::background_elements_come_and_go")


def test_collapsed_library_survives_restart(project_root):
    """Свёрнутая панель библиотеки запоминается (R8, AC8)."""
    cargo_test(project_root, "settings::tests::collapsed_library_survives_a_restart")
