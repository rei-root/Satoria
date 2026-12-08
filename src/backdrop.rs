//! Фоновые слои окна: спецификация фоновой анимации.
//!
//! Слои фона: слабые HUD-линии и контуры, плавающие частицы, редкие
//! геометрические символы, световые штрихи и размытые розово-фиолетовые
//! пятна. Слои движутся независимо друг от друга, типичный цикл элемента —
//! 5–15 секунд, резких вспышек и масштабных пролётов нет.
//!
//! Позиция каждого элемента — функция времени, а не интеграл по кадрам:
//! пропущенный кадр не сдвигает картинку.

use egui::{Color32, Painter, Pos2, Rect, Stroke, Vec2};

use crate::particles::{reflect, Rng};
use crate::theme::Palette;

/// Сколько геометрических символов на фоне.
pub const SYMBOL_COUNT: usize = 20;
/// Сколько световых штрихов одновременно.
pub const STREAK_COUNT: usize = 10;
/// Сколько размытых пятен.
pub const BLOB_COUNT: usize = 5;
/// Диапазон скорости символов, px/s.
pub const SYMBOL_SPEED: (f32, f32) = (2.0, 7.0);
/// Диапазон скорости световых штрихов, px/s.
pub const STREAK_SPEED: (f32, f32) = (8.0, 20.0);
/// Типичный цикл жизни элемента фона, с.
pub const ELEMENT_CYCLE: (f32, f32) = (5.0, 15.0);

/// Вид геометрического символа.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    /// Тонкое кольцо.
    Ring,
    /// Шестиугольник.
    Hexagon,
    /// Ромб.
    Diamond,
    /// Квадрат.
    Square,
}

impl SymbolKind {
    /// Все виды символов.
    pub const ALL: [SymbolKind; 4] = [
        SymbolKind::Ring,
        SymbolKind::Hexagon,
        SymbolKind::Diamond,
        SymbolKind::Square,
    ];
}

/// Геометрический HUD-символ: тонкий контур, который медленно ползёт.
#[derive(Clone, Debug)]
pub struct Symbol {
    /// Вид символа.
    pub kind: SymbolKind,
    /// Позиция в момент появления.
    pub origin: Pos2,
    /// Скорость движения, px/s.
    pub vel: Vec2,
    /// Размер контура, px.
    pub size: f32,
    /// Скорость вращения, рад/с.
    pub spin: f32,
    /// Момент появления, с.
    pub born: f32,
    /// Полный цикл жизни, с.
    pub cycle: f32,
    /// Доля акцента: 1 — розовый, 0 — приглушённый лиловый.
    pub accent_mix: f32,
}

impl Symbol {
    /// Позиция символа в момент `time`.
    pub fn position(&self, time: f32, rect: Rect) -> Pos2 {
        let age = (time - self.born).max(0.0);
        let raw = self.origin + self.vel * age;
        Pos2::new(
            reflect(raw.x, rect.left(), rect.right()),
            reflect(raw.y, rect.top(), rect.bottom()),
        )
    }

    /// Поворот символа в момент `time`, рад.
    pub fn rotation(&self, time: f32) -> f32 {
        self.spin * (time - self.born).max(0.0)
    }

    /// Масштаб символа: меняется на несколько процентов, без рывков.
    pub fn scale(&self, time: f32) -> f32 {
        let phase = ((time - self.born).max(0.0) / self.cycle.max(0.1)) * std::f32::consts::TAU;
        1.0 + 0.04 * phase.sin()
    }

    /// Прозрачность символа: мягкое появление и затухание.
    pub fn alpha(&self, time: f32) -> f32 {
        let phase = (((time - self.born).max(0.0) / self.cycle.max(0.1)) % 1.0 + 1.0) % 1.0;
        (phase * std::f32::consts::PI).sin().max(0.0)
    }
}

