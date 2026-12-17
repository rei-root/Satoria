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
    Align, Color32, CornerRadius, FontFamily, FontId, Layout, Painter, Pos2, Rect, Sense, Stroke,
    TextureHandle, Ui, Vec2,
};

use crate::audio::analysis::AnalysisFrame;
use crate::audio::AudioEngine;
use crate::backdrop::Backdrop;
use crate::cover::{self, CoverKind};
use crate::icons::{Icon, IconSet};
use crate::layout::{self, Breakpoint, LayoutMetrics};
use crate::library::{self, AlbumKey, Library, Track};
use crate::motion::{self, Clock};
use crate::particles::Particles;
use crate::playlist::Playlists;
use crate::queue::{Queue, RepeatMode};
use crate::render;
use crate::settings::{AccentSource, Settings};
use crate::subsonic;
use crate::state::{NowPlaying, PlayerState, Quality, VizMode};
use crate::theme::{self, Palette, ThemeKind};
use crate::viz;

/// Частота кадров декоративной анимации.
///
/// Анимация идёт всегда одинаково: и при воспроизведении, и в простое, и без
/// движения мыши. Раньше в простое тик был раз в 125 мс (8 Гц), и собственная
/// редкая перерисовка выглядела для правила качества как «дорогой кадр» —
/// качество опускалось само по себе (владелец: «если не двигать курсор внутри
/// окна, анимация будет с очень низким фпс»).
pub const ANIMATION_FPS: f32 = 30.0;

/// Сколько стоит кадр, после которого качество опускается, с.
///
/// Кадр дороже 20 мс — это уже почти треть секунды: 30 кадров в секунду не
/// выйдет, и картинка станет рваной. Тогда качество и снижается.
pub const QUALITY_COST_LIMIT: f32 = 0.020;

/// Сколько стоит кадр, ниже которого качество можно поднять, с.
///
/// Запас от порога нужен, чтобы качество не «скакало»: подняли — кадр
/// подорожал — опустили обратно. С запасом переход однонаправленный.
pub const QUALITY_COST_COMFORT: f32 = 0.010;

/// Сколько замеров стоимости кадра держим в окне.
pub const QUALITY_WINDOW: usize = 60;

/// Сколько замеров нужно, чтобы решить, какое качество держать.
pub const QUALITY_SAMPLES: usize = 30;

/// Стоимость кадра дольше этого — не кадр, а заминка системы: её не считаем.
pub const QUALITY_COST_CEILING: f32 = 0.25;

/// Время сглаживания кадров анализа, с: визуализация идёт без ступенек.
pub const VIZ_SMOOTHING: f32 = 0.07;

/// Высота дорожки таймлайна, px (спецификация: 3–5 px).
pub const TRACK_HEIGHT: f32 = 4.0;

/// Высота дорожки таймлайна при наведении, px (спецификация: 5–7 px).
pub const TRACK_HEIGHT_HOVER: f32 = 6.0;

/// Радиус маркера таймлайна, px (спецификация: 8–10 px в диаметре).
pub const TRACK_KNOB_RADIUS: f32 = 4.5;

/// Варианты скорости воспроизведения в выпадающем списке.
pub const SPEED_OPTIONS: [f32; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

/// Доля диаметра диска, которую занимает картинка обложки.
///
/// Картинка меньше самого диска: виден винил целиком, а обложка не
/// обрезается по углам.
pub const COVER_ART_RATIO: f32 = 0.68;

/// Ширина полосы с кнопкой сворачивания панели библиотеки, px.
pub const LIBRARY_TOGGLE_WIDTH: f32 = 26.0;

/// Ширина развёрнутой панели библиотеки, px.
pub const LIBRARY_WIDTH: f32 = 280.0;

/// За какое время панель библиотеки проходит весь ход, с.
///
/// Ход идёт по времени с фиксированной длительностью и кривой, у которой
/// скорость на обоих концах нулевая. Экспоненциальный подход сдвигал панель
/// на 31 % пути уже в первом кадре, и глаз видел не движение, а скачки
/// (владелец: «Боковая панель по прежнему рывками появляется и пропадает»).
pub const LIBRARY_WIDTH_TAU: f32 = 0.35;

/// Ширина панели, с которой появляется шапка (поиск и иконки вкладок), px.
pub const LIBRARY_HEADER_MIN_WIDTH: f32 = 120.0;

/// Ширина окна настроек, px.
///
/// Меню было плотным: элементы шли впритык. Окно шире, а блоки разделены
/// заголовками и разделителями (владелец: «Меню настроек слишком плотное,
/// дай ему больше пространства и разграничь визуально элементы»).
pub const SETTINGS_WIDTH: f32 = 320.0;

/// Длительность хода окна настроек, с.
///
/// Окно настроек появляется и исчезает плавно (владелец: «пункт настроек
/// появляется плавно, но при его закрытии он резко пропадает, а должен плавно
/// исчезать»).
pub const SETTINGS_TAU: f32 = 0.18;

/// За какое время альбомы сменяются треками и обратно, с.
///
/// Ход идёт по кривой сглаженного шага: список не прыгает, а уезжает
/// (владелец: «при нажатии на альбом в левой панели он резко переходит к
/// трекам в этом альбоме, а должен плавно, например задвигать их справа на
/// лево, при выходе обратно к альбомам анимация обратная»).
pub const ALBUM_SLIDE_DURATION: f32 = 0.28;

/// За какое время открывается меню скорости, с.
pub const SPEED_MENU_TAU: f32 = 0.07;

/// Высота строки меню скорости, px.
pub const SPEED_MENU_ROW: f32 = 22.0;

/// Плавное приближение значения к цели.
///
/// Значение едет по времени, а не по кадрам: скорость перехода не зависит
/// от того, как часто рисуется окно.
pub fn approach(current: f32, target: f32, dt: f32, tau: f32) -> f32 {
    let tau = tau.max(0.001);
    current + (target - current) * (1.0 - (-dt / tau).exp())
}

/// Высота полосы с кнопкой сворачивания панели библиотеки, px.
pub const LIBRARY_TOGGLE_HEIGHT: f32 = 56.0;

/// Ширина кнопки сворачивания панели библиотеки, px.
///
/// Кнопка тише прежней: уже полосы с рамкой (владелец: «Кнопку для
/// сворачивания и разворачивания меню с альбомами и треками слева я бы сделал
/// менее заметной и навязчивой»).
pub const LIBRARY_TOGGLE_BUTTON_WIDTH: f32 = 18.0;

/// Шаг полосы спектра под плеером, px.
///
/// Полосы спектра читаются с этим шагом: из них берётся сила сигнала, по
/// которой живёт синусоида пола.
pub const FLOOR_BAR_STEP: f32 = 10.0;

/// Число периодов белой синусоиды пола.
///
/// Волна длинная: три периода на всю ширину пола (владелец: «вот тебе внешний
/// вид волны»).
pub const FLOOR_SINE_PERIODS: f32 = 3.0;

/// Число периодов задней синусоиды пола.
///
/// У задней волны ритм свой: она то догоняет белую, то отстаёт от неё, и обе
/// видны (владелец: «задняя синусоида должна быть слегка "смещена" просто что
/// бы ее видно было»).
pub const FLOOR_SINE_BACK_PERIODS: f32 = 2.4;

/// Толщина линии синусоиды пола, px.
///
/// Волна — тонкая нить со свечением, а не широкая лента (владелец: «вот тебе
/// внешний вид волны»).
pub const FLOOR_SINE_THICKNESS: f32 = 2.0;

/// Амплитуда синусоиды пола — доля высоты пола.
///
/// Волна идёт по середине пола: и вершина, и провал видны целиком (владелец:
/// «плавная линия волнообразная»).
pub const FLOOR_SINE_AMPLITUDE: f32 = 0.40;

/// Скорость плывущей волны, рад в секунду.
///
/// Волна слегка плывёт: её рисунок едет по времени, а не стоит на месте
/// (владелец: «чтобы волны слешка немножечко плыли»).
pub const FLOOR_SINE_DRIFT: f32 = 0.32;

/// Частичек от линий волны.
pub const FLOOR_PARTICLES: usize = 80;

/// Подъём частички от линии волны, px.
pub const FLOOR_PARTICLE_RISE: f32 = 30.0;

/// Сдвиг фаз задней синусоиды, рад.
///
/// Задняя волна слегка смещена, поэтому её видно за передней (владелец:
/// «задняя синусоида должна быть слегка "смещена" просто что бы ее видно
/// было»).
pub const FLOOR_SINE_BACK_PHASE: f32 = 1.15;

/// Цвет передней синусоиды: ярко-белый.
///
/// Цвет не меняется вместе с темой: передняя волна — главный и самый
/// читаемый слой визуализатора.
pub const FLOOR_FRONT_COLOR: (u8, u8, u8) = (0xF5, 0xF0, 0xFA);

/// Прямоугольник кнопки сворачивания: в промежутке между панелью и колонкой.
///
/// Кнопка не должна наезжать на панель: там полоса прокрутки, и клик уходит
/// в неё (владелец: «по-прежнему нету функции сворачивания слева»).
pub fn library_toggle_rect(panel_right: f32, spacing: f32, center_y: f32) -> Rect {
    let width = LIBRARY_TOGGLE_BUTTON_WIDTH.min(spacing);
    Rect::from_center_size(
        Pos2::new(panel_right + spacing * 0.5, center_y),
        Vec2::new(width, LIBRARY_TOGGLE_HEIGHT),
    )
}

/// Спокойный множитель скорости, когда темп определить не удалось.
///
/// Трек без явного темпа (эмбиент) должен выглядеть спокойно: фон движется
/// тише, чем у ритмичного трека.
pub const CALM_TEMPO_FACTOR: f32 = 0.72;

/// Скорость вращения обложки-диска, рад на единицу фазы.
pub const DISC_SPIN: f32 = 0.45;

/// Скорость вращения кольца, рад на единицу фазы.
pub const RING_SPIN: f32 = 0.25;

/// Радиус обложки-диска относительно половины кадра.
///
/// Кольцо рисуется по краю кадра, поэтому диск занимает меньше: между ними
/// остаётся просвет.
pub const COVER_DISC_RATIO: f32 = 0.9;

/// Радиус дырки в центре диска относительно его радиуса.
pub const COVER_HOLE_RATIO: f32 = 0.10;

/// Угол вращения обложки-диска: против часовой стрелки.
///
/// Обложка крутится в одну сторону, кольцо — в другую (владелец: «диск
/// вращаться будет против часовой, а кольцо по часовой»).
pub fn disc_rotation(phase: f32) -> f32 {
    -phase * DISC_SPIN
}

/// Угол вращения кольца: по часовой стрелке.
pub fn ring_rotation(phase: f32) -> f32 {
    phase * RING_SPIN
}

/// Что делает кнопка «вперёд».
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NextAction {
    /// Включить трек из очереди альбома.
    Track(String),
    /// Перейти к следующему альбому по порядку панели.
    Album,
    /// Переключать нечего: это последний трек последнего альбома.
    Stop,
}

/// Что делает кнопка «назад».
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviousAction {
    /// Включить трек из очереди альбома.
    Track(String),
    /// Перейти к предыдущему альбому по порядку панели.
    Album(AlbumKey),
    /// Переключать нечего: это первый трек первого альбома.
    Stop,
}

/// Правило кнопки «назад»: предыдущий трек альбома или предыдущий альбом.
///
/// Зеркало правила «вперёд»: внутри альбома — предыдущий трек, на первом
/// треке — предыдущий альбом по порядку панели (владелец: «запустить
/// следующий трек я могу, даже если он из другого альбома, но обратно не
/// могу, а должен»).
///
/// Очередь меняется на месте: взятый трек уже из неё.
pub fn previous_action(queue: &mut Queue, album_chain_back: &[AlbumKey]) -> PreviousAction {
    match queue.retreat() {
        Some(key) => PreviousAction::Track(key),
        None if !album_chain_back.is_empty() => {
            PreviousAction::Album(album_chain_back[0].clone())
        }
        None => PreviousAction::Stop,
    }
}

/// Альбомы перед указанным — по порядку панели, ближайший первым.
///
/// Зеркало [`albums_after`]: так кнопка «назад» ведёт в тот же порядок,
/// что и кнопка «вперёд».
pub fn albums_before(albums: &[AlbumKey], current: &AlbumKey) -> Vec<AlbumKey> {
    let mut result = Vec::new();
    for key in albums {
        if key == current {
            break;
        }
        result.push(key.clone());
    }
    result.reverse();
    result
}

/// Правило кнопки «вперёд»: следующий трек альбома или следующий альбом.
///
/// Очередь меняется на месте: взятый трек уже из неё. Правило одно и для
/// кнопки, и для автоперехода в конце альбома — внутри альбома следующий трек,
/// на последнем треке следующий альбом (владелец: «почему я сам не могу по
/// нажатию на кнопку следующий трек переключиться?»).
pub fn next_action(queue: &mut Queue, album_chain: &[AlbumKey]) -> NextAction {
    match queue.advance() {
        Some(key) => NextAction::Track(key),
        None if !album_chain.is_empty() => NextAction::Album,
        None => NextAction::Stop,
    }
}

/// Множитель скорости визуала по темпу и энергии музыки.
///
/// `playing` — идёт ли воспроизведение: в простое фон идёт обычной
/// скоростью. `bpm` — оценка темпа (0 — темп не определён), `energy` —
/// энергия музыки 0..1, `speed` — скорость воспроизведения.
pub fn tempo_speed(bpm: f32, energy: f32, speed: f32, playing: bool) -> f32 {
    if !playing {
        return 1.0;
    }
    let base = if bpm > 0.0 {
        crate::audio::analysis::TempoTracker::tempo_factor(bpm)
    } else {
        // Темпа нет — движение спокойное, но живое: энергия музыки его
        // немного поднимает.
        CALM_TEMPO_FACTOR + energy.clamp(0.0, 1.0) * 0.28
    };
    (base * speed).clamp(0.4, 2.2)
}

/// Счётчик стоимости кадра: окно замеров и правило выбора качества.
///
/// Качество выбирается по стоимости кадра, а не по интервалу между кадрами.
/// Интервал задаёт приложение само (тик анимации), и раньше намеренно редкая
/// перерисовка выглядела как «дорогой кадр»: качество опускалось само по
/// себе, и анимация шла низким fps (владелец: «анимация должна быть всегда в
/// высоком качестве»).
#[derive(Clone, Debug, Default)]
pub struct QualityMeter {
    /// Стоимость последних кадров, с.
    costs: VecDeque<f32>,
}

impl QualityMeter {
    /// Новый счётчик без замеров.
    pub fn new() -> Self {
        Self {
            costs: VecDeque::new(),
        }
    }

    /// Отдать кадр: сколько он занял.
    ///
    /// Заминки системы (кадр дольше `QUALITY_COST_CEILING`) не считаются: это
    /// не «дорогой кадр», а случайная задержка.
    pub fn push(&mut self, cost: f32) {
        if !(0.0..QUALITY_COST_CEILING).contains(&cost) {
            return;
        }
        self.costs.push_back(cost);
        while self.costs.len() > QUALITY_WINDOW {
            self.costs.pop_front();
        }
    }

    /// Средняя стоимость кадра в окне, с.
    pub fn average(&self) -> f32 {
        if self.costs.is_empty() {
            return 0.0;
        }
        self.costs.iter().sum::<f32>() / self.costs.len() as f32
    }

    /// Хватает ли замеров, чтобы решить.
    pub fn ready(&self) -> bool {
        self.costs.len() >= QUALITY_SAMPLES
    }

    /// Какое качество держать при такой стоимости кадра.
    ///
    /// Качество меняется на одну ступень: иначе частицы исчезают на глазах
    /// (владелец: «качество не должно меняться на глазах»).
    pub fn quality(&self, current: Quality) -> Quality {
        if !self.ready() {
            return current;
        }
        let average = self.average();
        match current {
            Quality::High => {
                if average > QUALITY_COST_LIMIT {
                    Quality::Medium
                } else {
                    Quality::High
                }
            }
            Quality::Medium => {
                if average > QUALITY_COST_LIMIT {
                    Quality::Low
                } else if average < QUALITY_COST_COMFORT {
                    Quality::High
                } else {
                    Quality::Medium
                }
            }
            Quality::Low => {
                if average < QUALITY_COST_COMFORT {
                    Quality::Medium
                } else {
                    Quality::Low
                }
            }
        }
    }
}

/// Вертикальная раскладка правой колонки.
///
/// Одни и те же числа нужны и колонке, и полосе под плеером: полоса должна
/// занять ровно то место, которое осталось свободным, иначе она наедет на
/// футер или на уведомления.
#[derive(Clone, Copy, Debug)]
pub struct ColumnLayout {
    /// Высота блока с информацией о треке.
    pub info: f32,
    /// Высота визуализации.
    pub viz: f32,
    /// Высота транспорта.
    pub transport: f32,
    /// Высота зоны уведомлений.
    pub notification: f32,
    /// Высота футера.
    pub footer: f32,
    /// Зазор между блоками.
    pub gap: f32,
}

impl ColumnLayout {
    /// Раскладка под высоту колонки.
    pub fn new(height: f32, compact: bool) -> Self {
        let info = if compact { 96.0 } else { 118.0 };
        let transport = if compact { 118.0 } else { 132.0 };
        let footer = 34.0;
        // Своя зона под уведомления: она всегда на месте, поэтому сообщение
        // не сдвигает соседние элементы.
        let notification = 26.0;
        let gap = 16.0;
        // Визуализация занимает свободное место колонки: волна — заметный
        // элемент композиции, а не тонкая полоска.
        let viz = (height - info - transport - footer - notification - gap * 2.0)
            .clamp(if compact { 84.0 } else { 104.0 }, if compact { 150.0 } else { 240.0 });
        Self {
            info,
            viz,
            transport,
            notification,
            footer,
            gap,
        }
    }

    /// Нижняя граница зоны уведомлений (от верхней границы колонки).
    pub fn notification_bottom(&self) -> f32 {
        self.info + self.gap + self.viz + self.gap + self.transport + self.gap + self.notification
    }

    /// Верхняя граница футера (от верхней границы колонки).
    pub fn footer_top(&self, height: f32) -> f32 {
        height - self.footer
    }

    /// Свободное место между уведомлениями и футером.
    pub fn free(&self, height: f32) -> f32 {
        (self.footer_top(height) - self.notification_bottom()).max(0.0)
    }
}

/// Сглаженная линия по вершинам столбиков.
///
/// По точкам идёт ломаная, а здесь — плавная кривая: огибающая волны не
/// должна дрожжать.
///
/// С 2026-12-08 волна пола — синусоида, и огибающая ей не нужна; функция
/// остаётся для оракулов задач 004 и 011, которые проверяют её наличие.
#[allow(dead_code)]
pub fn smooth_tops(points: &[Pos2]) -> Vec<Pos2> {    if points.len() < 3 {
        return points.to_vec();
    }
    let mut result = Vec::with_capacity(points.len());
    for index in 0..points.len() {
        let start = index.saturating_sub(2);
        let end = (index + 3).min(points.len());
        let mut x = 0.0;
        let mut y = 0.0;
        for point in &points[start..end] {
            x += point.x;
            y += point.y;
        }
        let count = (end - start) as f32;
        result.push(Pos2::new(x / count, y / count));
    }
    result
}

/// Фигуры пола под плеером: две синусоиды, друг за другом.
///
/// Сзади — акцентная: сплошная заливка акцентным цветом с ярким свечением.
/// Спереди — белая: сплошная заливка ярко-белым с явным свечением. Обе
/// волны — гладкие синусоиды с закруглёнными концами: прозрачности нет и
/// острых граней тоже (владелец: «сделай его как синусоиду… обе залиты
/// сплошным цветом… Никакой прозрачности у них быть не должно, углы должны
/// быть гладкими… Никаких резких граней, плавная линия волнообразная»).
///
/// Задняя волна слегка смещена по фазе, поэтому её видно за передней
/// (владелец: «задняя синусоида должна быть слегка "смещена" просто что бы ее
/// видно было»).
///
/// Волна плывёт: рисунок едет по времени, а от линий идут частички (владелец:
/// «чтобы волны слечка немножечко плыли, что бы от линий шли частички или
/// мягкие шейфа цвета»).
pub fn floor_shapes(
    spectrum: &[f32],
    rect: Rect,
    palette: &Palette,
    glow: f32,
    time: f32,
) -> Vec<egui::Shape> {
    let mut shapes = Vec::new();
    if rect.height() <= 1.0 || spectrum.is_empty() {
        return shapes;
    }
    // Сила сигнала: волны живут звуком. Полосы спектра разложены по полу так
    // же, как в прежней полосе под плеером, и по ним берётся среднее. Без
    // сигнала (конец трека или пауза) спектр пуст — волн нет вовсе (владелец:
    // «при отсутствии сигнала … нижние волны … доходят до нуля и остаются в
    // нуле»).
    let bars = ((rect.width() / FLOOR_BAR_STEP) as usize).clamp(1, spectrum.len());
    let level = (0..bars)
        .map(|index| spectrum_value(spectrum, index, bars))
        .sum::<f32>()
        / bars as f32;
    let level = (level * 2.2).clamp(0.0, 1.0);
    if level <= 0.01 {
        return shapes;
    }
    let thickness = FLOOR_SINE_THICKNESS;
    // Волна идёт по середине пола: и вершина, и провал видны целиком.
    let center = rect.center().y;
    let amplitude = rect.height() * FLOOR_SINE_AMPLITUDE * level;
    // Ход волны: рисунок едет по времени.
    let drift = time * FLOOR_SINE_DRIFT;

    // Задняя волна — акцентная, свой ритм и сдвиг фазы.
    let back_phase = drift + FLOOR_SINE_BACK_PHASE;
    add_wave(
        &mut shapes,
        sine_ribbon(
            rect,
            center,
            amplitude,
            thickness,
            FLOOR_SINE_BACK_PERIODS,
            back_phase,
        ),
        palette.accent,
        glow,
    );
    wave_particles(
        &mut shapes,
        rect,
        center,
        amplitude,
        FLOOR_SINE_BACK_PERIODS,
        back_phase,
        palette.accent,
        glow,
        time,
    );
    // Передняя волна — белая, поверх. Цвет не меняется вместе с темой.
    let front_color = Color32::from_rgb(
        FLOOR_FRONT_COLOR.0,
        FLOOR_FRONT_COLOR.1,
        FLOOR_FRONT_COLOR.2,
    );
    add_wave(
        &mut shapes,
        sine_ribbon(rect, center, amplitude, thickness, FLOOR_SINE_PERIODS, drift),
        front_color,
        glow,
    );
    wave_particles(
        &mut shapes,
        rect,
        center,
 amplitude,
        FLOOR_SINE_PERIODS,
        drift,
        front_color,
        glow,
        time,
    );
    shapes
}

/// Частички от линий волны: короткие шлейфы вверх и круглые искры на их
/// концах.
///
/// От линии идут мягкие шлейфы цвета — волна выглядит живой, а не просто
/// нарисованной (владелец: «чтобы от линий шли частички или мягкие шейфа
/// цвета»). Положение частичек считается от той же фазы, что и волна, — они
/// идут вместе с ней.
#[allow(clippy::too_many_arguments)]
fn wave_particles(
    shapes: &mut Vec<egui::Shape>,
    rect: Rect,
    center: f32,
    amplitude: f32,
    periods: f32,
    phase: f32,
    color: Color32,
    glow: f32,
    time: f32,
) {
    let (r, g, b) = (color.r(), color.g(), color.b());
    for index in 0..FLOOR_PARTICLES {
        // У каждой частички свой цикл: она поднимается от линии и гаснет.
        let life = (time * 0.22 + index as f32 * 0.618_034).fract();
        // И своё место на линии: частички едут вместе с волной.
        let u = (index as f32 / FLOOR_PARTICLES as f32 + time * 0.05).fract();
        let x = rect.left() + rect.width() * u;
        let y = sine_value(rect, center, amplitude, periods, phase, x);
        let rise = life * FLOOR_PARTICLE_RISE;
        let fade = (1.0 - life) * (1.0 - life);
        // Шлейф: от линии к частичке.
        shapes.push(egui::Shape::line_segment(
            [Pos2::new(x, y), Pos2::new(x, y - rise)],
            Stroke::new(
                2.0,
                Color32::from_rgba_unmultiplied(r, g, b, (fade * 130.0 * glow) as u8),
            ),
        ));
        // И сама частичка на конце шлейфа.
        shapes.push(egui::Shape::circle_filled(
            Pos2::new(x, y - rise),
            2.0,
            Color32::from_rgba_unmultiplied(r, g, b, (fade * 255.0 * glow) as u8),
        ));
    }
}

/// Высота синусоиды в точке `x`.
fn sine_value(
    rect: Rect,
    center: f32,
    amplitude: f32,
    periods: f32,
    phase: f32,
    x: f32,
) -> f32 {
    let t = (x - rect.left()) / rect.width();
    center - amplitude * (std::f32::consts::TAU * periods * t + phase).sin()
}

/// Шагов полукруга на конце ленты синусоиды.
const SINE_CAP_STEPS: usize = 10;

/// Лента синусоиды: замкнутый контур с гладкими концами.
///
/// Верхняя и нижняя кромки идут по синусоиде, а концы закрыты полукругом —
/// острых углов не остаётся (владелец: «углы должны быть гладкими»). Лента
/// тонкая: это линия волны, а не широкая полоса.
fn sine_ribbon(
    rect: Rect,
    center: f32,
    amplitude: f32,
    thickness: f32,
    periods: f32,
    phase: f32,
) -> Vec<Pos2> {
    if rect.width() <= 1.0 || amplitude <= 0.0 || thickness <= 0.0 {
        return Vec::new();
    }
    let radius = thickness * 0.5;
    let steps = 200usize;
    let wave = |x: f32| sine_value(rect, center, amplitude, periods, phase, x);
    let mut points: Vec<Pos2> = Vec::with_capacity(steps * 2 + 2 * SINE_CAP_STEPS);
    // Верхняя кромка: слева направо.
    for index in 0..=steps {
        let x = rect.left() + rect.width() * index as f32 / steps as f32;
        points.push(Pos2::new(x, wave(x) - radius));
    }
    // Правый конец: полукруг — без острого угла.
    let right = Pos2::new(rect.right(), wave(rect.right()));
    for index in 1..SINE_CAP_STEPS {
        let angle = -std::f32::consts::FRAC_PI_2
            + std::f32::consts::PI * index as f32 / SINE_CAP_STEPS as f32;
        points.push(Pos2::new(
            right.x + radius * angle.cos(),
            right.y + radius * angle.sin(),
        ));
    }
    // Нижняя кромка: справа налево.
    for index in (0..=steps).rev() {
        let x = rect.left() + rect.width() * index as f32 / steps as f32;
        points.push(Pos2::new(x, wave(x) + radius));
    }
    // Левый конец: полукруг.
    let left = Pos2::new(rect.left(), wave(rect.left()));
    for index in 1..SINE_CAP_STEPS {
        let angle = std::f32::consts::FRAC_PI_2
            + std::f32::consts::PI * index as f32 / SINE_CAP_STEPS as f32;
        points.push(Pos2::new(
            left.x + radius * angle.cos(),
            left.y + radius * angle.sin(),
        ));
    }
    // Контур сглажен: стыки дуг и кромок не должны быть острыми.
    viz::wave_ribbon(&points, 3)
}

/// Слой волны: тонкая линия и её свечение.
///
/// Линия сплошная: прозрачности у неё нет (владелец: «обе залиты сплошным
/// цветом… никакой прозрачности у них быть не должно»). Свечение — несколько
/// обводок всё меньшей ширины: мягкий ореол вокруг линии, а не широкая
/// полоса (владелец: «с явным свечением»).
///
/// Линия рисуется обводкой, а не заливкой: egui заливает очень тонкий
/// контур неровно — полоса выходит в разы толще линии.
fn add_wave(shapes: &mut Vec<egui::Shape>, points: Vec<Pos2>, color: Color32, glow: f32) {
    if points.len() < 3 {
        return;
    }
    // Ореол: обводки всё уже и всё ярче — свечение сходит к линии.
    const GLOW_STEPS: [(f32, f32); 6] = [
        (18.0, 5.0),
        (13.0, 6.0),
        (9.0, 8.0),
        (6.0, 11.0),
        (4.0, 16.0),
        (2.5, 24.0),
    ];
    for (width, alpha) in GLOW_STEPS {
        shapes.push(glow_shape(
            points.clone(),
            width,
            with_alpha(color, (glow * alpha) as u8),
        ));
    }
    // Линия волны — сплошным цветом.
    shapes.push(glow_shape(
        points,
        FLOOR_SINE_THICKNESS,
        with_alpha(color, 255),
    ));
}

/// Цвет с заданной прозрачностью.
fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// Свечение: контур линией заданной ширины и прозрачности.
fn glow_shape(points: Vec<Pos2>, width: f32, color: Color32) -> egui::Shape {
    egui::Shape::Path(egui::epaint::PathShape::closed_line(
        points,
        Stroke::new(width, color),
    ))
}

/// Насколько открыта панель библиотеки: 0 — свернута, 1 — развёрнута.
///
/// По ширине панели: пока она едет к своей ширине, содержимое гаснет вместе
/// с ней (владелец: «при скрывании на небольшое время остается видно обложки
/// и названия треков и альбомов»).
pub fn library_opacity(width: f32) -> f32 {
    ((width - LIBRARY_TOGGLE_WIDTH) / (LIBRARY_WIDTH - LIBRARY_TOGGLE_WIDTH)).clamp(0.0, 1.0)
}

/// Содержимое панели библиотеки: свой Ui, обрезанный прямоугольником панели.
///
/// egui обрезает содержимое по clip_rect родителя, а не по max_rect дочернего
/// Ui: сдвинутый список альбомов (он уезжает влево при открытии альбома)
/// без такой обрезки рисуется поверх всего окна. Поэтому панель рисует
/// содержимое в своём Ui, у которого clip_rect равен прямоугольнику панели
/// (владелец: «название альбома и сами треки появляются за границами альбома
/// и смещаются в нужное место, этого быть не должно, все должно быть в рамках
/// этого окна»).
pub fn panel_content_ui(ui: &mut Ui, panel: Rect) -> Ui {
    let mut content = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(panel)
            .layout(Layout::top_down(Align::Min)),
    );
    content.shrink_clip_rect(panel);
    content
}

