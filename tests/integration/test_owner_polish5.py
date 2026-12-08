"""Проверка собранного плеера после правок шести дефектов.

Требования: R1–R7. Критерии приёмки: AC1–AC8.
"""

from __future__ import annotations

import json
from pathlib import Path

from conftest import run_binary


def test_the_visualizer_rule_is_in_the_source(project_root: Path):
    """Правило гашения визуализации: сигнала нет — только затухание (R1, AC1).

    Гашение идёт и при конце трека, и на паузе (владелец: «Это и конец трека
    и пауза»).
    """
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    analysis = (project_root / "src" / "audio" / "analysis.rs").read_text(encoding="utf-8")
    assert "pub fn viz_signal_frame" in app, "нет правила: с каким кадром смешивается визуализация"
    assert "PlayerState::Paused" in app, "гашение не охватывает паузу"
    assert "pub fn silenced" in analysis, "визуализация не гаснет"


def test_the_panel_hides_search_and_icons(project_root: Path):
    """Поиск и иконки исчезают сразу, а панель едет плавно (R2, AC2, AC3)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "pub fn panel_ease" in app, "нет кривой хода панели"
    assert "pub fn library_header_visible" in app, "нет правила: видны ли поиск и иконки вкладок"
    assert "LIBRARY_HEADER_MIN_WIDTH" in app, "нет порога ширины, с которого шапка появляется"


def test_the_speed_menu_closes_smoothly(project_root: Path):
    """Меню скорости дорисовывается при закрытии, пункты не висят (R3, AC4)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "open || progress > 0.01" in app, "меню не дорисовывается при закрытии"
    assert "pub fn speed_menu_item_rect" in app, "нет правила положения пунктов меню"


def test_the_floor_has_no_amplitude_line(project_root: Path):
    """Внизу две сплошные волны, линии амплитуды нет (R4, AC5)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    viz = (project_root / "src" / "viz.rs").read_text(encoding="utf-8")
    assert "pub fn floor_shapes" in app, "пол не собран из фигур — две волны не проверить"
    assert "pub fn wave_ribbon" in viz, "нет белой волны — ленты сигнала"
    assert "Светящаяся линия пола под полосами" not in app, "в полу осталась линия амплитуды"


def test_the_oscillogram_has_no_envelope(project_root: Path):
    """Вверху осцилограмма: белые столбики без огибающей амплитуды (R4, AC5)."""
    viz = (project_root / "src" / "viz.rs").read_text(encoding="utf-8")
    assert "pub fn draw_waveform" in viz, "нет осцилограммы"
    body = viz.split("pub fn draw_waveform")[1].split("\npub fn ")[0]
    assert "lower_envelope" not in body, "в осцилограмме осталась огибающая амплитуды"
    assert "palette.accent" not in body, "в осцилограмме осталась акцентная линия"


def test_the_accent_pair_follows_the_cover(binary: Path, project_root: Path):
    """Акцент и сопутствующий цвет следуют за обложкой и остаются заметными
    (R5, AC6)."""
    report = json.loads(
        subprocess_run(binary, "--palette", str(project_root / "tests" / "fixtures" / "cover.png"))
    )
    assert "accent_secondary" in report, "в отчёте --palette нет сопутствующего цвета"
    assert report["accent"] != report["accent_secondary"], "цвета совпали — градиент не читается"
    assert report["accent_contrast_with_background"] >= 3.0, (
        f"акцент по обложке почти не виден: контраст {report['accent_contrast_with_background']}"
    )
    plain = json.loads(
        subprocess_run(binary, "--palette", str(project_root / "tests" / "fixtures" / "plain.png"))
    )
    assert plain["accent_contrast_with_background"] >= 3.0, (
        f"на серой обложке акцент почти не виден: контраст {plain['accent_contrast_with_background']}"
    )


def test_the_cover_is_shown_whole_inside_the_disc(project_root: Path):
    """Диск прежнего размера, картинка — круг с меньшим срезом (R6, AC7).

    Размер диска владелец потом попросил увеличить («увеличь его диаметр
    просто»), поэтому проверка переписана под новый размер: срез картинки
    остался прежним.
    """
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "pub const COVER_DISC_RATIO: f32 = 0.9" in app, "диск не увеличен"
    assert "disc_mesh" in app, "картинка обложки перестала быть кругом"
    assert "contain_in_disc_uv" not in app, "картинка обложки всё ещё вписана по диагонали"
    assert "render::full_uv()" in app, "картинка обложки рисуется не целиком"


def test_the_player_still_answers(binary: Path):
    """Плеер отвечает без дисплея и ничего не сломал (R7, AC8)."""
    result = run_binary(binary, "--version")
    assert result.returncode == 0, result.stderr


def subprocess_run(binary: Path, *args: str) -> str:
    """Запустить бинарь и вернуть его stdout (JSON)."""
    result = run_binary(binary, *args)
    assert result.returncode == 0, result.stderr
    return result.stdout
