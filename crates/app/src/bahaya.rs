//! Aturan konfirmasi untuk kombinasi opsi yang merusak berkas asli.
//!
//! - `TimpaAsli`: hasil akan ditulis ke jalur berkas asli (folder sama, tanpa
//!   akhiran, ekstensi sama). Jalur dibandingkan oleh inti setelah
//!   di-canonicalize, jadi folder keluaran yang diketik `D:/foto`, `D:\foto\.`
//!   atau lewat drive yang di-map tetap dikenali.
//! - `HapusAsli`: berkas asli dihapus permanen sesudah dikompres.
//!
//! Konfirmasi diminta pertama kali kombinasi itu dipakai; persetujuan disimpan
//! di pengaturan (`KonfirmasiDisetujui`) dan hilang bila pengaturan direset.

use std::path::PathBuf;

use imagres_inti::{periksa_tujuan, NasibAsli, Opsi};

use crate::pengaturan::KonfirmasiDisetujui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bahaya {
    TimpaAsli,
    HapusAsli,
}

/// Semua bahaya untuk batch ini (tanpa duplikat, urutan tetap).
pub fn periksa(opsi: &Opsi, berkas: &[PathBuf]) -> Vec<Bahaya> {
    let mut v = Vec::new();
    if !periksa_tujuan(berkas, opsi).menimpa_asli.is_empty() {
        v.push(Bahaya::TimpaAsli);
    }
    if opsi.nasib_asli == Some(NasibAsli::Hapus) && !berkas.is_empty() {
        v.push(Bahaya::HapusAsli);
    }
    v
}

/// Bahaya yang belum pernah disetujui.
pub fn perlu_konfirmasi(bahaya: &[Bahaya], sudah: &KonfirmasiDisetujui) -> Vec<Bahaya> {
    bahaya
        .iter()
        .copied()
        .filter(|b| match b {
            Bahaya::TimpaAsli => !sudah.timpa_asli,
            Bahaya::HapusAsli => !sudah.hapus_asli,
        })
        .collect()
}

pub fn setujui(bahaya: &[Bahaya], sudah: &mut KonfirmasiDisetujui) {
    for b in bahaya {
        match b {
            Bahaya::TimpaAsli => sudah.timpa_asli = true,
            Bahaya::HapusAsli => sudah.hapus_asli = true,
        }
    }
}

#[cfg(test)]
mod uji {
    use super::*;
    use imagres_inti::{menimpa_asli as akan_menimpa, FormatKeluaran};
    use std::path::Path;

    fn berkas() -> Vec<PathBuf> {
        vec![PathBuf::from(r"D:\foto\a.jpg"), PathBuf::from(r"D:\foto\sub\b.PNG")]
    }

    #[test]
    fn folder_sama_tanpa_akhiran_menimpa() {
        let opsi = Opsi { folder_sama_dengan_masukan: true, ..Opsi::default() };
        assert_eq!(periksa(&opsi, &berkas()), vec![Bahaya::TimpaAsli]);
    }

    #[test]
    fn akhiran_atau_konversi_tidak_menimpa() {
        let opsi = Opsi { folder_sama_dengan_masukan: true, akhiran: "_kecil".into(), ..Opsi::default() };
        assert!(periksa(&opsi, &berkas()).is_empty());
        let webp = Opsi { folder_sama_dengan_masukan: true, format: FormatKeluaran::WebP, ..Opsi::default() };
        assert!(periksa(&webp, &berkas()).is_empty());
        // Konversi ke PNG menimpa b.PNG (ekstensi sama tak peka huruf besar).
        let png = Opsi { folder_sama_dengan_masukan: true, format: FormatKeluaran::Png, ..Opsi::default() };
        assert_eq!(periksa(&png, &berkas()), vec![Bahaya::TimpaAsli]);
    }

    #[test]
    fn folder_keluaran_eksplisit_sama_dengan_folder_asli() {
        let opsi = Opsi { folder_keluaran: PathBuf::from(r"d:\FOTO\"), ..Opsi::default() };
        assert!(akan_menimpa(Path::new(r"D:\foto\a.jpg"), &opsi));
        assert!(!akan_menimpa(Path::new(r"D:\foto\sub\b.png"), &opsi));
        let lain = Opsi { folder_keluaran: PathBuf::from(r"D:\hasil"), ..Opsi::default() };
        assert!(periksa(&lain, &berkas()).is_empty());
    }

    #[test]
    fn hapus_asli_dan_persetujuan() {
        let opsi = Opsi {
            folder_sama_dengan_masukan: true,
            nasib_asli: Some(NasibAsli::Hapus),
            ..Opsi::default()
        };
        let b = periksa(&opsi, &berkas());
        assert_eq!(b, vec![Bahaya::TimpaAsli, Bahaya::HapusAsli]);

        let mut sudah = KonfirmasiDisetujui::default();
        assert_eq!(perlu_konfirmasi(&b, &sudah), b);
        setujui(&[Bahaya::TimpaAsli], &mut sudah);
        assert_eq!(perlu_konfirmasi(&b, &sudah), vec![Bahaya::HapusAsli]);
        setujui(&b, &mut sudah);
        assert!(perlu_konfirmasi(&b, &sudah).is_empty());

        // Ke Recycle Bin bukan kombinasi yang perlu konfirmasi.
        let sampah = Opsi { nasib_asli: Some(NasibAsli::KeSampah), folder_keluaran: r"D:\x".into(), ..Opsi::default() };
        assert!(periksa(&sampah, &berkas()).is_empty());
        assert!(periksa(&opsi, &[]).is_empty());
    }
}
