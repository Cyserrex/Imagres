//! Jalur hasil setiap berkas dan pemeriksaan bentrok sebelum batch berjalan.
//!
//! Penulisan per berkas sudah aman (temp lalu rename), tetapi itu tidak
//! melindungi dua berkas yang menuju jalur yang SAMA: hasil kedua menimpa yang
//! pertama, lalu kedua berkas asli dipindah/dihapus. Pemeriksaan di sini
//! menemukan bentrok itu sebelum ada yang ditulis.
//!
//! Jalur dibandingkan lewat "kunci": folder yang ada di-canonicalize (drive
//! yang di-map, subst, junction, nama 8.3, `D:/x` vs `D:\x`), sisanya ditambah
//! apa adanya, lalu semuanya huruf kecil (Windows tak peka huruf besar).

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf, Prefix};

use crate::opsi::{FormatKeluaran, Opsi};

/// Nama berkas hasil: `stem + akhiran + .ekstensi`.
pub(crate) fn gabung_nama(stem: &str, akhiran: &str, ekstensi: &str) -> String {
    if ekstensi.is_empty() {
        format!("{stem}{akhiran}")
    } else {
        format!("{stem}{akhiran}.{ekstensi}")
    }
}

fn stem(masukan: &Path) -> String {
    masukan.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn ekstensi_asli(masukan: &Path) -> String {
    masukan.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Nama hasil normal (ekstensi format keluaran).
pub(crate) fn nama_hasil(masukan: &Path, opsi: &Opsi) -> String {
    let ekstensi = opsi.format.ekstensi().map(str::to_owned).unwrap_or_else(|| ekstensi_asli(masukan));
    gabung_nama(&stem(masukan), &opsi.akhiran, &ekstensi)
}

/// Nama salinan berkas asli bila hasil konversi tidak lebih kecil (ekstensi asli).
pub(crate) fn nama_cadangan(masukan: &Path, opsi: &Opsi) -> String {
    gabung_nama(&stem(masukan), &opsi.akhiran, &ekstensi_asli(masukan))
}

/// Folder tujuan untuk satu masukan.
pub fn folder_keluaran(masukan: &Path, opsi: &Opsi) -> PathBuf {
    let induk = masukan.parent().map(Path::to_path_buf).unwrap_or_default();
    if opsi.folder_sama_dengan_masukan {
        return induk;
    }
    if opsi.pertahankan_struktur {
        // BEDA: C++ memotong string sepanjang basePath tanpa memeriksa awalan.
        // Di sini hanya kalau induk memang di bawah folder dasar.
        let relatif = if opsi.folder_dasar.as_os_str().is_empty() {
            // Masukan dari beberapa drive tidak punya akar bersama. Tanpa ini
            // `strip_prefix("")` mengembalikan jalur absolut dan `join` membuang
            // folder keluaran: hasil mendarat di samping berkas asli.
            Some(tanpa_akar(&induk))
        } else {
            lepas_awalan(&induk, &opsi.folder_dasar)
        };
        if let Some(r) = relatif {
            return opsi.folder_keluaran.join(r);
        }
    }
    opsi.folder_keluaran.clone()
}

/// Jalur hasil yang akan ditulis `kompres_satu` bila hasilnya dipakai.
pub fn jalur_tujuan(masukan: &Path, opsi: &Opsi) -> PathBuf {
    folder_keluaran(masukan, opsi).join(nama_hasil(masukan, opsi))
}

/// Semua jalur yang mungkin ditulis untuk `masukan`: hasil normal, ditambah
/// salinan asli berekstensi asli bila formatnya dikonversi.
fn semua_tujuan(masukan: &Path, opsi: &Opsi) -> Vec<PathBuf> {
    let folder = folder_keluaran(masukan, opsi);
    let mut v = vec![folder.join(nama_hasil(masukan, opsi))];
    let konversi = opsi.format != FormatKeluaran::SamaDenganMasukan && format_dari_ekstensi(masukan) != Some(opsi.format);
    if konversi {
        let cadangan = folder.join(nama_cadangan(masukan, opsi));
        if cadangan != v[0] {
            v.push(cadangan);
        }
    }
    v
}

fn format_dari_ekstensi(jalur: &Path) -> Option<FormatKeluaran> {
    let e = jalur.extension()?.to_string_lossy().to_lowercase();
    Some(match e.as_str() {
        "jpg" | "jpeg" => FormatKeluaran::Jpeg,
        "png" => FormatKeluaran::Png,
        "webp" => FormatKeluaran::WebP,
        "tif" | "tiff" => FormatKeluaran::Tiff,
        _ => return None,
    })
}

/// Komponen biasa saja: hasil `join` tidak pernah bisa keluar dari folder keluaran.
fn hanya_nama<'a>(komponen: impl Iterator<Item = Component<'a>>) -> PathBuf {
    komponen.filter(|k| matches!(k, Component::Normal(_))).collect()
}

/// `C:\foto\2025` -> `C\foto\2025`; `\\nas\share\x` -> `nas\share\x`.
fn tanpa_akar(jalur: &Path) -> PathBuf {
    let mut hasil = PathBuf::new();
    for k in jalur.components() {
        match k {
            Component::Prefix(p) => match p.kind() {
                Prefix::Disk(d) | Prefix::VerbatimDisk(d) => hasil.push((d as char).to_ascii_uppercase().to_string()),
                Prefix::UNC(s, b) | Prefix::VerbatimUNC(s, b) => {
                    hasil.push(s);
                    hasil.push(b);
                }
                _ => {}
            },
            Component::Normal(n) => hasil.push(n),
            _ => {}
        }
    }
    hasil
}

/// `strip_prefix` yang tak peka huruf besar (sama dengan `akar_bersama`):
/// `d:\photos\b` tetap dianggap di bawah `D:\Photos`.
fn lepas_awalan(jalur: &Path, dasar: &Path) -> Option<PathBuf> {
    let mut sisa = jalur.components();
    for d in dasar.components() {
        let j = sisa.next()?;
        if !j.as_os_str().eq_ignore_ascii_case(d.as_os_str()) {
            return None;
        }
    }
    Some(hanya_nama(sisa))
}

// ---------------------------------------------------------------------------
// Kunci jalur

/// Kunci pembanding jalur, dengan cache per folder (canonicalize membuka
/// handle berkas, jadi satu kali per folder saja).
#[derive(Default)]
pub(crate) struct Kunci {
    folder: HashMap<PathBuf, String>,
}

impl Kunci {
    pub fn folder(&mut self, folder: &Path) -> String {
        if let Some(k) = self.folder.get(folder) {
            return k.clone();
        }
        let k = kunci_folder(folder);
        self.folder.insert(folder.to_path_buf(), k.clone());
        k
    }

    pub fn berkas(&mut self, jalur: &Path) -> String {
        let nama = jalur.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let folder = jalur.parent().map(|p| self.folder(p)).unwrap_or_default();
        format!("{folder}\\{nama}")
    }
}

fn kunci_folder(folder: &Path) -> String {
    // absolute() juga merapikan `/`, `.` dan titik/spasi di ujung nama.
    let mutlak = std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf());
    let mut sisa: Vec<OsString> = Vec::new();
    let mut kini: &Path = &mutlak;
    loop {
        if let Ok(asli) = fs::canonicalize(kini) {
            let mut jalur = asli;
            for s in sisa.iter().rev() {
                jalur.push(s);
            }
            return rapikan(&jalur);
        }
        match (kini.parent(), kini.file_name()) {
            (Some(induk), Some(nama)) => {
                sisa.push(nama.to_os_string());
                kini = induk;
            }
            _ => return rapikan(&mutlak),
        }
    }
}

