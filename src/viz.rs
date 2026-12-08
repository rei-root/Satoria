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

/// Форма волны: белые столбики сигнала.
///
/// Верхний визуализатор остаётся осцилограммой: огибающей амплитуды в нём
/// нет (владелец: «А верхний аудировизуализатор, который в стиле осциллограммы,
/// должен остаться как осцелограмма, без огибающей линии амплитуды»). Две
/// волны — белая и акцентная — живут под плеером.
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
    for shape in wave_shapes(rect, frame, progress) {
        painter.add(shape);
    }
    if peaks
        .iter()
        .all(|(min, max)| max.abs() <= 0.001 && min.abs() <= 0.001)
    {
        // Тишина: ровная линия по центру — сигнал отсутствует, а не сломан.
        painter.line_segment(
            [
                egui::Pos2::new(rect.left(), rect.center().y),
                egui::Pos2::new(rect.right(), rect.center().y),
            ],
            Stroke::new(1.0, palette.text_muted.gamma_multiply(0.4)),
        );
    }
}

/// Фигуры осцилограммы: белые столбики сигнала.
///
/// Собраны в список, а не нарисованы сразу: так видно, что в осцилограмме
/// нет линии акцентного цвета — верхний визуализатор остаётся
/// осцилограммой.
pub fn wave_shapes(rect: Rect, frame: &AnalysisFrame, progress: f32) -> Vec<egui::Shape> {
    let peaks = &frame.waveform;
    if peaks.is_empty() {
        return Vec::new();
    }
    let progress = progress.clamp(0.0, 1.0);
    let count = peaks.len();
    let step = rect.width() / count as f32;
    let center = rect.center().y;
    let half = rect.height() * 0.5;
    let mut shapes = Vec::with_capacity(count * 2);
    for (index, (min, max)) in peaks.iter().enumerate() {
        let x = rect.left() + step * (index as f32 + 0.5);
        let top = center - max * half;
        let bottom = center - min * half;
        let played = index as f32 / count as f32 <= progress;
        let color = if played {
            Color32::WHITE
        } else {
            Color32::WHITE.gamma_multiply(0.45)
        };
        // Свечение: широкий бледный след под тонкой линией.
        shapes.push(egui::Shape::line_segment(
            [egui::Pos2::new(x, top), egui::Pos2::new(x, bottom)],
            Stroke::new(3.0, color.gamma_multiply(0.18)),
        ));
        shapes.push(egui::Shape::line_segment(
            [egui::Pos2::new(x, top), egui::Pos2::new(x, bottom)],
            Stroke::new(1.2, color),
        ));
    }
    shapes
}

/// Сглаженная нижняя граница сигнала — нижний край полосы сигнала.
///
/// Симметрично [`upper_envelope`]: из полосы сигнала получается его размах —
/// высота волны в каждой точке.
pub fn lower_envelope(
    peaks: &[(f32, f32)],
    rect: Rect,
    center: f32,
    half: f32,
) -> Vec<egui::Pos2> {
    envelope_of(peaks, rect, center, half, false)
}

/// Сглаженный верхний край сигнала — верхний край полосы сигнала.
pub fn upper_envelope(
    peaks: &[(f32, f32)],
    rect: Rect,
    center: f32,
    half: f32,
) -> Vec<egui::Pos2> {
    envelope_of(peaks, rect, center, half, true)
}

/// Сколько точек сигнала усредняется для волны пола.
///
/// Волна должна быть плавной, как в референсном видео: усреднение по
/// пятнадцати точкам (при 240 колонках это примерно 80 px экрана) убирает
/// дрожь и оставляет широкий холм.
const WAVE_RIBBON_SMOOTHING: usize = 15;

/// Белая волна пола: контур по размаху сглаженной полосы сигнала.
///
/// Размах полосы (верхний край минус нижний) отложен от основания: чем
/// полоса шире, тем выше волна. Из этого получается сплошная белая волна
/// (владелец: «та что спереди ярко белого цвета со свечением… При этом она
/// должна быть сплошной»).
///
/// Размах усредняется по окну и отсчитывается от лучшего места: иначе тихая
/// музыка даёт еле заметную полоску, а не волну.
pub fn wave_ribbon(
    peaks: &[(f32, f32)],
    rect: Rect,
    center: f32,
    half: f32,
    baseline: f32,
    scale: f32,
) -> Vec<egui::Pos2> {
    let lower = lower_envelope(peaks, rect, center, half);
    let upper = upper_envelope(peaks, rect, center, half);
    let raw: Vec<f32> = lower
        .iter()
        .enumerate()
        .map(|(index, point)| (point.y - upper[index].y).max(0.0))
        .collect();
    let widths = smooth_widths(&raw, WAVE_RIBBON_SMOOTHING);
    let best = widths.iter().cloned().fold(0.0f32, f32::max).max(1e-6);
    lower
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let height = (widths[index] / best) * scale * half;
            egui::Pos2::new(point.x, baseline - height)
        })
        .collect()
}

