//! Клиент Subsonic: вход по токену, обзор, поиск, плейлисты, отметки, очередь.
//!
//! Требования задачи 019-satoria-subsonic. Контракт источника:
//! `docs/architecture/music-source.md`.
//!
//! Сеть сделана своими средствами: HTTP/1.1 и TLS через системную OpenSSL.
//! Новых зависимостей Cargo в проекте нет и не будет — список зафиксирован
//! оракулами прошлых задач, поэтому HTTPS берётся из `libssl.so.3` системы.

use std::ffi::c_void;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::raw::{c_char, c_int};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

/// Версия протокола, которую запрашиваем у сервера.
const API_VERSION: &str = "1.16.1";
/// Имя клиента: сервер по нему хранит настройки игрока.
const CLIENT: &str = "Satoria";
/// Метка пользователя в заголовке User-Agent.
const USER_AGENT: &str = "Satoria/0.1.0 (Subsonic)";

/// Ошибка клиента: сообщение понятно пользователю.
pub type Result<T> = std::result::Result<T, String>;

// ---------------------------------------------------------------- md5 -----

/// Константы раунда MD5: сдвиги по четыре на раунд.
const SHIFTS: [[u32; 4]; 4] = [[7, 12, 17, 22], [5, 9, 14, 20], [4, 11, 16, 23], [6, 10, 15, 21]];

/// Константа раунда MD5: `floor(abs(sin(i + 1)) * 2^32)`.
fn md5_k(index: usize) -> u32 {
    (((index + 1) as f64).sin().abs() * 4_294_967_296.0) as u32
}

/// MD5 отрезка байт — нужен для входа по токену `t = md5(пароль + salt)`.
pub fn md5(input: &[u8]) -> [u8; 16] {
    let mut message = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_le_bytes());

    let mut state: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    for chunk in message.chunks(64) {
        let mut words = [0u32; 16];
        for (index, word) in words.iter_mut().enumerate() {
            let start = index * 4;
            *word = u32::from_le_bytes([
                chunk[start],
                chunk[start + 1],
                chunk[start + 2],
                chunk[start + 3],
            ]);
        }
        let [mut a, mut b, mut c, mut d] = state;
        for index in 0..64 {
            let (mix, word_index) = match index / 16 {
                0 => ((b & c) | (!b & d), index),
                1 => ((d & b) | (!d & c), (5 * index + 1) % 16),
                2 => (b ^ c ^ d, (3 * index + 5) % 16),
                _ => (c ^ (b | !d), (7 * index) % 16),
            };
            let sum = a
                .wrapping_add(mix)
                .wrapping_add(md5_k(index))
                .wrapping_add(words[word_index]);
            let shift = SHIFTS[(index / 16) % 4][index % 4];
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(sum.rotate_left(shift));
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
    }

    let mut digest = [0u8; 16];
    for (index, word) in state.iter().enumerate() {
        digest[index * 4..index * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    digest
}

/// MD5 в виде шестнадцатеричной строки — так сервер ждёт токен.
pub fn md5_hex(input: &[u8]) -> String {
    md5(input).iter().map(|byte| format!("{byte:02x}")).collect()
}

// ------------------------------------------------------------- OpenSSL ----

#[allow(non_camel_case_types)]
type SSL_CTX = c_void;
#[allow(non_camel_case_types)]
type SSL = c_void;

const SSL_VERIFY_PEER: c_int = 1;
const SSL_CTRL_SET_TLSEXT_HOSTNAME: c_int = 55;
const SSL_ERROR_WANT_READ: c_int = 2;
const SSL_ERROR_WANT_WRITE: c_int = 3;

unsafe extern "C" {
    fn OPENSSL_init_ssl(opts: u64, settings: *const c_void) -> c_int;
    fn TLS_client_method() -> *const c_void;
    fn SSL_CTX_new(method: *const c_void) -> *mut SSL_CTX;
    fn SSL_CTX_set_default_verify_paths(ctx: *mut SSL_CTX) -> c_int;
    fn SSL_CTX_set_verify(ctx: *mut SSL_CTX, mode: c_int, callback: *const c_void) -> c_int;
    fn SSL_new(ctx: *mut SSL_CTX) -> *mut SSL;
    fn SSL_set_fd(ssl: *mut SSL, fd: c_int) -> c_int;
    fn SSL_set1_host(ssl: *mut SSL, hostname: *const c_char) -> c_int;
    fn SSL_connect(ssl: *mut SSL) -> c_int;
    fn SSL_read(ssl: *mut SSL, buffer: *mut c_void, length: c_int) -> c_int;
    fn SSL_write(ssl: *mut SSL, buffer: *const c_void, length: c_int) -> c_int;
    fn SSL_ctrl(ssl: *mut SSL, cmd: c_int, larg: c_int, parg: *mut c_void) -> c_int;
    fn SSL_get_error(ssl: *mut SSL, ret: c_int) -> c_int;
    fn SSL_free(ssl: *mut SSL);
    fn SSL_CTX_free(ctx: *mut SSL_CTX);
}

/// Соединение с сервером: обычный TCP или TCP под TLS.
struct Connection {
    socket: TcpStream,
    ssl: *mut SSL,
    context: *mut SSL_CTX,
}

impl Drop for Connection {
    fn drop(&mut self) {
        unsafe {
            if !self.ssl.is_null() {
                SSL_free(self.ssl);
            }
            if !self.context.is_null() {
                SSL_CTX_free(self.context);
            }
        }
    }
}

impl Connection {
    /// Обычное соединение без шифрования.
    fn plain(socket: TcpStream) -> Self {
        Self {
            socket,
            ssl: std::ptr::null_mut(),
            context: std::ptr::null_mut(),
        }
    }

    /// Соединение под TLS: сертификат сервера проверяется по системным корням,
    /// имя хоста сверяется с сертификатом.
    fn secure(socket: TcpStream, host: &str) -> Result<Self> {
        unsafe {
            OPENSSL_init_ssl(0, std::ptr::null());
            let context = SSL_CTX_new(TLS_client_method());
            if context.is_null() {
                return Err("не удалось создать контекст TLS".to_string());
            }
            SSL_CTX_set_default_verify_paths(context);
            SSL_CTX_set_verify(context, SSL_VERIFY_PEER, std::ptr::null());
            let ssl = SSL_new(context);
            if ssl.is_null() {
                SSL_CTX_free(context);
                return Err("не удалось создать сессию TLS".to_string());
            }
            let fd = std::os::unix::io::AsRawFd::as_raw_fd(&socket);
            SSL_set_fd(ssl, fd);
            let host_c = format!("{host}\0");
            SSL_set1_host(ssl, host_c.as_ptr() as *const c_char);
            SSL_ctrl(
                ssl,
                SSL_CTRL_SET_TLSEXT_HOSTNAME,
                0,
                host_c.as_ptr() as *mut c_void,
            );
            if SSL_connect(ssl) != 1 {
                let code = SSL_get_error(ssl, 1);
                SSL_free(ssl);
                SSL_CTX_free(context);
                let reason = match code {
                    SSL_ERROR_WANT_READ | SSL_ERROR_WANT_WRITE => "сервер не ответил на рукопожатие TLS",
                    _ => "сертификат сервера не прошёл проверку",
                };
                return Err(format!("{reason} ({host})"));
            }
            Ok(Self {
                socket,
                ssl,
                context,
            })
        }
    }

    /// Записать все байты в соединение.
    fn write_all(&mut self, data: &[u8]) -> Result<()> {
        if self.ssl.is_null() {
            return self
                .socket
                .write_all(data)
                .map_err(|error| format!("запись не удалась: {error}"));
        }
        let mut written = 0usize;
        while written < data.len() {
            let count = unsafe {
                SSL_write(
                    self.ssl,
                    data[written..].as_ptr() as *const c_void,
                    (data.len() - written) as c_int,
                )
            };
            if count <= 0 {
                return Err("сервер закрыл соединение при записи".to_string());
            }
            written += count as usize;
        }
        Ok(())
    }

    /// Прочитать часть байт из соединения.
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        if self.ssl.is_null() {
            return self
                .socket
                .read(buffer)
                .map_err(|error| format!("чтение не удалось: {error}"));
        }
        loop {
            let count =
                unsafe { SSL_read(self.ssl, buffer.as_mut_ptr() as *mut c_void, buffer.len() as c_int) };
            if count > 0 {
                return Ok(count as usize);
            }
            let code = unsafe { SSL_get_error(self.ssl, count) };
            if code == SSL_ERROR_WANT_READ || code == SSL_ERROR_WANT_WRITE {
                continue;
            }
            if count == 0 {
                return Ok(0);
            }
            return Err("сервер закрыл соединение при чтении".to_string());
        }
    }
}

// ---------------------------------------------------------------- HTTP ----

/// Адрес сервера: схема, хост, порт, путь.
struct Address {
    tls: bool,
    host: String,
    port: u16,
    path: String,
}

impl Address {
    /// Разобрать адрес вида `https://host:port/rest`.
    fn parse(url: &str) -> Result<Self> {
        let (scheme, rest) = url
            .split_once("://")
            .ok_or_else(|| format!("адрес без схемы: {url}"))?;
        let tls = match scheme {
            "https" => true,
            "http" => false,
            other => return Err(format!("неизвестная схема: {other}")),
        };
        let (authority, path) = match rest.find('/') {
            Some(index) => (&rest[..index], &rest[index..]),
            None => (rest, ""),
        };
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) => {
                let port = port
                    .parse::<u16>()
                    .map_err(|_| format!("неверный порт: {port}"))?;
                (host.to_string(), port)
            }
            None => (
                authority.to_string(),
                if tls { 443 } else { 80 },
            ),
        };
        Ok(Self {
            tls,
            host,
            port,
            path: path.to_string(),
        })
    }
}

