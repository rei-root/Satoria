//! Собственные иконки интерфейса.
//!
//! Иконки рисуются векторами через `Painter`: это дешевле шрифта с иконками
//! и не тянет зависимостей. Требование R12: иконки свои, а не сторонние.

use egui::{Color32, Painter, Pos2, Stroke, Vec2};

/// Значок интерфейса.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// Воспроизведение.
    Play,
    /// Пауза.
    Pause,
    /// Предыдущий трек.
    Previous,
    /// Следующий трек.
    Next,
    /// Перемешивание.
    Shuffle,
    /// Повтор.
    Repeat,
    /// Громкость.
    Volume,
    /// Выключенный звук.
    VolumeMuted,
    /// Открыть файл.
    Folder,
    /// Диск: пустое состояние библиотеки.
    Disc,
    /// Режим «волна».
    Wave,
    /// Режим «спектр».
    Spectrum,
    /// Режим «пульс».
    Pulse,
    /// Смена темы.
    Palette,
}

/// Нарисовать иконку в центре `center` размером `size`.
pub fn draw(painter: &Painter, center: Pos2, size: f32, icon: Icon, color: Color32) {
    let stroke = Stroke::new((size * 0.09).max(1.0), color);
    let half = size * 0.5;
    match icon {
        Icon::Play => {
            let points = vec![
                Pos2::new(center.x - half * 0.7, center.y - half),
                Pos2::new(center.x + half, center.y),
                Pos2::new(center.x - half * 0.7, center.y + half),
            ];
            painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
        }
        Icon::Pause => {
            let bar = size * 0.26;
            let gap = size * 0.18;
            painter.rect_filled(
                egui::Rect::from_min_size(
                    Pos2::new(center.x - gap - bar * 0.5, center.y - half),
                    Vec2::new(bar, size),
                ),
                egui::CornerRadius::same(2),
                color,
            );
            painter.rect_filled(
                egui::Rect::from_min_size(
                    Pos2::new(center.x + gap - bar * 0.5, center.y - half),
                    Vec2::new(bar, size),
                ),
                egui::CornerRadius::same(2),
                color,
            );
        }
        Icon::Previous | Icon::Next => {
            let forward = icon == Icon::Next;
            let direction = if forward { 1.0 } else { -1.0 };
            let tip = center.x + direction * half * 0.9;
            let base = center.x - direction * half * 0.25;
            let points = vec![
                Pos2::new(tip, center.y),
                Pos2::new(base - direction * size * 0.28, center.y - half * 0.85),
                Pos2::new(base - direction * size * 0.28, center.y + half * 0.85),
            ];
            painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
            let bar_x = if forward {
                center.x + half * 0.75
            } else {
                center.x - half * 0.95
            };
            painter.rect_filled(
                egui::Rect::from_min_size(
                    Pos2::new(bar_x, center.y - half * 0.85),
                    Vec2::new(size * 0.14, size * 1.7),
                ),
                egui::CornerRadius::same(2),
                color,
            );
        }
        Icon::Shuffle => {
            let width = size * 0.9;
            let left = center.x - half;
            let right = center.x + half;
            painter.line_segment(
                [Pos2::new(left, center.y - half * 0.6), Pos2::new(right, center.y + half * 0.6)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(left, center.y + half * 0.6), Pos2::new(right, center.y - half * 0.6)],
                stroke,
            );
            arrow_head(painter, Pos2::new(right, center.y + half * 0.6), size * 0.3, color);
            arrow_head(painter, Pos2::new(right, center.y - half * 0.6), size * 0.3, color);
        }
        Icon::Repeat => {
            let radius = half * 0.72;
            painter.circle_stroke(center, radius, stroke);
            painter.line_segment(
                [
                    Pos2::new(center.x + radius * 0.2, center.y - radius),
                    Pos2::new(center.x + radius * 0.9, center.y - radius),
                ],
                stroke,
            );
            arrow_head(
                painter,
                Pos2::new(center.x + radius * 0.75, center.y - radius),
                size * 0.28,
                color,
            );
        }
        Icon::Volume | Icon::VolumeMuted => {
            let speaker = vec![
                Pos2::new(center.x - half * 0.9, center.y - half * 0.28),
                Pos2::new(center.x - half * 0.35, center.y - half * 0.28),
                Pos2::new(center.x + half * 0.05, center.y - half * 0.75),
                Pos2::new(center.x + half * 0.05, center.y + half * 0.75),
                Pos2::new(center.x - half * 0.35, center.y + half * 0.28),
                Pos2::new(center.x - half * 0.9, center.y + half * 0.28),
            ];
            painter.add(egui::Shape::convex_polygon(speaker, color, Stroke::NONE));
            if icon == Icon::Volume {
                for index in 0..2 {
                    let radius = half * (0.45 + index as f32 * 0.32);
                    painter.circle_stroke(
                        Pos2::new(center.x - half * 0.1, center.y),
                        radius,
                        Stroke::new(stroke.width * 0.8, color),
                    );
                }
            } else {
                painter.line_segment(
                    [
                        Pos2::new(center.x + half * 0.3, center.y - half * 0.4),
                        Pos2::new(center.x + half * 0.9, center.y + half * 0.4),
                    ],
                    stroke,
                );
            }
        }
        Icon::Folder => {
            let points = vec![
                Pos2::new(center.x - half, center.y - half * 0.55),
                Pos2::new(center.x - half * 0.2, center.y - half * 0.55),
                Pos2::new(center.x, center.y - half * 0.15),
                Pos2::new(center.x + half, center.y - half * 0.15),
                Pos2::new(center.x + half, center.y + half * 0.65),
                Pos2::new(center.x - half, center.y + half * 0.65),
            ];
            painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
        }
        Icon::Disc => {
            painter.circle_stroke(center, half * 0.85, stroke);
            painter.circle_filled(center, half * 0.22, color);
        }
        Icon::Wave => {
            let mut previous = None;
            for index in 0..12 {
                let t = index as f32 / 11.0;
                let x = center.x - half + size * t;
                let y = center.y + (t * std::f32::consts::TAU * 1.5).sin() * half * 0.6;
                let point = Pos2::new(x, y);
                if let Some(previous) = previous {
                    painter.line_segment([previous, point], stroke);
                }
                previous = Some(point);
            }
        }
        Icon::Spectrum => {
            let heights = [0.35f32, 0.7, 0.45, 0.95, 0.55, 0.3];
            let step = size / heights.len() as f32;
            for (index, height) in heights.iter().enumerate() {
                let x = center.x - half + step * index as f32;
                painter.rect_filled(
                    egui::Rect::from_min_size(
                        Pos2::new(x, center.y + half - size * height),
                        Vec2::new(step * 0.55, size * height),
                    ),
                    egui::CornerRadius::same(1),
                    color,
                );
            }
        }
        Icon::Pulse => {
            let points = [
                Pos2::new(center.x - half, center.y),
                Pos2::new(center.x - half * 0.4, center.y),
                Pos2::new(center.x - half * 0.2, center.y - half * 0.8),
                Pos2::new(center.x, center.y + half * 0.8),
                Pos2::new(center.x + half * 0.2, center.y - half * 0.4),
                Pos2::new(center.x + half * 0.4, center.y),
                Pos2::new(center.x + half, center.y),
            ];
            for pair in points.windows(2) {
                painter.line_segment([pair[0], pair[1]], stroke);
            }
        }
        Icon::Palette => {
            painter.circle_stroke(center, half * 0.85, stroke);
            painter.circle_filled(
                Pos2::new(center.x - half * 0.3, center.y - half * 0.3),
                half * 0.18,
                color,
            );
            painter.circle_filled(
                Pos2::new(center.x + half * 0.3, center.y - half * 0.1),
                half * 0.14,
                color,
            );
            painter.circle_filled(
                Pos2::new(center.x - half * 0.1, center.y + half * 0.35),
                half * 0.12,
                color,
            );
        }
    }
}

/// Стрелка «угол» для иконок со стрелками.
fn arrow_head(painter: &Painter, tip: Pos2, size: f32, color: Color32) {
    let points = vec![
        Pos2::new(tip.x, tip.y),
        Pos2::new(tip.x - size, tip.y - size * 0.5),
        Pos2::new(tip.x - size, tip.y + size * 0.5),
    ];
    painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_draws_without_panic() {
        let ctx = egui::Context::default();
        let painter = Painter::new(
            ctx,
            egui::LayerId::background(),
            egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 100.0)),
        );
        let icons = [
            Icon::Play,
            Icon::Pause,
            Icon::Previous,
            Icon::Next,
            Icon::Shuffle,
            Icon::Repeat,
            Icon::Volume,
            Icon::VolumeMuted,
            Icon::Folder,
            Icon::Disc,
            Icon::Wave,
            Icon::Spectrum,
            Icon::Pulse,
            Icon::Palette,
        ];
        for icon in icons {
            draw(&painter, Pos2::new(50.0, 50.0), 24.0, icon, Color32::WHITE);
        }
    }
}
