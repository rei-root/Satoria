//! Настройки и состояние плеера: сохранение в XDG-каталогах.
//!
//! Требование задачи 004 (R5): последний трек и позиция, громкость, тема,
//! режим визуализации и размер окна переживают перезапуск.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};

/// Откуда берётся акцент оформления.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccentSource {
    /// Из обложки текущего трека — по умолчанию.
    Cover,
    /// Из фиксированной темы.
    Theme,
    /// Готовый акцентный цвет из палитры.
    Preset,
    /// Цвет, выбранный вручную.
    Manual,
}

impl AccentSource {
    /// Все варианты в порядке показа в настройках.
    pub const ALL: [AccentSource; 4] = [
        AccentSource::Cover,
        AccentSource::Theme,
        AccentSource::Preset,
        AccentSource::Manual,
    ];

    /// Подпись варианта в интерфейсе.
    pub fn label(self) -> &'static str {
        match self {
            AccentSource::Cover => "с обложки",
            AccentSource::Theme => "стандартная тема",
            AccentSource::Preset => "готовый цвет",
            AccentSource::Manual => "свой цвет",
        }
    }

    /// Имя для сохранения настроек.
    pub fn name(self) -> &'static str {
        match self {
            AccentSource::Cover => "Cover",
            AccentSource::Theme => "Theme",
            AccentSource::Preset => "Preset",
            AccentSource::Manual => "Manual",
        }
    }

    /// Источник по имени (из сохранённых настроек).
    pub fn from_name(name: &str) -> Option<Self> {
        AccentSource::ALL
            .into_iter()
            .find(|source| source.name().eq_ignore_ascii_case(name))
    }
}

/// Сохраняемые настройки и состояние.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Имя последнего трека.
    pub last_track: String,
    /// Позиция последнего трека, секунды.
    pub last_position: f64,
    /// Громкость 0..1.
    pub volume: f32,
    /// Скорость воспроизведения.
    pub speed: f32,
    /// Название темы.
    pub theme: String,
    /// Откуда берётся акцент: с обложки, из темы, готовый цвет или свой.
    pub accent_source: String,
    /// Номер готового акцентного цвета в палитры.
    pub accent_preset: usize,
    /// Акцентный цвет, выбранный вручную: RGB.
    pub accent_color: [u8; 3],
    /// Оттенок выбранного вручную цвета, градусы.
    pub accent_hue: f32,
    /// Светлота выбранного вручную цвета, 0..1.
    pub accent_light: f32,
    /// Режим визуализации.
    pub viz_mode: String,
    /// Уменьшить анимацию.
    pub reduce_motion: bool,
    /// Зависимость визуала от темпа трека.
    pub tempo_reactive: bool,
    /// Панель библиотеки свёрнута.
    pub library_collapsed: bool,
    /// Как показаны альбомы в панели: деревом по папкам или общим списком.
    pub albums_mode: String,
    /// Откуда плеер берёт музыку: Local или Server.
    pub music_mode: String,
    /// Ширина окна.
    pub window_width: f32,
    /// Высота окна.
    pub window_height: f32,
    /// Положение окна по X.
    pub window_x: Option<f32>,
    /// Положение окна по Y.
    pub window_y: Option<f32>,
    /// Адрес сервера Subsonic.
    pub server_address: String,
    /// Логин сервера Subsonic.
    pub server_user: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            last_track: String::new(),
            last_position: 0.0,
            volume: 0.8,
            speed: 1.0,
            theme: "Neon".to_string(),
            accent_source: AccentSource::Cover.name().to_string(),
            accent_preset: 0,
            accent_color: [0xF0, 0x4B, 0xD8],
            accent_hue: 315.0,
            accent_light: 0.62,
            viz_mode: "Waveform".to_string(),
            reduce_motion: false,
            tempo_reactive: true,
            library_collapsed: false,
            albums_mode: "ByFolders".to_string(),
            music_mode: "Local".to_string(),
            window_width: 1280.0,
            window_height: 760.0,
            window_x: None,
            window_y: None,
            server_address: String::new(),
            server_user: String::new(),
        }
    }
}