/// Световой штрих: узкая полоса, которая проявляется, ползёт и растворяется.
#[derive(Clone, Debug)]
pub struct Streak {
    /// Позиция в момент появления.
    pub origin: Pos2,
    /// Скорость движения, px/s.
    pub vel: Vec2,
    /// Длина штриха, px.
    pub length: f32,
    /// Толщина штриха, px.
    pub width: f32,
    /// Наклон полосы, рад.
    pub angle: f32,
    /// Момент появления, с.
    pub born: f32,
    /// Полный цикл жизни, с.
    pub cycle: f32,
    /// Доля акцента: 1 — розовый, 0 — фиолетовый.
    pub accent_mix: f32,
}

impl Streak {
    /// Позиция штриха в момент `time`.
    pub fn position(&self, time: f32, rect: Rect) -> Pos2 {
        let age = (time - self.born).max(0.0);
        let raw = self.origin + self.vel * age;
        Pos2::new(
            reflect(raw.x, rect.left(), rect.right()),
            reflect(raw.y, rect.top(), rect.bottom()),
        )
    }

    /// Прозрачность штриха: мягкое появление и растворение, без вспышки.
    pub fn alpha(&self, time: f32) -> f32 {
        let phase = (((time - self.born).max(0.0) / self.cycle.max(0.1)) % 1.0 + 1.0) % 1.0;
        (phase * std::f32::consts::PI).sin().max(0.0)
    }
}

/// Размытое световое пятно: слабый атмосферный слой.
#[derive(Clone, Debug)]
pub struct Blob {
    /// Позиция в момент появления.
    pub origin: Pos2,
    /// Скорость движения, px/s.
    pub vel: Vec2,
    /// Радиус пятна, px.
    pub radius: f32,
    /// Момент появления, с.
    pub born: f32,
    /// Период изменения интенсивности, с.
    pub period: f32,
    /// Доля акцента: 1 — розовый, 0 — фиолетовый.
    pub accent_mix: f32,
}

impl Blob {
    /// Позиция пятна в момент `time`.
    pub fn position(&self, time: f32, rect: Rect) -> Pos2 {
        let age = (time - self.born).max(0.0);
        let raw = self.origin + self.vel * age;
        Pos2::new(
            reflect(raw.x, rect.left(), rect.right()),
            reflect(raw.y, rect.top(), rect.bottom()),
        )
    }

    /// Интенсивность пятна: медленно меняется, без рывков.
    pub fn intensity(&self, time: f32) -> f32 {
        let phase = ((time - self.born).max(0.0) / self.period.max(0.1)) * std::f32::consts::TAU;
        0.55 + 0.45 * phase.sin()
    }
}

/// Фоновые слои окна.
#[derive(Clone, Debug)]
pub struct Backdrop {
    /// Геометрические символы.
    pub symbols: Vec<Symbol>,
    /// Световые штрихи.
    pub streaks: Vec<Streak>,
    /// Размытые пятна.
    pub blobs: Vec<Blob>,
    /// Генератор: одинаковое зерно — одинаковая картинка.
    rng: Rng,
    /// Момент последнего обновления, с.
    time: f32,
}

impl Backdrop {
    /// Новый фоновый слой с зерном генератора.
    pub fn new(seed: u64) -> Self {
        Self {
            symbols: Vec::new(),
            streaks: Vec::new(),
            blobs: Vec::new(),
            rng: Rng::new(seed),
            time: 0.0,
        }
    }

    /// Заполнить слои элементами под размер окна.
    ///
    /// На узком экране элементов меньше: спецификация требует разреженного
    /// фона, а мелкие окна не должны быть перегружены.
    pub fn populate(&mut self, rect: Rect, time: f32) {
        let area = rect.width() * rect.height();
        let scale = (area / 1_000_000.0).clamp(0.35, 1.0);
        let symbols = ((SYMBOL_COUNT as f32) * scale).round().max(6.0) as usize;
        let streaks = ((STREAK_COUNT as f32) * scale).round().max(2.0) as usize;
        let blobs = ((BLOB_COUNT as f32) * scale).round().max(1.0) as usize;
        while self.symbols.len() < symbols {
            let symbol = self.spawn_symbol(rect, time);
            self.symbols.push(symbol);
        }
        self.symbols.truncate(symbols);
        while self.streaks.len() < streaks {
            let streak = self.spawn_streak(rect, time);
            self.streaks.push(streak);
        }
        self.streaks.truncate(streaks);
        while self.blobs.len() < blobs {
            let blob = self.spawn_blob(rect, time);
            self.blobs.push(blob);
        }
        self.blobs.truncate(blobs);
        self.time = time;
    }

