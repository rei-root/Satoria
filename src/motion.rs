//! Уважение системной настройки «уменьшить анимацию».
//!
//! Требование R10: системная настройка уменьшения движения учитывается —
//! частицы замирают, переходы упрощаются.
//!
//! Источники, которые читаются без GTK:
//! 1. переменная окружения `SATORIA_REDUCE_MOTION` (1/true — включено);
//! 2. файл настроек GTK `~/.config/gtk-3.0/settings.ini`, ключ
//!    `gtk-enable-animations=false` — так настройку хранят GNOME и KDE.

use std::path::PathBuf;

/// Переменная окружения, принудительно уменьшающая движение.
pub const ENV_VAR: &str = "SATORIA_REDUCE_MOTION";

/// Время сглаживания темпа, с: скорость анимации меняется плавно.
pub const TEMPO_SMOOTHING: f32 = 1.6;

/// Максимальный шаг часов, с: после долгого простоя фаза не прыгает.
pub const MAX_FRAME_STEP: f32 = 2.0;

/// Максимальная частота долей, с которыми пульсирует фон, ударов в секунду.
pub const MAX_BEATS_PER_SECOND: f32 = 6.0;

/// Часы декоративной анимации: фаза и сглаженный темп.
///
/// Темп меняет только скорость движения: фаза копится по реальному времени,
/// поэтому смена оценки темпа не сдвигает картинку (владелец: «подстройка под
/// темп сделала анимацию ещё дёрганнее»).
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    /// Фаза анимации.
    pub phase: f32,
    /// Сглаженный множитель темпа.
    pub tempo: f32,
    /// Сглаженный темп, ударов в минуту: по нему идут доли.
    pub bpm: f32,
    /// Счётчик долей: по нему фон пульсирует в ритме трека.
    pub beat: f32,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            phase: 0.0,
            tempo: 1.0,
            bpm: 0.0,
            beat: 0.0,
        }
    }
}

impl Clock {
    /// Продвинуть часы на `dt` секунд.
    ///
    /// `target` — целевой множитель темпа, `bpm` — оценка темпа трека
    /// (0 — темпа нет, долей не будет).
    ///
    /// `dt` — реальное время кадра: пропущенный кадр не сдвигает картинку,
    /// потому что фаза считается по времени, а не по кадрам.
    pub fn advance(&mut self, dt: f32, target: f32, bpm: f32) {
        let dt = dt.clamp(0.0, MAX_FRAME_STEP);
        let alpha = 1.0 - (-dt / TEMPO_SMOOTHING).exp();
        self.tempo += (target - self.tempo) * alpha;
        self.phase += dt * self.tempo;
        // Темп тоже сглаживается: сырая оценка дрожит, а фон не должен дышать.
        self.bpm += (bpm - self.bpm) * alpha;
        // Доли: темп задаёт их частоту (ударов в минуту → доли в секунду).
        let beats = (self.bpm / 60.0).clamp(0.0, MAX_BEATS_PER_SECOND);
        self.beat += dt * beats;
    }

    /// Пульс доли: 1 в начале доли и быстро спадает.
    ///
    /// Пульс — это «ритм» фона: без него темп меняет только скорость
    /// движения, а музыка не читается (владелец: «не подстраивается под темп
    /// и ритм трека»).
    pub fn pulse(&self) -> f32 {
        if self.bpm <= 0.0 {
            return 0.0;
        }
        let part = self.beat - self.beat.floor();
        (1.0 - part).powi(3)
    }
}

/// Включено ли уменьшение движения.
pub fn system_reduce_motion() -> bool {
    if let Ok(value) = std::env::var(ENV_VAR) {
        let value = value.trim().to_ascii_lowercase();
        if value == "1" || value == "true" || value == "yes" {
            return true;
        }
        if value == "0" || value == "false" || value == "no" {
            return false;
        }
    }
    gtk_settings_disable_animations().unwrap_or(false)
}

