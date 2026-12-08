//! Палитра, темы и проверка контраста.
//!
//! Требования: R1 (тёмная база, точечный акцент), R8 (сменяемые темы),
//! R9 (контраст текста не ниже 4.5:1, коррекция авто-акцента).

use egui::Color32;

/// Фон приложения — почти чёрный, всегда.
pub const VOID_BLACK: Color32 = Color32::from_rgb(0x08, 0x07, 0x0C);
/// Панели и поверхности.
pub const DARK_GRAPHITE: Color32 = Color32::from_rgb(0x15, 0x12, 0x1B);
/// Вторичные области и hover.
pub const SOFT_CHARCOAL: Color32 = Color32::from_rgb(0x29, 0x26, 0x34);
/// Главный акцент базовой темы.
pub const NEON_PINK: Color32 = Color32::from_rgb(0xF0, 0x4B, 0xD8);
/// Вторичный акцент базовой темы.
pub const CYBER_VIOLET: Color32 = Color32::from_rgb(0x9D, 0x62, 0xF2);
/// Слабые линии фона: холодный серо-лиловый.
pub const HUD_LINE: Color32 = Color32::from_rgb(0x51, 0x46, 0x5E);
/// Дорожка таймлайна: тёмный графитово-лиловый.
pub const TRACK: Color32 = Color32::from_rgb(0x28, 0x21, 0x2F);
/// Основной текст и иконки.
pub const SOFT_WHITE: Color32 = Color32::from_rgb(0xED, 0xEA, 0xF4);
/// Метаданные и вспомогательный текст.
pub const MUTED_GRAY: Color32 = Color32::from_rgb(0xA9, 0xA6, 0xB5);

/// Минимальный контраст текста к фону (WCAG AA).
pub const MIN_TEXT_CONTRAST: f32 = 4.5;
/// Минимальный контраст графики (прогресс, контуры) к фону (WCAG 1.4.11).
pub const MIN_GRAPHIC_CONTRAST: f32 = 3.0;

/// Цвет по оттенку, насыщенности и светлоте.
///
/// Ручной выбор цвета в настройках: оттенок и светлота — два ползунка, а
/// цвет из них собирается здесь.
pub fn hsl_color(hue: f32, saturation: f32, lightness: f32) -> Color32 {
    let hue = hue.rem_euclid(360.0);
    let saturation = saturation.clamp(0.0, 1.0);
    let lightness = lightness.clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let x = c * (1.0 - (((hue / 60.0) % 2.0) - 1.0).abs());
    let m = lightness - c / 2.0;
    let (r, g, b) = match (hue / 60.0) as u32 % 6 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color32::from_rgb(
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    )
}

/// Готовые акцентные цвета: их можно выбрать в настройках.
///
/// Четыре цвета тем и два рядом с ними — тот же набор, что и у тем, только
/// выбирается он напрямую, а не через тему.
pub const PRESET_ACCENTS: [Color32; 6] = [
    NEON_PINK,
    CYBER_VIOLET,
    Color32::from_rgb(0x4F, 0x9C, 0xFF),
    Color32::from_rgb(0x2E, 0xE6, 0xD6),
    Color32::from_rgb(0xFF, 0x5A, 0x5F),
    Color32::from_rgb(0xFF, 0x9A, 0x5A),
];

/// Варианты фиксированных тем.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeKind {
    /// Базовая чёрно-розовая.
    Neon,
    /// Синяя.
    Blue,
    /// Бирюзовая.
    Teal,
    /// Красная.
    Crimson,
}

impl ThemeKind {
    /// Все темы в порядке показа в переключателе.
    pub const ALL: [ThemeKind; 4] = [
        ThemeKind::Neon,
        ThemeKind::Blue,
        ThemeKind::Teal,
        ThemeKind::Crimson,
    ];