/// Buang awalan `\\?\` dari hasil canonicalize, garis miring di ujung, huruf kecil.
fn rapikan(jalur: &Path) -> String {
    let s = jalur.to_string_lossy();
    let s = if let Some(r) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{r}")
    } else if let Some(r) = s.strip_prefix(r"\\?\") {
        r.to_owned()
    } else {
        s.into_owned()
    };
    s.trim_end_matches(['\\', '/']).to_lowercase()
}

/// Dua jalur menunjuk berkas yang sama (berkasnya boleh belum ada).
pub(crate) fn sama_berkas(a: &Path, b: &Path) -> bool {
    let mut k = Kunci::default();
    k.berkas(a) == k.berkas(b)
}

/// Dua jalur menunjuk folder yang sama.
pub(crate) fn sama_folder(a: &Path, b: &Path) -> bool {
    let mut k = Kunci::default();
    k.folder(a) == k.folder(b)
}

/// Apakah hasil `masukan` akan menimpa berkas `masukan` itu sendiri.
pub fn menimpa_asli(masukan: &Path, opsi: &Opsi) -> bool {
    sama_berkas(&jalur_tujuan(masukan, opsi), masukan)
}

// ---------------------------------------------------------------------------
// Pemeriksaan batch

/// Alasan satu berkas tidak boleh dikerjakan dalam batch ini.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bentrok {
    /// Berkas `lain` di batch yang sama akan ditulis ke `tujuan` juga.
    TujuanSama { tujuan: PathBuf, lain: PathBuf },
    /// Hasilnya akan menimpa `tujuan`, yang juga berkas masukan di batch ini.
    MenimpaMasukan { tujuan: PathBuf },
}

