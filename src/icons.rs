//! Иконки интерфейса: авторские SVG, растеризованные в PNG и встроенные в бинарь.
//!
//! Требование R12: иконки свои. Источники лежат в `assets/icons/svg`,
//! растровые версии — в `assets/icons/png` (их собирает `make icons`).
//! Одноцветные иконки перекрашиваются интерфейсом: активные — розовым,
//! обычные — приглушённым серым. Иконки с собственным цветом (состояния
//! повтора и перемешивания) не перекрашиваются.

use egui::{Color32, Context, Painter, Pos2, Rect, TextureHandle, Vec2};

use crate::render;

/// Значок интерфейса.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// Воспроизведение.
    Play,
    /// Пауза.
    Pause,
    /// Предыдущий трек.
    Previous,
    /// Следующий трек.
    Next,
    /// Перемешивание выключено.
    Shuffle,
    /// Перемешивание включено.
    ShuffleActive,
    /// Повтор выключен.
    RepeatOff,
    /// Повтор одного трека.
    RepeatOne,
    /// Повтор всей очереди.
    RepeatAll,
    /// Громкость высокая.
    VolumeHigh,
    /// Громкость низкая.
    VolumeLow,
    /// Звук выключен.
    VolumeMuted,
    /// Альбомы.
    Albums,
    /// Исполнители.
    Artists,
    /// Плейлисты.
    Playlists,
    /// Очередь.
    Queue,
    /// Поиск.
    Search,
    /// Добавить папку.
    AddFolder,
    /// Открыть файл.
    OpenFile,
    /// Сортировка.
    Sort,
    /// Дополнительное меню.
    More,
    /// Визуализация: волна.
    VizWave,
    /// Визуализация: спектр.
    VizSpectrum,
    /// Визуализация: пульс.
    VizPulse,
    /// Смена темы.
    Theme,
    /// Настройки.
    Settings,
    /// Полный экран.
    Fullscreen,
    /// Выйти из полного экрана.
    FullscreenExit,
    /// Сведения.
    Info,
    /// «В избранное» выключено.
    Favourite,
    /// «В избранное» включено.
    FavouriteActive,
    /// Свернуть окно.
    Minimize,
    /// Закрыть окно.
    Close,
    /// Значок в системном трее.
    Tray,
    /// Стандартная обложка: когда у трека обложки нет.
    NoCover,
    /// Стандартная обложка крупным размером (для главной обложки).
    NoCoverFull,
}

