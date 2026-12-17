//! Satoria — музыкальный плеер в аниме-футуристичной HUD-эстетике.
//!
//! Точка входа: разбор аргументов, режимы без графики и запуск окна.

mod app;
mod audio;
mod backdrop;
mod cli;
mod cover;
mod icons;
mod layout;
mod library;
mod motion;
mod particles;
mod playlist;
mod queue;
mod render;
mod settings;
mod source;
mod state;
mod subsonic;
mod theme;
mod viz;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{json, Value};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = match cli::parse(&args) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("satoria: {error}");
            eprint!("{}", cli::HELP);
            return ExitCode::from(2);
        }
    };
    match command {
        cli::Command::Version => {
            println!("satoria {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        cli::Command::Help => {
            print!("{}", cli::HELP);
            ExitCode::SUCCESS
        }
        cli::Command::Info { path } => info(&path),
        cli::Command::Palette { path } => palette(&path),
        cli::Command::Scan { paths } => scan(&paths),
        cli::Command::Play { path, seconds } => play(&path, seconds),
        cli::Command::Subsonic {
            url,
            user,
            password,
            action,
            query,
            name,
            add,
            id,
            set,
        } => subsonic(
            &url,
            &user,
            &password,
            &action,
            query.as_deref(),
            name.as_deref(),
            add.as_deref(),
            id.as_deref(),
            set.as_deref(),
        ),
        cli::Command::Run { file } => run(file),
        cli::Command::Connect {
            url,
            user,
            password,
        } => connect(&url, &user, &password),
    }
}

/// Подключить сервер: адрес и логин — в настройки, пароль — в связку ключей.
///
/// Требования R11 и R14: пароль не попадает в файл настроек. Если связка
/// ключей недоступна, пароль не сохраняется вовсе — его спросят при
/// следующем запуске, а не останется лежать рядом с логином.
fn connect(url: &str, user: &str, password: &str) -> ExitCode {
    let mut settings = settings::Settings::load();
    // Смена сервера или логина: старый пароль в связке ключей больше не нужен.
    if settings.server_address != url || settings.server_user != user {
        subsonic::forget_password();
    }
    settings.server_address = url.to_string();
    settings.server_user = user.to_string();
    if let Err(error) = settings.save() {
        eprintln!("satoria: {error}");
        return ExitCode::from(2);
    }
    let stored = match subsonic::store_password(password) {
        Ok(()) => true,
        Err(error) => {
            eprintln!("satoria: {error}");
            false
        }
    };
    let value = json!({
        "address": url,
        "user": user,
        "password_stored": stored,
    });
    println!("{}", serde_json::to_string_pretty(&value).unwrap_or_default());
    ExitCode::SUCCESS
}

/// Обратиться к серверу Subsonic и напечатать ответ в JSON.
fn subsonic(
    url: &str,
    user: &str,
    password: &str,
    action: &str,
    query: Option<&str>,
    name: Option<&str>,
    add: Option<&str>,
    id: Option<&str>,
    set: Option<&str>,
) -> ExitCode {
    match subsonic::run(url, user, password, action, query, name, add, id, set) {
        Ok(value) => {
            println!("{}", serde_json::to_string_pretty(&value).unwrap_or_default());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("satoria: {error}");
            ExitCode::from(2)
        }
    }
}

