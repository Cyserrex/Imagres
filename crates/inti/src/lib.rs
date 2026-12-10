//! Inti Imagres: alur kompresi gambar di atas libcaesium, tanpa UI.
//!
//! Semua perilaku yang bisa merusak berkas pengguna (menimpa, membuang ke
//! Recycle Bin, menghapus) ada di sini supaya bisa diuji tanpa membuka jendela.

pub mod batch;
pub mod kompres;
pub mod opsi;
pub mod resize;

pub use batch::{akar_bersama, kompres_banyak, HasilBatch};
pub use kompres::{baca_ukuran, kompres_satu, Galat, Hasil, Status};
pub use opsi::*;