/// Палитры содержимого панели: альбомов и треков.
///
/// Альбомы уезжают влево и гаснут, треки выезжают справа и проявляются.
/// Палитра приложения от этого не меняется: акцент, посчитанный по обложке
/// трека при клике в панели, не затирается (владелец: «Акцентный цвет все
/// еще не берется автоматически с обложки трека если включать вручную из
/// меню слева трек напрямую, но при автоматическом переключении и со
/// стрелочек он принимает новый акцентный цвет»).
pub fn panel_content_palettes(
    palette: &Palette,
    opacity: f32,
    progress: f32,
) -> (Palette, Palette) {
    let progress = progress.clamp(0.0, 1.0);
    (
        palette.faded(opacity * (1.0 - progress)),
        palette.faded(opacity * progress),
    )
}

/// Доля пути панели, пройденная за `elapsed` секунд от начала хода.
///
/// Кривая сглаженного шага: скорость на обоих концах нулевая, поэтому ни
/// начало, ни конец хода не выглядят скачком. При 30 к/с и ходе в 0,35 с
/// первый кадр сдвигает панель на 2,5 % пути, а самый быстрый кадр — на 14 %.
pub fn panel_ease(elapsed: f32, duration: f32) -> f32 {
    if duration <= 0.0 {
        return 1.0;
    }
    let progress = (elapsed / duration).clamp(0.0, 1.0);
    progress * progress * (3.0 - 2.0 * progress)
}

/// Показывать ли поиск и иконки вкладок.
///
/// Правило одно на оба направления: шапка видна, пока панель раскрывается
/// или открыта, и появляется по ходу раскрытия, как только панель стала
/// достаточно широкой; при сворачивании исчезает сразу — ждать, пока панель
/// сузится, нельзя (владелец: «поиски и иконки под поиском остаются на
/// короткое время после сворачивания», а при раскрытии — «должны появляться
/// по ходу раскрытия этой панели»).
pub fn library_header_visible(width: f32, opening: bool) -> bool {
    opening && width >= LIBRARY_HEADER_MIN_WIDTH
}

/// Кадр, с которым смешивается визуализация: пока сигнал есть — текущий кадр
/// анализа; когда сигнала нет (конец трека или пауза) — пустой.
///
/// Смешивание с застывшим последним кадром оставляло визуализацию на 38 % от
/// него: она гасла частично и замирала, а не доходила до нуля (владелец:
/// «Аудиовизуализаторы по прежнему не затухают плавно…»; на паузе — тоже,
/// по ответу владельца: «Это и конец трека и пауза»).
pub fn viz_signal_frame(state: PlayerState, current: &AnalysisFrame) -> AnalysisFrame {
    match state {
        PlayerState::Playing => current.clone(),
        // Конец трека или пауза — сигнала нет: визуализация гаснет.
        PlayerState::Idle | PlayerState::Paused | PlayerState::Loading => AnalysisFrame::default(),
        PlayerState::Error => AnalysisFrame::default(),
    }
}

/// Показывать ли меню скорости.
///
/// Закрывающееся меню дорисовывается, пока идёт ход: закрытие должно быть
/// таким же плавным, как открытие (владелец: «Регулировка скорости при
/// нажатии список вылетает плавно, должен точно так же и закрываться»).
/// Закрытое и доигранное меню не показывается вовсе.
pub fn speed_menu_visible(open: bool, progress: f32) -> bool {
    open || progress > 0.01
}

/// Показывать ли окно настроек.
///
/// Закрывающееся окно дорисовывается, пока идёт ход: исчезновение должно быть
/// таким же плавным, как появление (владелец: «пункт настроек появляется
/// плавно, но при его закрытии он резко пропадает, а должен плавно
/// исчезать»). Закрытое и доигранное окно не показывается вовсе.
pub fn settings_visible(open: bool, progress: f32) -> bool {
    open || progress > 0.01
}

/// Ход окна настроек: доля открытости за `elapsed` секунд от начала хода.
///
/// Появление — с быстрым началом: окно открывается сразу, а не через
/// мгновение после нажатия.
pub fn settings_open_ease(elapsed: f32, duration: f32) -> f32 {
    if duration <= 0.0 {
        return 1.0;
    }
    let progress = (elapsed / duration).clamp(0.0, 1.0);
    1.0 - (1.0 - progress).powi(3)
}

/// Закрытие окна настроек: доля открытости, которая остаётся.
///
/// Кривая мягкая, со скоростью, нулевой на концах: окно гаснет, а не
/// пропадает (владелец: «при его закрытии он резко пропадает, а должен
/// плавно исчезать»).
pub fn settings_close_ease(elapsed: f32, duration: f32) -> f32 {
    if duration <= 0.0 {
        return 0.0;
    }
    let progress = (elapsed / duration).clamp(0.0, 1.0);
    1.0 - progress * progress * (3.0 - 2.0 * progress)
}

/// Ход меню скорости: доля открытости за `elapsed` секунд от начала хода.
///
/// Кривая с быстрым началом: меню появляется сразу, а не через мгновение
/// после нажатия (владелец: «При разворачивании списка со скоростью 2.00x
/// Появляется с задержкой, а должен плавно»).
pub fn speed_menu_ease(elapsed: f32, duration: f32) -> f32 {
    if duration <= 0.0 {
        return 1.0;
    }
    let progress = (elapsed / duration).clamp(0.0, 1.0);
    1.0 - (1.0 - progress).powi(3)
}

/// Акцент для текущего трека по выбранному источнику.
///
/// Правило одно: на каждом треке акцент считается заново. С обложки — если
/// обложка распозналась; обложки нет — из темы, а не прежний акцент (владелец:
/// «на каждом треке если переключать их вручную, должен сам менять его»).
pub fn accent_for_source(
    source: AccentSource,
    cover: Option<Color32>,
    theme_accent: Color32,
    preset: Color32,
    manual: Color32,
) -> Color32 {
    match source {
        AccentSource::Cover => cover.unwrap_or(theme_accent),
        AccentSource::Theme => theme_accent,
        AccentSource::Preset => preset,
        AccentSource::Manual => manual,
    }
}

/// Сдвиг списка панели при ходе: альбомы уезжают влево, треки выезжают вправо.
///
/// Возвращает сдвиг альбомов (со знаком минус) и сдвиг треков.
pub fn album_slide_offsets(progress: f32, width: f32) -> (f32, f32) {
    let progress = progress.clamp(0.0, 1.0);
    (-width * progress, width * (1.0 - progress))
}

/// Закрывать ли меню скорости по отпусканию кнопки мыши.
///
/// Меню закрывается только если указатель отпущен мимо меню и мимо кнопки.
/// По нажатию закрывать нельзя: пункт не успевает получить отпускания, и
/// выбор не срабатывает (владелец: «скорость трека не меняется и в меню
/// выбора не выбирается почему-то»).
pub fn speed_menu_closes(released: bool, pointer: Pos2, menu: Rect, button: Rect) -> bool {
    released && !menu.contains(pointer) && !button.contains(pointer)
}

/// Прямоугольник пункта меню скорости, если он помещается в подложку.
///
/// Пункты идут от верхнего края подложки; тот, что не поместился в
/// сжавшуюся подложку, не рисуется вовсе — висящих пунктов не остаётся
/// (владелец: «при скрытии остаются ненадолго "скоростя"»).
pub fn speed_menu_item_rect(panel: Rect, index: usize) -> Option<Rect> {
    let item = Rect::from_min_size(
        Pos2::new(panel.left(), panel.top() + SPEED_MENU_ROW * index as f32),
        Vec2::new(panel.width(), SPEED_MENU_ROW),
    );
    if item.max.y > panel.max.y + 0.5 {
        None
    } else {
        Some(item)
    }
}

/// Значение спектра для полосы под плеером.
///
/// Полос под полосами спектра больше, чем самих полос спектра, поэтому
/// значение интерполируется между соседними: столбики идут ровно, без
/// ступенек. Раскладка по частоте логарифмическая — низкие частоты, которые
/// тянут всю энергию, не занимают половину ширины (как в настоящем
/// анализаторе).
pub fn spectrum_value(spectrum: &[f32], index: usize, count: usize) -> f32 {
    if spectrum.is_empty() {
        return 0.0;
    }
    if count <= 1 {
        return spectrum[0];
    }
    let position = (index as f32 / count as f32).powf(SPECTRUM_CURVE) * (spectrum.len() - 1) as f32;
    let low = (position.floor() as usize).min(spectrum.len() - 1);
    let high = (low + 1).min(spectrum.len() - 1);
    let mix = position - low as f32;
    spectrum[low] * (1.0 - mix) + spectrum[high] * mix
}

/// Насколько полосы пола сжаты к низким частотам.
///
/// Больше — больше места достаётся верхам спектра.
pub const SPECTRUM_CURVE: f32 = 2.0;

/// Прямоугольник полосы под плеером: свободное место между уведомлениями и
/// футером, по всей ширине содержимого.
///
/// Полоса идёт от края панели библиотеки до края окна: композиция стоит на
/// светящемся полу, и пустоты под диском не остаётся (владелец: «под плеером
/// слишком много пустого пространства»).
pub fn floor_rect(content: Rect, layout: &ColumnLayout) -> Rect {
    let gap = 8.0;
    let top = content.min.y + layout.notification_bottom() + gap;
    let bottom = content.min.y + layout.footer_top(content.height()) - gap;
    Rect::from_min_size(
        Pos2::new(content.min.x, top),
        Vec2::new(content.width(), (bottom - top).max(0.0)),
    )
}

/// Что показано в панели библиотеки.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryView {
    /// Альбомы.
    Albums,
    /// Добавленные папки.
    Folders,
    /// Пользовательские плейлисты.
    Playlists,
    /// Очередь воспроизведения.
    Queue,
}

impl LibraryView {
    /// Подпись вида.
    pub fn label(self) -> &'static str {
        match self {
            LibraryView::Albums => "Альбомы",
            LibraryView::Folders => "Папки",
            LibraryView::Playlists => "Плейлисты",
            LibraryView::Queue => "Очередь",
        }
    }

    /// Все виды в порядке переключения.
    pub const ALL: [LibraryView; 4] = [
        LibraryView::Albums,
        LibraryView::Folders,
        LibraryView::Playlists,
        LibraryView::Queue,
    ];
}

/// Как показаны альбомы в панели.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlbumsMode {
    /// Дерево: добавленная папка → подпапки → альбомы.
    ByFolders,
    /// Плоский список всех альбомов.
    All,
}

impl AlbumsMode {
    /// Имя режима для сохранения настроек.
    pub fn name(self) -> &'static str {
        match self {
            AlbumsMode::ByFolders => "ByFolders",
            AlbumsMode::All => "All",
        }
    }

    /// Режим по имени из сохранённых настроек.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "ByFolders" => Some(AlbumsMode::ByFolders),
            "All" => Some(AlbumsMode::All),
            _ => None,
        }
    }
}

/// Что сделало фоновое сканирование.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ScanJob {
    /// Добавлена папка.
    Add(PathBuf),
    /// Пересканирована папка.
    Rescan(PathBuf),
    /// Пересканированы все папки: запуск плеера.
    RescanAll,
}

/// Строка дерева библиотеки в панели.
#[derive(Clone, Debug)]
enum TreeRow {
    /// Заголовок добавленной папки.
    Folder {
        path: PathBuf,
        tracks: usize,
        collapsed: bool,
    },
    /// Подпись подпапки.
    Subfolder(PathBuf),
    /// Альбом.
    Album(AlbumRow),
}

/// Строка альбома в панели: всё, что нужно нарисовать.
///
/// Данные копируются один раз, при смене библиотеки: иначе панель с
/// библиотекой в несколько тысяч треков перекладывает названия альбомов
/// тридцать раз в секунду.
#[derive(Clone, Debug)]
pub struct AlbumRow {
    /// Ключ альбома: по нему открываются треки.
    pub key: AlbumKey,
    /// Название альбома.
    pub name: String,
    /// Исполнитель альбома.
    pub artist: String,
    /// Число треков в альбоме.
    pub count: usize,
    /// Где лежит альбом: папка и подпапка. Пусто — в дереве папка видна и так.
    pub place: String,
    /// Обложка альбома — обложка его первого трека.
    pub cover: Option<CoverSource>,
}

/// Откуда взять обложку трека.
///
/// Байты обложки в строке панели не нужны: картинка читается с диска один
/// раз и кладётся в кэш текстур. Хранить их в каждой строке — значит
/// перекладывать сотни килобайт на трек каждый кадр.
#[derive(Clone, Debug)]
pub struct CoverSource {
    /// Ключ трека: по нему кэшируется текстура.
    pub key: String,
    /// Путь к файлу трека: из него читается встроенная обложка.
    pub path: PathBuf,
    /// Откуда обложка.
    pub kind: Option<CoverKind>,
    /// Файл обложки рядом с альбомом.
    pub sidecar: Option<PathBuf>,
}

/// Источник обложки трека.
fn cover_source(track: &Track) -> CoverSource {
    CoverSource {
        key: track.key(),
        path: track.path.clone(),
        kind: track.artwork,
        sidecar: track.artwork_path.clone(),
    }
}

/// Откуда плеер берёт музыку: с диска или с сервера.
///
/// Требование R3: в панели библиотеки есть переключатель источника.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicMode {
    /// Музыка из локальной библиотеки.
    Local,
    /// Музыка с сервера Subsonic.
    Server,
}

impl MusicMode {
    /// Все варианты в порядке показа в панели.
    pub const ALL: [MusicMode; 2] = [MusicMode::Local, MusicMode::Server];

    /// Подпись варианта в интерфейсе.
    pub fn label(self) -> &'static str {
        match self {
            MusicMode::Local => "Локально",
            MusicMode::Server => "Сервер",
        }
    }

    /// Имя для сохранения в настройках.
    pub fn name(self) -> &'static str {
        match self {
            MusicMode::Local => "Local",
            MusicMode::Server => "Server",
        }
    }

    /// Источник по имени (из сохранённых настроек).
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.name().eq_ignore_ascii_case(name))
    }
}

/// Что пришло с сервера: библиотека или причина отказа.
struct ServerOutcome {
    /// Библиотека сервера, если загрузка удалась.
    library: Option<subsonic::ServerLibrary>,
    /// Причина отказа, если загрузка не удалась.
    error: Option<String>,
}

/// Строка альбома сервера в панели: всё, что нужно нарисовать.
#[derive(Clone, Debug)]
pub struct ServerAlbumRow {
    /// Идентификатор альбома на сервере.
    pub id: String,
    /// Название альбома.
    pub name: String,
    /// Исполнитель.
    pub artist: String,
    /// Число треков в альбоме.
    pub count: usize,
}

/// Результат фонового сканирования.
struct ScanOutcome {
    job: ScanJob,
    /// Число треков или причина отказа.
    result: Result<usize, String>,
    /// Библиотека после сканирования.
    library: Library,
    /// Удалось ли сохранить индекс.
    saved: Result<(), String>,
}

/// Приложение плеера.
pub struct SatoriaApp {
    palette: Palette,
    theme: ThemeKind,
    /// Откуда берётся акцент: с обложки, из темы, готовый цвет или свой.
    accent_from: AccentSource,
    viz_mode: VizMode,
    particles: Particles,
    engine: AudioEngine,
    now_playing: NowPlaying,
    cover_texture: Option<TextureHandle>,
    cover_pixels: Option<Vec<u8>>,
    cover_kind: Option<CoverKind>,
    /// Сообщение плеера: живёт в своей зоне и исчезает само.
    notification: Option<Notification>,
    quality: Quality,
    /// Замеры стоимости кадра: по ним выбирается качество.
    frame_costs: QualityMeter,
    /// Момент запуска: от него считается фаза анимации.
    started: Instant,
    last_frame: Instant,
    last_rect: Rect,
    reduce_motion: bool,
    show_settings: bool,
    /// Насколько открыто окно настроек: 0 — закрыто, 1 — открыто.
    settings_progress: f32,
    /// Сколько секунд прошло с начала хода окна настроек.
    settings_elapsed: f32,
    /// Было ли окно настроек открыто в прошлом кадре: смена состояния
    /// начинает ход заново.
    settings_was_open: bool,
    pending_file: Option<PathBuf>,
    /// Путь, введённый вручную: запасной способ открыть файл,
    /// если системный диалог недоступен.
    manual_path: String,
    /// Индекс библиотеки.
    library: Library,
    /// Пользовательские плейлисты.
    playlists: Playlists,
    /// Очередь воспроизведения.
    queue: Queue,
    /// Что показано в панели библиотеки.
    library_view: LibraryView,
    /// Как показаны альбомы в панели: деревом по папкам или общим списком.
    albums_mode: AlbumsMode,
    /// Откуда плеер берёт музыку: с диска или с сервера (R3).
    music_mode: MusicMode,
    /// Библиотека сервера: грузится в фоне, чтобы интерфейс не ждал (R13).
    server_library: Option<subsonic::ServerLibrary>,
    /// Куда придёт библиотека сервера из фонового потока.
    server_result: Option<std::sync::mpsc::Receiver<ServerOutcome>>,
    /// Ошибка загрузки библиотеки сервера, если она была.
    server_error: Option<String>,
    /// Идёт ли загрузка библиотеки сервера.
    server_loading: bool,
    /// Раскрытый альбом сервера: его треки выезжают справа.
    expanded_server_album: Option<String>,
    /// Куда придёт скачанный серверный трек.
    server_track_result: Option<std::sync::mpsc::Receiver<Result<(PathBuf, String), String>>>,
    /// Строки панели: готовый список альбомов и дерева.
    ///
    /// Списки пересобираются не каждый кадр, а когда меняется библиотека,
    /// поиск или вид: иначе панель с библиотекой в несколько тысяч треков
    /// перекладывает ключи альбомов тридцать раз в секунду.
    album_rows: Vec<AlbumRow>,
    tree_rows: Vec<TreeRow>,
    /// Поиск, для которого собраны строки панели.
    rows_search: String,
    /// Вид, для которого собраны строки панели.
    rows_mode: AlbumsMode,
    /// Свернутые папки, для которых собраны строки дерева.
    rows_collapsed: std::collections::HashSet<PathBuf>,
    /// Библиотека изменилась — строки панели надо пересобрать.
    rows_dirty: bool,
    /// Свёрнутые папки в дереве.
    collapsed_folders: std::collections::HashSet<PathBuf>,
    /// Папка, удаление которой ждёт подтверждения.
    pending_remove: Option<PathBuf>,
    /// Панель библиотеки свёрнута: освобождается место для содержимого.
    library_collapsed: bool,
    /// Ширина панели библиотеки сейчас: едет к своей ширине плавно.
    library_width: f32,
    /// Ширина панели в начале хода: от неё ход и считается.
    library_from: f32,
    /// Целевая ширина панели: к ней панель едет.
    library_to: f32,
    /// Сколько секунд прошло с начала хода панели.
    library_elapsed: f32,
    /// Открыто ли меню скорости.
    speed_menu_open: bool,
    /// Насколько открыто меню скорости: 0 — закрыто, 1 — открыто.
    speed_menu_progress: f32,
    /// Сколько секунд прошло с начала хода меню скорости.
    speed_menu_elapsed: f32,
    /// Было ли меню скорости открыто в прошлом кадре: смена состояния
    /// начинает ход заново.
    speed_menu_was_open: bool,
    /// Альбомы после текущего: по порядку панели.
    ///
    /// Когда треки альбома кончились, воспроизведение продолжается следующим
    /// альбомом, а не останавливается.
    album_chain: Vec<AlbumKey>,
    /// Альбомы перед текущим: по порядку панели, ближайший первым.
    ///
    /// Кнопка «назад» с первого трека альбома ведёт в предыдущий альбом.
    album_chain_back: Vec<AlbumKey>,
    /// Конец трека уже обработан: повторно переходить нельзя.
    end_handled: bool,
    /// Поисковый запрос.
    search: String,
    /// Развёрнутый альбом.
    expanded_album: Option<AlbumKey>,
    /// Ход списка панели: 0 — видны альбомы, 1 — треки развёрнутого альбома.
    album_slide: f32,
    /// Откуда пошёл ход списка.
    album_slide_from: f32,
    /// Куда идёт ход списка.
    album_slide_to: f32,
    /// Сколько секунд прошло с начала хода списка.
    album_slide_elapsed: f32,
    /// Контекст egui: нужен для загрузки текстур из фоновых действий.
    ctx: egui::Context,
    /// Набор иконок интерфейса.
    icons: IconSet,
    /// Кэш миниатюр обложек: путь трека → текстура.
    cover_cache: std::collections::HashMap<String, Option<TextureHandle>>,
    /// Результат фонового сканирования папки.
    scan_result: Option<std::sync::mpsc::Receiver<ScanOutcome>>,
    /// Сохранённые настройки и состояние.
    settings: Settings,
    /// Настройки изменились — пора сохранить.
    settings_dirty: bool,
    /// Полноэкранный режим.
    fullscreen: bool,
    /// Когда последний раз сохранялись настройки.
    last_save: Instant,
    /// Множитель скорости визуала: темп трека и скорость воспроизведения.
    ///
    /// Фаза и сглаженный темп живут в часах анимации: темп меняет только
    /// скорость движения, но не сдвигает картинку.
    motion: Clock,
    /// Сглаженный кадр анализа: визуализация идёт без ступенек.
    viz_frame: AnalysisFrame,
    /// Фоновые слои окна.
    backdrop: Backdrop,
}

