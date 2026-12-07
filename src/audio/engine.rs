//! Звуковой движок: декодирование в отдельном потоке, вывод через cpal.
//!
//! Требования: R5 (реальное звучание, перемотка, громкость, скорость),
//! R7 (визуализация по реальному сигналу), R11 (нет устройства — сообщение),
//! R15 (работа вне UI-потока).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::audio::analysis::{AnalysisFrame, Analyzer};
use crate::audio::decode::{Decoder, TrackInfo};
use crate::state::PlayerState;

/// Буфер моно-сэмплов.
type Ring = Arc<Mutex<VecDeque<f32>>>;

/// Предел буфера: две секунды звука.
const RING_LIMIT: usize = 96_000;

/// Звуковой движок плеера.
pub struct AudioEngine {
    state: PlayerState,
    info: Option<TrackInfo>,
    device_name: Option<String>,
    error: Option<String>,
    path: Option<PathBuf>,
    volume: f32,
    speed: f32,
    playing: Arc<AtomicBool>,
    decoded_frames: Arc<AtomicU64>,
    file_rate: Arc<AtomicU32>,
    ring: Ring,
    analysis_ring: Ring,
    frame: Arc<Mutex<AnalysisFrame>>,
    seek_request: Arc<Mutex<Option<Duration>>>,
    worker: Option<JoinHandle<()>>,
    stream: Option<cpal::Stream>,
    device_rate: u32,
    channels: u16,
    volume_bits: Arc<AtomicU32>,
    speed_bits: Arc<AtomicU32>,
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioEngine {
    /// Новый движок: ничего не играет, ошибок нет.
    pub fn new() -> Self {
        Self {
            state: PlayerState::Idle,
            info: None,
            device_name: None,
            error: None,
            path: None,
            volume: 0.8,
            speed: 1.0,
            playing: Arc::new(AtomicBool::new(false)),
            decoded_frames: Arc::new(AtomicU64::new(0)),
            file_rate: Arc::new(AtomicU32::new(0)),
            ring: Arc::new(Mutex::new(VecDeque::new())),
            analysis_ring: Arc::new(Mutex::new(VecDeque::new())),
            frame: Arc::new(Mutex::new(AnalysisFrame::default())),
            seek_request: Arc::new(Mutex::new(None)),
            worker: None,
            stream: None,
            device_rate: 48_000,
            channels: 2,
            volume_bits: Arc::new(AtomicU32::new(0.8f32.to_bits())),
            speed_bits: Arc::new(AtomicU32::new(1.0f32.to_bits())),
        }
    }

    /// Состояние воспроизведения.
    pub fn state(&self) -> PlayerState {
        self.state
    }

    /// Метаданные играющего трека.
    pub fn info(&self) -> Option<&TrackInfo> {
        self.info.as_ref()
    }

    /// Путь играющего трека.
    pub fn path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }

    /// Название звукового устройства.
    pub fn device_name(&self) -> Option<&str> {
        self.device_name.as_deref()
    }

    /// Последняя ошибка.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Громкость 0..1.
    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// Скорость воспроизведения.
    pub fn speed(&self) -> f32 {
        self.speed
    }

    /// Текущая позиция воспроизведения.
    pub fn position(&self) -> Duration {
        let rate = self.file_rate.load(Ordering::Relaxed) as f64;
        if rate <= 0.0 {
            return Duration::ZERO;
        }
        let decoded = self.decoded_frames.load(Ordering::Relaxed) as f64 / rate;
        let buffered = self.ring.lock().map(|ring| ring.len()).unwrap_or(0) as f64
            / self.device_rate.max(1) as f64;
        Duration::from_secs_f64((decoded - buffered).max(0.0))
    }

    /// Кадр анализа для визуализации.
    pub fn analysis(&self) -> AnalysisFrame {
        self.frame.lock().map(|frame| frame.clone()).unwrap_or_default()
    }