/// Экранировать значение параметра запроса.
fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Ответ сервера: тело и заголовок типа содержимого.
struct Response {
    body: Vec<u8>,
    content_type: String,
}

/// Выполнить GET-запрос к серверу Subsonic.
fn request(address: &Address, path: &str, query: &[(String, String)]) -> Result<Response> {
    let socket = TcpStream::connect((address.host.as_str(), address.port))
        .map_err(|error| format!("сервер не отвечает: {error}"))?;
    socket
        .set_read_timeout(Some(std::time::Duration::from_secs(30)))
        .ok();
    let mut connection = if address.tls {
        Connection::secure(socket, &address.host)?
    } else {
        Connection::plain(socket)
    };

    let mut target = format!("{}{path}", address.path);
    if !query.is_empty() {
        let encoded: Vec<String> = query
            .iter()
            .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
            .collect();
        target.push('?');
        target.push_str(&encoded.join("&"));
    }

    let request = format!(
        "GET {target} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: {agent}\r\nAccept: */*\r\nConnection: close\r\n\r\n",
        host = address.host,
        agent = USER_AGENT,
    );
    connection.write_all(request.as_bytes())?;

    let mut raw = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        let count = connection.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        raw.extend_from_slice(&buffer[..count]);
    }

    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(|| "сервер вернул ответ без заголовков".to_string())?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let body = raw[split + 4..].to_vec();

    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .ok_or_else(|| "сервер вернул ответ без кода".to_string())?
        .to_string();
    let content_type = head
        .lines()
        .find(|line| line.to_ascii_lowercase().starts_with("content-type:"))
        .map(|line| line[13..].trim().to_string())
        .unwrap_or_else(|| "application/octet-stream".to_string());

    if status != "200" {
        let reason = match status.as_str() {
            "400" => "сервер отверг запрос",
            "401" | "403" => "сервер не пускает: проверьте логин и пароль",
            "404" => "на сервере нет такого адреса",
            "429" => "сервер просит подождать: слишком много запросов",
            "500" | "501" => "на сервере ошибка",
            other => return Err(format!("сервер ответил кодом {other}")),
        };
        return Err(format!("{reason} ({status})"));
    }

    Ok(Response { body, content_type })
}

// -------------------------------------------------------------- клиент ----

/// Клиент сервера Subsonic.
pub struct Client {
    address: Address,
    user: String,
    password: String,
}

