//! Декодирование аудио и чтение метаданных (symphonia).
//!
//! Требования: R5 (mp3, flac, ogg, m4a, wav), R6 (обложка из метаданных),
//! R11 (битый файл не роняет приложение).

use std::fs::File;
use std::path::Path;
use std::time::Duration;

use symphonia::core::audio::{AudioBuffer, GenericAudioBufferRef};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::CodecParameters;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, StandardTag, Tag};
use symphonia::core::units;

use crate::audio::artwork;

/// Метаданные трека.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackInfo {
    /// Название трека.
    pub title: String,
    /// Исполнитель.
    pub artist: String,
    /// Альбом.
    pub album: String,
    /// Номер трека в альбоме.
    pub track_number: Option<u64>,
    /// Длительность.
    pub duration: Duration,
    /// Частота сэмплов файла.
    pub sample_rate: u32,
    /// Число каналов файла.
    pub channels: u16,
    /// Встроенная обложка, если она есть.
    pub artwork: Option<Vec<u8>>,
}

/// Значение стандартного тега.
fn tag_value(tag: &Tag) -> Option<String> {
    match &tag.std {
        Some(StandardTag::TrackTitle(value)) => Some(value.to_string()),
        Some(StandardTag::Artist(value)) => Some(value.to_string()),
        Some(StandardTag::Album(value)) => Some(value.to_string()),
        Some(StandardTag::TrackNumber(value)) => Some(value.to_string()),
        _ => None,
    }
}

/// Прочитать метаданные трека без декодирования аудио.
pub fn probe(path: &Path) -> Result<TrackInfo, String> {
    let mut format = open_format(path)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| "в файле нет аудиодорожки".to_string())?;
    let params = match &track.codec_params {
        Some(CodecParameters::Audio(params)) => params,
        _ => return Err("в файле нет аудиокодека".to_string()),
    };
    let duration = match (track.time_base, track.num_frames) {
        (Some(time_base), Some(frames)) => time_base
            .calc_duration(units::Duration::new(frames))
            .map(|time| time.as_secs_f64())
            .unwrap_or(0.0),
        _ => 0.0,
    };
    let mut info = TrackInfo {
        duration: Duration::from_secs_f64(duration),
        sample_rate: params.sample_rate.unwrap_or(0),
        channels: params.channels.as_ref().map(|c| c.count() as u16).unwrap_or(0),
        ..TrackInfo::default()
    };

    let metadata = format.metadata();
    if let Some(revision) = metadata.current() {
        for tag in &revision.media.tags {
            let Some(value) = tag_value(tag) else {
                continue;
            };
            match &tag.std {
                Some(StandardTag::TrackTitle(_)) => info.title = value,
                Some(StandardTag::Artist(_)) => info.artist = value,
                Some(StandardTag::Album(_)) => info.album = value,
                Some(StandardTag::TrackNumber(_)) => {
                    info.track_number = value.trim().parse::<u64>().ok()
                }
                _ => {}
            }
        }
        if let Some(visual) = revision.media.visuals.first() {
            if !visual.data.is_empty() {
                info.artwork = Some(visual.data.to_vec());
            }
        }
    }
    // symphonia отдаёт встроенную картинку только для FLAC: для mp3 и m4a
    // список visuals пустой, поэтому эти контейнеры разбираются своими
    // силами (см. audio::artwork).
    if info.artwork.is_none() {
        info.artwork = artwork::embedded_artwork(path);
    }
    Ok(info)
}

/// Открыть контейнер и определить формат.
fn open_format(path: &Path) -> Result<Box<dyn symphonia::core::formats::FormatReader>, String> {
    let file = File::open(path).map_err(|e| format!("файл не открывается: {e}"))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(extension);
    }
    symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            Default::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| format!("формат не распознан: {e}"))
}

/// Декодер одного трека: читает моно-сэмплы по требованию.
pub struct Decoder {
    format: Box<dyn symphonia::core::formats::FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    info: TrackInfo,
    frames_decoded: u64,
    end_of_stream: bool,
}

