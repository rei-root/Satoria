//! «Источник музыки» — точка расширения продукта.
//!
//! Требование R14: единый интерфейс источника с локальной реализацией и
//! описанным контрактом для удалённого источника (Navidrome по протоколу
//! Subsonic). Сетевого кода здесь нет — это задел, а не реализация.
//! Контракт: `docs/architecture/music-source.md`.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// Ссылка на трек внутри источника.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackRef {
    /// Идентификатор трека внутри источника.
    pub id: String,
    /// Локальный путь (для локального источника).
    pub path: PathBuf,
    /// Название трека.
    pub title: String,
    /// Исполнитель.
    pub artist: String,
    /// Альбом.
    pub album: String,
    /// Длительность.
    pub duration: Duration,
}

/// Метаданные трека, доступные до декодирования.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackMetadata {
    /// Название трека.
    pub title: String,
    /// Исполнитель.
    pub artist: String,
    /// Альбом.
    pub album: String,
    /// Длительность.
    pub duration: Duration,
    /// Встроенная обложка, если она есть в файле.
    pub artwork: Option<Vec<u8>>,
}

/// Читатель аудиоданных трека.
pub trait TrackReader: Send {
    /// Метаданные трека.
    fn metadata(&self) -> TrackMetadata;
    /// Прочитать следующий блок моно-сэмплов в диапазоне -1.0..1.0.
    ///
    /// Пустой вектор означает конец трека.
    fn read_frame(&mut self) -> Result<Vec<f32>, String>;
    /// Перемотать на указанную позицию.
    fn seek(&mut self, position: Duration) -> Result<(), String>;
    /// Полная длительность трека.
    fn total_duration(&self) -> Duration;
}

/// Источник музыки: локальная папка, а в будущем — удалённый сервер.
pub trait MusicSource: Send + Sync {
    /// Имя источника для интерфейса.
    fn name(&self) -> &str;
    /// Список треков источника.
    fn tracks(&self) -> Result<Vec<TrackRef>, String>;
    /// Открыть трек для чтения.
    fn open(&self, track: &TrackRef) -> Result<Box<dyn TrackReader>, String>;
}

/// Локальный источник: обычная папка с музыкой.
#[derive(Clone, Debug)]
pub struct LocalFolderSource {
    root: PathBuf,
}

impl LocalFolderSource {
    /// Новый источник над папкой.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Корневая папка источника.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Собрать ссылку на трек из пути: название — из имени файла.
    pub fn track_ref(&self, path: &Path) -> TrackRef {
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string());
        let album = path
            .parent()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        TrackRef {
            id: path.to_string_lossy().to_string(),
            path: path.to_path_buf(),
            title,
            artist: String::new(),
            album,
            duration: Duration::ZERO,
        }
    }
}

impl MusicSource for LocalFolderSource {
    fn name(&self) -> &str {
        "Локальная папка"
    }

    fn tracks(&self) -> Result<Vec<TrackRef>, String> {
        Ok(Vec::new())
    }

    fn open(&self, track: &TrackRef) -> Result<Box<dyn TrackReader>, String> {
        Err(format!(
            "локальный источник открывает файл через decode::Decoder: {}",
            track.path.display()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_ref_falls_back_to_file_name() {
        let source = LocalFolderSource::new("/music");
        let track = source.track_ref(Path::new("/music/Album/03 Song.mp3"));
        assert_eq!(track.title, "03 Song");
        assert_eq!(track.album, "Album");
        assert_eq!(track.id, "/music/Album/03 Song.mp3");
    }

    #[test]
    fn local_source_reports_its_name() {
        let source = LocalFolderSource::new("/music");
        assert_eq!(source.name(), "Локальная папка");
        assert_eq!(source.root(), Path::new("/music"));
    }

    #[test]
    fn local_source_tracks_are_empty_without_scan() {
        let source = LocalFolderSource::new("/music");
        assert!(source.tracks().unwrap().is_empty());
    }
}