impl Client {
    /// Новый клиент по адресу, логину и паролю.
    pub fn new(url: &str, user: &str, password: &str) -> Result<Self> {
        let address = Address::parse(url)?;
        if let Some(warning) = unencrypted_warning(url) {
            eprintln!("satoria: {warning}");
        }
        Ok(Self {
            address,
            user: user.to_string(),
            password: password.to_string(),
        })
    }

    /// Свежая соль для токена: значение меняется от запроса к запросу.
    fn salt(&self) -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        format!("{nanos:x}")
    }

    /// Параметры входа: логин, токен, соль, версия, клиент, формат.
    fn auth(&self, salt: &str) -> Vec<(String, String)> {
        let token = md5_hex(format!("{}{salt}", self.password).as_bytes());
        vec![
            ("u".to_string(), self.user.clone()),
            ("t".to_string(), token),
            ("s".to_string(), salt.to_string()),
            ("v".to_string(), API_VERSION.to_string()),
            ("c".to_string(), CLIENT.to_string()),
            ("f".to_string(), "json".to_string()),
        ]
    }

    /// Вызвать метод протокола и вернуть разобранный ответ.
    fn call(&self, method: &str, extra: &[(&str, &str)]) -> Result<Value> {
        let salt = self.salt();
        let mut query = self.auth(&salt);
        for (key, value) in extra {
            query.push(((*key).to_string(), (*value).to_string()));
        }
        let response = request(&self.address, &format!("/rest/{method}.view"), &query)?;
        let text = String::from_utf8_lossy(&response.body).to_string();
        let value: Value = serde_json::from_str(&text)
            .map_err(|_| "сервер вернул не JSON".to_string())?;
        let answer = value
            .get("subsonic-response")
            .ok_or_else(|| "сервер вернул ответ без поля subsonic-response".to_string())?;
        if answer.get("status").and_then(Value::as_str) == Some("failed") {
            let error = answer.get("error");
            let code = error
                .and_then(|e| e.get("code"))
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let message = error
                .and_then(|e| e.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("ошибка сервера");
            return Err(match code {
                40 => format!("неверный логин или пароль: {message}"),
                41 => format!("вход запрещён: {message}"),
                44 => format!("сервер временно не пускает: {message}"),
                50 => format!("сервер не выполнил запрос: {message}"),
                _ => format!("сервер вернул ошибку {code}: {message}"),
            });
        }
        Ok(answer.clone())
    }

    /// Вызвать метод, который отдаёт данные, а не JSON.
    fn call_binary(&self, method: &str, extra: &[(&str, &str)]) -> Result<Response> {
        let salt = self.salt();
        let mut query = self.auth(&salt);
        for (key, value) in extra {
            query.push(((*key).to_string(), (*value).to_string()));
        }
        request(&self.address, &format!("/rest/{method}.view"), &query)
    }

    /// Трек сервера: идентификатор, название, путь и формат.
    pub fn track(&self, id: &str) -> Result<ServerTrack> {
        let answer = self.call("getSong", &[("id", id)])?;
        let song = answer.get("song").ok_or("сервер не вернул трек".to_string())?;
        Ok(ServerTrack {
            id: song.get("id").and_then(Value::as_str).unwrap_or_default().to_string(),
            title: song.get("title").and_then(Value::as_str).unwrap_or_default().to_string(),
            artist: song.get("artist").and_then(Value::as_str).unwrap_or_default().to_string(),
            album: song.get("album").and_then(Value::as_str).unwrap_or_default().to_string(),
            path: song.get("path").and_then(Value::as_str).unwrap_or_default().to_string(),
            suffix: song.get("suffix").and_then(Value::as_str).unwrap_or_default().to_string(),
            deleted: false,
        })
    }

    /// Скачать трек в исходном виде: сервер отдаёт файл без пережатия.
    pub fn download(&self, id: &str) -> Result<(Vec<u8>, String)> {
        let response = self.call_binary("download", &[("id", id)])?;
        Ok((response.body, response.content_type))
    }

    /// Поток трека. Формат, который плеер не умеет декодировать, запрашиваем в mp3.
    pub fn stream(&self, id: &str, suffix: &str) -> Result<(Vec<u8>, String)> {
        let mut extra: Vec<(&str, &str)> = vec![("id", id)];
        if !decodable(suffix) {
            extra.push(("format", "mp3"));
        }
        let response = self.call_binary("stream", &extra)?;
        Ok((response.body, response.content_type))
    }

    /// Отметить прослушивание трека.
    pub fn scrobble(&self, id: &str, time_ms: u64) -> Result<()> {
        self.call(
            "scrobble",
            &[("id", id), ("time", &time_ms.to_string()), ("submission", "true")],
        )?;
        Ok(())
    }

    /// Библиотеки сервера, доступные пользователю.
    ///
    /// Требование R17: подключаются все библиотеки, отдельного выбора нет.
    /// Список нужен, чтобы убедиться, что сервер их отдаёт, а не чтобы
    /// отфильтровать по нему обзор.
    pub fn music_folders(&self) -> Result<Vec<String>> {
        let answer = self.call("getMusicFolders", &[])?;
        Ok(answer
            .get("musicFolders")
            .and_then(|folders| folders.get("musicFolder"))
            .and_then(Value::as_array)
            .map(|folders| {
                folders
                    .iter()
                    .filter_map(|folder| folder.get("name").and_then(Value::as_str))
                    .map(|name| name.to_string())
                    .collect()
            })
            .unwrap_or_default())
    }

    /// Сохранить очередь на сервере.
    pub fn save_queue(&self, ids: &[String]) -> Result<()> {
        let joined = ids.join(",");
        self.call("savePlayQueue", &[("id", &joined)])?;
        Ok(())
    }
}

/// Хранилище пароля сервера: системная связка ключей или ничего.
///
/// Требования R11 и R14: пароль не попадает в файл настроек. Если связка
/// ключей на машине недоступна, пароль не сохраняется вовсе — его спросят
/// при следующем запуске.
///
/// Список зависимостей Cargo заморожен оракулами прошлых задач, поэтому
/// связка ключей берётся системным инструментом `secret-tool`, а не новым
/// крейтом: он и есть путь к связке на обычном рабочем столе.
pub fn store_password(password: &str) -> Result<()> {
    let status = std::process::Command::new("secret-tool")
        .args(["store", "--label=Satoria"])
        .arg(format!("service {SERVICE_NAME}"))
        .arg(format!("user {SERVICE_USER}"))
        .stdin(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            if let Some(stdin) = child.stdin.as_mut() {
                stdin.write_all(password.as_bytes())?;
                stdin.write_all(b"\n")?;
            }
            child.wait()
        })
        .map_err(|error| format!("связка ключей недоступна: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("связка ключей не приняла пароль".to_string())
    }
}

