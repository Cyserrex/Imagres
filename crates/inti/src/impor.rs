//! Mengumpulkan berkas gambar dari daftar berkas/folder. Port `Importer`
//! (src/services/Importer.cpp) + filter dari dialog "Advanced import".

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::kompres::{galat, Galat};

/// Ekstensi yang dikenali saat memindai folder (tak peka huruf besar).
pub const EKSTENSI_DIDUKUNG: [&str; 6] = ["jpg", "jpeg", "png", "webp", "tif", "tiff"];

pub fn ekstensi_didukung(jalur: &Path) -> bool {
    jalur
        .extension()
        .map(|e| EKSTENSI_DIDUKUNG.iter().any(|d| e.eq_ignore_ascii_case(d)))
        .unwrap_or(false)
}

/// Kondisi filter ukuran: berkas yang MEMENUHI kondisi ini DILEWATI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KondisiUkuran {
    LebihBesarDari,
    SamaDengan,
    LebihKecilDari,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterUkuran {
    pub kondisi: KondisiUkuran,
    pub batas_byte: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilterImpor {
    /// Lewati berkas menurut ukuran.
    pub ukuran: Option<FilterUkuran>,
    /// Hanya ambil berkas yang NAMANYA cocok dengan regex ini.
    pub regex_nama: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct OpsiImpor {
    pub subfolder: bool,
    pub filter: FilterImpor,
    /// C++: filter hanya berlaku untuk isi folder, bukan berkas yang dipilih/diseret
    /// langsung. `true` = filter juga berlaku untuk berkas langsung.
    pub filter_berkas_langsung: bool,
}

struct FilterSiap {
    ukuran: Option<FilterUkuran>,
    regex: Option<Regex>,
}

impl FilterSiap {
    fn lolos(&self, jalur: &Path) -> bool {
        if let Some(f) = &self.ukuran {
            let Ok(meta) = fs::metadata(jalur) else { return false };
            let u = meta.len();
            let lewati = match f.kondisi {
                KondisiUkuran::LebihBesarDari => u > f.batas_byte,
                KondisiUkuran::SamaDengan => u == f.batas_byte,
                KondisiUkuran::LebihKecilDari => u < f.batas_byte,
            };
            if lewati {
                return false;
            }
        }
        if let Some(r) = &self.regex {
            let nama = jalur.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
            if !r.is_match(&nama) {
                return false;
            }
        }
        true
    }
}

/// Validasi regex lebih awal (untuk umpan balik di UI).
pub fn cek_regex(pola: &str) -> Result<(), Galat> {
    Regex::new(pola).map(|_| ()).map_err(|e| galat(format!("Invalid regular expression: {e}")))
}

/// Kumpulkan berkas gambar dari `masukan` (berkas dan/atau folder). Urutan
/// mengikuti masukan, isi folder diurutkan per nama; duplikat dibuang.
pub fn pindai<P: AsRef<Path>>(masukan: &[P], opsi: &OpsiImpor) -> Result<Vec<PathBuf>, Galat> {
    let filter = FilterSiap {
        ukuran: opsi.filter.ukuran.clone(),
        regex: match opsi.filter.regex_nama.as_deref().filter(|s| !s.is_empty()) {
            Some(p) => Some(Regex::new(p).map_err(|e| galat(format!("Invalid regular expression: {e}")))?),
            None => None,
        },
    };
    let mut hasil = Vec::new();
    let mut sudah = HashSet::new();
    let mut tambah = |p: PathBuf, hasil: &mut Vec<PathBuf>| {
        let kunci = p.to_string_lossy().to_lowercase();
        if sudah.insert(kunci) {
            hasil.push(p);
        }
    };

    for m in masukan {
        let m = m.as_ref();
        if m.is_dir() {
            let mut isi = Vec::new();
            jelajah(m, opsi.subfolder, &mut isi);
            for p in isi.into_iter().filter(|p| filter.lolos(p)) {
                tambah(p, &mut hasil);
            }
        } else if m.is_file() && ekstensi_didukung(m) && (!opsi.filter_berkas_langsung || filter.lolos(m)) {
            tambah(m.to_path_buf(), &mut hasil);
        }
    }
    Ok(hasil)
}

/// Isi folder (rekursif bila diminta). Symlink/junction folder tidak diikuti
/// supaya tidak terjebak putaran.
fn jelajah(folder: &Path, rekursif: bool, keluar: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(folder) else { return };
    let mut entri: Vec<_> = rd.filter_map(Result::ok).collect();
    entri.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
    let mut subfolder = Vec::new();
    for e in entri {
        let Ok(tipe) = e.file_type() else { continue };
        let p = e.path();
        if tipe.is_file() && ekstensi_didukung(&p) {
            keluar.push(p);
        } else if tipe.is_dir() && rekursif {
            subfolder.push(p);
        }
    }
    for s in subfolder {
        jelajah(&s, true, keluar);
    }
}

#[cfg(test)]
mod uji {
    use super::*;

    fn buat(akar: &Path, rel: &str, isi: usize) -> PathBuf {
        let p = akar.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, vec![0u8; isi]).unwrap();
        p
    }

    #[test]
    fn pindai_folder_rekursif_dan_ekstensi() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path();
        buat(a, "b.JPG", 10);
        buat(a, "a.png", 10);
        buat(a, "catatan.txt", 10);
        buat(a, "sub/c.webp", 10);
        buat(a, "sub/dalam/d.tiff", 10);

        let datar = pindai(&[a], &OpsiImpor::default()).unwrap();
        let nama: Vec<_> = datar.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(nama, vec!["a.png", "b.JPG"]);

        let rekursif = pindai(&[a], &OpsiImpor { subfolder: true, ..Default::default() }).unwrap();
        assert_eq!(rekursif.len(), 4);
    }

    #[test]
    fn duplikat_dan_berkas_langsung() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path();
        let f = buat(a, "x.jpg", 10);
        buat(a, "y.txt", 10);
        let hasil = pindai(&[a.to_path_buf(), f.clone(), a.join("y.txt")], &OpsiImpor::default()).unwrap();
        assert_eq!(hasil, vec![f]);
    }

    #[test]
    fn filter_ukuran_dan_regex() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path();
        buat(a, "kecil.jpg", 100);
        buat(a, "besar.jpg", 5000);
        buat(a, "IMG_001.jpg", 5000);

        let opsi = OpsiImpor {
            filter: FilterImpor {
                ukuran: Some(FilterUkuran { kondisi: KondisiUkuran::LebihKecilDari, batas_byte: 1000 }),
                regex_nama: Some("^IMG_".into()),
            },
            ..Default::default()
        };
        let hasil = pindai(&[a], &opsi).unwrap();
        assert_eq!(hasil, vec![a.join("IMG_001.jpg")]);

        // Berkas langsung tidak kena filter (perilaku C++), kecuali diminta.
        let langsung = pindai(&[a.join("kecil.jpg")], &opsi).unwrap();
        assert_eq!(langsung.len(), 1);
        let ketat = OpsiImpor { filter_berkas_langsung: true, ..opsi };
        assert!(pindai(&[a.join("kecil.jpg")], &ketat).unwrap().is_empty());
    }

    #[test]
    fn regex_salah_ditolak() {
        assert!(cek_regex("[").is_err());
        let opsi = OpsiImpor { filter: FilterImpor { regex_nama: Some("(".into()), ..Default::default() }, ..Default::default() };
        assert!(pindai(&[Path::new(".")], &opsi).is_err());
    }
}