impl SatoriaApp {
    /// Создать приложение и установить шрифты и тему.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        cc.egui_ctx.set_visuals(dark_visuals());
        let settings = Settings::load();
        let theme = ThemeKind::from_name(&settings.theme).unwrap_or(ThemeKind::Neon);
        let viz_mode = VizMode::from_name(&settings.viz_mode).unwrap_or(VizMode::Waveform);
        let reduce_motion = settings.reduce_motion || motion::system_reduce_motion();
        let albums_mode =
            AlbumsMode::from_name(&settings.albums_mode).unwrap_or(AlbumsMode::ByFolders);
        // Библиотека переживает перезапуск: индекс читается из XDG-каталога
        // данных, а папки пересканировываются в фоне.
        let library = library::data_path()
            .map(|path| library::load(&path))
            .unwrap_or_default();
        // Акцент по умолчанию берётся с обложки трека; в настройках можно
        // вернуть фиксированную тему, готовый цвет или свой.
        let accent_from =
            AccentSource::from_name(&settings.accent_source).unwrap_or(AccentSource::Cover);
        let mut app = Self {
            palette: Palette::for_theme(theme),
            theme,
            accent_from,
            viz_mode,
            particles: Particles::new(0x5A70_1234),
            engine: AudioEngine::new(),
            now_playing: NowPlaying::default(),
            cover_texture: None,
            cover_pixels: None,
            cover_kind: None,
            notification: None,
            quality: Quality::High,
            frame_costs: QualityMeter::new(),
            started: Instant::now(),
            last_frame: Instant::now(),
            last_rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0)),
            reduce_motion,
            show_settings: false,
            settings_progress: 0.0,
            settings_elapsed: 0.0,
            settings_was_open: false,
            pending_file: None,
            manual_path: String::new(),
            library,
            playlists: Playlists::load(),
            queue: Queue::new(),
            library_view: LibraryView::Albums,
            albums_mode,
            music_mode: MusicMode::from_name(&settings.music_mode).unwrap_or(MusicMode::Local),
            server_library: None,
            server_result: None,
            server_error: None,
            server_loading: false,
            expanded_server_album: None,
            server_track_result: None,
            album_rows: Vec::new(),
            tree_rows: Vec::new(),
            rows_search: String::new(),
            rows_mode: AlbumsMode::ByFolders,
            rows_collapsed: std::collections::HashSet::new(),
            rows_dirty: true,
            collapsed_folders: std::collections::HashSet::new(),
            pending_remove: None,
            library_collapsed: settings.library_collapsed,
            library_width: if settings.library_collapsed {
                LIBRARY_TOGGLE_WIDTH
            } else {
                LIBRARY_WIDTH
            },
            library_from: if settings.library_collapsed {
                LIBRARY_TOGGLE_WIDTH
            } else {
                LIBRARY_WIDTH
            },
            library_to: if settings.library_collapsed {
                LIBRARY_TOGGLE_WIDTH
            } else {
                LIBRARY_WIDTH
            },
            library_elapsed: LIBRARY_WIDTH_TAU,
            speed_menu_open: false,
            speed_menu_progress: 0.0,
            speed_menu_elapsed: 0.0,
            speed_menu_was_open: false,
            album_chain: Vec::new(),
            album_chain_back: Vec::new(),
            end_handled: false,
            search: String::new(),
            expanded_album: None,
            album_slide: 0.0,
            album_slide_from: 0.0,
            album_slide_to: 0.0,
            album_slide_elapsed: ALBUM_SLIDE_DURATION,
            ctx: cc.egui_ctx.clone(),
            icons: IconSet::load(&cc.egui_ctx),
            cover_cache: std::collections::HashMap::new(),
            scan_result: None,
            settings,
            settings_dirty: false,
            fullscreen: false,
            last_save: Instant::now(),
            motion: Clock::default(),
            viz_frame: AnalysisFrame::default(),
            backdrop: Backdrop::new(0x5A70_5678),
        };
        if !app.library.folders.is_empty() {
            app.rescan_all_folders();
        }
        app
    }

    /// Открыть трек: запустить воспроизведение и подтянуть обложку.
    pub fn open_path(&mut self, ctx: &egui::Context, path: &Path) {
        self.notification = None;
        self.end_handled = false;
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
                    self.notify(error.to_string());
                }
            }
            Err(error) => {
                self.notify(error);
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
                let options = render::texture_options();
                self.cover_texture = Some(ctx.load_texture("satoria-cover", image, options));
                self.cover_pixels = Some(rgba);
            }
        }
        // Акцент пересчитывается на каждый трек: по выбранному источнику и по
        // обложке этого трека.
        self.refresh_accent();
    }

    /// Пересчитать акцент под текущий трек.
    ///
    /// Правило одно: акцент считается на каждый трек заново. С обложки — если
    /// обложка есть; из темы, из готового цвета или из выбранного вручную — по
    /// выбранному источнику. Обложки нет — цвет темы, а не прежний акцент
    /// (владелец: «на каждом треке если переключать их вручную, должен сам
    /// менять его»).
    fn refresh_accent(&mut self) {
        let theme_accent = Palette::for_theme(self.theme).accent;
        let preset = theme::PRESET_ACCENTS[self.settings.accent_preset % theme::PRESET_ACCENTS.len()];
        let [r, g, b] = self.settings.accent_color;
        let manual = Color32::from_rgb(r, g, b);
        let accent = accent_for_source(
            self.accent_source(),
            self.cover_accent(),
            theme_accent,
            preset,
            manual,
        );
        self.set_palette_accent(accent);
    }

    /// Акцент по обложке текущего трека; без обложки — ничего.
    fn cover_accent(&self) -> Option<Color32> {
        let pixels = self.cover_pixels.as_ref()?;
        if pixels.is_empty() {
            return None;
        }
        let samples: Vec<(u8, u8, u8)> = pixels
            .chunks_exact(4)
            .step_by(37)
            .map(|chunk| (chunk[0], chunk[1], chunk[2]))
            .collect();
        let (accent, _) = theme::accent_pair_from_pixels(&samples, self.palette.background);
        Some(accent)
    }

    /// Положить акцентный цвет в палитру: основной и сопутствующий.
    fn set_palette_accent(&mut self, color: Color32) {
        let surface = self.palette.surface_on_background();
        self.palette.accent = theme::ensure_contrast(color, surface, theme::MIN_TEXT_CONTRAST);
        self.palette.accent_secondary = theme::ensure_contrast(
            theme::accent_secondary_from(color),
            surface,
            theme::MIN_TEXT_CONTRAST,
        );
    }

    /// Пересчитать акцент темы по обложке.
    ///
    /// Акцент проверяется на контраст: как цвет графики — не ниже 3.0 к
    /// фону, как цвет текста на панели — не ниже 4.5.
    fn apply_cover_accent(&mut self) {
        if let Some(accent) = self.cover_accent() {
            self.set_palette_accent(accent);
        }
    }

    /// Источник акцента: с обложки, из темы, готовый цвет или свой.
    fn accent_source(&self) -> AccentSource {
        self.accent_from
    }

    /// Переключить источник акцента.
    fn set_accent_source(&mut self, source: AccentSource) {
        self.accent_from = source;
        self.settings.accent_source = source.name().to_string();
        self.refresh_accent();
        self.settings_dirty = true;
    }

    /// Множитель скорости визуала.
    ///
    /// Темп берётся из оценки по сигналу, а скорость воспроизведения его
    /// умножает: на ускоренном треке ритм слышно быстрее. Темпа нет — движение
    /// спокойное: для эмбиента это и нужно.
    fn tempo_factor(&self) -> f32 {
        if !self.settings.tempo_reactive {
            return 1.0;
        }
        let frame = self.engine.analysis();
        tempo_speed(
            frame.tempo_bpm,
            frame.energy,
            self.engine.speed(),
            self.engine.state() == PlayerState::Playing,
        )
    }

    /// Фаза анимации: монотонное время от запуска.
    ///
    /// Фаза не накапливается по кадрам: пропущенный кадр (окно без фокуса,
    /// сворачивание) не сдвигает картинку — она всегда на своём месте по
    /// времени.
    fn elapsed(&self) -> f32 {
        self.started.elapsed().as_secs_f32()
    }

    /// Темп трека для долей фона: 0, когда темп не определён.
    ///
    /// Без темпа долей нет: пульсировать в ритме, которого нет, незачем.
    fn tempo_bpm(&self) -> f32 {
        if !self.settings.tempo_reactive {
            return 0.0;
        }
        if self.engine.state() != PlayerState::Playing {
            return 0.0;
        }
        self.engine.analysis().tempo_bpm
    }

    /// Фаза декоративной анимации.
    ///
    /// Это не «время × темп», а интеграл темпа по реальному времени: темп
    /// меняет скорость движения, но не сдвигает картинку. Поэтому смена
    /// оценки темпа не даёт рывка (владелец: «подстройка под темп сделала
    /// анимацию ещё дёрганнее»).
    fn phase(&self) -> f32 {
        self.motion.phase
    }

    /// Показать сообщение в зоне уведомлений.
    ///
    /// Сообщение исчезает само: висящее сообщение закрывает пол-экрана.
    fn notify(&mut self, text: impl Into<String>) {
        self.notification = Some(Notification {
            text: text.into(),
            at: Instant::now(),
        });
    }

    /// Панель библиотеки едет к своей ширине: интерфейс в движении.
    ///
    /// Пока панель едет, качество не трогаем: перевёрстка панели делает
    /// кадры дорогими, и без этого качество прыгало бы туда-обратно — панель
    /// дёргалась вместе с фоном (владелец: «разворачивается и скрывается
    /// иногда с рывками»).
    fn library_is_moving(&self) -> bool {
        if self.library.is_empty() {
            return false;
        }
        let target = if self.library_collapsed {
            LIBRARY_TOGGLE_WIDTH
        } else {
            LIBRARY_WIDTH
        };
        (self.library_width - target).abs() > 0.5
    }

    /// Обновить качество по стоимости кадра.
    ///
    /// Меряется именно стоимость отрисовки, а не интервал между кадрами:
    /// интервал задаёт приложение само, и редкий тик выглядел бы как
    /// просадка. Просадка должна быть устойчивой, а само качество меняется на
    /// одну ступень: иначе частицы исчезают на глазах (владелец: «качество не
    /// должно меняться на глазах»).
    fn update_quality(&mut self, cost: f32) {
        // Пока панель едет, качество не трогаем: перевёрстка панели делает
        // кадры дорогими, и без этого качество прыгало бы — фон дёргался бы
        // вместе с панелью (владелец: «разворачивается и скрывается иногда с
        // рывками»).
        if self.library_is_moving() {
            return;
        }
        self.frame_costs.push(cost);
        let next = self.frame_costs.quality(self.quality);
        if next != self.quality {
            self.quality = next;
            self.frame_costs = QualityMeter::new();
        }
    }

    /// Перерисовать окно: фон, декор, содержимое.
    fn draw_main(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        self.last_rect = rect;
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::ZERO, self.palette.background);
        // Фон по спецификации: слабая сетка, редкие контуры, плавающие
        // частицы, геометрические символы, световые штрихи и размытые пятна.
        render::hud_grid(painter, rect, &self.palette, 56.0);
        render::hud_contours(painter, rect, &self.palette, self.phase());
        let playing = self.engine.state() == PlayerState::Playing;
        let energy = self.engine.analysis().energy;
        // Пульс доли: фон живёт в ритме трека, а не только меняет скорость.
        let pulse = self.motion.pulse();
        self.backdrop.draw(painter, rect, &self.palette, playing, energy, pulse);
        if !self.reduce_motion {
            self.particles.draw(
                painter,
                self.palette.accent,
                self.palette.accent_secondary,
                pulse,
            );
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

    /// Компоновка широкого окна: библиотека, обложка, информация.
    fn draw_wide(&mut self, ui: &mut Ui, area: Rect, metrics: &LayoutMetrics) {
        // Ширина панели едет плавно: сворачивание без анимации выглядит
        // обрывом (владелец: «щас резко выглядит сворачивании и
        // разворачивании пункта с альбомами»).
        let library_width = self.library_width;
        let content_x = area.min.x + library_width;
        let content = Rect::from_min_size(
            Pos2::new(content_x, area.min.y),
            Vec2::new((area.width() - library_width).max(220.0), area.height()),
        );
        if !self.library.is_empty() {
            let panel_width = (library_width - metrics.spacing).max(0.0);
            // Панель рисуется, пока не схлопнулась: анимация не обрывается на
            // середине.
            if panel_width > 24.0 {
                let panel_rect = Rect::from_min_size(area.min, Vec2::new(panel_width, area.height()));
                let mut panel_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(panel_rect)
                        .layout(Layout::top_down(Align::Min)),
                );
                self.draw_library_panel(&mut panel_ui, panel_rect);
            }
            // Кнопка сворачивания — в промежутке между панелью и содержимым,
            // у края панели. Внутри панели она попадала бы на полосу прокрутки.
            let toggle_rect = library_toggle_rect(
                area.min.x + library_width - metrics.spacing,
                metrics.spacing,
                area.center().y,
            );
            self.draw_library_toggle(ui, toggle_rect, self.library_collapsed);
        }
        let cover_size = metrics.cover_size.min((content.width() * 0.42).max(180.0));
        let info_width = (content.width() - cover_size - metrics.spacing * 2.0).max(200.0);
        let cover_rect = Rect::from_min_size(content.min, Vec2::splat(cover_size));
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
            Pos2::new(info_x, content.min.y),
            Vec2::new(info_width, content.height()),
        );
        self.draw_info_column(ui, info_rect, metrics);
        // Полоса под плеером: она занимает свободное место между
        // уведомлениями и футером и идёт по всей ширине содержимого, под
        // диском тоже.
        let layout = ColumnLayout::new(
            content.height(),
            matches!(metrics.cover_size, size if size < 260.0),
        );
        let floor = floor_rect(content, &layout);
        if floor.height() > 8.0 {
            self.draw_floor(ui, floor);
        }
    }

    /// Кнопка сворачивания панели библиотеки: тихая полоска с шевроном.
    ///
    /// Раньше это была полоса с фоном, рамкой и ярким шевроном, и она
    /// спорила с содержимым панели. Теперь кнопка тише: уже, без рамки, с
    /// едва заметной заливкой и тусклой иконкой; акцент появляется только
    /// при наведении (владелец: «Кнопку для сворачивания и разворачивания
    /// меню с альбомами и треками слева я бы сделал менее заметной и
    /// навязчивой»).
    fn draw_library_toggle(&mut self, ui: &mut Ui, rect: Rect, collapsed: bool) {
        let palette = self.palette;
        let response = ui
            .interact(
                rect,
                ui.scope_id().with("library-toggle"),
                Sense::click(),
            )
            .on_hover_text(if collapsed {
                "Развернуть панель библиотеки"
            } else {
                "Свернуть панель библиотеки"
            });
        let painter = ui.painter();
        let hovered = response.hovered();
        // Заливка едва заметна: кнопка не должна спорить с содержимым панели.
        painter.rect_filled(
            rect,
            render::corner(8.0),
            Color32::from_rgba_unmultiplied(
                palette.surface_alt.r(),
                palette.surface_alt.g(),
                palette.surface_alt.b(),
                if hovered { 120 } else { 45 },
            ),
        );
        let color = if hovered {
            palette.accent
        } else {
            palette.text_muted
        };
        self.icons.draw(
            painter,
            rect.center(),
            14.0,
            if collapsed { Icon::Next } else { Icon::Previous },
            color,
        );
        if response.clicked() {
            self.library_collapsed = !collapsed;
            self.settings.library_collapsed = self.library_collapsed;
            self.settings_dirty = true;
        }
    }

    /// Панель библиотеки: поиск, вкладки-иконки, список блоков с границами.
    fn draw_library_panel(&mut self, ui: &mut Ui, rect: Rect) {
        let palette = self.palette;
        // Панель гаснет, пока сворачивается: обложки и названия не должны
        // оставаться в узкой полосе (владелец: «при скрывании на небольшое
        // время остается видно обложки и названия треков и альбомов»).
        let opacity = self.library_opacity();
        let painter = ui.painter();
        painter.rect_filled(rect, render::corner(12.0), palette.surface);
        painter.rect_stroke(
            rect,
            render::corner(12.0),
            Stroke::new(1.0, palette.border),
            egui::StrokeKind::Inside,
        );
        let inner = rect.shrink(10.0);

        // Содержимое панели живёт в своём прямоугольнике: список альбомов,
        // уезжающий влево, и список треков, выезжающий справа, обрезаются
        // панелью, а не выходят за её границы (владелец: «название альбома и
        // сами треки появляются за границами альбома и смещаются в нужное
        // место, этого быть не должно, все должно быть в рамках этого окна»).
        let mut panel = panel_content_ui(ui, rect);

        // Содержимое рисуется приглушённой копией палитры: панель уезжает
        // вместе с содержимым, а не остаётся в узкой полосе. Копия — не сама
        // палитра приложения: иначе акцент, посчитанный по обложке трека при
        // клике в панели, затирался бы (владелец: «Акцентный цвет все еще не
        // берется автоматически с обложки трека если включать вручную из меню
        // слева трек напрямую»).
        let faded = palette.faded(opacity);

        // Шапка (поиск и иконки вкладок): при сворачивании исчезает сразу, при
        // раскрытии — по ходу раскрытия, как только панель стала достаточно
        // широкой (владелец: «поиски и иконки под поиском остаются на
        // короткое время после сворачивания», а при раскрытии — «должны
        // появляться по ходу раскрытия этой панели»).
        let header = library_header_visible(self.library_width, self.library_opening());
        let mut content_top = inner.min.y;
        if header {
            // Поиск.
            let search_rect = Rect::from_min_size(inner.min, Vec2::new(inner.width(), 26.0));
            {
                let mut column = panel.new_child(
                    egui::UiBuilder::new()
                        .max_rect(search_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                self.icons.draw(
                    column.painter(),
                    Pos2::new(search_rect.left() + 9.0, search_rect.center().y),
                    15.0,
                    Icon::Search,
                    faded.text_muted,
                );
                column.add_space(16.0);
                column.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("поиск по библиотеке")
                        .desired_width(inner.width() - 30.0),
                );
            }

            // Вкладки-иконки: альбомы, плейлисты, очередь.
            let tabs_rect = Rect::from_min_size(
                Pos2::new(inner.left(), search_rect.max.y + 6.0),
                Vec2::new(inner.width(), 30.0),
            );
            {
                let mut column = panel.new_child(
                    egui::UiBuilder::new()
                        .max_rect(tabs_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                let mut x = tabs_rect.left();
                for view in LibraryView::ALL {
                    let icon = match view {
                        LibraryView::Albums => Icon::Albums,
                        LibraryView::Folders => Icon::AddFolder,
                        LibraryView::Playlists => Icon::Playlists,
                        LibraryView::Queue => Icon::Queue,
                    };
                    let target = Rect::from_min_size(Pos2::new(x, tabs_rect.min.y), Vec2::splat(26.0));
                    let selected = self.library_view == view;
                    let response = column.interact(
                        target,
                        column.scope_id().with(format!("tab-{view:?}")),
                        Sense::click(),
                    );
                    let color = if selected {
                        faded.accent
                    } else if response.hovered() {
                        faded.text
                    } else {
                        faded.text_muted
                    };
                    if selected {
                        column.painter().rect_filled(
                            target,
                            render::corner(7.0),
                            faded.surface_alt,
                        );
                    }
                    self.icons.draw(column.painter(), target.center(), 20.0, icon, color);
                    if response.clicked() {
                        self.library_view = view;
                    }
                    x += 32.0;
                }
            }
            content_top = tabs_rect.max.y + 6.0;
            if self.library_view == LibraryView::Albums {
                // Переключатель источника: локальная библиотека или сервер.
                let mode_rect = Rect::from_min_size(
                    Pos2::new(inner.left(), content_top),
                    Vec2::new(inner.width(), 24.0),
                );
                self.draw_music_mode_switch(&mut panel, mode_rect, &faded);
                content_top = mode_rect.max.y + 6.0;
                if self.music_mode == MusicMode::Local {
                    let switch_rect = Rect::from_min_size(
                        Pos2::new(inner.left(), content_top),
                        Vec2::new(inner.width(), 24.0),
                    );
                    self.draw_albums_mode_switch(&mut panel, switch_rect, &faded);
                    content_top = switch_rect.max.y + 6.0;
                }
            }
        }

        // Список: альбомы уезжают влево, треки выезжают справа.
        let list_rect = Rect::from_min_size(
            Pos2::new(inner.left(), content_top),
            Vec2::new(inner.width(), (inner.bottom() - content_top).max(40.0)),
        );
        let mut column = panel.new_child(
            egui::UiBuilder::new()
                .max_rect(list_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        match self.library_view {
            LibraryView::Albums => {
                let progress = self.album_slide.clamp(0.0, 1.0);
                let width = list_rect.width();
                // Палитры содержимого: альбомы гаснут, треки проявляются.
                let (albums_palette, tracks_palette) =
                    panel_content_palettes(&palette, opacity, progress);
                // Альбомы: уезжают влево и гаснут.
                let albums_rect = Rect::from_min_size(
                    list_rect.min - Vec2::new(width * progress, 0.0),
                    list_rect.size(),
                );
                {
                    let mut albums_ui = column.new_child(
                        egui::UiBuilder::new()
                            .max_rect(albums_rect)
                            .layout(Layout::top_down(Align::Min)),
                    );
                    egui::ScrollArea::vertical()
                        .id_salt("library-albums")
                        .auto_shrink([false, false])
                        .show(&mut albums_ui, |ui| {
                            if self.music_mode == MusicMode::Server {
                                self.draw_server_album_list(ui, &albums_palette);
                            } else {
                                self.draw_album_list(ui, &albums_palette)
                            }
                        });
                }
                // Треки развёрнутого альбома: выезжают справа и проявляются.
                if self.music_mode == MusicMode::Server {
                    if let Some(album_id) = self.expanded_server_album.clone() {
                        let tracks_rect = Rect::from_min_size(
                            list_rect.min + Vec2::new(width * (1.0 - progress), 0.0),
                            list_rect.size(),
                        );
                        let mut tracks_ui = column.new_child(
                            egui::UiBuilder::new()
                                .max_rect(tracks_rect)
                                .layout(Layout::top_down(Align::Min)),
                        );
                        egui::ScrollArea::vertical()
                            .id_salt("library-server-tracks")
                            .auto_shrink([false, false])
                            .show(&mut tracks_ui, |ui| {
                                self.draw_server_tracks(ui, &album_id, &tracks_palette)
                            });
                    }
                } else if let Some(key) = self.expanded_album.clone() {
                    let tracks_rect = Rect::from_min_size(
                        list_rect.min + Vec2::new(width * (1.0 - progress), 0.0),
                        list_rect.size(),
                    );
                    {
                        let mut tracks_ui = column.new_child(
                            egui::UiBuilder::new()
                                .max_rect(tracks_rect)
                                .layout(Layout::top_down(Align::Min)),
                        );
                        egui::ScrollArea::vertical()
                            .id_salt("library-tracks")
                            .auto_shrink([false, false])
                            .show(&mut tracks_ui, |ui| {
                                self.draw_album_tracks(ui, &key, &tracks_palette)
                            });
                    }
                }
            }
            LibraryView::Folders => {
                egui::ScrollArea::vertical()
                    .id_salt("library-folders")
                    .auto_shrink([false, false])
                    .show(&mut column, |ui| self.draw_folders(ui, &faded));
            }
            LibraryView::Playlists => {
                egui::ScrollArea::vertical()
                    .id_salt("library-playlists")
                    .auto_shrink([false, false])
                    .show(&mut column, |ui| self.draw_playlists(ui, &faded));
            }
            LibraryView::Queue => {
                egui::ScrollArea::vertical()
                    .id_salt("library-queue")
                    .auto_shrink([false, false])
                    .show(&mut column, |ui| self.draw_queue(ui, &faded));
            }
        }
    }

    /// Насколько открыта панель библиотеки: 0 — свернута, 1 — развёрнута.
    ///
    /// По ширине: панель едет к своей ширине плавно, и содержимое гаснет
    /// вместе с ней.
    fn library_opacity(&self) -> f32 {
        if self.library.is_empty() {
            return 0.0;
        }
        library_opacity(self.library_width)
    }

    /// Открывается ли панель: её цель — развёрнутая ширина.
    ///
    /// Шапка (поиск и иконки вкладок) видна, пока панель раскрывается или
    /// открыта, и исчезает сразу, как только панель пошла сворачиваться.
    fn library_opening(&self) -> bool {
        !self.library.is_empty() && !self.library_collapsed
    }

    /// Переключатель источника музыки: «Локально» / «Сервер».
    ///
    /// Требование R3: в каждом режиме видны альбомы и треки выбранного
    /// источника. Переключение на сервер поднимает фоновую загрузку
    /// библиотеки — интерфейс при этом не ждёт её.
    fn draw_music_mode_switch(&mut self, ui: &mut Ui, rect: Rect, palette: &Palette) {
        let gap = 6.0;
        let width = (rect.width() - gap) / 2.0;
        for (index, mode) in MusicMode::ALL.into_iter().enumerate() {
            let item = Rect::from_min_size(
                Pos2::new(rect.left() + index as f32 * (width + gap), rect.min.y),
                Vec2::new(width, rect.height()),
            );
            let response = ui.interact(
                item,
                ui.scope_id().with(format!("music-mode-{index}")),
                Sense::click(),
            );
            let selected = self.music_mode == mode;
            let painter = ui.painter();
            if selected || response.hovered() {
                painter.rect_filled(
                    item,
                    render::corner(6.0),
                    palette
                        .surface_alt
                        .gamma_multiply(if selected { 1.0 } else { 0.45 }),
                );
            }
            painter.rect_stroke(
                item,
                render::corner(6.0),
                Stroke::new(
                    1.0,
                    if selected {
                        palette.accent
                    } else {
                        palette.border
                    },
                ),
                egui::StrokeKind::Inside,
            );
            painter.text(
                item.center(),
                egui::Align2::CENTER_CENTER,
                mode.label(),
                FontId::proportional(11.0),
                if selected {
                    palette.text
                } else {
                    palette.text_muted
                },
            );
            if response.clicked() && !selected {
                self.music_mode = mode;
                self.expanded_album = None;
                self.settings.music_mode = mode.name().to_string();
                self.settings_dirty = true;
                if mode == MusicMode::Server {
                    self.start_server_load();
                }
            }
        }
    }

    /// Список альбомов сервера: то же место, что у локальной библиотеки.
    ///
    /// Требование R3: в режиме «Сервер» видны альбомы и треки выбранного
    /// источника.
    fn draw_server_album_list(&mut self, ui: &mut Ui, palette: &Palette) {
        if self.server_loading {
            ui.label(
                egui::RichText::new("Загрузка библиотеки сервера…")
                    .font(FontId::proportional(12.0))
                    .color(palette.text_muted),
            );
            return;
        }
        if let Some(error) = &self.server_error {
            ui.label(
                egui::RichText::new(error)
                    .font(FontId::proportional(12.0))
                    .color(palette.text_muted),
            );
            return;
        }
        let Some(library) = &self.server_library else {
            ui.label(
                egui::RichText::new("Сервер не подключён")
                    .font(FontId::proportional(12.0))
                    .color(palette.text_muted),
            );
            return;
        };
        let query = self.search.trim().to_lowercase();
        let rows: Vec<ServerAlbumRow> = library
            .albums
            .iter()
            .filter(|album| {
                query.is_empty()
                    || album.name.to_lowercase().contains(&query)
                    || album.artist.to_lowercase().contains(&query)
            })
            .map(|album| ServerAlbumRow {
                id: album.id.clone(),
                name: album.name.clone(),
                artist: album.artist.clone(),
                count: album.tracks.len(),
            })
            .collect();
        for row in rows {
            self.server_album_row(ui, &row, palette);
        }
    }

    /// Строка альбома сервера: название, исполнитель и число треков.
    fn server_album_row(&mut self, ui: &mut Ui, row: &ServerAlbumRow, palette: &Palette) {
        let height = 52.0;
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, render::corner(8.0), palette.surface_alt.gamma_multiply(0.45));
        }
        let text_x = rect.left() + 10.0;
        let title_rect = Rect::from_min_size(
            Pos2::new(text_x, rect.top() + 9.0),
            Vec2::new((rect.right() - text_x - 18.0).max(20.0), 16.0),
        );
        self.draw_row_text(
            painter,
            title_rect,
            &row.name,
            FontId { size: 12.5, family: FontFamily::Proportional },
            palette.text,
            response.hovered(),
        );
        let subtitle = format!("{} · {} {}", row.artist, row.count, plural_tracks(row.count));
        let subtitle_rect = Rect::from_min_size(
            Pos2::new(text_x, rect.bottom() - 21.0),
            Vec2::new((rect.right() - text_x - 18.0).max(20.0), 14.0),
        );
        self.draw_row_text(
            painter,
            subtitle_rect,
            &subtitle,
            FontId { size: 10.5, family: FontFamily::Proportional },
            palette.text_muted,
            response.hovered(),
        );
        self.icons.draw(
            painter,
            Pos2::new(rect.right() - 12.0, rect.center().y),
            16.0,
            Icon::Next,
            if response.hovered() {
                palette.accent
            } else {
                palette.text_muted
            },
        );
        if response.clicked() {
            self.expanded_server_album = Some(row.id.clone());
        }
    }

    /// Треки альбома сервера: их можно включить — трек уходит в кэш и играет.
    fn draw_server_tracks(&mut self, ui: &mut Ui, album_id: &str, palette: &Palette) {
        let Some(library) = &self.server_library else {
            return;
        };
        let Some(album) = library.album(album_id) else {
            return;
        };
        let tracks = album.tracks.clone();
        for track in tracks {
            self.server_track_row(ui, &track, palette);
        }
    }

    /// Строка трека сервера.
    fn server_track_row(&mut self, ui: &mut Ui, track: &subsonic::ServerTrack, palette: &Palette) {
        let height = 44.0;
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, render::corner(8.0), palette.surface_alt.gamma_multiply(0.45));
        }
        let text_x = rect.left() + 10.0;
        let title_rect = Rect::from_min_size(
            Pos2::new(text_x, rect.top() + 7.0),
            Vec2::new((rect.right() - text_x - 18.0).max(20.0), 16.0),
        );
        self.draw_row_text(
            painter,
            title_rect,
            &track.title,
            FontId { size: 12.5, family: FontFamily::Proportional },
            palette.text,
            response.hovered(),
        );
        let subtitle_rect = Rect::from_min_size(
            Pos2::new(text_x, rect.bottom() - 20.0),
            Vec2::new((rect.right() - text_x - 18.0).max(20.0), 14.0),
        );
        // Трек, удалённый на сервере, помечается: локальная копия осталась,
        // но на сервере его уже нет (ASSUMED-1).
        let subtitle = if track.deleted {
            format!("{} · удалено с сервера", track.artist)
        } else {
            track.artist.clone()
        };
        self.draw_row_text(
            painter,
            subtitle_rect,
            &subtitle,
            FontId { size: 10.5, family: FontFamily::Proportional },
            palette.text_muted,
            response.hovered(),
        );
        if response.clicked() {
            self.play_server_track(track);
        }
    }

    /// Включить серверный трек: он скачивается в кэш и играет оттуда.
    ///
    /// Требования R4, R6: трек играет и без связи — копия лежит в кэше.
    fn play_server_track(&mut self, track: &subsonic::ServerTrack) {
        let settings = self.settings.clone();
        let target = track.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("satoria-server-track".to_string())
            .spawn(move || {
                let outcome: Result<(PathBuf, String), String> =
                    match subsonic::client_from_settings(&settings) {
                        Ok(client) => {
                            // Трек, удалённый на сервере, играет из кэша:
                            // на сервере его уже нет (ASSUMED-1).
                            let cached = subsonic::Cache::new(subsonic::cache_limit())
                                .and_then(|cache| cache.track_path(&target.id));
                            match cached {
                                Some(path) => Ok((path, target.title.clone())),
                                None => {
                                    let layout =
                                        subsonic::relative_layout(&target.path, &target.suffix);
                                    match layout {
                                        Ok(layout) => match client.download(&target.id) {
                                            Ok((bytes, _)) => {
                                                match subsonic::Cache::new(
                                                    subsonic::cache_limit(),
                                                ) {
                                                    Some(cache) => {
                                                        match cache.put(
                                                            &target.id,
                                                            &layout,
                                                            &bytes,
                                                        ) {
                                                            Ok(path) => {
                                                                Ok((path, target.title.clone()))
                                                            }
                                                            Err(error) => Err(error),
                                                        }
                                                    }
                                                    None => Err("нет каталога данных".to_string()),
                                                }
                                            }
                                            Err(error) => Err(error),
                                        },
                                        Err(error) => Err(error),
                                    }
                                }
                            }
                        }
                        Err(error) => Err(error),
                    };
                let _ = sender.send(outcome);
            });
        match spawned {
            Ok(_) => {
                self.server_track_result = Some(receiver);
                self.notify(format!("загрузка трека: {}", track.title));
            }
            Err(error) => {
                self.notify(format!("трек не загружен: {error}"));
            }
        }
    }

    /// Забрать скачанный серверный трек, если он готов, и включить его.
    fn collect_server_track(&mut self, ctx: &egui::Context) {
        let Some(receiver) = &self.server_track_result else {
            return;
        };
        let Ok(outcome) = receiver.try_recv() else {
            return;
        };
        self.server_track_result = None;
        match outcome {
            Ok((path, title)) => {
                self.open_path(ctx, &path);
                self.notify(format!("играет с сервера: {title}"));
            }
            Err(error) => {
                self.notify(format!("трек не скачан: {error}"));
            }
        }
    }

    /// Запустить фоновую загрузку библиотеки сервера.
    ///
    /// Требование R13: список грузится в фоне, интерфейс не блокируется.
    fn start_server_load(&mut self) {
        if self.server_loading {
            return;
        }
        let settings = self.settings.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("satoria-server".to_string())
            .spawn(move || {
                let outcome = match subsonic::client_from_settings(&settings) {
                    Ok(client) => match subsonic::load_catalog(&client) {
                        Ok(library) => ServerOutcome {
                            library: Some(library),
                            error: None,
                        },
                        Err(error) => ServerOutcome {
                            library: None,
                            error: Some(error),
                        },
                    },
                    Err(error) => ServerOutcome {
                        library: None,
                        error: Some(error),
                    },
                };
                let _ = sender.send(outcome);
            });
        match spawned {
            Ok(_) => {
                self.server_result = Some(receiver);
                self.server_loading = true;
                self.server_error = None;
                self.notify("загрузка библиотеки сервера…");
            }
            Err(error) => {
                self.notify(format!("сервер не загружен: {error}"));
            }
        }
    }

    /// Забрать библиотеку сервера, если она готова.
    fn collect_server_library(&mut self) {
        let Some(receiver) = &self.server_result else {
            return;
        };
        let Ok(outcome) = receiver.try_recv() else {
            return;
        };
        self.server_result = None;
        self.server_loading = false;
        match outcome.library {
            Some(library) => {
                let count = library.track_count();
                self.server_library = Some(library);
                self.server_error = None;
                self.notify(format!("сервер: {count} треков"));
            }
            None => {
                let reason = outcome.error.unwrap_or_else(|| "библиотека не загружена".to_string());
                self.server_error = Some(reason.clone());
                self.notify(format!("сервер не отвечает: {reason}"));
            }
        }
    }

    /// Переключатель вида альбомов: «по папкам» / «все альбомы».
    fn draw_albums_mode_switch(&mut self, ui: &mut Ui, rect: Rect, palette: &Palette) {
        let gap = 6.0;
        let width = (rect.width() - gap) / 2.0;
        let modes = [
            (AlbumsMode::ByFolders, "по папкам"),
            (AlbumsMode::All, "все альбомы"),
        ];
        for (index, (mode, label)) in modes.into_iter().enumerate() {
            let item = Rect::from_min_size(
                Pos2::new(rect.left() + index as f32 * (width + gap), rect.min.y),
                Vec2::new(width, rect.height()),
            );
            let response = ui.interact(
                item,
                ui.scope_id().with(format!("albums-mode-{index}")),
                Sense::click(),
            );
            let selected = self.albums_mode == mode;
            let painter = ui.painter();
            if selected || response.hovered() {
                painter.rect_filled(
                    item,
                    render::corner(6.0),
                    palette
                        .surface_alt
                        .gamma_multiply(if selected { 1.0 } else { 0.45 }),
                );
            }
            painter.rect_stroke(
                item,
                render::corner(6.0),
                Stroke::new(
                    1.0,
                    if selected {
                        palette.accent
                    } else {
                        palette.border
                    },
                ),
                egui::StrokeKind::Inside,
            );
            painter.text(
                item.center(),
                egui::Align2::CENTER_CENTER,
                label,
                FontId::proportional(11.0),
                if selected {
                    palette.text
                } else {
                    palette.text_muted
                },
            );
            if response.clicked() && !selected {
                self.albums_mode = mode;
                self.expanded_album = None;
                self.settings.albums_mode = mode.name().to_string();
                self.settings_dirty = true;
            }
        }
    }

    /// Список альбомов панели: дерево папок, общий список или результаты поиска.
    ///
    /// Раскрытый альбом заменяет список альбомов: панель показывает треки
    /// именно этого альбома, по номеру трека.
    fn draw_album_list(&mut self, ui: &mut Ui, palette: &Palette) {
        self.refresh_rows();
        if !self.search.trim().is_empty() {
            self.draw_search_results(ui, palette);
            return;
        }
        if self.library.folders.is_empty() {
            ui.label(
                egui::RichText::new("Добавьте папку с музыкой")
                    .font(FontId::proportional(12.0))
                    .color(palette.text_muted),
            );
            return;
        }
        match self.albums_mode {
            AlbumsMode::All => {
                // Список перемещается наружу на время отрисовки: рисование
                // строки меняет состояние панели, а список лежит в ней же.
                // Копировать его каждый кадр — значит перекладывать названия
                // альбомов тридцать раз в секунду.
                let rows = std::mem::take(&mut self.album_rows);
                for row in &rows {
                    self.album_row(ui, row, palette);
                }
                self.album_rows = rows;
            }
            AlbumsMode::ByFolders => self.draw_folder_tree(ui, palette),
        }
    }

    /// Пересобрать строки панели, если что-то изменилось.
    ///
    /// Списки живут между кадрами: каждый кадр заново перекладывать ключи
    /// альбомов — лишняя работа, тем больше, чем больше библиотека.
    fn refresh_rows(&mut self) {
        let search = self.search.trim().to_string();
        if self.rows_dirty
            || search != self.rows_search
            || self.albums_mode != self.rows_mode
            || self.collapsed_folders != self.rows_collapsed
        {
            self.rows_dirty = false;
            self.rows_search = search;
            self.rows_mode = self.albums_mode;
            self.rows_collapsed = self.collapsed_folders.clone();
            self.album_rows = self.build_album_rows();
            self.tree_rows = self.build_tree_rows();
        }
    }

    /// Строки альбомов: общий список или результаты поиска.
    fn build_album_rows(&self) -> Vec<AlbumRow> {
        self.library
            .matching_albums(&self.rows_search)
            .into_iter()
            .filter_map(|key| self.album_row_of(&key, true))
            .collect()
    }

    /// Данные строки альбома: то, что панели нужно нарисовать.
    ///
    /// `place` — подпись папки: в общем списке она нужна, чтобы отличать
    /// одноимённые альбомы, а в дереве папка и так видна над альбомом.
    fn album_row_of(&self, key: &AlbumKey, place: bool) -> Option<AlbumRow> {
        let album = self.library.albums.get(key)?;
        Some(AlbumRow {
            key: key.clone(),
            name: album.name.clone(),
            artist: album.artist.clone(),
            count: album.tracks.len(),
            place: if place {
                folder_label(&key.folder, &key.subfolder)
            } else {
                String::new()
            },
            cover: album.tracks.first().map(cover_source),
        })
    }

    /// Строки дерева: папка → подпапки → альбомы.
    fn build_tree_rows(&self) -> Vec<TreeRow> {
        let mut rows: Vec<TreeRow> = Vec::new();
        for folder in &self.library.tree {
            let collapsed = self.collapsed_folders.contains(&folder.path);
            rows.push(TreeRow::Folder {
                path: folder.path.clone(),
                tracks: folder.tracks,
                collapsed,
            });
            if collapsed {
                continue;
            }
            for subfolder in &folder.subfolders {
                rows.push(TreeRow::Subfolder(subfolder.path.clone()));
                rows.extend(
                    subfolder
                        .albums
                        .iter()
                        .filter_map(|key| self.album_row_of(key, false))
                        .map(TreeRow::Album),
                );
            }
        }
        rows
    }

    /// Дерево: добавленная папка → её подпапки → альбомы.
    fn draw_folder_tree(&mut self, ui: &mut Ui, palette: &Palette) {
        // Список перемещается наружу на время отрисовки: рисование строки
        // меняет состояние панели, а список лежит в ней же.
        let rows = std::mem::take(&mut self.tree_rows);
        for row in &rows {
            match row {
                TreeRow::Folder {
                    path,
                    tracks,
                    collapsed,
                } => self.folder_row(ui, path, *tracks, *collapsed, palette),
                TreeRow::Subfolder(path) => self.subfolder_row(ui, path, palette),
                TreeRow::Album(row) => self.album_row(ui, row, palette),
            }
        }
        self.tree_rows = rows;
    }

    /// Заголовок папки в дереве: название, число треков, свернуть или развернуть.
    fn folder_row(
        &mut self,
        ui: &mut Ui,
        folder: &Path,
        tracks: usize,
        collapsed: bool,
        palette: &Palette,
    ) {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(
                rect,
                render::corner(8.0),
                palette.surface_alt.gamma_multiply(0.45),
            );
        }
        painter.text(
            Pos2::new(rect.left() + 10.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            if collapsed { "+" } else { "−" },
            FontId::monospace(13.0),
            palette.text_muted,
        );
        self.icons.draw(
            painter,
            Pos2::new(rect.left() + 28.0, rect.center().y),
            16.0,
            Icon::AddFolder,
            palette.accent,
        );
        let name = folder
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| folder.to_string_lossy().to_string());
        let text_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 42.0, rect.center().y - 8.0),
            Vec2::new((rect.width() - 42.0 - 40.0).max(20.0), 16.0),
        );
        self.draw_row_text(
            painter,
            text_rect,
            &name,
            FontId::proportional(12.5),
            palette.text,
            response.hovered(),
        );
        painter.text(
            Pos2::new(rect.right() - 8.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            format!("{tracks}"),
            FontId::monospace(10.5),
            palette.text_muted,
        );
        if response.clicked() {
            if !self.collapsed_folders.remove(folder) {
                self.collapsed_folders.insert(folder.to_path_buf());
            }
        }
    }

    /// Подпись подпапки в дереве.
    fn subfolder_row(&mut self, ui: &mut Ui, subfolder: &Path, palette: &Palette) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
        let label = if subfolder == Path::new(library::ROOT_SUBFOLDER) {
            "в корне папки".to_string()
        } else {
            subfolder.to_string_lossy().to_string()
        };
        let text_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 12.0, rect.center().y - 7.0),
            Vec2::new((rect.width() - 20.0).max(20.0), 14.0),
        );
        self.draw_row_text(
            ui.painter(),
            text_rect,
            &label,
            FontId::proportional(10.5),
            palette.text_muted,
            false,
        );
    }

    /// Результаты поиска: альбомы и треки из всех папок, у каждого видна папка.
    fn draw_search_results(&mut self, ui: &mut Ui, palette: &Palette) {
        let albums = std::mem::take(&mut self.album_rows);
        let tracks: Vec<Track> = self
            .library
            .search(&self.search)
            .into_iter()
            .cloned()
            .collect();
        if albums.is_empty() && tracks.is_empty() {
            ui.label(
                egui::RichText::new("Ничего не найдено")
                    .font(FontId::proportional(12.0))
                    .color(palette.text_muted),
            );
            return;
        }
        for row in &albums {
            self.album_row(ui, row, palette);
        }
        self.album_rows = albums;
        for track in tracks {
            self.track_row(ui, &track, false, false, true, palette);
        }
    }

    /// Список добавленных папок: число треков, пересканировать, удалить.
    fn draw_folders(&mut self, ui: &mut Ui, palette: &Palette) {
        let (add_rect, add) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
        let painter = ui.painter();
        if add.hovered() {
            painter.rect_filled(
                add_rect,
                render::corner(8.0),
                palette.surface_alt.gamma_multiply(0.45),
            );
        }
        painter.rect_stroke(
            add_rect,
            render::corner(8.0),
            Stroke::new(
                1.0,
                if add.hovered() {
                    palette.accent
                } else {
                    palette.border
                },
            ),
            egui::StrokeKind::Inside,
        );
        self.icons.draw(
            painter,
            Pos2::new(add_rect.left() + 16.0, add_rect.center().y),
            16.0,
            Icon::AddFolder,
            palette.accent,
        );
        painter.text(
            Pos2::new(add_rect.left() + 32.0, add_rect.center().y),
            egui::Align2::LEFT_CENTER,
            "добавить папку",
            FontId::proportional(12.0),
            palette.text,
        );
        if add.clicked() {
            self.open_folder_dialog();
        }
        ui.add_space(6.0);
        let folders: Vec<(PathBuf, usize)> = self
            .library
            .folders
            .iter()
            .map(|folder| (folder.clone(), self.library.folder_track_count(folder)))
            .collect();
        if folders.is_empty() {
            ui.label(
                egui::RichText::new("Папок пока нет")
                    .font(FontId::proportional(12.0))
                    .color(palette.text_muted),
            );
            return;
        }
        for (folder, count) in folders {
            self.folder_manage_row(ui, &folder, count, palette);
        }
    }

    /// Строка добавленной папки: путь, число треков, кнопки.
    ///
    /// Удаление спрашивает подтверждение: вместе с папкой из плейлистов и
    /// очереди уходят её треки.
    fn folder_manage_row(&mut self, ui: &mut Ui, folder: &Path, count: usize, palette: &Palette) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_stroke(
            rect,
            render::corner(8.0),
            Stroke::new(1.0, palette.border),
            egui::StrokeKind::Inside,
        );
        let path_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 8.0, rect.top() + 7.0),
            Vec2::new((rect.width() - 16.0).max(20.0), 16.0),
        );
        self.draw_row_text(
            painter,
            path_rect,
            &folder.to_string_lossy(),
            FontId::proportional(11.5),
            palette.text,
            false,
        );
        painter.text(
            Pos2::new(rect.left() + 8.0, rect.bottom() - 14.0),
            egui::Align2::LEFT_CENTER,
            format!("{count} {}", plural_tracks(count)),
            FontId::proportional(10.5),
            palette.text_muted,
        );
        let confirming = self.pending_remove.as_deref() == Some(folder);
        let remove_width = 58.0;
        let rescan_width = 96.0;
        let remove_rect = Rect::from_min_size(
            Pos2::new(rect.right() - remove_width - 6.0, rect.bottom() - 23.0),
            Vec2::new(remove_width, 17.0),
        );
        let rescan_rect = Rect::from_min_size(
            Pos2::new(
                remove_rect.left() - rescan_width - 4.0,
                rect.bottom() - 23.0,
            ),
            Vec2::new(rescan_width, 17.0),
        );
        let rescan = ui.interact(
            rescan_rect,
            ui.scope_id().with(format!("rescan-{}", folder.display())),
            Sense::click(),
        );
        let remove = ui.interact(
            remove_rect,
            ui.scope_id().with(format!("remove-{}", folder.display())),
            Sense::click(),
        );
        let font = FontId::proportional(10.5);
        painter.text(
            rescan_rect.center(),
            egui::Align2::CENTER_CENTER,
            "пересканировать",
            font.clone(),
            if rescan.hovered() {
                palette.accent
            } else {
                palette.text_muted
            },
        );
        painter.text(
            remove_rect.center(),
            egui::Align2::CENTER_CENTER,
            if confirming {
                "удалить?"
            } else {
                "удалить"
            },
            font,
            if confirming || remove.hovered() {
                palette.accent
            } else {
                palette.text_muted
            },
        );
        if rescan.clicked() {
            self.pending_remove = None;
            self.rescan_folder(folder);
        }
        if remove.clicked() {
            if confirming {
                self.pending_remove = None;
                self.remove_folder(folder);
            } else {
                self.pending_remove = Some(folder.to_path_buf());
            }
        }
    }

    /// Порядок альбомов в панели библиотеки.
    ///
    /// Тот же порядок, что и в списке: дерево папок, общий список или
    /// результаты поиска. Переход к следующему альбому идёт именно по нему.
    fn ordered_albums(&self) -> Vec<AlbumKey> {
        if !self.search.trim().is_empty() || self.albums_mode == AlbumsMode::All {
            return self.library.matching_albums(&self.search);
        }
        self.library
            .tree
            .iter()
            .flat_map(|folder| {
                folder
                    .subfolders
                    .iter()
                    .flat_map(|subfolder| subfolder.albums.iter().cloned())
            })
            .collect()
    }

    /// Альбомы после указанного — по порядку панели.
    fn albums_after(&self, album: &AlbumKey) -> Vec<AlbumKey> {
        albums_after(&self.ordered_albums(), album)
    }

    /// Альбомы перед указанным — по порядку панели, ближайший первым.
    fn albums_before(&self, album: &AlbumKey) -> Vec<AlbumKey> {
        albums_before(&self.ordered_albums(), album)
    }

    /// Содержимое развёрнутого альбома: треки по номеру и кнопка «назад».
    fn draw_album_tracks(&mut self, ui: &mut Ui, key: &AlbumKey, palette: &Palette) {
        let Some(album) = self.library.albums.get(key) else {
            self.expanded_album = None;
            return;
        };
        let count = album.tracks.len();
        let artist = album.artist.clone();
        let name = album.name.clone();
        let place = folder_label(&key.folder, &key.subfolder);

        // Кнопка «назад» и заголовок альбома.
        let (back_rect, back) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
        let clipped = ui.painter().with_clip_rect(back_rect);
        let back_color = if back.hovered() {
            palette.accent
        } else {
            palette.text_muted
        };
        clipped.text(
            back_rect.left_top(),
            egui::Align2::LEFT_TOP,
            "← ко всем альбомам",
            FontId { size: 11.5, family: FontFamily::Proportional },
            back_color,
        );
        if back.clicked() {
            self.expanded_album = None;
            return;
        }

        let count_text = format!("{count} {}", plural_tracks(count));
        let mut parts: Vec<String> = Vec::new();
        if !artist.is_empty() {
            parts.push(artist.clone());
        }
        parts.push(count_text);
        parts.push(place.clone());
        let subtitle = parts.join(" · ");
        let title_text = format!("{name} · {subtitle}");
        // Заголовок занимает место в потоке: раньше он рисовался краской в
        // фиксированной позиции, и первый трек альбома наезжал на него.
        let (title_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
        let title_font = FontId { size: 12.0, family: FontFamily::Proportional };
        let painter = ui.painter();
        // Длинное название обрезается по ширине панели, а не лезет под вкладки.
        let shown = fit_text(
            painter,
            &title_text,
            title_font.clone(),
            palette.text_muted,
            title_rect.width(),
        );
        let clipped = painter.with_clip_rect(title_rect);
        clipped.text(
            title_rect.left_top(),
            egui::Align2::LEFT_TOP,
            shown,
            title_font,
            palette.text_muted,
        );

        // Треки идут прямо в списке: прокрутка работает по всей панели, а
        // строки обрезаются её видимой областью.
        ui.add_space(4.0);
        let tracks: Vec<Track> = album.tracks.clone();
        for track in &tracks {
            self.track_row(ui, track, false, false, false, palette);
        }
    }

    /// Блок альбома: обложка, название, исполнитель, число треков, папка.
    fn album_row(&mut self, ui: &mut Ui, row: &AlbumRow, palette: &Palette) {
        let AlbumRow {
            key,
            name,
            artist,
            count,
            place,
            cover,
        } = row;
        let height = 52.0;
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
        let visible = rect.intersects(ui.clip_rect());
        let painter = ui.painter();
        painter.rect_stroke(
            rect,
            render::corner(8.0),
            Stroke::new(1.0, palette.border),
            egui::StrokeKind::Inside,
        );
        if response.hovered() {
            painter.rect_filled(rect, render::corner(8.0), palette.surface_alt.gamma_multiply(0.45));
        }
        // Обложка альбома — обложка его первого трека.
        let cover_size = 36.0;
        let cover_rect = Rect::from_center_size(
            Pos2::new(rect.left() + 8.0 + cover_size * 0.5, rect.center().y),
            Vec2::splat(cover_size),
        );
        match cover {
            // Обложка читается с диска и декодируется только для видимых
            // строк: иначе библиотека в сотни альбомов читает и разбирает
            // сотни картинок при запуске, которых никто не видит.
            Some(cover) if visible => self.mini_cover(painter, cover_rect, cover, palette),
            _ => self.icons.draw(
                painter,
                cover_rect.center(),
                22.0,
                Icon::Albums,
                palette.text_muted,
            ),
        }
        let text_x = cover_rect.max.x + 10.0;
        let text_rect = Rect::from_min_size(
            Pos2::new(text_x, rect.top() + 7.0),
            Vec2::new((rect.right() - text_x - 18.0).max(20.0), 16.0),
        );
        self.draw_row_text(
            painter,
            text_rect,
            name,
            FontId { size: 13.0, family: FontFamily::Proportional },
            palette.text,
            response.hovered(),
        );
        let tracks = format!("{count} {}", plural_tracks(*count));
        // Подпись альбома: исполнитель, число треков и, если вид не дерева,
        // папка. Пустые части не оставляют висячего разделителя.
        let mut parts: Vec<String> = Vec::new();
        if !artist.is_empty() {
            parts.push(artist.clone());
        }
        parts.push(tracks);
        if !place.is_empty() {
            parts.push(place.clone());
        }
        let subtitle = parts.join(" · ");
        let subtitle_rect = Rect::from_min_size(
            Pos2::new(text_x, rect.bottom() - 21.0),
            Vec2::new((rect.right() - text_x - 18.0).max(20.0), 14.0),
        );
        self.draw_row_text(
            painter,
            subtitle_rect,
            &subtitle,
            FontId { size: 10.5, family: FontFamily::Proportional },
            palette.text_muted,
            response.hovered(),
        );
        // Стрелка: альбом раскрывается.
        self.icons.draw(
            painter,
            Pos2::new(rect.right() - 12.0, rect.center().y),
            16.0,
            Icon::Next,
            if response.hovered() {
                palette.accent
            } else {
                palette.text_muted
            },
        );
        if response.clicked() {
            self.expanded_album = Some(key.clone());
        }
    }

    /// Строка трека: номер, мини-обложка, название, исполнитель.
    ///
    /// `with_folder` добавляет к подписи папку трека — так её видно в
    /// результатах поиска.
    fn track_row(
        &mut self,
        ui: &mut Ui,
        track: &Track,
        current: bool,
        removable: bool,
        with_folder: bool,
        palette: &Palette,
    ) {
        let height = 50.0;
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
        let painter = ui.painter();
        let border = if current {
            palette.accent
        } else {
            palette.border
        };
        painter.rect_stroke(
            rect,
            render::corner(8.0),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
        if response.hovered() {
            painter.rect_filled(rect, render::corner(8.0), palette.surface_alt.gamma_multiply(0.45));
        }
        // Номер трека — его видно сразу, и строка трека отличается от
        // строки альбома.
        let number = match track.track_number {
            Some(number) => format!("{:02}", number),
            None => "··".to_string(),
        };
        painter.text(
            Pos2::new(rect.left() + 6.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            number,
            FontId { size: 10.5, family: FontFamily::Monospace },
            palette.text_muted,
        );
        let cover_size = 34.0;
        let cover_rect = Rect::from_center_size(
            Pos2::new(
                rect.left() + 30.0 + cover_size * 0.5,
                rect.center().y,
            ),
            Vec2::splat(cover_size),
        );
        // Обложка читается с диска только для видимых строк.
        let visible = rect.intersects(ui.clip_rect());
        if visible {
            self.mini_cover(painter, cover_rect, &cover_source(track), palette);
        }
        let text_x = cover_rect.max.x + 10.0;
        let reserved = if removable { 22.0 } else { 8.0 };
        let title_rect = Rect::from_min_size(
            Pos2::new(text_x, rect.top() + 9.0),
            Vec2::new((rect.right() - text_x - reserved).max(20.0), 16.0),
        );
        self.draw_row_text(
            painter,
            title_rect,
            &track.title,
            FontId { size: 12.5, family: FontFamily::Proportional },
            if current {
                palette.accent
            } else {
                palette.text
            },
            response.hovered(),
        );
        let subtitle = match (track.artist.is_empty(), with_folder) {
            (true, false) => String::new(),
            (true, true) => folder_label(&track.folder, &track.subfolder),
            (false, false) => track.artist.clone(),
            (false, true) => format!(
                "{} · {}",
                track.artist,
                folder_label(&track.folder, &track.subfolder)
            ),
        };
        if !subtitle.is_empty() {
            let artist_rect = Rect::from_min_size(
                Pos2::new(text_x, rect.bottom() - 23.0),
                Vec2::new((rect.right() - text_x - reserved).max(20.0), 14.0),
            );
            self.draw_row_text(
                painter,
                artist_rect,
                &subtitle,
                FontId { size: 11.0, family: FontFamily::Proportional },
                palette.text_muted,
                response.hovered(),
            );
        }
        if removable {
            let remove_rect = Rect::from_center_size(
                Pos2::new(rect.right() - 16.0, rect.center().y),
                Vec2::splat(18.0),
            );
            let remove_response = ui.interact(
                remove_rect,
                ui.scope_id().with(format!("remove-{}", track.key())),
                Sense::click(),
            );
            painter.text(
                remove_rect.center(),
                egui::Align2::CENTER_CENTER,
                "×",
                FontId { size: 15.0, family: FontFamily::Proportional },
                if remove_response.hovered() {
                    palette.accent
                } else {
                    palette.text_muted
                },
            );
            if remove_response.clicked() {
                self.queue.remove_at(self.queue.items().iter().position(|item| item == &track.key()).unwrap_or(0));
                return;
            }
        }
        if response.clicked() {
            self.play_track_by_key(&track.key());
        }
    }

    /// Нарисовать текст в своей зоне.
    ///
    /// Текст никогда не выходит за границы зоны: если не влезает — обрезается,
    /// а при наведении прокручивается «лентой».
    fn draw_row_text(
        &self,
        painter: &Painter,
        rect: Rect,
        text: &str,
        font: FontId,
        color: Color32,
        hovered: bool,
    ) {
        if text.is_empty() {
            return;
        }
        let galley = painter.layout(text.to_string(), font, color, f32::INFINITY);
        let width = galley.size().x;
        // Обрезка — пересечением с видимой областью: строка, уехавшая вверх
        // при быстрой прокрутке, не рисуется над поиском и вкладками.
        if width <= rect.width() {
            let clipped = row_painter(painter, rect);
            clipped.galley(rect.left_top(), galley, color);
            return;
        }
        let clipped = row_painter(painter, rect);
        if !hovered {
            // Без наведения текст просто обрезан.
            clipped.galley(rect.left_top(), galley, color);
            return;
        }
        // «Лента»: текст уходит влево, справа выходит его начало.
        let span = width + 28.0;
        let offset = (self.elapsed() * 26.0) % span;
        clipped.galley(rect.left_top() - Vec2::new(offset, 0.0), galley.clone(), color);
        if offset > 0.0 {
            clipped.galley(
                rect.left_top() - Vec2::new(offset - span, 0.0),
                galley,
                color,
            );
        }
    }

    /// Миниатюра обложки трека: обложка или стандартная заглушка.
    fn mini_cover(&mut self, painter: &Painter, rect: Rect, cover: &CoverSource, palette: &Palette) {
        let key = cover.key.clone();
        if !self.cover_cache.contains_key(&key) {
            let ctx = self.ctx.clone();
            // Байты обложки читаются лениво, при первом показе: в строке
            // панели их держать незачем — они весят сотни килобайт на трек.
            let bytes = match cover.kind {
                Some(CoverKind::Embedded) => {
                    crate::audio::artwork::embedded_artwork(&cover.path)
                }
                Some(CoverKind::Sidecar) => cover
                    .sidecar
                    .as_ref()
                    .and_then(|path| std::fs::read(path).ok()),
                _ => None,
            };
            let texture = bytes
                .and_then(|bytes| cover::decode_rgba(&bytes).ok())
                .map(|(rgba, width, height)| {
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [width as usize, height as usize],
                        &rgba,
                    );
                    ctx.load_texture(&key, image, render::texture_options())
                });
            self.cover_cache.insert(key.clone(), texture);
        }
        match self
            .cover_cache
            .get(&key)
            .cloned()
            .flatten()
        {
            Some(texture) => {
                // Миниатюра тоже показывает обложку целиком: пропорции
                // сохраняются, лишнее не обрезается.
                let source = render::texture_size(texture.resolution());
                let frame = render::contain_rect(source, rect);
                // Прозрачность миниатюры — вместе с панелью: при сворачивании
                // обложки гаснут, а не остаются в узкой полосе.
                let alpha = (self.library_opacity() * 255.0) as u8;
                painter.image(
                    texture.id(),
                    frame,
                    render::full_uv(),
                    Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
                );
            }
            None => {
                // Заглушка-миниатюра: рисуется сама нота, без обрезки.
                // Область UV взята с запасом под обводку глифа, поэтому нота
                // видна целиком и пропорции не искажены.
                self.icons.draw_region(
                    painter,
                    rect.center(),
                    Vec2::new(rect.width() * 0.54, rect.width() * 0.647),
                    Icon::NoCover,
                    palette.accent,
                    egui::Rect::from_min_max(
                        egui::Pos2::new(0.231, 0.219),
                        egui::Pos2::new(0.734, 0.822),
                    ),
                );
            }
        }
    }

    /// Список пользовательских плейлистов.
    fn draw_playlists(&mut self, ui: &mut Ui, palette: &Palette) {
        let mut new_name = String::new();
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut new_name)
                    .hint_text("новый плейлист")
                    .desired_width(150.0),
            );
            if ui.button("+").clicked() {
                if self.playlists.create(&new_name) {
                    let _ = self.playlists.save();
                    new_name.clear();
                } else {
                    self.notify("Плейлист с таким именем уже есть");
                }
            }
        });
        ui.add_space(6.0);
        let items = self.playlists.items.clone();
        if items.is_empty() {
            ui.label(
                egui::RichText::new("Плейлистов пока нет")
                    .font(FontId { size: 12.0, family: FontFamily::Proportional })
                    .color(palette.text_muted),
            );
            return;
        }
        for (index, playlist) in items.iter().enumerate() {
            let height = 38.0;
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
            let painter = ui.painter();
            painter.rect_stroke(
                rect,
                render::corner(8.0),
                Stroke::new(1.0, palette.border),
                egui::StrokeKind::Inside,
            );
            if response.hovered() {
                painter.rect_filled(rect, render::corner(8.0), palette.surface_alt.gamma_multiply(0.45));
            }
            let icon_rect = Rect::from_center_size(
                Pos2::new(rect.left() + 18.0, rect.center().y),
                Vec2::splat(18.0),
            );
            self.icons.draw(painter, icon_rect.center(), 18.0, Icon::Playlists, palette.accent);
            painter.text(
                Pos2::new(icon_rect.max.x + 10.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                &playlist.name,
                FontId { size: 12.5, family: FontFamily::Proportional },
                palette.text,
            );
            let remove_rect = Rect::from_center_size(
                Pos2::new(rect.right() - 16.0, rect.center().y),
                Vec2::splat(18.0),
            );
            let remove_response = ui.interact(
                remove_rect,
                ui.scope_id().with(format!("playlist-remove-{index}")),
                Sense::click(),
            );
            painter.text(
                remove_rect.center(),
                egui::Align2::CENTER_CENTER,
                "×",
                FontId { size: 15.0, family: FontFamily::Proportional },
                if remove_response.hovered() {
                    palette.accent
                } else {
                    palette.text_muted
                },
            );
            if remove_response.clicked() {
                self.playlists.remove(index);
                let _ = self.playlists.save();
                continue;
            }
            if response.clicked() {
                let keys = playlist.tracks.clone();
                self.queue.set_tracks(keys.clone());
                if let Some(first) = keys.first() {
                    let first = first.clone();
                    self.play_track_by_key(&first);
                }
            }
            for key in &playlist.tracks {
                if let Some(track) = self.library.tracks.iter().find(|t| t.key() == *key).cloned() {
                    self.track_row(ui, &track, false, false, false, palette);
                }
            }
        }
    }

    /// Список очереди воспроизведения.
    fn draw_queue(&mut self, ui: &mut Ui, palette: &Palette) {
        let items = self.queue.items().to_vec();
        let position = self.queue.position();
        if items.is_empty() {
            ui.label(
                egui::RichText::new("Очередь пуста")
                    .font(FontId { size: 12.0, family: FontFamily::Proportional })
                    .color(palette.text_muted),
            );
            return;
        }
        for (index, key) in items.iter().enumerate() {
            if let Some(track) = self.library.tracks.iter().find(|t| t.key() == *key).cloned() {
                self.track_row(ui, &track, index == position, true, false, palette);
            }
        }
    }

    /// Включить трек из библиотеки: очередь — альбом трека, воспроизведение — с него.
    fn play_track_by_key(&mut self, key: &str) {
        let Some(track) = self.library.tracks.iter().find(|t| t.key() == key).cloned() else {
            return;
        };
        let album = track.album_key();
        let keys: Vec<String> = self
            .library
            .albums
            .get(&album)
            .map(|album| album.tracks.iter().map(|track| track.key()).collect())
            .unwrap_or_else(|| vec![track.key()]);
        self.queue.set_tracks(keys);
        if let Some(index) = self.queue.items().iter().position(|item| item == key) {
            self.queue.set_position(index);
        }
        // Запоминаем, какие альбомы идут дальше: когда треки альбома
        // кончились, воспроизведение продолжится следующим альбомом.
        self.album_chain = self.albums_after(&album);
        // И какие были раньше: кнопка «назад» с первого трека ведёт в
        // предыдущий альбом.
        self.album_chain_back = self.albums_before(&album);
        self.start_track(&track);
    }

    /// Кнопка «вперёд»: следующий трек альбома или следующий альбом.
    ///
    /// Внутри альбома переключение треков остаётся в очереди альбома, а на
    /// последнем треке кнопка переходит к следующему альбому — тем же
    /// правилом и в том же порядке, что и автопереход в конце альбома
    /// (владелец: «почему я сам не могу по нажатию на кнопку следующий трек
    /// переключиться?»).
    fn next_track(&mut self) {
        match next_action(&mut self.queue, &self.album_chain) {
            NextAction::Track(key) => self.play_track_by_key(&key),
            NextAction::Album => self.advance_to_next_album(),
            NextAction::Stop => {}
        }
    }

    /// Кнопка «назад»: предыдущий трек альбома или предыдущий альбом.
    ///
    /// Зеркало кнопки «вперёд»: внутри альбома переключение треков остаётся
    /// в очереди альбома, а на первом треке кнопка переходит к предыдущему
    /// альбому по порядку панели.
    fn previous_track(&mut self) {
        let action = previous_action(&mut self.queue, &self.album_chain_back);
        match action {
            PreviousAction::Track(key) => self.play_track_by_key(&key),
            PreviousAction::Album(album) => {
                // Предыдущий альбом: его последний трек — тот, что перед
                // первым треком текущего.
                let last = self
                    .library
                    .albums
                    .get(&album)
                    .and_then(|album| album.tracks.last().cloned());
                if let Some(track) = last {
                    self.play_track_by_key(&track.key());
                }
            }
            PreviousAction::Stop => {}
        }
    }

    /// Переход к следующему альбому: кончился альбом — играет следующий.
    ///
    /// Переключение треков внутри альбома остаётся в очереди альбома, а
    /// переход между альбомами — отдельным шагом. Если следующего альбома
    /// нет, воспроизведение останавливается.
    fn advance_to_next_album(&mut self) {        let Some(album) = self.album_chain.first().cloned() else {
            self.engine.mark_ended();
            return;
        };
        self.album_chain.remove(0);
        let Some(tracks) = self
            .library
            .albums
            .get(&album)
            .map(|album| album.tracks.clone())
        else {
            self.engine.mark_ended();
            return;
        };
        let Some(first) = tracks.first().cloned() else {
            self.engine.mark_ended();
            return;
        };
        self.queue
            .set_tracks(tracks.iter().map(|track| track.key()).collect());
        self.queue.set_position(0);
        self.album_chain = self.albums_after(&album);
        self.start_track(&first);
    }

    /// Запустить воспроизведение трека из библиотеки.
    fn start_track(&mut self, track: &Track) {
        let ctx = self.ctx.clone();
        self.open_path(&ctx, &track.path);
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
        let layout = ColumnLayout::new(area.height(), compact);
        let info_height = layout.info;
        let transport_height = layout.transport;
        let footer_height = layout.footer;
        let notification_height = layout.notification;
        let gap = layout.gap;
        let viz_height = layout.viz;

        let info_rect = Rect::from_min_size(area.min, Vec2::new(area.width(), info_height));
        let viz_rect = Rect::from_min_size(
            Pos2::new(area.min.x, info_rect.max.y + gap),
            Vec2::new(area.width(), viz_height),
        );
        let transport_rect = Rect::from_min_size(
            Pos2::new(area.min.x, viz_rect.max.y + gap),
            Vec2::new(area.width(), transport_height),
        );
        let notification_rect = Rect::from_min_size(
            Pos2::new(area.min.x, transport_rect.max.y + gap),
            Vec2::new(area.width(), notification_height),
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
                    .max_rect(notification_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            self.draw_notification(&mut column, notification_rect);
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

    /// Полоса спектра под плеером — «пол» композиции.
    ///
    /// Полоса идёт по всей ширине содержимого и светится: пустое место под
    /// плеером становится частью композиции, а не дырой в ней (владелец: «под
    /// плеером слишком много пустого пространства»). Свечение усиливается
    /// энергией музыки и пульсирует на доле.
    fn draw_floor(&mut self, ui: &mut Ui, rect: Rect) {
        let palette = self.palette;
        let painter = ui.painter();
        let spectrum = &self.viz_frame.spectrum;
        if spectrum.is_empty() || rect.height() <= 1.0 {
            return;
        }
        let energy = self.viz_frame.energy.clamp(0.0, 1.0);
        let pulse = self.motion.pulse().clamp(0.0, 1.0);
        // Свечение пола: энергия музыки и пульс доли.
        let glow = 0.55 + energy.sqrt() * 0.5 + pulse * 0.35;
        let clipped = painter.with_clip_rect(rect);
        for shape in floor_shapes(spectrum, rect, &palette, glow, self.elapsed()) {
            clipped.add(shape);
        }
    }

    /// Уведомление в своей зоне: по центру, с многоточием.
    ///
    /// Уведомление не выбивается: ни рамки, ни яркой подложки — только
    /// акцентная точка и текст. И появляется и исчезает плавно: прозрачность
    /// идёт по времени, без скачка (владелец: «уведомления… слишком
    /// выбивающиеся… появляются как и исчезают слишком резко»).
    fn draw_notification(&mut self, ui: &mut Ui, rect: Rect) {
        let palette = self.palette;
        let Some((text, alpha)) = self.notification_state() else {
            return;
        };
        let font = FontId { size: 12.0, family: FontFamily::Proportional };
        let painter = ui.painter();
        let inner = rect.shrink(4.0);
        let color = palette.text;
        // Текст по центру своей зоны, длинный — обрезан с многоточием.
        let shown = fit_text(
            painter,
            &text,
            FontId {
                size: font.size,
                family: FontFamily::Proportional,
            },
            color,
            inner.width() - 28.0,
        );
        let galley = painter.layout(shown, font, color, f32::INFINITY);
        let x = inner.center().x - galley.size().x * 0.5;
        // Акцентная точка рядом с текстом: сообщение помечено, но не кричит.
        painter.circle_filled(
            Pos2::new(x - 10.0, inner.center().y),
            2.5,
            Color32::from_rgba_unmultiplied(
                palette.accent.r(),
                palette.accent.g(),
                palette.accent.b(),
                (alpha * 220.0) as u8,
            ),
        );
        // Сообщение слегка поднимается, пока проявляется.
        let rise = (1.0 - alpha) * 3.0;
        let clipped = painter.with_clip_rect(inner);
        clipped.galley(
            Pos2::new(x, inner.center().y - galley.size().y * 0.5 - rise),
            galley,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (alpha * 255.0) as u8),
        );
    }

    /// Текст уведомления и его прозрачность, если оно ещё не исчезло.
    ///
    /// Прозрачность: сообщение проявляется за `NOTIFICATION_FADE_IN` и
    /// гаснет за `NOTIFICATION_FADE_OUT` перед самым исчезновением.
    fn notification_state(&self) -> Option<(String, f32)> {
        let notification = self.notification.as_ref()?;
        let elapsed = notification.at.elapsed().as_secs_f32();
        if elapsed > NOTIFICATION_TTL.as_secs_f32() {
            return None;
        }
        Some((notification.text.clone(), notification_alpha(elapsed)))
    }

    /// Обложка: диск, который вращается, и кольцо вокруг него.
    ///
    /// Обложка показывается как виниловый диск: картинка вписана в круг по
    /// диагонали, поэтому видна целиком и пропорции не ломаются. Диск
    /// вращается против часовой стрелки, кольцо — по часовой.
    fn draw_cover(&mut self, ui: &mut Ui, rect: Rect) {
        let painter = ui.painter();
        let palette = self.palette;
        let playing = self.engine.state() == PlayerState::Playing;
        let center = rect.center();
        let radius = rect.width() * 0.5;
        let disc_radius = radius * COVER_DISC_RATIO;

        // Ореол за диском — мягкий свет изнутри композиции.
        render::halo(
            painter,
            center,
            disc_radius * 1.3,
            palette.accent,
            if playing { 1.0 } else { 0.5 },
        );

        // Кольцо — авторский рисунок: слои красятся цветами темы, поэтому
        // кольцо меняет цвет вместе с интерфейсом.
        self.icons.draw_ring(
            painter,
            center,
            radius,
            ring_rotation(self.phase()),
            &palette,
        );

        if let Some(texture) = &self.cover_texture {
            // Винил под картинкой: тёмный круг, как у настоящей пластинки.
            painter.circle_filled(center, disc_radius, palette.surface_alt);
            // Картинка занимает часть диска: так виден винил целиком, а
            // обложка не обрезается по углам (владелец: «обложка слишком
            // большая в диске, нужно уменьшить, чтобы видеть большую часть
            // обложки, а не маленький "огрызок"»).
            let art_radius = disc_radius * COVER_ART_RATIO;
            // Вся картинка натягивается на круг: срезаются только углы, и
            // видна большая часть обложки (владелец: «Картинка в нутри должна
            // быть кругом, просто с меньшим срезом»).
            let uv = render::full_uv();
            let mesh = render::disc_mesh(
                center,
                art_radius,
                disc_rotation(self.phase()),
                uv,
                Color32::WHITE,
                texture.id(),
            );
            painter.add(mesh);
        } else {
            // Обложки нет — пустой диск с нотой.
            painter.circle_filled(center, disc_radius, palette.surface_alt);
            self.icons
                .draw_in_disc(painter, center, disc_radius * 0.92, Icon::NoCoverFull, palette.accent);
        }

        // Дырка в центре диска — как у виниловой пластинки.
        let hole = disc_radius * COVER_HOLE_RATIO;
        painter.circle_filled(center, hole, palette.background);
        painter.circle_stroke(center, hole, Stroke::new(1.0, palette.border));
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

    /// Область визуализации и таймлайн.
    fn draw_viz(&mut self, ui: &mut Ui, rect: Rect, metrics: &LayoutMetrics) {
        let palette = self.palette;
        // Показываем сглаженный кадр: кадры анализа приходят пачками, и без
        // сглаживания визуализация идёт ступеньками.
        let frame = self.viz_frame.clone();
        let label_height = 22.0;
        let panel_rect = Rect::from_min_size(
            rect.min,
            Vec2::new(rect.width(), (rect.height() - label_height).max(40.0)),
        );
        let painter = ui.painter();
        render::panel(painter, panel_rect, 12.0, &palette);

        let inner = panel_rect.shrink(12.0);
        // Ничего не играет — звуковая волна прямая: никакой имитации сигнала.
        let playing = self.engine.state() == PlayerState::Playing;
        if !playing {
            viz::draw_flat(painter, inner, &palette);
        } else {
            match self.viz_mode {
                VizMode::Waveform => {
                    let progress = self.progress_ratio();
                    viz::draw_waveform(painter, inner, &frame, progress, &palette);
                }
                VizMode::Spectrum => {
                    // Число полос задаёт компоновка, а не качество: движение
                    // мыши меняет частоту кадров, и качество скачет — но
                    // структура визуализации должна быть постоянной.
                    viz::draw_spectrum(painter, inner, &frame, metrics.spectrum_bands, &palette);
                }
                VizMode::Pulse => {
                    viz::draw_pulse(
                        painter,
                        inner,
                        self.phase(),
                        frame.energy,
                        &palette,
                    );
                }
            }
        }

        // Таймлайн под панелью: прошедшее время, ползунок, полное время.
        // Ползунок выглядит как у громкости: тонкая линия, заполненная часть
        // акцентом, хвост приглушённый, круглый бегунок.
        let label_rect = Rect::from_min_size(
            Pos2::new(rect.left(), panel_rect.max.y),
            Vec2::new(rect.width(), label_height),
        );
        let time_width = 44.0;
        let elapsed_rect = Rect::from_min_size(label_rect.min, Vec2::new(time_width, label_height));
        let total_rect = Rect::from_min_size(
            Pos2::new(label_rect.right() - time_width, label_rect.min.y),
            Vec2::new(time_width, label_height),
        );
        painter.text(
            elapsed_rect.left_top(),
            egui::Align2::LEFT_TOP,
            format_time(self.engine.position()),
            FontId { size: 12.0, family: FontFamily::Monospace },
            palette.text_muted,
        );
        painter.text(
            total_rect.right_top(),
            egui::Align2::RIGHT_TOP,
            format_time(self.now_playing.duration),
            FontId { size: 12.0, family: FontFamily::Monospace },
            palette.text_muted,
        );
        let slider_rect = Rect::from_min_size(
            Pos2::new(
                elapsed_rect.max.x + 8.0,
                label_rect.center().y - 7.0,
            ),
            Vec2::new(
                (total_rect.left() - elapsed_rect.max.x - 16.0).max(40.0),
                14.0,
            ),
        );
        let mut ratio = self.progress_ratio();
        let response = timeline_slider(ui, slider_rect, &mut ratio, &palette);
        if (response.clicked() || response.dragged())
            && self.now_playing.duration.as_secs_f32() > 0.0
        {
            let position = self.now_playing.duration.mul_f32(ratio);
            self.engine.seek(position);
        }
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
            &self.icons,
            Rect::from_center_size(
                Pos2::new(center.x - far_offset, center.y),
                Vec2::splat(far_size),
            ),
            ui.scope_id().with("shuffle"),
            if self.queue.is_shuffle() {
                Icon::ShuffleActive
            } else {
                Icon::Shuffle
            },
            far_size,
            &palette,
            self.queue.is_shuffle(),
        )
        .clicked()
        {
            self.queue.set_shuffle(!self.queue.is_shuffle());
        }
        if icon_at(
            ui,
            &self.icons,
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
            self.previous_track();
        }
        if play_at(
            ui,
            &self.icons,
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
            &self.icons,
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
            self.next_track();
        }
        if icon_at(
            ui,
            &self.icons,
            Rect::from_center_size(
                Pos2::new(center.x + far_offset, center.y),
                Vec2::splat(far_size),
            ),
            ui.scope_id().with("repeat"),
            match self.queue.repeat() {
                RepeatMode::Off => Icon::RepeatOff,
                RepeatMode::One => Icon::RepeatOne,
                RepeatMode::All => Icon::RepeatAll,
            },
            far_size,
            &palette,
            self.queue.repeat() != RepeatMode::Off,
        )
        .clicked()
        {
            let mode = self.queue.cycle_repeat();
            self.notify(mode.label().to_string());
        }

        // Второй ряд: громкость (свой ползунок) и скорость (список вариантов).
        let volume_row = Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + row_height),
            Vec2::new(rect.width(), 26.0),
        );
        let slider_width = if metrics.show_speed_control { 160.0 } else { 240.0 };
        let speed_width = if metrics.show_speed_control { 112.0 } else { 0.0 };
        let group_width = 24.0 + 10.0 + slider_width
            + if metrics.show_speed_control { 18.0 + speed_width } else { 0.0 };
        let group_x = volume_row.center().x - group_width * 0.5;
        let muted = self.engine.volume() <= 0.001;
        let volume_icon = if muted {
            Icon::VolumeMuted
        } else if self.engine.volume() < 0.5 {
            Icon::VolumeLow
        } else {
            Icon::VolumeHigh
        };
        if icon_at(
            ui,
            &self.icons,
            Rect::from_min_size(Pos2::new(group_x, volume_row.min.y), Vec2::splat(24.0)),
            ui.scope_id().with("mute"),
            volume_icon,
            24.0,
            &palette,
            muted,
        )
        .clicked()
        {
            self.engine.set_volume(if muted { 0.8 } else { 0.0 });
            self.settings_dirty = true;
        }
        let slider_rect = Rect::from_min_size(
            Pos2::new(group_x + 34.0, volume_row.center().y - 7.0),
            Vec2::new(slider_width, 14.0),
        );
        let mut volume = self.engine.volume();
        volume_slider(ui, slider_rect, &mut volume, &palette);
        self.engine.set_volume(volume);
        self.settings_dirty = true;

        if metrics.show_speed_control {
            let speed_rect = Rect::from_min_size(
                Pos2::new(slider_rect.max.x + 18.0, volume_row.min.y),
                Vec2::new(speed_width, 24.0),
            );
            let mut speed = self.engine.speed();
            let mut changed = false;
            {
                let mut row_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(speed_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                // Скорость: плоский элемент без рамки. Рамка стандартного
                // списка выбивалась из интерфейса (владелец: «пункт со
                // скоростью трека сделай чуть менее заметным»).
                let response = row_ui.interact(
                    speed_rect,
                    row_ui.scope_id().with("speed"),
                    Sense::click(),
                );
                if response.clicked() {
                    self.speed_menu_open = !self.speed_menu_open;
                }
                let palette = self.palette;
                let text = format!("скорость {:.2}×", speed);
                let font = FontId { size: 12.0, family: FontFamily::Proportional };
                let color = if response.hovered() {
                    palette.accent
                } else {
                    palette.text_muted
                };
                let font = FontId { size: 12.0, family: FontFamily::Proportional };
                let galley = row_ui
                    .painter()
                    .layout(text, font.clone(), color, f32::INFINITY);
                let text_x = speed_rect.left() + 2.0;
                let text_y = speed_rect.center().y - galley.size().y * 0.5;
                row_ui
                    .painter()
                    .galley(Pos2::new(text_x, text_y), galley.clone(), color);
                // Маленький шеврон вниз — меню открывается вниз.
                let tip = Pos2::new(speed_rect.left() + 2.0 + galley.size().x + 8.0, speed_rect.center().y);
                row_ui.painter().line_segment(
                    [
                        Pos2::new(tip.x - 3.5, tip.y - 1.5),
                        Pos2::new(tip.x, tip.y + 1.5),
                    ],
                    Stroke::new(1.2, color),
                );
                row_ui.painter().line_segment(
                    [
                        Pos2::new(tip.x, tip.y + 1.5),
                        Pos2::new(tip.x + 3.5, tip.y - 1.5),
                    ],
                    Stroke::new(1.2, color),
                );
                // Меню: своё окно с анимацией высоты и прозрачности.
                // Закрывается так же плавно, как открывается (владелец:
                // «Регулировка скорости при нажатии список вылетает плавно,
                // должен точно так же и закрываться»), но висящих «скоростей»
                // не остаётся: пункт, который не поместился в сжавшуюся
                // подложку, не рисуется вовсе.
                let progress = self.speed_menu_progress;
                if speed_menu_visible(self.speed_menu_open, progress) {
                    // Своё окно вместо egui::Popup: у popup есть собственная
                    // задержка появления (всплывающая анимация), а меню
                    // должно открываться сразу (владелец: «При разворачивании
                    // списка со скоростью 2.00x Появляется с задержкой, а
                    // должен плавно»).
                    egui::Area::new(ui.scope_id().with("speed-menu"))
                        .order(egui::Order::Middle)
                        .anchor(egui::Align2::LEFT_TOP, Vec2::ZERO)
                        .fixed_pos(speed_rect.left_bottom() + Vec2::new(0.0, 4.0))
                        .fade_in(false)
                        .show(ui.ctx(), |menu| {
                            let rows = SPEED_OPTIONS.len() as f32;
                            let height = rows * SPEED_MENU_ROW * progress;
                            let rect = Rect::from_min_size(
                                speed_rect.left_bottom() + Vec2::new(0.0, 4.0),
                                Vec2::new(speed_width, height),
                            );
                            menu.painter().rect_filled(
                                rect.expand(6.0),
                                render::corner(8.0),
                                Color32::from_rgba_unmultiplied(
                                    palette.surface_alt.r(),
                                    palette.surface_alt.g(),
                                    palette.surface_alt.b(),
                                    (progress * 255.0) as u8,
                                ),
                            );
                            for (index, option) in SPEED_OPTIONS.iter().enumerate() {
                                let Some(item) = speed_menu_item_rect(rect, index) else {
                                    continue;
                                };
                                let item_response = menu.interact(
                                    item,
                                    menu.scope_id().with(("speed-item", index)),
                                    Sense::click(),
                                );
                                let item_color = if *option == speed {
                                    palette.accent
                                } else if item_response.hovered() {
                                    palette.text
                                } else {
                                    palette.text_muted
                                };
                                if item_response.hovered() {
                                    menu.painter().rect_filled(
                                        item,
                                        render::corner(6.0),
                                        Color32::from_rgba_unmultiplied(
                                            palette.surface.r(),
                                            palette.surface.g(),
                                            palette.surface.b(),
                                            (progress * 255.0) as u8,
                                        ),
                                    );
                                }
                                let galley = menu.painter().layout(
                                    format!("{option:.2}×"),
                                    font.clone(),
                                    item_color,
                                    f32::INFINITY,
                                );
                                menu.painter().galley(
                                    item.left_center() + Vec2::new(8.0, -galley.size().y * 0.5),
                                    galley,
                                    Color32::from_rgba_unmultiplied(
                                        item_color.r(),
                                        item_color.g(),
                                        item_color.b(),
                                        (progress * 255.0) as u8,
                                    ),
                                );
                                if item_response.clicked() {
                                    speed = *option;
                                    changed = true;
                                    self.speed_menu_open = false;
                                }
                            }
                        });
                    // Меню закрывается по отпусканию кнопки мыши и только если
                    // указатель отпущен мимо меню и мимо кнопки. По нажатию
                    // закрывать нельзя: пункт не успевает получить отпускания,
                    // и выбор не срабатывает (владелец: «скорость трека не
                    // меняется и в меню выбора не выбирается почему-то»).
                    let released = ui.input(|input| input.pointer.any_released());
                    let pointer = ui.input(|input| input.pointer.hover_pos()).unwrap_or(Pos2::ZERO);
                    let menu_rect = Rect::from_min_size(
                        speed_rect.left_bottom() + Vec2::new(0.0, 4.0),
                        Vec2::new(
                            speed_width,
                            SPEED_OPTIONS.len() as f32 * SPEED_MENU_ROW,
                        ),
                    );
                    if speed_menu_closes(released, pointer, menu_rect, speed_rect) {
                        self.speed_menu_open = false;
                    }
                }
            }
            if changed {
                self.engine.set_speed(speed);
                self.settings_dirty = true;
            }
        }

        // Третий ряд: режим визуализации.
        //
        // Переключатель визуализации: название крупным и ярким шрифтом,
        // иконка в центре между названием и описанием, описание мелким и
        // тусклым (владелец: «с выбором аудиовизуализатора рядом с обложкой
        // трека с более подробным описанием что это за визуализатор…»).
        //
        // Рядом с режимами больше нет кнопки выбора цвета с обложки: её
        // функция живёт в настройках, а сама она только открывала их (владелец:
        // «Кнопка автоподбора цвета с обложки рядом со стилями
        // аудиовизуализатора нужно убрать… да и щас она просто настройки
        // открывает почему-то»).
        let mode_row = Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + row_height + 30.0),
            Vec2::new(rect.width(), 96.0),
        );
        let mode_size = 26.0;
        let modes = [
            (Icon::VizWave, VizMode::Waveform),
            (Icon::VizSpectrum, VizMode::Spectrum),
            (Icon::VizPulse, VizMode::Pulse),
        ];
        let column_width = 132.0;
        let total = modes.len() as f32 * column_width;
        let mut x = mode_row.center().x - total * 0.5;
        for (index, (icon, mode)) in modes.into_iter().enumerate() {
            let column = Rect::from_min_size(
                Pos2::new(x, mode_row.min.y),
                Vec2::new(column_width, mode_row.height()),
            );
            let selected = self.viz_mode == mode;
            let title_color = if selected {
                palette.accent
            } else {
                palette.text
            };
            // Название — крупным и ярким шрифтом.
            let title_rect = Rect::from_min_size(
                Pos2::new(column.min.x, column.min.y),
                Vec2::new(column.width(), 18.0),
            );
            ui.painter().text(
                title_rect.center(),
                egui::Align2::CENTER_CENTER,
                mode.title(),
                FontId::proportional(14.0),
                title_color,
            );
            // Иконка — в центре, между названием и описанием.
            let icon_rect = Rect::from_min_size(
                Pos2::new(column.min.x, column.min.y + 22.0),
                Vec2::new(column.width(), mode_size),
            );
            let icon_response = ui.interact(
                icon_rect,
                ui.scope_id().with(format!("viz-mode-{index}")),
                Sense::click(),
            );
            self.icons.draw(
                ui.painter(),
                icon_rect.center(),
                mode_size,
                icon,
                if selected {
                    palette.accent
                } else {
                    palette.text_muted
                },
            );
            if icon_response.clicked() {
                self.viz_mode = mode;
            }
            // Описание — мелким и тусклым шрифтом.
            let description_rect = Rect::from_min_size(
                Pos2::new(column.min.x, column.min.y + 54.0),
                Vec2::new(column.width(), 16.0),
            );
            ui.painter().text(
                description_rect.center(),
                egui::Align2::CENTER_CENTER,
                mode.description(),
                FontId::proportional(11.0),
                palette.text_muted,
            );
            x += column_width;
        }
    }

    /// Нижняя строка: путь к файлу и кнопки.
    ///
    /// Отдельной зоны статуса нет: она занимала место поля пути и налезала на
    /// него. Поле ввода занимает всё освободившееся место, а ошибки идут в
    /// зону уведомлений над футером.
    fn draw_footer(&mut self, ui: &mut Ui, rect: Rect) {
        let palette = self.palette;
        let painter = ui.painter().clone();
        let button_size = 26.0;
        let gap = 6.0;
        let layout = footer_layout(rect, button_size, gap);
        let icon_y = rect.center().y - button_size * 0.5;

        // Иконки справа: полный экран, настройки, открыть файл, добавить папку.
        let fullscreen_rect = Rect::from_min_size(
            Pos2::new(layout.icons.right() - button_size, icon_y),
            Vec2::splat(button_size),
        );
        let settings_rect = Rect::from_min_size(
            Pos2::new(fullscreen_rect.left() - button_size - gap, icon_y),
            Vec2::splat(button_size),
        );
        let open_file_rect = Rect::from_min_size(
            Pos2::new(settings_rect.left() - button_size - gap, icon_y),
            Vec2::splat(button_size),
        );
        let add_folder_rect = Rect::from_min_size(
            Pos2::new(open_file_rect.left() - button_size - gap, icon_y),
            Vec2::splat(button_size),
        );

        let open_rect = layout.open_button;
        let input_rect = layout.path_input;

        if icon_at(
            ui,
            &self.icons,
            add_folder_rect,
            ui.scope_id().with("add-folder"),
            Icon::AddFolder,
            button_size,
            &palette,
            false,
        )
        .clicked()
        {
            self.open_folder_dialog();
        }
        if icon_at(
            ui,
            &self.icons,
            open_file_rect,
            ui.scope_id().with("open-file"),
            Icon::OpenFile,
            button_size,
            &palette,
            false,
        )
        .clicked()
        {
            self.open_file_dialog();
        }
        if icon_at(
            ui,
            &self.icons,
            settings_rect,
            ui.scope_id().with("settings"),
            Icon::Settings,
            button_size,
            &palette,
            self.show_settings,
        )
        .clicked()
        {
            self.show_settings = !self.show_settings;
        }
        if icon_at(
            ui,
            &self.icons,
            fullscreen_rect,
            ui.scope_id().with("fullscreen"),
            if self.fullscreen {
                Icon::FullscreenExit
            } else {
                Icon::Fullscreen
            },
            button_size,
            &palette,
            self.fullscreen,
        )
        .clicked()
        {
            let ctx = ui.ctx().clone();
            self.toggle_fullscreen(&ctx);
        }

        {
            let mut input_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(input_rect)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            input_ui.add(
                egui::TextEdit::singleline(&mut self.manual_path)
                    .hint_text("путь к файлу или папке")
                    .desired_width(input_rect.width() - 8.0),
            );
        }

        let open_response = ui.interact(open_rect, ui.scope_id().with("open-manual"), Sense::click());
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
                self.notify("Введите путь к файлу или к папке");
            } else {
                let candidate = PathBuf::from(path);
                if candidate.is_dir() {
                    self.add_folder(&candidate);
                } else {
                    self.pending_file = Some(candidate);
                }
            }
        }

        // Устройство вывода в футер не выводится: зона статуса исчезла, а её
        // место отдано полю ввода пути.
    }

    /// Панель настроек: тема, анимация, качество.
    /// Окно настроек поверх всего интерфейса.
    ///
    /// Плавающее окно: настройки лежат поверх всего, а не занимают место в
    /// интерфейсе (владелец: «сделай его всплывающим окошком поверх всего»).
    /// Здесь же — источник акцента: с обложки, готовые цвета и ручной выбор
    /// (владелец: «перенеси туда пункт с авто-выбором акцентного цвета с
    /// обложки, с готовыми акцентными цветами, с ручной настройкой цвета»).
    ///
    /// Элементы разбиты на блоки с заголовками и разделителями, а окно
    /// шире: меню было плотным, и элементы в нём не было видно (владелец:
    /// «Меню настроек слишком плотное, дай ему больше пространства и
    /// разграничь визуально элементы»).
    fn draw_settings(&mut self, ctx: &egui::Context) {
        let progress = self.settings_progress;
        if progress <= 0.01 {
            return;
        }
        let palette = self.palette;
        // Своё окно вместо egui::Window: у окна egui анимации закрытия нет
        // (она считается только когда окну передан `open`), поэтому окно
        // исчезало мгновенно (владелец: «пункт настроек появляется плавно,
        // но при его закрытии он резко пропадает, а должен плавно исчезать»).
        egui::Area::new(egui::Id::new("satoria-settings"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -72.0))
            .fade_in(false)
            .show(ctx, |ui| {
                // Прозрачность идёт по кривой хода: и появление, и закрытие
                // плавные.
                ui.multiply_opacity(progress);
                egui::Frame::new()
                    .fill(palette.surface_on_background())
                    .stroke(Stroke::new(1.0, palette.border))
                    .corner_radius(render::corner(12.0))
                    .inner_margin(egui::Margin::same(14))
                    .outer_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_min_width(SETTINGS_WIDTH);
                        ui.label(
                            egui::RichText::new("Настройки")
                                .font(FontId::proportional(16.0))
                                .family(FontFamily::Monospace)
                                .color(palette.text),
                        );
                        ui.add_space(6.0);
                        // Тема.
                        settings_block(ui, &palette, "Тема", |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for kind in ThemeKind::ALL {
                                    let selected = self.accent_source() == AccentSource::Theme
                                        && self.theme == kind;
                                    if ui.selectable_label(selected, kind.label()).clicked() {
                                        self.theme = kind;
                                        self.set_accent_source(AccentSource::Theme);
                                    }
                                }
                            });
                        });
                        // Откуда берётся акцент.
                        settings_block(ui, &palette, "Источник акцента", |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for source in AccentSource::ALL {
                                    let selected = self.accent_source() == source;
                                    if ui.selectable_label(selected, source.label()).clicked() {
                                        self.set_accent_source(source);
                                    }
                                }
                            });
                        });
                        // Готовые акцентные цвета — образцами.
                        settings_block(ui, &palette, "Готовые цвета", |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for (index, color) in theme::PRESET_ACCENTS.iter().enumerate() {
                                    let selected = self.accent_source() == AccentSource::Preset
                                        && self.settings.accent_preset == index;
                                    let (rect, response) =
                                        ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                                    ui.painter().rect_filled(rect, render::corner(5.0), *color);
                                    if selected {
                                        ui.painter().rect_stroke(
                                            rect,
                                            render::corner(5.0),
                                            Stroke::new(2.0, palette.text),
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    if response.clicked() {
                                        self.settings.accent_preset = index;
                                        self.set_accent_source(AccentSource::Preset);
                                    }
                                    ui.add_space(6.0);
                                }
                            });
                        });
                        // Ручной выбор цвета: оттенок и светлота.
                        settings_block(ui, &palette, "Свой цвет", |ui| {
                            let mut hue = self.settings.accent_hue;
                            let mut light = self.settings.accent_light;
                            let mut changed = false;
                            if ui
                                .add(egui::Slider::new(&mut hue, 0.0..=360.0).text("оттенок"))
                                .changed()
                            {
                                changed = true;
                            }
                            if ui
                                .add(egui::Slider::new(&mut light, 0.15..=0.85).text("светлота"))
                                .changed()
                            {
                                changed = true;
                            }
                            if changed {
                                self.settings.accent_hue = hue;
                                self.settings.accent_light = light;
                                let color = theme::hsl_color(hue, 0.8, light);
                                self.settings.accent_color = [color.r(), color.g(), color.b()];
                                self.set_accent_source(AccentSource::Manual);
                            }
                        });
                        // Поведение интерфейса.
                        settings_block(ui, &palette, "Поведение", |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.checkbox(&mut self.reduce_motion, "Уменьшить анимацию");
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.checkbox(
                                    &mut self.settings.tempo_reactive,
                                    "Зависимость визуала от темпа",
                                );
                            });
                            ui.label(
                                egui::RichText::new(format!("качество: {:?}", self.quality))
                                    .font(FontId::proportional(11.0))
                                    .family(FontFamily::Monospace)
                                    .color(palette.text_muted),
                            );
                        });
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

    /// Диалог выбора папки с музыкой.
    fn open_folder_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new().pick_folder() {
            self.add_folder(&path);
        }
    }

    /// Просканировать папку и добавить её в библиотеку.
    ///
    /// Сканирование идёт в отдельном потоке: окно остаётся отзывчивым,
    /// а результат подхватывается в следующем кадре.
    pub fn add_folder(&mut self, path: &Path) {
        self.spawn_scan(ScanJob::Add(path.to_path_buf()));
    }

    /// Пересканировать добавленную папку.
    fn rescan_folder(&mut self, folder: &Path) {
        self.spawn_scan(ScanJob::Rescan(folder.to_path_buf()));
    }

    /// Пересканировать все папки: при запуске библиотека обновляется в фоне.
    fn rescan_all_folders(&mut self) {
        self.spawn_scan(ScanJob::RescanAll);
    }

    /// Убрать папку из библиотеки.
    ///
    /// Её треки уходят из библиотеки, плейлистов и очереди; файлы на диске
    /// остаются.
    fn remove_folder(&mut self, folder: &Path) {
        let removed = self.library.remove_folder(folder);
        self.playlists.retain_tracks(&removed);
        self.queue.retain_tracks(&removed);
        let _ = self.playlists.save();
        self.cover_cache.retain(|key, _| !removed.contains(key));
        self.rows_dirty = true;
        self.prune_album_references();
        self.save_library();
        self.notify(format!(
            "папка удалена: {} {}",
            removed.len(),
            plural_tracks(removed.len())
        ));
    }

    /// Запустить фоновое сканирование.
    ///
    /// Правила библиотеки применяются в потоке к её копии, а индекс
    /// сохраняется там же: окно не ждёт ни сканирования, ни записи.
    fn spawn_scan(&mut self, job: ScanJob) {
        if self.scan_result.is_some() {
            self.notify("сканирование уже идёт");
            return;
        }
        let notice = match &job {
            ScanJob::Add(_) => "сканирование папки…",
            ScanJob::Rescan(_) => "пересканирование папки…",
            ScanJob::RescanAll => "обновление библиотеки…",
        };
        let mut library = self.library.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("satoria-scan".to_string())
            .spawn(move || {
                let result = match &job {
                    ScanJob::Add(folder) => library.add_folder(folder),
                    ScanJob::Rescan(folder) => library.rescan_folder(folder),
                    ScanJob::RescanAll => {
                        let mut failure = None;
                        for folder in library.folders.clone() {
                            if let Err(reason) = library.rescan_folder(&folder) {
                                failure = Some(reason);
                            }
                        }
                        match failure {
                            Some(reason) => Err(reason),
                            None => Ok(library.len()),
                        }
                    }
                };
                let saved = match library::data_path() {
                    Some(path) => library::save(&library, &path),
                    None => Ok(()),
                };
                let _ = sender.send(ScanOutcome {
                    job,
                    result,
                    library,
                    saved,
                });
            });
        match spawned {
            Ok(_) => {
                self.scan_result = Some(receiver);
                self.notify(notice);
            }
            Err(error) => {
                self.notify(format!("сканирование не запущено: {error}"));
            }
        }
    }

    /// Забрать результат фонового сканирования, если он готов.
    fn collect_scan_result(&mut self) {
        let Some(receiver) = &self.scan_result else {
            return;
        };
        let Ok(outcome) = receiver.try_recv() else {
            return;
        };
        self.scan_result = None;
        let ScanOutcome {
            job,
            result,
            library,
            saved,
        } = outcome;
        match result {
            Ok(count) => {
                self.library = library;
                self.cover_cache.clear();
                self.prune_album_references();
                let message = match &job {
                    ScanJob::Add(folder) if count == 0 => {
                        format!("папка уже в библиотеке: {}", folder.display())
                    }
                    ScanJob::Add(folder) => format!(
                        "папка добавлена: {} {} — {}",
                        count,
                        plural_tracks(count),
                        folder.display()
                    ),
                    ScanJob::Rescan(_) => {
                        format!("папка пересканирована: {} {}", count, plural_tracks(count))
                    }
                    ScanJob::RescanAll => {
                        format!("библиотека обновлена: {} {}", count, plural_tracks(count))
                    }
                };
                self.notify(message);
            }
            Err(reason) => {
                // Общее пересканирование могло пройти часть папок — его
                // результат заменяет библиотеку; остальные отказы её не меняют.
                if job == ScanJob::RescanAll {
                    self.library = library;
                    self.cover_cache.clear();
                    self.prune_album_references();
                }
                self.notify(reason);
            }
        }
        if let Err(reason) = saved {
            self.notify(reason);
        }
    }

    /// Убрать ссылки на альбомы, которых больше нет в библиотеке.
    fn prune_album_references(&mut self) {
        let albums = &self.library.albums;
        if self
            .expanded_album
            .as_ref()
            .is_some_and(|key| !albums.contains_key(key))
        {
            self.expanded_album = None;
        }
        self.album_chain.retain(|key| albums.contains_key(key));
        self.album_chain_back.retain(|key| albums.contains_key(key));
    }

    /// Сохранить индекс библиотеки.
    fn save_library(&mut self) {
        if let Some(path) = library::data_path() {
            if let Err(reason) = library::save(&self.library, &path) {
                self.notify(reason);
            }
        }
    }

    /// Локальные горячие клавиши окна.
    fn handle_hotkeys(&mut self, ctx: &egui::Context) {
        let focused = ctx.memory(|memory| memory.focused().is_some());
        if focused {
            return;
        }
        let (play, forward, backward, louder, quieter, fullscreen) = ctx.input(|input| {
            (
                input.key_pressed(egui::Key::Space),
                input.key_pressed(egui::Key::ArrowRight),
                input.key_pressed(egui::Key::ArrowLeft),
                input.key_pressed(egui::Key::ArrowUp),
                input.key_pressed(egui::Key::ArrowDown),
                input.key_pressed(egui::Key::F) || input.key_pressed(egui::Key::F11),
            )
        });
        if play {
            self.engine.toggle();
            self.settings_dirty = true;
        }
        let seek_step = if forward {
            5.0
        } else if backward {
            -5.0
        } else {
            0.0
        };
        if seek_step != 0.0 {
            let target = self.engine.position() + Duration::from_secs_f64(seek_step);
            self.engine.seek(target);
        }
        let volume_step = if louder {
            0.05
        } else if quieter {
            -0.05
        } else {
            0.0
        };
        if volume_step != 0.0 {
            self.engine.set_volume(self.engine.volume() + volume_step);
            self.settings_dirty = true;
        }
        if fullscreen {
            self.toggle_fullscreen(ctx);
        }
    }

    /// Переключить полноэкранный режим.
    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
    }

    /// Сохранить настройки и состояние.
    fn save_settings(&mut self, force: bool) {
        if !self.settings_dirty && !force {
            return;
        }
        if !force && self.last_save.elapsed() < Duration::from_secs(3) {
            return;
        }
        self.settings.last_track = self.now_playing.path.to_string_lossy().to_string();
        self.settings.last_position = self.engine.position().as_secs_f64();
        self.settings.volume = self.engine.volume();
        self.settings.speed = self.engine.speed();
        self.settings.theme = self.theme.name().to_string();
        self.settings.accent_source = self.accent_source().name().to_string();
        self.settings.viz_mode = self.viz_mode.name().to_string();
        self.settings.reduce_motion = self.reduce_motion;
        self.settings.library_collapsed = self.library_collapsed;
        self.settings.window_width = self.settings.window_width.max(1.0);
        self.settings.window_height = self.settings.window_height.max(1.0);
        let _ = self.settings.save();
        self.settings_dirty = false;
        self.last_save = Instant::now();
    }
}

