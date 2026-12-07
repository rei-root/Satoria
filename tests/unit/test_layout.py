"""Адаптивная компоновка — требование R4."""

from __future__ import annotations

from conftest import cargo_test


def test_breakpoints_split_by_width(project_root):
    """Ширина окна делит компоновку на широкую, среднюю и узкую (R4)."""
    cargo_test(project_root, "layout::tests::breakpoints_split_by_width")


def test_wide_layout_keeps_side_panel_and_more_bands(project_root):
    """В широкой компоновке больше элементов, в узкой — вертикальный состав (R4)."""
    cargo_test(project_root, "layout::tests::wide_layout_keeps_side_panel_and_more_bands")


def test_cover_size_never_collapses(project_root):
    """Обложка не схлопывается ни в одной компоновке (R4)."""
    cargo_test(project_root, "layout::tests::cover_size_never_collapses")
