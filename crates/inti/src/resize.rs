//! Hitung dimensi target. Port langsung `cResize` (src/utils/Utils.cpp) supaya
//! hasilnya sama persis dengan Caesium 2.8.5, termasuk kasus tepinya.
//!
//! Hasil `(lebar, tinggi)`; angka 0 berarti "ikuti rasio" bagi libcaesium.

use crate::opsi::{OpsiResize, Resize};

/// Ukuran gambar masukan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UkuranAsli {
    /// Lebar x tinggi piksel seperti tersimpan di berkas (tanpa rotasi EXIF).
    pub lebar: u32,
    pub tinggi: u32,
    /// EXIF orientation 5..=8: gambar tampil terputar 90 derajat.
    pub terputar_metadata: bool,
}

impl UkuranAsli {
    /// Ukuran seperti yang dilihat pengguna (sumbu ditukar bila terputar).
    pub fn tampak(&self) -> (u32, u32) {
        if self.terputar_metadata {
            (self.tinggi, self.lebar)
        } else {
            (self.lebar, self.tinggi)
        }
    }
}

pub fn hitung(asli: UkuranAsli, opsi: OpsiResize, pertahankan_metadata: bool) -> (u32, u32) {
    let jangan_perbesar = opsi.jangan_perbesar;
    let tetap = matches!(opsi.mode, Resize::LebarTetap(_) | Resize::TinggiTetap(_));

    // C++: hanya mode lebar/tinggi tetap + keep metadata yang membaca ukuran
    // sesudah rotasi EXIF (getSizeWithMetadata).
    let (ow, oh, terputar) = if pertahankan_metadata && tetap {
        let (w, h) = asli.tampak();
        (w, h, asli.terputar_metadata)
    } else {
        (asli.lebar, asli.tinggi, false)
    };

    match opsi.mode {
        Resize::Dimensi { lebar, tinggi } => {
            if jangan_perbesar && (lebar >= ow || tinggi >= oh) {
                return (ow, oh);
            }
            (lebar, tinggi)
        }
        Resize::Persen { lebar, tinggi } => {
            if jangan_perbesar && (lebar >= 100 || tinggi >= 100) {
                return (ow, oh);
            }
            let w = (ow as f64 * lebar as f64 / 100.0).round() as u32;
            let h = (oh as f64 * tinggi as f64 / 100.0).round() as u32;
            (w, h)
        }
        Resize::LebarTetap(lebar) => {
            if jangan_perbesar && lebar > ow {
                return if pertahankan_metadata { (0, 0) } else { (ow, oh) };
            }
            if terputar && pertahankan_metadata {
                return (0, lebar);
            }
            (lebar, 0)
        }
        Resize::TinggiTetap(tinggi) => {
            if jangan_perbesar && tinggi > oh {
                return if pertahankan_metadata { (0, 0) } else { (ow, oh) };
            }
            if terputar && pertahankan_metadata {
                return (tinggi, 0);
            }
            (0, tinggi)
        }
        Resize::SisiPanjang(sisi) | Resize::SisiPendek(sisi) => {
            let panjang = matches!(opsi.mode, Resize::SisiPanjang(_));
            let pakai_lebar = (panjang && ow >= oh) || (!panjang && ow <= oh);
            if pakai_lebar {
                if jangan_perbesar && ow <= sisi {
                    return (ow, oh);
                }
                (sisi, 0)
            } else {
                if jangan_perbesar && oh <= sisi {
                    return (ow, oh);
                }
                (0, sisi)
            }
        }
    }
}

/// Parameter lebar/tinggi untuk libcaesium: (0, 0) bila hasil sama dengan
/// ukuran asli (tidak perlu resize), sama seperti `CImage::getCSParameters`.
pub fn untuk_libcaesium(asli: UkuranAsli, opsi: OpsiResize, pertahankan_metadata: bool) -> (u32, u32) {
    let (w, h) = hitung(asli, opsi, pertahankan_metadata);
    if w == asli.lebar && h == asli.tinggi {
        (0, 0)
    } else {
        (w, h)
    }
}

#[cfg(test)]
mod uji {
    use super::*;

    fn asli(w: u32, h: u32) -> UkuranAsli {
        UkuranAsli { lebar: w, tinggi: h, terputar_metadata: false }
    }

    fn r(mode: Resize, jangan_perbesar: bool) -> OpsiResize {
        OpsiResize { mode, jangan_perbesar }
    }

    #[test]
    fn dimensi() {
        let a = asli(4000, 3000);
        assert_eq!(hitung(a, r(Resize::Dimensi { lebar: 800, tinggi: 600 }, false), false), (800, 600));
        // jangan perbesar: salah satu sumbu >= asli -> kembalikan asli
        assert_eq!(hitung(a, r(Resize::Dimensi { lebar: 5000, tinggi: 600 }, true), false), (4000, 3000));
    }

    #[test]
    fn persen_dibulatkan() {
        let a = asli(1001, 333);
        assert_eq!(hitung(a, r(Resize::Persen { lebar: 50, tinggi: 50 }, false), false), (501, 167));
        assert_eq!(hitung(a, r(Resize::Persen { lebar: 100, tinggi: 50 }, true), false), (1001, 333));
    }

    #[test]
    fn sisi_panjang_dan_pendek() {
        let lanskap = asli(4000, 3000);
        assert_eq!(hitung(lanskap, r(Resize::SisiPanjang(1000), false), false), (1000, 0));
        assert_eq!(hitung(lanskap, r(Resize::SisiPendek(1000), false), false), (0, 1000));
        let potret = asli(3000, 4000);
        assert_eq!(hitung(potret, r(Resize::SisiPanjang(1000), false), false), (0, 1000));
        assert_eq!(hitung(potret, r(Resize::SisiPendek(1000), false), false), (1000, 0));
        assert_eq!(hitung(asli(800, 600), r(Resize::SisiPanjang(1000), true), false), (800, 600));
    }

    #[test]
    fn lebar_tetap_dengan_rotasi_exif() {
        // Disimpan 4000x3000 tapi EXIF memutar -> tampak 3000x4000.
        let a = UkuranAsli { lebar: 4000, tinggi: 3000, terputar_metadata: true };
        assert_eq!(hitung(a, r(Resize::LebarTetap(1000), false), true), (0, 1000));
        assert_eq!(hitung(a, r(Resize::LebarTetap(1000), false), false), (1000, 0));
        // jangan perbesar + metadata: 3500 > lebar tampak 3000 -> (0,0)
        assert_eq!(hitung(a, r(Resize::LebarTetap(3500), true), true), (0, 0));
        assert_eq!(hitung(a, r(Resize::TinggiTetap(500), false), true), (500, 0));
    }

    #[test]
    fn tanpa_perubahan_jadi_nol() {
        let a = asli(800, 600);
        assert_eq!(untuk_libcaesium(a, r(Resize::SisiPanjang(1000), true), false), (0, 0));
        assert_eq!(untuk_libcaesium(a, r(Resize::SisiPanjang(400), true), false), (400, 0));
    }
}