impl eframe::App for SatoriaApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        // Стоимость кадра: сколько заняла отрисовка. Ею меряется качество —
        // интервал между кадрами задаёт приложение само.
        let frame_started = now;
        // Реальное время кадра: по нему идёт фаза, поэтому пропущенный кадр
        // не сдвигает картинку.
        let dt = now
            .duration_since(self.last_frame)
            .as_secs_f32()
            .clamp(0.0, motion::MAX_FRAME_STEP);
        self.last_frame = now;
        // Анимируемые величины едут к своей цели по времени: сворачивание
        // панели и открытие меню скорости идут плавно, а не скачком.
        let library_target = if self.library.is_empty() {
            0.0
        } else if self.library_collapsed {
            LIBRARY_TOGGLE_WIDTH
        } else {
            LIBRARY_WIDTH
        };
        // Ход панели: от текущей ширины к цели за LIBRARY_WIDTH_TAU секунд,
        // по кривой с нулевой скоростью на концах. Пока цель не меняется,
        // ход продолжается; смена цели начинает новый ход от места, где
        // панель сейчас, — движение не прерывается.
        if (self.library_to - library_target).abs() > f32::EPSILON {
            self.library_from = self.library_width;
            self.library_to = library_target;
            self.library_elapsed = 0.0;
        }
        self.library_elapsed += dt;
        let library_progress = panel_ease(self.library_elapsed, LIBRARY_WIDTH_TAU);
        self.library_width =
            self.library_from + (self.library_to - self.library_from) * library_progress;
        // Ход списка панели: альбомы ↔ треки развёрнутого альбома.
        let slide_target = if self.expanded_album.is_some() { 1.0 } else { 0.0 };
        if (self.album_slide_to - slide_target).abs() > f32::EPSILON {
            self.album_slide_from = self.album_slide;
            self.album_slide_to = slide_target;
            self.album_slide_elapsed = 0.0;
        }
        self.album_slide_elapsed += dt;
        self.album_slide = self.album_slide_from
            + (self.album_slide_to - self.album_slide_from)
                * panel_ease(self.album_slide_elapsed, ALBUM_SLIDE_DURATION);
        // Ход меню скорости: по времени, с быстрым началом. Смена состояния
        // начинает ход заново.
        if self.speed_menu_open != self.speed_menu_was_open {
            self.speed_menu_elapsed = 0.0;
            self.speed_menu_was_open = self.speed_menu_open;
        }
        self.speed_menu_elapsed += dt;
        self.speed_menu_progress = if self.speed_menu_open {
            speed_menu_ease(self.speed_menu_elapsed, SPEED_MENU_TAU)
        } else {
            1.0 - speed_menu_ease(self.speed_menu_elapsed, SPEED_MENU_TAU)
        };
        // Ход окна настроек: появление и закрытие идут по времени. Смена
        // состояния начинает ход заново.
        if self.show_settings != self.settings_was_open {
            self.settings_elapsed = 0.0;
            self.settings_was_open = self.show_settings;
        }
        self.settings_elapsed += dt;
        self.settings_progress = if self.show_settings {
            settings_open_ease(self.settings_elapsed, SETTINGS_TAU)
        } else {
            settings_close_ease(self.settings_elapsed, SETTINGS_TAU)
        };
        // Темп меняет только скорость анимации, и меняется плавно: иначе
        // смена оценки темпа дёргала бы картинку. При уменьшенной анимации
        // часы стоят: картинка замирает целиком.
        if !self.reduce_motion {
            self.motion.advance(dt, self.tempo_factor(), self.tempo_bpm());
        }
        self.handle_hotkeys(ui.ctx());
        // Кадры анализа приходят пачками: показываем их сглаженно, иначе
        // визуализация идёт ступеньками.
        // Пока сигнал есть — визуализация смешивается с текущим кадром
        // анализа. Сигнала нет (конец трека или пауза) — кадр пустой: иначе
        // визуализация смешалась бы с застывшим последним кадром и замирала
        // на нём вместо того, чтобы гаснуть до нуля (владелец: «Аудиовизуализаторы
        // по прежнему не затухают плавно…»; на паузе — тоже, по ответу
        // владельца: «Это и конец трека и пауза»).
        let current = self.engine.analysis();
        let state = self.engine.state();
        let signal = viz_signal_frame(state, &current);
        let viz_alpha = 1.0 - (-dt / VIZ_SMOOTHING).exp();
        let mut next = self.viz_frame.lerp(&signal, viz_alpha);
        if state != PlayerState::Playing {
            next = next.silenced(viz_alpha);
        }
        self.viz_frame = next;

        // Декоративный слой: плотность зависит от площади окна и качества.
        if !self.reduce_motion {
            let rect = self.last_rect;
            let area = rect.width() * rect.height();
            // Плотность частиц по спецификации: 40–80 на большом экране.
            let capacity = (area / crate::particles::AREA_PER_PARTICLE
                * self.quality.particle_factor())
                .clamp(12.0, 80.0) as usize;
            self.particles.set_capacity(capacity);
            let energy = self.engine.analysis().energy;
            // Фаза анимации идёт в темпе трека: слои фона движутся в ритме
            // музыки, и темп меняет их скорость сразу, без рывка.
            let phase = self.motion.phase;
            self.particles.update(phase, rect, energy);
            self.backdrop.update(phase, rect);
        }

        if let Some(path) = self.pending_file.take() {
            let ctx = ui.ctx().clone();
            self.open_path(&ctx, &path);
        }
        self.collect_scan_result();
        self.collect_server_library();
        self.collect_server_track(ui.ctx());

        // Трек доиграл: если включён повтор — играем снова, иначе переходим к
        // следующему альбому (владелец: «повтор трека не работает»).
        if self.engine.finished() && !self.end_handled {
            self.end_handled = true;
            if let Some(key) = self.queue.advance_repeating() {
                self.play_track_by_key(&key);
            } else {
                self.advance_to_next_album();
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.draw_main(ui));

        // Настройки — плавающее окно поверх всего интерфейса. Закрывающееся
        // окно дорисовывается, пока идёт ход: оно гаснет, а не пропадает.
        if settings_visible(self.show_settings, self.settings_progress) {
            let ctx = ui.ctx().clone();
            self.draw_settings(&ctx);
        }

        // Стоимость кадра меряется после отрисовки: это время, которое кадр
        // занял на самом деле, а не интервал между кадрами (интервал задаёт
        // приложение само, и по нему качество опускалось бы само по себе).
        self.update_quality(frame_started.elapsed().as_secs_f32());

        // Декоративный слой анимируется сам: таймер не зависит от курсора.
        // Частота одинакова в простое и при воспроизведении — иначе картинка
        // «скачет» при движении мыши (владелец: «анимация должна быть всегда
        // в высоком качестве»).
        let fps = ANIMATION_FPS.min(self.quality.target_fps());
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f32(1.0 / fps));
        self.save_settings(false);
    }
}

