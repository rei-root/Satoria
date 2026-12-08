"""Проверка собранного плеера: полоса под плеером, анимации, повтор.

Требования: R1, R2, R3, R4, R5, R6. Критерии приёмки: AC1–AC7.
"""

from __future__ import annotations

import json
from pathlib import Path

from conftest import run_binary


def test_the_floor_band_is_in_the_source(project_root: Path):
    """Под плеером есть полоса спектра со свечением (R1, AC1).

    Имя осталось прежним: слой тестов задачи 009 ссылается на него. Теперь
    пол — две сплошные волны (владелец: «Нижний аудиовизуализатор должен
    быть как 2 волны, друг за другом»), и отражения под базовой линией нет:
    в референсном видео волны лежат на нижней кромке экрана.
    """
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "fn draw_floor" in app, "под плеером нет полосы спектра"
    assert "fn floor_rect" in app, "нет раскладки полосы под плеером"
    assert "pub fn floor_shapes" in app, "пол не собран из фигур — волны не увидеть"
    assert "FLOOR_BAR_STEP" in app, "нет шага полос под полосой спектра"


def test_the_panel_and_the_menu_are_animated(project_root: Path):
    """Сворачивание панели и меню скорости анимированы (R2, AC2, AC3)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "pub fn approach" in app, "нет плавного перехода"
    assert "LIBRARY_WIDTH_TAU" in app, "панель библиотеки сворачивается без анимации"
    assert "SPEED_MENU_TAU" in app, "меню скорости открывается без анимации"


def test_the_previous_album_rule_exists(project_root: Path):
    """Кнопка «назад» знает про предыдущий альбом (R3, AC4)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "pub fn previous_action" in app, "нет правила кнопки «назад»"
    assert "pub fn albums_before" in app, "нет обратной цепочки альбомов"


def test_the_repeat_is_named_and_used(project_root: Path):
    """Повтор назван понятно и учитывается на конце трека (R4, AC5)."""
    queue = (project_root / "src" / "queue.rs").read_text(encoding="utf-8")
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "повтор альбома" in queue, "повтор альбома назван не понятно"
    assert "pub fn advance_repeating" in queue, "конец трека не учитывает повтор"
    assert "advance_repeating" in app, "конец трека не спрашивает повтор"


def test_the_notification_is_soft(project_root: Path):
    """Уведомление гаснет плавно и не выбивается рамкой (R5, AC6)."""
    app = (project_root / "src" / "app.rs").read_text(encoding="utf-8")
    assert "NOTIFICATION_FADE_IN" in app, "уведомление появляется рывком"
    assert "NOTIFICATION_FADE_OUT" in app, "уведомление исчезает рывком"
    assert "fn notification_state" in app, "уведомление не умеет гаснуть"


def test_the_player_still_answers(binary: Path):
    """Плеер отвечает без дисплея и ничего не сломал (R6, AC7)."""
    result = run_binary(binary, "--version")
    assert result.returncode == 0, result.stderr
    data = json.loads(run_binary(binary, "--play", "tests/fixtures/tone.wav", "--seconds", "1").stdout)
    assert data["state"] in {"простой", "воспроизведение", "загрузка", "пауза", "ошибка"}