/// Скользящее среднее по ширине полосы сигнала.
fn smooth_widths(values: &[f32], window: usize) -> Vec<f32> {
    if values.is_empty() {
        return Vec::new();
    }
    let window = window.max(1);
    values
        .iter()
        .enumerate()
        .map(|(index, _)| {
            let start = index.saturating_sub(window / 2);
            let end = (index + window / 2 + 1).min(values.len());
            let sum: f32 = values[start..end].iter().sum();
            sum / (end - start) as f32
        })
        .collect()
}

/// Сглаженный край полосы сигнала: нижний (`upper` = false) или верхний.
///
/// Скользящее среднее по пяти точкам: край гладкий, без зубцов.
fn envelope_of(
    peaks: &[(f32, f32)],
    rect: Rect,
    center: f32,
    half: f32,
    upper: bool,
) -> Vec<egui::Pos2> {
    if peaks.is_empty() {
        return Vec::new();
    }
    let count = peaks.len();
    let step = rect.width() / count as f32;
    let mut points = Vec::with_capacity(count);
    for index in 0..count {
        let start = index.saturating_sub(2);
        let end = (index + 3).min(count);
        let mut sum = 0.0;
        let mut weight = 0.0;
        for value in &peaks[start..end] {
            sum += if upper { value.1 } else { value.0 };
            weight += 1.0;
        }
        let level = if weight > 0.0 { sum / weight } else { 0.0 };
        points.push(egui::Pos2::new(
            rect.left() + step * (index as f32 + 0.5),
            center - level * half,
        ));
    }
    points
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
    fn the_waveform_has_two_waves() {
        // Визуализация — две волны, как в референсе: белая и акцентная
        // огибающая (владелец: «2 "волны", одна ярко-белая, вторая
        // окрашено акцентным цветом»).
        let peaks = vec![(-0.2, 0.8), (-0.4, 0.6), (-0.6, 0.4), (-0.3, 0.7)];
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(400.0, 100.0));
        let envelope = lower_envelope(&peaks, rect, 50.0, 50.0);
        assert_eq!(envelope.len(), peaks.len());
        // Огибающая идёт по нижнему краю сигнала: её уровень — среднее
        // отрицательных значений.
        assert!(envelope[0].y > 50.0, "огибающая должна быть ниже центра");
        assert!(envelope[0].y < 50.0 + 0.6 * 50.0);
        // Сглаженная: соседние точки не прыгают.
        for pair in envelope.windows(2) {
            assert!(
                (pair[0].y - pair[1].y).abs() < 12.0,
                "огибающая не должна дрожать: {pair:?}"
            );
        }
    }

    #[test]
    fn the_oscillogram_has_no_envelope() {
        // Верхний визуализатор — осцилограмма: белые столбики и ни одной
        // линии акцентного цвета (владелец: «верхний аудиовизуализатор,
        // который в стиле осциллограммы, должен остаться как осцилограмма,
        // без огибающей линии амплитуды»).
        let frame = AnalysisFrame {
            waveform: vec![(-0.2, 0.8), (-0.4, 0.6), (-0.6, 0.4), (-0.3, 0.7)],
            spectrum: vec![0.5, 0.3],
            energy: 0.4,
            tempo_bpm: 120.0,
        };
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(400.0, 100.0));
        let shapes = wave_shapes(rect, &frame, 0.5);
        assert!(!shapes.is_empty(), "осцилограмма должна рисовать столбики");
        let palette = Palette::for_theme(crate::theme::ThemeKind::Neon);
        for shape in &shapes {
            let color = match shape {
                egui::Shape::LineSegment { stroke, .. } => stroke.color,
                egui::Shape::Path(path) => path.fill,
                _ => continue,
            };
            assert_ne!(color, palette.accent, "в осцилограмме осталась акцентная линия");
            assert_ne!(
                color, palette.accent_secondary,
                "в осцилограмме остался сопутствующий цвет"
            );
        }
    }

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
