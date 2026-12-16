//! Библиотека музыки: сканирование папок, метаданные, группировка, поиск.
//!
//! Требования задачи 003: R1 (папки), R2 (метаданные), R3 (группировка),
//! R4 (поиск), R5 (обложки), R10 (устойчивость к проблемам).
//! Требования задачи 020: дерево папок, разделение одноимённых альбомов,
//! управление папками и сохранение индекса.

use std::borrow::Borrow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::audio::decode;
use crate::cover::{self, CoverKind};

/// Предел памяти под встроенные обложки при сканировании, байт.
pub const ARTWORK_BUDGET: usize = 64 * 1024 * 1024;

/// Расширения файлов, которые считаются музыкой.
pub const AUDIO_EXTENSIONS: [&str; 8] = ["mp3", "flac", "ogg", "oga", "m4a", "aac", "wav", "opus"];

/// Подпапка для треков, лежащих в корне добавленной папки.
pub const ROOT_SUBFOLDER: &str = ".";

/// Трек библиотеки.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// Путь к файлу.
    pub path: PathBuf,
    /// Добавленная папка, из которой взят трек.
    pub folder: PathBuf,
    /// Подпапка относительно добавленной папки; `.` — её корень.
    pub subfolder: PathBuf,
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
    /// Время изменения файла, секунды с начала эпохи.
    ///
    /// По нему пересканирование понимает, что файл не менялся: метаданные
    /// читаются заново только для изменившихся файлов.
    pub modified: Option<u64>,
    /// Размер файла, байты.
    pub size: u64,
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
            folder: PathBuf::new(),
            subfolder: PathBuf::from(ROOT_SUBFOLDER),
            title,
            artist: String::new(),
            album,
            track_number: None,
            duration: Duration::ZERO,
            artwork: None,
            artwork_bytes: None,
            artwork_path: None,
            modified: None,
            size: 0,
        }
    }

    /// Ключ альбома, которому принадлежит трек.
    pub fn album_key(&self) -> AlbumKey {
        AlbumKey {
            folder: self.folder.clone(),
            subfolder: self.subfolder.clone(),
            name: album_name(self),
        }
    }
}

/// Альбом библиотеки: папка, подпапка и название.
///
/// Альбом — это не только название: одноимённые альбомы из разных папок
/// остаются разными альбомами.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AlbumKey {
    /// Добавленная папка.
    pub folder: PathBuf,
    /// Подпапка относительно добавленной папки.
    pub subfolder: PathBuf,
    /// Название альбома.
    pub name: String,
}

/// Альбом библиотеки.
#[derive(Clone, Debug, PartialEq)]
pub struct Album {
    /// Название альбома.
    pub name: String,
    /// Исполнитель альбома.
    pub artist: String,
    /// Добавленная папка.
    pub folder: PathBuf,
    /// Подпапка относительно добавленной папки.
    pub subfolder: PathBuf,
    /// Треки альбома в порядке номеров.
    pub tracks: Vec<Track>,
}

impl Album {
    /// Ключ альбома.
    pub fn key(&self) -> AlbumKey {
        AlbumKey {
            folder: self.folder.clone(),
            subfolder: self.subfolder.clone(),
            name: self.name.clone(),
        }
    }
}

/// Добавленная папка в дереве библиотеки.
///
/// Дерево строится вместе с индексом и хранится в нём: пересобирать его на
/// каждый кадр панели — лишняя работа каждый кадр.
#[derive(Clone, Debug, PartialEq)]
pub struct FolderNode {
    /// Путь папки.
    pub path: PathBuf,
    /// Число треков в папке.
    pub tracks: usize,
    /// Подпапки с треками, по возрастанию относительного пути.
    pub subfolders: Vec<SubfolderNode>,
}

/// Подпапка добавленной папки.
#[derive(Clone, Debug, PartialEq)]
pub struct SubfolderNode {
    /// Путь относительно добавленной папки; `.` — её корень.
    pub path: PathBuf,
    /// Альбомы подпапки по имени.
    pub albums: Vec<AlbumKey>,
}

