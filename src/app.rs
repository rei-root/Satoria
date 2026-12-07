//! Окно плеера: компоновка, обложка, визуализация, транспорт.
//!
//! Требования: R4 (адаптивная компоновка), R6 (обложка), R7 (визуализация),
//! R8 (темы), R9 (контраст), R10 (анимация), R11 (состояния и ошибки),
//! R15 (нагрузка: перерисовка только по требованию).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{
    Align, Color32, CornerRadius, FontFamily, FontId, Layout, Pos2, Rect, Sense, Stroke, TextureHandle,
    Ui, Vec2,
};

use crate::audio::AudioEngine;
use crate::cover::{self, CoverKind};
use crate::icons::{self, Icon};
use crate::layout::{self, Breakpoint, LayoutMetrics};
use crate::motion;
use crate::particles::Particles;
use crate::render;
use crate::state::{NowPlaying, PlayerState, Quality, VizMode};
use crate::theme::{self, Palette, ThemeKind};
use crate::viz;

/// Приложение плеера.
pub struct SatoriaApp {
    palette: Palette,
    theme: ThemeKind,
    theme_from_cover: bool,
    viz_mode: VizMode,
    particles: Particles,
    engine: AudioEngine,
    now_playing: NowPlaying,
    cover_texture: Option<TextureHandle>,
    cover_pixels: Option<Vec<u8>>,
    cover_kind: Option<CoverKind>,
    status: Option<String>,
    quality: Quality,
    frame_times: VecDeque<f32>,
    last_frame: Instant,
    elapsed: f32,
    last_rect: Rect,
    reduce_motion: bool,
    show_settings: bool,
    pending_file: Option<PathBuf>,
    /// Путь, введённый вручную: запасной способ открыть файл,
    /// если системный диалог недоступен.
    manual_path: String,
}

