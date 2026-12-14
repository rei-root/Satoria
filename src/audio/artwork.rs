//! Встроенная обложка: контейнер MP4 (атом `covr`) и тег ID3v2 (фрейм `APIC`).
//!
//! Требование R3: обложка трека показывается, если она встроена в файл.
//! symphonia отдаёт встроенную картинку только для FLAC: для MP4 и ID3v2
//! список `media.visuals` пустой, поэтому эти контейнеры разбираются здесь —
//! своими силами, без новой зависимости.
//!
//! Форматы разобраны по спецификациям контейнеров:
//! * ISO/IEC 14496-12 — атомы `moov` → `udta` → `meta` → `ilst` → `covr`,
//!   внутри `covr` лежит атом `data` с типом картинки и её байтами;
//! * ID3v2.2/2.3/2.4 — фрейм `APIC` (в 2.2 — `PIC`): кодировка, MIME,
//!   тип картинки, описание и сами байты изображения.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Предел размера встроенной обложки: 32 МБ.
const MAX_ARTWORK: u64 = 32 * 1024 * 1024;

/// Найти встроенную обложку в файле.
pub fn embedded_artwork(path: &Path) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if let Some(bytes) = id3v2_artwork(&mut file, len) {
        return Some(bytes);
    }
    mp4_artwork(&mut file, len)
}

/// Прочитать `count` байт с позиции.
fn read_at(file: &mut File, offset: u64, count: usize) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut buffer = vec![0u8; count];
    file.read_exact(&mut buffer).ok()?;
    Some(buffer)
}