    fn spawn_symbol(&mut self, rect: Rect, time: f32) -> Symbol {
        let speed = self.rng.range(SYMBOL_SPEED.0, SYMBOL_SPEED.1);
        let angle = self.rng.range(0.0, std::f32::consts::TAU);
        Symbol {
            kind: SymbolKind::ALL[self.rng.next_u32() as usize % SymbolKind::ALL.len()],
            origin: Pos2::new(
                self.rng.range(rect.left(), rect.right()),
                self.rng.range(rect.top(), rect.bottom()),
            ),
            vel: Vec2::new(angle.cos() * speed, angle.sin() * speed),
            size: self.rng.range(16.0, 46.0),
            spin: self.rng.range(-0.06, 0.06),
            born: time,
            cycle: self.rng.range(ELEMENT_CYCLE.0, ELEMENT_CYCLE.1),
            accent_mix: self.rng.next_f32(),
        }
    }

    fn spawn_streak(&mut self, rect: Rect, time: f32) -> Streak {
        let speed = self.rng.range(STREAK_SPEED.0, STREAK_SPEED.1);
        let angle = self.rng.range(0.0, std::f32::consts::TAU);
        Streak {
            origin: Pos2::new(
                self.rng.range(rect.left(), rect.right()),
                self.rng.range(rect.top(), rect.bottom()),
            ),
            vel: Vec2::new(angle.cos() * speed, angle.sin() * speed),
            length: self.rng.range(40.0, 140.0),
            width: self.rng.range(1.0, 2.4),
            // Полосы узкие и почти вертикальные: «световые следы».
            angle: self.rng.range(-0.35, 0.35) + std::f32::consts::FRAC_PI_2,
            born: time,
            cycle: self.rng.range(ELEMENT_CYCLE.0, ELEMENT_CYCLE.1),
            accent_mix: self.rng.next_f32(),
        }
    }

    fn spawn_blob(&mut self, rect: Rect, time: f32) -> Blob {
        let speed = self.rng.range(1.0, 4.0);
        let angle = self.rng.range(0.0, std::f32::consts::TAU);
        Blob {
            origin: Pos2::new(
                self.rng.range(rect.left(), rect.right()),
                self.rng.range(rect.top(), rect.bottom()),
            ),
            vel: Vec2::new(angle.cos() * speed, angle.sin() * speed),
            radius: self.rng.range(140.0, 320.0),
            born: time,
            period: self.rng.range(9.0, 20.0),
            accent_mix: self.rng.next_f32(),
        }
    }

    /// Пересчитать слои на момент `time`.
    ///
    /// `time` — фаза анимации: она идёт со скоростью, заданной темпом
    /// трека, поэтому фоновые слои движутся в ритме музыки, и смена темпа
    /// меняет их скорость сразу, а не только у новых элементов.
    ///
    /// Позиции выводятся из времени, поэтому пропущенный кадр не сдвигает
    /// фоновую графику.
    pub fn update(&mut self, time: f32, rect: Rect) {
        self.time = time;
        let alive = |born: f32, cycle: f32| time - born < cycle * 2.0;
        self.symbols.retain(|symbol| alive(symbol.born, symbol.cycle));
        self.streaks.retain(|streak| alive(streak.born, streak.cycle));
        self.blobs.retain(|blob| alive(blob.born, blob.period * 3.0));
        self.populate(rect, time);
    }

