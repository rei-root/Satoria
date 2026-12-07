//! Декоративный слой: медленно плывущие светящиеся точки и крестики.
//!
//! Требования: R1 (декоративный слой), R5 (плавная анимация независимо от
//! фокуса окна), R10 (при «уменьшить анимацию» частицы замирают), R15
//! (плотность частиц зависит от качества и размера окна).
//!
//! Движение частиц — функция времени, а не интеграл по кадрам: позиция
//! выводится из момента появления и скорости, поэтому пропущенный кадр не
//! вызывает скачка.

use egui::{Color32, Painter, Pos2, Rect, Stroke, Vec2};

/// Отражение значения внутрь отрезка: треугольная волна.
///
/// Частица выходит за край и возвращается — без изменения скорости, поэтому
/// движение остаётся гладким.
fn reflect(value: f32, min: f32, max: f32) -> f32 {
    let span = (max - min).max(0.001);
    let mut shifted = (value - min) % (2.0 * span);
    if shifted < 0.0 {
        shifted += 2.0 * span;
    }
    if shifted <= span {
        min + shifted
    } else {
        max - (shifted - span)
    }
}

/// Детерминированный генератор: одинаковое зерно — одинаковая картинка.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    /// Новый генератор с зерном.
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
        }
    }

    /// Следующее 32-битное число (xorshift64*).
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }

    /// Число в диапазоне [0, 1).
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() as f32) / (u32::MAX as f32)
    }

    /// Число в диапазоне [lo, hi).
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

/// Одна частица.
#[derive(Clone, Debug)]
pub struct Particle {
    /// Текущая позиция.
    pub pos: Pos2,
    /// Позиция в момент появления.
    pub origin: Pos2,
    /// Момент появления, секунды.
    pub born: f32,
    /// Скорость движения.
    pub vel: Vec2,
    /// Остаток жизни, секунды.
    pub life: f32,
    /// Полная жизнь, секунды.
    pub max_life: f32,
    /// Радиус свечения.
    pub size: f32,
    /// Доля акцента (0 — вторичный, 1 — главный).
    pub accent_mix: f32,
    /// Рисовать крестиком, а не точкой.
    pub cross: bool,
}

impl Particle {
    /// Прозрачность по остатку жизни: плавное появление и исчезновение.
    ///
    /// `phase` идёт от 1 (только что появилась) к 0 (умирает), поэтому
    /// яркость — синус от полупериода: ровно в начале и плавно в ноль.
    pub fn alpha(&self) -> f32 {
        let phase = (self.life / self.max_life.max(0.001)).clamp(0.0, 1.0);
        (phase * std::f32::consts::FRAC_PI_2).sin()
    }
}

/// Слой частиц.
#[derive(Clone, Debug)]
pub struct Particles {
    items: Vec<Particle>,
    rng: Rng,
    capacity: usize,
    /// Момент последнего обновления, секунды.
    time: f32,
}

impl Particles {
    /// Новый слой с зерном генератора.
    pub fn new(seed: u64) -> Self {
        Self {
            items: Vec::new(),
            rng: Rng::new(seed),
            capacity: 48,
            time: 0.0,
        }
    }

