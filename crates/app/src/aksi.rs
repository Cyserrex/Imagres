//! Aksi sesudah kompresi. Padanan `PostCompressionActions` (C++), dengan dua
//! pengaman tambahan: tidur/matikan selalu lewat hitung mundur 30 detik yang
//! bisa dibatalkan, dan eksekusinya lewat trait `Pelaksana` supaya bisa diuji
//! dengan tiruan (uji tidak pernah menidurkan/mematikan komputer sungguhan).

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

pub const DETIK_HITUNG_MUNDUR: u32 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AksiSelesai {
    #[default]
    Tidak,
    BukaFolder,
    Tutup,
    Tidur,
    Matikan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AksiDaya {
    Tidur,
    Matikan,
}

impl AksiSelesai {
    pub fn indeks(self) -> i32 {
        match self {
            AksiSelesai::Tidak => 0,
            AksiSelesai::BukaFolder => 1,
            AksiSelesai::Tutup => 2,
            AksiSelesai::Tidur => 3,
            AksiSelesai::Matikan => 4,
        }
    }

    pub fn dari_indeks(i: i32) -> Self {
        match i {
            1 => AksiSelesai::BukaFolder,
            2 => AksiSelesai::Tutup,
            3 => AksiSelesai::Tidur,
            4 => AksiSelesai::Matikan,
            _ => AksiSelesai::Tidak,
        }
    }

    pub fn aksi_daya(self) -> Option<AksiDaya> {
        match self {
            AksiSelesai::Tidur => Some(AksiDaya::Tidur),
            AksiSelesai::Matikan => Some(AksiDaya::Matikan),
            _ => None,
        }
    }
}

/// Apa yang harus dilakukan UI sesudah batch selesai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Langkah {
    Tidak,
    BukaFolder(PathBuf),
    Tutup,
    /// Tampilkan dialog hitung mundur; aksi baru jalan bila tidak dibatalkan.
    HitungMundur(AksiDaya),
}

/// Keputusan aksi. Batch yang dibatalkan pengguna atau tanpa satu pun berkas
/// yang diproses tidak memicu aksi apa pun.
pub fn putuskan(aksi: AksiSelesai, dibatalkan: bool, jumlah_diproses: usize, folder: Option<PathBuf>) -> Langkah {
    if dibatalkan || jumlah_diproses == 0 {
        return Langkah::Tidak;
    }
    match aksi {
        AksiSelesai::Tidak => Langkah::Tidak,
        AksiSelesai::BukaFolder => folder.map(Langkah::BukaFolder).unwrap_or(Langkah::Tidak),
        AksiSelesai::Tutup => Langkah::Tutup,
        AksiSelesai::Tidur => Langkah::HitungMundur(AksiDaya::Tidur),
        AksiSelesai::Matikan => Langkah::HitungMundur(AksiDaya::Matikan),
    }
}

/// Program + argumen untuk aksi daya di Windows (sama dengan Caesium).
pub fn perintah(aksi: AksiDaya) -> (&'static str, Vec<&'static str>) {
    match aksi {
        AksiDaya::Tidur => ("rundll32.exe", vec!["powrprof.dll,SetSuspendState", "0,1,0"]),
        AksiDaya::Matikan => ("shutdown.exe", vec!["/s", "/t", "0"]),
    }
}

pub trait Pelaksana {
    fn daya(&self, aksi: AksiDaya) -> io::Result<()>;
}

/// Pelaksana sungguhan. JANGAN dipakai di uji.
pub struct PelaksanaSistem;

impl Pelaksana for PelaksanaSistem {
    fn daya(&self, aksi: AksiDaya) -> io::Result<()> {
        let (program, argumen) = perintah(aksi);
        Command::new(program).args(argumen).spawn().map(|_| ())
    }
}

/// Hitung mundur sebelum aksi daya. `detak()` dipanggil tiap detik oleh Timer UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HitungMundur {
    pub aksi: AksiDaya,
    pub sisa: u32,
    selesai: bool,
}

impl HitungMundur {
    pub fn baru(aksi: AksiDaya) -> Self {
        Self { aksi, sisa: DETIK_HITUNG_MUNDUR, selesai: false }
    }

