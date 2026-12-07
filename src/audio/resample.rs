//! Ресемплинг моно: частота файла → частота устройства.
//!
//! Требование R6: сэмплы файла и сэмплы устройства считаются в разных
//! частотах (файл 44100 Гц, устройство 48000 Гц). Без приведения к частоте
//! устройства кольцевой буфер пустеет мгновенно: звук «хрустнет» и пропадёт.
//!
//! Ресемплер приводит поток файла к частоте устройства шагом
//! `file_rate * speed / device_rate`: скорость воспроизведения меняет шаг, а не
//! частоту файла. Между сэмплами файла — линейная интерполяция, а когда файл
//! быстрее устройства (шаг больше единицы), входной поток проходит через
//! однополюсный фильтр: без него верхние частоты складывались бы в aliasing.
//!
//! Реализация своя, без новой зависимости: приложение должно остаться лёгким.

use std::collections::VecDeque;

/// Ресемплер моно-сигнала.
#[derive(Debug, Default)]
pub struct Resampler {
    /// Шаг: сколько сэмплов файла приходится на один сэмпл устройства.
    ratio: f64,
    /// Позиция чтения в потоке файла (в сэмплах файла).
    pos: f64,
    /// Индекс первого сэмпла в буфере.
    base: u64,
    /// Буфер отфильтрованных сэмплов файла, ещё не использованных.
    input: VecDeque<f32>,
    /// Состояние однополюсного фильтра: последнее значение потока.
    filter: f32,
    /// Фильтр инициализирован первым сэмплом.
    primed: bool,
}

impl Resampler {
    /// Новый ресемплер с шагом 1:1.
    pub fn new() -> Self {
        Self {
            ratio: 1.0,
            pos: 0.0,
            base: 0,
            input: VecDeque::new(),
            filter: 0.0,
            primed: false,
        }
    }

    /// Задать шаг по частоте файла, частоте устройства и скорости.
    ///
    /// Скорость воспроизведения меняет шаг, а не частоту файла: при ускорении
    /// файл читается быстрее, при замедлении — медленнее.
    pub fn set_ratio(&mut self, file_rate: u32, device_rate: u32, speed: f32) {
        let device_rate = device_rate.max(1) as f64;
        let file_rate = file_rate.max(1) as f64;
        let speed = speed.clamp(0.25, 4.0) as f64;
        self.ratio = file_rate * speed / device_rate;
    }

    /// Текущий шаг: сэмплов файла на один сэмпл устройства.
    pub fn ratio(&self) -> f64 {
        self.ratio
    }

    /// Положить сэмплы файла в буфер.
    pub fn push(&mut self, samples: &[f32]) {
        for sample in samples {
            self.push_one(*sample);
        }
    }

    /// Положить один сэмпл файла в буфер.
    ///
    /// Фильтр пропускает поток, когда файл быстрее устройства: сглаживание
    /// убирает aliasing, а при шаге 1 или меньше он не трогает сигнал.
    pub fn push_one(&mut self, sample: f32) {
        let alpha = (1.0 / self.ratio).clamp(0.0, 1.0) as f32;
        if !self.primed {
            self.filter = sample;
            self.primed = true;
        } else {
            self.filter += alpha * (sample - self.filter);
        }
        self.input.push_back(self.filter);
    }

    /// Число сэмплов в буфере.
    pub fn buffered(&self) -> usize {
        self.input.len()
    }

    /// Текущая позиция чтения в потоке файла.
    pub fn position(&self) -> f64 {
        self.pos
    }

