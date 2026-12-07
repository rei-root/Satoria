//! Библиотека музыки: сканирование папок, метаданные, группировка, поиск.
//!
//! Требования задачи 003: R1 (папки), R2 (метаданные), R3 (группировка),
//! R4 (поиск), R5 (обложки), R10 (устойчивость к проблемам).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::audio::decode;
use crate::cover::{self, CoverKind};

/// Предел памяти под встроенные обложки при сканировании, байт.
pub const ARTWORK_BUDGET: usize = 64 * 1024 * 1024;

/// Расширения файлов, которые считаются музыкой.
pub const AUDIO_EXTENSIONS: [&str; 8] = ["mp3", "flac", "ogg", "oga", "m4a", "aac", "wav", "opus"];

/// Трек библиотеки.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// Путь к файлу.
    pub path: PathBuf,
    /// Название.
    pub title: String,
    /// Исполнитель.
    pub artist: String,
    /// Альбом.
    pub album: String,
    /// Номер трека в альбоме.
    pub track_number: Option<u64>,
    /// Длительность.
    pub duration: Duration,
    /// Откуда взята обложка трека.
    pub artwork: Option<CoverKind>,
    /// Байты встроенной обложки (если она встроена).
    pub artwork_bytes: Option<Vec<u8>>,
    /// Путь к файлу обложки рядом с альбомом.
    pub artwork_path: Option<PathBuf>,
}

impl Track {
    /// Ключ треска для плейлистов и очереди.
    pub fn key(&self) -> String {
        self.path.to_string_lossy().to_string()
    }

    /// Трек без метаданных: названием будет имя файла.
    pub fn from_path(path: &Path) -> Self {
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string());
        let album = path
            .parent()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        Self {
            path: path.to_path_buf(),
            title,
            artist: String::new(),
            album,
            track_number: None,
            duration: Duration::ZERO,
            artwork: None,
            artwork_bytes: None,
            artwork_path: None,
        }
    }
}

/// Альбом библиотеки.
#[derive(Clone, Debug, PartialEq)]
pub struct Album {
    /// Название альбома.
    pub name: String,
    /// Исполнитель альбома.
    pub artist: String,
    /// Треки альбома в порядке номеров.
    pub tracks: Vec<Track>,
}

/// Индекс библиотеки.
#[derive(Clone, Debug, Default)]
pub struct Library {
    /// Все треки.
    pub tracks: Vec<Track>,
    /// Альбомы по имени.
    pub albums: BTreeMap<String, Album>,
    /// Исполнители по имени.
    pub artists: BTreeMap<String, Vec<String>>,
    /// Папки, которые просканированы.
    pub folders: Vec<PathBuf>,
    /// Пропущенные при сканировании файлы с причинами.
    pub skipped: Vec<(PathBuf, String)>,
}

impl Library {
    /// Пустая библиотека.
    pub fn new() -> Self {
        Self::default()
    }

    /// Число треков.
    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    /// Пуста ли библиотека.
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    /// Добавить трек и перестроить группировку.
    pub fn add(&mut self, track: Track) {
        self.tracks.push(track);
        self.rebuild();
    }

    /// Перестроить альбомы и исполнителей по списку треков.
    pub fn rebuild(&mut self) {
        let mut albums: BTreeMap<String, Album> = BTreeMap::new();
        let mut artists: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for track in &self.tracks {
            let album_key = if track.album.is_empty() {
                "Без альбома".to_string()
            } else {
                track.album.clone()
            };
            let album = albums.entry(album_key.clone()).or_insert_with(|| Album {
                name: album_key.clone(),
                artist: track.artist.clone(),
                tracks: Vec::new(),
            });
            album.tracks.push(track.clone());
            if !track.artist.is_empty() {
                let list = artists.entry(track.artist.clone()).or_default();
                if !list.contains(&album_key) {
                    list.push(album_key);
                }
            }
        }
        for album in albums.values_mut() {
            album.tracks.sort_by(|a, b| {
                a.track_number
                    .unwrap_or(u64::MAX)
                    .cmp(&b.track_number.unwrap_or(u64::MAX))
                    .then_with(|| a.title.cmp(&b.title))
            });
        }
        self.albums = albums;
        self.artists = artists;
    }

    /// Найти трек по пути.
    pub fn track_by_path(&self, path: &Path) -> Option<&Track> {
        self.tracks.iter().find(|track| track.path == path)
    }

    /// Поиск по названию, исполнителю и альбому.
    ///
    /// Регистр не учитывается, ищется часть слова.
    pub fn search(&self, query: &str) -> Vec<&Track> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        self.tracks
            .iter()
            .filter(|track| {
                track.title.to_lowercase().contains(&needle)
                    || track.artist.to_lowercase().contains(&needle)
                    || track.album.to_lowercase().contains(&needle)
            })
            .collect()
    }
}

