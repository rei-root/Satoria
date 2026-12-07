"""Правки визуала от 2026-12-08: обрезка, чёткость, плавность, фон, таймлайн.

Требования: R1, R2, R3, R4, R5. Критерии приёмки: AC1, AC2, AC3, AC4,
AC5, AC6, AC7.
"""

from __future__ import annotations

from conftest import cargo_test


def test_row_text_is_clipped_by_visible_area(project_root):
    """Строка списка не рисуется выше панели (R1, AC1)."""
    cargo_test(project_root, "app::tests::row_text_is_clipped_by_the_visible_area")


def test_zone_clip_is_bounded_by_visible_area(project_root):
    """Обрезка зоны пересекается с видимой областью (R1, AC1)."""
    cargo_test(project_root, "render::tests::clipped_zone_is_bounded_by_visible_area")


def test_textures_are_loaded_with_mipmaps(project_root):
    """Иконки и обложки фильтруются при уменьшении (R2, AC2)."""
    cargo_test(project_root, "render::tests::texture_options_have_mipmaps")


def test_analysis_frames_are_interpolated(project_root):
    """Визуализация идёт между кадрами анализа, без ступенек (R3, AC3)."""
    cargo_test(project_root, "audio::analysis::tests::frames_are_interpolated")


def test_density_changes_gradually(project_root):
    """Плотность частиц меняется постепенно, а не скачком (R3, AC4)."""
    cargo_test(project_root, "particles::tests::density_changes_gradually")


def test_hidden_particles_are_not_visible(project_root):
    """Гаснущие частицы не считаются видимыми (R3, AC4)."""
    cargo_test(project_root, "particles::tests::hidden_particles_do_not_count_as_visible")


def test_tempo_change_does_not_jump_the_phase(project_root):
    """Смена темпа не сдвигает картинку (R4, AC5)."""
    cargo_test(project_root, "motion::tests::tempo_change_does_not_jump_the_phase")


def test_tempo_is_smoothed(project_root):
    """Темп сглаживается: скорость анимации не скачет (R4, AC5)."""
    cargo_test(project_root, "motion::tests::tempo_is_smoothed")


def test_skipped_frame_keeps_the_phase_continuous(project_root):
    """Пропущенный кадр не дёргает фазу анимации (R3, R4, AC5)."""
    cargo_test(project_root, "motion::tests::skipped_frame_keeps_the_phase_continuous")


def test_background_layers_follow_the_specification(project_root):
    """Слои фона и их скорости соответствуют спецификации (R5, AC6)."""
    cargo_test(project_root, "backdrop::tests::background_layers_follow_the_specification")


def test_background_elements_stay_inside_the_window(project_root):
    """Элементы фона не выходят за границы окна (R5, AC6)."""
    cargo_test(project_root, "backdrop::tests::elements_stay_inside_the_window")


def test_narrow_window_has_fewer_background_symbols(project_root):
    """На узком экране фона меньше (R5, R6, AC6)."""
    cargo_test(project_root, "backdrop::tests::narrow_window_has_fewer_symbols")


def test_timeline_geometry_matches_the_specification(project_root):
    """Таймлайн: дорожка 3–5 px, маркер 8–10 px (R5, AC7)."""
    cargo_test(project_root, "app::tests::timeline_geometry_matches_the_specification")
