"""Декоративный слой — требования R1, R10, R15."""

from __future__ import annotations

from conftest import cargo_test


def test_capacity_is_respected(project_root):
    """Число частиц не превышает вместимость слоя (R15)."""
    cargo_test(project_root, "particles::tests::capacity_is_respected")


def test_particles_stay_inside_rect(project_root):
    """Частицы не выходят за границы окна (R1)."""
    cargo_test(project_root, "particles::tests::particles_stay_inside_rect")


def test_alpha_fades_in_and_out(project_root):
    """Частица появляется и исчезает плавно (R10)."""
    cargo_test(project_root, "particles::tests::alpha_fades_in_and_out")


def test_same_seed_gives_same_layer(project_root):
    """Декоративный слой воспроизводим: одинаковое зерно — одинаковая картинка (R1)."""
    cargo_test(project_root, "particles::tests::same_seed_gives_same_layer")


def test_skipped_frame_does_not_shift_the_picture(project_root):
    """Пропущенный кадр не сдвигает частицы: движение идёт по времени (R5)."""
    cargo_test(project_root, "particles::tests::skipped_frame_does_not_shift_the_picture")
