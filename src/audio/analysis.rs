//! Анализ аудиосигнала: пики формы волны и полосы спектра.
//!
//! Требования: R7 (визуализация по реальному сигналу), R15 (расчёт вне UI-потока).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

/// Размер FFT.
pub const FFT_SIZE: usize = 1024;
/// Число столбцов формы волны.
pub const WAVE_COLUMNS: usize = 240;
/// Число полос спектра.
pub const SPECTRUM_BANDS: usize = 64;

/// Шаг сетки оценки темпа: примерно 11,6 мс при 44,1 кГц.
pub const TEMPO_HOP: usize = 512;

/// Границы темпа, ударов в минуту.
pub const TEMPO_MIN: f32 = 60.0;
/// Верхняя граница темпа.
pub const TEMPO_MAX: f32 = 190.0;

/// Нижняя граница множителя скорости визуала.
pub const TEMPO_FACTOR_MIN: f32 = 0.45;
/// Верхняя граница множителя скорости визуала.
pub const TEMPO_FACTOR_MAX: f32 = 1.9;
/// Насколько нелинейно темп меняет скорость.
///
/// Темп делится не линейно, а степенной: медленный темп замедляет заметно
/// сильнее, чем быстрый ускоряет. При 70 BPM множитель 0,45 — эмбиент
/// выглядит спокойно; при 180 BPM — 1,9, рок и брейккор заметно быстрее.
pub const TEMPO_FACTOR_GAMMA: f32 = 1.6;

/// На сколько ударов в минуту темп меняется за один шаг оценки.
///
/// Оценка темпа приходит пачками; без ограничения темп прыгал бы между
/// значениями, а скорость анимации скакала вместе с ним. Шаг намеренно
/// мелкий: за секунду темп не может уехать больше чем на 12 BPM — иначе фон
/// дышит вместо того, чтобы подстраиваться (владелец: «фон не подстраивается
/// под темп»).
pub const MAX_BPM_STEP: f32 = 0.4;

/// Сколько шагов нужно, чтобы первая оценка темпа была надёжной.
///
/// Шаг сетки — 512 сэмплов, то есть 64 шага — это меньше секунды звука, и на
/// такой короткой истории автокорреляция путает соседние периоды: оценка
/// сразу появляется, но с ошибкой в десятки BPM. 96 шагов — это чуть больше
/// секунды, и оценка сразу близка к настоящей.
pub const TEMPO_MIN_STEPS: usize = 96;

/// Кадр анализа: всё, что нужно нарисовать.
#[derive(Clone, Debug, Default)]
pub struct AnalysisFrame {
    /// Пики волны: (минимум, максимум) по столбцам.
    pub waveform: Vec<(f32, f32)>,
    /// Полосы спектра, значения 0..1.
    pub spectrum: Vec<f32>,
    /// Энергия сигнала 0..1 — для реакции декоративного слоя.
    pub energy: f32,
    /// Оценка темпа, ударов в минуту; 0 — темп не определён.
    pub tempo_bpm: f32,
}