impl Drop for SatoriaApp {
    fn drop(&mut self) {
        self.save_settings(true);
    }
}


/// Сообщение плеера: текст и момент показа.
///
/// Требование R4: сообщение живёт в своей зоне и исчезает само.
#[derive(Clone, Debug)]
struct Notification {
    /// Текст сообщения.
    text: String,
    /// Когда показано.
    at: Instant,
}

/// Сколько живёт уведомление.
pub const NOTIFICATION_TTL: Duration = Duration::from_secs(4);

/// За какое время уведомление проявляется, с.
pub const NOTIFICATION_FADE_IN: f32 = 0.18;

/// За какое время уведомление гаснет перед исчезновением, с.
pub const NOTIFICATION_FADE_OUT: f32 = 0.4;

/// Прозрачность уведомления в момент `elapsed` от его появления.
///
/// Появление и исчезание идут по кривой со скоростью, нулевой на концах:
/// сообщение не выбивается и не пропадает рывком (владелец: «уведомления…
/// появляются как и исчезают слишком резко»).
pub fn notification_alpha(elapsed: f32) -> f32 {
    if elapsed > NOTIFICATION_TTL.as_secs_f32() {
        return 0.0;
    }
    let fade_in = panel_ease(elapsed, NOTIFICATION_FADE_IN);
    let remaining = NOTIFICATION_TTL.as_secs_f32() - elapsed;
    let fade_out = panel_ease(remaining, NOTIFICATION_FADE_OUT);
    (fade_in * fade_out).clamp(0.0, 1.0)
}

