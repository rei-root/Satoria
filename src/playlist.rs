//! Пользовательские плейлисты: создание, правка, сохранение.
//!
//! Требование задачи 003: R6 — плейлист создаётся, переименовывается,
//! удаляется, в него добавляются и убираются треки, состав переживает
//! перезапуск.

use std::path::PathBuf;

use serde_json::{json, Value};

/// Плейлист пользователя.
#[derive(Clone, Debug, PartialEq)]
pub struct Playlist {
    /// Название плейлиста.
    pub name: String,
    /// Ключи треков (пути файлов).
    pub tracks: Vec<String>,
}

impl Playlist {
    /// Новый пустой плейлист.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            tracks: Vec::new(),
        }
    }
}

/// Список плейлистов пользователя.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playlists {
    /// Плейлисты в порядке показа.
    pub items: Vec<Playlist>,
}

impl Playlists {
    /// Пустой список.
    pub fn new() -> Self {
        Self::default()
    }

    /// Создать плейлист. Возвращает false, если имя уже занято или пустое.
    pub fn create(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.items.iter().any(|item| item.name == name) {
            return false;
        }
        self.items.push(Playlist::new(name));
        true
    }

    /// Переименовать плейлист.
    pub fn rename(&mut self, index: usize, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || index >= self.items.len() {
            return false;
        }
        if self
            .items
            .iter()
            .enumerate()
            .any(|(other, item)| other != index && item.name == name)
        {
            return false;
        }
        self.items[index].name = name.to_string();
        true
    }

    /// Удалить плейлист.
    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.items.len() {
            return false;
        }
        self.items.remove(index);
        true
    }

    /// Добавить трек в плейлист.
    pub fn add_track(&mut self, index: usize, key: &str) -> bool {
        if index >= self.items.len() {
            return false;
        }
        self.items[index].tracks.push(key.to_string());
        true
    }

    /// Убрать трек из плейлиста.
    pub fn remove_track(&mut self, index: usize, track_index: usize) -> bool {
        match self.items.get_mut(index) {
            Some(playlist) if track_index < playlist.tracks.len() => {
                playlist.tracks.remove(track_index);
                true
            }
            _ => false,
        }
    }

    /// Убрать треки из всех плейлистов.
    pub fn retain_tracks(&mut self, keys: &[String]) {
        for playlist in &mut self.items {
            playlist.tracks.retain(|key| !keys.contains(key));
        }
    }

    /// Число плейлистов.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Пуст ли список.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Представить в JSON.
    pub fn to_json(&self) -> String {
        let items: Vec<Value> = self
            .items
            .iter()
            .map(|playlist| {
                json!({
                    "name": playlist.name,
                    "tracks": playlist.tracks,
                })
            })
            .collect();
        json!({ "playlists": items }).to_string()
    }

    /// Разобрать из JSON; битый файл не ломает приложение — список пуст.
    pub fn from_json(text: &str) -> Self {
        let Ok(raw) = serde_json::from_str::<Value>(text) else {
            return Self::new();
        };
        let mut playlists = Self::new();
        let Some(items) = raw.get("playlists").and_then(Value::as_array) else {
            return playlists;
        };
        for item in items {
            let Some(name) = item.get("name").and_then(Value::as_str) else {
                continue;
            };
            let tracks = item
                .get("tracks")
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            playlists.items.push(Playlist {
                name: name.to_string(),
                tracks,
            });
        }
        playlists
    }

    /// Путь файла плейлистов в каталоге конфигурации пользователя.
    pub fn config_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                let home = std::env::var_os("HOME").map(PathBuf::from)?;
                Some(home.join(".config"))
            })?;
        Some(base.join("satoria").join("playlists.json"))
    }

    /// Загрузить плейлисты с диска; отсутствие файла — пустой список.
    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::new();
        };
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_json(&text),
            Err(_) => Self::new(),
        }
    }

    /// Сохранить плейлисты на диск.
    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path().ok_or_else(|| "нет каталога конфигурации".to_string())?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("каталог конфигурации не создан: {error}"))?;
        }
        std::fs::write(&path, self.to_json())
            .map_err(|error| format!("плейлисты не сохранены: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_is_created_and_renamed() {
        let mut playlists = Playlists::new();
        assert!(playlists.create("Мой плейлист"));
        assert!(!playlists.create("Мой плейлист"));
        assert!(!playlists.create("   "));
        assert!(playlists.rename(0, "Другое имя"));
        assert_eq!(playlists.items[0].name, "Другое имя");
        assert!(!playlists.rename(5, "Ничего"));
    }

    #[test]
    fn tracks_are_added_and_removed() {
        let mut playlists = Playlists::new();
        playlists.create("Плейлист");
        assert!(playlists.add_track(0, "/music/one.mp3"));
        assert!(playlists.add_track(0, "/music/two.mp3"));
        assert_eq!(playlists.items[0].tracks.len(), 2);
        assert!(playlists.remove_track(0, 0));
        assert_eq!(playlists.items[0].tracks, vec!["/music/two.mp3".to_string()]);
        assert!(!playlists.remove_track(0, 9));
        assert!(!playlists.add_track(9, "/music/three.mp3"));
    }

    #[test]
    fn playlist_is_removed() {
        let mut playlists = Playlists::new();
        playlists.create("Первый");
        playlists.create("Второй");
        assert!(playlists.remove(0));
        assert_eq!(playlists.len(), 1);
        assert_eq!(playlists.items[0].name, "Второй");
    }

    #[test]
    fn json_round_trip_keeps_playlists() {
        let mut playlists = Playlists::new();
        playlists.create("Сохранённый");
        playlists.add_track(0, "/music/track.mp3");
        let text = playlists.to_json();
        let restored = Playlists::from_json(&text);
        assert_eq!(restored, playlists);
    }

    #[test]
    fn broken_json_gives_empty_list() {
        let restored = Playlists::from_json("{это не json");
        assert!(restored.is_empty());
    }

    #[test]
    fn config_path_follows_xdg() {
        /// Файл плейлистов лежит в каталоге конфигурации пользователя (R11).
        let previous = std::env::var_os("XDG_CONFIG_HOME");
        std::env::set_var("XDG_CONFIG_HOME", "/tmp/satoria-xdg-test");
        let path = Playlists::config_path().expect("путь должен быть найден");
        assert!(path.ends_with("satoria/playlists.json"), "путь: {path:?}");
        match previous {
            Some(value) => std::env::set_var("XDG_CONFIG_HOME", value),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
    }
}