impl AnalysisFrame {
    /// Плавный переход к другому кадру: смешивание по `t` (0..1).
    ///
    /// Кадры анализа приходят пачками примерно раз в 90 мс. Показывать их
    /// как есть — значит видеть ступеньки: визуализация идёт рывками.
    /// Смешивание соседних кадров делает движение непрерывным.
    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let waveform = if other.waveform.is_empty() {
            // Кадров больше нет (трек остановился): прежняя волна остаётся и
            // гаснет плавно, а не обрывается.
            self.waveform.clone()
        } else if self.waveform.len() == other.waveform.len() {
            self.waveform
                .iter()
                .zip(other.waveform.iter())
                .map(|((a_min, a_max), (b_min, b_max))| {
                    (mix(*a_min, *b_min), mix(*a_max, *b_max))
                })
                .collect()
        } else {
            // Другой трек — его волна целиком.
            other.waveform.clone()
        };
        let spectrum = if other.spectrum.is_empty() {
            self.spectrum.clone()
        } else if self.spectrum.len() == other.spectrum.len() {
            self.spectrum
                .iter()
                .zip(other.spectrum.iter())
                .map(|(a, b)| mix(*a, *b))
                .collect()
        } else {
            other.spectrum.clone()
        };
        Self {
            waveform,
            spectrum,
            energy: mix(self.energy, other.energy),
            tempo_bpm: other.tempo_bpm,
        }
    }

    /// Приглушить сигнал: волна и спектр затухают в ноль.
    ///
    /// Когда трек остановился, кадров больше нет, но визуализация не должна
    /// замирать на последнем состоянии (владелец: «аудиовизуализаторы при
    /// остановке трека должны плавно стухать»).
    pub fn silenced(&self, t: f32) -> Self {
        let k = (1.0 - t.clamp(0.0, 1.0)).max(0.0);
        Self {
            waveform: self
                .waveform
                .iter()
                .map(|(min, max)| (min * k, max * k))
                .collect(),
            spectrum: self.spectrum.iter().map(|value| value * k).collect(),
            energy: self.energy * k,
            tempo_bpm: self.tempo_bpm,
        }
    }
}

/// Оценщик темпа: энергия нижних полос и автокорреляция переходов.
///
/// Требование R8: темп трека определяется по сигналу — из энергии нижних
/// полос получается огибающая переходов, а её автокорреляция даёт период
/// ударов.
pub struct TempoTracker {
    /// Накопленные сэмплы текущего окна.
    pending: Vec<f32>,
    /// Энергия низких частот по сетке.
    energy: VecDeque<f32>,
    /// Огибающая переходов: рост энергии.
    onsets: VecDeque<f32>,
    /// Последняя оценка темпа, BPM.
    bpm: f32,
    /// Частота сэмплов файла.
    rate: u32,
}

impl Default for TempoTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl TempoTracker {
    /// Новый оценщик темпа.
    pub fn new() -> Self {
        Self {
            pending: Vec::new(),
            energy: VecDeque::new(),
            onsets: VecDeque::new(),
            bpm: 0.0,
            rate: 44_100,
        }
    }

    /// Обработать блок сэмплов; вернуть оценку темпа, BPM.
    ///
    /// Темп сглаживается: он не должен прыгать между кадрами.
    pub fn update(&mut self, samples: &[f32], rate: u32) -> f32 {
        if rate == 0 {
            return self.bpm;
        }
        self.rate = rate;
        self.pending.extend_from_slice(samples);
        // Низкие частоты: однополюсный фильтр около 150 Гц.
        let alpha = 1.0 - (-2.0 * std::f32::consts::PI * 150.0 / rate as f32).exp();
        let mut low = 0.0f32;
        let mut previous = self.energy.back().copied().unwrap_or(0.0);
        while self.pending.len() >= TEMPO_HOP {
            let hop: Vec<f32> = self.pending.drain(..TEMPO_HOP).collect();
            let mut sum = 0.0f32;
            for sample in hop {
                low += alpha * (sample - low);
                sum += low * low;
            }
            let energy = (sum / TEMPO_HOP as f32).sqrt();
            let onset = (energy - previous).max(0.0);
            previous = energy;
            self.energy.push_back(energy);
            self.onsets.push_back(onset);
        }
        // История: около восьми секунд.
        let max_hops = (8.0 * rate as f32 / TEMPO_HOP as f32) as usize;
        while self.onsets.len() > max_hops {
            self.onsets.pop_front();
            self.energy.pop_front();
        }
        if let Some(estimate) = self.estimate() {
            self.bpm = if self.bpm <= 0.0 {
                estimate
            } else {
                // Темп не должен прыгать: шаг ограничен, поэтому скорость
                // анимации меняется плавно, а не рывком.
                let smoothed = self.bpm * 0.85 + estimate * 0.15;
                let step = (smoothed - self.bpm).clamp(-MAX_BPM_STEP, MAX_BPM_STEP);
                self.bpm + step
            };
        }
        self.bpm
    }

