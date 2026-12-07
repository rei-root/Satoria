"""Очередь воспроизведения — R7, R8."""

from __future__ import annotations

from conftest import cargo_test


def test_queue_plays_in_order(project_root):
    """Очередь выдаёт треки по порядку (R7)."""
    cargo_test(project_root, "queue::tests::queue_plays_in_order")


def test_repeat_all_wraps_around(project_root):
    """Повтор всей очереди возвращает к началу (R8)."""
    cargo_test(project_root, "queue::tests::repeat_all_wraps_around")


def test_repeat_one_stays_on_track(project_root):
    """Повтор одного трека не даёт уйти дальше (R8)."""
    cargo_test(project_root, "queue::tests::repeat_one_stays_on_track")


def test_repeat_cycles_through_modes(project_root):
    """Режимы повтора переключаются по кругу (R8)."""
    cargo_test(project_root, "queue::tests::repeat_cycles_through_modes")


def test_tracks_are_inserted_after_current(project_root):
    """Трек вставляется сразу после текущего (R7)."""
    cargo_test(project_root, "queue::tests::tracks_are_inserted_after_current")


def test_tracks_can_be_removed_and_moved(project_root):
    """Треки в очереди убираются и переставляются (R7)."""
    cargo_test(project_root, "queue::tests::tracks_can_be_removed_and_moved")


def test_shuffle_keeps_all_tracks_and_is_deterministic(project_root):
    """Перемешивание сохраняет состав очереди (R8)."""
    cargo_test(project_root, "queue::tests::shuffle_keeps_all_tracks_and_is_deterministic")