/// Индекс библиотеки.
#[derive(Clone, Debug, Default)]
pub struct Library {
    /// Все треки.
    pub tracks: Vec<Track>,
    /// Альбомы по папке, подпапке и названию.
    pub albums: BTreeMap<AlbumKey, Album>,
    /// Исполнители по имени.
    pub artists: BTreeMap<String, Vec<AlbumKey>>,
    /// Добавленные папки в порядке добавления.
    pub folders: Vec<PathBuf>,
    /// Дерево: папка → подпапки → альбомы. Строится вместе с индексом.
    pub tree: Vec<FolderNode>,
    /// Альбомы по имени: общий список для панели.
    pub album_order: Vec<AlbumKey>,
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
        let mut albums: BTreeMap<AlbumKey, Album> = BTreeMap::new();
        let mut artists: BTreeMap<String, Vec<AlbumKey>> = BTreeMap::new();
        for track in &self.tracks {
            let key = track.album_key();
            let album = albums.entry(key.clone()).or_insert_with(|| Album {
                name: key.name.clone(),
                artist: track.artist.clone(),
                folder: track.folder.clone(),
                subfolder: track.subfolder.clone(),
                tracks: Vec::new(),
            });
            album.tracks.push(track.clone());
            if !track.artist.is_empty() {
                let list = artists.entry(track.artist.clone()).or_default();
                if !list.contains(&key) {
                    list.push(key);
                }
            }
        }
        for album in albums.values_mut() {
            sort_tracks(&mut album.tracks);
        }
        self.albums = albums;
        self.artists = artists;
        self.tree = build_tree(&self.folders, &self.tracks);
        self.album_order = {
            let mut order: Vec<AlbumKey> = self.albums.keys().cloned().collect();
            order.sort_by(|a, b| {
                a.name
                    .cmp(&b.name)
                    .then_with(|| a.folder.cmp(&b.folder))
                    .then_with(|| a.subfolder.cmp(&b.subfolder))
            });
            order
        };
    }

    /// Найти трек по пути.
    pub fn track_by_path(&self, path: &Path) -> Option<&Track> {
        self.tracks.iter().find(|track| track.path == path)
    }

    /// Поиск по названию, исполнителю и альбому.
    ///
    /// Регистр не учитывается, ищется часть слова. Ищет по всем папкам;
    /// папка найденного трека — в его поле `folder`.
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

    /// Альбомы, подходящие под поиск, — по общему списку.
    pub fn matching_albums(&self, search: &str) -> Vec<AlbumKey> {
        let query = search.trim().to_lowercase();
        if query.is_empty() {
            return self.album_order.clone();
        }
        self.album_order
            .iter()
            .filter(|key| {
                self.albums.get(*key).is_some_and(|album| {
                    album.name.to_lowercase().contains(&query)
                        || album.artist.to_lowercase().contains(&query)
                })
            })
            .cloned()
            .collect()
    }

    /// Число треков добавленной папки.
    pub fn folder_track_count(&self, folder: &Path) -> usize {
        self.tracks
            .iter()
            .filter(|track| track.folder == folder)
            .count()
    }

    /// Добавить папку в библиотеку. Возвращает число добавленных треков.
    ///
    /// Трек принадлежит первой добавленной папке, которая его содержит.
    /// Папка, которая уже входит в добавленную раньше, не добавляется
    /// повторно: её треки уже в библиотеке.
    pub fn add_folder(&mut self, folder: &Path) -> Result<usize, String> {
        if !folder.is_dir() {
            return Err(format!("папка не найдена: {}", folder.display()));
        }
        if covered_by(&self.folders, folder) {
            return Ok(0);
        }
        let mut scanned = Library::new();
        scan_folder(folder, &mut scanned)?;
        let mut known: HashSet<PathBuf> =
            self.tracks.iter().map(|track| track.path.clone()).collect();
        let mut added = 0;
        for track in scanned.tracks {
            if known.insert(track.path.clone()) {
                self.tracks.push(track);
                added += 1;
            }
        }
        self.skipped.extend(scanned.skipped);
        self.folders.push(folder.to_path_buf());
        self.rebuild();
        Ok(added)
    }

    /// Пересканировать добавленную папку: заменить её треки свежими.
    ///
    /// Метаданные файлов, которые не менялись, берутся из прошлого
    /// сканирования: пересканирование не читает теги заново.
    ///
    /// Возвращает число треков папки после пересканирования.
    pub fn rescan_folder(&mut self, folder: &Path) -> Result<usize, String> {
        let Some(existing) = find_folder(&self.folders, folder) else {
            return Err(format!("папка не добавлена: {}", folder.display()));
        };
        let cache: HashMap<PathBuf, Track> = self
            .tracks
            .iter()
            .filter(|track| track.folder == existing)
            .map(|track| (track.path.clone(), track.clone()))
            .collect();
        let mut scanned = Library::new();
        scan_folder_with(&existing, &mut scanned, Some(&cache))?;
        let mut known: HashSet<PathBuf> = self
            .tracks
            .iter()
            .filter(|track| track.folder != existing)
            .map(|track| track.path.clone())
            .collect();
        self.tracks.retain(|track| track.folder != existing);
        self.skipped
            .retain(|(path, _)| !path.starts_with(&existing));
        let mut count = 0;
        for track in scanned.tracks {
            if known.insert(track.path.clone()) {
                self.tracks.push(track);
                count += 1;
            }
        }
        self.skipped.extend(scanned.skipped);
        self.rebuild();
        Ok(count)
    }

    /// Убрать папку и её треки. Возвращает ключи убранных треков.
    ///
    /// Файлы на диске не трогаются.
    pub fn remove_folder(&mut self, folder: &Path) -> Vec<String> {
        let Some(existing) = find_folder(&self.folders, folder) else {
            return Vec::new();
        };
        let mut removed = Vec::new();
        self.tracks.retain(|track| {
            if track.folder == existing {
                removed.push(track.key());
                false
            } else {
                true
            }
        });
        self.folders.retain(|folder| folder != &existing);
        self.skipped
            .retain(|(path, _)| !path.starts_with(&existing));
        self.rebuild();
        removed
    }
}