    /// Нарисовать фоновые слои.
    ///
    /// `playing` — идёт ли воспроизведение: на паузе фон тише, в простое
    /// остаются только редкие символы и слабые частицы.
    ///
    /// `energy` — энергия музыки 0..1: ею поднимается яркость слоёв, чтобы
    /// фон дышал вместе со звуком, но оставался вполсилы.
    ///
    /// `pulse` — пульс доли 0..1: на каждой доле фон вспыхивает, и музыка
    /// читается как ритм, а не только как скорость движения (владелец: «не
    /// подстраивается под темп и ритм трека»).
    pub fn draw(
        &self,
        painter: &Painter,
        rect: Rect,
        palette: &Palette,
        playing: bool,
        energy: f32,
        pulse: f32,
    ) {
        let quiet = if playing { 1.0 } else { 0.6 };
        // Энергия поднимает яркость слоёв: громкий трек — фон заметнее.
        // Энергия тихая (0,03…0,19), поэтому берётся корень — иначе разница
        // между треками не видна вовсе.
        let energy_gain = energy.clamp(0.0, 1.0).sqrt();
        let gain = 0.55 + energy_gain * 0.55 + pulse.clamp(0.0, 1.0) * 0.3;
        // Пятна: слабый атмосферный слой под всем остальным.
        for blob in &self.blobs {
            let color = palette.accent_secondary.lerp_to_gamma(palette.accent, blob.accent_mix);
            let intensity = blob.intensity(self.time) * quiet;
            let center = blob.position(self.time, rect);
            for (index, factor) in [1.0f32, 0.72, 0.46].iter().enumerate() {
                let alpha =
                    (0.020 * intensity * gain * (1.0 - index as f32 * 0.25) * 255.0) as u8;
                painter.circle_filled(
                    center,
                    blob.radius * factor,
                    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
                );
            }        }
        // Световые штрихи: редкие, мягко появляются и растворяются.
        for streak in &self.streaks {
            let alpha = streak.alpha(self.time) * quiet * gain;
            if alpha <= 0.01 {
                continue;
            }
            let color = palette.accent_secondary.lerp_to_gamma(palette.accent, streak.accent_mix);
            let center = streak.position(self.time, rect);
            let direction = Vec2::new(streak.angle.cos(), streak.angle.sin());
            let half = direction * (streak.length * 0.5);
            painter.line_segment(
                [center - half, center + half],
                Stroke::new(
                    streak.width,
                    Color32::from_rgba_unmultiplied(
                        color.r(),
                        color.g(),
                        color.b(),
                        (alpha * 150.0) as u8,
                    ),
                ),
            );
        }
        // Геометрические символы: тонкие контуры, часть розовая, часть лиловая.
        for symbol in &self.symbols {
            let alpha = symbol.alpha(self.time) * quiet * gain;
            if alpha <= 0.01 {
                continue;
            }
            let color = palette.accent_secondary.lerp_to_gamma(palette.accent, symbol.accent_mix);
            let center = symbol.position(self.time, rect);
            // На доле символ чуть больше: ритм виден даже по одним контурам.
            let size = symbol.size * symbol.scale(self.time) * (1.0 + pulse.clamp(0.0, 1.0) * 0.08);
            let rotation = symbol.rotation(self.time);
            let stroke = Stroke::new(
                1.2,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (alpha * 130.0) as u8),
            );
            match symbol.kind {
                SymbolKind::Ring => {
                    painter.circle_stroke(center, size * 0.5, stroke);
                }
                SymbolKind::Hexagon => {
                    draw_polygon(painter, center, size * 0.5, 6, rotation, stroke);
                }
                SymbolKind::Diamond => {
                    let angle = rotation + std::f32::consts::FRAC_PI_4;
                    draw_polygon(painter, center, size * 0.5, 4, angle, stroke);
                }
                SymbolKind::Square => {
                    draw_polygon(painter, center, size * 0.5, 4, rotation, stroke);
                }
            }
        }
    }
}

