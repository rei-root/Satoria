//! Декоративный слой интерфейса: панели, свечение, HUD-сетка, уголки, волна.
//!
//! Требования: R1 (глубина вместо плоских панелей), R16 (полупрозрачные
//! поверхности с читаемым текстом), R10 (акцент точечный, свечение
//! ограниченно).

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2};

use crate::theme::Palette;

/// Параметры текстуры: линейная фильтрация с мипмапами.
///
/// Мипмапы убирают «лесенку» при уменьшении: иконка 96×96, нарисованная в
/// 20 пикселей, и обложка в ячейке списка рисуются сглаженно, а не «пикселями».
pub fn texture_options() -> egui::TextureOptions {
    egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear))
}

/// Обрезка зоны по видимой области.
///
/// Зона строки не должна выходить за пределы списка: пересечение с видимой
/// областью гарантирует, что уехавшая вверх строка просто не рисуется.
pub fn clipped_zone(zone: Rect, visible: Rect) -> Rect {
    zone.intersect(visible)
}

/// Скругление углов из дробного радиуса.
pub fn corner(radius: f32) -> CornerRadius {
    CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8)
}

/// Размер текстуры в точках.
pub fn texture_size(size: [usize; 2]) -> Vec2 {
    Vec2::new(size[0] as f32, size[1] as f32)
}

/// Прямоугольник, в который картинка вписывается целиком.
///
/// Обложка показывается целиком: пропорции сохраняются, а кадр
/// подстраивается под пропорции картинки. Это «contain», а не «cover».
pub fn contain_rect(source: Vec2, target: Rect) -> Rect {
    if source.x <= 0.0 || source.y <= 0.0 || target.width() <= 0.0 || target.height() <= 0.0 {
        return target;
    }
    // Масштаб берётся по ограничивающей стороне: картинка вписывается целиком
    // и пропорции не ломаются.
    let scale = (target.width() / source.x).min(target.height() / source.y);
    let size = Vec2::new(source.x * scale, source.y * scale);
    Rect::from_center_size(target.center(), size)
}

/// Полный прямоугольник UV: вся текстура без обрезки.
pub fn full_uv() -> Rect {
    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
}

/// Прямоугольник картинки, вписанной в круг, — в координатах текстуры.
///
/// Картинка вписывается в круг по диагонали: её углы касаются окружности, и
/// вся картинка видна целиком, без искажений и без обрезки по принципу cover.
pub fn contain_in_disc_uv(source: Vec2) -> Rect {
    let diagonal = source.length().max(1.0);
    let size = Vec2::new(source.x / diagonal, source.y / diagonal);
    Rect::from_center_size(Pos2::new(0.5, 0.5), size)
}

/// Круг, натянутый на текстуру: рисунок вписан в круг и повёрнут на угол.
///
/// egui не умеет ни поворачивать текстуру, ни обрезать её по кругу, поэтому
/// круг строится мешем: вершины задают круг, а UV — рисунок. Поворот — это
/// сдвиг UV вокруг центра; в UV ось Y тоже направлена вниз, поэтому знак угла
/// тот же, что и на экране: положительный угол крутит рисунок по часовой
/// стрелке.
///
/// `uv` — прямоугольник текстуры, который попадает в круг (см.
/// [`contain_in_disc_uv`]).
pub fn disc_mesh(
    center: Pos2,
    radius: f32,
    rotation: f32,
    uv: Rect,
    color: Color32,
    texture: egui::TextureId,
) -> egui::epaint::Mesh {
    const SEGMENTS: usize = 64;
    let mut vertices = Vec::with_capacity(SEGMENTS + 2);
    let mut indices = Vec::with_capacity(SEGMENTS * 3);
    let uv_center = uv.center();
    let (sin, cos) = (-rotation).sin_cos();
    let uv_of = |pos: Pos2| -> Pos2 {
        let local = (pos - center) / (radius * 2.0) + Vec2::splat(0.5);
        let point = uv.min + local * uv.size();
        let offset = point - uv_center;
        uv_center + Vec2::new(
            offset.x * cos - offset.y * sin,
            offset.x * sin + offset.y * cos,
        )
    };
    vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: uv_of(center),
        color,
    });
    for index in 0..=SEGMENTS {
        let angle = index as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        let pos = center + Vec2::new(angle.cos(), angle.sin()) * radius;
        vertices.push(egui::epaint::Vertex {
            pos,
            uv: uv_of(pos),
            color,
        });
    }
    for index in 0..SEGMENTS {
        indices.push(0);
        indices.push(1 + index as u32);
        indices.push(2 + index as u32);
    }
    egui::epaint::Mesh {
        indices,
        vertices,
        texture_id: texture,
    }
}