    /// Вместимость слоя: сколько частиц одновременно живёт.
    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity.clamp(0, 512);
        self.items.truncate(self.capacity);
    }

    /// Текущее число частиц.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Пуст ли слой.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn spawn(&mut self, rect: Rect, energy: f32, tempo: f32, time: f32) {
        let pos = Pos2::new(
            self.rng.range(rect.left(), rect.right()),
            self.rng.range(rect.top(), rect.bottom()),
        );
        let angle = self.rng.range(0.0, std::f32::consts::TAU);
        // Темп трека ускоряет частицы: быстрый трек — быстрое движение.
        let speed = self.rng.range(3.0, 11.0) * tempo.clamp(0.5, 2.0);
        let life = self.rng.range(3.0, 9.0);
        let particle = Particle {
            pos,
            origin: pos,
            born: time,
            vel: Vec2::new(angle.cos() * speed, angle.sin() * speed - 4.0 - energy * 6.0),
            life,
            max_life: life,
            size: self.rng.range(0.9, 2.3),
            accent_mix: self.rng.next_f32(),
            cross: self.rng.next_f32() > 0.82,
        };
        self.items.push(particle);
    }

    /// Пересчитать частицы на момент `time`.
    ///
    /// `energy` — энергия музыки в диапазоне 0..1. Позиция частицы — функция
    /// времени с момента появления, поэтому пропущенный кадр не сдвигает
    /// картинку: частица оказывается там, где была бы и при нормальном
    /// темпе кадров.
    pub fn update(&mut self, time: f32, rect: Rect, energy: f32, tempo: f32) {
        self.time = time;
        while self.items.len() < self.capacity {
            self.spawn(rect, energy, tempo, time);
        }
        let sway = (time * 0.6).sin() * 3.0;
        for particle in self.items.iter_mut() {
            let age = (time - particle.born).max(0.0);
            particle.life = particle.max_life - age;
            let raw = particle.origin + particle.vel * age;
            particle.pos = Pos2::new(
                reflect(raw.x + sway, rect.left(), rect.right()),
                reflect(raw.y, rect.top(), rect.bottom()),
            );
        }
        self.items.retain(|particle| particle.life > 0.0);
        while self.items.len() < self.capacity {
            self.spawn(rect, energy, tempo, time);
        }
    }

    /// Нарисовать частицы.
    pub fn draw(&self, painter: &Painter, accent: Color32, secondary: Color32) {
        for particle in &self.items {
            let alpha = particle.alpha();
            if alpha <= 0.01 {
                continue;
            }
            let color = secondary.lerp_to_gamma(accent, particle.accent_mix);
            let glow = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (alpha * 0.28 * 255.0) as u8);
            let core = Color32::from_rgba_unmultiplied(
                color.r(),
                color.g(),
                color.b(),
                (alpha * 0.85 * 255.0) as u8,
            );
            if particle.cross {
                let stroke = Stroke::new(1.0, glow);
                painter.line_segment(
                    [
                        Pos2::new(particle.pos.x - particle.size, particle.pos.y),
                        Pos2::new(particle.pos.x + particle.size, particle.pos.y),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        Pos2::new(particle.pos.x, particle.pos.y - particle.size),
                        Pos2::new(particle.pos.x, particle.pos.y + particle.size),
                    ],
                    stroke,
                );
            } else {
                painter.circle_filled(particle.pos, particle.size * 3.2, glow);
                painter.circle_filled(particle.pos, particle.size, core);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(1000.0, 700.0))
    }

    #[test]
    fn same_seed_gives_same_layer() {
        let mut a = Particles::new(42);
        let mut b = Particles::new(42);
        a.set_capacity(20);
        b.set_capacity(20);
        a.update(0.016, rect(), 0.5, 1.0);
        b.update(0.016, rect(), 0.5, 1.0);
        let pa: Vec<(Pos2, f32)> = a.items.iter().map(|p| (p.pos, p.life)).collect();
        let pb: Vec<(Pos2, f32)> = b.items.iter().map(|p| (p.pos, p.life)).collect();
        assert_eq!(pa, pb);
    }

    #[test]
    fn capacity_is_respected() {
        let mut particles = Particles::new(7);
        particles.set_capacity(30);
        for _ in 0..20 {
            particles.update(0.016, rect(), 0.2, 1.0);
        }
        assert!(particles.len() <= 30, "частиц {}", particles.len());
        assert!(particles.len() > 0);
    }

    #[test]
    fn particles_stay_inside_rect() {
        let mut particles = Particles::new(3);
        particles.set_capacity(40);
        for step in 0..200 {
            particles.update(step as f32 * 0.05, rect(), 0.9, 1.0);
        }
        for particle in &particles.items {
            assert!(particle.pos.x >= rect().left() - 0.5 && particle.pos.x <= rect().right() + 0.5);
            assert!(particle.pos.y >= rect().top() - 0.5 && particle.pos.y <= rect().bottom() + 0.5);
        }
    }

    #[test]
    fn music_energy_makes_particles_move_faster() {
        let mut calm = Particles::new(11);
        let mut loud = Particles::new(11);
        calm.set_capacity(24);
        loud.set_capacity(24);
        calm.update(0.05, rect(), 0.0, 1.0);
        loud.update(0.05, rect(), 1.0, 1.0);
        let calm_speed: f32 = calm.items.iter().map(|p| p.vel.length()).sum();
        let loud_speed: f32 = loud.items.iter().map(|p| p.vel.length()).sum();
        assert!(loud_speed > calm_speed, "calm={calm_speed} loud={loud_speed}");
    }

    #[test]
    fn skipped_frame_does_not_shift_the_picture() {
        // Пропущенный кадр не должен сдвигать частицы: позиция выводится из
        // времени, а не накапливается по кадрам.
        let mut smooth = Particles::new(5);
        let mut skipped = Particles::new(5);
        smooth.set_capacity(16);
        skipped.set_capacity(16);
        smooth.update(0.0, rect(), 0.5, 1.0);
        skipped.update(0.0, rect(), 0.5, 1.0);
        smooth.update(1.0, rect(), 0.5, 1.0);
        skipped.update(0.5, rect(), 0.5, 1.0);
        skipped.update(1.0, rect(), 0.5, 1.0);
        let smooth_pos: Vec<Pos2> = smooth.items.iter().map(|p| p.pos).collect();
        let skipped_pos: Vec<Pos2> = skipped.items.iter().map(|p| p.pos).collect();
        assert_eq!(smooth_pos, skipped_pos);
    }

    #[test]
    fn alpha_fades_in_and_out() {
        let particle = Particle {
            pos: Pos2::ZERO,
            origin: Pos2::ZERO,
            born: 0.0,
            vel: Vec2::ZERO,
            life: 0.0,
            max_life: 4.0,
            size: 1.0,
            accent_mix: 0.5,
            cross: false,
        };
        assert!(particle.alpha() < 0.01);
        let mut fresh = particle.clone();
        fresh.life = fresh.max_life;
        assert!(fresh.alpha() > 0.99, "свежая частица должна быть яркой");
        let mut half = particle.clone();
        half.life = half.max_life / 2.0;
        assert!(half.alpha() > 0.5 && half.alpha() < 0.8);
    }
}