/// Известный трек для файла, который не менялся.
///
/// Возвращается, если файл тот же и не менялся с прошлого сканирования.
fn cached_track(path: &Path, cache: Option<&HashMap<PathBuf, Track>>) -> Option<Track> {
    let cache = cache?;
    let previous = cache.get(path)?;
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|since| since.as_secs());
    if previous.modified != modified || previous.size != meta.len() {
        return None;
    }
    Some(previous.clone())
}

/// Название альбома трека: без тега — «Без альбома».
fn album_name(track: &Track) -> String {
    if track.album.is_empty() {
        "Без альбома".to_string()
    } else {
        track.album.clone()
    }
}

/// Порядок треков в альбоме: по номеру, затем по названию.
///
/// Принимает и сами треки, и ссылки на них: дерево библиотеки треки не
/// копирует.
fn sort_tracks<T: Borrow<Track>>(tracks: &mut [T]) {
    tracks.sort_by(|a, b| {
        let (a, b): (&Track, &Track) = (a.borrow(), b.borrow());
        a.track_number
            .unwrap_or(u64::MAX)
            .cmp(&b.track_number.unwrap_or(u64::MAX))
            .then_with(|| a.title.cmp(&b.title))
    });
}

/// Дерево библиотеки: папка → подпапки → альбомы.
///
/// Альбомы в подпапке идут по имени, подпапки — по пути.
fn build_tree(folders: &[PathBuf], tracks: &[Track]) -> Vec<FolderNode> {
    folders
        .iter()
        .map(|folder| {
            let mut subfolders: BTreeMap<&Path, BTreeMap<String, Vec<&Track>>> = BTreeMap::new();
            let mut count = 0;
            for track in tracks.iter().filter(|track| &track.folder == folder) {
                count += 1;
                subfolders
                    .entry(track.subfolder.as_path())
                    .or_default()
                    .entry(album_name(track))
                    .or_default()
                    .push(track);
            }
            FolderNode {
                path: folder.clone(),
                tracks: count,
                subfolders: subfolders
                    .into_iter()
                    .map(|(path, albums)| SubfolderNode {
                        albums: albums
                            .into_iter()
                            .map(|(name, tracks)| AlbumKey {
                                folder: folder.clone(),
                                subfolder: path.to_path_buf(),
                                name,
                            })
                            .collect(),
                        path: path.to_path_buf(),
                    })
                    .collect(),
            }
        })
        .collect()
}

/// Канонический путь папки: одно и то же место, введённое по-разному,
/// должно совпадать.
fn canonical(folder: &Path) -> PathBuf {
    std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf())
}

/// Добавленная папка, совпадающая с указанной.
fn find_folder(folders: &[PathBuf], folder: &Path) -> Option<PathBuf> {
    let target = canonical(folder);
    folders
        .iter()
        .find(|existing| canonical(existing) == target)
        .cloned()
}