impl Decoder {
    /// Открыть трек и подготовить декодер.
    pub fn open(path: &Path) -> Result<Decoder, String> {
        let mut format = open_format(path)?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| "в файле нет аудиодорожки".to_string())?;
        let track_id = track.id;
        let params = match &track.codec_params {
            Some(CodecParameters::Audio(params)) => params.clone(),
            _ => return Err("в файле нет аудиокодека".to_string()),
        };
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default())
            .map_err(|e| format!("декодер не создан: {e}"))?;
        let info = probe(path).unwrap_or_default();
        Ok(Decoder {
            format,
            decoder,
            track_id,
            info,
            frames_decoded: 0,
            end_of_stream: false,
        })
    }

    /// Метаданные трека.
    pub fn info(&self) -> &TrackInfo {
        &self.info
    }

    /// Частота сэмплов файла.
    pub fn sample_rate(&self) -> u32 {
        self.info.sample_rate
    }

    /// Прочитать следующий блок моно-сэмплов.
    pub fn read_samples(&mut self) -> Result<Vec<f32>, String> {
        if self.end_of_stream {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        while out.len() < 4096 {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => {
                    self.end_of_stream = true;
                    break;
                }
                Err(e) => {
                    self.end_of_stream = true;
                    return Err(format!("декодирование прервано: {e}"));
                }
            };
            let decoded = match self.decoder.decode(&packet) {
                Ok(decoded) => decoded,
                Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
                Err(e) => {
                    self.end_of_stream = true;
                    return Err(format!("декодирование прервано: {e}"));
                }
            };
            out.extend_from_slice(&mix_to_mono(&decoded));
            self.frames_decoded += decoded.frames() as u64;
        }
        Ok(out)
    }

    /// Перемотать на позицию.
    pub fn seek(&mut self, position: Duration) -> Result<(), String> {
        let seconds = position.as_secs_f64().max(0.0);
        let target = units::Time::try_from_secs_f64(seconds)
            .ok_or_else(|| "некорректная позиция перемотки".to_string())?;
        self.format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: target,
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|e| format!("перемотка не удалась: {e}"))?;
        self.decoder.reset();
        self.end_of_stream = false;
        Ok(())
    }

    /// Число декодированных сэмплов.
    pub fn frames_decoded(&self) -> u64 {
        self.frames_decoded
    }
}

/// Свести буфер к одноканальному сигналу.
fn mix_to_mono(buffer: &GenericAudioBufferRef<'_>) -> Vec<f32> {
    let channels = buffer.num_planes();
    let frames = buffer.frames();
    if channels == 0 || frames == 0 {
        return Vec::new();
    }
    let mut planes: Vec<Vec<f32>> = Vec::with_capacity(channels);
    buffer.copy_to_vecs_planar(&mut planes);
    if planes.len() != channels {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(frames);
    for frame in 0..frames {
        let mut sum = 0.0f32;
        for plane in &planes {
            if frame < plane.len() {
                sum += plane[frame];
            }
        }
        out.push(sum / channels as f32);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    #[test]
    fn wav_probe_reads_duration_and_rate() {
        let info = probe(&fixture("tone.wav")).expect("wav должен читаться");
        assert_eq!(info.sample_rate, 44100);
        assert_eq!(info.channels, 1);
        assert!(info.duration.as_secs_f64() > 1.9);
    }

    #[test]
    fn wav_without_tags_has_empty_title() {
        let info = probe(&fixture("tone.wav")).expect("wav должен читаться");
        assert!(info.title.is_empty());
        assert!(info.artwork.is_none());
    }

    #[test]
    fn missing_file_is_an_error_not_a_panic() {
        let result = probe(Path::new("/nonexistent/file.mp3"));
        assert!(result.is_err());
    }

    #[test]
    fn decoder_produces_samples() {
        let mut decoder = Decoder::open(&fixture("tone.wav")).expect("декодер должен открыться");
        let samples = decoder.read_samples().expect("сэмплы должны читаться");
        assert!(!samples.is_empty());
        assert!(samples.iter().all(|s| (-1.0..=1.0).contains(s)));
        assert!(samples.iter().any(|s| s.abs() > 0.01));
    }
}
