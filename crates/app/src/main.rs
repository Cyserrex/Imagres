//! Imagres: aplikasi desktop untuk mengompres gambar (JPEG, PNG, WebP, TIFF).
//! Turunan GPL-3.0 dari Caesium Image Compressor; mesin kompresi di `imagres_inti`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

slint::include_modules!();

mod aksi;
mod aplikasi;
mod bahaya;
mod daftar;
mod format;
mod instans;
mod opsi_ui;
mod pembaruan;
mod pengaturan;
mod peta_ui;
mod pratinjau_ui;
mod seleksi;
mod terjemah;

fn main() -> Result<(), slint::PlatformError> {
    aplikasi::jalankan()
}