impl Bentrok {
    /// Pesan untuk pengguna (awalannya dari `pesan`, supaya UI bisa menerjemahkan).
    pub fn pesan(&self) -> String {
        match self {
            Bentrok::TujuanSama { tujuan, .. } => format!("{}: {}", crate::pesan::BENTROK_TUJUAN, tujuan.display()),
            Bentrok::MenimpaMasukan { tujuan } => format!("{}: {}", crate::pesan::BENTROK_MASUKAN, tujuan.display()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pemeriksaan {
    /// Sejajar dengan berkas masukan: `Some` = berkas itu tidak boleh dikerjakan.
    pub bentrok: Vec<Option<Bentrok>>,
    /// Indeks berkas yang hasilnya menimpa berkas aslinya sendiri.
    pub menimpa_asli: Vec<usize>,
}

impl Pemeriksaan {
    pub fn ada_bentrok(&self) -> bool {
        self.bentrok.iter().any(Option::is_some)
    }
}

/// Periksa jalur tujuan semua berkas sebelum batch berjalan. Berkas yang
/// bentrok tidak dikerjakan sama sekali (berkas aslinya tidak disentuh).
pub fn periksa_tujuan(berkas: &[PathBuf], opsi: &Opsi) -> Pemeriksaan {
    let mut k = Kunci::default();
    let kunci_masukan: Vec<String> = berkas.iter().map(|b| k.berkas(b)).collect();
    let mut masukan_ke_indeks: HashMap<&str, usize> = HashMap::new();
    for (i, kunci) in kunci_masukan.iter().enumerate() {
        masukan_ke_indeks.entry(kunci.as_str()).or_insert(i);
    }

    let mut hasil = Pemeriksaan { bentrok: vec![None; berkas.len()], menimpa_asli: Vec::new() };
    // kunci tujuan -> (indeks masukan, jalur tujuan)
    let mut penulis: HashMap<String, Vec<(usize, PathBuf)>> = HashMap::new();
    let mut tujuan_per_berkas: Vec<Vec<(String, PathBuf)>> = Vec::with_capacity(berkas.len());
    for (i, b) in berkas.iter().enumerate() {
        let mut milik = Vec::new();
        for (n, t) in semua_tujuan(b, opsi).into_iter().enumerate() {
            let kunci = k.berkas(&t);
            if kunci == kunci_masukan[i] {
                // Menimpa dirinya sendiri: urusan izin --overwrite, bukan bentrok.
                if n == 0 {
                    hasil.menimpa_asli.push(i);
                }
                continue;
            }
            let daftar = penulis.entry(kunci.clone()).or_default();
            if daftar.last().map(|(j, _)| *j) != Some(i) {
                daftar.push((i, t.clone()));
            }
            milik.push((kunci, t));
        }
        tujuan_per_berkas.push(milik);
    }

    for daftar in penulis.values().filter(|d| d.len() > 1) {
        for (i, tujuan) in daftar {
            let lain = daftar.iter().find(|(j, _)| j != i).map(|(j, _)| berkas[*j].clone()).unwrap_or_default();
            hasil.bentrok[*i].get_or_insert_with(|| Bentrok::TujuanSama { tujuan: tujuan.clone(), lain });
        }
    }
    for (i, milik) in tujuan_per_berkas.iter().enumerate() {
        for (kunci, tujuan) in milik {
            if masukan_ke_indeks.get(kunci.as_str()).is_some_and(|j| *j != i) {
                hasil.bentrok[i].get_or_insert_with(|| Bentrok::MenimpaMasukan { tujuan: tujuan.clone() });
            }
        }
    }
    hasil
}

#[cfg(test)]
mod uji {
    use super::*;

    fn opsi_ke(folder: &str) -> Opsi {
        Opsi { folder_keluaran: PathBuf::from(folder), ..Opsi::default() }
    }

    fn jalur(v: &[&str]) -> Vec<PathBuf> {
        v.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn nama_sama_dari_dua_folder_bentrok() {
        let b = jalur(&[r"D:\a\foto.jpg", r"D:\b\foto.jpg", r"D:\b\lain.jpg"]);
        let p = periksa_tujuan(&b, &opsi_ke(r"D:\hasil"));
        assert!(matches!(&p.bentrok[0], Some(Bentrok::TujuanSama { lain, .. }) if lain == &b[1]));
        assert!(matches!(&p.bentrok[1], Some(Bentrok::TujuanSama { lain, .. }) if lain == &b[0]));
        assert_eq!(p.bentrok[2], None);

        // Struktur dipertahankan: tidak bentrok lagi.
        let struktur = Opsi { pertahankan_struktur: true, folder_dasar: r"D:\".into(), ..opsi_ke(r"D:\hasil") };
        assert!(!periksa_tujuan(&b, &struktur).ada_bentrok());
    }

    #[test]
    fn konversi_dua_format_ke_satu_nama_bentrok() {
        let b = jalur(&[r"D:\x\a.png", r"D:\x\a.jpg"]);
        let webp = Opsi { format: FormatKeluaran::WebP, ..opsi_ke(r"D:\hasil") };
        let p = periksa_tujuan(&b, &webp);
        assert!(p.bentrok.iter().all(Option::is_some), "{p:?}");
        // Tanpa konversi nama hasilnya berbeda.
        assert!(!periksa_tujuan(&b, &opsi_ke(r"D:\hasil")).ada_bentrok());
    }

    #[test]
    fn hasil_menimpa_berkas_lain_di_batch() {
        // Folder hasil dari jalan sebelumnya ikut diimpor ulang.
        let opsi = Opsi { folder_sama_dengan_masukan: true, akhiran: "_compressed".into(), ..Opsi::default() };
        let b = jalur(&[r"D:\x\foto.jpg", r"D:\x\foto_compressed.jpg"]);
        let p = periksa_tujuan(&b, &opsi);
        assert!(matches!(&p.bentrok[0], Some(Bentrok::MenimpaMasukan { .. })), "{p:?}");
        assert_eq!(p.bentrok[1], None);
    }

    #[test]
    fn menimpa_diri_sendiri_bukan_bentrok() {
        let opsi = Opsi { folder_sama_dengan_masukan: true, ..Opsi::default() };
        let b = jalur(&[r"D:\x\a.jpg", r"D:\x\b.jpg"]);
        let p = periksa_tujuan(&b, &opsi);
        assert!(!p.ada_bentrok());
        assert_eq!(p.menimpa_asli, vec![0, 1]);

        // Konversi: hasil a.png (a.jpg) menimpa a.jpg yang juga masukan, jadi
        // a.png tidak dikerjakan; a.jpg hanya menimpa dirinya sendiri.
        let jpg = Opsi { format: FormatKeluaran::Jpeg, ..opsi };
        let p = periksa_tujuan(&jalur(&[r"D:\x\a.png", r"D:\x\a.jpg"]), &jpg);
        assert!(matches!(&p.bentrok[0], Some(Bentrok::MenimpaMasukan { .. })), "{p:?}");
        assert_eq!(p.bentrok[1], None);
        assert_eq!(p.menimpa_asli, vec![1]);
    }

    #[test]
    fn kunci_tak_peka_huruf_dan_garis_miring() {
        let opsi = opsi_ke("d:/FOTO/");
        assert!(menimpa_asli(Path::new(r"D:\foto\a.jpg"), &opsi));
        assert!(menimpa_asli(Path::new(r"D:\foto\a.jpg"), &opsi_ke(r"D:\foto\.")));
        assert!(!menimpa_asli(Path::new(r"D:\foto\sub\a.jpg"), &opsi));
        // a.jpeg -> a.jpg: bukan berkas asli itu sendiri.
        let jpg = Opsi { format: FormatKeluaran::Jpeg, ..opsi_ke(r"D:\foto") };
        assert!(!menimpa_asli(Path::new(r"D:\foto\a.jpeg"), &jpg));
    }

    #[test]
    fn kunci_bentuk_lain_folder_yang_sama() {
        let d = tempfile::tempdir().unwrap();
        let nyata = d.path().join("Nyata");
        fs::create_dir_all(&nyata).unwrap();
        // Bentuk lain dari folder yang sama: huruf berbeda, `.` dan `..`.
        let lain = d.path().join("nyata").join("..").join("NYATA").join(".");
        assert!(sama_folder(&nyata, &lain));
        assert!(sama_berkas(&nyata.join("a.jpg"), &lain.join("A.JPG")));
        assert!(!sama_berkas(&nyata.join("a.jpg"), &nyata.join("b.jpg")));
    }

    #[test]
    fn struktur_lintas_drive_tetap_di_folder_keluaran() {
        let opsi = Opsi { pertahankan_struktur: true, ..opsi_ke(r"E:\hasil") };
        assert_eq!(folder_keluaran(Path::new(r"C:\pics\a.jpg"), &opsi), PathBuf::from(r"E:\hasil\C\pics"));
        assert_eq!(folder_keluaran(Path::new(r"D:\pics\2025\a.jpg"), &opsi), PathBuf::from(r"E:\hasil\D\pics\2025"));
        assert_eq!(
            folder_keluaran(Path::new(r"\\nas\foto\x\a.jpg"), &opsi),
            PathBuf::from(r"E:\hasil\nas\foto\x")
        );
    }

    #[test]
    fn struktur_tak_peka_huruf_besar() {
        let opsi = Opsi { pertahankan_struktur: true, folder_dasar: r"D:\Photos".into(), ..opsi_ke(r"E:\hasil") };
        assert_eq!(folder_keluaran(Path::new(r"d:\photos\b\a.jpg"), &opsi), PathBuf::from(r"E:\hasil\b"));
        assert_eq!(folder_keluaran(Path::new(r"D:\Photos\a.jpg"), &opsi), PathBuf::from(r"E:\hasil"));
        // Di luar folder dasar: datar di folder keluaran.
        assert_eq!(folder_keluaran(Path::new(r"D:\lain\a.jpg"), &opsi), PathBuf::from(r"E:\hasil"));
    }
}
