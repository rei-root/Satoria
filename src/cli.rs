//! Разбор аргументов командной строки.
//!
//! Кроме обычного запуска окна есть режимы без графики — они нужны, чтобы
//! проверять метаданные, обложки и палитру без дисплея (AC2, AC5, AC8).

use std::path::PathBuf;

/// Команда, запрошенная пользователем.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Обычный запуск окна; `file` — трек, открытый сразу.
    Run {
        /// Трек, который нужно открыть при старте.
        file: Option<PathBuf>,
    },
    /// Показать версию и выйти.
    Version,
    /// Показать справку и выйти.
    Help,
    /// Вывести метаданные трека в JSON.
    Info {
        /// Путь к аудиофайлу.
        path: PathBuf,
    },
    /// Вывести палитру и контрасты по обложке в JSON.
    Palette {
        /// Путь к изображению обложки.
        path: PathBuf,
    },
    /// Сканировать папки и вывести индекс библиотеки в JSON.
    Scan {
        /// Папки с музыкой.
        paths: Vec<PathBuf>,
    },
    /// Проиграть файл без окна и сообщить, как шло воспроизведение.
    Play {
        /// Путь к аудиофайлу.
        path: PathBuf,
        /// Сколько секунд играть.
        seconds: u32,
    },
    /// Обратиться к серверу Subsonic и напечатать ответ в JSON.
    Subsonic {
        /// Адрес сервера.
        url: String,
        /// Логин.
        user: String,
        /// Пароль.
        password: String,
        /// Что сделать: library, search, playlists, star, queue, cover, stream.
        action: String,
        /// Поисковый запрос.
        query: Option<String>,
        /// Имя плейлиста.
        name: Option<String>,
        /// Треки плейлиста через запятую.
        add: Option<String>,
        /// Идентификатор трека или альбома.
        id: Option<String>,
        /// Треки очереди через запятую.
        set: Option<String>,
    },
    /// Подключить сервер: адрес и логин — в настройки, пароль — в связку ключей.
    Connect {
        /// Адрес сервера.
        url: String,
        /// Логин.
        user: String,
        /// Пароль.
        password: String,
    },
}

/// Текст справки.
pub const HELP: &str = "\
Satoria — музыкальный плеер в аниме-футуристичной HUD-эстетике.

Использование:
    satoria [ТРЕК]                 открыть окно, при желании сразу с треком
    satoria --info <ФАЙЛ>         метаданные трека в JSON
    satoria --palette <ОБЛОЖКА>   акцент и контрасты по обложке в JSON
    satoria --scan <ПАПКА>...     индекс библиотеки по папкам в JSON
    satoria --play <ФАЙЛ>        проиграть файл без окна и отчитаться в JSON
    satoria --seconds <N>        сколько секунд играть в режиме --play (по умолчанию 3)
    satoria --subsonic <АДРЕС> --user <ЛОГИН> --password <ПАРОЛЬ> --action <ЧТО>
                                 обратиться к серверу Subsonic и отчитаться в JSON
    satoria --query <ТЕКСТ>      поисковый запрос для --action search
    satoria --name <ИМЯ>         имя плейлиста для --action playlists, playlist-rename
    satoria --add <ID,ID>        треки плейлиста через запятую
    satoria --id <ID>            трек или альбом для --action star, cover, stream
    satoria --set <ID,ID>        очередь сервера через запятую
    satoria --connect <АДРЕС> --user <ЛОГИН> --password <ПАРОЛЬ>
                                 подключить сервер: пароль уходит в связку ключей
    satoria --version             версия
    satoria --help                эта справка
    ";