/// Прочитать четыре байта как `u32` в большом порядке.
fn read_u32(file: &mut File, offset: u64) -> Option<u32> {
    let bytes = read_at(file, offset, 4)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// Прочитать четыре байта как syncsafe-целое (ID3v2: семь бит на байт).
fn read_syncsafe(bytes: &[u8]) -> u32 {
    ((bytes[0] as u32 & 0x7F) << 21)
        | ((bytes[1] as u32 & 0x7F) << 14)
        | ((bytes[2] as u32 & 0x7F) << 7)
        | (bytes[3] as u32 & 0x7F)
}

/// Картинка из тега ID3v2 в начале файла.
fn id3v2_artwork(file: &mut File, len: u64) -> Option<Vec<u8>> {
    let header = read_at(file, 0, 10)?;
    if &header[0..3] != b"ID3" {
        return None;
    }
    let major = header[3];
    let tag_size = read_syncsafe(&header[6..10]) as u64;
    let end = (10 + tag_size).min(len);
    let mut offset = 10u64;
    while offset + 10 <= end {
        let frame = read_at(file, offset, 10)?;
        let id = &frame[0..4];
        // Пустой кадр — конец тега.
        if id.iter().all(|byte| *byte == 0) {
            break;
        }
        let (size, header_size) = match major {
            2 => {
                // ID3v2.2: трёхбайтный id и трёхбайтный размер.
                let size = u32::from_be_bytes([0, frame[3], frame[4], frame[5]]) as u64;
                (size, 6)
            }
            3 => (u32::from_be_bytes([frame[4], frame[5], frame[6], frame[7]]) as u64, 10),
            _ => (read_syncsafe(&frame[4..8]) as u64, 10),
        };
        let is_picture = match major {
            2 => id == b"PIC",
            _ => id == b"APIC",
        };
        if is_picture {
            let start = offset + header_size as u64;
            if start + size > len {
                return None;
            }
            return read_picture_payload(file, start, size);
        }
        offset += header_size as u64 + size;
    }
    None
}

/// Содержимое фрейма картинки: кодировка, MIME, тип, описание, данные.
fn read_picture_payload(file: &mut File, start: u64, size: u64) -> Option<Vec<u8>> {
    let payload = read_at(file, start, size as usize)?;
    let encoding = payload[0];
    // Описание заканчивается нулевым байтом (или двумя для UTF-16).
    let terminator = if encoding == 1 || encoding == 2 { 2 } else { 1 };
    // Пропускаем MIME и тип картинки.
    let mut cursor = 1usize;
    let mime_end = find_terminator(&payload, cursor, terminator)?;
    cursor = mime_end + terminator;
    if cursor >= payload.len() {
        return None;
    }
    // Тип картинки: один байт.
    cursor += 1;
    let description_end = find_terminator(&payload, cursor, terminator)?;
    cursor = description_end + terminator;
    let data = payload.get(cursor..)?.to_vec();
    if data.is_empty() || data.len() as u64 > MAX_ARTWORK {
        return None;
    }
    Some(data)
}

/// Позиция конца строки с нулевым terminator'ом.
fn find_terminator(bytes: &[u8], start: usize, terminator: usize) -> Option<usize> {
    let mut index = start;
    while index + terminator <= bytes.len() {
        if bytes[index..index + terminator].iter().all(|byte| *byte == 0) {
            return Some(index);
        }
        index += terminator;
    }
    None
}

/// Заголовок атома MP4: размер, тип и длина заголовка.
fn atom_header(file: &mut File, offset: u64, end: u64) -> Option<(u64, [u8; 4], u64)> {
    if offset + 8 > end {
        return None;
    }
    let size = read_u32(file, offset)? as u64;
    let raw = read_at(file, offset + 4, 4)?;
    let mut kind = [0u8; 4];
    kind.copy_from_slice(&raw);
    let (size, header) = if size == 1 {
        // 64-битный размер: восемь байт после типа.
        let extended = read_u32(file, offset + 8)? as u64;
        let extended = (extended << 32) | read_u32(file, offset + 12)? as u64;
        (extended, 16)
    } else if size == 0 {
        (end - offset, 8)
    } else {
        (size, 8)
    };
    Some((size, kind, header))
}

/// Картинка из контейнера MP4: атом `covr`.
fn mp4_artwork(file: &mut File, len: u64) -> Option<Vec<u8>> {
    find_covr(file, 0, len)
}

/// Обойти атомы в поисках `covr`.
fn find_covr(file: &mut File, start: u64, end: u64) -> Option<Vec<u8>> {
    let mut offset = start;
    while offset + 8 <= end {
        let (size, kind, header) = atom_header(file, offset, end)?;
        if size < header {
            return None;
        }
        let body_start = offset + header;
        let body_end = (offset + size).min(end);
        match &kind {
            b"moov" | b"udta" => {
                if let Some(found) = find_covr(file, body_start, body_end) {
                    return Some(found);
                }
            }
            b"meta" => {
                // `meta` — full box: четыре байта версии и флагов перед детьми.
                if let Some(found) = find_covr(file, body_start + 4, body_end) {
                    return Some(found);
                }
            }
            b"ilst" => {
                if let Some(found) = find_covr_item(file, body_start, body_end) {
                    return Some(found);
                }
            }
            _ => {}
        }
        offset += size;
    }
    None
}

/// Найти атом `covr` среди элементов списка метаданных.
fn find_covr_item(file: &mut File, start: u64, end: u64) -> Option<Vec<u8>> {
    let mut offset = start;
    while offset + 8 <= end {
        let (size, kind, header) = atom_header(file, offset, end)?;
        if size < header {
            return None;
        }
        if &kind == b"covr" {
            return read_covr_payload(file, offset + header, (offset + size).min(end));
        }
        offset += size;
    }
    None
}

/// Содержимое `covr`: атом `data` с типом картинки и её байтами.
fn read_covr_payload(file: &mut File, start: u64, end: u64) -> Option<Vec<u8>> {
    let (size, kind, header) = atom_header(file, start, end)?;
    if &kind != b"data" || size < header {
        return None;
    }
    let body = read_at(file, start + header, (size - header) as usize)?;
    // Четыре байта — версия и флаги, где младшие биты флагов — тип картинки
    // (13 — JPEG, 14 — PNG), дальше четыре байта локали и сами данные.
    if body.len() < 8 {
        return None;
    }
    let data = body[8..].to_vec();
    if data.is_empty() || data.len() as u64 > MAX_ARTWORK {
        return None;
    }
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Собрать тег ID3v2.3 с одним фреймом APIC.
    fn id3v2_with_picture(picture: &[u8]) -> Vec<u8> {
        let mut frame = Vec::new();
        frame.extend_from_slice(b"APIC");
        let mut size = vec![0u8; 4];
        // Кодировка (1) + MIME с нулем (10) + тип (1) + описание с нулем (1).
        let length = 1 + 10 + 1 + 1 + picture.len();
        size[0] = ((length >> 21) & 0x7F) as u8;
        size[1] = ((length >> 14) & 0x7F) as u8;
        size[2] = ((length >> 7) & 0x7F) as u8;
        size[3] = (length & 0x7F) as u8;
        frame.extend_from_slice(&size);
        frame.extend_from_slice(&[0, 0]);
        frame.push(0); // кодировка ISO-8859-1
        frame.extend_from_slice(b"image/png\0");
        frame.push(3); // тип картинки: обложка спереди
        frame.push(0); // пустое описание
        frame.extend_from_slice(picture);

        let mut tag = Vec::new();
        tag.extend_from_slice(b"ID3");
        tag.extend_from_slice(&[3, 0]);
        tag.push(0); // флаги
        let body = frame.len() as u32;
        tag.push(((body >> 21) & 0x7F) as u8);
        tag.push(((body >> 14) & 0x7F) as u8);
        tag.push(((body >> 7) & 0x7F) as u8);
        tag.push((body & 0x7F) as u8);
        tag.extend_from_slice(&frame);
        tag
    }

    /// Собрать контейнер MP4 с атомом `covr`.
    fn mp4_with_picture(picture: &[u8]) -> Vec<u8> {
        let mut data_atom = Vec::new();
        data_atom.extend_from_slice(&[0, 0, 0, 13]); // версия и флаги: JPEG
        data_atom.extend_from_slice(&[0, 0, 0, 0]); // локаль
        data_atom.extend_from_slice(picture);
        let mut covr = Vec::new();
        covr.extend_from_slice(&(data_atom.len() as u32 + 8).to_be_bytes());
        covr.extend_from_slice(b"data");
        covr.extend_from_slice(&data_atom);

        let mut ilst = Vec::new();
        ilst.extend_from_slice(&(covr.len() as u32).to_be_bytes());
        ilst.extend_from_slice(b"covr");
        ilst.extend_from_slice(&covr);

        let mut meta = Vec::new();
        meta.extend_from_slice(&[0, 0, 0, 0]); // версия и флаги full box
        meta.extend_from_slice(&(ilst.len() as u32).to_be_bytes());
        meta.extend_from_slice(b"ilst");
        meta.extend_from_slice(&ilst);

        let mut udta = Vec::new();
        udta.extend_from_slice(&(meta.len() as u32).to_be_bytes());
        udta.extend_from_slice(b"meta");
        udta.extend_from_slice(&meta);

        let mut moov = Vec::new();
        moov.extend_from_slice(&(udta.len() as u32).to_be_bytes());
        moov.extend_from_slice(b"udta");
        moov.extend_from_slice(&udta);

        let mut file = Vec::new();
        file.extend_from_slice(&(moov.len() as u32).to_be_bytes());
        file.extend_from_slice(b"moov");
        file.extend_from_slice(&moov);
        file.extend_from_slice(b"\x00\x00\x00\x10mdat");
        file.extend_from_slice(&[0u8; 16]);
        file
    }

    /// Записать временный файл. Имя должно быть своим у каждого теста:
    /// тесты идут параллельно, и общий файл они затирают друг другу.
    fn write_temp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("satoria-artwork-{name}"));
        let mut file = File::create(&path).expect("файл должен создаваться");
        file.write_all(bytes).expect("запись должна удаваться");
        path
    }

    #[test]
    fn id3v2_picture_is_found() {
        let picture = vec![0x89, b'P', b'N', b'G', 1, 2, 3];
        let path = write_temp("id3.mp3", &id3v2_with_picture(&picture));
        let found = embedded_artwork(&path).expect("обложка должна найтись");
        assert_eq!(found, picture);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn mp4_picture_is_found() {
        let picture = vec![0xFF, 0xD8, 0xFF, 0xE0, 7, 7, 7];
        let path = write_temp("picture.m4a", &mp4_with_picture(&picture));
        let found = embedded_artwork(&path).expect("обложка должна найтись");
        assert_eq!(found, picture);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn file_without_picture_has_none() {
        let path = write_temp("plain.bin", b"just some bytes without any tag");
        assert!(embedded_artwork(&path).is_none());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn extracted_picture_is_a_decodable_cover() {
        // Обложка из контейнера должна быть годной картинкой: её потом
        // показывает плеер.
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/cover.jpg");
        let picture = std::fs::read(&fixture).expect("фикстура должна читаться");
        let path = write_temp("decodable-cover.m4a", &mp4_with_picture(&picture));
        let found = embedded_artwork(&path).expect("обложка должна найтись");
        assert_eq!(found, picture);
        let decoded = crate::cover::decode_rgba(&found).expect("обложка должна декодироваться");
        assert!(decoded.1 > 0 && decoded.2 > 0);
        let _ = std::fs::remove_file(&path);
    }
}
