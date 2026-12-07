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
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::audio::analysis::{waveform_peaks, AnalysisFrame, Analyzer, WAVE_COLUMNS};
use crate::audio::decode::{Decoder, TrackInfo};
use crate::audio::resample::Resampler;
use crate::state::PlayerState;

/// Буфер моно-сэмплов.
type Ring = Arc<Mutex<VecDeque<f32>>>;

/// Запас звука впереди, с: столько звука держим в буфере вывода.
///
/// Запас нужен, чтобы устройство ни разу не осталось без данных. Декодер
/// работает отдельно от потока вывода, и любая задержка планировщика видна
/// как щелчок: двух секунд хватает, чтобы пережить и подгрузку, и смену трека.
pub const BUFFER_SECONDS: f32 = 2.0;

/// Предел буфера вывода, с: больше звука не держим.
pub const BUFFER_LIMIT_SECONDS: f32 = 4.0;

/// Размер буфера вывода, кадров: около 43 мс при 48 кГц.
const OUTPUT_BUFFER_FRAMES: u32 = 2048;

/// Частота публикации кадров анализа, Гц.
///
/// Кадр публикуется по часам, а не по темпу декодирования: визуализация идёт
/// ровно, даже когда декодер отстаёт или спит.
pub const ANALYSIS_FPS: f32 = 30.0;

/// Окно анализа, сэмплов: сколько звука видно в визуализации.
pub const ANALYSIS_WINDOW: usize = 8_192;

/// Предел очереди анализа, сэмплов: больше не храним.
const ANALYSIS_TAP_LIMIT: usize = 16_384;

/// Как часто поток декодирования проверяет запас буфера, мс.
const DECODE_POLL_MS: u64 = 20;

/// Сколько ждём наполнения буфера перед стартом потока вывода, мс.
const PREFILL_TIMEOUT_MS: u64 = 2_000;

/// Запас сэмплов для частоты файла.
fn buffer_samples(rate: u32, seconds: f32) -> usize {
    (rate as f32 * seconds).max(1.0) as usize
}