    /// Сколько сэмплов файла не хватает, чтобы выдать `frames` сэмплов устройства.
    ///
    /// Ровно столько и надо забрать из кольцевого буфера: больше — значит
    /// кольцевой буфер пустеет быстрее, чем декодер его наполняет, и звук
    /// начинает рваться.
    pub fn missing(&self, frames: usize) -> usize {
        if self.ratio <= 0.0 || frames == 0 {
            return 0;
        }
        // Последний выдаваемый сэмпл стоит в позиции `pos + (frames-1) * ratio`,
        // и для интерполяции нужен ещё и его сосед справа. Значит последний
        // нужный сэмпл файла — это `floor(pos + (frames-1)*ratio) + 1`, а всего
        // сэмплов нужно на единицу больше.
        //
        // Раньше здесь считалось `floor(pos + frames*ratio) + 1`: при шаге меньше
        // единицы (файл 44,1 кГц, устройство 48 кГц) граница окна иногда не
        // пересекается, и одного сэмпла не хватало — тогда последний кадр
        // блока выходил тишиной. Ровно один такой блок на трек, и звук
        // «хрустел» в начале.
        let last = self.pos + (frames as f64 - 1.0) * self.ratio;
        let exclusive = last.floor() as i64 + 2;
        let have = self.base as i64 + self.input.len() as i64;
        (exclusive - have).max(0) as usize
    }

    /// Сбросить состояние: следующий трек начинается с нуля.
    pub fn reset(&mut self) {
        self.pos = 0.0;
        self.base = 0;
        self.input.clear();
        self.filter = 0.0;
        self.primed = false;
    }

    /// Следующий сэмпл устройства.
    ///
    /// `None` — данных не хватает: колбэк должен писать тишину, а не мусор.
    pub fn next(&mut self) -> Option<f32> {
        if self.ratio <= 0.0 || self.input.len() < 2 {
            return None;
        }
        let index = self.pos.floor() as i64;
        let frac = (self.pos - index as f64) as f32;
        let offset = index - self.base as i64;
        if offset < 0 {
            return None;
        }
        let offset = offset as usize;
        if offset + 1 >= self.input.len() {
            // Данных ещё не хватает: ждём следующую порцию, позицию не двигаем.
            return None;
        }
        let first = self.input[offset];
        let second = self.input[offset + 1];
        let value = first + (second - first) * frac;
        self.pos += self.ratio;
        self.trim();
        Some(value)
    }