    /// Оценка темпа по автокорреляции огибающей переходов.
    fn estimate(&self) -> Option<f32> {
        let onsets: Vec<f32> = self.onsets.iter().copied().collect();
        if onsets.len() < TEMPO_MIN_STEPS {
            return None;
        }
        let mean = onsets.iter().sum::<f32>() / onsets.len() as f32;
        let centred: Vec<f32> = onsets.iter().map(|value| value - mean).collect();
        let hop_seconds = TEMPO_HOP as f32 / self.rate as f32;
        let min_lag = (((60.0 / TEMPO_MAX) / hop_seconds).round() as usize).max(2);
        let max_lag = (((60.0 / TEMPO_MIN) / hop_seconds).round() as usize)
            .min(centred.len() / 2);
        if max_lag <= min_lag {
            return None;
        }
        let mut scores = Vec::with_capacity(max_lag - min_lag + 1);
        let mut best_score = 0.0f32;
        for lag in min_lag..=max_lag {
            let mut sum = 0.0f32;
            for index in 0..(centred.len() - lag) {
                sum += centred[index] * centred[index + lag];
            }
            let score = sum / (centred.len() - lag) as f32;
            scores.push(score);
            if score > best_score {
                best_score = score;
            }
        }
        if best_score <= 0.0 {
            return None;
        }
        // Берём самый короткий период с почти таким же результатом: иначе
        // выигрывают удвоенные периоды.
        let mut best_lag = min_lag;
        for (index, score) in scores.iter().enumerate() {
            if *score >= best_score * 0.85 {
                best_lag = min_lag + index;
                break;
            }
        }
        let bpm = 60.0 / (best_lag as f32 * hop_seconds);
        if (TEMPO_MIN..=TEMPO_MAX).contains(&bpm) {
            Some(bpm)
        } else {
            None
        }
    }

    /// Множитель скорости визуала: 120 BPM — единица.
    ///
    /// Диапазон шире прежнего: при 70 BPM множитель 0,45 (эмбиент выглядит
    /// спокойно), при 180 BPM — 1,9 (рок и брейккор заметно быстрее).
    /// Темпа нет — множитель нейтральный: решение «спокойно» принимает
    /// приложение, которое знает, играет ли что-нибудь.
    pub fn tempo_factor(bpm: f32) -> f32 {
        if bpm <= 0.0 {
            return 1.0;
        }
        ((bpm / 120.0).powf(TEMPO_FACTOR_GAMMA)).clamp(TEMPO_FACTOR_MIN, TEMPO_FACTOR_MAX)
    }
}

/// Анализатор сигнала.
pub struct Analyzer {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    spectrum: Vec<f32>,
    /// Оценщик темпа.
    tempo: TempoTracker,
    /// Последняя оценка темпа.
    tempo_bpm: f32,
    /// Частота сэмплов файла.
    rate: u32,
}

impl Default for Analyzer {
    fn default() -> Self {
        Self::new(44_100)
    }
}