/// Просканировать папку и собрать индекс библиотеки.
///
/// Сканирование устойчиво к проблемам: файл без прав и битый файл
/// пропускаются с записью в `skipped`, а не роняют разбор.
pub fn scan_folder(folder: &Path, library: &mut Library) -> Result<(), String> {
    if !folder.is_dir() {
        return Err(format!("папка не найдена: {}", folder.display()));
    }
    let mut walker = ignore::WalkBuilder::new(folder);
    walker.hidden(true).git_ignore(true).parents(false);
    // Бюджет памяти на встроенные обложки: библиотека не должна раздувать
    // расход память картинками.
    let mut artwork_budget = ARTWORK_BUDGET;
    for entry in walker.build() {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                library.skipped.push((folder.to_path_buf(), error.to_string()));
                continue;
            }
        };
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if !is_audio(path) {
            continue;
        }
        match read_track(path) {
            Ok(mut track) => {
                if let Some(bytes) = &track.artwork_bytes {
                    if artwork_budget > bytes.len() {
                        artwork_budget -= bytes.len();
                    } else {
                        track.artwork_bytes = None;
                    }
                }
                library.tracks.push(track);
            }
            Err(reason) => library.skipped.push((path.to_path_buf(), reason)),
        }
    }
    if !library.folders.iter().any(|existing| existing == folder) {
        library.folders.push(folder.to_path_buf());
    }
    library.rebuild();
    Ok(())
}

/// Прочитать трек: метаданные из тегов, обложка — из файла или рядом.
pub fn read_track(path: &Path) -> Result<Track, String> {
    let info = decode::probe(path).map_err(|error| error.to_string())?;
    let mut track = Track::from_path(path);
    if !info.title.is_empty() {
        track.title = info.title;
    }
    if !info.artist.is_empty() {
        track.artist = info.artist;
    }
    if !info.album.is_empty() {
        track.album = info.album;
    }
    track.track_number = info.track_number;
    track.duration = info.duration;
    let album_dir = path.parent().map(Path::to_path_buf);
    let resolution = cover::resolve(info.artwork.clone(), album_dir.as_deref());
    track.artwork = Some(resolution.kind);
    track.artwork_path = resolution.path.clone();
    track.artwork_bytes = match resolution.kind {
        CoverKind::Embedded => resolution.bytes.clone(),
        _ => None,
    };
    Ok(track)
}

/// Является ли файл аудиофайлом по расширению.
pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .map(|ext| AUDIO_EXTENSIONS.contains(&ext.as_str()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, artist: &str, album: &str, number: u64) -> Track {
        let mut track = Track::from_path(Path::new("/music/song.mp3"));
        track.title = title.to_string();
        track.artist = artist.to_string();
        track.album = album.to_string();
        track.track_number = Some(number);
        track
    }

    #[test]
    fn tracks_are_grouped_into_albums() {
        let mut library = Library::new();
        library.add(track("Second", "Band", "Album", 2));
        library.add(track("First", "Band", "Album", 1));
        let album = &library.albums["Album"];
        assert_eq!(album.tracks.len(), 2);
        assert_eq!(album.tracks[0].title, "First");
        assert_eq!(album.artist, "Band");
    }

    #[test]
    fn artists_list_their_albums() {
        let mut library = Library::new();
        library.add(track("A", "Band", "Album One", 1));
        library.add(track("B", "Band", "Album Two", 1));
        library.add(track("C", "Other", "Album Three", 1));
        assert_eq!(library.artists["Band"].len(), 2);
        assert_eq!(library.artists["Other"].len(), 1);
    }

    #[test]
    fn search_finds_by_title_artist_and_album() {
        let mut library = Library::new();
        library.add(track("Chu Chu Chu", "Sakura", "Sugar Rush", 1));
        assert_eq!(library.search("chu chu").len(), 1);
        assert_eq!(library.search("sakura").len(), 1);
        assert_eq!(library.search("sugar").len(), 1);
        assert_eq!(library.search("нет такого").len(), 0);
        assert_eq!(library.search("  ").len(), 0);
    }

    #[test]
    fn search_is_case_insensitive() {
        let mut library = Library::new();
        library.add(track("Chu", "Sakura", "Album", 1));
        assert_eq!(library.search("CHU").len(), 1);
    }

    #[test]
    fn audio_extensions_are_recognized() {
        assert!(is_audio(Path::new("/music/song.mp3")));
        assert!(is_audio(Path::new("/music/song.FLAC")));
        assert!(!is_audio(Path::new("/music/cover.jpg")));
        assert!(!is_audio(Path::new("/music/noextension")));
    }

    #[test]
    fn missing_folder_is_an_error() {
        let mut library = Library::new();
        let result = scan_folder(Path::new("/nonexistent-folder-satoria"), &mut library);
        assert!(result.is_err());
    }

    #[test]
    fn scan_reads_fixture_track() {
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/tone.wav");
        let track = read_track(&fixture).expect("фикстура должна читаться");
        assert_eq!(track.title, "tone");
        assert_eq!(track.album, "fixtures");
        assert!(track.duration.as_secs_f64() > 1.9);
        // Рядом с фикстурой лежит cover.png — обложка берётся из него.
        assert_eq!(track.artwork, Some(CoverKind::Sidecar));
    }

    #[test]
    fn scan_can_run_in_background_thread() {
        // Сканирование идёт в отдельном потоке: интерфейс не блокируется.
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures");
        let handle = std::thread::spawn(move || {
            let mut library = Library::new();
            let result = scan_folder(&fixture, &mut library);
            (result, library.len())
        });
        let (result, count) = handle.join().expect("поток сканирования должен завершиться");
        assert!(result.is_ok());
        assert!(count >= 1);
    }
}