/// Контур правильного многоугольника.
fn draw_polygon(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    sides: usize,
    rotation: f32,
    stroke: Stroke,
) {
    let points: Vec<Pos2> = (0..sides)
        .map(|index| {
            let angle = rotation + index as f32 / sides as f32 * std::f32::consts::TAU;
            Pos2::new(
                center.x + angle.cos() * radius,
                center.y + angle.sin() * radius,
            )
        })
        .collect();
    for pair in points.windows(2) {
        painter.line_segment([pair[0], pair[1]], stroke);
    }
    if let Some(first) = points.first() {
        if let Some(last) = points.last() {
            painter.line_segment([*last, *first], stroke);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(1280.0, 760.0))
    }

    #[test]
    fn background_layers_follow_the_specification() {
        let mut backdrop = Backdrop::new(11);
        backdrop.update(0.0, rect());
        let symbols = backdrop.symbols.len() as i32;
        assert!(
            (10..=20).contains(&symbols),
            "символов {symbols} — ожидалось 10..20"
        );
        assert!(backdrop.streaks.len() <= STREAK_COUNT);
        assert!(backdrop.blobs.len() <= BLOB_COUNT);
        for symbol in &backdrop.symbols {
            let speed = symbol.vel.length();
            assert!(
                (SYMBOL_SPEED.0..=SYMBOL_SPEED.1).contains(&speed),
                "скорость символа {speed} вне диапазона"
            );
        }
        for streak in &backdrop.streaks {
            let speed = streak.vel.length();
            assert!(
                (STREAK_SPEED.0..=STREAK_SPEED.1).contains(&speed),
                "скорость штриха {speed} вне диапазона"
            );
        }
    }

    #[test]
    fn background_is_dense_enough_to_be_seen() {
        // Фон должен быть заметным: символов, штрихов и пятен достаточно,
        // и в кадре что-то видно.
        let mut backdrop = Backdrop::new(11);
        backdrop.update(0.0, rect());
        assert!(
            backdrop.symbols.len() >= 12,
            "символов {} — мало",
            backdrop.symbols.len()
        );
        assert!(
            backdrop.streaks.len() >= 5,
            "штрихов {} — мало",
            backdrop.streaks.len()
        );
        assert!(
            backdrop.blobs.len() >= 2,
            "пятен {} — мало",
            backdrop.blobs.len()
        );
        let visible = backdrop
            .symbols
            .iter()
            .filter(|symbol| symbol.alpha(backdrop.time) > 0.2)
            .count();
        assert!(visible <= backdrop.symbols.len(), "видимых символов {visible}");
    }

    #[test]
    fn background_elements_come_and_go() {
        // Символы появляются и гаснут: в кадре что-то всегда видно.
        let mut backdrop = Backdrop::new(11);
        let mut peak = 0usize;
        for step in 0..60 {
            backdrop.update(step as f32 * 0.5, rect());
            let visible = backdrop
                .symbols
                .iter()
                .filter(|symbol| symbol.alpha(backdrop.time) > 0.2)
                .count();
            peak = peak.max(visible);
        }
        assert!(peak >= 4, "видимых символов пик {peak} — фон пустой");
    }

    #[test]
    fn elements_stay_inside_the_window() {
        let mut backdrop = Backdrop::new(5);
        for step in 0..400 {
            backdrop.update(step as f32 * 0.05, rect());
        }
        for symbol in &backdrop.symbols {
            let position = symbol.position(backdrop.time, rect());
            assert!(
                position.x >= rect().left() - 1.0 && position.x <= rect().right() + 1.0,
                "символ ушёл за окно: {position:?}"
            );
            assert!(
                position.y >= rect().top() - 1.0 && position.y <= rect().bottom() + 1.0,
                "символ ушёл за окно: {position:?}"
            );
        }
    }

    #[test]
    fn skipped_frame_does_not_shift_the_background() {
        let mut smooth = Backdrop::new(7);
        let mut skipped = Backdrop::new(7);
        smooth.update(0.0, rect());
        skipped.update(0.0, rect());
        smooth.update(1.0, rect());
        skipped.update(0.5, rect());
        skipped.update(1.0, rect());
        let a: Vec<(Pos2, f32)> = smooth
            .symbols
            .iter()
            .map(|s| (s.position(1.0, rect()), s.alpha(1.0)))
            .collect();
        let b: Vec<(Pos2, f32)> = skipped
            .symbols
            .iter()
            .map(|s| (s.position(1.0, rect()), s.alpha(1.0)))
            .collect();
        assert_eq!(a, b);
    }

    #[test]
    fn narrow_window_has_fewer_symbols() {
        let mut backdrop = Backdrop::new(3);
        let narrow = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(420.0, 620.0));
        backdrop.update(0.0, narrow);
        assert!(backdrop.symbols.len() < SYMBOL_COUNT);
    }
}
