//! Уважение системной настройки «уменьшить анимацию».
//!
//! Требование R10: системная настройка уменьшения движения учитывается —
//! частицы замирают, переходы упрощаются.
//!
//! Источники, которые читаются без GTK:
//! 1. переменная окружения `SATORIA_REDUCE_MOTION` (1/true — включено);
//! 2. файл настроек GTK `~/.config/gtk-3.0/settings.ini`, ключ
//!    `gtk-enable-animations=false` — так настройку хранят GNOME и KDE.

use std::path::PathBuf;

/// Переменная окружения, принудительно уменьшающая движение.
pub const ENV_VAR: &str = "SATORIA_REDUCE_MOTION";

/// Включено ли уменьшение движения.
pub fn system_reduce_motion() -> bool {
    if let Ok(value) = std::env::var(ENV_VAR) {
        let value = value.trim().to_ascii_lowercase();
        if value == "1" || value == "true" || value == "yes" {
            return true;
        }
        if value == "0" || value == "false" || value == "no" {
            return false;
        }
    }
    gtk_settings_disable_animations().unwrap_or(false)
}

/// Прочитать `gtk-enable-animations` из файла настроек GTK.
fn gtk_settings_disable_animations() -> Option<bool> {
    let mut path: PathBuf = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(value) => PathBuf::from(value),
        None => {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/"));
            home.join(".config")
        }
    }
    .join("gtk-3.0")
    .join("settings.ini");
    if !path.exists() {
        path = PathBuf::from("/etc/gtk-3.0/settings.ini");
    }
    let content = std::fs::read_to_string(path).ok()?;
    animations_disabled_in(&content)
}

/// Разбор настроек GTK: `gtk-enable-animations=false` — движение уменьшено.
fn animations_disabled_in(content: &str) -> Option<bool> {
    for line in content.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("gtk-enable-animations=") {
            return Some(value.trim().eq_ignore_ascii_case("false"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_var_forces_reduce_motion() {
        // Значение читается на каждом вызове, поэтому проверяем разбор строки.
        std::env::set_var(ENV_VAR, "1");
        assert!(system_reduce_motion());
        std::env::set_var(ENV_VAR, "0");
        assert!(!system_reduce_motion());
        std::env::remove_var(ENV_VAR);
    }

    #[test]
    fn gtk_settings_are_parsed() {
        assert_eq!(animations_disabled_in("[Settings]\ngtk-enable-animations=false\n"), Some(true));
        assert_eq!(animations_disabled_in("[Settings]\ngtk-enable-animations=true\n"), Some(false));
        assert_eq!(animations_disabled_in("[Settings]\ngtk-theme-name=Adwaita\n"), None);
        assert_eq!(animations_disabled_in(""), None);
    }
}