    /// Название темы в интерфейсе.
    pub fn label(self) -> &'static str {
        match self {
            ThemeKind::Neon => "Неон",
            ThemeKind::Blue => "Синяя",
            ThemeKind::Teal => "Бирюза",
            ThemeKind::Crimson => "Красная",
        }
    }

    /// Имя темы для сохранения настроек.
    pub fn name(self) -> &'static str {
        match self {
            ThemeKind::Neon => "Neon",
            ThemeKind::Blue => "Blue",
            ThemeKind::Teal => "Teal",
            ThemeKind::Crimson => "Crimson",
        }
    }

    /// Тема по имени (из сохранённых настроек).
    pub fn from_name(name: &str) -> Option<Self> {
        ThemeKind::ALL
            .into_iter()
            .find(|kind| kind.name().eq_ignore_ascii_case(name))
    }

    /// Главный акцент темы.
    pub fn accent(self) -> Color32 {
        match self {
            ThemeKind::Neon => NEON_PINK,
            ThemeKind::Blue => Color32::from_rgb(0x4F, 0x9C, 0xFF),
            ThemeKind::Teal => Color32::from_rgb(0x2E, 0xE6, 0xD6),
            ThemeKind::Crimson => Color32::from_rgb(0xFF, 0x5A, 0x5F),
        }
    }

    /// Вторичный акцент темы.
    pub fn accent_secondary(self) -> Color32 {
        match self {
            ThemeKind::Neon => CYBER_VIOLET,
            ThemeKind::Blue => Color32::from_rgb(0x7C, 0x4D, 0xFF),
            ThemeKind::Teal => Color32::from_rgb(0x3A, 0x8B, 0xFF),
            ThemeKind::Crimson => Color32::from_rgb(0xFF, 0x9A, 0x5A),
        }
    }
}

/// Палитра интерфейса: цвета, из которых собирается всё окно.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// Фон окна.
    pub background: Color32,
    /// Полупрозрачная панель.
    pub surface: Color32,
    /// Вторичная поверхность и hover.
    pub surface_alt: Color32,
    /// Тонкая граница панелей.
    pub border: Color32,
    /// Дорожка таймлайна: тёмная основа под заполнением.
    pub track: Color32,
    /// Акцент: прогресс, активная кнопка, контур обложки.
    pub accent: Color32,
    /// Вторичный акцент: градиенты, декоративные элементы.
    pub accent_secondary: Color32,
    /// Основной текст.
    pub text: Color32,
    /// Метаданные и вспомогательный текст.
    pub text_muted: Color32,
    /// Тень под панелями.
    pub shadow: Color32,
}

impl Palette {
    /// Палитра, приглушённая до заданной прозрачности.
    ///
    /// Панель библиотеки гаснет, когда её сворачивают: обложки и названия не
    /// должны оставаться в узкой полосе (владелец: «при скрывании на
    /// небольшое время остается видно обложки и названия треков и альбомов»).
    pub fn faded(&self, opacity: f32) -> Self {
        let opacity = opacity.clamp(0.0, 1.0);
        let fade = |color: Color32| -> Color32 {
            Color32::from_rgba_unmultiplied(
                color.r(),
                color.g(),
                color.b(),
                (color.a() as f32 * opacity) as u8,
            )
        };
        Self {
            background: fade(self.background),
            surface: fade(self.surface),
            surface_alt: fade(self.surface_alt),
            border: fade(self.border),
            track: fade(self.track),
            accent: fade(self.accent),
            accent_secondary: fade(self.accent_secondary),
            text: fade(self.text),
            text_muted: fade(self.text_muted),
            shadow: fade(self.shadow),
        }
    }

    /// Палитра фиксированной темы.
    ///
    /// Фон и текст не зависят от темы: тема меняет акценты, фон остаётся
    /// тёмным, а контраст текста — не ниже 4.5:1.
    pub fn for_theme(kind: ThemeKind) -> Self {
        let accent = kind.accent();
        let accent_secondary = kind.accent_secondary();
        Self {
            background: VOID_BLACK,
            surface: Color32::from_rgba_unmultiplied(0x15, 0x12, 0x1B, 0xB4),
            surface_alt: Color32::from_rgba_unmultiplied(0x29, 0x26, 0x34, 0xD9),
            border: Color32::from_rgba_unmultiplied(0x51, 0x46, 0x5E, 0x66),
            track: TRACK,
            accent,
            accent_secondary,
            text: SOFT_WHITE,
            text_muted: MUTED_GRAY,
            shadow: Color32::from_rgba_unmultiplied(0x00, 0x00, 0x00, 0x8C),
        }
    }

