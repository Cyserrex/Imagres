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

/// BEDA dari C++: semua mode dihitung dalam ukuran TAMPAK, yaitu yang dilihat
/// pengguna. C++ mencampur ukuran tersimpan dan tampak, sehingga foto HP potret
/// salah sisi ("long edge") atau gepeng ("percent" tak terpengaruh di sana,
/// tetapi libcaesium 0.21 menukar sumbunya sekali lagi).
pub fn hitung(asli: UkuranAsli, opsi: OpsiResize) -> (u32, u32) {
    let (ow, oh) = asli.tampak();
    let jangan = opsi.jangan_perbesar;
    match opsi.mode {
        Resize::Dimensi { lebar, tinggi } if jangan && (lebar >= ow || tinggi >= oh) => (ow, oh),
        Resize::Dimensi { lebar, tinggi } => (lebar, tinggi),
        Resize::Persen { lebar, tinggi } if jangan && (lebar >= 100 || tinggi >= 100) => (ow, oh),
        Resize::Persen { lebar, tinggi } => {
            let k = |n: u32, p: u32| (n as f64 * p as f64 / 100.0).round() as u32;
            (k(ow, lebar), k(oh, tinggi))
        }
        Resize::LebarTetap(l) if jangan && l > ow => (ow, oh),
        Resize::LebarTetap(l) => (l, 0),
        Resize::TinggiTetap(t) if jangan && t > oh => (ow, oh),
        Resize::TinggiTetap(t) => (0, t),
        Resize::SisiPanjang(s) | Resize::SisiPendek(s) => {
            let panjang = matches!(opsi.mode, Resize::SisiPanjang(_));
            let pakai_lebar = if panjang { ow >= oh } else { ow <= oh };
            match (pakai_lebar, jangan) {
                (true, true) if ow <= s => (ow, oh),
                (false, true) if oh <= s => (ow, oh),
                (true, _) => (s, 0),
                (false, _) => (0, s),
            }
        }
    }
}

/// Ukuran tampak untuk mesin: (0, 0) bila hasil sama dengan aslinya.
pub fn untuk_libcaesium(asli: UkuranAsli, opsi: OpsiResize) -> (u32, u32) {
    let h = hitung(asli, opsi);
    if h == asli.tampak() {
        (0, 0)
    } else {
        h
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
        assert_eq!(hitung(a, r(Resize::Dimensi { lebar: 800, tinggi: 600 }, false)), (800, 600));
        // jangan perbesar: salah satu sumbu >= asli -> kembalikan asli
        assert_eq!(hitung(a, r(Resize::Dimensi { lebar: 5000, tinggi: 600 }, true)), (4000, 3000));
    }

    #[test]
    fn persen_dibulatkan() {
        let a = asli(1001, 333);
        assert_eq!(hitung(a, r(Resize::Persen { lebar: 50, tinggi: 50 }, false)), (501, 167));
        assert_eq!(hitung(a, r(Resize::Persen { lebar: 100, tinggi: 50 }, true)), (1001, 333));
    }

    #[test]
    fn sisi_panjang_dan_pendek() {
        let lanskap = asli(4000, 3000);
        assert_eq!(hitung(lanskap, r(Resize::SisiPanjang(1000), false)), (1000, 0));
        assert_eq!(hitung(lanskap, r(Resize::SisiPendek(1000), false)), (0, 1000));
        let potret = asli(3000, 4000);
        assert_eq!(hitung(potret, r(Resize::SisiPanjang(1000), false)), (0, 1000));
        assert_eq!(hitung(potret, r(Resize::SisiPendek(1000), false)), (1000, 0));
        assert_eq!(hitung(asli(800, 600), r(Resize::SisiPanjang(1000), true)), (800, 600));
    }

    #[test]
    fn foto_potret_dihitung_dari_ukuran_tampak() {
        // Disimpan 4000x3000, EXIF memutar -> tampak 3000x4000.
        let a = UkuranAsli { lebar: 4000, tinggi: 3000, terputar_metadata: true };
        assert_eq!(hitung(a, r(Resize::LebarTetap(1000), false)), (1000, 0));
        assert_eq!(hitung(a, r(Resize::SisiPanjang(1000), false)), (0, 1000));
        assert_eq!(hitung(a, r(Resize::Persen { lebar: 50, tinggi: 50 }, false)), (1500, 2000));
        assert_eq!(untuk_libcaesium(a, r(Resize::LebarTetap(3500), true)), (0, 0));
    }

    #[test]
    fn tanpa_perubahan_jadi_nol() {
        let a = asli(800, 600);
        assert_eq!(untuk_libcaesium(a, r(Resize::SisiPanjang(1000), true)), (0, 0));
        assert_eq!(untuk_libcaesium(a, r(Resize::SisiPanjang(400), true)), (400, 0));
    }
}