    /// Kurangi satu detik. Saat mencapai nol, aksi dijalankan TEPAT sekali.
    /// Mengembalikan true bila hitung mundur sudah berakhir.
    pub fn detak(&mut self, pelaksana: &dyn Pelaksana) -> io::Result<bool> {
        if self.selesai {
            return Ok(true);
        }
        self.sisa = self.sisa.saturating_sub(1);
        if self.sisa == 0 {
            self.selesai = true;
            pelaksana.daya(self.aksi)?;
            return Ok(true);
        }
        Ok(false)
    }
}

/// Folder untuk "buka folder keluaran": akar bersama folder semua hasil.
pub fn folder_hasil<P: AsRef<Path>>(hasil: &[P]) -> Option<PathBuf> {
    let induk: Vec<PathBuf> = hasil.iter().filter_map(|p| p.as_ref().parent().map(Path::to_path_buf)).collect();
    if induk.is_empty() {
        return None;
    }
    let akar = imagres_inti::akar_bersama(&induk);
    (!akar.as_os_str().is_empty()).then_some(akar)
}

#[cfg(test)]
mod uji {
    use super::*;
    use std::cell::RefCell;

    /// Tiruan: hanya mencatat, tidak pernah menjalankan perintah sistem.
    #[derive(Default)]
    struct Tiruan {
        panggilan: RefCell<Vec<AksiDaya>>,
    }

    impl Pelaksana for Tiruan {
        fn daya(&self, aksi: AksiDaya) -> io::Result<()> {
            self.panggilan.borrow_mut().push(aksi);
            Ok(())
        }
    }

    #[test]
    fn keputusan() {
        let f = Some(PathBuf::from(r"D:\hasil"));
        assert_eq!(putuskan(AksiSelesai::Matikan, true, 5, None), Langkah::Tidak);
        assert_eq!(putuskan(AksiSelesai::Matikan, false, 0, None), Langkah::Tidak);
        assert_eq!(putuskan(AksiSelesai::Matikan, false, 3, None), Langkah::HitungMundur(AksiDaya::Matikan));
        assert_eq!(putuskan(AksiSelesai::Tidur, false, 3, None), Langkah::HitungMundur(AksiDaya::Tidur));
        assert_eq!(putuskan(AksiSelesai::BukaFolder, false, 3, f.clone()), Langkah::BukaFolder(f.unwrap()));
        assert_eq!(putuskan(AksiSelesai::BukaFolder, false, 3, None), Langkah::Tidak);
        assert_eq!(putuskan(AksiSelesai::Tutup, false, 1, None), Langkah::Tutup);
        assert_eq!(putuskan(AksiSelesai::Tidak, false, 1, None), Langkah::Tidak);
        for i in 0..5 {
            assert_eq!(AksiSelesai::dari_indeks(i).indeks(), i);
        }
    }

    #[test]
    fn hitung_mundur_menjalankan_sekali_di_akhir() {
        let t = Tiruan::default();
        let mut h = HitungMundur::baru(AksiDaya::Matikan);
        for _ in 0..DETIK_HITUNG_MUNDUR - 1 {
            assert!(!h.detak(&t).unwrap());
        }
        assert!(t.panggilan.borrow().is_empty(), "belum boleh jalan sebelum 0");
        assert!(h.detak(&t).unwrap());
        assert!(h.detak(&t).unwrap());
        assert_eq!(*t.panggilan.borrow(), vec![AksiDaya::Matikan]);
    }

    #[test]
    fn hitung_mundur_dibatalkan_tidak_menjalankan() {
        // Pembatalan = UI berhenti memanggil detak() dan membuang objeknya.
        let t = Tiruan::default();
        let mut h = HitungMundur::baru(AksiDaya::Tidur);
        for _ in 0..10 {
            h.detak(&t).unwrap();
        }
        drop(h);
        assert!(t.panggilan.borrow().is_empty());
    }

    #[test]
    fn perintah_windows() {
        assert_eq!(perintah(AksiDaya::Matikan).0, "shutdown.exe");
        assert!(perintah(AksiDaya::Matikan).1.contains(&"/s"));
        assert_eq!(perintah(AksiDaya::Tidur).0, "rundll32.exe");
    }

    #[test]
    fn folder_hasil_bersama() {
        let h = [r"D:\out\a\1.jpg", r"D:\out\b\2.jpg"];
        assert_eq!(folder_hasil(&h), Some(PathBuf::from(r"D:\out")));
        assert_eq!(folder_hasil::<&str>(&[]), None);
    }
}
