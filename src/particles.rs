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

/// Диапазон скорости частиц, px/s (спецификация фоновой анимации).
pub const PARTICLE_SPEED: (f32, f32) = (4.0, 12.0);
/// Число частиц на большом экране (спецификация: 40–80).
pub const PARTICLE_COUNT: (usize, usize) = (40, 80);
/// Площадь окна, приходящаяся на одну частицу.
pub const AREA_PER_PARTICLE: f32 = 12_000.0;

/// Время, за которым частица проявляется или гаснет, с.
pub const PRESENCE_TAU: f32 = 0.35;

/// Отражение значения внутрь отрезка: треугольная волна.
///
/// Частица выходит за край и возвращается — без изменения скорости, поэтому
/// движение остаётся гладким.
pub fn reflect(value: f32, min: f32, max: f32) -> f32 {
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
    /// Насколько частица видна: 1 — видна, 0 — гаснет.
    ///
    /// Плотность слоя меняется плавно: лишние частицы не исчезают разом,
    /// а гаснут, а новые проявляются. Поэтому просадка кадров не выглядит
    /// скачком на глазах.
    pub presence: f32,
}

impl Particle {
    /// Прозрачность по остатку жизни: плавное появление и исчезновение.
    ///
    /// `phase` идёт от 1 (только что появилась) к 0 (умирает), поэтому
    /// яркость — синус от полупериода: ровно в начале и плавно в ноль.
    /// Видимость слоя (плотность) добавляется вторым множителем.
    pub fn alpha(&self) -> f32 {
        let phase = (self.life / self.max_life.max(0.001)).clamp(0.0, 1.0);
        (phase * std::f32::consts::FRAC_PI_2).sin() * self.presence.clamp(0.0, 1.0)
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

    /// Вместимость слоя: сколько частиц одновременно видно.
    ///
    /// Значение — цель, а не мгновенное состояние: лишние частицы гаснут, а
    /// новые проявляются, поэтому плотность меняется плавно.
    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity.clamp(0, 512);
    }