/// Полупрозрачная панель: тень, поверхность, тонкая граница.
pub fn panel(painter: &Painter, rect: Rect, radius: f32, palette: &Palette) {
    painter.rect_filled(
        rect.translate(Vec2::new(0.0, 8.0)),
        corner(radius),
        palette.shadow,
    );
    painter.rect_filled(rect, corner(radius), palette.surface);
    painter.rect_stroke(
        rect,
        corner(radius),
        Stroke::new(1.0, palette.border),
        StrokeKind::Inside,
    );
}

/// Контурное свечение: несколько затухающих обводок вокруг прямоугольника.
///
/// Свечение не требует отдельного прохода отрисовки — это несколько
/// полупрозрачных контуров, что дёшево для GPU.
pub fn glow_rect(painter: &Painter, rect: Rect, radius: f32, color: Color32, strength: f32) {
    let strength = strength.clamp(0.0, 1.0);
    if strength <= 0.01 {
        return;
    }
    for (index, spread) in [7.0f32, 4.0, 2.0].iter().enumerate() {
        let falloff = match index {
            0 => 0.16,
            1 => 0.30,
            _ => 0.62,
        };
        let alpha = (falloff * strength * 255.0) as u8;
        painter.rect_stroke(
            rect.expand(*spread),
            corner(radius + spread),
            Stroke::new(
                1.0 + (2 - index) as f32 * 0.6,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
            ),
            StrokeKind::Middle,
        );
    }
}

/// Свечение круга — для кольца вокруг обложки.
pub fn glow_circle(painter: &Painter, center: Pos2, radius: f32, color: Color32, strength: f32) {
    let strength = strength.clamp(0.0, 1.0);
    if strength <= 0.01 {
        return;
    }
    for (index, spread) in [6.0f32, 3.0].iter().enumerate() {
        let alpha = (if index == 0 { 0.14 } else { 0.30 } * strength * 255.0) as u8;
        painter.circle_stroke(
            center,
            radius + spread,
            Stroke::new(
                1.0 + index as f32,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
            ),
        );
    }
}

/// Едва заметная сетка на фоне — основа HUD-настроения.
pub fn hud_grid(painter: &Painter, rect: Rect, palette: &Palette, spacing: f32) {
    let color = Color32::from_rgba_unmultiplied(
        palette.accent_secondary.r(),
        palette.accent_secondary.g(),
        palette.accent_secondary.b(),
        0x12,
    );
    let mut x = rect.left();
    while x < rect.right() {
        painter.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(1.0, color),
        );
        x += spacing;
    }
    let mut y = rect.top();
    while y < rect.bottom() {
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(1.0, color),
        );
        y += spacing;
    }
}

/// Уголковые засечки HUD на рамке блока.
pub fn corner_brackets(painter: &Painter, rect: Rect, length: f32, color: Color32) {
    let stroke = Stroke::new(1.0, color);
    let l = length.min(rect.width() * 0.25).min(rect.height() * 0.25);
    let corners = [
        (rect.left(), rect.top(), 1.0, 1.0),
        (rect.right(), rect.top(), -1.0, 1.0),
        (rect.left(), rect.bottom(), 1.0, -1.0),
        (rect.right(), rect.bottom(), -1.0, -1.0),
    ];
    for (x, y, dx, dy) in corners {
        painter.line_segment(
            [Pos2::new(x, y), Pos2::new(x + dx * l, y)],
            stroke,
        );
        painter.line_segment(
            [Pos2::new(x, y), Pos2::new(x, y + dy * l)],
            stroke,
        );
    }
}

