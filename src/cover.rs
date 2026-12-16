//! Разрешение обложки: встроенная в файл → файл рядом с альбомом → плейсхолдер.
//!
//! Требование R6: обложка не деформируется, при отсутствии показывается
//! нейтральный плейсхолдер, а не пустота.

use std::path::{Path, PathBuf};

/// Откуда взята обложка.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoverKind {
    /// Встроена в метаданные файла.
    Embedded,
    /// Найдена рядом с альбомом (cover.jpg и подобные).
    Sidecar,
    /// Обложки нет — показывается плейсхолдер.
    Placeholder,
}

impl CoverKind {
    /// Подпись источника обложки.
    pub fn label(self) -> &'static str {
        match self {
            CoverKind::Embedded => "в файле",
            CoverKind::Sidecar => "рядом с альбомом",
            CoverKind::Placeholder => "плейсхолдер",
        }
    }

    /// Имя источника обложки для сохранения в индексе библиотеки.
    pub fn name(self) -> &'static str {
        match self {
            CoverKind::Embedded => "embedded",
            CoverKind::Sidecar => "sidecar",
            CoverKind::Placeholder => "placeholder",
        }
    }

    /// Источник обложки по имени из индекса.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "embedded" => Some(CoverKind::Embedded),
            "sidecar" => Some(CoverKind::Sidecar),
            "placeholder" => Some(CoverKind::Placeholder),
            _ => None,
        }
    }
}

/// Результат поиска обложки.
#[derive(Clone, Debug, PartialEq)]
pub struct CoverResolution {
    /// Откуда взята обложка.
    pub kind: CoverKind,
    /// Байты изображения (для встроенной и найденной рядом).
    pub bytes: Option<Vec<u8>>,
    /// Путь к файлу обложки, если она лежит рядом.
    pub path: Option<PathBuf>,
}

/// Имена файлов обложки, которые ищутся рядом с альбомом.
pub const SIDECAR_NAMES: [&str; 6] = [
    "cover.jpg",
    "cover.jpeg",
    "cover.png",
    "folder.jpg",
    "folder.png",
    "front.jpg",
];

/// Найти файл обложки рядом с альбомом. Поиск регистронезависимый.
pub fn find_sidecar(album_dir: &Path) -> Option<PathBuf> {
    if !album_dir.is_dir() {
        return None;
    }
    let entries = std::fs::read_dir(album_dir).ok()?;
    let mut candidates: Vec<PathBuf> = entries.filter_map(|entry| entry.ok()).map(|e| e.path()).collect();
    candidates.sort();
    for candidate in candidates {
        let name = candidate
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if SIDECAR_NAMES.contains(&name.as_str()) {
            return Some(candidate);
        }
    }
    None
}

/// Разрешить обложку: встроенная важнее файла рядом, плейсхолдер — всегда.
pub fn resolve(embedded: Option<Vec<u8>>, album_dir: Option<&Path>) -> CoverResolution {
    if let Some(bytes) = embedded {
        if !bytes.is_empty() {
            return CoverResolution {
                kind: CoverKind::Embedded,
                bytes: Some(bytes),
                path: None,
            };
        }
    }
    if let Some(dir) = album_dir {
        if let Some(path) = find_sidecar(dir) {
            if let Ok(bytes) = std::fs::read(&path) {
                if !bytes.is_empty() {
                    return CoverResolution {
                        kind: CoverKind::Sidecar,
                        bytes: Some(bytes),
                        path: Some(path),
                    };
                }
            }
        }
    }
    CoverResolution {
        kind: CoverKind::Placeholder,
        bytes: None,
        path: None,
    }
}

/// Декодировать изображение обложки в RGBA.
pub fn decode_rgba(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    let image = image::load_from_memory(bytes).map_err(|e| format!("обложка не декодируется: {e}"))?;
    let rgba = image.to_rgba8();
    let (width, height) = (rgba.width(), rgba.height());
    Ok((rgba.into_raw(), width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_cover_wins() {
        let resolution = resolve(Some(vec![1, 2, 3]), None);
        assert_eq!(resolution.kind, CoverKind::Embedded);
        assert_eq!(resolution.bytes, Some(vec![1, 2, 3]));
    }

    #[test]
    fn without_cover_comes_placeholder() {
        let resolution = resolve(None, None);
        assert_eq!(resolution.kind, CoverKind::Placeholder);
        assert!(resolution.bytes.is_none());
    }

    #[test]
    fn empty_embedded_bytes_are_not_a_cover() {
        let resolution = resolve(Some(Vec::new()), None);
        assert_eq!(resolution.kind, CoverKind::Placeholder);
    }

    #[test]
    fn sidecar_is_found_case_insensitively() {
        let dir = std::env::temp_dir().join("satoria-cover-test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("Cover.JPG");
        std::fs::write(&path, b"bytes").unwrap();
        let found = find_sidecar(&dir).expect("обложка должна быть найдена");
        assert_eq!(found, path);
        let resolution = resolve(None, Some(&dir));
        assert_eq!(resolution.kind, CoverKind::Sidecar);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_directory_yields_no_sidecar() {
        assert!(find_sidecar(Path::new("/nonexistent-directory-for-satoria")).is_none());
    }

    #[test]
    fn jpeg_cover_is_decoded() {
        // Встроенные обложки в mp3 и m4a — это JPEG: без поддержки JPEG
        // картинка не декодируется вовсе.
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/cover.jpg");
        let bytes = std::fs::read(&fixture).expect("фикстура должна читаться");
        let (rgba, width, height) = decode_rgba(&bytes).expect("JPEG должен декодироваться");
        assert!(width > 0 && height > 0);
        assert_eq!(rgba.len(), (width as usize) * (height as usize) * 4);
    }
}