/// Разобрать аргументы командной строки.
pub fn parse(args: &[String]) -> Result<Command, String> {
    let mut iter = args.iter();
    let mut file: Option<PathBuf> = None;
    let mut play: Option<(PathBuf, u32)> = None;
    let mut seconds: Option<u32> = None;
    let mut subsonic: Option<SubsonicArgs> = None;
    let mut connect: Option<ConnectArgs> = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--version" | "-V" => return Ok(Command::Version),
            "--help" | "-h" => return Ok(Command::Help),
            "--info" => {
                let value = iter.next().ok_or("--info требует путь к файлу")?;
                return Ok(Command::Info {
                    path: PathBuf::from(value),
                });
            }
            "--palette" => {
                let value = iter.next().ok_or("--palette требует путь к обложке")?;
                return Ok(Command::Palette {
                    path: PathBuf::from(value),
                });
            }
            "--scan" => {
                // Все следующие аргументы — папки, до первого флага.
                let mut paths = Vec::new();
                for value in iter.by_ref() {
                    if value.starts_with('-') {
                        return Err(format!("неизвестный аргумент: {value}"));
                    }
                    paths.push(PathBuf::from(value));
                }
                if paths.is_empty() {
                    return Err("--scan требует путь к папке".to_string());
                }
                return Ok(Command::Scan { paths });
            }
            "--play" => {
                let value = iter.next().ok_or("--play требует путь к файлу")?;
                play = Some((PathBuf::from(value), 3));
            }
            "--seconds" => {
                let value = iter.next().ok_or("--seconds требует число")?;
                let parsed = value
                    .parse::<u32>()
                    .map_err(|_| format!("--seconds: не число: {value}"))?;
                if parsed == 0 {
                    return Err("--seconds: должно быть больше нуля".to_string());
                }
                seconds = Some(parsed);
            }
            "--subsonic" => {
                let value = iter.next().ok_or("--subsonic требует адрес сервера")?;
                subsonic = Some(SubsonicArgs {
                    url: value.clone(),
                    ..SubsonicArgs::default()
                });
            }
            "--user" => {
                let value = iter.next().ok_or("--user требует логин")?;
                if let Some(args) = connect.take() {
                    connect = Some(ConnectArgs {
                        user: value.clone(),
                        ..args
                    });
                } else {
                    subsonic = Some(SubsonicArgs {
                        user: value.clone(),
                        ..subsonic.take().unwrap_or_default()
                    });
                }
            }
            "--password" => {
                let value = iter.next().ok_or("--password требует пароль")?;
                if let Some(args) = connect.take() {
                    connect = Some(ConnectArgs {
                        password: value.clone(),
                        ..args
                    });
                } else {
                    subsonic = Some(SubsonicArgs {
                        password: value.clone(),
                        ..subsonic.take().unwrap_or_default()
                    });
                }
            }
            "--action" => {
                let value = iter.next().ok_or("--action требует действие")?;
                subsonic = Some(SubsonicArgs {
                    action: value.clone(),
                    ..subsonic.take().unwrap_or_default()
                });
            }
            "--query" => {
                let value = iter.next().ok_or("--query требует текст")?;
                subsonic = Some(SubsonicArgs {
                    query: Some(value.clone()),
                    ..subsonic.take().unwrap_or_default()
                });
            }
            "--name" => {
                let value = iter.next().ok_or("--name требует имя")?;
                subsonic = Some(SubsonicArgs {
                    name: Some(value.clone()),
                    ..subsonic.take().unwrap_or_default()
                });
            }
            "--add" => {
                let value = iter.next().ok_or("--add требует список треков")?;
                subsonic = Some(SubsonicArgs {
                    add: Some(value.clone()),
                    ..subsonic.take().unwrap_or_default()
                });
            }
            "--id" => {
                let value = iter.next().ok_or("--id требует идентификатор")?;
                subsonic = Some(SubsonicArgs {
                    id: Some(value.clone()),
                    ..subsonic.take().unwrap_or_default()
                });
            }
            "--set" => {
                let value = iter.next().ok_or("--set требует список треков")?;
                subsonic = Some(SubsonicArgs {
                    set: Some(value.clone()),
                    ..subsonic.take().unwrap_or_default()
                });
            }
            "--connect" => {
                let value = iter.next().ok_or("--connect требует адрес сервера")?;
                connect = Some(ConnectArgs {
                    url: value.clone(),
                    ..connect.take().unwrap_or_default()
                });
            }
            other if other.starts_with('-') => {
                return Err(format!("неизвестный аргумент: {other}"));
            }
            other => {
                if file.is_some() {
                    return Err("трек задан дважды".to_string());
                }
                file = Some(PathBuf::from(other));
            }
        }
    }
    if let Some((path, default)) = play {
        return Ok(Command::Play {
            path,
            seconds: seconds.unwrap_or(default),
        });
    }
    if let Some(args) = connect {
        if args.url.is_empty() {
            return Err("--connect требует адрес сервера".to_string());
        }
        if args.user.is_empty() {
            return Err("--connect требует логин: --user".to_string());
        }
        if args.password.is_empty() {
            return Err("--connect требует пароль: --password".to_string());
        }
        return Ok(Command::Connect {
            url: args.url,
            user: args.user,
            password: args.password,
        });
    }
    if let Some(args) = subsonic {
        if args.url.is_empty() {
            return Err("--subsonic требует адрес сервера".to_string());
        }
        if args.user.is_empty() {
            return Err("--subsonic требует логин: --user".to_string());
        }
        if args.password.is_empty() {
            return Err("--subsonic требует пароль: --password".to_string());
        }
        if args.action.is_empty() {
            return Err("--subsonic требует действие: --action".to_string());
        }
        return Ok(Command::Subsonic {
            url: args.url,
            user: args.user,
            password: args.password,
            action: args.action,
            query: args.query,
            name: args.name,
            add: args.add,
            id: args.id,
            set: args.set,
        });
    }
    Ok(Command::Run { file })
}