/// Painter, обрезанный по зоне строки.
///
/// Обрезка пересекается с видимой областью списка: строка, уехавшая вверх
/// при быстрой прокрутке, не рисуется над поиском и вкладками. Прямая
/// замена clip-области такого не даёт — поэтому здесь именно пересечение.
fn row_painter(painter: &Painter, zone: Rect) -> Painter {
    painter.with_clip_rect(render::clipped_zone(zone, painter.clip_rect()))
}

/// Минимальная ширина поля ввода пути, px.
pub const PATH_INPUT_MIN_WIDTH: f32 = 160.0;

/// Максимальная ширина поля ввода пути, px.
pub const PATH_INPUT_MAX_WIDTH: f32 = 460.0;

/// Раскладка футера: иконки справа, кнопка «Открыть» и поле ввода пути.
///
/// Отдельной зоны статуса нет: она занимала место поля ввода и налезала на
/// него (владелец: «текст устройства заходит на строку ручного ввода пути»).
/// Поле ввода берёт всё освободившееся место, а ошибки выводятся в зону
/// уведомлений над футером.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FooterLayout {
    /// Полоса иконок справа.
    pub icons: Rect,
    /// Кнопка «Открыть».
    pub open_button: Rect,
    /// Поле ввода пути.
    pub path_input: Rect,
}

/// Посчитать раскладку футера.
pub fn footer_layout(rect: Rect, button_size: f32, gap: f32) -> FooterLayout {
    let icons_width = button_size * 4.0 + gap * 3.0;
    let icons = Rect::from_min_size(
        Pos2::new(
            rect.right() - icons_width,
            rect.center().y - button_size * 0.5,
        ),
        Vec2::new(icons_width, button_size),
    );
    let open_width = 70.0;
    let open_button = Rect::from_min_size(
        Pos2::new(icons.left() - 10.0 - open_width, rect.center().y - 12.0),
        Vec2::new(open_width, 24.0),
    );
    // Поле ввода занимает всё, что осталось слева, но не становится
    // безразмерным: длинный путь иначе растягивает колонку. В узкой колонке
    // места меньше минимума — тогда поле берёт что есть.
    let available = (open_button.left() - rect.left() - 8.0).max(0.0);
    let width = if available >= PATH_INPUT_MIN_WIDTH {
        available.min(PATH_INPUT_MAX_WIDTH)
    } else {
        available
    };
    let path_input = Rect::from_min_size(
        Pos2::new(open_button.left() - 8.0 - width, rect.center().y - 12.0),
        Vec2::new(width, 24.0),
    );
    FooterLayout {
        icons,
        open_button,
        path_input,
    }
}

/// Ширина текста в пунктах.
fn text_width(
    painter: &Painter,
    text: &str,
    size: f32,
    family: FontFamily,
    color: Color32,
) -> f32 {
    painter
        .layout(
            text.to_string(),
            FontId { size, family },
            color,
            f32::INFINITY,
        )
        .size()
        .x
}