impl Analyzer {
    /// Новый анализатор с планом FFT и окном Ханна.
    pub fn new(rate: u32) -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let mut window = Vec::with_capacity(FFT_SIZE);
        for index in 0..FFT_SIZE {
            let t = index as f32 / (FFT_SIZE - 1) as f32;
            // Окно Ханна: 0.5 * (1 - cos(2πt)). Всегда в [0, 1] —
            // в отличие от sin(πt)^0.5, где округление f32 даёт отрицательное
            // значение на последнем отсчёте и FFT получает NaN.
            window.push(0.5 * (1.0 - (2.0 * std::f32::consts::PI * t).cos()));
        }
        Self {
            fft,
            window,
            spectrum: vec![0.0; SPECTRUM_BANDS],
            tempo: TempoTracker::new(),
            tempo_bpm: 0.0,
            rate: rate.max(1),
        }
    }

    /// Посчитать кадр анализа по блоку моно-сэмплов.
    pub fn analyze(&mut self, samples: &[f32]) -> AnalysisFrame {
        let waveform = waveform_peaks(samples, WAVE_COLUMNS);
        let spectrum = self.spectrum(samples);
        let energy = spectrum.iter().sum::<f32>() / spectrum.len().max(1) as f32;
        self.tempo_bpm = self.tempo.update(samples, self.rate);
        AnalysisFrame {
            waveform,
            spectrum,
            energy: energy.clamp(0.0, 1.0),
            tempo_bpm: self.tempo_bpm,
        }
    }

    /// Полосы спектра со сглаживанием.
    fn spectrum(&mut self, samples: &[f32]) -> Vec<f32> {
        let usable = samples.len().min(FFT_SIZE);
        if usable < 64 {
            return self.spectrum.clone();
        }
        let start = samples.len() - usable;
        let mut buffer: Vec<Complex<f32>> = Vec::with_capacity(FFT_SIZE);
        for index in 0..FFT_SIZE {
            let sample = if index < usable {
                samples[start + index] * self.window[index]
            } else {
                0.0
            };
            buffer.push(Complex::new(sample, 0.0));
        }
        self.fft.process(&mut buffer);
        let half = FFT_SIZE / 2;
        let mut raw = Vec::with_capacity(SPECTRUM_BANDS);
        for band in 0..SPECTRUM_BANDS {
            // Нелинейное разбиение: низкие частоты получают больше полос.
            let start_bin = (half as f32 * (band as f32 / SPECTRUM_BANDS as f32).powf(2.0)) as usize;
            let end_bin = ((half as f32
                * ((band + 1) as f32 / SPECTRUM_BANDS as f32).powf(2.0))
                .ceil() as usize)
                .clamp(start_bin + 1, half);
            let mut peak = 0.0f32;
            for bin in start_bin..end_bin.min(half) {
                let magnitude = buffer[bin].norm();
                if magnitude > peak {
                    peak = magnitude;
                }
            }
            raw.push(peak);
        }
        let max = raw.iter().cloned().fold(0.0f32, f32::max).max(1e-6);
        for (index, value) in raw.iter().enumerate() {
            let normalized = (value / max).clamp(0.0, 1.0);
            // Сглаживание: спектр не должен дёргаться.
            self.spectrum[index] = self.spectrum[index] * 0.65 + normalized * 0.35;
        }
        self.spectrum.clone()
    }
}

/// Пики волны по столбцам.
pub fn waveform_peaks(samples: &[f32], columns: usize) -> Vec<(f32, f32)> {
    let columns = columns.max(1);
    let mut peaks = Vec::with_capacity(columns);
    if samples.is_empty() {
        return vec![(0.0, 0.0); columns];
    }
    let chunk = (samples.len() / columns).max(1);
    for column in 0..columns {
        let start = (column * chunk).min(samples.len());
        let end = (start + chunk).min(samples.len());
        let mut min = 0.0f32;
        let mut max = 0.0f32;
        for sample in &samples[start..end] {
            if *sample < min {
                min = *sample;
            }
            if *sample > max {
                max = *sample;
            }
        }
        peaks.push((min, max));
    }
    peaks
}