/// Аргументы режима `--subsonic`, собираемые по мере разбора командной строки.
#[derive(Default)]
struct SubsonicArgs {
    url: String,
    user: String,
    password: String,
    action: String,
    query: Option<String>,
    name: Option<String>,
    add: Option<String>,
    id: Option<String>,
    set: Option<String>,
}

/// Аргументы режима `--connect`, собираемые по мере разбора командной строки.
#[derive(Default)]
struct ConnectArgs {
    url: String,
    user: String,
    password: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn empty_args_mean_plain_run() {
        assert_eq!(parse(&args(&[])).unwrap(), Command::Run { file: None });
    }

    #[test]
    fn positional_argument_is_a_track() {
        assert_eq!(
            parse(&args(&["/tmp/tone.wav"])).unwrap(),
            Command::Run {
                file: Some(PathBuf::from("/tmp/tone.wav"))
            }
        );
    }

    #[test]
    fn info_and_palette_take_paths() {
        assert_eq!(
            parse(&args(&["--info", "/tmp/a.mp3"])).unwrap(),
            Command::Info {
                path: PathBuf::from("/tmp/a.mp3")
            }
        );
        assert_eq!(
            parse(&args(&["--palette", "/tmp/a.png"])).unwrap(),
            Command::Palette {
                path: PathBuf::from("/tmp/a.png")
            }
        );
        assert_eq!(
            parse(&args(&["--scan", "/tmp/music"])).unwrap(),
            Command::Scan {
                paths: vec![PathBuf::from("/tmp/music")]
            }
        );
    }

    #[test]
    fn scan_takes_several_folders() {
        assert_eq!(
            parse(&args(&["--scan", "/tmp/a", "/tmp/b"])).unwrap(),
            Command::Scan {
                paths: vec![PathBuf::from("/tmp/a"), PathBuf::from("/tmp/b")]
            }
        );
        assert!(parse(&args(&["--scan"])).is_err());
        assert!(parse(&args(&["--scan", "/tmp/a", "--nope"])).is_err());
    }

    #[test]
    fn version_and_help_are_recognized() {
        assert_eq!(parse(&args(&["--version"])).unwrap(), Command::Version);
        assert_eq!(parse(&args(&["-V"])).unwrap(), Command::Version);
        assert_eq!(parse(&args(&["--help"])).unwrap(), Command::Help);
        assert_eq!(parse(&args(&["-h"])).unwrap(), Command::Help);
    }

    #[test]
    fn unknown_argument_is_an_error() {
        assert!(parse(&args(&["--nope"])).is_err());
        assert!(parse(&args(&["--info"])).is_err());
    }

    #[test]
    fn two_tracks_are_an_error() {
        assert!(parse(&args(&["a.mp3", "b.mp3"])).is_err());
    }

    #[test]
    fn play_takes_a_file_and_optional_seconds() {
        assert_eq!(
            parse(&args(&["--play", "/tmp/tone.wav"])).unwrap(),
            Command::Play {
                path: PathBuf::from("/tmp/tone.wav"),
                seconds: 3,
            }
        );
        assert_eq!(
            parse(&args(&["--play", "/tmp/tone.wav", "--seconds", "5"])).unwrap(),
            Command::Play {
                path: PathBuf::from("/tmp/tone.wav"),
                seconds: 5,
            }
        );
    }

    #[test]
    fn play_seconds_must_be_a_positive_number() {
        assert!(parse(&args(&["--play", "/tmp/tone.wav", "--seconds", "0"])).is_err());
        assert!(parse(&args(&["--play", "/tmp/tone.wav", "--seconds", "x"])).is_err());
    }
}