/// Прочитать `gtk-enable-animations` из файла настроек GTK.
fn gtk_settings_disable_animations() -> Option<bool> {
    let mut path: PathBuf = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(value) => PathBuf::from(value),
        None => {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/"));
            home.join(".config")
        }
    }
    .join("gtk-3.0")
    .join("settings.ini");
    if !path.exists() {
        path = PathBuf::from("/etc/gtk-3.0/settings.ini");
    }
    let content = std::fs::read_to_string(path).ok()?;
    animations_disabled_in(&content)
}

/// Разбор настроек GTK: `gtk-enable-animations=false` — движение уменьшено.
fn animations_disabled_in(content: &str) -> Option<bool> {
    for line in content.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("gtk-enable-animations=") {
            return Some(value.trim().eq_ignore_ascii_case("false"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_var_forces_reduce_motion() {
        // Значение читается на каждом вызове, поэтому проверяем разбор строки.
        std::env::set_var(ENV_VAR, "1");
        assert!(system_reduce_motion());
        std::env::set_var(ENV_VAR, "0");
        assert!(!system_reduce_motion());
        std::env::remove_var(ENV_VAR);
    }

    #[test]
    fn gtk_settings_are_parsed() {
        assert_eq!(animations_disabled_in("[Settings]\ngtk-enable-animations=false\n"), Some(true));
        assert_eq!(animations_disabled_in("[Settings]\ngtk-enable-animations=true\n"), Some(false));
        assert_eq!(animations_disabled_in("[Settings]\ngtk-theme-name=Adwaita\n"), None);
        assert_eq!(animations_disabled_in(""), None);
    }

    #[test]
    fn tempo_change_does_not_jump_the_phase() {
        // Резкая смена оценки темпа меняет скорость, а не положение фазы:
        // картинка не смещается (владелец: «темп не должен вносить рывки»).
        let mut clock = Clock::default();
        clock.advance(0.5, 1.0, 120.0);
        let before = clock.phase;
        clock.advance(0.016, 2.0, 180.0);
        let step = clock.phase - before;
        assert!(step < 0.05, "фаза прыгнула на {step}");
    }

    #[test]
    fn tempo_is_smoothed() {
        let mut clock = Clock::default();
        clock.advance(0.016, 2.0, 180.0);
        assert!(
            clock.tempo < 1.1,
            "темп должен сглаживаться, а не прыгать: {}",
            clock.tempo
        );
        for _ in 0..400 {
            clock.advance(0.016, 2.0, 180.0);
        }
        assert!(clock.tempo > 1.9, "темп должен дойти до цели: {}", clock.tempo);
    }

    #[test]
    fn the_clock_counts_beats() {
        // Доли идут в темпе трека: при 120 BPM — две доли в секунду.
        let mut clock = Clock::default();
        for _ in 0..300 {
            clock.advance(1.0 / 30.0, 1.0, 120.0);
        }
        let beats = clock.beat;
        // Темп разгоняется плавно, поэтому за 10 с набегает чуть меньше двух
        // десятков долей, а не ровно двадцать.
        assert!(beats > 15.0 && beats < 20.0, "долей за 10 с: {beats}");
        // Пульс есть только при темпе: без ритма фону пульсировать нечем.
        let mut calm = Clock::default();
        calm.advance(0.5, 1.0, 0.0);
        assert!(calm.pulse() <= 0.0, "без темпа пульса быть не должно");
        // Пульс острый: в начале доли он единичный.
        let mut beat = Clock::default();
        beat.advance(0.5, 1.0, 120.0);
        assert!(beat.pulse() > 0.0, "пульс должен быть в начале доли");
    }

    #[test]
    fn skipped_frame_keeps_the_phase_continuous() {
        // Пропущенный кадр не должен сдвигать фазу: она считается по
        // реальному времени.
        let mut smooth = Clock::default();
        let mut skipped = Clock::default();
        smooth.advance(0.0, 1.0, 120.0);
        skipped.advance(0.0, 1.0, 120.0);
        smooth.advance(1.0, 1.0, 120.0);
        skipped.advance(0.5, 1.0, 120.0);
        skipped.advance(0.5, 1.0, 120.0);
        assert!((smooth.phase - skipped.phase).abs() < 1e-5);
    }
}