impl SatoriaApp {
    /// Создать приложение и установить шрифты и тему.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        cc.egui_ctx.set_visuals(dark_visuals());
        let reduce_motion = motion::system_reduce_motion();
        Self {
            palette: Palette::for_theme(ThemeKind::Neon),
            theme: ThemeKind::Neon,
            theme_from_cover: false,
            viz_mode: VizMode::Waveform,
            particles: Particles::new(0x5A70_12_34),
            engine: AudioEngine::new(),
            now_playing: NowPlaying::default(),
            cover_texture: None,
            cover_pixels: None,
            cover_kind: None,
            status: None,
            quality: Quality::High,
            frame_times: VecDeque::new(),
            last_frame: Instant::now(),
            elapsed: 0.0,
            last_rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0)),
            reduce_motion,
            show_settings: false,
            pending_file: None,
            manual_path: String::new(),
        }
    }

    /// Открыть трек: запустить воспроизведение и подтянуть обложку.
    pub fn open_path(&mut self, ctx: &egui::Context, path: &Path) {
        self.status = None;
        match self.engine.open(path) {
            Ok(()) => {
                let info = self.engine.info().cloned().unwrap_or_default();
                self.now_playing = NowPlaying {
                    path: path.to_path_buf(),
                    title: if info.title.is_empty() {
                        path.file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| path.to_string_lossy().to_string())
                    } else {
                        info.title.clone()
                    },
                    artist: info.artist.clone(),
                    album: info.album.clone(),
                    duration: info.duration,
                    artwork: info.artwork.clone().map(|_| CoverKind::Embedded),
                };
                self.load_cover(ctx, path, info.artwork.clone());
                if let Some(error) = self.engine.error() {
                    self.status = Some(error.to_string());
                }
            }
            Err(error) => {
                self.status = Some(error);
            }
        }
    }

    /// Загрузить обложку трека: встроенная → файл рядом → плейсхолдер.
    fn load_cover(&mut self, ctx: &egui::Context, path: &Path, embedded: Option<Vec<u8>>) {
        let album_dir = path.parent().map(Path::to_path_buf);
        let resolution = cover::resolve(embedded, album_dir.as_deref());
        self.cover_kind = Some(resolution.kind);
        self.cover_texture = None;
        self.cover_pixels = None;
        if let Some(bytes) = resolution.bytes {
            if let Ok((rgba, width, height)) = cover::decode_rgba(&bytes) {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [width as usize, height as usize],
                    &rgba,
                );
                let options = egui::TextureOptions::LINEAR;
                self.cover_texture = Some(ctx.load_texture("satoria-cover", image, options));
                self.cover_pixels = Some(rgba);
            }
        }
        if self.theme_from_cover {
            self.apply_cover_accent();
        }
    }

    /// Пересчитать акцент темы по обложке.
    fn apply_cover_accent(&mut self) {
        let Some(pixels) = &self.cover_pixels else {
            return;
        };
        if pixels.is_empty() {
            return;
        }
        let samples: Vec<(u8, u8, u8)> = pixels
            .chunks_exact(4)
            .step_by(37)
            .map(|chunk| (chunk[0], chunk[1], chunk[2]))
            .collect();
        let accent = theme::accent_from_pixels(&samples, self.palette.background);
        self.palette.accent = accent;
    }

    /// Обновить качество по времени кадра.
    fn update_quality(&mut self, dt: f32) {
        self.frame_times.push_back(dt);
        while self.frame_times.len() > 60 {
            self.frame_times.pop_front();
        }
        if self.frame_times.len() < 30 {
            return;
        }
        let average = self.frame_times.iter().sum::<f32>() / self.frame_times.len() as f32;
        let fps = if average > 0.0 { 1.0 / average } else { 60.0 };
        let next = if fps < 45.0 {
            Quality::Low
        } else if fps < 54.0 {
            Quality::Medium
        } else {
            Quality::High
        };
        if next != self.quality {
            self.quality = next;
            self.frame_times.clear();
        }
    }

    /// Перерисовать окно: фон, декор, содержимое.
    fn draw_main(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        self.last_rect = rect;
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::ZERO, self.palette.background);
        render::hud_grid(painter, rect, &self.palette, 56.0);
        let wave_height = (rect.height() * 0.11).clamp(48.0, 110.0);
        render::wave_band(
            painter,
            Rect::from_min_size(
                Pos2::new(rect.left(), rect.bottom() - wave_height),
                Vec2::new(rect.width(), wave_height),
            ),
            self.palette.accent,
            self.elapsed * 0.25,
            0.8,
        );
        if !self.reduce_motion {
            self.particles.draw(painter, self.palette.accent, self.palette.accent_secondary);
        }

        let breakpoint = layout::breakpoint(rect.width());
        let metrics = layout::metrics(breakpoint, rect.size() - Vec2::new(48.0, 48.0));
        let area = rect.shrink(24.0);
        match breakpoint {
            Breakpoint::Wide => self.draw_wide(ui, area, &metrics),
            Breakpoint::Medium => self.draw_wide(ui, area, &metrics),
            Breakpoint::Narrow => self.draw_narrow(ui, area, &metrics),
        }
    }

    /// Компоновка широкого окна: обложка слева, информация справа.
    fn draw_wide(&mut self, ui: &mut Ui, area: Rect, metrics: &LayoutMetrics) {
        let cover_size = metrics.cover_size;
        let info_width = (area.width() - cover_size - metrics.spacing * 2.0).max(220.0);
        let cover_rect = Rect::from_min_size(area.min, Vec2::splat(cover_size));
        {
            let mut column = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(cover_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            self.draw_cover(&mut column, cover_rect);
        }
        let info_x = cover_rect.max.x + metrics.spacing;
        let info_rect = Rect::from_min_size(
            Pos2::new(info_x, area.min.y),
            Vec2::new(info_width, area.height()),
        );
        self.draw_info_column(ui, info_rect, metrics);
    }

    /// Компоновка узкого окна: всё сверху вниз.
    fn draw_narrow(&mut self, ui: &mut Ui, area: Rect, metrics: &LayoutMetrics) {
        let cover_size = metrics.cover_size.min(area.width());
        let cover_rect = Rect::from_min_size(area.min, Vec2::splat(cover_size));
        {
            let mut column = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(cover_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            self.draw_cover(&mut column, cover_rect);
        }
        let info_rect = Rect::from_min_size(
            Pos2::new(area.min.x, cover_rect.max.y + metrics.spacing),
            Vec2::new(area.width(), area.height() - cover_size - metrics.spacing),
        );
        self.draw_info_column(ui, info_rect, metrics);
    }

    /// Правая колонка: информация, визуализация, транспорт, статус.
    ///
    /// Блоки размещаются по явным прямоугольникам: так композиция не
    /// «прыгает» при изменении размера окна, а вертикальный ритм
    /// остаётся одинаковым.
    fn draw_info_column(&mut self, ui: &mut Ui, area: Rect, metrics: &LayoutMetrics) {
        let compact = matches!(metrics.cover_size, size if size < 260.0);
        let info_height = if compact { 96.0 } else { 118.0 };
        let transport_height = if compact { 118.0 } else { 132.0 };
        let footer_height = 26.0;
        let gap = 16.0;
        // Визуализация занимает свободное место колонки: волна — заметный
        // элемент композиции, а не тонкая полоска.
        let viz_height = (area.height()
            - info_height
            - transport_height
            - footer_height
            - gap * 2.0)
            .clamp(if compact { 84.0 } else { 104.0 }, if compact { 150.0 } else { 240.0 });

        let info_rect = Rect::from_min_size(area.min, Vec2::new(area.width(), info_height));
        let viz_rect = Rect::from_min_size(
            Pos2::new(area.min.x, info_rect.max.y + gap),
            Vec2::new(area.width(), viz_height),
        );
        let transport_rect = Rect::from_min_size(
            Pos2::new(area.min.x, viz_rect.max.y + gap),
            Vec2::new(area.width(), transport_height),
        );
        let footer_rect = Rect::from_min_size(
            Pos2::new(area.min.x, area.max.y - footer_height),
            Vec2::new(area.width(), footer_height),
        );

        {
            let mut column = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(info_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            self.draw_info(&mut column, info_rect);
        }
        {
            let mut column = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(viz_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            self.draw_viz(&mut column, viz_rect, metrics);
        }
        {
            let mut column = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(transport_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            self.draw_transport(&mut column, transport_rect, metrics);
        }
        {
            let mut column = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(footer_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            self.draw_footer(&mut column, footer_rect);
        }
    }

    /// Обложка: карточка, сегментированный контур, ореол, кольцо с засечками.
    fn draw_cover(&mut self, ui: &mut Ui, rect: Rect) {
        let painter = ui.painter();
        let palette = self.palette;
        let playing = self.engine.state() == PlayerState::Playing;

        // Ореол за карточкой — мягкий свет изнутри композиции.
        render::halo(
            painter,
            rect.center(),
            rect.width() * 0.62,
            palette.accent,
            if playing { 1.0 } else { 0.5 },
        );

        // Кольцо с засечками — позади карточки, как HUD-декор.
        let ring_radius = rect.width() * 0.58;
        render::ring_marks(
            painter,
            rect.center(),
            ring_radius,
            Color32::from_rgba_unmultiplied(
                palette.accent_secondary.r(),
                palette.accent_secondary.g(),
                palette.accent_secondary.b(),
                if playing { 0xB0 } else { 0x70 },
            ),
            self.elapsed * 0.25,
        );

        render::panel(painter, rect, 18.0, &palette);
        if let Some(texture) = &self.cover_texture {
            let mut clipped = painter.clone();
            clipped.set_clip_rect(rect.shrink(2.0));
            clipped.image(
                texture.id(),
                rect.shrink(2.0),
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            // Плейсхолдер: диск в кольце — спокойный, без фиктивных данных.
            let center = rect.center();
            let radius = rect.width() * 0.22;
            painter.circle_stroke(center, radius, Stroke::new(1.5, palette.border));
            painter.circle_filled(center, radius * 0.34, palette.surface_alt);
            icons::draw(painter, center, radius * 1.2, Icon::Disc, palette.text_muted);
        }

        let glow = if playing { 1.0 } else { 0.45 };
        render::glow_rect(painter, rect, 18.0, palette.accent, glow);
        // Сегментированный неоновый контур: контур деликатный, с разрывами.
        render::dashed_outline(
            painter,
            rect.shrink(1.0),
            18.0,
            palette.accent,
            1.6,
            26.0,
            12.0,
        );
    }

    /// Блок информации: название, исполнитель, альбом.
    fn draw_info(&mut self, ui: &mut Ui, rect: Rect) {
        let palette = self.palette;
        let painter = ui.painter();
        // HUD-строка: имя приложения слева, состояние справа.
        painter.text(
            Pos2::new(rect.left() + 2.0, rect.top() + 12.0),
            egui::Align2::LEFT_BOTTOM,
            "SATORIA",
            FontId { size: 13.0, family: FontFamily::Monospace },
            palette.accent,
        );
        painter.text(
            Pos2::new(rect.right() - 2.0, rect.top() + 12.0),
            egui::Align2::RIGHT_BOTTOM,
            self.engine.state().label().to_uppercase(),
            FontId { size: 11.0, family: FontFamily::Monospace },
            palette.text_muted,
        );

        let title = if self.now_playing.title.is_empty() {
            "Ничего не играет"
        } else {
            &self.now_playing.title
        };
        let title_color = if self.now_playing.title.is_empty() {
            palette.text_muted
        } else {
            palette.text
        };
        painter.text(
            Pos2::new(rect.left() + 2.0, rect.top() + 62.0),
            egui::Align2::LEFT_BOTTOM,
            title,
            FontId { size: 34.0, family: FontFamily::Monospace },
            title_color,
        );

        let mut subtitle = String::new();
        if !self.now_playing.artist.is_empty() {
            subtitle.push_str(&self.now_playing.artist);
        }
        if !self.now_playing.album.is_empty() {
            if !subtitle.is_empty() {
                subtitle.push_str("  ·  ");
            }
            subtitle.push_str(&self.now_playing.album);
        }
        if !subtitle.is_empty() {
            painter.text(
                Pos2::new(rect.left() + 2.0, rect.top() + 88.0),
                egui::Align2::LEFT_BOTTOM,
                subtitle,
                FontId::proportional(15.0),
                palette.text_muted,
            );
        }
    }

    /// Область визуализации и полоса прогресса.
    fn draw_viz(&mut self, ui: &mut Ui, rect: Rect, metrics: &LayoutMetrics) {
        let palette = self.palette;
        let frame = self.engine.analysis();
        let label_height = 18.0;
        let panel_rect = Rect::from_min_size(
            rect.min,
            Vec2::new(rect.width(), (rect.height() - label_height).max(40.0)),
        );
        let painter = ui.painter();
        render::panel(painter, panel_rect, 12.0, &palette);

        let inner = panel_rect.shrink(12.0);
        let id = ui.scope_id().with("viz");
        let response = ui.interact(panel_rect, id, Sense::click_and_drag());
        match self.viz_mode {
            VizMode::Waveform => {
                let progress = self.progress_ratio();
                viz::draw_waveform(painter, inner, &frame, progress, &palette);
            }
            VizMode::Spectrum => {
                let bands = self.quality.spectrum_bands(metrics.spectrum_bands);
                viz::draw_spectrum(painter, inner, &frame, bands, &palette);
            }
            VizMode::Pulse => {
                viz::draw_pulse(painter, inner, self.elapsed, frame.energy, &palette);
            }
        }

        let progress = self.progress_ratio();
        let bar = Rect::from_min_size(
            Pos2::new(inner.left(), inner.bottom() - 2.0),
            Vec2::new(inner.width() * progress, 2.0),
        );
        painter.rect_filled(bar, CornerRadius::ZERO, palette.accent);

        if response.clicked() || response.dragged() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let ratio = ((pointer.x - inner.left()) / inner.width()).clamp(0.0, 1.0);
                let position = self.now_playing.duration.mul_f32(ratio);
                self.engine.seek(position);
            }
        }

        let label_y = panel_rect.max.y + label_height - 4.0;
        painter.text(
            Pos2::new(rect.left() + 4.0, label_y),
            egui::Align2::LEFT_BOTTOM,
            format_time(self.engine.position()),
            FontId { size: 12.0, family: FontFamily::Monospace },
            palette.text_muted,
        );
        painter.text(
            Pos2::new(rect.right() - 4.0, label_y),
            egui::Align2::RIGHT_BOTTOM,
            format_time(self.now_playing.duration),
            FontId { size: 12.0, family: FontFamily::Monospace },
            palette.text_muted,
        );
    }

    /// Доля прослушанного.
    fn progress_ratio(&self) -> f32 {
        let duration = self.now_playing.duration.as_secs_f32();
        if duration <= 0.0 {
            return 0.0;
        }
        (self.engine.position().as_secs_f32() / duration).clamp(0.0, 1.0)
    }

    /// Панель управления воспроизведением.
    fn draw_transport(&mut self, ui: &mut Ui, rect: Rect, metrics: &LayoutMetrics) {
        let palette = self.palette;
        let playing = self.engine.state() == PlayerState::Playing;

        // Первый ряд: перемешивание, назад, воспроизведение, вперёд, повтор.
        let row_height = 54.0;
        let row = Rect::from_min_size(rect.min, Vec2::new(rect.width(), row_height));
        let center = row.center();
        let play_size = 50.0;
        let side_size = 30.0;
        let far_size = 26.0;
        let gap = 14.0;
        let side_offset = play_size * 0.5 + gap + side_size * 0.5;
        let far_offset = side_offset + gap + far_size * 0.5;

        if icon_at(
            ui,
            Rect::from_center_size(
                Pos2::new(center.x - far_offset, center.y),
                Vec2::splat(far_size),
            ),
            ui.scope_id().with("shuffle"),
            Icon::Shuffle,
            far_size,
            &palette,
            false,
        )
        .clicked()
        {
            self.status = Some("Перемешивание появится в задаче 003".to_string());
        }
        if icon_at(
            ui,
            Rect::from_center_size(
                Pos2::new(center.x - side_offset, center.y),
                Vec2::splat(side_size),
            ),
            ui.scope_id().with("previous"),
            Icon::Previous,
            side_size,
            &palette,
            false,
        )
        .clicked()
        {
            self.status = Some("Переключение треков появится в задаче 003".to_string());
        }
        if play_at(
            ui,
            Rect::from_center_size(center, Vec2::splat(play_size)),
            ui.scope_id().with("play"),
            playing,
            play_size,
            &palette,
        )
        .clicked()
        {
            self.engine.toggle();
        }
        if icon_at(
            ui,
            Rect::from_center_size(
                Pos2::new(center.x + side_offset, center.y),
                Vec2::splat(side_size),
            ),
            ui.scope_id().with("next"),
            Icon::Next,
            side_size,
            &palette,
            false,
        )
        .clicked()
        {
            self.status = Some("Переключение треков появится в задаче 003".to_string());
        }
        if icon_at(
            ui,
            Rect::from_center_size(
                Pos2::new(center.x + far_offset, center.y),
                Vec2::splat(far_size),
            ),
            ui.scope_id().with("repeat"),
            Icon::Repeat,
            far_size,
            &palette,
            false,
        )
        .clicked()
        {
            self.status = Some("Повтор появится в задаче 003".to_string());
        }

        // Второй ряд: громкость и скорость — группой по центру колонки.
        let volume_row = Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + row_height),
            Vec2::new(rect.width(), 26.0),
        );
        let slider_width = if metrics.show_speed_control { 150.0 } else { 220.0 };
        let speed_width = if metrics.show_speed_control { 150.0 } else { 0.0 };
        let group_width = 24.0 + 8.0 + slider_width
            + if metrics.show_speed_control { 20.0 + speed_width } else { 0.0 };
        let group_x = volume_row.center().x - group_width * 0.5;
        let mut volume = self.engine.volume();
        let muted = volume <= 0.001;
        if icon_at(
            ui,
            Rect::from_min_size(Pos2::new(group_x, volume_row.min.y), Vec2::splat(24.0)),
            ui.scope_id().with("mute"),
            if muted { Icon::VolumeMuted } else { Icon::Volume },
            24.0,
            &palette,
            muted,
        )
        .clicked()
        {
            self.engine.set_volume(if muted { 0.8 } else { 0.0 });
        }
        let slider_rect = Rect::from_min_size(
            Pos2::new(group_x + 32.0, volume_row.min.y),
            Vec2::new(slider_width, 24.0),
        );
        {
            let mut row_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(slider_rect)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            row_ui.add(egui::Slider::new(&mut volume, 0.0..=1.0).show_value(false));
        }
        self.engine.set_volume(volume);

        if metrics.show_speed_control {
            let speed_rect = Rect::from_min_size(
                Pos2::new(slider_rect.max.x + 20.0, volume_row.min.y),
                Vec2::new(150.0, 24.0),
            );
            let mut speed = self.engine.speed();
            let mut changed = false;
            {
                let mut row_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(speed_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                changed = row_ui
                    .add(
                        egui::Slider::new(&mut speed, 0.5..=2.0)
                            .text("")
                            .show_value(false),
                    )
                    .changed();
            }
            let painter = ui.painter();
            painter.text(
                Pos2::new(speed_rect.max.x + 10.0, volume_row.center().y),
                egui::Align2::LEFT_CENTER,
                format!("скорость {:.2}", speed),
                FontId { size: 11.0, family: FontFamily::Monospace },
                palette.text_muted,
            );
            if changed {
                self.engine.set_speed(speed);
            }
        }

        // Третий ряд: режим визуализации и тема.
        let mode_row = Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + row_height + 30.0),
            Vec2::new(rect.width(), 28.0),
        );
        let mode_size = 26.0;
        let mode_gap = 8.0;
        let modes = [
            (Icon::Wave, VizMode::Waveform),
            (Icon::Spectrum, VizMode::Spectrum),
            (Icon::Pulse, VizMode::Pulse),
        ];
        let total = modes.len() as f32 * mode_size + (modes.len() as f32 - 1.0) * mode_gap + 34.0;
        let mut x = mode_row.center().x - total * 0.5;
        for (index, (icon, mode)) in modes.into_iter().enumerate() {
            let target = Rect::from_min_size(Pos2::new(x, mode_row.min.y), Vec2::splat(mode_size));
            if icon_at(
                ui,
                target,
                ui.scope_id().with(format!("viz-mode-{index}")),
                icon,
                mode_size,
                &palette,
                self.viz_mode == mode,
            )
            .clicked()
            {
                self.viz_mode = mode;
            }
            x += mode_size + mode_gap;
        }
        if icon_at(
            ui,
            Rect::from_min_size(Pos2::new(x + 8.0, mode_row.min.y), Vec2::splat(mode_size)),
            ui.scope_id().with("theme"),
            Icon::Palette,
            mode_size,
            &palette,
            self.theme_from_cover,
        )
        .clicked()
        {
            self.theme_from_cover = !self.theme_from_cover;
            if self.theme_from_cover {
                self.apply_cover_accent();
            } else {
                self.palette = Palette::for_theme(self.theme);
            }
        }
    }

    /// Нижняя строка: статус, настройки, открытие файла.
    fn draw_footer(&mut self, ui: &mut Ui, rect: Rect) {
        let palette = self.palette;
        let painter = ui.painter();
        let message = self
            .status
            .clone()
            .or_else(|| self.engine.error().map(|e| e.to_string()));
        if let Some(message) = message {
            painter.text(
                Pos2::new(rect.left() + 4.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                message,
                FontId::proportional(12.0),
                palette.accent_secondary,
            );
        } else if let Some(device) = self.engine.device_name() {
            painter.text(
                Pos2::new(rect.left() + 4.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                format!("устройство: {device}"),
                FontId { size: 11.0, family: FontFamily::Monospace },
                palette.text_muted,
            );
        }
        let button_size = 24.0;
        let folder_rect = Rect::from_min_size(
            Pos2::new(rect.right() - button_size - 4.0, rect.center().y - button_size * 0.5),
            Vec2::splat(button_size),
        );
        // Ручной ввод пути — запасной путь, если системный диалог недоступен.
        let input_rect = Rect::from_min_size(
            Pos2::new(folder_rect.left() - 300.0, rect.center().y - 12.0),
            Vec2::new(220.0, 24.0),
        );
        {
            let mut input_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(input_rect)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            input_ui.add(
                egui::TextEdit::singleline(&mut self.manual_path)
                    .hint_text("путь к файлу")
                    .desired_width(220.0),
            );
        }
        let open_rect = Rect::from_min_size(
            Pos2::new(input_rect.left() - 74.0, rect.center().y - 12.0),
            Vec2::new(68.0, 24.0),
        );
        let open_id = ui.scope_id().with("open-manual");
        let open_response = ui.interact(open_rect, open_id, Sense::click());
        let painter = ui.painter();
        if open_response.hovered() {
            painter.rect_filled(open_rect, CornerRadius::same(6), palette.surface_alt);
        }
        painter.rect_stroke(
            open_rect,
            CornerRadius::same(6),
            Stroke::new(1.0, palette.border),
            egui::StrokeKind::Inside,
        );
        painter.text(
            open_rect.center(),
            egui::Align2::CENTER_CENTER,
            "Открыть",
            FontId::proportional(12.0),
            palette.text_muted,
        );
        if open_response.clicked() {
            let path = self.manual_path.trim().to_string();
            if path.is_empty() {
                self.status = Some("Введите путь к файлу".to_string());
            } else {
                self.pending_file = Some(PathBuf::from(path));
            }
        }
        if icon_at(ui, folder_rect, ui.scope_id().with("open"), Icon::Folder, button_size, &palette, false)
            .clicked()
        {
            self.open_file_dialog();
        }
        let settings_rect = Rect::from_min_size(
            Pos2::new(
                folder_rect.left() - 86.0,
                rect.center().y - 12.0,
            ),
            Vec2::new(82.0, 24.0),
        );
        let settings_id = ui.scope_id().with("settings");
        let settings_response = ui.interact(settings_rect, settings_id, Sense::click());
        let painter = ui.painter();
        if settings_response.hovered() {
            painter.rect_filled(
                settings_rect,
                CornerRadius::same(6),
                palette.surface_alt,
            );
        }
        painter.rect_stroke(
            settings_rect,
            CornerRadius::same(6),
            Stroke::new(1.0, palette.border),
            egui::StrokeKind::Inside,
        );
        painter.text(
            settings_rect.center(),
            egui::Align2::CENTER_CENTER,
            "Настройки",
            FontId::proportional(12.0),
            palette.text_muted,
        );
        if settings_response.clicked() {
            self.show_settings = !self.show_settings;
        }
        if self.show_settings {
            self.draw_settings(ui);
        }
    }

    /// Панель настроек: тема, анимация, качество.
    fn draw_settings(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        let mut frame = egui::Frame::popup(ui.style());
        frame.fill = palette.surface_alt;
        frame.stroke = egui::Stroke::new(1.0, palette.border);
        frame.show(ui, |ui| {
            ui.label(
                egui::RichText::new("Настройки")
                    .font(FontId::proportional(16.0))
                    .family(FontFamily::Monospace)
                    .color(palette.text),
            );
            ui.horizontal(|ui| {
                ui.label("Тема");
                for kind in ThemeKind::ALL {
                    let selected = !self.theme_from_cover && self.theme == kind;
                    if ui.selectable_label(selected, kind.label()).clicked() {
                        self.theme = kind;
                        self.theme_from_cover = false;
                        self.palette = Palette::for_theme(kind);
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.reduce_motion, "Уменьшить анимацию");
                ui.label(
                    egui::RichText::new(format!("качество: {:?}", self.quality))
                        .font(FontId::proportional(11.0))
                        .family(FontFamily::Monospace)
                        .color(palette.text_muted),
                );
            });
        });
    }

    /// Диалог выбора файла.
    fn open_file_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Аудио", &["mp3", "flac", "ogg", "m4a", "wav", "aac"])
            .pick_file()
        {
            self.pending_file = Some(path);
        }
    }
}

impl eframe::App for SatoriaApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.25);
        self.last_frame = now;
        self.elapsed += dt;
        self.update_quality(dt);

        // Декоративный слой: плотность зависит от площади окна и качества.
        if !self.reduce_motion {
            let rect = self.last_rect;
            let area = (rect.width() * rect.height()) / 26_000.0;
            let capacity = (area * self.quality.particle_factor()).clamp(12.0, 90.0) as usize;
            self.particles.set_capacity(capacity);
            let energy = self.engine.analysis().energy;
            self.particles.update(dt, rect, energy);
        }

        if let Some(path) = self.pending_file.take() {
            let ctx = ui.ctx().clone();
            self.open_path(&ctx, &path);
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.draw_main(ui));

        // Лёгкость: перерисовка только когда что-то меняется.
        if self.engine.state() == PlayerState::Playing && !self.reduce_motion {
            let interval = Duration::from_secs_f32(1.0 / self.quality.target_fps());
            ui.ctx().request_repaint_after(interval);
        }
    }
}