/// Точки по периметру прямоугольника со скруглением.
pub fn rounded_rect_path(rect: Rect, radius: f32) -> Vec<Pos2> {
    let radius = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let mut points = Vec::new();
    let corners = [
        (rect.right() - radius, rect.top() + radius, -std::f32::consts::FRAC_PI_2),
        (rect.right() - radius, rect.bottom() - radius, 0.0),
        (rect.left() + radius, rect.bottom() - radius, std::f32::consts::FRAC_PI_2),
        (rect.left() + radius, rect.top() + radius, std::f32::consts::PI),
    ];
    let steps = 10;
    for (cx, cy, start) in corners {
        for step in 0..=steps {
            let angle = start + step as f32 * std::f32::consts::FRAC_PI_2 / steps as f32;
            points.push(Pos2::new(
                cx + radius * angle.cos(),
                cy + radius * angle.sin(),
            ));
        }
    }
    points
}

/// Пунктирный контур: линия с разрывами — «сегментированный» неон.
pub fn dashed_outline(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    color: Color32,
    width: f32,
    dash: f32,
    gap: f32,
) {
    let path = rounded_rect_path(rect, radius);
    if path.len() < 2 {
        return;
    }
    let stroke = Stroke::new(width, color);
    let mut travelled = 0.0f32;
    let mut drawing = true;
    for pair in path.windows(2) {
        let segment = (pair[1] - pair[0]).length();
        if segment <= 0.0 {
            continue;
        }
        let mut remaining = segment;
        let mut start = pair[0];
        while remaining > 0.0 {
            let step = if drawing {
                (dash - travelled).min(remaining)
            } else {
                (gap - travelled).min(remaining)
            };
            let end = start + (pair[1] - pair[0]).normalized() * step;
            if drawing {
                painter.line_segment([start, end], stroke);
            }
            start = end;
            remaining -= step;
            travelled += step;
            if travelled >= if drawing { dash } else { gap } {
                drawing = !drawing;
                travelled = 0.0;
            }
        }
    }
}

/// Мягкий ореол за объектом — «свечение фона».
pub fn halo(painter: &Painter, center: Pos2, radius: f32, color: Color32, strength: f32) {
    let strength = strength.clamp(0.0, 1.0);
    for (index, factor) in [1.45f32, 1.2, 1.0].iter().enumerate() {
        let alpha = (if index == 0 { 0.025 } else { 0.045 } * strength * 255.0) as u8;
        painter.circle_filled(
            center,
            radius * factor,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
        );
    }
}

/// Кольцо с засечками вокруг обложки — элемент HUD-композиции.
pub fn ring_marks(painter: &Painter, center: Pos2, radius: f32, color: Color32, rotation: f32) {
    let marks = 36;
    for index in 0..marks {
        let angle = rotation + index as f32 / marks as f32 * std::f32::consts::TAU;
        let long = index % 3 == 0;
        let inner = radius - if long { 12.0 } else { 6.0 };
        let direction = Vec2::new(angle.cos(), angle.sin());
        painter.line_segment(
            [
                Pos2::new(center.x + direction.x * inner, center.y + direction.y * inner),
                Pos2::new(center.x + direction.x * radius, center.y + direction.y * radius),
            ],
            Stroke::new(1.0, color),
        );
    }
}