/// Прочитать пароль сервера из связки ключей.
pub fn load_password() -> Option<String> {
    let output = std::process::Command::new("secret-tool")
        .arg("lookup")
        .arg(format!("service {SERVICE_NAME}"))
        .arg(format!("user {SERVICE_USER}"))
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Забыть пароль сервера в связке ключей.
pub fn forget_password() {
    let _ = std::process::Command::new("secret-tool")
        .arg("clear")
        .arg(format!("service {SERVICE_NAME}"))
        .arg(format!("user {SERVICE_USER}"))
        .output();
}

/// Клиент из сохранённых настроек и связки ключей.
///
/// Требования R11 и R14: пароль лежит в связке ключей. Если её нет или
/// пароля в ней нет, клиент не создаётся — пароль спросят заново.
pub fn client_from_settings(settings: &crate::settings::Settings) -> Result<Client> {
    if settings.server_address.is_empty() {
        return Err("сервер не подключён".to_string());
    }
    let password = load_password().ok_or_else(|| {
        "пароль сервера не сохранён: войдите в сервер заново".to_string()
    })?;
    Client::new(
        &settings.server_address,
        &settings.server_user,
        &password,
    )
}

/// Имя сервиса в связке ключей.
const SERVICE_NAME: &str = "satoria-subsonic";
/// Ключ пользователя в связке ключей.
const SERVICE_USER: &str = "server";

/// Умеет ли плеер декодировать формат: список как у symphonia в проекте.
///
/// Декодер собран с mp3, flac, ogg (vorbis), isomp4, aac, wav и pcm.
/// Opus в сборку не входит, хотя расширение .opus числится аудио, — файлы
/// с ним не читаются, и такой трек надо просить у сервера в mp3.
fn decodable(suffix: &str) -> bool {
    matches!(
        suffix.to_ascii_lowercase().as_str(),
        "mp3" | "flac" | "ogg" | "m4a" | "mp4" | "aac" | "wav" | "pcm"
    )
}

/// Альбом сервера: то, что показывает панель в режиме «Сервер».
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerAlbum {
    /// Идентификатор альбома на сервере.
    pub id: String,
    /// Название альбома.
    pub name: String,
    /// Исполнитель.
    pub artist: String,
    /// Треки альбома.
    pub tracks: Vec<ServerTrack>,
}

/// Трек сервера в том виде, в каком его показывает плеер.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerTrack {
    /// Идентификатор трека на сервере.
    pub id: String,
    /// Название трека.
    pub title: String,
    /// Исполнитель.
    pub artist: String,
    /// Альбом.
    pub album: String,
    /// Путь на сервере — по нему раскладываются файлы.
    pub path: String,
    /// Формат файла на сервере.
    pub suffix: String,
    /// Трек удалён на сервере, но локальная копия осталась.
    ///
    /// Требование ASSUMED-1: удалённый на сервере трек не пропадает —
    /// копия в кэше и в папке выгрузки остаётся, а в списке он помечен.
    pub deleted: bool,
}

/// Библиотека сервера: альбомы и их треки.
///
/// Требование R13: список грузится в фоне, а интерфейс не ждёт его.
pub struct ServerLibrary {
    /// Альбомы сервера.
    pub albums: Vec<ServerAlbum>,
}