/// Кнопка-иконка в заданном прямоугольнике.
fn icon_at(
    ui: &mut Ui,
    rect: Rect,
    id: egui::Id,
    icon: Icon,
    size: f32,
    palette: &Palette,
    active: bool,
) -> egui::Response {
    let painter = ui.painter();
    let response = ui.interact(rect, id, Sense::click());
    let color = if active {
        palette.accent
    } else if response.hovered() {
        palette.text
    } else {
        palette.text_muted
    };
    if active || response.hovered() {
        painter.circle_filled(rect.center(), size * 0.5, palette.surface_alt);
    }
    icons::draw(painter, rect.center(), size * 0.48, icon, color);
    response
}

/// Кнопка воспроизведения: крупный круг с акцентом.
fn play_at(
    ui: &mut Ui,
    rect: Rect,
    id: egui::Id,
    playing: bool,
    size: f32,
    palette: &Palette,
) -> egui::Response {
    let painter = ui.painter();
    let response = ui.interact(rect, id, Sense::click());
    let color = if playing { palette.accent } else { palette.text };
    if response.hovered() {
        render::glow_circle(painter, rect.center(), size * 0.5, palette.accent, 0.8);
    }
    painter.circle_filled(rect.center(), size * 0.44, palette.surface_alt);
    painter.circle_stroke(
        rect.center(),
        size * 0.44,
        Stroke::new(1.4, palette.accent),
    );
    icons::draw(
        painter,
        rect.center(),
        size * 0.34,
        if playing { Icon::Pause } else { Icon::Play },
        color,
    );
    response
}