    /// Выбросить сэмплы, которые больше не нужны.
    fn trim(&mut self) {
        let keep_from = self.pos.floor() as i64;
        let base = self.base as i64;
        let drop = (keep_from - base).max(0) as usize;
        for _ in 0..drop {
            self.input.pop_front();
        }
        self.base += drop as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Тон заданной частоты: значение сэмпла — синус его позиции.
    fn tone(rate: f64, freq: f64, seconds: f64) -> Vec<f32> {
        let count = (rate * seconds) as usize;
        (0..count)
            .map(|index| (2.0 * std::f64::consts::PI * freq * index as f64 / rate).sin() as f32)
            .collect()
    }

    #[test]
    fn equal_rates_pass_samples_unchanged() {
        let mut resampler = Resampler::new();
        resampler.set_ratio(48_000, 48_000, 1.0);
        let samples = vec![0.1f32, 0.2, 0.3, 0.4];
        resampler.push(&samples);
        // Линейной интерполяции нужен один сэмпл впереди: последний отдаётся
        // вместе со следующим.
        let out: Vec<f32> = (0..3).map(|_| resampler.next().unwrap()).collect();
        assert_eq!(out, vec![0.1f32, 0.2, 0.3]);
    }

    #[test]
    fn upsampling_interpolates_between_neighbours() {
        let mut resampler = Resampler::new();
        // Файл вдвое медленнее устройства: между сэмплами нужен полутон.
        resampler.set_ratio(24_000, 48_000, 1.0);
        resampler.push(&[0.0f32, 1.0]);
        let first = resampler.next().expect("первый сэмпл");
        let second = resampler.next().expect("второй сэмпл");
        assert!((first - 0.0).abs() < 1e-6, "первый: {first}");
        assert!((second - 0.5).abs() < 1e-6, "второй: {second}");
    }

    #[test]
    fn downsampling_halves_the_number_of_samples() {
        let mut resampler = Resampler::new();
        // Файл вдвое быстрее устройства: два сэмпла файла на один устройства.
        resampler.set_ratio(96_000, 48_000, 1.0);
        resampler.push(&[1.0f32; 8]);
        let mut out = Vec::new();
        while let Some(value) = resampler.next() {
            out.push(value);
        }
        assert_eq!(out.len(), 4, "получено {} сэмплов", out.len());
        assert!(out.iter().all(|value| (value - 1.0).abs() < 1e-6));
    }

    #[test]
    fn missing_data_yields_silence_not_noise() {
        let mut resampler = Resampler::new();
        resampler.set_ratio(48_000, 48_000, 1.0);
        resampler.push(&[0.5f32]);
        assert_eq!(resampler.next(), None, "данных нет — тишина");
    }

    #[test]
    fn speed_changes_the_step() {
        let mut resampler = Resampler::new();
        resampler.set_ratio(48_000, 48_000, 1.0);
        assert!((resampler.ratio() - 1.0).abs() < 1e-9);
        resampler.set_ratio(48_000, 48_000, 2.0);
        assert!((resampler.ratio() - 2.0).abs() < 1e-9);
        resampler.set_ratio(48_000, 48_000, 0.5);
        assert!((resampler.ratio() - 0.5).abs() < 1e-9);
    }

    #[test]
    fn tone_keeps_its_pitch_after_resampling() {
        // Тон 100 Гц в файле 44100 Гц, устройство 48000 Гц: после ресемплинга
        // частота тона не должна измениться.
        let file_rate = 44_100u32;
        let device_rate = 48_000u32;
        let tone_hz = 100.0f64;
        let samples = tone(file_rate as f64, tone_hz, 1.0);
        let mut resampler = Resampler::new();
        resampler.set_ratio(file_rate, device_rate, 1.0);
        resampler.push(&samples);
        let mut out = Vec::new();
        while let Some(value) = resampler.next() {
            out.push(value);
        }
        assert!(out.len() > 40_000, "получено {} сэмплов", out.len());
        // Смена знака на минус — это положительный полупериод.
        let mut crossings = 0;
        for pair in out.windows(2) {
            if pair[0] >= 0.0 && pair[1] < 0.0 {
                crossings += 1;
            }
        }
        let seconds = out.len() as f64 / device_rate as f64;
        let measured = crossings as f64 / seconds;
        assert!(
            (measured - tone_hz).abs() < 3.0,
            "частота после ресемплинга: {measured} Гц"
        );
    }

    #[test]
    fn missing_reports_exactly_what_is_needed() {
        let mut resampler = Resampler::new();
        resampler.set_ratio(48_000, 48_000, 1.0);
        // Два сэмпла устройства — это сэмплы 0, 1 и сосед для интерполяции.
        assert_eq!(resampler.missing(2), 3);
        resampler.push(&[1.0, 2.0]);
        assert_eq!(resampler.missing(2), 1, "один сэмпл ещё нужен");
        let _ = resampler.next();
        assert_eq!(resampler.missing(2), 2, "один сэмпл ушёл — нужно два");
    }

    #[test]
    fn missing_covers_the_neighbour_of_the_last_frame() {
        // Шаг меньше единицы (файл 44,1 кГц, устройство 48 кГц): блок должен
        // брать ровно столько сэмплов, чтобы ни один кадр не остался тишиной.
        let mut resampler = Resampler::new();
        resampler.set_ratio(44_100, 48_000, 1.0);
        let frames = 2048;
        let mut file_samples = Vec::new();
        let mut silent = 0usize;
        for _ in 0..8 {
            let missing = resampler.missing(frames);
            file_samples.extend(std::iter::repeat(0.5).take(missing));
            resampler.push(&file_samples);
            file_samples.clear();
            for _ in 0..frames {
                if resampler.next().is_none() {
                    silent += 1;
                }
            }
        }
        assert_eq!(silent, 0, "ни один кадр блока не должен быть тишиной");
    }

    #[test]
    fn reset_starts_the_stream_over() {
        let mut resampler = Resampler::new();
        resampler.set_ratio(48_000, 48_000, 1.0);
        resampler.push(&[1.0f32, 2.0]);
        assert_eq!(resampler.next(), Some(1.0));
        resampler.reset();
        assert_eq!(resampler.buffered(), 0);
        resampler.push(&[7.0f32, 8.0]);
        assert_eq!(resampler.next(), Some(7.0));
    }
}

