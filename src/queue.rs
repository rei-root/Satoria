//! Очередь воспроизведения: порядок, перемешивание, повтор.
//!
//! Требования задачи 003: R7 (очередь), R8 (перемешивание и повтор).

/// Режим повтора.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RepeatMode {
    /// Повтора нет: после последнего трека очередь заканчивается.
    #[default]
    Off,
    /// Повторяется один трек.
    One,
    /// Повторяется вся очередь.
    All,
}

impl RepeatMode {
    /// Следующий режим в цикле: выкл → один → всё → выкл.
    pub fn next(self) -> Self {
        match self {
            RepeatMode::Off => RepeatMode::One,
            RepeatMode::One => RepeatMode::All,
            RepeatMode::All => RepeatMode::Off,
        }
    }

    /// Подпись режима.
    pub fn label(self) -> &'static str {
        match self {
            RepeatMode::Off => "повтор выключен",
            RepeatMode::One => "повтор одного трека",
            RepeatMode::All => "повтор альбома",
        }
    }
}

/// Очередь воспроизведения.
#[derive(Clone, Debug, Default)]
pub struct Queue {
    items: Vec<String>,
    original: Vec<String>,
    position: usize,
    shuffle: bool,
    repeat: RepeatMode,
    seed: u64,
}

impl Queue {
    /// Новая пустая очередь.
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            original: Vec::new(),
            position: 0,
            shuffle: false,
            repeat: RepeatMode::Off,
            seed: 0x5A70_1234_5678_9ABC,
        }
    }

    /// Заменить содержимое очереди.
    pub fn set_tracks(&mut self, tracks: Vec<String>) {
        self.original = tracks;
        self.position = 0;
        self.apply_shuffle();
    }

    /// Добавить трек в конец очереди.
    pub fn push(&mut self, key: String) {
        self.original.push(key.clone());
        if !self.shuffle {
            self.items.push(key);
        }
    }

    /// Вставить трек сразу после текущего.
    pub fn insert_next(&mut self, key: String) {
        self.original.push(key.clone());
        if self.shuffle {
            self.items.insert(self.position + 1, key);
        } else {
            self.items.insert(self.position + 1, key);
        }
    }

    /// Убрать трек из очереди.
    pub fn remove_at(&mut self, index: usize) -> bool {
        if index >= self.items.len() {
            return false;
        }
        let key = self.items.remove(index);
        self.original.retain(|item| item != &key);
        if self.position > index {
            self.position -= 1;
        }
        if self.position >= self.items.len() && !self.items.is_empty() {
            self.position = self.items.len() - 1;
        }
        true
    }

    /// Переместить трек выше по списку.
    pub fn move_up(&mut self, index: usize) -> bool {
        if index == 0 || index >= self.items.len() {
            return false;
        }
        self.items.swap(index, index - 1);
        if self.position == index {
            self.position -= 1;
        } else if self.position == index - 1 {
            self.position += 1;
        }
        true
    }

    /// Переместить трек ниже по списку.
    pub fn move_down(&mut self, index: usize) -> bool {
        if index + 1 >= self.items.len() || index >= self.items.len() {
            return false;
        }
        self.items.swap(index, index + 1);
        if self.position == index {
            self.position += 1;
        } else if self.position == index + 1 {
            self.position -= 1;
        }
        true
    }

    /// Убрать треки из очереди.
    ///
    /// Позиция сдвигается на число убранных перед ней треков. Если убран
    /// текущий трек, позиция встаёт на трек перед ним: кнопка «вперёд» и
    /// автопереход ведут к треку, который шёл следом.
    pub fn retain_tracks(&mut self, keys: &[String]) {
        let removed = |key: &String| keys.contains(key);
        let position = self.position.min(self.items.len());
        let before = self.items[..position]
            .iter()
            .filter(|key| removed(key))
            .count();
        let current_removed = self.items.get(position).map(removed).unwrap_or(false);
        self.items.retain(|key| !removed(key));
        self.original.retain(|key| !removed(key));
        let shift = before + usize::from(current_removed);
        self.position = position
            .saturating_sub(shift)
            .min(self.items.len().saturating_sub(1));
    }

    /// Очистить очередь.
    pub fn clear(&mut self) {
        self.items.clear();
        self.original.clear();
        self.position = 0;
    }

    /// Текущий трек.
    pub fn current(&self) -> Option<&String> {
        self.items.get(self.position)
    }

    /// Ключ текущего трека.
    pub fn current_key(&self) -> Option<String> {
        self.current().cloned()
    }

    /// Следующий трек по нажатию кнопки «вперёд».
    ///
    /// Повтор одного трека на кнопку не влияет: кнопка всегда ведёт дальше
    /// (владелец: «запустить следующий трек я могу»). Повтор всей очереди
    /// влияет: с последнего трека она возвращает к первому.
    ///
    /// `None` означает: в очереди больше нет треков, а повтор выключен.
    pub fn advance(&mut self) -> Option<String> {
        if self.items.is_empty() {
            return None;
        }
        if self.position + 1 < self.items.len() {
            self.position += 1;
            return self.current_key();
        }
        if self.repeat == RepeatMode::All {
            self.position = 0;
            return self.current_key();
        }
        None
    }

    /// Следующий трек после конца текущего: повтор учитывается.
    ///
    /// Один трек — играет он же, вся очередь (альбом) — с начала. Повтор
    /// выключен — переходить некуда, и тогда решает приложение (следующий
    /// альбом).
    pub fn advance_repeating(&mut self) -> Option<String> {
        if self.items.is_empty() {
            return None;
        }
        if self.repeat == RepeatMode::One {
            return self.current_key();
        }
        self.advance()
    }

    /// Предыдущий трек.
    pub fn retreat(&mut self) -> Option<String> {
        if self.items.is_empty() {
            return None;
        }
        if self.position > 0 {
            self.position -= 1;
            return self.current_key();
        }
        if self.repeat == RepeatMode::All {
            self.position = self.items.len() - 1;
            return self.current_key();
        }
        None
    }

    /// Переключить перемешивание.
    pub fn set_shuffle(&mut self, shuffle: bool) {
        if self.shuffle == shuffle {
            return;
        }
        let current = self.current_key();
        self.shuffle = shuffle;
        self.apply_shuffle();
        if let Some(current) = current {
            if let Some(index) = self.items.iter().position(|item| *item == current) {
                self.position = index;
            }
        }
    }

    /// Включено ли перемешивание.
    pub fn is_shuffle(&self) -> bool {
        self.shuffle
    }

    /// Задать режим повтора.
    pub fn set_repeat(&mut self, repeat: RepeatMode) {
        self.repeat = repeat;
    }

    /// Текущий режим повтора.
    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    /// Следующий режим повтора в цикле.
    pub fn cycle_repeat(&mut self) -> RepeatMode {
        self.repeat = self.repeat.next();
        self.repeat
    }

    /// Состав очереди.
    pub fn items(&self) -> &[String] {
        &self.items
    }

    /// Исходный порядок (без перемешивания).
    pub fn original(&self) -> &[String] {
        &self.original
    }

    /// Позиция текущего трека.
    pub fn position(&self) -> usize {
        self.position
    }

    /// Поставить текущим трек по индексу в очереди.
    pub fn set_position(&mut self, index: usize) -> bool {
        if index >= self.items.len() {
            return false;
        }
        self.position = index;
        true
    }

    /// Число треков в очереди.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Пуста ли очередь.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Перестроить порядок при включении и выключении перемешивания.
    fn apply_shuffle(&mut self) {
        if self.shuffle {
            self.items = self.original.clone();
            // Перемешивание Фишера–Йетса на детерминированном генераторе:
            // одинаковая библиотека даёт одинаковый порядок.
            let mut state = self.seed | 1;
            for index in (1..self.items.len()).rev() {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let pick = (state % (index as u64 + 1)) as usize;
                self.items.swap(index, pick);
            }
        } else {
            self.items = self.original.clone();
            self.position = self.position.min(self.items.len().saturating_sub(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue_of(count: usize) -> Queue {
        let tracks: Vec<String> = (0..count).map(|index| format!("/music/{index}.mp3")).collect();
        let mut queue = Queue::new();
        queue.set_tracks(tracks);
        queue
    }

    #[test]
    fn queue_plays_in_order() {
        let mut queue = queue_of(3);
        assert_eq!(queue.current_key(), Some("/music/0.mp3".to_string()));
        assert_eq!(queue.advance(), Some("/music/1.mp3".to_string()));
        assert_eq!(queue.advance(), Some("/music/2.mp3".to_string()));
        assert_eq!(queue.advance(), None);
    }

    #[test]
    fn repeat_all_wraps_around() {
        let mut queue = queue_of(2);
        queue.set_repeat(RepeatMode::All);
        assert_eq!(queue.advance(), Some("/music/1.mp3".to_string()));
        assert_eq!(queue.advance(), Some("/music/0.mp3".to_string()));
        assert_eq!(queue.advance(), Some("/music/1.mp3".to_string()));
    }

    #[test]
    fn repeat_one_stays_on_track() {
        // Повтор одного трека касается конца трека: после него играет тот же
        // трек (владелец: «повтор трека не работает»). Кнопка «вперёд» при
        // этом ведёт к следующему треку — повтор её не касается.
        let mut queue = queue_of(3);
        queue.set_repeat(RepeatMode::One);
        assert_eq!(queue.advance_repeating(), Some("/music/0.mp3".to_string()));
        assert_eq!(queue.advance(), Some("/music/1.mp3".to_string()));
    }

    #[test]
    fn repeat_cycles_through_modes() {
        let mut queue = Queue::new();
        assert_eq!(queue.cycle_repeat(), RepeatMode::One);
        assert_eq!(queue.cycle_repeat(), RepeatMode::All);
        assert_eq!(queue.cycle_repeat(), RepeatMode::Off);
    }

    #[test]
    fn previous_goes_back_and_wraps_with_repeat() {
        let mut queue = queue_of(3);
        queue.advance();
        assert_eq!(queue.retreat(), Some("/music/0.mp3".to_string()));
        queue.set_repeat(RepeatMode::All);
        assert_eq!(queue.retreat(), Some("/music/2.mp3".to_string()));
    }

    #[test]
    fn repeat_one_repeats_the_same_track() {
        // Повтор одного трека: после конца трека играет он же (владелец:
        // «повтор трека не работает»).
        let mut queue = queue_of(2);
        queue.set_repeat(RepeatMode::One);
        assert_eq!(queue.advance_repeating(), Some("/music/0.mp3".to_string()));
        assert_eq!(queue.advance_repeating(), Some("/music/0.mp3".to_string()));
        // Ручная кнопка «вперёд» при «повторе одного» всё равно ведёт дальше.
        assert_eq!(queue.advance(), Some("/music/1.mp3".to_string()));
    }

    #[test]
    fn repeat_all_starts_the_queue_over() {
        // Повтор альбома: с последнего трека — снова первый.
        let mut queue = queue_of(2);
        queue.set_repeat(RepeatMode::All);
        assert_eq!(queue.advance(), Some("/music/1.mp3".to_string()));
        assert_eq!(queue.advance_repeating(), Some("/music/0.mp3".to_string()));
    }

    #[test]
    fn without_repeat_the_queue_ends() {
        // Без повтора после последнего трека переходить некуда: следующий
        // альбом решает приложение.
        let mut queue = queue_of(2);
        queue.advance();
        assert_eq!(queue.advance_repeating(), None);
    }

    #[test]
    fn repeat_album_is_named_by_what_it_repeats() {
        // Подпись режима говорит, что именно повторяется (владелец: «он
        // должен повторять альбом, но по названию это не понятно»).
        assert_eq!(RepeatMode::All.label(), "повтор альбома");
        assert_eq!(RepeatMode::One.label(), "повтор одного трека");
    }

    #[test]
    fn tracks_are_inserted_after_current() {
        let mut queue = queue_of(2);
        queue.insert_next("/music/new.mp3".to_string());
        assert_eq!(queue.items()[1], "/music/new.mp3");
        assert_eq!(queue.advance(), Some("/music/new.mp3".to_string()));
    }

    #[test]
    fn tracks_can_be_removed_and_moved() {
        let mut queue = queue_of(3);
        assert!(queue.move_up(2));
        assert_eq!(queue.items()[1], "/music/2.mp3");
        assert!(queue.move_down(1));
        assert_eq!(queue.items()[1], "/music/1.mp3");
        assert!(queue.remove_at(0));
        assert_eq!(queue.len(), 2);
        assert!(!queue.remove_at(9));
    }

    #[test]
    fn shuffle_keeps_all_tracks_and_is_deterministic() {
        let mut queue = queue_of(8);
        queue.set_shuffle(true);
        assert_eq!(queue.len(), 8);
        let shuffled: Vec<String> = queue.items().to_vec();
        let mut same = Queue::new();
        same.set_tracks((0..8).map(|index| format!("/music/{index}.mp3")).collect());
        same.set_shuffle(true);
        assert_eq!(same.items(), shuffled.as_slice());
    }

    #[test]
    fn clearing_empties_the_queue() {
        let mut queue = queue_of(3);
        queue.clear();
        assert!(queue.is_empty());
        assert_eq!(queue.advance(), None);
    }
}
