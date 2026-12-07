"""Состояние плеера, качество и разбор аргументов — R7, R15, R16."""

from __future__ import annotations

from conftest import cargo_test


def test_quality_reduces_fps_and_particles(project_root):
    """Адаптивное качество снижает частоту кадров и плотность частиц (R15)."""
    cargo_test(project_root, "state::tests::quality_reduces_fps_and_particles")


def test_spectrum_bands_shrink_with_quality(project_root):
    """При просадке кадров спектр становится короче (R15)."""
    cargo_test(project_root, "state::tests::spectrum_bands_shrink_with_quality")


def test_command_line_parsing(project_root):
    """Аргументы командной строки разбираются предсказуемо (R16, R13)."""
    cargo_test(project_root, "cli::tests::unknown_argument_is_an_error")


def test_source_contract_is_stable(project_root):
    """Контракт источника музыки объявлен (R14)."""
    cargo_test(project_root, "source::tests::local_source_reports_its_name")