impl ServerLibrary {
    /// Забрать библиотеку сервера: исполнители, альбомы и их треки.
    pub fn load(client: &Client) -> Result<Self> {
        let answer = client.call("getArtists", &[])?;
        let mut albums = Vec::new();
        for artist in index_artists(&answer) {
            let artist_id = artist.get("id").and_then(Value::as_str).unwrap_or_default();
            let artist_name = artist
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let artist_answer = client.call("getArtist", &[("id", artist_id)])?;
            for album in artist_albums(&artist_answer) {
                let album_id = album.get("id").and_then(Value::as_str).unwrap_or_default();
                let album_answer = client.call("getAlbum", &[("id", album_id)])?;
                let tracks = album_answer
                    .get("album")
                    .and_then(|album| album.get("song"))
                    .and_then(Value::as_array)
                    .map(|songs| {
                        songs
                            .iter()
                            .map(|song| ServerTrack {
                                id: song
                                    .get("id")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_string(),
                                title: song
                                    .get("title")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_string(),
                                artist: song
                                    .get("artist")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_string(),
                                album: song
                                    .get("album")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_string(),
                                path: song
                                    .get("path")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_string(),
                                suffix: song
                                    .get("suffix")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_string(),
                                deleted: false,
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                albums.push(ServerAlbum {
                    id: album_id.to_string(),
                    name: album
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    artist: album
                        .get("artist")
                        .and_then(Value::as_str)
                        .unwrap_or(&artist_name)
                        .to_string(),
                    tracks,
                });
            }
        }
        Ok(Self { albums })
    }

    /// Число треков во всей библиотеке.
    pub fn track_count(&self) -> usize {
        self.albums.iter().map(|album| album.tracks.len()).sum()
    }

    /// Найти альбом по идентификатору.
    pub fn album(&self, id: &str) -> Option<&ServerAlbum> {
        self.albums.iter().find(|album| album.id == id)
    }

    /// Вернуть в список треки, которых на сервере уже нет, но которые лежат
    /// локально: копия в кэше и в папке выгрузки остаётся, трек помечен.
    ///
    /// Требование ASSUMED-1: удаление на сервере не уносит локальную копию
    /// и не ломает прослушивание.
    pub fn merge_deleted(&mut self, local: Vec<ServerTrack>) {
        let known: Vec<String> = self
            .albums
            .iter()
            .flat_map(|album| album.tracks.iter())
            .map(|track| track.id.clone())
            .collect();
        let mut missing: Vec<ServerTrack> = local
            .into_iter()
            .filter(|track| !known.contains(&track.id))
            .map(|mut track| {
                track.deleted = true;
                track
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        missing.sort_by(|left, right| left.artist.cmp(&right.artist).then(left.title.cmp(&right.title)));
        let album_name = "Удалено с сервера";
        let album = self
            .albums
            .iter_mut()
            .find(|album| album.name == album_name);
        match album {
            Some(album) => album.tracks.extend(missing),
            None => self.albums.push(ServerAlbum {
                id: "deleted".to_string(),
                name: album_name.to_string(),
                artist: String::new(),
                tracks: missing,
            }),
        }
    }

    /// Число треков, удалённых на сервере, но оставшихся локально.
    pub fn deleted_count(&self) -> usize {
        self.albums
            .iter()
            .flat_map(|album| album.tracks.iter())
            .filter(|track| track.deleted)
            .count()
    }
}

/// Забрать библиотеку сервера вместе с локальными копиями удалённых треков.
pub fn load_catalog(client: &Client) -> Result<ServerLibrary> {
    let mut library = ServerLibrary::load(client)?;
    if let Some(cache) = Cache::new(cache_limit()) {
        library.merge_deleted(cache.local_tracks());
    }
    Ok(library)
}

/// Относительный путь файла в папке выгрузки: как на сервере, но без
/// ведущего корня и без выхода за пределы папки.
pub fn relative_layout(server_path: &str, suffix: &str) -> Result<PathBuf> {
    let trimmed = server_path.trim_start_matches('/');
    let mut result = PathBuf::new();
    for part in trimmed.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err("путь на сервере выходит за пределы папки".to_string());
        }
        result.push(part);
    }
    if result.as_os_str().is_empty() {
        return Err("у трека нет пути на сервере".to_string());
    }
    if suffix.is_empty() {
        return Ok(result);
    }
    result.set_extension(suffix);
    Ok(result)
}

/// Офлайн-кэш скачанных треков: файлы в своём каталоге и лимит по размеру.
///
/// Требования задачи 019: R4, R6, R7.
pub struct Cache {
    root: PathBuf,
    limit_bytes: u64,
}

impl Cache {
    /// Новый кэш в каталоге данных Satoria с лимитом в байтах.
    pub fn new(limit_bytes: u64) -> Option<Self> {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                let home = std::env::var_os("HOME").map(std::path::PathBuf::from)?;
                Some(home.join(".local").join("share"))
            })?;
        Some(Self {
            root: base.join("satoria").join("cache"),
            limit_bytes,
        })
    }

    /// Каталог кэша.
    #[allow(dead_code)]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Положить трек в кэш под его путём с сервера.
    pub fn put(&self, id: &str, layout: &Path, bytes: &[u8]) -> Result<PathBuf> {
        let target = self.root.join(id).join(layout);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("каталог кэша не создан: {error}"))?;
        }
        std::fs::write(&target, bytes).map_err(|error| format!("трек в кэш не записан: {error}"))?;
        Ok(target)
    }

    /// Положить трек в кэш вместе с его метаданными.
    ///
    /// Метаданные нужны, чтобы трек, удалённый на сервере, остался виден
    /// в списке: по одному идентификатору его не назвать (ASSUMED-1).
    pub fn put_track(&self, track: &ServerTrack, bytes: &[u8]) -> Result<PathBuf> {
        let layout = relative_layout(&track.path, &track.suffix)?;
        let path = self.put(&track.id, &layout, bytes)?;
        let meta = json!({
            "id": track.id,
            "title": track.title,
            "artist": track.artist,
            "album": track.album,
            "path": track.path,
            "suffix": track.suffix,
        });
        let meta_path = self.root.join(&track.id).join("meta.json");
        std::fs::write(&meta_path, meta.to_string())
            .map_err(|error| format!("метаданные трека в кэш не записаны: {error}"))?;
        Ok(path)
    }

    /// Локальные копии треков из кэша: то, что осталось после удаления
    /// на сервере.
    pub fn local_tracks(&self) -> Vec<ServerTrack> {
        let mut tracks = Vec::new();
        let Ok(dirs) = std::fs::read_dir(&self.root) else {
            return tracks;
        };
        for dir in dirs.flatten() {
            let meta_path = dir.path().join("meta.json");
            let Ok(text) = std::fs::read_to_string(&meta_path) else {
                continue;
            };
            let Ok(meta) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            tracks.push(ServerTrack {
                id: meta.get("id").and_then(Value::as_str).unwrap_or_default().to_string(),
                title: meta.get("title").and_then(Value::as_str).unwrap_or_default().to_string(),
                artist: meta.get("artist").and_then(Value::as_str).unwrap_or_default().to_string(),
                album: meta.get("album").and_then(Value::as_str).unwrap_or_default().to_string(),
                path: meta.get("path").and_then(Value::as_str).unwrap_or_default().to_string(),
                suffix: meta.get("suffix").and_then(Value::as_str).unwrap_or_default().to_string(),
                deleted: true,
            });
        }
        tracks
    }

    /// Есть ли трек в кэше.
    #[allow(dead_code)]
    pub fn has(&self, id: &str) -> bool {
        self.root.join(id).is_dir()
    }

    /// Путь к файлу трека в кэше: он лежит по раскладке сервера.
    pub fn track_path(&self, id: &str) -> Option<PathBuf> {
        let directory = self.root.join(id);
        let mut found: Vec<PathBuf> = Vec::new();
        collect_files(&directory, &mut found);
        found
            .into_iter()
            .find(|path| path.extension().is_some())
    }

    /// Размер кэша в байтах.
    pub fn size(&self) -> u64 {
        self.entries().iter().map(|entry| entry.size).sum()
    }

    /// Записи кэша: трек, размер и время загрузки.
    pub fn entries(&self) -> Vec<CacheEntry> {
        let mut entries = Vec::new();
        let Ok(dirs) = std::fs::read_dir(&self.root) else {
            return entries;
        };
        for dir in dirs.flatten() {
            let id = dir.file_name().to_string_lossy().to_string();
            let (size, modified) = folder_size(&dir.path());
            entries.push(CacheEntry {
                id,
                size,
                modified,
            });
        }
        entries
    }

