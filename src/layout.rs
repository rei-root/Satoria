//! Адаптивная компоновка: брейкпоинты и размеры блоков.
//!
//! Требование R4: широкое окно — обложка слева, информация и визуализация
//! справа; среднее — отступы и детали сокращаются; узкое — вертикальная
//! композиция. Горизонтального переполнения не допускается.

use egui::Vec2;

/// Ширина окна, с которой начинается широкая компоновка.
pub const WIDE_MIN_WIDTH: f32 = 1080.0;
/// Ширина окна, с которой начинается средняя компоновка.
pub const MEDIUM_MIN_WIDTH: f32 = 720.0;
/// Минимальная ширина окна: ниже неё окно не сжимается.
pub const MIN_WINDOW_WIDTH: f32 = 420.0;
/// Минимальная высота окна.
pub const MIN_WINDOW_HEIGHT: f32 = 380.0;

/// Компоновка по ширине окна.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Breakpoint {
    /// Обложка слева, информация и визуализация справа.
    Wide,
    /// Уплотнённая компоновка, часть деталей скрыта.
    Medium,
    /// Вертикальная компоновка.
    Narrow,
}

impl Breakpoint {
    /// Название компоновки для подписей.
    pub fn label(self) -> &'static str {
        match self {
            Breakpoint::Wide => "широкая",
            Breakpoint::Medium => "средняя",
            Breakpoint::Narrow => "узкая",
        }
    }
}

/// Брейкпоинт по ширине окна.
pub fn breakpoint(width: f32) -> Breakpoint {
    if width >= WIDE_MIN_WIDTH {
        Breakpoint::Wide
    } else if width >= MEDIUM_MIN_WIDTH {
        Breakpoint::Medium
    } else {
        Breakpoint::Narrow
    }
}

/// Размеры блоков компоновки.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutMetrics {
    /// Сторона обложки в пикселях.
    pub cover_size: f32,
    /// Отступ между блоками.
    pub spacing: f32,
    /// Показывать ли боковую панель библиотеки.
    pub show_side_panel: bool,
    /// Показывать ли подпись скорости воспроизведения.
    pub show_speed_control: bool,
    /// Число полос спектра.
    pub spectrum_bands: usize,
}

/// Метрики компоновки для окна и доступной области.
pub fn metrics(breakpoint: Breakpoint, available: Vec2) -> LayoutMetrics {
    match breakpoint {
        Breakpoint::Wide => LayoutMetrics {
            cover_size: (available.y * 0.62).clamp(220.0, 520.0),
            spacing: 28.0,
            show_side_panel: true,
            show_speed_control: true,
            spectrum_bands: 64,
        },
        Breakpoint::Medium => LayoutMetrics {
            cover_size: (available.y * 0.5).clamp(170.0, 340.0),
            spacing: 18.0,
            show_side_panel: false,
            show_speed_control: false,
            spectrum_bands: 48,
        },
        Breakpoint::Narrow => LayoutMetrics {
            cover_size: (available.x * 0.72).clamp(140.0, 320.0),
            spacing: 12.0,
            show_side_panel: false,
            show_speed_control: false,
            spectrum_bands: 32,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breakpoints_split_by_width() {
        assert_eq!(breakpoint(1400.0), Breakpoint::Wide);
        assert_eq!(breakpoint(WIDE_MIN_WIDTH), Breakpoint::Wide);
        assert_eq!(breakpoint(WIDE_MIN_WIDTH - 1.0), Breakpoint::Medium);
        assert_eq!(breakpoint(MEDIUM_MIN_WIDTH), Breakpoint::Medium);
        assert_eq!(breakpoint(MEDIUM_MIN_WIDTH - 1.0), Breakpoint::Narrow);
        assert_eq!(breakpoint(320.0), Breakpoint::Narrow);
    }

    #[test]
    fn wide_layout_keeps_side_panel_and_more_bands() {
        let wide = metrics(Breakpoint::Wide, Vec2::new(1400.0, 900.0));
        let narrow = metrics(Breakpoint::Narrow, Vec2::new(420.0, 800.0));
        assert!(wide.show_side_panel);
        assert!(!narrow.show_side_panel);
        assert!(wide.spectrum_bands > narrow.spectrum_bands);
    }

    #[test]
    fn cover_size_fits_available_space() {
        let narrow = metrics(Breakpoint::Narrow, Vec2::new(420.0, 800.0));
        assert!(narrow.cover_size <= 420.0, "обложка шире окна");
        let wide = metrics(Breakpoint::Wide, Vec2::new(1100.0, 600.0));
        assert!(wide.cover_size <= 600.0);
    }

    #[test]
    fn cover_size_never_collapses() {
        for bp in [Breakpoint::Wide, Breakpoint::Medium, Breakpoint::Narrow] {
            let m = metrics(bp, Vec2::new(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT));
            assert!(m.cover_size >= 140.0);
        }
    }
}
