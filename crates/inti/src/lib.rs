//! Inti Imagres: alur kompresi gambar di atas libcaesium, tanpa UI.
//!
//! Semua perilaku yang bisa merusak berkas pengguna (menimpa, membuang ke
//! Recycle Bin, menghapus) ada di sini supaya bisa diuji tanpa membuka jendela.

pub mod batch;
pub mod gps;
pub mod impor;
mod jpegli_enc;
pub mod kompres;
mod mesin;
mod metadata;
pub mod opsi;
pub mod pesan;
pub mod pratinjau;
pub mod resize;
pub mod tujuan;
pub mod visual;

pub use batch::{akar_bersama, kompres_banyak, HasilBatch};
pub use impor::{cek_regex, ekstensi_didukung, pindai, FilterImpor, FilterUkuran, KondisiUkuran, OpsiImpor};
pub use kompres::{baca_ukuran, deteksi_format, kompres_satu, Galat, Hasil, Status};
pub use tujuan::{folder_keluaran, jalur_tujuan, menimpa_asli, periksa_tujuan, Bentrok, Pemeriksaan};
pub use opsi::*;
pub use pratinjau::{pratinjau, Pratinjau};
pub use visual::InfoVisual;
