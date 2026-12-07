//! Отрисовка визуализации: волна, спектр, пульс.
//!
//! Требования: R7 (три режима, реакция на реальный сигнал, замирание на паузе),
//! R16 (визуализация не перекрывает важную информацию).

use egui::{Color32, Painter, Rect, Stroke, Vec2};

use crate::audio::analysis::AnalysisFrame;
use crate::theme::Palette;

/// Прямая линия: сигнала нет — волна ровная.
pub fn draw_flat(painter: &Painter, rect: Rect, palette: &Palette) {
    painter.line_segment(
        [
            egui::Pos2::new(rect.left(), rect.center().y),
            egui::Pos2::new(rect.right(), rect.center().y),
        ],
        Stroke::new(1.2, palette.text_muted.gamma_multiply(0.45)),
    );
}

/// Форма волны: тонкие вертикальные линии, пройденная часть — акцентом.
pub fn draw_waveform(
    painter: &Painter,
    rect: Rect,
    frame: &AnalysisFrame,
    progress: f32,
    palette: &Palette,
) {
    let peaks = &frame.waveform;
    if peaks.is_empty() {
        // Сигнала нет — ровная линия по центру, а не пустая панель.
        painter.line_segment(
            [
                egui::Pos2::new(rect.left(), rect.center().y),
                egui::Pos2::new(rect.right(), rect.center().y),
            ],
            Stroke::new(1.0, palette.text_muted.gamma_multiply(0.4)),
        );
        return;
    }
    let progress = progress.clamp(0.0, 1.0);
    let count = peaks.len();
    let step = rect.width() / count as f32;
    let center = rect.center().y;
    let half = rect.height() * 0.5;
    let mut silent = true;
    for (index, (min, max)) in peaks.iter().enumerate() {
        let x = rect.left() + step * (index as f32 + 0.5);
        let top = center - max * half;
        let bottom = center - min * half;
        if max.abs() > 0.001 || min.abs() > 0.001 {
            silent = false;
        }
        let played = index as f32 / count as f32 <= progress;
        let color = if played {
            palette.accent
        } else {
            palette.text_muted.gamma_multiply(0.55)
        };
        painter.line_segment(
            [egui::Pos2::new(x, top), egui::Pos2::new(x, bottom)],
            Stroke::new(1.2, color),
        );
    }
    if silent {
        // Тишина: ровная линия по центру — сигнал отсутствует, а не сломан.
        painter.line_segment(
            [
                egui::Pos2::new(rect.left(), center),
                egui::Pos2::new(rect.right(), center),
            ],
            Stroke::new(1.0, palette.text_muted.gamma_multiply(0.4)),
        );
    }
}

/// Спектр: столбцы с плавным переходом акцента от розового к фиолетовому.
pub fn draw_spectrum(
    painter: &Painter,
    rect: Rect,
    frame: &AnalysisFrame,
    bands: usize,
    palette: &Palette,
) {
    let spectrum = &frame.spectrum;
    if spectrum.is_empty() {
        return;
    }
    let count = bands.min(spectrum.len()).max(1);
    let step = rect.width() / count as f32;
    let bar_width = (step * 0.62).max(1.0);
    for index in 0..count {
        let value = spectrum[index].clamp(0.02, 1.0);
        let height = rect.height() * value;
        let x = rect.left() + step * index as f32;
        let bar = Rect::from_min_size(
            egui::Pos2::new(x, rect.bottom() - height),
            Vec2::new(bar_width, height),
        );
        let mix = index as f32 / count.max(1) as f32;
        let color = palette.accent.lerp_to_gamma(palette.accent_secondary, mix);
        painter.rect_filled(
            bar,
            egui::CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0xD0),
        );
        painter.rect_filled(
            Rect::from_min_size(
                egui::Pos2::new(bar.min.x, bar.max.y - 2.0),
                Vec2::new(bar.width(), 2.0),
            ),
            egui::CornerRadius::ZERO,
            palette.text,
        );
    }
}

/// Минимальный пульс: спокойная волна, реагирующая на энергию сигнала.
pub fn draw_pulse(
    painter: &Painter,
    rect: Rect,
    time: f32,
    energy: f32,
    palette: &Palette,
) {
    let steps = 120;
    let amplitude = rect.height() * (0.10 + energy * 0.35);
    let mut points = Vec::with_capacity(steps + 1);
    for index in 0..=steps {
        let t = index as f32 / steps as f32;
        let x = rect.left() + rect.width() * t;
        let phase = t * std::f32::consts::TAU * 1.5 + time * 1.6;
        let y = rect.center().y - (phase.sin() * 0.6 + (phase * 2.3).sin() * 0.4) * amplitude;
        points.push(egui::Pos2::new(x, y));
    }
    for pair in points.windows(2) {
        painter.line_segment([pair[0], pair[1]], Stroke::new(1.6, palette.accent));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draw_functions_do_not_panic_on_empty_frame() {
        let ctx = egui::Context::default();
        let painter = Painter::new(
            ctx,
            egui::LayerId::background(),
            egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(100.0, 100.0)),
        );
        let frame = AnalysisFrame::default();
        let palette = Palette::for_theme(crate::theme::ThemeKind::Neon);
        let rect = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(100.0, 40.0));
        draw_waveform(&painter, rect, &frame, 0.5, &palette);
        draw_spectrum(&painter, rect, &frame, 32, &palette);
        draw_pulse(&painter, rect, 0.0, 0.0, &palette);
    }
}