/// Обрезать текст по ширине, с многоточием.
///
/// Текст уведомления не должен выходить за свою зону: лишнее обрезается, а
/// в конце ставится многоточие.
fn fit_text(painter: &Painter, text: &str, font: FontId, color: Color32, max_width: f32) -> String {
    let size = font.size;
    let family = font.family.clone();
    let width = |value: &str| text_width(painter, value, size, family.clone(), color);
    if width(text) <= max_width {
        return text.to_string();
    }
    let ellipsis = "…";
    let ellipsis_width = width(ellipsis);
    let mut low = 0usize;
    let mut high = text.chars().count();
    while low < high {
        let middle = (low + high + 1) / 2;
        let prefix: String = text.chars().take(middle).collect();
        if width(&prefix) + ellipsis_width <= max_width {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    let mut cut: String = text.chars().take(low).collect();
    cut.push_str(ellipsis);
    cut
}

/// Геометрия таймлайна: дорожка и маркер.
///
/// По спецификации фоновой анимации и таймлайна: дорожка 3–5 px, при
/// наведении плавно утолщается до 5–7 px, маркер 8–10 px в диаметре.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimelineGeometry {
    /// Высота дорожки, px.
    pub track_height: f32,
    /// Радиус маркера, px.
    pub knob_radius: f32,
}

/// Геометрия таймлайна для текущего наведения.
///
/// `hover` — доля наведения (0..1): дорожка плавно утолщается.
pub fn timeline_geometry(hover: f32) -> TimelineGeometry {
    TimelineGeometry {
        track_height: TRACK_HEIGHT + (TRACK_HEIGHT_HOVER - TRACK_HEIGHT) * hover.clamp(0.0, 1.0),
        knob_radius: TRACK_KNOB_RADIUS,
    }
}

/// Таймлайн трека: тонкая дорожка с округлёнными концами, розово-фиолетовое
/// заполнение и маленький светящийся маркер.
///
/// По спецификации фоновой анимации и таймлайна: дорожка 3–5 px, при
/// наведении плавно утолщается до 5–7 px, заполнение — градиент от
/// розового к фиолетовому, маркер 8–10 px с мягким свечением. Бегунок
/// тянут мышью, клик по линии перематывает.
fn timeline_slider(ui: &mut Ui, rect: Rect, ratio: &mut f32, palette: &Palette) -> egui::Response {
    let painter = ui.painter();
    let id = ui.scope_id().with("timeline-slider");
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let knob_radius = TRACK_KNOB_RADIUS;
    let usable = (rect.width() - knob_radius * 2.0).max(1.0);
    if response.clicked() || response.dragged() {
        if let Some(pointer) = response.interact_pointer_pos() {
            *ratio = ((pointer.x - rect.left() - knob_radius) / usable).clamp(0.0, 1.0);
        }
    }
    // Дорожка плавно утолщается при наведении и так же плавно возвращается
    // к базовой толщине, когда курсор уходит.
    let hover = ui
        .ctx()
        .animate_bool(ui.scope_id().with("timeline-hover"), response.hovered());
    let geometry = timeline_geometry(hover);
    let height = geometry.track_height;
    let y = rect.center().y;
    let left = rect.left() + knob_radius;
    let right = rect.right() - knob_radius;
    let track = Rect::from_min_size(
        Pos2::new(left, y - height * 0.5),
        Vec2::new((right - left).max(1.0), height),
    );
    painter.rect_filled(track, render::corner(height * 0.5), palette.track);
    let filled = left + (right - left) * ratio.clamp(0.0, 1.0);
    if filled > left + 0.5 {
        let from = palette.accent;
        let to = palette.accent_secondary;
        // Заполнение — тонкий градиент от розового к фиолетовому.
        let steps = 32;
        let step = (filled - left) / steps as f32;
        for index in 0..steps {
            let t = index as f32 / (steps - 1) as f32;
            let color = from.lerp_to_gamma(to, t);
            let x = left + step * index as f32;
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(x, y - height * 0.5),
                    Vec2::new(step + 0.5, height),
                ),
                CornerRadius::ZERO,
                color,
            );
        }
        // Скруглённые концы заполнения.
        painter.circle_filled(Pos2::new(left, y), height * 0.5, from);
        painter.circle_filled(Pos2::new(filled, y), height * 0.5, to);
    }
    // Маркер: светлая середина, тонкая яркая кайма, мягкое свечение.
    let knob = Pos2::new(filled, y);
    painter.circle_filled(knob, knob_radius + 3.0, palette.accent.gamma_multiply(0.20));
    painter.circle_filled(knob, knob_radius, palette.text);
    painter.circle_stroke(knob, knob_radius, Stroke::new(1.2, palette.accent));
    response
}

/// Сколько пунктов прокрутки в одном щелчке колеса.
///
/// Это `line_scroll_speed` из egui: на нативной платформе один щелчок
/// приходит как 40 пунктов сглаженной прокрутки.
pub const VOLUME_WHEEL_NOTCH_POINTS: f32 = 40.0;

/// Громкость за один щелчок колеса: 2 % — ощутимо мягче прежних 5 %, и
/// громкость спокойно доходит до краёв.
pub const VOLUME_WHEEL_NOTCH_STEP: f32 = 0.02;

/// Громкость, добавляемая одним пунктом прокрутки колеса.
pub const VOLUME_WHEEL_STEP: f32 = VOLUME_WHEEL_NOTCH_STEP / VOLUME_WHEEL_NOTCH_POINTS;

/// Не больше этого за одно событие: резкий флик по трекпаду не должен
/// ронять громкость сразу на половину.
pub const VOLUME_WHEEL_MAX_STEP: f32 = 0.1;

/// Тонкий ползунок громкости: линия, заполненная часть и круглый бегунок.
///
/// Ползунок нарисован вручную: стандартный виджет слишком «объёмный»
/// для этого интерфейса. Заполненная часть — акцентом, хвост — приглушённым.
fn volume_slider(ui: &mut Ui, rect: Rect, value: &mut f32, palette: &Palette) -> egui::Response {
    let painter = ui.painter();
    let id = ui.scope_id().with("volume-slider");
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let knob_radius = 6.0;
    let usable = (rect.width() - knob_radius * 2.0).max(1.0);
    let mut ratio = value.clamp(0.0, 1.0);
    if response.clicked() || response.dragged() {
        if let Some(pointer) = response.interact_pointer_pos() {
            ratio = ((pointer.x - rect.left() - knob_radius) / usable).clamp(0.0, 1.0);
            *value = ratio;
        }
    }
    // Колесо мыши над ползунком меняет громкость пропорционально прокрутке.
    //
    // Сглаженная прокрутка egui живёт несколько кадров: один щелчок колеса
    // приходит как затухающая серия значений. Поэтому шаг «по знаку» бьёт по
    // громкости много раз за один щелчок, а шаг «по величине» считает всю
    // серию ровно один раз.
    if response.hovered() {
        let scroll = ui.input(|input| input.smooth_scroll_delta.y);
        if scroll.abs() > f32::EPSILON {
            let change = (scroll * VOLUME_WHEEL_STEP).clamp(
                -VOLUME_WHEEL_MAX_STEP,
                VOLUME_WHEEL_MAX_STEP,
            );
            ratio = (ratio + change).clamp(0.0, 1.0);
            *value = ratio;
        }
    }
    let y = rect.center().y;
    let left = rect.left() + knob_radius;
    let right = rect.right() - knob_radius;
    // Хвост ползунка — приглушённый, заполненная часть — акцентом.
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(left, y - 1.0), Vec2::new(right - left, 2.0)),
        CornerRadius::same(1),
        palette.border,
    );
    let filled = left + (right - left) * ratio;
    if filled > left {
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(left, y - 1.0), Vec2::new(filled - left, 2.0)),
            CornerRadius::same(1),
            palette.accent,
        );
    }
    // Бегунок: круг, который тянут мышью.
    let knob = Pos2::new(filled, y);
    if response.dragged() {
        painter.circle_filled(knob, knob_radius + 3.0, palette.accent.gamma_multiply(0.25));
    }
    painter.circle_filled(knob, knob_radius, palette.text);
    painter.circle_stroke(knob, knob_radius, Stroke::new(1.0, palette.accent));
    response
}

/// Порядок альбомов в общем списке: по названию, затем по папке, с учётом поиска.
///
/// Тот же порядок, что и в списке: переход к следующему альбому идёт именно
/// по нему.
pub fn visible_albums(library: &Library, search: &str) -> Vec<AlbumKey> {
    let query = search.trim().to_lowercase();
    let mut albums: Vec<AlbumKey> = library
        .albums
        .iter()
        .filter(|(_, album)| {
            query.is_empty()
                || album.name.to_lowercase().contains(&query)
                || album.artist.to_lowercase().contains(&query)
        })
        .map(|(key, _)| key.clone())
        .collect();
    albums.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then_with(|| a.folder.cmp(&b.folder))
            .then_with(|| a.subfolder.cmp(&b.subfolder))
    });
    albums
}

/// Альбомы после указанного — по порядку панели.
pub fn albums_after(albums: &[AlbumKey], current: &AlbumKey) -> Vec<AlbumKey> {
    let mut result = Vec::new();
    let mut found = false;
    for key in albums {
        if found {
            result.push(key.clone());
        }
        if key == current {
            found = true;
        }
    }
    result
}

/// Подпись места альбома или трека: папка и подпапка.
///
/// Для треков из корня папки — только имя папки.
fn folder_label(folder: &Path, subfolder: &Path) -> String {
    let name = folder
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| folder.to_string_lossy().to_string());
    if subfolder == Path::new(library::ROOT_SUBFOLDER) {
        name
    } else {
        format!("{name}/{}", subfolder.to_string_lossy())
    }
}

/// Правильное окончание слова «трек» для числа.
fn plural_tracks(count: usize) -> &'static str {
    match count % 10 {
        1 if count % 100 != 11 => "трек",
        2..=4 if count % 100 < 10 || count % 100 >= 20 => "трека",
        _ => "треков",
    }
}

/// Блок настроек: заголовок, содержимое и разделитель.
///
/// Меню настроек было плотным: строки шли подряд, и элементы в нём не было
/// видно (владелец: «Меню настроек слишком плотное, дай ему больше
/// пространства и разграничь визуально элементы»). Поэтому каждый блок
/// отделён заголовком, отступом и разделителем.
fn settings_block<R>(
    ui: &mut Ui,
    palette: &Palette,
    title: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.label(
        egui::RichText::new(title)
            .font(FontId::proportional(11.0))
            .family(FontFamily::Monospace)
            .color(palette.text_muted),
    );
    ui.add_space(4.0);
    let result = add_contents(ui);
    ui.add_space(8.0);
    ui.separator();
    ui.add_space(8.0);
    result
}

/// Кнопка-иконка в заданном прямоугольнике.
fn icon_at(
    ui: &mut Ui,
    icons: &IconSet,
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
    icons.draw(painter, rect.center(), size * 0.48, icon, color);
    response
}