/// Входит ли папка в уже добавленную (или совпадает с ней).
fn covered_by(folders: &[PathBuf], folder: &Path) -> bool {
    let target = canonical(folder);
    folders.iter().any(|existing| {
        let existing = canonical(existing);
        target == existing || target.starts_with(&existing)
    })
}

/// Подпапка трека относительно добавленной папки.
fn subfolder_of(path: &Path, folder: &Path) -> PathBuf {
    path.parent()
        .and_then(|parent| parent.strip_prefix(folder).ok())
        .filter(|relative| !relative.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(ROOT_SUBFOLDER))
}

/// Путь, с которым связана ошибка обхода.
fn error_path(error: &ignore::Error) -> Option<&Path> {
    match error {
        ignore::Error::WithPath { path, .. } => Some(path),
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            error_path(err)
        }
        _ => None,
    }
}

/// Просканировать папку и собрать индекс библиотеки.
///
/// Сканирование устойчиво к проблемам: файл без прав и битый файл
/// пропускаются с записью в `skipped`, а не роняют разбор.
pub fn scan_folder(folder: &Path, library: &mut Library) -> Result<(), String> {
    scan_folder_with(folder, library, None)
}

/// Просканировать папку, переиспользуя известные метаданные.
///
/// `cache` — треки, прочитанные ранее: если файл не менялся (то же время
/// изменения и тот же размер), его метаданные не читаются заново. Без этого
/// пересканирование библиотеки в несколько сотен треков читает теги всех
/// файлов заново и нагружает процессор.
pub fn scan_folder_with(
    folder: &Path,
    library: &mut Library,
    cache: Option<&HashMap<PathBuf, Track>>,
) -> Result<(), String> {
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
                let path = error_path(&error)
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| folder.to_path_buf());
                library.skipped.push((path, error.to_string()));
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
        // Файл не менялся — метаданные известны из прошлого раза.
        if let Some(track) = cached_track(path, cache) {
            let mut track = track;
            track.folder = folder.to_path_buf();
            track.subfolder = subfolder_of(path, folder);
            library.tracks.push(track);
            continue;
        }
        match read_track(path) {
            Ok(mut track) => {
                track.folder = folder.to_path_buf();
                track.subfolder = subfolder_of(path, folder);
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
    if let Ok(meta) = std::fs::metadata(path) {
        track.size = meta.len();
        track.modified = meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|since| since.as_secs());
    }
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

/// Путь файла индекса библиотеки в XDG-каталоге данных.
pub fn data_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            let home = std::env::var_os("HOME").map(PathBuf::from)?;
            Some(home.join(".local").join("share"))
        })?;
    Some(base.join("satoria").join("library.json"))
}

/// Сохранить индекс библиотеки.
///
/// Байты встроенных обложек не пишутся: они читаются из файла трека, когда
/// обложка показывается, и заново при пересканировании.
pub fn save(library: &Library, path: &Path) -> Result<(), String> {
    let value = json!({
        "folders": library
            .folders
            .iter()
            .map(|folder| folder.to_string_lossy())
            .collect::<Vec<_>>(),
        "tracks": library
            .tracks
            .iter()
            .map(|track| json!({
                "path": track.path.to_string_lossy(),
                "folder": track.folder.to_string_lossy(),
                "subfolder": track.subfolder.to_string_lossy(),
                "title": track.title,
                "artist": track.artist,
                "album": track.album,
                "track_number": track.track_number,
                "duration_seconds": track.duration.as_secs_f64(),
                "artwork": track.artwork.map(CoverKind::name),
                "artwork_path": track.artwork_path.as_ref().map(|path| path.to_string_lossy()),
                "modified": track.modified,
                "size": track.size,
            }))
            .collect::<Vec<_>>(),
    });
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("каталог индекса не создан: {error}"))?;
    }
    // Сначала временный файл, потом переименование: оборванная запись не
    // оставит половину индекса на месте целого.
    let temporary = path.with_extension("json.tmp");
    std::fs::write(
        &temporary,
        serde_json::to_string(&value).map_err(|error| format!("индекс не собран: {error}"))?,
    )
    .map_err(|error| format!("индекс не сохранён: {error}"))?;
    std::fs::rename(&temporary, path).map_err(|error| format!("индекс не сохранён: {error}"))
}