    /// Как панель выглядит на фоне: полупрозрачная поверхность поверх фона.
    ///
    /// Нужен, чтобы проверить контраст акцента: на панели он темнее, чем на
    /// чистом фоне.
    pub fn surface_on_background(&self) -> Color32 {
        let alpha = self.surface.a() as f32 / 255.0;
        let mix = |over: u8, under: u8| {
            (under as f32 + (over as f32 - under as f32) * alpha).round() as u8
        };
        Color32::from_rgb(
            mix(self.surface.r(), self.background.r()),
            mix(self.surface.g(), self.background.g()),
            mix(self.surface.b(), self.background.b()),
        )
    }
}

/// Относительная яркость цвета по WCAG.
pub fn relative_luminance(color: Color32) -> f32 {
    fn channel(value: u8) -> f32 {
        let s = value as f32 / 255.0;
        if s <= 0.039_28 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

/// Контраст двух цветов по WCAG: от 1.0 до 21.0.
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Смешивание цвета с белым или чёрным.
fn mix(color: Color32, target: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgb(
        lerp(color.r(), target.r()),
        lerp(color.g(), target.g()),
        lerp(color.b(), target.b()),
    )
}

/// Поднять контраст `fg` к фону `bg` до `min`.
///
/// Если контраст уже достаточен — цвет не меняется. Иначе цвет сдвигается к
/// белому (на тёмном фоне) или к чёрному (на светлом) до достижения порога.
pub fn ensure_contrast(fg: Color32, bg: Color32, min: f32) -> Color32 {
    if contrast_ratio(fg, bg) >= min {
        return fg;
    }
    let target = if relative_luminance(bg) < 0.5 {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    let mut best = fg;
    let mut best_ratio = contrast_ratio(fg, bg);
    for step in 1..=100 {
        let candidate = mix(fg, target, step as f32 / 100.0);
        let ratio = contrast_ratio(candidate, bg);
        if ratio > best_ratio {
            best_ratio = ratio;
            best = candidate;
        }
        if ratio >= min {
            return candidate;
        }
    }
    best
}

/// Текст на акценте: тот из чёрного и белого, что читается лучше.
pub fn text_on(accent: Color32) -> Color32 {
    let on_dark = contrast_ratio(Color32::WHITE, accent);
    let on_light = contrast_ratio(Color32::BLACK, accent);
    if on_dark >= on_light {
        Color32::WHITE
    } else {
        Color32::BLACK
    }
}

/// Акцент по обложке: доминирующий насыщенный цвет, пригодный для графики.
///
/// Отбор: цвет с наибольшим весом (насыщенность × яркость) в доминирующей
/// цветовой группе. Затем насыщенность поднимается до заметного уровня,
/// а контраст к фону доводится до 3.0 — иначе акцент потеряется на фоне.
///
/// Контраст доводится ПОСЛЕДНИМ: смешение с насыщенным цветом отменяло его,
/// и на серой обложке акцент выходил с контрастом 1,69 — почти невидимый
/// (владелец: «Просто делать так, что бы было все еще читаемо, даже если
/// обложка серая»).
pub fn accent_from_pixels(pixels: &[(u8, u8, u8)], background: Color32) -> Color32 {
    if pixels.is_empty() {
        return NEON_PINK;
    }
    let mut buckets = [0.0f32; 12];
    for (r, g, b) in pixels {
        let max = (*r).max(*g).max(*b) as f32;
        let min = (*r).min(*g).min(*b) as f32;
        let lightness = (max + min) / 2.0 / 255.0;
        if lightness < 0.08 || lightness > 0.96 {
            continue;
        }
        let saturation = (max - min) / 255.0 / (1.0 - (2.0 * lightness - 1.0).abs()).max(0.01);
        let weight = saturation * lightness;
        let hue = hue_of(*r, *g, *b);
        let index = (((hue + 15.0) / 30.0) as usize) % 12;
        buckets[index] += weight;
    }
    let (best_index, _) = buckets
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap_or((0, &0.0));
    let base = buckets[best_index];
    if base <= 0.0 {
        return NEON_PINK;
    }
    // Средний цвет доминирующей группы — с уже выбранной насыщенностью.
    let mut acc = (0.0f32, 0.0f32, 0.0f32);
    let mut weight_sum = 0.0f32;
    for (r, g, b) in pixels {
        let hue = hue_of(*r, *g, *b);
        let index = (((hue + 15.0) / 30.0) as usize) % 12;
        if index != best_index {
            continue;
        }
        let max = (*r).max(*g).max(*b) as f32;
        let min = (*r).min(*g).min(*b) as f32;
        let lightness = (max + min) / 2.0 / 255.0;
        let saturation = (max - min) / 255.0 / (1.0 - (2.0 * lightness - 1.0).abs()).max(0.01);
        let weight = saturation * lightness;
        acc.0 += *r as f32 * weight;
        acc.1 += *g as f32 * weight;
        acc.2 += *b as f32 * weight;
        weight_sum += weight;
    }
    if weight_sum <= 0.0 {
        return NEON_PINK;
    }
    let rgb = (
        (acc.0 / weight_sum).round() as u8,
        (acc.1 / weight_sum).round() as u8,
        (acc.2 / weight_sum).round() as u8,
    );
    let saturated = saturate(rgb, 0.55);
    let mixed = Color32::from_rgb(rgb.0, rgb.1, rgb.2).lerp_to_gamma(saturated, 0.65);
    ensure_contrast(mixed, background, MIN_GRAPHIC_CONTRAST)
}

/// Пара акцентов по обложке: основной и сопутствующий.
///
/// Сопутствующий цвет нужен градиентам — фоновым пятнам, кольцу вокруг
/// обложки, градиенту спектра. Если он остаётся от темы, подстройка под
/// обложку почти не видна: интерфейс выглядит прежним (владелец: «Так же
/// интерфейс не подстраивает акцентный цвет под обложку автоматически»).
pub fn accent_pair_from_pixels(pixels: &[(u8, u8, u8)], background: Color32) -> (Color32, Color32) {
    let accent = accent_from_pixels(pixels, background);
    let secondary = accent_secondary_from(accent);
    (accent, secondary)
}

/// Сопутствующий акцентный цвет: тот же оттенок, сдвинутый по кругу.
///
/// Сдвиг на 40 градусов даёт соседний цвет в той же гамме — градиент
/// остаётся цельным, но второй цвет уже не оттенок темы.
pub fn accent_secondary_from(accent: Color32) -> Color32 {
    rotate_hue(accent, 40.0)
}

/// Повернуть оттенок цвета на заданное число градусов.
fn rotate_hue(color: Color32, degrees: f32) -> Color32 {
    let (r, g, b) = (color.r() as f32, color.g() as f32, color.b() as f32);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let lightness = (max + min) / 2.0 / 255.0;
    let delta = (max - min) / 255.0;
    if delta <= f32::EPSILON {
        return color;
    }
    let denominator = (1.0 - (2.0 * lightness - 1.0).abs()).max(0.01);
    let saturation = (delta / denominator).min(1.0);
    let hue = (hue_of(r as u8, g as u8, b as u8) + degrees).rem_euclid(360.0);
    let c = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let x = c * (1.0 - (((hue / 60.0) % 2.0) - 1.0).abs());
    let m = lightness - c / 2.0;
    let (r1, g1, b1) = match (hue / 60.0) as u32 % 6 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color32::from_rgb(
        ((r1 + m) * 255.0).round() as u8,
        ((g1 + m) * 255.0).round() as u8,
        ((b1 + m) * 255.0).round() as u8,
    )
}

/// Оттенок в градусах (0..360).
fn hue_of(r: u8, g: u8, b: u8) -> f32 {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    if delta <= f32::EPSILON {
        return 0.0;
    }
    let hue = if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    if hue < 0.0 {
        hue + 360.0
    } else {
        hue
    }
}

/// Поднять насыщенность цвета до `min_saturation`, сохраняя оттенок и яркость.
fn saturate(rgb: (u8, u8, u8), min_saturation: f32) -> Color32 {
    let (r, g, b) = (rgb.0 as f32, rgb.1 as f32, rgb.2 as f32);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let lightness = (max + min) / 2.0 / 255.0;
    let denominator = (1.0 - (2.0 * lightness - 1.0).abs()).max(0.01);
    let saturation = ((max - min) / 255.0 / denominator).min(1.0);
    if saturation >= min_saturation {
        return Color32::from_rgb(rgb.0, rgb.1, rgb.2);
    }
    let (h, s, l) = (hue_of(rgb.0, rgb.1, rgb.2), saturation, lightness);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = l - c / 2.0;
    let (r1, g1, b1) = match h as u32 / 60 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color32::from_rgb(
        ((r1 + m) * 255.0).round() as u8,
        ((g1 + m) * 255.0).round() as u8,
        ((b1 + m) * 255.0).round() as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_of_black_and_white_is_maximal() {
        let ratio = contrast_ratio(Color32::BLACK, Color32::WHITE);
        assert!((ratio - 21.0).abs() < 0.01, "получили {ratio}");
    }

    #[test]
    fn palette_text_contrast_meets_wcag_aa() {
        for kind in ThemeKind::ALL {
            let palette = Palette::for_theme(kind);
            assert!(
                contrast_ratio(palette.text, palette.background) >= MIN_TEXT_CONTRAST,
                "тема {:?}: текст на фоне {}",
                kind,
                contrast_ratio(palette.text, palette.background)
            );
            assert!(
                contrast_ratio(palette.text_muted, palette.background) >= MIN_TEXT_CONTRAST,
                "тема {:?}: приглушённый текст на фоне {}",
                kind,
                contrast_ratio(palette.text_muted, palette.background)
            );
            assert!(
                contrast_ratio(palette.accent, palette.background) >= MIN_GRAPHIC_CONTRAST,
                "тема {:?}: акцент на фоне {}",
                kind,
                contrast_ratio(palette.accent, palette.background)
            );
        }
    }

    #[test]
    fn ensure_contrast_raises_ratio_to_threshold() {
        let bg = VOID_BLACK;
        let dull = Color32::from_rgb(0x22, 0x1C, 0x28);
        assert!(contrast_ratio(dull, bg) < MIN_TEXT_CONTRAST);
        let fixed = ensure_contrast(dull, bg, MIN_TEXT_CONTRAST);
        assert!(
            contrast_ratio(fixed, bg) >= MIN_TEXT_CONTRAST,
            "получили {}",
            contrast_ratio(fixed, bg)
        );
    }

    #[test]
    fn ensure_contrast_keeps_sufficient_color_untouched() {
        let color = SOFT_WHITE;
        assert_eq!(ensure_contrast(color, VOID_BLACK, MIN_TEXT_CONTRAST), color);
    }

    #[test]
    fn text_on_accent_picks_readable_variant() {
        let on_light = text_on(Color32::from_rgb(0xFF, 0xD0, 0xF0));
        let on_dark = text_on(Color32::from_rgb(0x30, 0x10, 0x40));
        assert!(contrast_ratio(on_light, Color32::from_rgb(0xFF, 0xD0, 0xF0)) >= 4.5);
        assert!(contrast_ratio(on_dark, Color32::from_rgb(0x30, 0x10, 0x40)) >= 4.5);
    }

    #[test]
    fn accent_from_pixels_follows_dominant_hue() {
        // Доминирует розовый, зелёного почти нет.
        let pixels: Vec<(u8, u8, u8)> = (0..500)
            .map(|i| {
                if i % 10 == 0 {
                    (0x22, 0xC0, 0x33)
                } else {
                    (0xFF, 0x40, 0xC0)
                }
            })
            .collect();
        let accent = accent_from_pixels(&pixels, VOID_BLACK);
        let (r, g, b) = (accent.r(), accent.g(), accent.b());
        assert!(r > g, "акцент должен остаться розовым: {accent:?}");
        assert!(contrast_ratio(accent, VOID_BLACK) >= MIN_GRAPHIC_CONTRAST);
    }

    #[test]
    fn accent_from_empty_pixels_falls_back_to_base_accent() {
        assert_eq!(accent_from_pixels(&[], VOID_BLACK), NEON_PINK);
    }

    #[test]
    fn panel_surface_is_lighter_than_background() {
        let palette = Palette::for_theme(ThemeKind::Neon);
        let surface = palette.surface_on_background();
        assert!(
            relative_luminance(surface) > relative_luminance(palette.background),
            "панель должна быть светлее фона",
        );
    }

    #[test]
    fn accent_is_readable_on_panels() {
        // Акцент по обложке используется и как цвет текста на панели: там он
        // должен держать 4.5:1.
        let palette = Palette::for_theme(ThemeKind::Neon);
        let pixels: Vec<(u8, u8, u8)> = (0..500)
            .map(|index| {
                if index % 10 == 0 {
                    (0x22, 0xC0, 0x33)
                } else {
                    (0xFF, 0x40, 0xC0)
                }
            })
            .collect();
        let surface = palette.surface_on_background();
        let accent = ensure_contrast(
            accent_from_pixels(&pixels, palette.background),
            surface,
            MIN_TEXT_CONTRAST,
        );
        assert!(
            contrast_ratio(accent, surface) >= MIN_TEXT_CONTRAST,
            "акцент на панели: {}",
            contrast_ratio(accent, surface)
        );
        assert!(
            contrast_ratio(accent, palette.background) >= MIN_GRAPHIC_CONTRAST,
            "акцент на фоне: {}",
            contrast_ratio(accent, palette.background)
        );
    }

    #[test]
    fn the_accent_pair_follows_the_cover() {
        // Пара акцентов по обложке: оба цвета — от обложки, оба читаемы
        // (владелец: «интерфейс не подстраивает акцентный цвет под обложку
        // автоматически» и «что бы было все еще читаемо, даже если обложка
        // серая»).
        let pink: Vec<(u8, u8, u8)> = (0..500)
            .map(|index| {
                if index % 10 == 0 {
                    (0x22, 0xC0, 0x33)
                } else {
                    (0xFF, 0x40, 0xC0)
                }
            })
            .collect();
        let (accent, secondary) = accent_pair_from_pixels(&pink, VOID_BLACK);
        assert_ne!(accent, secondary, "цвета пары должны различаться");
        assert!(
            contrast_ratio(accent, VOID_BLACK) >= MIN_GRAPHIC_CONTRAST,
            "акцент на фоне: {}",
            contrast_ratio(accent, VOID_BLACK)
        );
        assert!(
            contrast_ratio(secondary, VOID_BLACK) >= MIN_GRAPHIC_CONTRAST,
            "сопутствующий цвет на фоне: {}",
            contrast_ratio(secondary, VOID_BLACK)
        );

        // Серая обложка: акцент остаётся заметным, а не вырождается в
        // почти невидимый серый.
        let grey: Vec<(u8, u8, u8)> = (0..500).map(|_| (0x35, 0x37, 0x3E)).collect();
        let (grey_accent, grey_secondary) = accent_pair_from_pixels(&grey, VOID_BLACK);
        assert!(
            contrast_ratio(grey_accent, VOID_BLACK) >= MIN_GRAPHIC_CONTRAST,
            "акцент по серой обложке почти не виден: {}",
            contrast_ratio(grey_accent, VOID_BLACK)
        );
        assert!(
            contrast_ratio(grey_secondary, VOID_BLACK) >= MIN_GRAPHIC_CONTRAST,
            "сопутствующий цвет по серой обложке почти не виден: {}",
            contrast_ratio(grey_secondary, VOID_BLACK)
        );
    }
}