/// Индекс библиотеки по папкам в JSON.
fn scan(paths: &[PathBuf]) -> ExitCode {
    let mut library = library::Library::new();
    for path in paths {
        if let Err(error) = library.add_folder(path) {
            eprintln!("satoria: {error}");
            return ExitCode::from(2);
        }
    }
    let folders: Vec<Value> = library
        .tree
        .iter()
        .map(|folder| {
            json!({
                "path": folder.path.to_string_lossy(),
                "tracks": folder.tracks,
                "subfolders": folder.subfolders.iter().map(|subfolder| json!({
                    "path": subfolder.path.to_string_lossy(),
                    "albums": subfolder.albums.iter().map(|key| {
                        let titles: Vec<String> = library
                            .albums
                            .get(key)
                            .map(|album| {
                                album
                                    .tracks
                                    .iter()
                                    .map(|track| track.title.clone())
                                    .collect()
                            })
                            .unwrap_or_default();
                        json!({
                            "name": key.name,
                            "tracks": titles,
                        })
                    }).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let tracks: Vec<Value> = library
        .tracks
        .iter()
        .map(|track| {
            json!({
                "path": track.path.to_string_lossy(),
                "folder": track.folder.to_string_lossy(),
                "subfolder": track.subfolder.to_string_lossy(),
                "title": track.title,
                "artist": track.artist,
                "album": track.album,
                "track_number": track.track_number,
                "duration_seconds": track.duration.as_secs_f64(),
                "artwork": track.artwork.map(|kind| kind.label()),
            })
        })
        .collect();
    let albums: Vec<Value> = library
        .albums
        .values()
        .map(|album| {
            json!({
                "name": album.name,
                "artist": album.artist,
                "tracks": album.tracks.len(),
                "folder": album.folder.to_string_lossy(),
                "subfolder": album.subfolder.to_string_lossy(),
            })
        })
        .collect();
    let artists: Vec<String> = library.artists.keys().cloned().collect();
    let skipped: Vec<Value> = library
        .skipped
        .iter()
        .map(|(path, reason)| json!({ "path": path.to_string_lossy(), "reason": reason }))
        .collect();
    let value = json!({
        "folders": folders,
        "tracks": tracks,
        "albums": albums,
        "artists": artists,
        "skipped": skipped,
    });
    println!("{}", serde_json::to_string_pretty(&value).unwrap_or_default());
    ExitCode::SUCCESS
}

/// Метаданные трека в JSON.
fn info(path: &Path) -> ExitCode {
    match audio::probe(path) {
        Ok(info) => {
            let artwork = info
                .artwork
                .as_ref()
                .map(|_| cover::CoverKind::Embedded)
                .unwrap_or(cover::CoverKind::Placeholder);
            let value = json!({
                "path": path.to_string_lossy(),
                "title": info.title,
                "artist": info.artist,
                "album": info.album,
                "track_number": info.track_number,
                "duration_seconds": info.duration.as_secs_f64(),
                "sample_rate": info.sample_rate,
                "channels": info.channels,
                "artwork": artwork.label(),
            });
            println!("{}", serde_json::to_string_pretty(&value).unwrap_or_default());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("satoria: {error}");
            ExitCode::from(2)
        }
    }
}

/// Акцент и контрасты по обложке в JSON.
fn palette(path: &Path) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("satoria: обложка не читается: {error}");
            return ExitCode::from(2);
        }
    };
    let (rgba, width, height) = match cover::decode_rgba(&bytes) {
        Ok(decoded) => decoded,
        Err(error) => {
            eprintln!("satoria: {error}");
            return ExitCode::from(2);
        }
    };
    let pixels: Vec<(u8, u8, u8)> = rgba
        .chunks_exact(4)
        .step_by(17)
        .map(|chunk| (chunk[0], chunk[1], chunk[2]))
        .collect();
    let background = theme::VOID_BLACK;
    let (accent, secondary) = theme::accent_pair_from_pixels(&pixels, background);
    let text = theme::SOFT_WHITE;
    let value = json!({
        "path": path.to_string_lossy(),
        "size": [width, height],
        "accent": [accent.r(), accent.g(), accent.b()],
        "accent_secondary": [secondary.r(), secondary.g(), secondary.b()],
        "accent_contrast_with_background": theme::contrast_ratio(accent, background),
        "accent_secondary_contrast_with_background": theme::contrast_ratio(secondary, background),
        "text_contrast_with_background": theme::contrast_ratio(text, background),
        "text_on_accent": theme::text_on(accent) == egui::Color32::WHITE,
    });
    println!("{}", serde_json::to_string_pretty(&value).unwrap_or_default());
    ExitCode::SUCCESS
}

/// Проиграть файл без окна и отчитаться, как шло воспроизведение.
///
/// Режим нужен, чтобы измерить звук без дисплея: видно, шла ли позиция,
/// хватало ли устройству данных и какое устройство играет.
fn play(path: &Path, seconds: u32) -> ExitCode {
    let mut engine = audio::AudioEngine::new();
    if let Err(error) = engine.open(path) {
        eprintln!("satoria: {error}");
        return ExitCode::from(2);
    }
    let started = std::time::Instant::now();
    while started.elapsed().as_secs_f32() < seconds as f32 {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let elapsed = started.elapsed().as_secs_f32();
    let position = engine.position().as_secs_f64();
    let underruns: Vec<Value> = engine
        .underrun_report()
        .iter()
        .map(|record| {
            json!({
                "position_seconds": record.position_seconds,
                "frames": record.frames,
                "queued": record.queued,
            })
        })
        .collect();
    // Темп и энергия: без них нельзя понять, реагирует ли фон на трек
    // (владелец: «иначе причина "не подстраивается" останется гаданием»).
    let analysis = engine.analysis();
    let value = json!({
        "path": path.to_string_lossy(),
        "state": engine.state().label(),
        "device": engine.device_name(),
        "position_seconds": position,
        "elapsed_seconds": elapsed,
        "underruns": engine.underruns(),
        "underrun_report": underruns,
        "device_rate": engine.device_rate(),
        "file_rate": engine.file_rate(),
        "device_samples": engine.output_samples(),
        "volume": engine.volume(),
        "speed": engine.speed(),
        "tempo_bpm": analysis.tempo_bpm,
        "energy": analysis.energy,
    });
    println!("{}", serde_json::to_string_pretty(&value).unwrap_or_default());
    ExitCode::SUCCESS
}

/// Запуск окна плеера.
fn run(file: Option<PathBuf>) -> ExitCode {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 760.0])
            .with_min_inner_size([
                layout::MIN_WINDOW_WIDTH,
                layout::MIN_WINDOW_HEIGHT,
            ])
            .with_title("Satoria"),
        // Сглаживание геометрии: HUD-контуры, кольцо и ползунки рисуются
        // тонкими линиями, и без MSAA они выглядят «лесенкой».
        multisampling: 4,
        ..Default::default()
    };
    let start = file.clone();
    let result = eframe::run_native(
        "Satoria",
        options,
        Box::new(move |cc| {
            let mut application = app::SatoriaApp::new(cc);
            if let Some(path) = &start {
                if path.is_dir() {
                    // Аргумент-папка: сразу сканируем её в библиотеку.
                    application.add_folder(path);
                } else {
                    application.open_path(&cc.egui_ctx, path);
                }
            }
            Ok(Box::new(application))
        }),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("satoria: окно не открылось: {error}");
            ExitCode::from(1)
        }
    }
}
