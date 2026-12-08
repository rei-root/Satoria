//! Состояние плеера и качество отрисовки.
//!
//! Требования: R10 (состояния playing/paused/loading/idle/error),
//! R15 (адаптивное качество), R7 (три режима визуализации).

use std::path::PathBuf;
use std::time::Duration;

/// Состояние воспроизведения.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerState {
    /// Ничего не играет.
    Idle,
    /// Идёт загрузка или подготовка трека.
    Loading,
    /// Идёт воспроизведение.
    Playing,
    /// Воспроизведение приостановлено.
    Paused,
    /// Ошибка: сообщение показывается в интерфейсе.
    Error,
}

impl PlayerState {
    /// Подпись состояния в интерфейсе.
    pub fn label(self) -> &'static str {
        match self {
            PlayerState::Idle => "простой",
            PlayerState::Loading => "загрузка",
            PlayerState::Playing => "воспроизведение",
            PlayerState::Paused => "пауза",
            PlayerState::Error => "ошибка",
        }
    }
}

/// Режим визуализации.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VizMode {
    /// Горизонтальная форма волны.
    Waveform,
    /// Частотный спектр.
    Spectrum,
    /// Спокойный импульс.
    Pulse,
}

impl VizMode {
    /// Все режимы в порядке переключения.
    pub const ALL: [VizMode; 3] = [VizMode::Waveform, VizMode::Spectrum, VizMode::Pulse];

    /// Название режима в интерфейсе.
    pub fn label(self) -> &'static str {
        match self {
            VizMode::Waveform => "волна",
            VizMode::Spectrum => "спектр",
            VizMode::Pulse => "пульс",
        }
    }

    /// Название режима в переключателе — крупным шрифтом.
    ///
    /// Владелец просит рядом с визуализатором видеть, что это за режим и как
    /// он выглядит: «с более подробным описанием что это за визуализатор и как
    /// выглядит примерно в стиле: Осциллограмма / иконка / более тусклым и
    /// мелким шрифтом описание».
    pub fn title(self) -> &'static str {
        match self {
            VizMode::Waveform => "Осциллограмма",
            VizMode::Spectrum => "Спектр",
            VizMode::Pulse => "Пульс",
        }
    }

    /// Описание режима — мелким и тусклым шрифтом под иконкой.
    pub fn description(self) -> &'static str {
        match self {
            VizMode::Waveform => "форма звуковой волны",
            VizMode::Spectrum => "полосы частот по краю",
            VizMode::Pulse => "пульс в такт музыке",
        }
    }

    /// Имя режима для сохранения настроек.
    pub fn name(self) -> &'static str {
        match self {
            VizMode::Waveform => "Waveform",
            VizMode::Spectrum => "Spectrum",
            VizMode::Pulse => "Pulse",
        }
    }

    /// Режим по имени (из сохранённых настроек).
    pub fn from_name(name: &str) -> Option<Self> {
        VizMode::ALL
            .into_iter()
            .find(|mode| mode.name().eq_ignore_ascii_case(name))
    }
}

/// Качество декоративного слоя.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Quality {
    /// Меньше частиц, реже перерисовка.
    Low,
    /// Среднее количество частиц.
    Medium,
    /// Полное количество частиц.
    High,
}

impl Quality {
    /// Целевая частота перерисовки в кадрах в секунду.
    pub fn target_fps(self) -> f32 {
        match self {
            Quality::Low => 12.0,
            Quality::Medium => 24.0,
            Quality::High => 30.0,
        }
    }

    /// Множитель плотности частиц.
    pub fn particle_factor(self) -> f32 {
        match self {
            Quality::Low => 0.35,
            Quality::Medium => 0.7,
            Quality::High => 1.0,
        }
    }
}

/// Играющий трек.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NowPlaying {
    /// Путь к файлу.
    pub path: PathBuf,
    /// Название трека.
    pub title: String,
    /// Исполнитель.
    pub artist: String,
    /// Альбом.
    pub album: String,
    /// Длительность.
    pub duration: Duration,
    /// Откуда взята обложка.
    pub artwork: Option<crate::cover::CoverKind>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_reduces_fps_and_particles() {
        assert!(Quality::Low.target_fps() < Quality::Medium.target_fps());
        assert!(Quality::Medium.target_fps() < Quality::High.target_fps());
        assert!(Quality::Low.particle_factor() < Quality::High.particle_factor());
    }

    #[test]
    fn quality_does_not_change_the_structure_of_the_visualization() {
        // Число полос спектра задаёт компоновка, а не качество: иначе
        // движение мыши меняло бы число столбцов на глазах.
        let wide = crate::layout::metrics(crate::layout::Breakpoint::Wide, egui::Vec2::new(1400.0, 900.0));
        let narrow = crate::layout::metrics(crate::layout::Breakpoint::Narrow, egui::Vec2::new(420.0, 800.0));
        assert_eq!(wide.spectrum_bands, 64);
        assert_eq!(narrow.spectrum_bands, 32);
    }

    #[test]
    fn state_labels_are_in_russian() {
        assert_eq!(PlayerState::Playing.label(), "воспроизведение");
        assert_eq!(PlayerState::Error.label(), "ошибка");
    }
}
