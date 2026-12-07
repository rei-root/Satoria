"""Палитра, темы и контраст — требования R1, R8, R9, R16."""

from __future__ import annotations

from conftest import cargo_test


def test_palette_text_contrast_meets_wcag_aa(project_root):
    """Во всех темах текст и акцент читаются на фоне (R9, R16)."""
    cargo_test(project_root, "theme::tests::palette_text_contrast_meets_wcag_aa")


def test_ensure_contrast_raises_ratio_to_threshold(project_root):
    """Слабый цвет автоматически доводится до порога контраста (R9)."""
    cargo_test(project_root, "theme::tests::ensure_contrast_raises_ratio_to_threshold")


def test_accent_from_pixels_follows_dominant_hue(project_root):
    """Авто-акцент по обложке берёт доминирующий цвет и не теряется на фоне (R8, R9)."""
    cargo_test(project_root, "theme::tests::accent_from_pixels_follows_dominant_hue")


def test_text_on_accent_picks_readable_variant(project_root):
    """На акценте выбирается читаемый цвет текста (R9)."""
    cargo_test(project_root, "theme::tests::text_on_accent_picks_readable_variant")


def test_accent_is_readable_on_panels(project_root):
    """Акцент по обложке читается и на панели: не ниже 4.5:1 (R7, R9)."""
    cargo_test(project_root, "theme::tests::accent_is_readable_on_panels")


def test_panel_surface_is_lighter_than_background(project_root):
    """Панель светлее фона — на ней акцент и текст darker (R9)."""
    cargo_test(project_root, "theme::tests::panel_surface_is_lighter_than_background")