    /// Открыть трек и начать воспроизведение.
    pub fn open(&mut self, path: &Path) -> Result<(), String> {
        self.stop();
        let decoder = Decoder::open(path)?;
        let info = decoder.info().clone();
        let file_rate = if info.sample_rate > 0 {
            info.sample_rate
        } else {
            44_100
        };

        let (device_rate, channels, device_name) = self.output_device()?;
        self.device_rate = device_rate;
        self.channels = channels;
        self.device_name = device_name;

        self.file_rate.store(file_rate, Ordering::Relaxed);
        self.decoded_frames.store(0, Ordering::Relaxed);
        self.ring.lock().map(|mut r| r.clear()).ok();
        self.analysis_ring.lock().map(|mut r| r.clear()).ok();

        let ring = Arc::clone(&self.ring);
        let analysis_ring = Arc::clone(&self.analysis_ring);
        let playing = Arc::clone(&self.playing);
        let decoded_frames = Arc::clone(&self.decoded_frames);
        let seek_request = Arc::clone(&self.seek_request);
        let frame = Arc::clone(&self.frame);

        let worker = std::thread::Builder::new()
            .name("satoria-decode".to_string())
            .spawn(move || {
                let mut decoder = decoder;
                let mut analyzer = Analyzer::new();
                let mut position = Duration::ZERO;
                loop {
                    if let Ok(mut request) = seek_request.lock() {
                        if let Some(target) = request.take() {
                            if decoder.seek(target).is_ok() {
                                position = target;
                                ring.lock().map(|mut r| r.clear()).ok();
                                analysis_ring.lock().map(|mut r| r.clear()).ok();
                                decoded_frames
                                    .store((target.as_secs_f64() * file_rate as f64) as u64, Ordering::Relaxed);
                            }
                        }
                    }
                    if !playing.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(40));
                        continue;
                    }
                    match decoder.read_samples() {
                        Ok(samples) if samples.is_empty() => {
                            playing.store(false, Ordering::Relaxed);
                            break;
                        }
                        Ok(samples) => {
                            position += Duration::from_secs_f64(samples.len() as f64 / file_rate as f64);
                            decoded_frames.store(
                                (position.as_secs_f64() * file_rate as f64) as u64,
                                Ordering::Relaxed,
                            );
                            if let Ok(mut ring) = ring.lock() {
                                ring.extend(samples.iter().copied());
                                while ring.len() > RING_LIMIT {
                                    ring.pop_front();
                                }
                            }
                            if let Ok(mut analysis) = analysis_ring.lock() {
                                analysis.extend(samples.iter().copied());
                                while analysis.len() > 16_384 {
                                    analysis.pop_front();
                                }
                            }
                            let chunk: Vec<f32> = analysis_ring
                                .lock()
                                .map(|mut a| a.drain(..).collect())
                                .unwrap_or_default();
                            if !chunk.is_empty() {
                                let analyzed = analyzer.analyze(&chunk);
                                if let Ok(mut slot) = frame.lock() {
                                    *slot = analyzed;
                                }
                            }
                        }
                        Err(_) => {
                            playing.store(false, Ordering::Relaxed);
                            break;
                        }
                    }
                }
            })
            .map_err(|e| format!("поток декодирования не запущен: {e}"))?;
        self.worker = Some(worker);

        self.start_stream(device_rate, channels)?;
        self.playing.store(true, Ordering::Relaxed);
        self.state = PlayerState::Playing;
        self.info = Some(info);
        self.path = Some(path.to_path_buf());
        self.error = None;
        Ok(())
    }

    /// Найти устройство вывода и его параметры.
    fn output_device(&self) -> Result<(u32, u16, Option<String>), String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "звуковое устройство вывода не найдено".to_string())?;
        let name = device
            .description()
            .ok()
            .map(|description| description.name().to_string());
        let config = device
            .default_output_config()
            .map_err(|e| device_error("устройство вывода недоступно", &e))?;
        let rate = config.sample_rate();
        let channels = config.channels();
        Ok((rate, channels, name))
    }

    /// Создать поток вывода.
    fn start_stream(&mut self, device_rate: u32, channels: u16) -> Result<(), String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "звуковое устройство вывода не найдено".to_string())?;
        let supported = device
            .default_output_config()
            .map_err(|e| device_error("устройство вывода недоступно", &e))?;
        let sample_format = supported.sample_format();
        let config = supported.config();

        let ring = Arc::clone(&self.ring);
        let playing = Arc::clone(&self.playing);
        let volume_bits = Arc::clone(&self.volume_bits);
        let speed_bits = Arc::clone(&self.speed_bits);

        let errors: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

        let stream = match sample_format {
            cpal::SampleFormat::I16 => {
                let ring = Arc::clone(&ring);
                let playing = Arc::clone(&playing);
                let volume_bits = Arc::clone(&volume_bits);
                let speed_bits = Arc::clone(&speed_bits);
                device
                    .build_output_stream::<i16, _, _>(
                        config,
                        move |data, _| {
                            let mut floats = vec![0.0f32; data.len()];
                            fill_output(&mut floats, &ring, &playing, &volume_bits, &speed_bits);
                            for (target, source) in data.iter_mut().zip(floats.iter()) {
                                *target = (source * i16::MAX as f32) as i16;
                            }
                        },
                        error_sink(Arc::clone(&errors)),
                        None,
                    )
                    .map_err(|e| format!("поток вывода не создан: {e}"))?
            }
            cpal::SampleFormat::U16 => {
                let ring = Arc::clone(&ring);
                let playing = Arc::clone(&playing);
                let volume_bits = Arc::clone(&volume_bits);
                let speed_bits = Arc::clone(&speed_bits);
                device
                    .build_output_stream::<u16, _, _>(
                        config,
                        move |data, _| {
                            let mut floats = vec![0.0f32; data.len()];
                            fill_output(&mut floats, &ring, &playing, &volume_bits, &speed_bits);
                            for (target, source) in data.iter_mut().zip(floats.iter()) {
                                *target = (source * u16::MAX as f32) as u16;
                            }
                        },
                        error_sink(Arc::clone(&errors)),
                        None,
                    )
                    .map_err(|e| format!("поток вывода не создан: {e}"))?
            }
            _ => {
                let ring = Arc::clone(&ring);
                let playing = Arc::clone(&playing);
                let volume_bits = Arc::clone(&volume_bits);
                let speed_bits = Arc::clone(&speed_bits);
                device
                    .build_output_stream::<f32, _, _>(
                        config,
                        move |data, _| {
                            fill_output(data, &ring, &playing, &volume_bits, &speed_bits);
                        },
                        error_sink(Arc::clone(&errors)),
                        None,
                    )
                    .map_err(|e| format!("поток вывода не создан: {e}"))?
            }
        };

        stream
            .play()
            .map_err(|e| format!("воспроизведение не запущено: {e}"))?;
        self.stream = Some(stream);
        let _ = device_rate;
        Ok(())
    }

    /// Пауза.
    pub fn pause(&mut self) {
        self.playing.store(false, Ordering::Relaxed);
        if self.state == PlayerState::Playing {
            self.state = PlayerState::Paused;
        }
    }

    /// Продолжить воспроизведение.
    pub fn play(&mut self) {
        if self.info.is_none() {
            return;
        }
        self.playing.store(true, Ordering::Relaxed);
        self.state = PlayerState::Playing;
    }

    /// Переключить воспроизведение.
    pub fn toggle(&mut self) {
        if self.state == PlayerState::Playing {
            self.pause();
        } else {
            self.play();
        }
    }

    /// Перемотать на позицию.
    pub fn seek(&mut self, position: Duration) {
        if let Ok(mut request) = self.seek_request.lock() {
            *request = Some(position);
        }
    }

    /// Задать громкость 0..1.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.volume_bits
            .store(self.volume.to_bits(), Ordering::Relaxed);
    }

    /// Задать скорость воспроизведения.
    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed.clamp(0.5, 2.0);
        self.speed_bits.store(self.speed.to_bits(), Ordering::Relaxed);
    }

    /// Остановить воспроизведение и освободить ресурсы.
    pub fn stop(&mut self) {
        self.playing.store(false, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        self.stream = None;
        self.state = PlayerState::Idle;
        self.info = None;
        self.path = None;
        self.error = None;
        self.ring.lock().map(|mut r| r.clear()).ok();
        self.analysis_ring.lock().map(|mut r| r.clear()).ok();
        self.decoded_frames.store(0, Ordering::Relaxed);
    }
}

