//! Сборка Satoria.
//!
//! HTTPS для Subsonic-клиента берётся из системной OpenSSL: новых
//! зависимостей Cargo в проекте нет, и список зафиксирован оракулами
//! прошлых задач. Линкуемся по точному имени файла (`-l:libssl.so.3`),
//! поэтому пакет с симлинком `libssl.so` (openssl-devel) не нужен —
//! достаточно runtime-пакета с библиотекой.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-link-arg=-l:libssl.so.3");
    println!("cargo:rustc-link-arg=-l:libcrypto.so.3");
}