/// Потеря данных: когда и насколько устройству не хватило звука.
///
/// Диагностика отвечает на вопрос «где именно пропало»: позиция — это момент
/// в файле, на котором устройство осталось без данных.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Underrun {
    /// Позиция в файле, секунды.
    pub position_seconds: f64,
    /// Сколько кадров устройства получили тишину.
    pub frames: u32,
    /// Сколько сэмплов файла лежало в буфере в этот момент.
    pub queued: usize,
}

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
    /// Файл закончился: тишина после конца трека — не потеря данных.
    ended: Arc<AtomicBool>,
    /// Поток-декодер должен остановиться: без этого флаг смены трека
    /// подвешивает приложение — поток декодирования никогда не выходит из
    /// ожидания, и его join() не возвращается.
    stop_requested: Arc<AtomicBool>,
    decoded_frames: Arc<AtomicU64>,
    /// Сэмплы файла, ушедшие в устройство: по ним считается позиция.
    consumed_frames: Arc<AtomicU64>,
    /// Сколько раз колбэку не хватило данных.
    underruns: Arc<AtomicU64>,
    /// Журнал потерь: где и насколько пропало.
    underrun_log: Arc<Mutex<Vec<Underrun>>>,
    /// Сколько сэмплов устройства выдано.
    output_samples: Arc<AtomicU64>,
    file_rate: Arc<AtomicU32>,
    ring: Ring,
    analysis_ring: Ring,
    /// Ресемплер: частота файла → частота устройства.
    resampler: Arc<Mutex<Resampler>>,
    frame: Arc<Mutex<AnalysisFrame>>,
    seek_request: Arc<Mutex<Option<Duration>>>,
    worker: Option<JoinHandle<()>>,
    /// Поток анализа: публикует кадры по часам, независимо от декодера.
    analysis_worker: Option<JoinHandle<()>>,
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
            ended: Arc::new(AtomicBool::new(false)),
            stop_requested: Arc::new(AtomicBool::new(false)),
            decoded_frames: Arc::new(AtomicU64::new(0)),
            consumed_frames: Arc::new(AtomicU64::new(0)),
            underruns: Arc::new(AtomicU64::new(0)),
            underrun_log: Arc::new(Mutex::new(Vec::new())),
            output_samples: Arc::new(AtomicU64::new(0)),
            file_rate: Arc::new(AtomicU32::new(0)),
            ring: Arc::new(Mutex::new(VecDeque::new())),
            analysis_ring: Arc::new(Mutex::new(VecDeque::new())),
            resampler: Arc::new(Mutex::new(Resampler::new())),
            frame: Arc::new(Mutex::new(AnalysisFrame::default())),
            seek_request: Arc::new(Mutex::new(None)),
            worker: None,
            analysis_worker: None,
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
    ///
    /// Позиция — это число сэмплов файла, ушедших в устройство: она не
    /// зависит ни от частоты устройства, ни от скорости воспроизведения.
    pub fn position(&self) -> Duration {
        let rate = self.file_rate.load(Ordering::Relaxed) as f64;
        if rate <= 0.0 {
            return Duration::ZERO;
        }
        let consumed = self.consumed_frames.load(Ordering::Relaxed) as f64;
        Duration::from_secs_f64((consumed / rate).max(0.0))
    }

    /// Кадр анализа для визуализации.
    pub fn analysis(&self) -> AnalysisFrame {
        self.frame.lock().map(|frame| frame.clone()).unwrap_or_default()
    }

    /// Сколько раз устройству не хватило данных: «хруст и тишина».
    pub fn underruns(&self) -> u64 {
        self.underruns.load(Ordering::Relaxed)
    }

    /// Журнал потерь: где именно пропало и насколько.
    pub fn underrun_report(&self) -> Vec<Underrun> {
        self.underrun_log.lock().map(|log| log.clone()).unwrap_or_default()
    }

    /// Дошёл ли файл до конца: воспроизведение можно продолжать.
    pub fn finished(&self) -> bool {
        self.ended.load(Ordering::Relaxed)
    }

    /// Файл доиграл и продолжать нечем: состояние — «простой».
    pub fn mark_ended(&mut self) {
        self.state = PlayerState::Idle;
    }

    /// Сколько сэмплов устройства выдано за всё время.
    pub fn output_samples(&self) -> u64 {
        self.output_samples.load(Ordering::Relaxed)
    }

    /// Частота устройства вывода.
    pub fn device_rate(&self) -> u32 {
        self.device_rate
    }

    /// Частота сэмплов файла.
    pub fn file_rate(&self) -> u32 {
        self.file_rate.load(Ordering::Relaxed)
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
        self.ended.store(false, Ordering::Relaxed);
        self.decoded_frames.store(0, Ordering::Relaxed);
        self.consumed_frames.store(0, Ordering::Relaxed);
        self.underruns.store(0, Ordering::Relaxed);
        self.ring.lock().map(|mut r| r.clear()).ok();
        self.analysis_ring.lock().map(|mut r| r.clear()).ok();
        self.resampler.lock().map(|mut r| r.reset()).ok();
        if let Ok(mut log) = self.underrun_log.lock() {
            log.clear();
        }

        let ring = Arc::clone(&self.ring);
        let playing = Arc::clone(&self.playing);
        let ended = Arc::clone(&self.ended);
        let stop_requested = Arc::clone(&self.stop_requested);
        let decoded_frames = Arc::clone(&self.decoded_frames);
        let consumed_frames = Arc::clone(&self.consumed_frames);
        let seek_request = Arc::clone(&self.seek_request);
        let resampler = Arc::clone(&self.resampler);
        stop_requested.store(false, Ordering::Relaxed);

        let context = DecodeContext {
            ring,
            playing,
            ended,
            stop_requested,
            decoded_frames,
            consumed_frames,
            seek_request,
            resampler,
            file_rate,
        };

        let worker = std::thread::Builder::new()
            .name("satoria-decode".to_string())
            .spawn(move || context.run(decoder))
            .map_err(|e| format!("поток декодирования не запущен: {e}"))?;
        self.worker = Some(worker);

        // Анализ живёт в отдельном потоке: он не отстаёт от декодера и не
        // занимает его. Кадры публикуются по часам — визуализация идёт ровно.
        let analysis_context = AnalysisContext {
            analysis_ring: Arc::clone(&self.analysis_ring),
            stop_requested: Arc::clone(&self.stop_requested),
            frame: Arc::clone(&self.frame),
            rate: device_rate.max(1),
        };
        let analysis_worker = std::thread::Builder::new()
            .name("satoria-analysis".to_string())
            .spawn(move || analysis_context.run())
            .map_err(|e| format!("поток анализа не запущен: {e}"))?;
        self.analysis_worker = Some(analysis_worker);

        // Декодер должен наполнить буфер до старта потока вывода: иначе
        // звук начинается с тишины, а в начале трека слышен провал.
        self.playing.store(true, Ordering::Relaxed);
        let target = buffer_samples(file_rate, BUFFER_SECONDS);
        let deadline = Instant::now() + Duration::from_millis(PREFILL_TIMEOUT_MS);
        while Instant::now() < deadline {
            let queued = self.ring.lock().map(|ring| ring.len()).unwrap_or(0);
            if queued >= target {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }

        self.start_stream()?;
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
    fn start_stream(&mut self) -> Result<(), String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "звуковое устройство вывода не найдено".to_string())?;
        let supported = device
            .default_output_config()
            .map_err(|e| device_error("устройство вывода недоступно", &e))?;
        let sample_format = supported.sample_format();
        let mut config = supported.config();
        // Фиксированный размер буфера: при размере по умолчанию PulseAudio в
        // первый вызов отдаёт сразу до двух секунд звука, и начало трека
        // уходит в тишину — ресемплеру нечем заполнить такой блок.
        config.buffer_size = cpal::BufferSize::Fixed(OUTPUT_BUFFER_FRAMES);
        // Частота устройства — из той же конфигурации, по которой строится
        // поток: иначе ресемплинг считает шаг по одной частоте, а играет по
        // другой.
        let device_rate = config.sample_rate.max(1);
        let channels = config.channels.max(1);

        let state = Arc::new(OutputState {
            ring: Arc::clone(&self.ring),
            analysis_ring: Arc::clone(&self.analysis_ring),
            resampler: Arc::clone(&self.resampler),
            playing: Arc::clone(&self.playing),
            ended: Arc::clone(&self.ended),
            volume_bits: Arc::clone(&self.volume_bits),
            speed_bits: Arc::clone(&self.speed_bits),
            file_rate: Arc::clone(&self.file_rate),
            consumed_frames: Arc::clone(&self.consumed_frames),
            device_rate,
            channels,
            underruns: Arc::clone(&self.underruns),
            underrun_log: Arc::clone(&self.underrun_log),
            output_samples: Arc::clone(&self.output_samples),
        });

        let errors: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

        let stream = match sample_format {
            cpal::SampleFormat::I16 => {
                let state = Arc::clone(&state);
                device
                    .build_output_stream::<i16, _, _>(
                        config,
                        move |data, _| {
                            let mut floats = vec![0.0f32; data.len()];
                            fill_output(&mut floats, &state);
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
                let state = Arc::clone(&state);
                device
                    .build_output_stream::<u16, _, _>(
                        config,
                        move |data, _| {
                            let mut floats = vec![0.0f32; data.len()];
                            fill_output(&mut floats, &state);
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
                let state = Arc::clone(&state);
                device
                    .build_output_stream::<f32, _, _>(
                        config,
                        move |data, _| {
                            fill_output(data, &state);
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
        self.device_rate = device_rate;
        self.channels = channels;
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
        // Поток декодирования должен выйти из ожидания: иначе join() не
        // вернётся и смена трека подвесит приложение.
        self.stop_requested.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        // Поток анализа — тоже: он спит между кадрами и должен проснуться и выйти.
        if let Some(worker) = self.analysis_worker.take() {
            let _ = worker.join();
        }
        self.stream = None;
        self.state = PlayerState::Idle;
        self.info = None;
        self.path = None;
        self.error = None;
        self.ring.lock().map(|mut r| r.clear()).ok();
        self.analysis_ring.lock().map(|mut r| r.clear()).ok();
        self.resampler.lock().map(|mut r| r.reset()).ok();
        self.decoded_frames.store(0, Ordering::Relaxed);
        self.consumed_frames.store(0, Ordering::Relaxed);
    }
}

/// Поток декодирования: читает файл, кладёт сэмплы в буфер и считает анализ.
///
/// Отдельная структура, а не замыкание: цикл читается и проверяется сам по
/// себе — в частности, он обязан выходить по флагу остановки, иначе смена
/// трека подвешивает приложение.
struct DecodeContext {
    /// Кольцевой буфер сэмплов файла.
    ring: Ring,
    /// Играет ли сейчас плеер.
    playing: Arc<AtomicBool>,
    /// Файл закончился.
    ended: Arc<AtomicBool>,
    /// Остановить поток декодирования.
    stop_requested: Arc<AtomicBool>,
    /// Декодированные сэмплы файла.
    decoded_frames: Arc<AtomicU64>,
    /// Сэмплы файла, ушедшие в устройство.
    consumed_frames: Arc<AtomicU64>,
    /// Запрос перемотки.
    seek_request: Arc<Mutex<Option<Duration>>>,
    /// Ресемплер: при перемотке его состояние сбрасывается.
    resampler: Arc<Mutex<Resampler>>,
    /// Частота сэмплов файла.
    file_rate: u32,
}

impl DecodeContext {
    /// Читать файл, пока не попросят остановиться.
    fn run(self, mut decoder: Decoder) {
        let mut position = Duration::ZERO;
        let target = buffer_samples(self.file_rate, BUFFER_SECONDS);
        let limit = buffer_samples(self.file_rate, BUFFER_LIMIT_SECONDS);
        loop {
            if self.stop_requested.load(Ordering::Relaxed) {
                break;
            }
            if let Ok(mut request) = self.seek_request.lock() {
                if let Some(target_position) = request.take() {
                    if decoder.seek(target_position).is_ok() {
                        position = target_position;
                        self.ring.lock().map(|mut r| r.clear()).ok();
                        self.resampler.lock().map(|mut r| r.reset()).ok();
                        let target_frames =
                            (target_position.as_secs_f64() * self.file_rate as f64) as u64;
                        self.decoded_frames.store(target_frames, Ordering::Relaxed);
                        self.consumed_frames.store(target_frames, Ordering::Relaxed);
                    }
                }
            }
            if !self.playing.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(40));
                continue;
            }
            match decoder.read_samples() {
                Ok(samples) if samples.is_empty() => {
                    // Конец файла: сначала отдаём устройству то, что осталось
                    // в буфере, и только потом останавливаем воспроизведение —
                    // иначе конец трека пропадает.
                    self.ended.store(true, Ordering::Relaxed);
                    let deadline = Instant::now() + Duration::from_secs(2);
                    loop {
                        let queued = self.ring.lock().map(|ring| ring.len()).unwrap_or(0);
                        if queued == 0 || Instant::now() > deadline {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    self.playing.store(false, Ordering::Relaxed);
                    break;
                }
                Ok(samples) => {
                    position +=
                        Duration::from_secs_f64(samples.len() as f64 / self.file_rate as f64);
                    self.decoded_frames.store(
                        (position.as_secs_f64() * self.file_rate as f64) as u64,
                        Ordering::Relaxed,
                    );
                    if let Ok(mut ring) = self.ring.lock() {
                        ring.extend(samples.iter().copied());
                        while ring.len() > limit {
                            ring.pop_front();
                        }
                    }
                    // Декодер не должен обгонять воспроизведение: пока запас
                    // меньше цели, он читает быстро; дальше ждёт, пока
                    // устройство съест лишнее. Ждать надо именно освобождения
                    // буфера, а не «столько-то секунд»: иначе любой простой
                    // планировщика съедает запас и звук рвётся.
                    loop {
                        if self.stop_requested.load(Ordering::Relaxed) {
                            break;
                        }
                        let queued = self.ring.lock().map(|ring| ring.len()).unwrap_or(0);
                        if queued < target {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(DECODE_POLL_MS));
                    }
                }
                Err(_) => {
                    self.playing.store(false, Ordering::Relaxed);
                    break;
                }
            }
        }
    }
}

/// Поток анализа: считает кадры визуализации по часам.
///
/// Отдельный поток: анализ (FFT и автокорреляция темпа) не должен задерживать
/// декодирование — иначе буфер вывода пустеет и звук рвётся. Кадры публикуются
/// с постоянной частотой, поэтому визуализация не замирает и не дёргается.
struct AnalysisContext {
    /// Очередь сэмплов, ушедших в устройство.
    analysis_ring: Ring,
    /// Остановить поток анализа.
    stop_requested: Arc<AtomicBool>,
    /// Последний кадр анализа.
    frame: Arc<Mutex<AnalysisFrame>>,
    /// Частота сэмплов, которые приходят в очередь.
    rate: u32,
}

impl AnalysisContext {
    /// Считать кадры, пока не попросят остановиться.
    fn run(self) {
        let mut analyzer = Analyzer::new(self.rate);
        // Окно — это то, что видно в визуализации: последние звуки сигнала.
        let mut window: Vec<f32> = Vec::with_capacity(ANALYSIS_WINDOW);
        let interval = Duration::from_secs_f32(1.0 / ANALYSIS_FPS);
        let mut next = Instant::now();
        loop {
            if self.stop_requested.load(Ordering::Relaxed) {
                break;
            }
            let chunk: Vec<f32> = match self.analysis_ring.lock() {
                Ok(mut ring) => ring.drain(..).collect(),
                Err(_) => Vec::new(),
            };
            if !chunk.is_empty() {
                window.extend_from_slice(&chunk);
                if window.len() > ANALYSIS_WINDOW {
                    let excess = window.len() - ANALYSIS_WINDOW;
                    window.drain(..excess);
                }
                // Спектр и темп считаются по новым сэмплам (каждый сэмпл —
                // один раз), а форма волны — по окну: так она не дрожит.
                let mut analyzed = analyzer.analyze(&chunk);
                analyzed.waveform = waveform_peaks(&window, WAVE_COLUMNS);
                if let Ok(mut slot) = self.frame.lock() {
                    *slot = analyzed;
                }
            }
            next += interval;
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else {
                next = now;
            }
        }
    }
}

/// Состояние, из которого колбэк вывода берёт данные.
///
/// Отдельная структура: колбэк живёт дольше вызова, поэтому всё, что ему
/// нужно, — общие дуги и атомики, а не ссылки на движок.
struct OutputState {
    /// Кольцевой буфер сэмплов файла.
    ring: Ring,
    /// Очередь для анализа: то, что ушло в устройство.
    analysis_ring: Ring,
    /// Ресемплер: частота файла → частота устройства.
    resampler: Arc<Mutex<Resampler>>,
    /// Играет ли сейчас плеер.
    playing: Arc<AtomicBool>,
    /// Файл закончился.
    ended: Arc<AtomicBool>,
    /// Громкость 0..1.
    volume_bits: Arc<AtomicU32>,
    /// Скорость воспроизведения.
    speed_bits: Arc<AtomicU32>,
    /// Частота сэмплов файла.
    file_rate: Arc<AtomicU32>,
    /// Сколько сэмплов файла ушло в устройство.
    consumed_frames: Arc<AtomicU64>,
    /// Частота устройства вывода.
    device_rate: u32,
    /// Число каналов устройства вывода.
    channels: u16,
    /// Сколько раз колбэку не хватило данных: это «хруст и тишина».
    underruns: Arc<AtomicU64>,
    /// Журнал потерь: где и насколько пропало.
    underrun_log: Arc<Mutex<Vec<Underrun>>>,
    /// Сколько сэмплов устройства выдано: по ним виден реальный темп колбэка.
    output_samples: Arc<AtomicU64>,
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

/// Заполнить буфер вывода сэмплами устройства.
///
/// Сэмплы файла приводятся к частоте устройства ресемплером: шаг учитывает
/// и разницу частот, и скорость воспроизведения. Если данных не хватает —
/// пишется тишина, а не мусор.
fn fill_output(data: &mut [f32], state: &OutputState) {
    let volume = f32::from_bits(state.volume_bits.load(Ordering::Relaxed));
    let speed = f32::from_bits(state.speed_bits.load(Ordering::Relaxed)).clamp(0.25, 4.0);
    if !state.playing.load(Ordering::Relaxed) {
        for sample in data.iter_mut() {
            *sample = 0.0;
        }
        return;
    }
    let channels = state.channels.max(1) as usize;
    let frames = data.len() / channels;
    if frames == 0 {
        return;
    }
    let mut resampler = match state.resampler.lock() {
        Ok(guard) => guard,
        Err(_) => {
            for sample in data.iter_mut() {
                *sample = 0.0;
            }
            return;
        }
    };
    resampler.set_ratio(
        state.file_rate.load(Ordering::Relaxed),
        state.device_rate,
        speed,
    );
    // Забираем из кольцевого буфера ровно столько сэмплов файла, сколько
    // нужно на этот блок: больше — кольцевой буфер пустеет быстрее, чем
    // декодер его наполняет.
    let needed = resampler.missing(frames);
    let mut taken = 0usize;
    let mut queued = 0usize;
    if let Ok(mut ring) = state.ring.lock() {
        queued = ring.len();
        while taken < needed {
            match ring.pop_front() {
                Some(sample) => {
                    resampler.push_one(sample);
                    taken += 1;
                }
                None => break,
            }
        }
    }
    state
        .consumed_frames
        .fetch_add(taken as u64, Ordering::Relaxed);
    state
        .output_samples
        .fetch_add(frames as u64, Ordering::Relaxed);
    // Звук, который ушёл в устройство, идёт и в анализ: визуализация
    // показывает именно то, что слышно, а не то, что декодер успел прочитать.
    let mut captured: Vec<f32> = Vec::with_capacity(frames);
    let mut silent = 0u32;
    for frame in 0..frames {
        let value = match resampler.next() {
            Some(value) => value,
            None => {
                // Данных не хватает — тишина, а не мусор. После конца файла
                // тишина — это конец трека, а не потеря данных.
                silent += 1;
                0.0
            }
        };
        captured.push(value);
        let value = value * volume;
        for channel in 0..channels {
            data[frame * channels + channel] = value;
        }
    }
    if silent > 0 && !state.ended.load(Ordering::Relaxed) {
        state.underruns.fetch_add(silent as u64, Ordering::Relaxed);
        let rate = state.file_rate.load(Ordering::Relaxed).max(1) as f64;
        let position = state.consumed_frames.load(Ordering::Relaxed) as f64 / rate;
        if let Ok(mut log) = state.underrun_log.lock() {
            log.push(Underrun {
                position_seconds: position,
                frames: silent,
                queued,
            });
        }
    }
    if !captured.is_empty() {
        if let Ok(mut tap) = state.analysis_ring.lock() {
            tap.extend(captured);
            while tap.len() > ANALYSIS_TAP_LIMIT {
                tap.pop_front();
            }
        }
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

    #[test]
    fn decode_thread_stops_on_request() {
        // Поток декодирования обязан выходить по флагу остановки: иначе
        // смена трека (а это join потока) подвешивает приложение.
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.wav");
        let mut decoder = Decoder::open(&fixture).expect("фикстура должна открываться");
        let context = DecodeContext {
            ring: Arc::new(Mutex::new(VecDeque::new())),
            playing: Arc::new(AtomicBool::new(true)),
            ended: Arc::new(AtomicBool::new(false)),
            stop_requested: Arc::new(AtomicBool::new(false)),
            decoded_frames: Arc::new(AtomicU64::new(0)),
            consumed_frames: Arc::new(AtomicU64::new(0)),
            seek_request: Arc::new(Mutex::new(None)),
            resampler: Arc::new(Mutex::new(Resampler::new())),
            file_rate: 44_100,
        };
        let stop_requested = Arc::clone(&context.stop_requested);
        let handle = std::thread::spawn(move || context.run(decoder));
        // Даём потоку начать и тут же просим его остановиться.
        std::thread::sleep(Duration::from_millis(120));
        stop_requested.store(true, Ordering::Relaxed);
        handle
            .join()
            .expect("поток декодирования должен завершиться");
    }

    #[test]
    fn analysis_thread_publishes_frames_on_its_own_clock() {
        // Кадры анализа публикуются по часам, а не по темпу декодирования:
        // поток сэмплов может молчать, а визуализация всё равно обновляется.
        let analysis_ring: Ring = Arc::new(Mutex::new(VecDeque::new()));
        let frame = Arc::new(Mutex::new(AnalysisFrame::default()));
        let stop_requested = Arc::new(AtomicBool::new(false));
        let context = AnalysisContext {
            analysis_ring: Arc::clone(&analysis_ring),
            stop_requested: Arc::clone(&stop_requested),
            frame: Arc::clone(&frame),
            rate: 48_000,
        };
        let handle = std::thread::spawn(move || context.run());
        // Кладём сигнал в очередь и ждём кадра.
        let samples: Vec<f32> = (0..48_000)
            .map(|index| (index as f32 * 0.05).sin() * 0.5)
            .collect();
        analysis_ring
            .lock()
            .expect("очередь заблокирована")
            .extend(samples);
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let mut published = false;
        while std::time::Instant::now() < deadline {
            if frame.lock().expect("кадр заблокирован").energy > 0.0 {
                published = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        stop_requested.store(true, Ordering::Relaxed);
        handle.join().expect("поток анализа должен завершиться");
        assert!(published, "кадр анализа должен быть опубликован");
    }

    #[test]
    fn analysis_thread_stops_on_request() {
        // Поток анализа спит между кадрами: он должен проснуться и выйти.
        let context = AnalysisContext {
            analysis_ring: Arc::new(Mutex::new(VecDeque::new())),
            stop_requested: Arc::new(AtomicBool::new(false)),
            frame: Arc::new(Mutex::new(AnalysisFrame::default())),
            rate: 48_000,
        };
        let stop_requested = Arc::clone(&context.stop_requested);
        let handle = std::thread::spawn(move || context.run());
        std::thread::sleep(Duration::from_millis(120));
        stop_requested.store(true, Ordering::Relaxed);
        handle
            .join()
            .expect("поток анализа должен завершиться");
    }

    #[test]
    fn buffer_holds_two_seconds_of_sound() {
        // Запас в буфере — две секунды: столько нужно, чтобы устройство ни
        // разу не осталось без данных.
        assert_eq!(buffer_samples(44_100, BUFFER_SECONDS), 88_200);
        assert_eq!(buffer_samples(48_000, BUFFER_SECONDS), 96_000);
        assert!(buffer_samples(44_100, BUFFER_LIMIT_SECONDS) > buffer_samples(44_100, BUFFER_SECONDS));
    }
}
