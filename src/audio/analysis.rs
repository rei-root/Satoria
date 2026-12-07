//! Анализ аудиосигнала: пики формы волны и полосы спектра.
//!
//! Требования: R7 (визуализация по реальному сигналу), R15 (расчёт вне UI-потока).

use std::sync::{Arc, Mutex};

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

/// Размер FFT.
pub const FFT_SIZE: usize = 1024;
/// Число столбцов формы волны.
pub const WAVE_COLUMNS: usize = 240;
/// Число полос спектра.
pub const SPECTRUM_BANDS: usize = 64;

/// Кадр анализа: всё, что нужно нарисовать.
#[derive(Clone, Debug, Default)]
pub struct AnalysisFrame {
    /// Пики волны: (минимум, максимум) по столбцам.
    pub waveform: Vec<(f32, f32)>,
    /// Полосы спектра, значения 0..1.
    pub spectrum: Vec<f32>,
    /// Энергия сигнала 0..1 — для реакции декоративного слоя.
    pub energy: f32,
}

/// Анализатор сигнала.
pub struct Analyzer {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    spectrum: Vec<f32>,
}

impl Default for Analyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl Analyzer {
    /// Новый анализатор с планом FFT и окном Ханна.
    pub fn new() -> Self {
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
        }
    }

    /// Посчитать кадр анализа по блоку моно-сэмплов.
    pub fn analyze(&mut self, samples: &[f32]) -> AnalysisFrame {
        let waveform = waveform_peaks(samples, WAVE_COLUMNS);
        let spectrum = self.spectrum(samples);
        let energy = spectrum.iter().sum::<f32>() / spectrum.len().max(1) as f32;
        AnalysisFrame {
            waveform,
            spectrum,
            energy: energy.clamp(0.0, 1.0),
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
    fn silence_gives_flat_waveform() {
        let samples = vec![0.0f32; 4096];
        let peaks = waveform_peaks(&samples, 16);
        assert_eq!(peaks.len(), 16);
        assert!(peaks.iter().all(|(min, max)| min.abs() < 1e-6 && max.abs() < 1e-6));
    }

    #[test]
    fn tone_gives_nonzero_spectrum() {
        let mut analyzer = Analyzer::new();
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
        let mut analyzer = Analyzer::new();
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
        let mut analyzer = Analyzer::new();
        let frame = analyzer.analyze(&[0.1, 0.2]);
        assert_eq!(frame.waveform.len(), WAVE_COLUMNS);
    }
}
