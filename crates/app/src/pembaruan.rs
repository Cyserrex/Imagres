//! Jembatan ke pemeriksa pembaruan.
//!
//! INTEGRASI: modul ini masih TIRUAN lokal dengan tanda tangan yang sama persis
//! dengan crate `imagres_pembaruan`. Saat crate itu sudah ada di workspace:
//!   1. tambahkan `imagres_pembaruan = { path = "../pembaruan" }` ke
//!      `crates/app/Cargo.toml`;
//!   2. ganti SELURUH isi berkas ini dengan:
//!      `pub use imagres_pembaruan::{cek_pembaruan, jalankan_installer, unduh_installer, Galat, Rilis};`
//!
//! Pemakai di aplikasi hanya memakai: `Rilis::{versi, judul, catatan, prarilis,
//! url_halaman}`, `Galat: Display + Send`, dan tiga fungsi di bawah.

use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Rilis {
    pub versi: String,
    pub tag: String,
    pub judul: String,
    pub catatan: String,
    pub prarilis: bool,
    pub url_halaman: String,
}

#[derive(Debug, Clone)]
pub struct Galat(pub String);

impl fmt::Display for Galat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Galat {}

/// INTEGRASI: tiruan, selalu "tidak ada pembaruan".
pub fn cek_pembaruan(_versi_sekarang: &str, _ikut_prarilis: bool) -> Result<Option<Rilis>, Galat> {
    Ok(None)
}

/// INTEGRASI: tiruan, tidak mengunduh apa pun.
pub fn unduh_installer(_rilis: &Rilis, _folder: &Path) -> Result<PathBuf, Galat> {
    Err(Galat("updater not available in this build".to_owned()))
}

/// INTEGRASI: tiruan, tidak menjalankan apa pun.
pub fn jalankan_installer(_installer: &Path) -> Result<(), Galat> {
    Err(Galat("updater not available in this build".to_owned()))
}