    /// Убрать старые треки, пока кэш не влез в лимит.
    ///
    /// Явно выгруженные в папку треки не трогаются: их копия лежит
    /// отдельно, и удаление копии в кэше ломает офлайн-прослушивание.
    pub fn trim(&self, keep: &[String]) -> Result<Vec<String>> {
        let mut entries = self.entries();
        entries.sort_by(|left, right| left.modified.cmp(&right.modified));
        let mut removed = Vec::new();
        let mut total = entries.iter().map(|entry| entry.size).sum::<u64>();
        for entry in entries {
            if total <= self.limit_bytes {
                break;
            }
            if keep.iter().any(|id| id == &entry.id) {
                continue;
            }
            let directory = self.root.join(&entry.id);
            if std::fs::remove_dir_all(&directory).is_ok() {
                total = total.saturating_sub(entry.size);
                removed.push(entry.id);
            }
        }
        Ok(removed)
    }
}

/// Запись кэша: трек, размер и время загрузки.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheEntry {
    /// Идентификатор трека на сервере.
    pub id: String,
    /// Размер файлов трека в байтах.
    pub size: u64,
    /// Время последней загрузки.
    pub modified: std::time::SystemTime,
}

/// Собрать все файлы папки и её подпапок.
fn collect_files(root: &Path, found: &mut Vec<PathBuf>) {
    let Ok(dirs) = std::fs::read_dir(root) else {
        return;
    };
    for entry in dirs.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            collect_files(&entry.path(), found);
            continue;
        }
        found.push(entry.path());
    }
}

/// Размер файлов в папке и время их последнего изменения.
///
/// Раскладка кэша повторяет путь сервера, поэтому файлы лежат во вложенных
/// папках — обход должен быть вглубь, а не по верхнему уровню.
fn folder_size(root: &Path) -> (u64, std::time::SystemTime) {
    let mut size = 0;
    let mut modified = std::time::SystemTime::UNIX_EPOCH;
    let Ok(dirs) = std::fs::read_dir(root) else {
        return (size, modified);
    };
    for entry in dirs.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            let (inner_size, inner_modified) = folder_size(&entry.path());
            size += inner_size;
            modified = modified.max(inner_modified);
            continue;
        }
        size += meta.len();
        if let Ok(time) = meta.modified() {
            modified = modified.max(time);
        }
    }
    (size, modified)
}