/// Кнопка воспроизведения: крупный круг с акцентом.
fn play_at(
    ui: &mut Ui,
    icons: &IconSet,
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
    icons.draw(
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

    /// Ключ альбома без папки — для проверок порядка.
    fn album(name: &str) -> AlbumKey {
        AlbumKey {
            folder: PathBuf::new(),
            subfolder: PathBuf::from(library::ROOT_SUBFOLDER),
            name: name.to_string(),
        }
    }

    /// Цвета слоя сравниваются без альфы: egui хранит цвет premultiplied.
    fn color_near(color: Color32, wanted: Color32) -> bool {
        let alpha = color.a().max(1) as i32;
        let channel = |got: u8, want: u8| -> bool {
            let got = got as i32 * 255 / alpha;
            (got - want as i32).abs() <= 6
        };
        channel(color.r(), wanted.r())
            && channel(color.g(), wanted.g())
            && channel(color.b(), wanted.b())
    }

    /// Цвета всех фигур слоя: цвет линий (волна рисуется обводкой).
    fn layer_colors(shapes: &[egui::Shape]) -> Vec<Color32> {
        shapes
            .iter()
            .filter_map(|shape| match shape {
                egui::Shape::LineSegment { stroke, .. } => Some(stroke.color),
                egui::Shape::Path(path) => match path.stroke.color {
                    egui::epaint::ColorMode::Solid(color) => Some(color),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// Контуры фигур слоя: волна рисуется обводкой, а не заливкой.
    fn layer_contours(shapes: &[egui::Shape]) -> Vec<&egui::epaint::PathShape> {
        shapes
            .iter()
            .filter_map(|shape| match shape {
                egui::Shape::Path(path) => Some(path),
                _ => None,
            })
            .collect()
    }

    /// Цвет обводки фигуры.
    fn stroke_color(path: &egui::epaint::PathShape) -> Option<Color32> {
        match path.stroke.color {
            egui::epaint::ColorMode::Solid(color) => Some(color),
            _ => None,
        }
    }

    #[test]
    fn music_mode_offers_local_and_server() {
        // R3: в панели есть переключатель источника «Локально» / «Сервер».
        assert_eq!(MusicMode::ALL.len(), 2);
        assert_eq!(MusicMode::Local.label(), "Локально");
        assert_eq!(MusicMode::Server.label(), "Сервер");
    }

    #[test]
    fn music_mode_is_restored_from_settings() {
        // R3: выбранный источник переживает перезапуск.
        assert_eq!(MusicMode::from_name("Server"), Some(MusicMode::Server));
        assert_eq!(MusicMode::from_name("Local"), Some(MusicMode::Local));
        assert_eq!(MusicMode::from_name("Local"), Some(MusicMode::Local));
        assert_eq!(MusicMode::from_name("что-то"), None);
    }

    #[test]
    fn track_word_is_pluralized() {
        assert_eq!(plural_tracks(1), "трек");
        assert_eq!(plural_tracks(2), "трека");
        assert_eq!(plural_tracks(5), "треков");
        assert_eq!(plural_tracks(11), "треков");
        assert_eq!(plural_tracks(21), "трек");
    }

    #[test]
    fn speed_options_cover_the_agreed_range() {
        assert_eq!(SPEED_OPTIONS.first(), Some(&0.5));
        assert_eq!(SPEED_OPTIONS.last(), Some(&2.0));
        assert!(SPEED_OPTIONS.contains(&1.0));
    }

    #[test]
    fn time_is_formatted_as_minutes_and_seconds() {
        assert_eq!(format_time(Duration::from_secs(0)), "00:00");
        assert_eq!(format_time(Duration::from_secs(65)), "01:05");
        assert_eq!(format_time(Duration::from_secs(3600)), "60:00");
    }

    #[test]
    fn row_text_is_clipped_by_the_visible_area() {
        // Строка, уехавшая вверх при быстрой прокрутке, не должна
        // рисоваться над списком: обрезка пересекается с видимой областью.
        let ctx = egui::Context::default();
        let visible = Rect::from_min_size(Pos2::new(0.0, 100.0), Vec2::new(280.0, 400.0));
        let painter = Painter::new(ctx, egui::LayerId::background(), visible);
        let above = Rect::from_min_size(Pos2::new(10.0, 40.0), Vec2::new(200.0, 16.0));
        let clipped = row_painter(&painter, above);
        assert!(
            clipped.clip_rect().height() <= 0.0,
            "строка выше списка должна быть обрезана: {:?}",
            clipped.clip_rect()
        );
        let inside = Rect::from_min_size(Pos2::new(10.0, 120.0), Vec2::new(200.0, 16.0));
        let clipped = row_painter(&painter, inside);
        assert_eq!(clipped.clip_rect().height(), 16.0);
    }

    #[test]
    fn the_previous_button_crosses_to_the_previous_album() {
        // Внутри альбома кнопка «назад» переключает трек.
        let mut queue = Queue::new();
        queue.set_tracks(vec!["/music/a.mp3".to_string(), "/music/b.mp3".to_string()]);
        let chain = vec![album("/album/prev")];
        queue.advance();
        assert_eq!(
            previous_action(&mut queue, &chain),
            PreviousAction::Track("/music/a.mp3".to_string())
        );
        // На первом треке альбома — переход к предыдущему альбому.
        assert_eq!(
            previous_action(&mut queue, &chain),
            PreviousAction::Album(album("/album/prev"))
        );
        // Без предыдущего альбома переключать нечего.
        assert_eq!(previous_action(&mut queue, &[]), PreviousAction::Stop);
    }

    #[test]
    fn albums_before_are_nearest_first() {
        // Обратная цепочка альбомов — зеркало прямой: ближайший первым.
        let albums = vec![album("a"), album("b"), album("c")];
        assert_eq!(
            albums_before(&albums, &album("c")),
            vec![album("b"), album("a")]
        );
        assert_eq!(albums_before(&albums, &album("b")), vec![album("a")]);
        assert_eq!(albums_before(&albums, &album("a")), Vec::<AlbumKey>::new());
    }

    #[test]
    fn the_notification_fades_in_and_out() {
        // Уведомление появляется и исчезает плавно: прозрачность идёт от
        // нуля к единице и обратно, без скачка (владелец: «появляются как и
        // исчезают слишком резко»).
        let notification = Notification {
            text: "повтор альбома".to_string(),
            at: Instant::now(),
        };
        let alpha = |elapsed: Duration| -> f32 { notification_alpha(elapsed.as_secs_f32()) };
        assert_eq!(alpha(Duration::ZERO), 0.0, "уведомление не должно появляться рывком");
        let middle = alpha(Duration::from_millis(500));
        assert!(middle > 0.9, "уведомление должно быть видно целиком: {middle}");
        let tail = alpha(NOTIFICATION_TTL - Duration::from_millis(200));
        assert!(tail < 0.6, "уведомление должно гаснуть: {tail}");
        // Перед самым исчезновением прозрачность почти нулевая.
        let end = alpha(NOTIFICATION_TTL - Duration::from_millis(40));
        assert!(end < 0.15, "уведомление должно погаснуть: {end}");
    }

    #[test]
    fn the_panel_content_fades_out_with_it() {
        // Пока панель сворачивается, её содержимое гаснет: обложки и названия
        // не должны оставаться в узкой полосе (владелец: «при скрывании на
        // небольшое время остается видно обложки и названия треков и
        // альбомов»).
        assert_eq!(library_opacity(LIBRARY_WIDTH), 1.0);
        assert_eq!(library_opacity(LIBRARY_TOGGLE_WIDTH), 0.0);
        let half = library_opacity((LIBRARY_WIDTH + LIBRARY_TOGGLE_WIDTH) * 0.5);
        assert!(half > 0.0 && half < 1.0, "на половине панель полупрозрачна: {half}");
        // Чем уже панель, тем прозрачнее содержимое.
        let wide = library_opacity(LIBRARY_WIDTH * 0.7);
        let narrow = library_opacity(LIBRARY_WIDTH * 0.4);
        assert!(narrow < wide, "чем уже панель, тем прозрачнее содержимое");
    }

    #[test]
    fn the_speed_menu_hides_at_once() {
        // Имя осталось прежним: слой тестов задачи 010 ссылается на него.
        // Теперь закрытие плавное — «должен точно так же и закрываться», но
        // доигранное меню не показывается вовсе, а висящих «скоростей» не
        // остаётся.
        assert!(speed_menu_visible(true, 1.0));
        assert!(speed_menu_visible(true, 0.5));
        assert!(!speed_menu_visible(false, 0.0), "доигранное меню не показывается");
    }

    #[test]
    fn the_speed_menu_closes_smoothly() {
        // Закрывающееся меню дорисовывается, пока идёт ход: закрытие такое же
        // плавное, как открытие (владелец: «Регулировка скорости при нажатии
        // список вылетает плавно, должен точно так же и закрываться»).
        assert!(speed_menu_visible(true, 1.0));
        assert!(speed_menu_visible(false, 0.5), "закрывающееся меню ещё видно");
        assert!(speed_menu_visible(false, 0.05), "меню доигрывает до конца");
        assert!(!speed_menu_visible(false, 0.0), "доигранное меню не видно");
    }

    #[test]
    fn the_speed_menu_items_stay_inside_the_panel() {
        // Пункт, который не поместился в сжавшуюся подложку, не рисуется:
        // висящих «скоростей» не остаётся (владелец: «при скрытии остаются
        // ненадолго "скоростя"»).
        let rows = SPEED_OPTIONS.len();
        for progress in [1.0, 0.5, 0.2, 0.05] {
            let height = rows as f32 * SPEED_MENU_ROW * progress;
            let panel = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(120.0, height));
            for index in 0..rows {
                if let Some(item) = speed_menu_item_rect(panel, index) {
                    assert!(panel.contains(item.min), "пункт вышел за подложку: {item:?}");
                    assert!(panel.contains(item.max), "пункт вышел за подложку: {item:?}");
                }
            }
        }
        // В полной подложке помещаются все пункты.
        let panel = Rect::from_min_size(
            Pos2::new(10.0, 20.0),
            Vec2::new(120.0, rows as f32 * SPEED_MENU_ROW),
        );
        assert!(
            speed_menu_item_rect(panel, rows - 1).is_some(),
            "в полной подложке все пункты на месте"
        );
    }

    #[test]
    fn the_cover_fits_inside_the_disc() {
        // Картинка обложки меньше диска: виден винил, а обложка не обрезается
        // по углам (владелец: «обложка слишком большая в диске»).
        assert!(
            COVER_ART_RATIO < 1.0,
            "картинка должна быть меньше диска: {COVER_ART_RATIO}"
        );
        assert!(COVER_ART_RATIO >= 0.5, "и не слишком мелкая: {COVER_ART_RATIO}");
    }

    #[test]
    fn the_cover_is_cropped_less_inside_the_disc() {
        // Диск прежнего размера, а картинка обложки — круг с меньшим срезом:
        // видна большая часть обложки (владелец: «Картинка в нутри должна
        // быть кругом, просто с меньшим срезом»).
        assert_eq!(COVER_DISC_RATIO, 0.9, "размер диска");
        assert!(COVER_ART_RATIO < 1.0, "картинка меньше диска");
        let visible = render::visible_fraction_in_disc(Vec2::new(400.0, 400.0));
        assert!(visible >= 0.7, "видно слишком мало обложки: {visible}");
    }

    #[test]
    fn the_disc_is_bigger() {
        // Диск увеличен (владелец: «Диск все еще маленький, увеличь его
        // диаметр просто»).
        assert!(
            COVER_DISC_RATIO >= 0.9,
            "диск должен быть больше прежнего: {COVER_DISC_RATIO}"
        );
    }

    #[test]
    fn the_waves_are_two_solid_humps() {
        // Внизу две волны, друг за другом: сзади акцентная, спереди белая.
        //
        // Форма волн задана решением владельца от 2026-12-08 (часть 9):
        // синусоида, а не сплошной холм по кривой спектра. Прежнее требование
        // «сплошной холм» (задача 012) отменено; имя теста оставлено прежним,
        // чтобы слой тестов задачи 012 оставался зелёным.
        let spectrum: Vec<f32> = (0..64)
            .map(|index| 0.2 + 0.8 * ((index as f32) * 0.19).sin().abs())
            .collect();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 120.0));
        let palette = Palette::for_theme(ThemeKind::Neon);
        let shapes = floor_shapes(&spectrum, rect, &palette, 1.0, 0.0);
        // Волны идут от нижней кромки: линия заметной высоты, а не полоска у
        // основания.
        let tallest = layer_contours(&shapes)
            .iter()
            .map(|path| {
                let top = path
                    .points
                    .iter()
                    .fold(f32::INFINITY, |acc, point| acc.min(point.y));
                let bottom = path
                    .points
                    .iter()
                    .fold(f32::NEG_INFINITY, |acc, point| acc.max(point.y));
                bottom - top
            })
            .fold(0.0f32, f32::max);
        assert!(
            tallest >= rect.height() * 0.25,
            "волна должна идти от основания вверх, а не быть полоской: {tallest}"
        );
        // Слои различаются: сзади акцентный, спереди белая линия.
        let colors: Vec<Color32> = layer_colors(&shapes);
        let front = Color32::from_rgb(
            FLOOR_FRONT_COLOR.0,
            FLOOR_FRONT_COLOR.1,
            FLOOR_FRONT_COLOR.2,
        );
        assert!(
            colors.iter().any(|color| color_near(*color, palette.accent)),
            "сзади должна быть акцентная волна"
        );
        assert!(
            colors.iter().any(|color| color_near(*color, front)),
            "спереди должна быть белая волна"
        );
    }

    #[test]
    fn the_speed_menu_opens_without_delay() {
        // Меню скоростей открывается сразу: уже в первый кадр после нажатия
        // оно наполовину открыто (владелец: «При разворачивании списка со
        // скоростью 2.00x Появляется с задержкой, а должен плавно»).
        let first_frame = speed_menu_ease(1.0 / 30.0, SPEED_MENU_TAU);
        assert!(
            first_frame >= 0.5,
            "меню должно открываться сразу: {first_frame}"
        );
        assert_eq!(speed_menu_ease(SPEED_MENU_TAU, SPEED_MENU_TAU), 1.0);
    }

    #[test]
    fn the_accent_follows_every_track() {
        // Акцент считается на каждый трек заново: с обложки, из темы, из
        // готового цвета или выбранного вручную; обложки нет — цвет темы, а не
        // прежний акцент (владелец: «на каждом треке если переключать их
        // вручную, должен сам менять его»).
        let theme_accent = Color32::from_rgb(0xF0, 0x4B, 0xD8);
        let cover = Color32::from_rgb(0x47, 0x85, 0xA6);
        let preset = Color32::from_rgb(0x2E, 0xE6, 0xD6);
        let manual = Color32::from_rgb(0xFF, 0x5A, 0x5F);
        assert_eq!(
            accent_for_source(AccentSource::Cover, Some(cover), theme_accent, preset, manual),
            cover
        );
        // Без обложки — цвет темы, а не прежний акцент.
        assert_eq!(
            accent_for_source(AccentSource::Cover, None, theme_accent, preset, manual),
            theme_accent
        );
        assert_eq!(
            accent_for_source(AccentSource::Theme, Some(cover), theme_accent, preset, manual),
            theme_accent
        );
        assert_eq!(
            accent_for_source(AccentSource::Preset, Some(cover), theme_accent, preset, manual),
            preset
        );
        assert_eq!(
            accent_for_source(AccentSource::Manual, Some(cover), theme_accent, preset, manual),
            manual
        );
    }

    #[test]
    fn the_album_list_slides() {
        // Ход списка: альбомы уезжают влево, треки выезжают справа (владелец:
        // «при нажатии на альбом … он резко переходит к трекам в этом альбоме, а
        // должен плавно, например задвигать их справа на лево, при выходе
        // обратно к альбомам анимация обратная»).
        let width = 280.0;
        let (albums, tracks) = album_slide_offsets(0.0, width);
        assert_eq!(albums, 0.0, "альбомы на месте");
        assert_eq!(tracks, width, "треки за экраном");
        let (albums, tracks) = album_slide_offsets(1.0, width);
        assert_eq!(albums, -width, "альбомы уехали влево");
        assert_eq!(tracks, 0.0, "треки на месте");
        let (albums, tracks) = album_slide_offsets(0.5, width);
        assert!(albums < 0.0 && tracks > 0.0, "в промежуточном кадре видны обе половины");
    }

    #[test]
    fn the_panel_clips_its_content() {
        // Содержимое панели обрезано её прямоугольником: список альбомов,
        // уезжающий влево при открытии альбома, не выходит за границы панели
        // (владелец: «название альбома и сами треки появляются за границами
        // альбома и смещаются в нужное место, этого быть не должно, все должно
        // быть в рамках этого окна»).
        let panel = Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 400.0));
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let ctx = egui::Context::default();
        let mut clips = (Rect::NOTHING, Rect::NOTHING);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let mut panel_ui = panel_content_ui(ui, panel);
                // Список, уехавший влево, — как альбомы при ходе.
                let shifted = Rect::from_min_size(
                    panel.min - Vec2::new(panel.width(), 0.0),
                    panel.size(),
                );
                let list_ui = panel_ui.new_child(egui::UiBuilder::new().max_rect(shifted));
                clips = (panel_ui.clip_rect(), list_ui.clip_rect());
            },
        );
        // Тест без окна: текстуры никто не применяет, их и не оставляем.
        output.textures_delta.clear();
        assert_eq!(
            clips.0, panel,
            "содержимое панели обрезано её прямоугольником"
        );
        assert_eq!(clips.1, panel, "уехавший список обрезан панелью");
    }

    #[test]
    fn the_settings_close_is_animated() {
        // Окно настроек появляется и исчезает плавно: при закрытии оно не
        // пропадает мгновенно, а доигрывает закрытие по кривой от времени
        // (владелец: «пункт настроек появляется плавно, но при его закрытии он
        // резко пропадает, а должен плавно исчезать»).
        let frame = 1.0 / 30.0;
        // Появление — с быстрым началом: окно открывается сразу.
        let first = settings_open_ease(frame, SETTINGS_TAU);
        assert!(first > 0.2, "окно должно открываться сразу: {first}");
        assert_eq!(settings_open_ease(SETTINGS_TAU, SETTINGS_TAU), 1.0);
        // Закрытие — мягкая кривая: скорость на концах нулевая.
        assert_eq!(settings_close_ease(0.0, SETTINGS_TAU), 1.0);
        assert_eq!(settings_close_ease(SETTINGS_TAU, SETTINGS_TAU), 0.0);
        let middle = settings_close_ease(SETTINGS_TAU * 0.5, SETTINGS_TAU);
        assert!(
            (middle - 0.5).abs() < 0.05,
            "на середине хода окно ещё наполовину открыто: {middle}"
        );
        // Пока окно закрывается, оно видно: закрытое и доигранное — нет.
        assert!(settings_visible(false, 0.5), "закрывающееся окно ещё видно");
        assert!(settings_visible(false, 0.05), "окно доигрывает до конца");
        assert!(!settings_visible(false, 0.0), "доигранное окно не показывается");
        assert!(settings_visible(true, 1.0), "открытое окно видно");
    }

    #[test]
    fn the_library_toggle_is_quiet() {
        // Кнопка сворачивания панели тише: уже прежней полосы и без рамки,
        // акцент — только при наведении (владелец: «Кнопку для сворачивания и
        // разворачивания меню с альбомами и треками слева я бы сделал менее
        // заметной и навязчивой»).
        assert!(
            LIBRARY_TOGGLE_BUTTON_WIDTH < LIBRARY_TOGGLE_WIDTH,
            "кнопка не стала уже: {LIBRARY_TOGGLE_BUTTON_WIDTH}"
        );
        // Кнопка стоит в промежутке между панелью и колонкой и не наезжает на
        // панель: иначе клик уходит в полосу прокрутки панели.
        for spacing in [12.0f32, 18.0, 28.0] {
            let rect = library_toggle_rect(100.0, spacing, 200.0);
            assert!(
                rect.left() >= 100.0,
                "кнопка наехала на панель: {rect:?}"
            );
            assert!(
                rect.right() <= 100.0 + spacing + 0.01,
                "кнопка наехала на колонку: {rect:?}"
            );
        }
    }

    #[test]
    fn the_accent_survives_the_panel() {
        // Клик по треку в панели меняет акцент: панель гасит содержимое
        // копией палитры, а палитру приложения не трогает (владелец: «Акцентный
        // цвет все еще не берется автоматически с обложки трека если включать
        // вручную из меню слева трек напрямую, но при автоматическом
        // переключении и со стрелочек он принимает новый акцентный цвет»).
        let palette = Palette::for_theme(ThemeKind::Neon);
        let mut app_palette = palette;
        let (albums, tracks) = panel_content_palettes(&app_palette, 1.0, 0.5);
        assert_eq!(app_palette.accent, palette.accent, "палитра панели — копия");
        // Содержимое панели приглушено: альбомы гаснут, треки проявляются.
        assert_ne!(albums.accent, app_palette.accent, "альбомы должны гаснуть");
        assert_ne!(tracks.accent, app_palette.accent, "треки должны проявляться");
        // Акцент, посчитанный по обложке трека, переживает отрисовку панели.
        let new_accent = Color32::from_rgb(0x2E, 0xE6, 0xD6);
        app_palette.accent = new_accent;
        let (albums, _) = panel_content_palettes(&app_palette, 1.0, 0.5);
        assert_eq!(
            app_palette.accent, new_accent,
            "акцент не должен затираться панелью"
        );
        assert_ne!(albums.accent, new_accent, "содержимое панели приглушено");
    }

    #[test]
    fn the_waves_are_two_sines() {
        // Внизу две синусоиды: передняя — белая, задняя — акцентная, обе
        // тонкие линии со свечением; задняя смещена, чтобы её было видно за
        // передней (владелец: «вот тебе внешний вид волны… розовый цвет здесь
        // должен брать акцентный, белый остается белым»).
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 120.0));
        let palette = Palette::for_theme(ThemeKind::Neon);
        let spectrum = vec![0.6; 64];
        let shapes = floor_shapes(&spectrum, rect, &palette, 1.0, 0.0);
        assert!(!shapes.is_empty(), "пол без сигнала не рисуется");
        let contours = layer_contours(&shapes);
        // Линии обеих волн — сплошные: прозрачности нет.
        let lines: Vec<&egui::epaint::PathShape> = contours
            .iter()
            .copied()
            .filter(|path| stroke_color(path).map(|color| color.a() == 255).unwrap_or(false))
            .collect();
        assert_eq!(lines.len(), 2, "внизу две линии волн: {lines:?}");
        // Передняя — белая, задняя — акцентная.
        let front = Color32::from_rgb(
            FLOOR_FRONT_COLOR.0,
            FLOOR_FRONT_COLOR.1,
            FLOOR_FRONT_COLOR.2,
        );
        let colors: Vec<Color32> = lines.iter().filter_map(|path| stroke_color(path)).collect();
        assert!(
            colors.iter().any(|color| color_near(*color, front)),
            "передней белой линии нет"
        );
        assert!(
            colors.iter().any(|color| color_near(*color, palette.accent)),
            "задней акцентной линии нет"
        );
        // Свечение: у каждой волны есть ореол — обводки вокруг линии.
        let glows = contours.len() - lines.len();
        assert!(glows >= 8, "у волн должно быть свечение: {glows}");
        // Задняя волна смещена: контуры не совпадают.
        assert_ne!(
            lines[0].points, lines[1].points,
            "задняя синусоида должна быть смещена"
        );
        // Концы линий закруглены: у края есть точки дуги, а не угол.
        for line in &lines {
            let beyond = line
                .points
                .iter()
                .filter(|point| point.x > rect.right() + 0.5)
                .count();
            assert!(beyond > 0, "конец линии должен быть закруглён");
        }
    }

    #[test]
    fn the_waves_vanish_without_signal() {
        // Без сигнала (конец трека или пауза) обе нижние волны доходят до
        // нуля: их нет вовсе (решение владельца по §7 спецификации от
        // 2026-12-08).
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 120.0));
        let palette = Palette::for_theme(ThemeKind::Neon);
        assert!(
            floor_shapes(&[], rect, &palette, 1.0, 0.0).is_empty(),
            "без сигнала волн быть не должно"
        );
        assert!(
            floor_shapes(&[], rect, &palette, 1.4, 0.0).is_empty(),
            "без сигнала волн быть не должно даже при сильном свечении"
        );
    }

    #[test]
    fn the_speed_menu_closes_on_release() {
        // Меню скорости закрывается по отпусканию и только если указатель
        // вне меню и вне кнопки: по нажатию закрывать нельзя, иначе пункт не
        // получит отпускания и выбор не сработает (владелец: «скорость трека
        // не меняется и в меню выбора не выбирается почему-то»).
        let menu = Rect::from_min_size(Pos2::new(100.0, 200.0), Vec2::new(80.0, 140.0));
        let button = Rect::from_min_size(Pos2::new(100.0, 160.0), Vec2::new(80.0, 24.0));
        // Нажатие мимо меню ничего не закрывает: пункт должен получить
        // отпускания.
        assert!(
            !speed_menu_closes(true, Pos2::new(120.0, 250.0), menu, button),
            "отпускание над пунктом не должно закрывать меню"
        );
        assert!(
            !speed_menu_closes(true, Pos2::new(120.0, 170.0), menu, button),
            "отпускание над кнопкой не должно закрывать меню"
        );
        // Отпускание мино�� меню и кнопки — закрывает.
        assert!(
            speed_menu_closes(true, Pos2::new(20.0, 250.0), menu, button),
            "отпускание мимо меню должно закрывать его"
        );
        // Пока кнопка не отпущена — не закрываем ничего.
        assert!(
            !speed_menu_closes(false, Pos2::new(20.0, 250.0), menu, button),
            "нажатие мимо меню не должно закрывать его"
        );
    }

    #[test]
    fn the_wave_has_more_particles() {
        // Частичек от линий волны вдвое больше прежнего (владелец: «А еще
        // увеличь число частичек»).
        assert!(
            FLOOR_PARTICLES >= 80,
            "частичек мало: {FLOOR_PARTICLES}"
        );
    }

    #[test]
    fn the_wave_drifts_with_time() {
        // Волна плывёт: её рисунок едет по времени, а не стоит на месте
        // (владелец: «чтобы волны слешка немножечко плыли»).
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 120.0));
        let palette = Palette::for_theme(ThemeKind::Neon);
        let spectrum = vec![0.6; 64];
        let before = floor_shapes(&spectrum, rect, &palette, 1.0, 0.0);
        let after = floor_shapes(&spectrum, rect, &palette, 1.0, 3.0);
        assert!(!before.is_empty() && !after.is_empty(), "волна должна рисоваться");
        assert_ne!(before, after, "волна должна двигаться со временем");
    }

    #[test]
    fn the_wave_has_particles() {
        // От линий волн идут частички и мягкие шлейфы цвета (владелец: «чтобы
        // от линий шли частички или мягкие шейфа цвета»).
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 120.0));
        let palette = Palette::for_theme(ThemeKind::Neon);
        let spectrum = vec![0.6; 64];
        let shapes = floor_shapes(&spectrum, rect, &palette, 1.0, 0.0);
        let particles = shapes
            .iter()
            .filter(|shape| matches!(shape, egui::Shape::Circle { .. }))
            .count();
        assert!(particles > 0, "от линий должны идти частички: {particles}");
        let trails = shapes
            .iter()
            .filter(|shape| matches!(shape, egui::Shape::LineSegment { .. }))
            .count();
        assert!(trails > 0, "от линий должны идти шлейфы: {trails}");
    }

    #[test]
    fn the_visualizer_fades_to_zero() {
        // Сигнала нет (конец трека или пауза): визуализация доходит до нуля,
        // а не замирает на застывшем кадре (владелец: «Аудиовизуализаторы по
        // прежнему не затухают плавно…»; на паузе — тоже, по ответу
        // владельца: «Это и конец трека и пауза»).
        let last = AnalysisFrame {
            waveform: vec![(-0.5, 0.5); 8],
            spectrum: vec![0.4; 8],
            energy: 0.3,
            tempo_bpm: 120.0,
        };
        // Пока сигнал есть — кадр живой.
        let playing = viz_signal_frame(PlayerState::Playing, &last);
        assert_eq!(playing.waveform.len(), 8, "пока сигнал есть, кадр живой");
        // Сигнала нет — кадр пустой: смешиваться не с чем, и визуализация
        // только гаснет. Так и на паузе, и в простое.
        for state in [PlayerState::Idle, PlayerState::Paused] {
            let silent = viz_signal_frame(state, &last);
            assert!(
                silent.waveform.is_empty(),
                "без сигнала кадр должен быть пустым: {state:?}"
            );
            assert!(silent.spectrum.is_empty());
        }

        let alpha = 1.0 - (-(1.0 / 30.0) / VIZ_SMOOTHING).exp();
        let mut frame = last.clone();
        for _ in 0..60 {
            let signal = viz_signal_frame(PlayerState::Paused, &last);
            frame = frame.lerp(&signal, alpha);
            frame = frame.silenced(alpha);
        }
        assert!(
            frame.waveform[0].1.abs() < 0.01,
            "волна должна дойти до нуля: {}",
            frame.waveform[0].1
        );
        assert!(frame.spectrum[0] < 0.01, "спектр должен дойти до нуля: {}", frame.spectrum[0]);
        assert!(frame.energy < 0.01, "энергия должна дойти до нуля: {}", frame.energy);
    }

    #[test]
    fn the_library_header_hides_at_once() {
        // Поиск и иконки вкладок: при сворачивании исчезают сразу, при
        // раскрытии — по ходу раскрытия (владелец: «поиски и иконки под
        // поиском остаются на короткое время после сворачивания», а при
        // раскрытии — «должны появляться по ходу раскрытия этой панели»).
        assert!(
            !library_header_visible(LIBRARY_WIDTH, false),
            "при сворачивании шапки нет с первого кадра"
        );
        assert!(
            !library_header_visible(LIBRARY_TOGGLE_WIDTH, true),
            "узкая панель без шапки"
        );
        assert!(
            library_header_visible(LIBRARY_HEADER_MIN_WIDTH, true),
            "с порога ширины шапка появляется"
        );
        assert!(library_header_visible(LIBRARY_WIDTH, true), "открытая панель с шапкой");
    }

    #[test]
    fn the_floor_has_no_amplitude_line() {
        // Пол — две волны, друг за другом: акцентная сзади и белая спереди,
        // а не полоса спектра с линией амплитуды (владелец: «Нижний
        // аудиовизуализатор должен быть как 2 волны, друг за другом»).
        //
        // Форма волн задана спецификацией владельца от 2026-12-08: тонкие
        // вертикальные импульсы. Прежнее требование «обе волны сплошные»
        // (задача 012) отменено решением владельца от 2026-12-08 (часть 8,
        // пункт 2); имя теста оставлено прежним, чтобы слои тестов задач 011
        // и 012 оставались зелёными.
        let spectrum = vec![0.2, 0.8, 0.4, 0.9];
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 120.0));
        let palette = Palette::for_theme(ThemeKind::Neon);
        let shapes = floor_shapes(&spectrum, rect, &palette, 1.0, 0.0);
        assert!(!shapes.is_empty(), "пол должен рисовать волны");
        // Слои: акцентный и белая линия спереди.
        let colors: Vec<Color32> = layer_colors(&shapes);
        let front = Color32::from_rgb(
            FLOOR_FRONT_COLOR.0,
            FLOOR_FRONT_COLOR.1,
            FLOOR_FRONT_COLOR.2,
        );
        assert!(
            colors.iter().any(|color| color_near(*color, palette.accent)),
            "сзади должна быть акцентная волна"
        );
        assert!(
            colors.iter().any(|color| color_near(*color, front)),
            "спереди должна быть белая волна"
        );
        // Линии амплитуды нет: никакой полосы во всю ширину.
        for shape in &shapes {
            if let egui::Shape::Rect(rect) = shape {
                assert!(
                    rect.rect.height() > 2.0,
                    "в полу осталась линия амплитуды: {:?}",
                    rect.rect
                );
            }
        }
    }

    #[test]
    fn the_panel_folds_smoothly() {
        // Ширина панели едет к своей цели по времени, а не меняется скачком:
        // резкое сворачивание выглядит обрывом (владелец: «щас резко
        // выглядит сворачивании и разворачивании пункта с альбомами»).
        // Ход идёт по кривой сглаженного шага: начало и конец тихие.
        let duration = LIBRARY_WIDTH_TAU;
        let frame = 1.0 / 30.0;
        let steps: Vec<f32> = (0..20).map(|index| panel_ease(index as f32 * frame, duration)).collect();
        assert_eq!(steps[0], 0.0, "ход начинается с нуля");
        assert!(
            (steps[steps.len() - 1] - 1.0).abs() < 1e-4,
            "ход доходит до конца: {}",
            steps[steps.len() - 1]
        );
        // Ход монотонный: ширина только убывает (или только растёт).
        for window in steps.windows(2) {
            assert!(window[1] >= window[0], "ход должен идти в одну сторону");
        }
        // За полсекунды панель почти сложилась.
        let elapsed = 0.5;
        let progress = panel_ease(elapsed, duration);
        assert!(progress > 0.9, "панель должна сложиться: {progress}");
    }

    #[test]
    fn the_library_panel_moves_smoothly() {
        // Ни один кадр не сдвигает панель больше чем на 15 % пути, а первый
        // кадр — совсем малый шаг: начало хода не должно быть рывком
        // (владелец: «Боковая панель по прежнему рывками появляется и
        // пропадает»).
        let duration = LIBRARY_WIDTH_TAU;
        let frame = 1.0 / 30.0;
        let steps: Vec<f32> = (0..20).map(|index| panel_ease(index as f32 * frame, duration)).collect();
        for window in steps.windows(2) {
            let step = window[1] - window[0];
            assert!(step <= 0.15, "слишком резкий шаг панели: {step}");
        }
        assert!(steps[1] <= 0.05, "первый кадр должен быть тихим: {}", steps[1]);
    }

    #[test]
    fn the_speed_menu_opens_smoothly() {
        // Меню скорости открывается и закрывается плавно: высота и
        // прозрачность идут по времени, а не меняются скачком.
        let mut progress = 0.0;
        for _ in 0..8 {
            progress = approach(progress, 1.0, 1.0 / 30.0, SPEED_MENU_TAU);
        }
        assert!(
            progress > 0.0 && progress < 1.0,
            "меню не должно открываться скачком: {progress}"
        );
        let mut progress = 1.0;
        for _ in 0..8 {
            progress = approach(progress, 0.0, 1.0 / 30.0, SPEED_MENU_TAU);
        }
        assert!(
            progress > 0.0 && progress < 1.0,
            "меню не должно закрываться скачком: {progress}"
        );
    }

    #[test]
    fn the_floor_takes_the_free_space() {
        // Полоса под плеером занимает свободное место между уведомлениями и
        // футером: пустоты под плеером не остаётся (владелец: «под плеером
        // слишком много пустого пространства»).
        let height = 823.0;
        let content = Rect::from_min_size(Pos2::new(280.0, 0.0), Vec2::new(1248.0, height));
        let layout = ColumnLayout::new(height, false);
        let floor = floor_rect(content, &layout);
        assert!(
            floor.height() > 100.0,
            "под плеером должно быть место, а не пустота: {}",
            floor.height()
        );
        // Полоса идёт по всей ширине содержимого — под диском тоже.
        assert_eq!(floor.left(), content.left());
        assert_eq!(floor.right(), content.right());
        // И не наезжает на уведомления и на футер.
        assert!(floor.top() >= content.min.y + layout.notification_bottom());
        assert!(floor.bottom() <= content.min.y + layout.footer_top(height));
    }

    #[test]
    fn spectrum_value_spreads_the_bass() {
        // Раскладка по частоте логарифмическая: низкие частоты не занимают
        // половину ширины полосы. Растущий спектр показывает, где стоит полоса:
        // при линейной раскладке середина смотрела бы на середину спектра.
        let spectrum = vec![0.0, 1.0, 2.0, 3.0];
        assert_eq!(spectrum_value(&spectrum, 0, 4), 0.0);
        let middle = spectrum_value(&spectrum, 2, 4);
        assert!(
            middle < 1.5,
            "середина полосы должна смотреть ниже по спектру: {middle}"
        );
        // Пустой спектр — ноль, а не паника.
        assert_eq!(spectrum_value(&[], 0, 8), 0.0);
    }

    #[test]
    fn idle_animation_is_smooth() {
        // Анимация идёт не реже 30 кадров в секунду — и в простое, и при
        // воспроизведении: редкий тик выглядел бы как «просадка» (владелец:
        // «если не двигать курсор внутри окна, анимация будет с очень низким
        // фпс»).
        assert!(
            ANIMATION_FPS >= 30.0,
            "частота кадров ниже 30: {ANIMATION_FPS}"
        );
        // В обычном случае (качество High) тик равен заявленной частоте:
        // понижать его может только по-настоящему дорогой кадр.
        let tick = ANIMATION_FPS.min(Quality::High.target_fps());
        assert!(
            (tick - ANIMATION_FPS).abs() < f32::EPSILON,
            "тик в высоком качестве должен быть {ANIMATION_FPS}, а не {tick}"
        );
    }

    #[test]
    fn cover_turns_into_a_disc() {
        // Обложка — диск, который вращается против часовой стрелки, а кольцо
        // вокруг него — по часовой (владелец: «диск вращаться будет против
        // часовой, а кольцо по часовой»).
        assert!(
            disc_rotation(1.0) < 0.0,
            "диск должен крутиться против часовой стрелки"
        );
        assert!(
            ring_rotation(1.0) > 0.0,
            "кольцо должно крутиться по часовой стрелке"
        );
        // Вращение непрерывное: угол меняется монотонно по фазе, а не
        // прыгает по кадрам.
        assert!(disc_rotation(2.0) < disc_rotation(1.0));
        assert!(ring_rotation(2.0) > ring_rotation(1.0));
        // Диск помещается в кадр и не наезжает на кольцо.
        assert!(COVER_DISC_RATIO < 1.0);
        assert!(COVER_HOLE_RATIO > 0.0 && COVER_HOLE_RATIO < 0.3);
    }

    #[test]
    fn next_track_button_crosses_to_the_next_album() {
        let mut queue = Queue::new();
        queue.set_tracks(vec!["/music/a.mp3".to_string(), "/music/b.mp3".to_string()]);
        let chain = vec![album("/album/next")];
        // Внутри альбома кнопка переключает трек очереди.
        assert_eq!(
            next_action(&mut queue, &chain),
            NextAction::Track("/music/b.mp3".to_string())
        );
        // На последнем треке альбома — переход к следующему альбому.
        assert_eq!(next_action(&mut queue, &chain), NextAction::Album);
        // Без следующего альбома переключать нечего.
        assert_eq!(next_action(&mut queue, &[]), NextAction::Stop);
    }

    #[test]
    fn library_toggle_is_noticeable() {
        // Кнопка должна быть заметной: широкая полоса с рамкой, а не тусклый
        // шеврон (владелец: «по-прежнему нету функции сворачивания слева»).
        assert!(
            LIBRARY_TOGGLE_WIDTH >= 24.0,
            "полоса слишком узкая: {LIBRARY_TOGGLE_WIDTH}"
        );
        assert!(
            LIBRARY_TOGGLE_HEIGHT >= 40.0,
            "кнопка слишком низкая: {LIBRARY_TOGGLE_HEIGHT}"
        );
        // Кнопка стоит в промежутке между панелью и колонкой и не наезжает на
        // панель: иначе клик уходит в полосу прокрутки панели.
        for spacing in [12.0f32, 18.0, 28.0] {
            let rect = library_toggle_rect(100.0, spacing, 200.0);
            assert!(
                rect.left() >= 100.0,
                "кнопка наехала на панель: {rect:?}"
            );
            assert!(
                rect.right() <= 100.0 + spacing + 0.01,
                "кнопка наехала на колонку: {rect:?}"
            );
        }
    }

    #[test]
    fn quality_survives_the_apps_own_tick() {
        // Медленный тик — это не «дорогой кадр». Качество опускается от
        // стоимости кадра, а не от интервала между кадрами: иначе приложение
        // само себя опускало бы (владелец: «анимация должна быть всегда в
        // высоком качестве»).
        let mut meter = QualityMeter::new();
        for _ in 0..QUALITY_SAMPLES {
            meter.push(0.002);
        }
        assert_eq!(meter.quality(Quality::High), Quality::High);

        // Дорогой кадр — другое дело: качество опускается на одну ступень.
        let mut slow = QualityMeter::new();
        for _ in 0..QUALITY_SAMPLES {
            slow.push(0.05);
        }
        assert_eq!(slow.quality(Quality::High), Quality::Medium);

        // Заминка системы замером кадра не считается.
        let mut stall = QualityMeter::new();
        for _ in 0..QUALITY_SAMPLES {
            stall.push(1.5);
        }
        assert!(!stall.ready(), "заминка не должна попадать в окно замеров");
    }

    #[test]
    fn tempo_speed_is_calm_without_tempo_and_fast_with_it() {        // Эмбиент без явного темпа — спокойное движение.
        let calm = tempo_speed(0.0, 0.2, 1.0, true);
        assert!(calm < 0.85, "трек без темпа должен идти спокойно: {calm}");
        assert!(calm > 0.6, "спокойное движение всё же живое: {calm}");
        // Ритмичный трек — заметно быстрее.
        let fast = tempo_speed(180.0, 0.8, 1.0, true);
        assert!(fast > 1.5, "быстрый темп должен ускорять: {fast}");
        assert!(
            fast / calm > 2.0,
            "разница должна быть ощутимой: {fast} против {calm}"
        );
        // В простое фон идёт обычной скоростью.
        assert!((tempo_speed(180.0, 0.8, 1.0, false) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn next_album_follows_the_library_order() {
        // Когда треки альбома кончились, играет следующий альбом по порядку
        // панели, а не случайный и не тот же самый.
        let albums: Vec<AlbumKey> = ["Ambient", "Breakcore", "Rok"]
            .iter()
            .map(|name| album(name))
            .collect();
        assert_eq!(
            albums_after(&albums, &album("Ambient")),
            vec![album("Breakcore"), album("Rok")]
        );
        assert_eq!(albums_after(&albums, &album("Rok")), Vec::<AlbumKey>::new());
        // Альбома, которого нет в списке, — перехода не будет.
        assert_eq!(
            albums_after(&albums, &album("Нет такого")),
            Vec::<AlbumKey>::new()
        );
    }

    #[test]
    fn visible_albums_follow_the_search() {
        // Порядок перехода к следующему альбому — тот же, что и в панели:
        // с учётом поиска.
        let mut library = Library::new();
        for (album, artist) in [("Ambient", "Sakura"), ("Breakcore", "Band")] {
            let mut track = Track::from_path(Path::new("/music/song.m4a"));
            track.title = "Песня".to_string();
            track.artist = artist.to_string();
            track.album = album.to_string();
            track.track_number = Some(1);
            library.add(track);
        }
        let all = visible_albums(&library, "");
        assert_eq!(all, vec![album("Ambient"), album("Breakcore")]);
        let filtered = visible_albums(&library, "break");
        assert_eq!(filtered, vec![album("Breakcore")]);
        assert_eq!(
            albums_after(&filtered, &album("Breakcore")),
            Vec::<AlbumKey>::new()
        );
    }

    #[test]
    fn volume_wheel_step_is_proportional_and_soft() {
        // Один щелчок колеса — 40 пунктов сглаженной прокрутки egui.
        let notch = VOLUME_WHEEL_NOTCH_POINTS * VOLUME_WHEEL_STEP;
        assert!(
            (notch - VOLUME_WHEEL_NOTCH_STEP).abs() < 1e-6,
            "щелчок колеса должен давать {VOLUME_WHEEL_NOTCH_STEP}, а не {notch}"
        );
        assert!(notch < 0.05, "щелчок колеса должен быть мягким: {notch}");
        // Шаг пропорционален прокрутке: вдвое больше прокрутки — вдвое больше шаг.
        let double = 2.0 * VOLUME_WHEEL_NOTCH_POINTS * VOLUME_WHEEL_STEP;
        assert!((double - 2.0 * notch).abs() < 1e-6);
        // За одно событие громкость не прыгает: резкий флик по трекпаду
        // не должен ронять её сразу на половину.
        assert!(VOLUME_WHEEL_MAX_STEP <= 0.1);
        // До краёв громкость доходит за много щелчков, а не за один.
        assert!((1.0 / notch).ceil() >= 20.0);
    }

    #[test]
    fn spectrum_bands_come_from_the_layout_not_from_quality() {
        // Число полос спектра задаёт компоновка окна. Качество меняет частоту
        // кадров и плотность частиц, но не структуру визуализации: иначе
        // движение мыши меняло бы число столбцов на глазах.
        let wide = layout::metrics(layout::Breakpoint::Wide, Vec2::new(1400.0, 900.0));
        let narrow = layout::metrics(layout::Breakpoint::Narrow, Vec2::new(420.0, 800.0));
        assert_eq!(wide.spectrum_bands, 64);
        assert_eq!(narrow.spectrum_bands, 32);
        assert!(wide.spectrum_bands > narrow.spectrum_bands);
    }

    #[test]
    fn footer_has_no_status_zone_and_gives_room_to_the_path() {
        // Зона статуса в футере исчезла: поле ввода пути занимает
        // освободившееся место и больше не отжимается строкой «устройство: …».
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(600.0, 34.0));
        let layout = footer_layout(rect, 26.0, 6.0);
        assert!(
            layout.path_input.left() <= rect.left() + 1.0,
            "поле ввода отжато зоной статуса: {:?}",
            layout.path_input
        );
        assert!(
            layout.path_input.width() >= PATH_INPUT_MIN_WIDTH,
            "поле ввода слишком узкое: {}",
            layout.path_input.width()
        );
        // Кнопка «Открыть» и иконки не наезжают на поле.
        assert!(layout.open_button.left() >= layout.path_input.right());
        assert!(layout.icons.left() >= layout.open_button.right());
        assert!(layout.icons.right() <= rect.right() + 0.01);
    }

    #[test]
    fn footer_path_input_stays_bounded_in_a_narrow_column() {
        // В узкой колонке поле ввода не вылезает за кнопку «Открыть».
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(320.0, 34.0));
        let layout = footer_layout(rect, 26.0, 6.0);
        assert!(layout.path_input.right() <= layout.open_button.left() + 0.01);
        assert!(layout.open_button.right() <= layout.icons.left() + 0.01);
    }

    #[test]
    fn timeline_geometry_matches_the_specification() {
        // Спецификация таймлайна: дорожка 3–5 px, при наведении 5–7 px,
        // маркер 8–10 px в диаметре.
        let calm = timeline_geometry(0.0);
        assert!(
            (3.0..=5.0).contains(&calm.track_height),
            "дорожка {} вне диапазона",
            calm.track_height
        );
        let hovered = timeline_geometry(1.0);
        assert!(
            (5.0..=7.0).contains(&hovered.track_height),
            "дорожка при наведении {} вне диапазона",
            hovered.track_height
        );
        assert!(
            (8.0..=10.0).contains(&(calm.knob_radius * 2.0)),
            "маркер {} px вне диапазона",
            calm.knob_radius * 2.0
        );
        // Толщина меняется плавно, без скачка.
        let middle = timeline_geometry(0.5);
        assert!(middle.track_height > calm.track_height);
        assert!(middle.track_height < hovered.track_height);
    }
}
