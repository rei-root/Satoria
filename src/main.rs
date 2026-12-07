//! Satoria — музыкальный плеер в аниме-футуристичной HUD-эстетике.
//!
//! Точка входа: разбор аргументов, режимы без графики и запуск окна.

mod app;
mod audio;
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
        cli::Command::Scan { path } => scan(&path),
        cli::Command::Run { file } => run(file),
    }
}

/// Индекс библиотеки по папке в JSON.
fn scan(path: &Path) -> ExitCode {
    let mut library = library::Library::new();
    if let Err(error) = library::scan_folder(path, &mut library) {
        eprintln!("satoria: {error}");
        return ExitCode::from(2);
    }
    let tracks: Vec<Value> = library
        .tracks
        .iter()
        .map(|track| {
            json!({
                "path": track.path.to_string_lossy(),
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
        "folder": path.to_string_lossy(),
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
    let accent = theme::accent_from_pixels(&pixels, background);
    let text = theme::SOFT_WHITE;
    let value = json!({
        "path": path.to_string_lossy(),
        "size": [width, height],
        "accent": [accent.r(), accent.g(), accent.b()],
        "accent_contrast_with_background": theme::contrast_ratio(accent, background),
        "text_contrast_with_background": theme::contrast_ratio(text, background),
        "text_on_accent": theme::text_on(accent) == egui::Color32::WHITE,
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