/// Общий доступ к последнему кадру анализа.
pub type SharedFrame = Arc<Mutex<AnalysisFrame>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_visualizer_fades_out_instead_of_freezing() {
        // Трек остановился: кадров больше нет, но волна гаснет плавно, а не
        // замирает на последнем состоянии (владелец: «аудиовизуализаторы при
        // остановке трека должны плавно стухать»).
        let mut frame = AnalysisFrame {
            waveform: vec![(-0.5, 0.5); 8],
            spectrum: vec![0.4; 8],
            energy: 0.3,
            tempo_bpm: 120.0,
        };
        // Кадров больше нет — прежняя волна остаётся.
        let empty = AnalysisFrame::default();
        frame = frame.lerp(&empty, 0.5);
        assert_eq!(frame.waveform.len(), 8);
        assert!(frame.waveform[0].1 > 0.0, "волна не должна обрываться сразу");
        // И гаснет: шаг за шагом к нулю.
        frame = frame.silenced(0.5);
        assert!(frame.waveform[0].1 <= 0.25, "волна должна гаснуть: {}", frame.waveform[0].1);
        assert!(frame.spectrum[0] <= 0.2, "спектр должен гаснуть: {}", frame.spectrum[0]);
        frame = frame.silenced(1.0);
        assert_eq!(frame.waveform[0].1, 0.0);
        assert_eq!(frame.spectrum[0], 0.0);
    }

    #[test]
    fn a_new_track_replaces_the_waveform_at_once() {
        // Новый трек — его волна целиком: иначе визуализация осталась бы
        // пустой после правки слияния кадров.
        let mut frame = AnalysisFrame::default();
        let track = AnalysisFrame {
            waveform: vec![(-0.5, 0.5); 16],
            spectrum: vec![0.5; 16],
            energy: 0.2,
            tempo_bpm: 100.0,
        };
        frame = frame.lerp(&track, 0.5);
        assert_eq!(frame.waveform.len(), 16);
        assert_eq!(frame.spectrum.len(), 16);
        assert!(frame.waveform[0].1 > 0.0);
    }

    #[test]
    fn silence_gives_flat_waveform() {
        let samples = vec![0.0f32; 4096];
        let peaks = waveform_peaks(&samples, 16);
        assert_eq!(peaks.len(), 16);
        assert!(peaks.iter().all(|(min, max)| min.abs() < 1e-6 && max.abs() < 1e-6));
    }

    #[test]
    fn tone_gives_nonzero_spectrum() {
        let mut analyzer = Analyzer::new(44_100);
        let rate = 44100.0;
        let tone = 440.0;
        let samples: Vec<f32> = (0..4096)
            .map(|index| {
                (2.0 * std::f32::consts::PI * tone * index as f32 / rate).sin() * 0.6
            })
            .collect();
        let frame = analyzer.analyze(&samples);
        assert_eq!(frame.spectrum.len(), SPECTRUM_BANDS);
        assert!(frame.energy > 0.0, "энергия должна быть ненулевой");
        assert!(frame.waveform.iter().any(|(min, max)| *max > 0.1));
    }

    #[test]
    fn spectrum_is_smoothed_between_frames() {
        let mut analyzer = Analyzer::new(44_100);
        let samples: Vec<f32> = (0..4096)
            .map(|index| ((index as f32) * 0.05).sin() * 0.4)
            .collect();
        let first = analyzer.analyze(&samples);
        let second = analyzer.analyze(&samples);
        assert!(first.energy > 0.0, "спектр должен быть ненулевым");
        for (a, b) in first.spectrum.iter().zip(second.spectrum.iter()) {
            assert!((a - b).abs() < 0.5, "спектр должен сглаживаться: {a} vs {b}");
        }
    }

    #[test]
    fn short_input_does_not_panic() {
        let mut analyzer = Analyzer::new(44_100);
        let frame = analyzer.analyze(&[0.1, 0.2]);
        assert_eq!(frame.waveform.len(), WAVE_COLUMNS);
    }

    #[test]
    fn frames_are_interpolated() {
        // Кадры анализа приходят пачками: между ними показывается промежуточный
        // кадр, иначе визуализация идёт ступеньками.
        let mut first = AnalysisFrame::default();
        first.waveform = vec![(0.0, 0.0); 4];
        first.spectrum = vec![0.0, 0.2, 0.4, 0.6];
        first.energy = 0.0;
        let mut second = AnalysisFrame::default();
        second.waveform = vec![(1.0, 1.0); 4];
        second.spectrum = vec![0.2, 0.4, 0.8, 1.0];
        second.energy = 1.0;
        let middle = first.lerp(&second, 0.5);
        assert!((middle.energy - 0.5).abs() < 1e-6);
        for (index, value) in middle.spectrum.iter().enumerate() {
            let expected = (first.spectrum[index] + second.spectrum[index]) * 0.5;
            assert!((value - expected).abs() < 1e-6, "полоса {index}: {value}");
            assert!(*value > first.spectrum[index] && *value < second.spectrum[index]);
        }
        assert!(middle.waveform[0].1 > first.waveform[0].1);
        assert!(middle.waveform[0].1 < second.waveform[0].1);
    }

    #[test]
    fn tempo_estimate_does_not_drift() {
        // Темп не должен прыгать: за один кадр анализа оценка меняется не
        // больше чем на MAX_BPM_STEP, иначе скорость фона дышит. И сама
        // оценка не должна уплывать: на ровном ритме она держится темпа.
        let rate = 44_100u32;
        let mut samples = vec![0.0f32; rate as usize * 24];
        for beat in 0..48usize {
            let start = beat * rate as usize / 2;
            for index in 0..2000 {
                samples[start + index] = (index as f32 * 0.08).sin() * 0.9;
            }
        }
        let mut analyzer = Analyzer::new(rate);
        let mut previous = 0.0f32;
        let mut first = 0.0f32;
        for chunk in samples.chunks(4096) {
            let frame = analyzer.analyze(chunk);
            if frame.tempo_bpm <= 0.0 {
                continue;
            }
            if first == 0.0 {
                first = frame.tempo_bpm;
            }
            if previous > 0.0 {
                let step = (frame.tempo_bpm - previous).abs();
                assert!(
                    step <= MAX_BPM_STEP + 1e-3,
                    "темп прыгнул на {step} BPM за один кадр анализа"
                );
            }
            assert!(
                (frame.tempo_bpm - 120.0).abs() < 6.0,
                "оценка темпа уплыла: {} BPM",
                frame.tempo_bpm
            );
            previous = frame.tempo_bpm;
        }
        // Первая оценка появляется в первые секунды звука и сразу близка к
        // настоящему темпу: ждать «раскачки» не надо.
        assert!(first > 0.0, "оценка темпа должна появиться");
        assert!(
            (first - 120.0).abs() < 6.0,
            "первая оценка слишком далека от темпа: {first} BPM"
        );
    }

    #[test]
    fn click_track_gives_its_tempo() {
        // Щелчки раз в 0,5 секунды — 120 BPM: оценка темпа должна найти их.
        let rate = 44_100u32;
        let mut analyzer = Analyzer::new(rate);
        let mut samples = vec![0.0f32; rate as usize * 8];
        for beat in 0..16usize {
            let start = beat * rate as usize / 2;
            for index in 0..2000 {
                samples[start + index] = (index as f32 * 0.08).sin() * 0.9;
            }
        }
        let mut bpm = 0.0;
        for chunk in samples.chunks(4096) {
            let frame = analyzer.analyze(chunk);
            bpm = frame.tempo_bpm;
        }
        assert!(
            (bpm - 120.0).abs() < 8.0,
            "темп должен быть около 120 BPM, получили {bpm}"
        );
    }

    #[test]
    fn tempo_factor_scales_with_speed() {
        // 120 BPM — единица, вокруг неё множитель и разводится.
        assert!((TempoTracker::tempo_factor(120.0) - 1.0).abs() < 0.01);
        // Медленный темп замедляет заметно: эмбиент должен быть спокойным.
        let calm = TempoTracker::tempo_factor(70.0);
        assert!(calm <= TEMPO_FACTOR_MIN + 0.01, "эмбиент слишком быстрый: {calm}");
        assert!(calm < 0.6, "медленный темп должен заметно замедлять: {calm}");
        // Быстрый темп ускоряет в ту же степень.
        let fast = TempoTracker::tempo_factor(180.0);
        assert!(fast >= TEMPO_FACTOR_MAX - 0.01, "быстрый темп слишком медленный: {fast}");
        assert!(fast > 1.5, "быстрый темп должен заметно ускорять: {fast}");
        // Разница между ними ощутима: это и есть «фон подстраивается под ритм».
        assert!(fast / calm > 3.0, "разница слишком мала: {fast} против {calm}");
        // Без оценки темпа визуал идёт обычной скоростью.
        assert!((TempoTracker::tempo_factor(0.0) - 1.0).abs() < 0.01);
    }
}
