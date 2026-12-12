//! Kompres banyak berkas paralel. Padanan `CImageTreeItem::performCompression`
//! (QtConcurrent::map) dengan pembatalan dan laporan kemajuan per berkas.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;

use crate::kompres::{kompres_satu_batal, Galat, Hasil};
use crate::opsi::Opsi;
use crate::tujuan::periksa_tujuan;

/// Hasil satu berkas dalam batch.
#[derive(Debug)]
pub enum HasilBatch {
    Selesai(Hasil),
    Gagal(Galat),
    /// Tidak dikerjakan karena dibatalkan sebelum giliran berkas ini.
    Dibatalkan,
}

/// Kompres `berkas` paralel. `kabar(indeks, &hasil)` dipanggil dari thread pekerja
/// begitu satu berkas selesai (urutan tidak dijamin). Set `batal` untuk berhenti:
/// berkas yang sedang diproses tetap diselesaikan, sisanya `Dibatalkan`.
pub fn kompres_banyak<F>(berkas: &[PathBuf], opsi: &Opsi, batal: &AtomicBool, kabar: F) -> Vec<HasilBatch>
where
    F: Fn(usize, &HasilBatch) + Sync,
{
    // Berkas yang jalur tujuannya bentrok tidak dikerjakan sama sekali: tanpa
    // ini hasil satu berkas menimpa hasil berkas lain, lalu kedua aslinya
    // dipindah/dihapus (lihat tujuan.rs).
    let pemeriksaan = periksa_tujuan(berkas, opsi);
    berkas
        .par_iter()
        .enumerate()
        .map(|(i, jalur)| {
            let hasil = if let Some(b) = &pemeriksaan.bentrok[i] {
                HasilBatch::Gagal(Galat(b.pesan()))
            } else if batal.load(Ordering::Relaxed) {
                HasilBatch::Dibatalkan
            } else {
                match kompres_satu_batal(jalur, opsi, batal) {
                    Ok(h) => HasilBatch::Selesai(h),
                    Err(_) if batal.load(Ordering::Relaxed) => HasilBatch::Dibatalkan,
                    Err(g) => HasilBatch::Gagal(g),
                }
            };
            kabar(i, &hasil);
            hasil
        })
        .collect()
}

/// Akar bersama sekumpulan folder. Padanan `Importer::getRootFolder`,
/// dipakai sebagai `Opsi::folder_dasar` untuk "pertahankan struktur".
pub fn akar_bersama<P: AsRef<Path>>(folder: &[P]) -> PathBuf {
    let mut iter = folder.iter();
    let Some(pertama) = iter.next() else {
        return PathBuf::new();
    };
    let mut akar: Vec<_> = pertama.as_ref().components().collect();
    for f in iter {
        let komponen: Vec<_> = f.as_ref().components().collect();
        let sama = akar
            .iter()
            .zip(&komponen)
            .take_while(|(a, b)| a.as_os_str().eq_ignore_ascii_case(b.as_os_str()))
            .count();
        akar.truncate(sama);
    }
    akar.iter().collect()
}

#[cfg(test)]
mod uji {
    use super::*;

    #[test]
    fn akar_bersama_folder() {
        let a = akar_bersama(&[r"D:\foto\2025\jan", r"D:\foto\2025\feb", r"d:\Foto\2024"]);
        assert_eq!(a, PathBuf::from(r"D:\foto"));
        assert_eq!(akar_bersama(&[r"D:\foto\a"]), PathBuf::from(r"D:\foto\a"));
        assert_eq!(akar_bersama(&[r"C:\a", r"D:\a"]), PathBuf::new());
    }
}