/// Ошибка устройства вывода на русском: cpal сообщает по-английски.
fn device_error(context: &str, error: &cpal::Error) -> String {
    let text = error.to_string();
    if text.contains("not available") || text.contains("unavailable") {
        format!("{context}: устройство недоступно или отключено")
    } else if text.contains("Permission denied") {
        format!("{context}: нет прав доступа к устройству")
    } else {
        format!("{context}: {text}")
    }
}

/// Приёмник ошибок аудиопотока: ошибки складываются в список.
fn error_sink(
    errors: Arc<Mutex<Vec<String>>>,
) -> impl FnMut(cpal::Error) + Send + 'static {
    move |err: cpal::Error| {
        if let Ok(mut errors) = errors.lock() {
            errors.push(err.to_string());
        }
    }
}

/// Заполнить буфер вывода сэмплами из кольцевого буфера с учётом скорости.
fn fill_output(
    data: &mut [f32],
    ring: &Ring,
    playing: &AtomicBool,
    volume_bits: &AtomicU32,
    speed_bits: &AtomicU32,
) {
    let volume = f32::from_bits(volume_bits.load(Ordering::Relaxed));
    let speed = f32::from_bits(speed_bits.load(Ordering::Relaxed)).clamp(0.25, 4.0);
    if !playing.load(Ordering::Relaxed) {
        for sample in data.iter_mut() {
            *sample = 0.0;
        }
        return;
    }
    let mut buffer: Vec<f32> = Vec::with_capacity(data.len());
    {
        let Ok(mut guard) = ring.lock() else {
            for sample in data.iter_mut() {
                *sample = 0.0;
            }
            return;
        };
        while buffer.len() < data.len() {
            match guard.pop_front() {
                Some(sample) => buffer.push(sample),
                None => break,
            }
        }
    }
    let produced = buffer.len();
    for (index, sample) in data.iter_mut().enumerate() {
        let position = index as f32 * speed;
        let base = position.floor() as usize;
        let frac = position - base as f32;
        let value = if base + 1 < produced {
            buffer[base] * (1.0 - frac) + buffer[base + 1] * frac
        } else if base < produced {
            buffer[base]
        } else {
            0.0
        };
        *sample = value * volume;
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_engine_is_idle() {
        let engine = AudioEngine::new();
        assert_eq!(engine.state(), PlayerState::Idle);
        assert!(engine.info().is_none());
        assert_eq!(engine.position(), Duration::ZERO);
    }

    #[test]
    fn volume_and_speed_are_clamped() {
        let mut engine = AudioEngine::new();
        engine.set_volume(2.0);
        assert_eq!(engine.volume(), 1.0);
        engine.set_volume(-1.0);
        assert_eq!(engine.volume(), 0.0);
        engine.set_speed(5.0);
        assert_eq!(engine.speed(), 2.0);
        engine.set_speed(0.1);
        assert_eq!(engine.speed(), 0.5);
    }

    #[test]
    fn play_without_track_does_nothing() {
        let mut engine = AudioEngine::new();
        engine.play();
        assert_eq!(engine.state(), PlayerState::Idle);
    }

    #[test]
    fn missing_file_is_reported_as_error() {
        let mut engine = AudioEngine::new();
        let result = engine.open(Path::new("/nonexistent/track.mp3"));
        assert!(result.is_err());
    }
}