impl Settings {
    /// Путь файла настроек.
    pub fn config_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                let home = std::env::var_os("HOME").map(PathBuf::from)?;
                Some(home.join(".config"))
            })?;
        Some(base.join("satoria").join("settings.json"))
    }

    /// Загрузить настройки; отсутствие или порча файла — значения по умолчанию.
    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_json(&text),
            Err(_) => Self::default(),
        }
    }

    /// Сохранить настройки.
    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path().ok_or_else(|| "нет каталога конфигурации".to_string())?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("каталог конфигурации не создан: {error}"))?;
        }
        std::fs::write(&path, self.to_json())
            .map_err(|error| format!("настройки не сохранены: {error}"))
    }

    /// Представить в JSON.
    pub fn to_json(&self) -> String {
        json!({
            "last_track": self.last_track,
            "last_position": self.last_position,
            "volume": self.volume,
            "speed": self.speed,
            "theme": self.theme,
            "accent_source": self.accent_source,
            "accent_preset": self.accent_preset,
            "accent_color": self.accent_color,
            "accent_hue": self.accent_hue,
            "accent_light": self.accent_light,
            "viz_mode": self.viz_mode,
            "reduce_motion": self.reduce_motion,
            "tempo_reactive": self.tempo_reactive,
            "library_collapsed": self.library_collapsed,
            "albums_mode": self.albums_mode,
            "music_mode": self.music_mode,
            "server_address": self.server_address,
            "server_user": self.server_user,
            "window": {
                "width": self.window_width,
                "height": self.window_height,
                "x": self.window_x,
                "y": self.window_y,
            },
        })
        .to_string()
    }

    /// Разобрать из JSON; неизвестные и битые поля не ломают разбор.
    pub fn from_json(text: &str) -> Self {
        let mut settings = Self::default();
        let Ok(raw) = serde_json::from_str::<Value>(text) else {
            return settings;
        };
        if let Some(value) = raw.get("last_track").and_then(Value::as_str) {
            settings.last_track = value.to_string();
        }
        if let Some(value) = raw.get("last_position").and_then(Value::as_f64) {
            settings.last_position = value;
        }
        if let Some(value) = raw.get("volume").and_then(Value::as_f64) {
            settings.volume = value as f32;
        }
        if let Some(value) = raw.get("speed").and_then(Value::as_f64) {
            settings.speed = value as f32;
        }
        if let Some(value) = raw.get("theme").and_then(Value::as_str) {
            settings.theme = value.to_string();
        }
        if let Some(value) = raw.get("accent_source").and_then(Value::as_str) {
            settings.accent_source = value.to_string();
        }
        if let Some(value) = raw.get("accent_preset").and_then(Value::as_u64) {
            settings.accent_preset = value as usize;
        }
        if let Some(value) = raw.get("accent_hue").and_then(Value::as_f64) {
            settings.accent_hue = value as f32;
        }
        if let Some(value) = raw.get("accent_light").and_then(Value::as_f64) {
            settings.accent_light = value as f32;
        }
        if let Some(value) = raw.get("accent_color").and_then(Value::as_array) {
            if value.len() == 3 {
                let mut color = [0u8; 3];
                for (index, slot) in color.iter_mut().enumerate() {
                    *slot = value[index].as_u64().unwrap_or(0) as u8;
                }
                settings.accent_color = color;
            }
        }
        if let Some(value) = raw.get("viz_mode").and_then(Value::as_str) {
            settings.viz_mode = value.to_string();
        }
        if let Some(value) = raw.get("reduce_motion").and_then(Value::as_bool) {
            settings.reduce_motion = value;
        }
        if let Some(value) = raw.get("tempo_reactive").and_then(Value::as_bool) {
            settings.tempo_reactive = value;
        }
        if let Some(value) = raw.get("library_collapsed").and_then(Value::as_bool) {
            settings.library_collapsed = value;
        }
        if let Some(value) = raw.get("albums_mode").and_then(Value::as_str) {
            settings.albums_mode = value.to_string();
        }
        if let Some(value) = raw.get("music_mode").and_then(Value::as_str) {
            settings.music_mode = value.to_string();
        }
        if let Some(value) = raw.get("server_address").and_then(Value::as_str) {
            settings.server_address = value.to_string();
        }
        if let Some(value) = raw.get("server_user").and_then(Value::as_str) {
            settings.server_user = value.to_string();
        }
        if let Some(window) = raw.get("window") {
            if let Some(value) = window.get("width").and_then(Value::as_f64) {
                settings.window_width = value as f32;
            }
            if let Some(value) = window.get("height").and_then(Value::as_f64) {
                settings.window_height = value as f32;
            }
            settings.window_x = window.get("x").and_then(Value::as_f64).map(|v| v as f32);
            settings.window_y = window.get("y").and_then(Value::as_f64).map(|v| v as f32);
        }
        settings
    }

    /// Позиция последнего трека как длительность.
    pub fn position(&self) -> Duration {
        Duration::from_secs_f64(self.last_position.max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let settings = Settings::default();
        assert_eq!(settings.volume, 0.8);
        assert_eq!(settings.speed, 1.0);
        assert!(settings.last_track.is_empty());
    }

    #[test]
    fn json_round_trip_keeps_settings() {
        let mut settings = Settings::default();
        settings.last_track = "/music/song.flac".to_string();
        settings.last_position = 42.5;
        settings.volume = 0.35;
        settings.theme = "Blue".to_string();
        settings.accent_source = "Theme".to_string();
        settings.viz_mode = "Spectrum".to_string();
        settings.reduce_motion = true;
        settings.tempo_reactive = false;
        settings.library_collapsed = true;
        settings.window_width = 1000.0;
        settings.window_height = 700.0;
        let restored = Settings::from_json(&settings.to_json());
        assert_eq!(restored, settings);
        assert_eq!(restored.position(), Duration::from_secs_f64(42.5));
    }

    #[test]
    fn collapsed_library_survives_a_restart() {
        // Состояние панели библиотеки — часть настроек: после перезапуска
        // панель остаётся свёрнутой.
        let mut settings = Settings::default();
        assert!(!settings.library_collapsed, "по умолчанию панель развёрнута");
        settings.library_collapsed = true;
        let restored = Settings::from_json(&settings.to_json());
        assert!(restored.library_collapsed);
    }

    #[test]
    fn accent_source_defaults_to_the_cover() {
        let settings = Settings::default();
        assert_eq!(
            AccentSource::from_name(&settings.accent_source),
            Some(AccentSource::Cover),
            "по умолчанию акцент берётся с обложки",
        );
    }

    #[test]
    fn accent_source_is_read_by_name() {
        assert_eq!(
            AccentSource::from_name("Theme"),
            Some(AccentSource::Theme)
        );
        assert_eq!(
            AccentSource::from_name("cover"),
            Some(AccentSource::Cover)
        );
        assert_eq!(AccentSource::from_name("неизвестно"), None);
    }

    #[test]
    fn broken_json_gives_defaults() {
        let restored = Settings::from_json("{не json");
        assert_eq!(restored, Settings::default());
    }

    #[test]
    fn partial_json_keeps_defaults_for_the_rest() {
        let restored = Settings::from_json("{\"theme\": \"Teal\"}");
        assert_eq!(restored.theme, "Teal");
        assert_eq!(restored.volume, 0.8);
    }
}
