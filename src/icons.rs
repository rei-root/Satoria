//! Иконки интерфейса: авторские SVG, растеризованные в PNG и встроенные в бинарь.
//!
//! Требование R12: иконки свои. Источники лежат в `assets/icons/svg`,
//! растровые версии — в `assets/icons/png` (их собирает `make icons`).
//! Одноцветные иконки перекрашиваются интерфейсом: активные — розовым,
//! обычные — приглушённым серым. Иконки с собственным цветом (перемешивание
//! и избранное) не перекрашиваются.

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

/// Растр авторского кольца вокруг обложки.
const RING_ICON: &[u8] = include_bytes!("../assets/icons/png/satoria_ring_frame.png");

/// Слой кольца: каким цветом темы он красится.
///
/// Рисунок кольца трёхцветный: розовый, почти белый и фиолетовый. Интерфейс
/// красится акцентом, поэтому растр делится на слои по цвету, и каждый слой
/// рисуется своим цветом темы — так кольцо меняет цвет вместе с интерфейсом,
/// а рисунок остаётся авторским.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingLayer {
    /// Акцент темы (розовый в рисунке).
    Accent,
    /// Цвет текста (почти белый в рисунке).
    Text,
    /// Второй акцент (фиолетовый в рисунке).
    Secondary,
    /// Фон (тёмная деталь рисунка — «болтик» на кольце).
    Background,
}

/// Цвета авторского рисунка кольца: по ним пиксель попадает в слой.
const RING_SOURCE_COLORS: [(Color32, RingLayer); 4] = [
    (Color32::from_rgb(0xFF, 0x4F, 0xCB), RingLayer::Accent),
    (Color32::from_rgb(0xF4, 0xF2, 0xFA), RingLayer::Text),
    (Color32::from_rgb(0xC7, 0x7D, 0xFF), RingLayer::Secondary),
    (Color32::from_rgb(0x08, 0x09, 0x0D), RingLayer::Background),
];