/// Установить шрифты интерфейса.
///
/// Заголовки и HUD-подписи — Jura (технологичный, с кириллицей), основной
/// текст — Manrope. Rajdhani из интервью не подошёл: в нём нет кириллицы,
/// а интерфейс русский (см. docs/spec/002-visual-core.md).
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "jura".to_owned(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/Jura[wght].ttf"
        ))),
    );
    fonts.font_data.insert(
        "manrope".to_owned(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/Manrope[wght].ttf"
        ))),
    );
    fonts.families.insert(
        egui::FontFamily::Proportional,
        vec!["manrope".to_owned(), "jura".to_owned()],
    );
    fonts.families.insert(
        egui::FontFamily::Monospace,
        vec!["jura".to_owned()],
    );
    ctx.set_fonts(fonts);
}

/// Тёмная тема egui: фон приложения задаёт сам интерфейс.
fn dark_visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(theme::SOFT_WHITE);
    visuals.panel_fill = theme::VOID_BLACK;
    visuals.window_fill = theme::DARK_GRAPHITE;
    visuals.extreme_bg_color = theme::VOID_BLACK;
    visuals.faint_bg_color = theme::DARK_GRAPHITE;
    visuals.window_stroke = Stroke::new(1.0, theme::MUTED_GRAY.gamma_multiply(0.35));
    visuals.selection.bg_fill = theme::NEON_PINK.gamma_multiply(0.35);
    visuals.hyperlink_color = theme::CYBER_VIOLET;
    visuals
}

/// Формат времени «мм:сс».
pub fn format_time(duration: Duration) -> String {
    let total = duration.as_secs();
    format!("{:02}:{:02}", total / 60, total % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_is_formatted_as_minutes_and_seconds() {
        assert_eq!(format_time(Duration::from_secs(0)), "00:00");
        assert_eq!(format_time(Duration::from_secs(65)), "01:05");
        assert_eq!(format_time(Duration::from_secs(3600)), "60:00");
    }
}
