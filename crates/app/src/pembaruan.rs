//! Jembatan ke pemeriksa pembaruan (crate `imagres_pembaruan`): cek rilis GitHub,
//! unduh installer, verifikasi SHA-256, jalankan installer. Semua fungsi memblok,
//! jadi panggil dari thread latar.

pub use imagres_pembaruan::{cek_pembaruan, jalankan_installer, unduh_installer, Rilis};