/// Все иконки: растр встроен в бинарь, сборка не зависит от ImageMagick.
const ICONS: &[IconEntry] = &[
    (Icon::Play, include_bytes!("../assets/icons/png/play.png"), false),
    (Icon::Pause, include_bytes!("../assets/icons/png/pause.png"), false),
    (Icon::Previous, include_bytes!("../assets/icons/png/prev.png"), false),
    (Icon::Next, include_bytes!("../assets/icons/png/next.png"), false),
    (Icon::Shuffle, include_bytes!("../assets/icons/png/shuffle.png"), false),
    (Icon::ShuffleActive, include_bytes!("../assets/icons/png/shuffle-active.png"), true),
    (Icon::RepeatOff, include_bytes!("../assets/icons/png/repeat-off.png"), false),
    (Icon::RepeatOne, include_bytes!("../assets/icons/png/repeat-one.png"), false),
    (Icon::RepeatAll, include_bytes!("../assets/icons/png/repeat-all.png"), false),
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
    /// Слои кольца: каждый слой — свой цвет темы.
    ring: Vec<(TextureHandle, RingLayer)>,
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
        Self {
            textures,
            ring: load_ring(ctx, options),
        }
    }

    /// Нарисовать кольцо вокруг обложки.
    ///
    /// Слои идут друг за другом: каждый покрашен в свой цвет темы, поэтому
    /// кольцо меняет цвет вместе с интерфейсом. `rotation` — угол в радианах:
    /// положительный крутит кольцо по часовой стрелке.
    pub fn draw_ring(
        &self,
        painter: &Painter,
        center: Pos2,
        radius: f32,
        rotation: f32,
        palette: &crate::theme::Palette,
    ) {
        for (texture, layer) in &self.ring {
            let color = match layer {
                RingLayer::Accent => palette.accent,
                RingLayer::Text => palette.text,
                RingLayer::Secondary => palette.accent_secondary,
                RingLayer::Background => palette.background,
            };
            let mesh = render::disc_mesh(
                center,
                radius,
                rotation,
                render::full_uv(),
                color,
                texture.id(),
            );
            painter.add(mesh);
        }
    }

    /// Нарисовать иконку, вписанную в круг: углы иконки обрезаются окружностью.
    pub fn draw_in_disc(
        &self,
        painter: &Painter,
        center: Pos2,
        radius: f32,
        icon: Icon,
        tint: Color32,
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
        let mesh = render::disc_mesh(center, radius, 0.0, render::full_uv(), color, texture.id());
        painter.add(mesh);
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

/// Слой, которому принадлежит пиксель: по ближайшему цвету рисунка.
///
/// Полупрозрачные края хранят исходный цвет и меняют только альфу, поэтому
/// край ложится в свой слой, а не в соседний.
fn ring_layer_of(pixel: [u8; 4]) -> Option<RingLayer> {
    let [r, g, b, a] = pixel;
    if a == 0 {
        return None;
    }
    let mut best: Option<(u32, RingLayer)> = None;
    for (source, layer) in RING_SOURCE_COLORS.iter() {
        let dr = r as i32 - source.r() as i32;
        let dg = g as i32 - source.g() as i32;
        let db = b as i32 - source.b() as i32;
        let distance = (dr * dr + dg * dg + db * db) as u32;
        if best.map(|(current, _)| distance < current).unwrap_or(true) {
            best = Some((distance, *layer));
        }
    }
    best.map(|(_, layer)| layer)
}

/// Загрузить кольцо и разложить растр по слоям цвета.
///
/// Каждый слой — белая текстура с альфой: цвет слоя задаёт интерфейс, поэтому
/// один и тот же рисунок подходит к любой теме.
fn load_ring(ctx: &Context, options: egui::TextureOptions) -> Vec<(TextureHandle, RingLayer)> {
    let Some(buffer) = image::load_from_memory(RING_ICON)
        .ok()
        .map(|image| image.to_rgba8())
    else {
        return Vec::new();
    };
    let (width, height) = (buffer.width() as usize, buffer.height() as usize);
    let mut layers: Vec<(RingLayer, Vec<u8>)> = RING_SOURCE_COLORS
        .iter()
        .map(|(_, layer)| (*layer, vec![0u8; width * height * 4]))
        .collect();
    for (index, pixel) in buffer.pixels().enumerate() {
        let Some(layer) = ring_layer_of(pixel.0) else {
            continue;
        };
        let slot = layers
            .iter_mut()
            .find(|(name, _)| *name == layer)
            .map(|(_, pixels)| pixels)
            .expect("слой кольца объявлен");
        let offset = index * 4;
        slot[offset] = 255;
        slot[offset + 1] = 255;
        slot[offset + 2] = 255;
        slot[offset + 3] = pixel.0[3];
    }
    layers
        .into_iter()
        .filter(|(_, pixels)| pixels.chunks_exact(4).any(|pixel| pixel[3] > 0))
        .map(|(layer, pixels)| {
            let image = egui::ColorImage::from_rgba_unmultiplied([width, height], &pixels);
            let name = format!("satoria-ring-{layer:?}");
            (ctx.load_texture(name, image, options), layer)
        })
        .collect()
}

#[cfg(test)]
mod tests {    use super::*;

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

    #[test]
    fn the_repeat_icons_are_tinted() {
        // Кнопка повтора берёт акцентный цвет, а не розовый: иконка повтора
        // одноцветная и красится цветом интерфейса (владелец: «При нажатии
        // на кнопку повтора трека или альбома она принимает не акцентный
        // цвет, а розовая»).
        for icon in [Icon::RepeatOff, Icon::RepeatOne, Icon::RepeatAll] {
            let fixed = ICONS
                .iter()
                .find(|(item, _, _)| *item == icon)
                .map(|(_, _, fixed)| *fixed)
                .unwrap_or(true);
            assert!(!fixed, "иконка {icon:?} печётся своим цветом");
        }
    }

    #[test]
    fn ring_icon_is_embedded() {
        // Растр кольца встроен в бинарь: приложение не зависит от ImageMagick.
        assert!(!RING_ICON.is_empty(), "растр кольца пустой");
        let decoded = image::load_from_memory(RING_ICON)
            .ok()
            .map(|image| image.to_rgba8())
            .expect("растр кольца не читается");
        assert!(
            decoded.width() >= 256 && decoded.height() >= 256,
            "растр кольца слишком мелкий: {}×{}",
            decoded.width(),
            decoded.height()
        );
        // В рисунке есть все цвета — иначе кольцо нечего перекрашивать.
        let mut found = [false; 4];
        for pixel in decoded.pixels() {
            if let Some(layer) = ring_layer_of(pixel.0) {
                let slot = match layer {
                    RingLayer::Accent => 0,
                    RingLayer::Text => 1,
                    RingLayer::Secondary => 2,
                    RingLayer::Background => 3,
                };
                found[slot] = true;
            }
        }
        assert!(found.iter().all(|seen| *seen), "в рисунке не все цвета: {found:?}");
    }
}