/// Загрузить индекс библиотеки; отсутствие или порча файла — пустая библиотека.
pub fn load(path: &Path) -> Library {
    let mut library = Library::new();
    let Ok(text) = std::fs::read_to_string(path) else {
        return library;
    };
    let Ok(raw) = serde_json::from_str::<Value>(&text) else {
        return library;
    };
    if let Some(folders) = raw.get("folders").and_then(Value::as_array) {
        for folder in folders.iter().filter_map(Value::as_str) {
            library.folders.push(PathBuf::from(folder));
        }
    }
    if let Some(tracks) = raw.get("tracks").and_then(Value::as_array) {
        for item in tracks {
            let Some(path) = item.get("path").and_then(Value::as_str) else {
                continue;
            };
            let mut track = Track::from_path(Path::new(path));
            if let Some(folder) = item.get("folder").and_then(Value::as_str) {
                track.folder = PathBuf::from(folder);
            }
            if let Some(subfolder) = item.get("subfolder").and_then(Value::as_str) {
                track.subfolder = PathBuf::from(subfolder);
            }
            for (field, slot) in [
                ("title", &mut track.title),
                ("artist", &mut track.artist),
                ("album", &mut track.album),
            ] {
                if let Some(value) = item.get(field).and_then(Value::as_str) {
                    *slot = value.to_string();
                }
            }
            track.track_number = item.get("track_number").and_then(Value::as_u64);
            track.duration = Duration::from_secs_f64(
                item.get("duration_seconds")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0),
            );
            track.artwork = item
                .get("artwork")
                .and_then(Value::as_str)
                .and_then(CoverKind::from_name);
            track.artwork_path = item
                .get("artwork_path")
                .and_then(Value::as_str)
                .map(PathBuf::from);
            track.modified = item.get("modified").and_then(Value::as_u64);
            track.size = item.get("size").and_then(Value::as_u64).unwrap_or(0);
            // Папка трека всегда есть в списке папок: иначе трек не попадёт
            // в дерево.
            if !library.folders.contains(&track.folder) {
                library.folders.push(track.folder.clone());
            }
            library.tracks.push(track);
        }
    }
    library.rebuild();
    library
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

    /// Ключ альбома без папки — для треков, добавленных напрямую.
    fn key(name: &str) -> AlbumKey {
        AlbumKey {
            folder: PathBuf::new(),
            subfolder: PathBuf::from(ROOT_SUBFOLDER),
            name: name.to_string(),
        }
    }

    /// Временное дерево папок с треками-фикстурами.
    struct TempTree(PathBuf);

    impl TempTree {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("satoria-library-{name}"));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("временная папка должна создаваться");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        /// Положить трек-фикстуру по относительному пути.
        fn track(&self, relative: &str) -> PathBuf {
            let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.wav");
            let path = self.0.join(relative);
            std::fs::create_dir_all(path.parent().expect("у трека есть папка"))
                .expect("папка трека должна создаваться");
            std::fs::copy(fixture, &path).expect("фикстура должна копироваться");
            path
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Дерево в виде «подпапка → названия альбомов».
    fn shape(tree: &[FolderNode]) -> Vec<(String, Vec<String>)> {
        tree[0]
            .subfolders
            .iter()
            .map(|subfolder| {
                (
                    subfolder.path.to_string_lossy().to_string(),
                    subfolder
                        .albums
                        .iter()
                        .map(|album| album.name.clone())
                        .collect(),
                )
            })
            .collect()
    }

    #[test]
    fn tracks_are_grouped_into_albums() {
        let mut library = Library::new();
        library.add(track("Second", "Band", "Album", 2));
        library.add(track("First", "Band", "Album", 1));
        let album = &library.albums[&key("Album")];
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

    #[test]
    fn same_named_albums_stay_in_their_folders() {
        let tree = TempTree::new("same-named");
        tree.track("A/Rock/01.wav");
        tree.track("B/Rock/01.wav");
        let mut library = Library::new();
        library.add_folder(&tree.path().join("A")).expect("папка A");
        library.add_folder(&tree.path().join("B")).expect("папка B");
        let albums: Vec<(PathBuf, PathBuf, String)> = library
            .albums
            .keys()
            .map(|key| (key.folder.clone(), key.subfolder.clone(), key.name.clone()))
            .collect();
        assert_eq!(
            albums,
            vec![
                (
                    tree.path().join("A"),
                    PathBuf::from("Rock"),
                    "Rock".to_string()
                ),
                (
                    tree.path().join("B"),
                    PathBuf::from("Rock"),
                    "Rock".to_string()
                ),
            ]
        );
    }

    #[test]
    fn subfolders_are_listed_with_their_albums() {
        let tree = TempTree::new("subfolders");
        tree.track("A/Rock/01.wav");
        tree.track("A/Jazz/02.wav");
        let mut library = Library::new();
        library.add_folder(&tree.path().join("A")).expect("папка A");
        let nodes = library.tree.clone();
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].tracks, 2);
        assert_eq!(
            shape(&nodes),
            vec![
                ("Jazz".to_string(), vec!["Jazz".to_string()]),
                ("Rock".to_string(), vec!["Rock".to_string()]),
            ]
        );
    }

    #[test]
    fn tracks_in_folder_root_form_their_own_group() {
        let tree = TempTree::new("root-group");
        tree.track("A/root.wav");
        tree.track("A/Rock/01.wav");
        let mut library = Library::new();
        library.add_folder(&tree.path().join("A")).expect("папка A");
        let nodes = library.tree.clone();
        let root = &nodes[0].subfolders[0];
        assert_eq!(root.path, PathBuf::from(ROOT_SUBFOLDER));
        assert_eq!(root.albums.len(), 1);
        let album = &library.albums[&root.albums[0]];
        assert_eq!(album.tracks.len(), 1);
        assert_eq!(album.tracks[0].title, "root");
    }

    #[test]
    fn subfolder_tracks_are_scanned_and_hidden_folders_are_skipped() {
        let tree = TempTree::new("hidden");
        tree.track("A/visible/01.wav");
        tree.track("A/.hidden/01.wav");
        tree.track("A/root.wav");
        let mut library = Library::new();
        let added = library.add_folder(&tree.path().join("A")).expect("папка A");
        assert_eq!(added, 2);
        assert_eq!(
            shape(&library.tree),
            vec![
                (".".to_string(), vec!["A".to_string()]),
                ("visible".to_string(), vec!["visible".to_string()]),
            ]
        );
    }

    #[test]
    fn nested_added_folder_does_not_duplicate_tracks() {
        let tree = TempTree::new("nested");
        tree.track("A/Rock/01.wav");
        tree.track("A/root.wav");
        let mut library = Library::new();
        library.add_folder(&tree.path().join("A")).expect("папка A");
        let added = library
            .add_folder(&tree.path().join("A/Rock"))
            .expect("вложенная папка");
        assert_eq!(added, 0);
        assert_eq!(library.len(), 2);
        assert_eq!(library.folders, vec![tree.path().join("A")]);
    }

    #[test]
    fn folder_list_counts_its_tracks() {
        let tree = TempTree::new("counts");
        tree.track("A/01.wav");
        tree.track("A/02.wav");
        tree.track("B/01.wav");
        let mut library = Library::new();
        library.add_folder(&tree.path().join("A")).expect("папка A");
        library.add_folder(&tree.path().join("B")).expect("папка B");
        assert_eq!(
            library.folders,
            vec![tree.path().join("A"), tree.path().join("B")]
        );
        assert_eq!(library.folder_track_count(&tree.path().join("A")), 2);
        assert_eq!(library.folder_track_count(&tree.path().join("B")), 1);
    }

    #[test]
    fn rescan_replaces_folder_contents() {
        let tree = TempTree::new("rescan");
        let first = tree.track("A/01.wav");
        let mut library = Library::new();
        library.add_folder(&tree.path().join("A")).expect("папка A");
        std::fs::remove_file(&first).expect("файл должен удаляться");
        let second = tree.track("A/02.wav");
        let count = library
            .rescan_folder(&tree.path().join("A"))
            .expect("пересканирование");
        assert_eq!(count, 1);
        let paths: Vec<PathBuf> = library
            .tracks
            .iter()
            .map(|track| track.path.clone())
            .collect();
        assert_eq!(paths, vec![second]);
    }

    #[test]
    fn removed_folder_leaves_no_tracks() {
        let tree = TempTree::new("remove");
        let first = tree.track("A/01.wav");
        tree.track("B/01.wav");
        let mut library = Library::new();
        library.add_folder(&tree.path().join("A")).expect("папка A");
        library.add_folder(&tree.path().join("B")).expect("папка B");
        let removed = library.remove_folder(&tree.path().join("A"));
        assert_eq!(removed, vec![first.to_string_lossy().to_string()]);
        assert_eq!(library.folders, vec![tree.path().join("B")]);
        assert!(library
            .tracks
            .iter()
            .all(|track| track.folder == tree.path().join("B")));
        assert!(first.is_file(), "файл на диске должен остаться");
    }

    #[test]
    fn removed_folder_tracks_leave_playlists_and_queue() {
        let tree = TempTree::new("remove-playlists");
        let first = tree.track("A/01.wav");
        let second = tree.track("B/01.wav");
        let mut library = Library::new();
        library.add_folder(&tree.path().join("A")).expect("папка A");
        library.add_folder(&tree.path().join("B")).expect("папка B");
        let mut playlists = crate::playlist::Playlists::new();
        playlists.create("Микс");
        playlists.add_track(0, &first.to_string_lossy());
        playlists.add_track(0, &second.to_string_lossy());
        let mut queue = crate::queue::Queue::new();
        queue.set_tracks(vec![
            first.to_string_lossy().to_string(),
            second.to_string_lossy().to_string(),
        ]);
        let removed = library.remove_folder(&tree.path().join("A"));
        playlists.retain_tracks(&removed);
        queue.retain_tracks(&removed);
        assert_eq!(
            playlists.items[0].tracks,
            vec![second.to_string_lossy().to_string()]
        );
        assert_eq!(queue.items(), &[second.to_string_lossy().to_string()]);
    }

    #[test]
    fn library_survives_save_and_load() {
        let tree = TempTree::new("save-load");
        tree.track("A/Rock/01.wav");
        tree.track("B/root.wav");
        let mut library = Library::new();
        library.add_folder(&tree.path().join("A")).expect("папка A");
        library.add_folder(&tree.path().join("B")).expect("папка B");
        let path = tree.path().join("index/library.json");
        save(&library, &path).expect("индекс должен сохраняться");
        let loaded = load(&path);
        assert_eq!(loaded.folders, library.folders);
        let summary = |library: &Library| -> Vec<(PathBuf, PathBuf, PathBuf, String, String)> {
            library
                .tracks
                .iter()
                .map(|track| {
                    (
                        track.path.clone(),
                        track.folder.clone(),
                        track.subfolder.clone(),
                        track.title.clone(),
                        track.album.clone(),
                    )
                })
                .collect()
        };
        assert_eq!(summary(&loaded), summary(&library));
        assert_eq!(
            loaded.albums.keys().collect::<Vec<_>>(),
            library.albums.keys().collect::<Vec<_>>()
        );
        assert_eq!(shape(&loaded.tree), shape(&library.tree));
        // Длительность и источник обложки тоже переживают сохранение.
        assert_eq!(
            loaded.tracks[0].duration.as_millis(),
            library.tracks[0].duration.as_millis()
        );
        assert_eq!(loaded.tracks[0].artwork, library.tracks[0].artwork);
    }

    #[test]
    fn search_reports_the_folder() {
        let mut library = Library::new();
        for folder in ["/music/A", "/music/B"] {
            let mut track = Track::from_path(Path::new("/music/song.mp3"));
            track.title = "Chu".to_string();
            track.folder = PathBuf::from(folder);
            track.subfolder = PathBuf::from("Rock");
            library.add(track);
        }
        let found = library.search("chu");
        let folders: Vec<PathBuf> = found.iter().map(|track| track.folder.clone()).collect();
        assert_eq!(
            folders,
            vec![PathBuf::from("/music/A"), PathBuf::from("/music/B")]
        );
    }

    #[test]
    fn broken_file_does_not_stop_folder_scan() {
        let tree = TempTree::new("broken");
        tree.track("A/01.wav");
        std::fs::write(tree.path().join("A/broken.mp3"), b"\x00\x01\x02\x03")
            .expect("битый файл должен создаваться");
        let mut library = Library::new();
        let added = library.add_folder(&tree.path().join("A")).expect("папка A");
        assert_eq!(added, 1);
        assert_eq!(library.skipped.len(), 1);
        assert!(library.skipped[0].0.ends_with("broken.mp3"));
    }
}