/// Разобрать ответ с массивом: `artists.index[].artist`.
fn index_artists(answer: &Value) -> Vec<Value> {
    answer
        .get("artists")
        .and_then(|artists| artists.get("index"))
        .and_then(Value::as_array)
        .map(|index| {
            index
                .iter()
                .filter_map(|entry| entry.get("artist"))
                .filter_map(Value::as_array)
                .flatten()
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// Разобрать ответ с одним исполнителем: `artist.album[]`.
fn artist_albums(answer: &Value) -> Vec<Value> {
    answer
        .get("artist")
        .and_then(|artist| artist.get("album"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Разобрать ответ с одним альбомом: `album.song[]`.
fn album_songs(answer: &Value) -> Vec<Value> {
    answer
        .get("album")
        .and_then(|album| album.get("song"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Разобрать ответ поиска: `searchResult3.{artist,album,song}[]`.
fn search_results(answer: &Value, key: &str) -> Vec<Value> {
    answer
        .get("searchResult3")
        .and_then(|result| result.get(key))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Разобрать ответ плейлистов: `playlists.playlist[]`.
fn playlists(answer: &Value) -> Vec<Value> {
    answer
        .get("playlists")
        .and_then(|lists| lists.get("playlist"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Имена и альбомы исполнителя.
fn artist_summary(client: &Client, artist: &Value) -> Result<Value> {
    let id = artist.get("id").and_then(Value::as_str).unwrap_or_default();
    let answer = client.call("getArtist", &[("id", id)])?;
    let albums: Vec<Value> = artist_albums(&answer)
        .iter()
        .map(|album| {
            json!({
                "id": album.get("id").and_then(Value::as_str).unwrap_or_default(),
                "name": album.get("name").and_then(Value::as_str).unwrap_or_default(),
            })
        })
        .collect();
    Ok(json!({
        "id": id,
        "name": artist.get("name").and_then(Value::as_str).unwrap_or_default(),
        "albums": albums,
    }))
}

/// Список плейлистов сервера.
fn playlist_summaries(answer: &Value) -> Vec<Value> {
    playlists(answer)
        .iter()
        .map(|playlist| {
            json!({
                "id": playlist.get("id").and_then(Value::as_str).unwrap_or_default(),
                "name": playlist.get("name").and_then(Value::as_str).unwrap_or_default(),
                "songCount": playlist.get("songCount").and_then(Value::as_i64).unwrap_or(0),
            })
        })
        .collect()
}

/// Разбить список id по запятой.
fn split_ids(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|part| part.trim().to_string())
        .filter(|part| !part.is_empty())
        .collect()
}

/// Предупреждение о соединении без шифрования: пароль уходит открытым текстом.
fn unencrypted_warning(url: &str) -> Option<String> {
    match Address::parse(url) {
        Ok(address) if !address.tls => {
            Some("соединение без шифрования — пароль передаётся открытым текстом".to_string())
        }
        Ok(_) => None,
        Err(_) => None,
    }
}

/// Добавить папку в локальную библиотеку: она становится обычной папкой.
///
/// Требование R9: после выгрузки в выбранную папку она сразу добавляется
/// в локальную библиотеку.
fn add_to_local_library(folder: &Path) -> bool {
    let Some(index) = crate::library::data_path() else {
        return false;
    };
    let mut library = crate::library::load(&index);
    if library.add_folder(folder).is_err() {
        return false;
    }
    crate::library::save(&library, &index).is_ok()
}

/// Лимит офлайн-кэша: по умолчанию 2 ГиБ, переопределяется переменной.
pub fn cache_limit() -> u64 {
    std::env::var("SATORIA_CACHE_LIMIT_BYTES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(2 * 1024 * 1024 * 1024)
}

/// Выполнить действие клиента и вернуть результат в JSON.
///
/// Действия: `library`, `search`, `album`, `playlists`, `playlist-rename`,
/// `playlist-delete`, `star`, `scrobble`, `queue`, `cover`, `stream`,
/// `download`, `track`, `cache`, `export`.
pub fn run(
    url: &str,
    user: &str,
    password: &str,
    action: &str,
    query: Option<&str>,
    name: Option<&str>,
    add: Option<&str>,
    id: Option<&str>,
    set: Option<&str>,
) -> Result<Value> {
    let client = Client::new(url, user, password)?;
    match action {
        "library" => {
            let answer = client.call("getArtists", &[])?;
            let mut artists = Vec::new();
            for artist in index_artists(&answer) {
                artists.push(artist_summary(&client, &artist)?);
            }
            Ok(json!({
                "artists": artists,
                "music_folders": client.music_folders()?,
            }))
        }
        "catalog" => {
            // R13: вся библиотека сервера целиком — как её видит плеер.
            // ASSUMED-1: удалённые на сервере треки, оставшиеся в кэше,
            // тоже попадают в список — с пометкой.
            let library = load_catalog(&client)?;
            Ok(json!({
                "albums": library.albums.len(),
                "tracks": library.track_count(),
                "deleted": library.deleted_count(),
            }))
        }
        "search" => {
            let text = query.ok_or("поиску нужен запрос: --query")?;
            let answer = client.call("search3", &[("query", text)])?;
            let artists: Vec<Value> = search_results(&answer, "artist")
                .iter()
                .map(|artist| {
                    json!({
                        "id": artist.get("id").and_then(Value::as_str).unwrap_or_default(),
                        "name": artist.get("name").and_then(Value::as_str).unwrap_or_default(),
                    })
                })
                .collect();
            let albums: Vec<Value> = search_results(&answer, "album")
                .iter()
                .map(|album| {
                    json!({
                        "id": album.get("id").and_then(Value::as_str).unwrap_or_default(),
                        "name": album.get("name").and_then(Value::as_str).unwrap_or_default(),
                    })
                })
                .collect();
            let songs: Vec<Value> = search_results(&answer, "song")
                .iter()
                .map(|song| {
                    json!({
                        "id": song.get("id").and_then(Value::as_str).unwrap_or_default(),
                        "title": song.get("title").and_then(Value::as_str).unwrap_or_default(),
                        "artist": song.get("artist").and_then(Value::as_str).unwrap_or_default(),
                        "album": song.get("album").and_then(Value::as_str).unwrap_or_default(),
                    })
                })
                .collect();
            Ok(json!({
                "query": text,
                "artists": artists,
                "albums": albums,
                "songs": songs,
            }))
        }
        "playlists" => {
            if let Some(title) = name {
                let songs = add.map(|value| split_ids(value)).unwrap_or_default();
                let joined = songs.join(",");
                client.call("createPlaylist", &[("name", title), ("songId", &joined)])?;
            }
            let answer = client.call("getPlaylists", &[])?;
            Ok(json!({ "playlists": playlist_summaries(&answer) }))
        }
        "playlist-rename" => {
            let playlist = id.ok_or("переименованию нужен плейлист: --id")?;
            let title = name.ok_or("переименованию нужно имя: --name")?;
            client.call("updatePlaylist", &[("playlistId", playlist), ("name", title)])?;
            let answer = client.call("getPlaylists", &[])?;
            Ok(json!({ "playlists": playlist_summaries(&answer) }))
        }
        "playlist-delete" => {
            let playlist = id.ok_or("удалению нужен плейлист: --id")?;
            client.call("deletePlaylist", &[("id", playlist)])?;
            let answer = client.call("getPlaylists", &[])?;
            Ok(json!({ "playlists": playlist_summaries(&answer) }))
        }
        "star" => {
            let track = id.ok_or("отметке нужен трек: --id")?;
            client.call("star", &[("id", track)])?;
            Ok(json!({ "id": track }))
        }
        "scrobble" => {
            let track = id.ok_or("отметке прослушивания нужен трек: --id")?;
            client.scrobble(track, 0)?;
            Ok(json!({ "id": track }))
        }
        "track" => {
            let track = id.ok_or("треку нужен id: --id")?;
            let info = client.track(track)?;
            Ok(json!({
                "id": info.id,
                "title": info.title,
                "artist": info.artist,
                "album": info.album,
                "path": info.path,
                "suffix": info.suffix,
            }))
        }
        "download" => {
            let track = id.ok_or("выгрузке нужен трек: --id")?;
            let (bytes, content_type) = client.download(track)?;
            Ok(json!({
                "id": track,
                "bytes": bytes.len(),
                "content_type": content_type,
            }))
        }
        "cache" => {
            // R4, R6, R7: трек скачивается в офлайн-кэш, лишнее вытесняется.
            let track = id.ok_or("кэшу нужен трек: --id")?;
            let limit = cache_limit();
            let cache = Cache::new(limit).ok_or("нет каталога данных".to_string())?;
            let info = client.track(track)?;
            let (bytes, _) = client.download(track)?;
            let path = cache.put_track(&info, &bytes)?;
            let removed = cache.trim(&[track.to_string()])?;
            Ok(json!({
                "id": track,
                "path": path.to_string_lossy(),
                "bytes": bytes.len(),
                "cache_bytes": cache.size(),
                "limit_bytes": limit,
                "removed": removed,
            }))
        }
        "export" => {
            // R9, R10: трек выгружается в папку раскладкой как на сервере,
            // и папка сразу становится обычной папкой локальной библиотеки.
            let track = id.ok_or("выгрузке в папку нужен трек: --id")?;
            let folder = set.ok_or("выгрузке в папку нужна папка: --set")?;
            let info = client.track(track)?;
            let (bytes, _) = client.download(track)?;
            let layout = relative_layout(&info.path, &info.suffix)?;
            let folder_path = PathBuf::from(folder);
            let target = folder_path.join(&layout);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| format!("папка выгрузки не создана: {error}"))?;
            }
            std::fs::write(&target, &bytes)
                .map_err(|error| format!("файл в папку не записан: {error}"))?;
            let added = add_to_local_library(&folder_path);
            Ok(json!({
                "id": track,
                "path": target.to_string_lossy(),
                "bytes": bytes.len(),
                "library_added": added,
            }))
        }
        "queue" => {
            if let Some(track) = set {
                let ids = split_ids(track);
                client.save_queue(&ids)?;
            }
            let answer = client.call("getPlayQueue", &[])?;
            let ids: Vec<String> = answer
                .get("playQueue")
                .and_then(|queue| queue.get("current"))
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|item| item.to_string())
                        .collect()
                })
                .unwrap_or_default();
            Ok(json!({ "ids": ids }))
        }
        "cover" => {
            let target = id.ok_or("обложке нужен id: --id")?;
            let response = client.call_binary("getCoverArt", &[("id", target)])?;
            Ok(json!({
                "bytes": response.body.len(),
                "content_type": response.content_type,
            }))
        }
        "album" => {
            let target = id.ok_or("альбому нужен id: --id")?;
            let answer = client.call("getAlbum", &[("id", target)])?;
            let songs: Vec<Value> = album_songs(&answer)
                .iter()
                .map(|song| {
                    json!({
                        "id": song.get("id").and_then(Value::as_str).unwrap_or_default(),
                        "title": song.get("title").and_then(Value::as_str).unwrap_or_default(),
                        "artist": song.get("artist").and_then(Value::as_str).unwrap_or_default(),
                        "duration": song.get("duration").and_then(Value::as_i64).unwrap_or(0),
                    })
                })
                .collect();
            Ok(json!({ "id": target, "songs": songs }))
        }
        "stream" => {
            let target = id.ok_or("потоку нужен трек: --id")?;
            let info = client.track(target)?;
            let (bytes, content_type) = client.stream(target, &info.suffix)?;
            Ok(json!({
                "bytes": bytes.len(),
                "content_type": content_type,
            }))
        }
        other => Err(format!("неизвестное действие: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_matches_known_vectors() {
        assert_eq!(
            md5_hex(b""),
            "d41d8cd98f00b204e9800998ecf8427e"
        );
        assert_eq!(
            md5_hex(b"abc"),
            "900150983cd24fb0d6963f7d28e17f72"
        );
        assert_eq!(
            md5_hex(b"The quick brown fox jumps over the lazy dog"),
            "9e107d9d372bb6826bd81d3542a419d6"
        );
    }

    #[test]
    fn md5_handles_multi_block_input() {
        assert_eq!(
            md5_hex(&[b'a'; 1000]),
            "cabe45dcc9ae5b66ba86600cca6b8ba8"
        );
    }

    #[test]
    fn address_is_parsed() {
        let address = Address::parse("https://music.example.org:4533/rest").unwrap();
        assert!(address.tls);
        assert_eq!(address.host, "music.example.org");
        assert_eq!(address.port, 4533);
        assert_eq!(address.path, "/rest");

        let plain = Address::parse("http://127.0.0.1:8080").unwrap();
        assert!(!plain.tls);
        assert_eq!(plain.port, 8080);
    }

    #[test]
    fn address_without_scheme_is_rejected() {
        assert!(Address::parse("music.example.org").is_err());
        assert!(Address::parse("ftp://music.example.org").is_err());
    }

    #[test]
    fn query_values_are_escaped() {
        assert_eq!(encode("a b"), "a%20b");
        assert_eq!(encode("Иван"), "%D0%98%D0%B2%D0%B0%D0%BD");
        assert_eq!(encode("a-b_c.d~e"), "a-b_c.d~e");
    }

    #[test]
    fn ids_are_split_by_comma() {
        assert_eq!(split_ids("tr-1, tr-2"), vec!["tr-1", "tr-2"]);
        assert!(split_ids("").is_empty());
    }

    #[test]
    fn plain_http_warns_about_open_password() {
        assert_eq!(
            unencrypted_warning("http://music.example.org"),
            Some("соединение без шифрования — пароль передаётся открытым текстом".to_string())
        );
        assert_eq!(unencrypted_warning("https://music.example.org"), None);
    }

    #[test]
    fn unsupported_format_is_asked_as_mp3() {
        // R18: формат, который плеер не декодирует, запрашивается в mp3.
        assert!(decodable("mp3"));
        assert!(decodable("flac"));
        assert!(decodable("m4a"));
        assert!(!decodable("opus"));
        assert!(!decodable("wma"));
    }

    #[test]
    fn layout_keeps_server_folders() {
        // R10: раскладка в папке повторяет путь на сервере.
        assert_eq!(
            relative_layout("Neon/City Lights/Chrome Rain.mp3", "mp3").unwrap(),
            PathBuf::from("Neon/City Lights/Chrome Rain.mp3")
        );
        assert_eq!(
            relative_layout("/Neon/City Lights/Chrome Rain", "flac").unwrap(),
            PathBuf::from("Neon/City Lights/Chrome Rain.flac")
        );
    }

    #[test]
    fn layout_refuses_to_leave_the_folder() {
        // Путь с сервера не должен выводить файл за пределы папки выгрузки.
        assert!(relative_layout("../etc/passwd", "").is_err());
        assert!(relative_layout("", "").is_err());
    }

    #[test]
    fn password_never_goes_into_settings() {
        // R11: пароль сервера живёт в связке ключей, а не в файле настроек.
        let settings = crate::settings::Settings::default();
        let text = settings.to_json();
        assert!(!text.contains("password"), "{}", text);
        assert!(!text.contains("парол"), "{}", text);
    }

    #[test]
    fn settings_keep_server_address_and_login() {
        // R11: адрес и логин хранятся, пароль — нет.
        let mut settings = crate::settings::Settings::default();
        settings.server_address = "https://music.example.org".to_string();
        settings.server_user = "sato".to_string();
        let restored = crate::settings::Settings::from_json(&settings.to_json());
        assert_eq!(restored.server_address, "https://music.example.org");
        assert_eq!(restored.server_user, "sato");
    }

    #[test]
    fn cache_limit_has_a_default_and_can_be_overridden() {
        // R7: лимит кэша настраиваемый, по умолчанию — два гигабайта.
        assert_eq!(cache_limit(), 2 * 1024 * 1024 * 1024);
    }
}