/// Редкие контуры на фоне: короткие сегменты, «проявляющиеся» во времени.
///
/// Слабые линии фона (4–12 % прозрачности): они дают глубину, но не
/// перетягивают внимание с обложки, названия и управления. Каждый
/// сегмент живёт своим циклом, поэтому фон не «дышит» синхронно.
pub fn hud_contours(painter: &Painter, rect: Rect, palette: &Palette, phase: f32) {
    let base = palette.accent_secondary;
    // (доля по X, доля по Y, длина, горизонтальная, период, сдвиг фазы)
    let segments: [(f32, f32, f32, bool, f32, f32); 6] = [
        (0.08, 0.22, 0.10, true, 9.0, 0.0),
        (0.62, 0.14, 0.07, false, 12.0, 0.4),
        (0.35, 0.48, 0.12, true, 7.0, 0.8),
        (0.80, 0.62, 0.08, false, 11.0, 0.2),
        (0.20, 0.78, 0.09, true, 14.0, 0.6),
        (0.52, 0.86, 0.06, false, 8.0, 0.9),
    ];
    for (x, y, length, horizontal, period, offset) in segments.iter() {
        let wave = (phase / period + offset).sin() * 0.5 + 0.5;
        let alpha = (0.04 + 0.08 * wave) * 255.0;
        let color = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), alpha as u8);
        let start = Pos2::new(
            rect.left() + rect.width() * x,
            rect.top() + rect.height() * y,
        );
        let end = if *horizontal {
            Pos2::new(start.x + rect.width() * length, start.y)
        } else {
            Pos2::new(start.x, start.y + rect.height() * length)
        };
        painter.line_segment([start, end], Stroke::new(1.0, color));
    }
}

/// Разделительная линия с акцентным участком.
pub fn divider(painter: &Painter, rect: Rect, palette: &Palette, accent_ratio: f32) {
    painter.rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(rect.width(), 1.0)),
        CornerRadius::ZERO,
        palette.border,
    );
    let width = (rect.width() * accent_ratio.clamp(0.0, 1.0)).max(1.0);
    painter.rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(width, 1.0)),
        CornerRadius::ZERO,
        palette.accent,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_converts_float_radius() {
        assert_eq!(corner(12.4), CornerRadius::same(12));
        assert_eq!(corner(-3.0), CornerRadius::same(0));
        assert_eq!(corner(300.0), CornerRadius::same(255));
    }

    #[test]
    fn clipped_zone_is_bounded_by_visible_area() {
        // Строка, уехавшая вверх при прокрутке, не должна рисоваться над
        // списком: обрезка пересекается с видимой областью.
        let visible = Rect::from_min_size(Pos2::new(0.0, 100.0), Vec2::new(280.0, 400.0));
        let above = Rect::from_min_size(Pos2::new(10.0, 40.0), Vec2::new(200.0, 16.0));
        let clipped = clipped_zone(above, visible);
        assert!(clipped.height() <= 0.0, "зона выше списка должна быть пустой");
        let inside = Rect::from_min_size(Pos2::new(10.0, 120.0), Vec2::new(200.0, 16.0));
        let clipped = clipped_zone(inside, visible);
        assert_eq!(clipped.height(), 16.0);
        assert!(clipped.intersect(visible).width() <= clipped.width());
    }

    #[test]
    fn contain_rect_keeps_the_whole_picture() {
        // Вся обложка видна целиком: кадр подстраивается под пропорции.
        let target = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(200.0, 200.0));
        let wide = contain_rect(Vec2::new(400.0, 200.0), target);
        assert!((wide.width() / wide.height() - 2.0).abs() < 1e-4, "пропорции сломаны");
        assert!(wide.width() <= target.width() + 1e-4);
        assert!(wide.height() <= target.height() + 1e-4);
        // Кадр остаётся внутри отведённой области.
        assert!(target.contains_rect(wide));
        // Квадратная обложка занимает отведённое место целиком.
        let square = contain_rect(Vec2::new(400.0, 400.0), target);
        assert!((square.width() - 200.0).abs() < 1e-4);
        assert!((square.height() - 200.0).abs() < 1e-4);
        // Узкая обложка вписывается по ширине.
        let tall = contain_rect(Vec2::new(100.0, 400.0), target);
        assert!((tall.width() - 50.0).abs() < 1e-4);
        assert!((tall.height() - 200.0).abs() < 1e-4);
    }

    #[test]
    fn texture_options_have_mipmaps() {
        // Без мипмапов уменьшенная иконка рассыпается на квадраты.
        let options = texture_options();
        assert_eq!(options.mipmap_mode, Some(egui::TextureFilter::Linear));
        assert_eq!(options.minification, egui::TextureFilter::Linear);
    }
}