    /// Текущее число частиц.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Пуст ли слой.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn spawn(&mut self, rect: Rect, energy: f32, time: f32) -> Particle {
        let pos = Pos2::new(
            self.rng.range(rect.left(), rect.right()),
            self.rng.range(rect.top(), rect.bottom()),
        );
        let angle = self.rng.range(0.0, std::f32::consts::TAU);
        // Темп трека в скорость частицы не входит: скорость задаёт фаза
        // анимации, а она идёт в темпе музыки. Так темп меняет скорость
        // сразу у всех частиц, а не только у тех, что появились сейчас.
        // Энергия музыки ускоряет: слой оживает вместе со звуком.
        let energy_factor = 1.0 + energy * 0.25;
        let speed = self.rng.range(PARTICLE_SPEED.0, PARTICLE_SPEED.1) * energy_factor;
        let life = self.rng.range(3.0, 9.0);
        // Лёгкий подъём: частицы медленно всплывают, как в спецификации.
        let drift = 1.0;
        Particle {
            pos,
            origin: pos,
            born: time,
            vel: Vec2::new(angle.cos() * speed, angle.sin() * speed - drift),
            life,
            max_life: life,
            size: self.rng.range(1.0, 2.6),
            accent_mix: self.rng.next_f32(),
            cross: self.rng.next_f32() > 0.82,
            presence: 0.0,
        }
    }

    /// Пересчитать частицы на момент `time`.
    ///
    /// `time` — фаза анимации: она копится со скоростью, заданной темпом
    /// трека, поэтому частицы движутся в ритме музыки, и смена темпа
    /// меняет скорость сразу, без рывка.
    ///
    /// `energy` — энергия музыки в диапазоне 0..1. Позиция частицы — функция
    /// времени с момента появления, поэтому пропущенный кадр не сдвигает
    /// картинку: частица оказывается там, где была бы и при нормальном
    /// темпе кадров.
    pub fn update(&mut self, time: f32, rect: Rect, energy: f32) {
        let dt = (time - self.time).max(0.0);
        self.time = time;
        let target = self.capacity;
        // Слой держит запас частиц: лишние гаснут, а не исчезают разом.
        while self.items.len() < target {
            let mut particle = self.spawn(rect, energy, time);
            particle.presence = 0.0;
            self.items.push(particle);
        }
        // Видимость каждой частицы едет к своей цели: у первых — проявление,
        // у остальных — затухание.
        let step = 1.0 - (-dt / PRESENCE_TAU).exp();
        for (index, particle) in self.items.iter_mut().enumerate() {
            let wanted = if index < target { 1.0 } else { 0.0 };
            particle.presence += (wanted - particle.presence) * step;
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
    }

    /// Нарисовать частицы.
    ///
    /// `pulse` — пульс доли 0..1: на каждой доле частицы вспыхивают, и ритм
    /// трека виден не только по скорости движения.
    pub fn draw(&self, painter: &Painter, accent: Color32, secondary: Color32, pulse: f32) {
        let beat = 1.0 + pulse.clamp(0.0, 1.0) * 0.5;
        for particle in &self.items {
            let alpha = particle.alpha() * beat;
            if alpha <= 0.01 {
                continue;
            }
            let color = secondary.lerp_to_gamma(accent, particle.accent_mix);
            let glow = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (alpha * 0.4 * 255.0) as u8);
            let core = Color32::from_rgba_unmultiplied(
                color.r(),
                color.g(),
                color.b(),
                (alpha * 255.0) as u8,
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
        a.update(0.016, rect(), 0.5);
        b.update(0.016, rect(), 0.5);
        let pa: Vec<(Pos2, f32)> = a.items.iter().map(|p| (p.pos, p.life)).collect();
        let pb: Vec<(Pos2, f32)> = b.items.iter().map(|p| (p.pos, p.life)).collect();
        assert_eq!(pa, pb);
    }

    #[test]
    fn capacity_is_respected() {
        let mut particles = Particles::new(7);
        particles.set_capacity(30);
        for _ in 0..20 {
            particles.update(0.016, rect(), 0.2);
        }
        assert!(particles.len() <= 30, "частиц {}", particles.len());
        assert!(particles.len() > 0);
    }

    #[test]
    fn particles_stay_inside_rect() {
        let mut particles = Particles::new(3);
        particles.set_capacity(40);
        for step in 0..200 {
            particles.update(step as f32 * 0.05, rect(), 0.9);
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
        calm.update(0.05, rect(), 0.0);
        loud.update(0.05, rect(), 1.0);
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
        smooth.update(0.0, rect(), 0.5);
        skipped.update(0.0, rect(), 0.5);
        smooth.update(1.0, rect(), 0.5);
        skipped.update(0.5, rect(), 0.5);
        skipped.update(1.0, rect(), 0.5);
        let smooth_pos: Vec<Pos2> = smooth.items.iter().map(|p| p.pos).collect();
        let skipped_pos: Vec<Pos2> = skipped.items.iter().map(|p| p.pos).collect();
        assert_eq!(smooth_pos, skipped_pos);
    }

    #[test]
    fn tempo_phase_makes_particles_move_at_the_music_speed() {
        // Фаза анимации идёт в темпе музыки: за одну фазу частица проходит
        // тем больше, чем быстрее темп. Поэтому темп меняет скорость сразу
        // у всех частиц, а не только у новых.
        let mut fast = Particles::new(21);
        let mut slow = Particles::new(21);
        fast.set_capacity(8);
        slow.set_capacity(8);
        fast.update(0.0, rect(), 0.5);
        slow.update(0.0, rect(), 0.5);
        // Фаза быстрого трека идёт в полтора раза быстрее.
        fast.update(1.5, rect(), 0.5);
        slow.update(1.0, rect(), 0.5);
        let fast_travel: f32 = fast
            .items
            .iter()
            .map(|p| (p.pos - p.origin).length())
            .sum();
        let slow_travel: f32 = slow
            .items
            .iter()
            .map(|p| (p.pos - p.origin).length())
            .sum();
        assert!(
            fast_travel > slow_travel * 1.4,
            "быстрый темп должен двигать частицы быстрее: {fast_travel} против {slow_travel}"
        );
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
            presence: 1.0,
        };
        assert!(particle.alpha() < 0.01);
        let mut fresh = particle.clone();
        fresh.life = fresh.max_life;
        assert!(fresh.alpha() > 0.99, "свежая частица должна быть яркой");
        let mut half = fresh.clone();
        half.life = half.max_life / 2.0;
        assert!(half.alpha() > 0.5 && half.alpha() < 0.8);
    }

    #[test]
    fn density_changes_gradually() {
        // Просадка кадров не должна выглядеть скачком: лишние частицы
        // гаснут, а не исчезают за один кадр.
        let mut particles = Particles::new(17);
        particles.set_capacity(40);
        particles.update(0.0, rect(), 0.3);
        particles.update(0.5, rect(), 0.3);
        let bright = particles
            .items
            .iter()
            .filter(|particle| particle.alpha() > 0.5)
            .count();
        assert!(bright > 0, "частицы должны проявляться");
        particles.set_capacity(4);
        particles.update(0.6, rect(), 0.3);
        let visible = particles
            .items
            .iter()
            .filter(|particle| particle.alpha() > 0.5)
            .count();
        assert!(
            visible > 4,
            "лишние частицы не должны исчезать разом: видимых {visible}"
        );
    }

    #[test]
    fn hidden_particles_do_not_count_as_visible() {
        let mut particles = Particles::new(19);
        particles.set_capacity(8);
        for step in 0..40 {
            particles.update(step as f32 * 0.05, rect(), 0.3);
        }
        let bright = particles
            .items
            .iter()
            .filter(|particle| particle.alpha() > 0.2)
            .count();
        assert!(bright <= 8, "видимых частиц {bright} при вместимости 8");
    }
}