/// Иконка, её растр и признак «свой цвет».
type IconEntry = (Icon, &'static [u8], bool);

/// Все иконки: растр встроен в бинарь, сборка не зависит от ImageMagick.
const ICONS: &[IconEntry] = &[
    (Icon::Play, include_bytes!("../assets/icons/png/play.png"), false),
    (Icon::Pause, include_bytes!("../assets/icons/png/pause.png"), false),
    (Icon::Previous, include_bytes!("../assets/icons/png/prev.png"), false),
    (Icon::Next, include_bytes!("../assets/icons/png/next.png"), false),
    (Icon::Shuffle, include_bytes!("../assets/icons/png/shuffle.png"), false),
    (Icon::ShuffleActive, include_bytes!("../assets/icons/png/shuffle-active.png"), true),
    (Icon::RepeatOff, include_bytes!("../assets/icons/png/repeat-off.png"), true),
    (Icon::RepeatOne, include_bytes!("../assets/icons/png/repeat-one.png"), true),
    (Icon::RepeatAll, include_bytes!("../assets/icons/png/repeat-all.png"), true),
    (Icon::VolumeHigh, include_bytes!("../assets/icons/png/volume-high.png"), false),
    (Icon::VolumeLow, include_bytes!("../assets/icons/png/volume-low.png"), false),
    (Icon::VolumeMuted, include_bytes!("../assets/icons/png/volume-mute.png"), false),
    (Icon::Albums, include_bytes!("../assets/icons/png/albums.png"), false),
    (Icon::Artists, include_bytes!("../assets/icons/png/artists.png"), false),
    (Icon::Playlists, include_bytes!("../assets/icons/png/playlists.png"), false),
    (Icon::Queue, include_bytes!("../assets/icons/png/queue.png"), false),
    (Icon::Search, include_bytes!("../assets/icons/png/search.png"), false),
    (Icon::AddFolder, include_bytes!("../assets/icons/png/add-folder.png"), false),
    (Icon::OpenFile, include_bytes!("../assets/icons/png/open-file.png"), false),
    (Icon::Sort, include_bytes!("../assets/icons/png/sort.png"), false),
    (Icon::More, include_bytes!("../assets/icons/png/more.png"), false),
    (Icon::VizWave, include_bytes!("../assets/icons/png/viz-wave.png"), false),
    (Icon::VizSpectrum, include_bytes!("../assets/icons/png/viz-spectrum.png"), false),
    (Icon::VizPulse, include_bytes!("../assets/icons/png/viz-pulse.png"), false),
    (Icon::Theme, include_bytes!("../assets/icons/png/theme.png"), false),
    (Icon::Settings, include_bytes!("../assets/icons/png/settings.png"), false),
    (Icon::Fullscreen, include_bytes!("../assets/icons/png/fullscreen.png"), false),
    (Icon::FullscreenExit, include_bytes!("../assets/icons/png/fullscreen-exit.png"), false),
    (Icon::Info, include_bytes!("../assets/icons/png/info.png"), false),
    (Icon::Favourite, include_bytes!("../assets/icons/png/favourite.png"), false),
    (Icon::FavouriteActive, include_bytes!("../assets/icons/png/favourite-active.png"), true),
    (Icon::Minimize, include_bytes!("../assets/icons/png/minimize.png"), false),
    (Icon::Close, include_bytes!("../assets/icons/png/close.png"), false),
    (Icon::Tray, include_bytes!("../assets/icons/png/satoria-tray.png"), true),
    (
        Icon::NoCover,
        include_bytes!("../assets/icons/png/satoria_no_cover-mini.png"),
        false,
    ),
    (
        Icon::NoCoverFull,
        include_bytes!("../assets/icons/png/satoria_no_cover.png"),
        false,
    ),
];

/// Набор загруженных иконок.
#[derive(Clone, Default)]
pub struct IconSet {
    textures: Vec<(Icon, TextureHandle)>,
}

impl IconSet {
    /// Загрузить иконки в текстуры egui.
    ///
    /// Растр иконки — 96×96, а в интерфейсе иконка занимает 15–26 пикселей.
    /// Мипмапы убирают лесенку: без них уменьшенная иконка рассыпается на
    /// квадраты (владелец: «текст и обложки выглядят пиксельными»).
    pub fn load(ctx: &Context) -> Self {
        let options = render::texture_options();
        let textures = ICONS
            .iter()
            .map(|(icon, bytes, _)| {
                let name = format!("satoria-icon-{icon:?}");
                let decoded = image::load_from_memory(bytes)
                    .ok()
                    .map(|image| image.to_rgba8());
                let (width, height, pixels) = match &decoded {
                    Some(buffer) => (
                        buffer.width() as usize,
                        buffer.height() as usize,
                        buffer.as_raw().clone(),
                    ),
                    None => (1, 1, Vec::new()),
                };
                let image = egui::ColorImage::from_rgba_unmultiplied([width, height], &pixels);
                (*icon, ctx.load_texture(name, image, options))
            })
            .collect();
        Self { textures }
    }

    /// Нарисовать иконку в центре `center` размером `size`.
    ///
    /// `tint` — цвет одноцветной иконки; иконки со своим цветом рисуются
    /// как есть.
    pub fn draw(&self, painter: &Painter, center: Pos2, size: f32, icon: Icon, tint: Color32) {
        self.draw_region(
            painter,
            center,
            Vec2::splat(size),
            icon,
            tint,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
        );
    }

    /// Нарисовать фрагмент иконки: `uv` задаёт, какую часть текстуры взять.
    pub fn draw_region(
        &self,
        painter: &Painter,
        center: Pos2,
        size: Vec2,
        icon: Icon,
        tint: Color32,
        uv: egui::Rect,
    ) {
        let Some((_, texture)) = self.textures.iter().find(|(item, _)| *item == icon) else {
            return;
        };
        let fixed = ICONS
            .iter()
            .find(|(item, _, _)| *item == icon)
            .map(|(_, _, fixed)| *fixed)
            .unwrap_or(false);
        let color = if fixed { Color32::WHITE } else { tint };
        painter.image(
            texture.id(),
            Rect::from_center_size(center, size),
            uv,
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_are_embedded_and_non_empty() {
        assert!(ICONS.len() >= 30);
        for (icon, bytes, _) in ICONS {
            assert!(!bytes.is_empty(), "иконка {icon:?} пустая");
        }
    }

    #[test]
    fn icon_names_are_unique() {
        let mut names: Vec<String> = ICONS.iter().map(|(icon, _, _)| format!("{icon:?}")).collect();
        names.sort();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count, "имена иконок повторяются");
    }
}
