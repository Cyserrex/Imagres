//! Pengaturan tersimpan: `%APPDATA%\Imagres\pengaturan.json`.
//!
//! Pembacaan dibuat lunak: kolom yang hilang atau tidak dikenal memakai nilai
//! bawaan per kolom (bukan seluruh berkas), dan berkas yang bukan JSON sah
//! dicadangkan sebagai `.rusak` lalu aplikasi mulai dengan bawaan.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use imagres_inti::{FilterImpor, Opsi};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::aksi::AksiSelesai;
use crate::opsi_ui::Ingatan;
use crate::terjemah::PilihanBahasa;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Tema {
    #[default]
    Sistem,
    Terang,
    Gelap,
}

impl Tema {
    pub fn indeks(self) -> i32 {
        match self {
            Tema::Sistem => 0,
            Tema::Terang => 1,
            Tema::Gelap => 2,
        }
    }

    pub fn dari_indeks(i: i32) -> Self {
        match i {
            1 => Tema::Terang,
            2 => Tema::Gelap,
            _ => Tema::Sistem,
        }
    }
}

pub fn jumlah_cpu() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

/// Versi 0.x dianggap prarilis: ikut prarilis aktif secara bawaan.
pub fn prarilis_bawaan(versi: &str) -> bool {
    versi.starts_with("0.")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferensi {
    pub bahasa: PilihanBahasa,
    pub tema: Tema,
    /// 1..=jumlah CPU logis.
    pub thread: usize,
    pub cek_pembaruan_saat_mulai: bool,
    pub ikut_prarilis: bool,
    pub tanya_sebelum_tutup: bool,
    pub ingat_ukuran_jendela: bool,
    /// "Tambah folder" dan seret-lepas folder ikut mengambil subfolder.
    pub impor_subfolder: bool,
}

impl Default for Preferensi {
    fn default() -> Self {
        Self {
            bahasa: PilihanBahasa::Sistem,
            tema: Tema::Sistem,
            thread: jumlah_cpu(),
            cek_pembaruan_saat_mulai: true,
            ikut_prarilis: prarilis_bawaan(env!("CARGO_PKG_VERSION")),
            tanya_sebelum_tutup: true,
            ingat_ukuran_jendela: true,
            impor_subfolder: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FolderTerakhir {
    pub tambah_berkas: Option<PathBuf>,
    pub tambah_folder: Option<PathBuf>,
    pub keluaran: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct UkuranJendela {
    pub lebar: f32,
    pub tinggi: f32,
}

/// Keadaan tata letak: tab opsi aktif dan panel pratinjau.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelTerbuka {
    /// 0 Kompresi, 1 Ubah ukuran, 2 Keluaran.
    pub tab_opsi: i32,
    pub pratinjau: bool,
    /// Bagian tinggi area kiri untuk pratinjau (0.15..=0.75).
    pub rasio_pratinjau: f32,
}

impl Default for PanelTerbuka {
    fn default() -> Self {
        Self { tab_opsi: 0, pratinjau: true, rasio_pratinjau: 0.38 }
    }
}

/// Kombinasi berbahaya yang sudah pernah dikonfirmasi pengguna.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KonfirmasiDisetujui {
    pub timpa_asli: bool,
    pub hapus_asli: bool,
}

/// Isi dialog Impor lanjutan terakhir.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImporTersimpan {
    pub folder: Option<PathBuf>,
    pub subfolder: bool,
    pub filter: FilterImpor,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Pengaturan {
    pub opsi: Opsi,
    pub ingatan: Ingatan,
    pub pref: Preferensi,
    pub folder_terakhir: FolderTerakhir,
    pub impor: ImporTersimpan,
    pub jendela: Option<UkuranJendela>,
    pub panel: PanelTerbuka,
    pub aksi_selesai: AksiSelesai,
    pub konfirmasi: KonfirmasiDisetujui,
}

/// Opsi bawaan aplikasi GUI: hasil di samping berkas asli dengan akhiran
/// `_compressed` (aman, tidak menimpa asli). Sengaja tidak mengubah
/// `Opsi::default()` di inti, karena CLI juga memakainya.
pub fn opsi_bawaan() -> Opsi {
    Opsi {
        folder_sama_dengan_masukan: true,
        akhiran: "_compressed".to_owned(),
        pertahankan_struktur: true,
        hapus_gps: true,
        ..Opsi::default()
    }
}

impl Default for Pengaturan {
    fn default() -> Self {
        Self {
            opsi: opsi_bawaan(),
            ingatan: Ingatan::default(),
            pref: Preferensi::default(),
            folder_terakhir: FolderTerakhir::default(),
            impor: ImporTersimpan::default(),
            jendela: None,
            panel: PanelTerbuka::default(),
            aksi_selesai: AksiSelesai::default(),
            konfirmasi: KonfirmasiDisetujui::default(),
        }
    }
}

impl Pengaturan {
    /// Rapikan nilai di luar batas (mis. berkas disunting tangan).
    pub fn rapikan(&mut self) {
        self.pref.thread = self.pref.thread.clamp(1, jumlah_cpu());
        let o = &mut self.opsi;
        o.jpeg_kualitas = o.jpeg_kualitas.min(100);
        o.png_kualitas = o.png_kualitas.min(100);
        o.webp_kualitas = o.webp_kualitas.min(100);
        o.png_level_optimasi = o.png_level_optimasi.min(6);
        // Folder dasar dihitung ulang setiap kompres dari berkas yang diimpor.
        o.folder_dasar = PathBuf::new();
        // Tidur/matikan tidak dibawa ke sesi berikutnya: pengguna bisa lupa
        // pernah memilihnya lalu komputer mati sesudah kompres berikutnya.
        if self.aksi_selesai.aksi_daya().is_some() {
            self.aksi_selesai = AksiSelesai::Tidak;
        }
        self.panel.tab_opsi = self.panel.tab_opsi.clamp(0, 2);
        if !(0.15..=0.75).contains(&self.panel.rasio_pratinjau) {
            self.panel.rasio_pratinjau = PanelTerbuka::default().rasio_pratinjau;
        }
        if let Some(j) = &mut self.jendela {
            if !(j.lebar.is_finite() && j.tinggi.is_finite()) || j.lebar < 200.0 || j.tinggi < 200.0 {
                self.jendela = None;
            }
        }
    }
}

/// `%APPDATA%\Imagres\pengaturan.json`.
pub fn jalur_bawaan() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Imagres").join("pengaturan.json"))
}

/// Hasil memuat: pengaturan + pesan bila berkas lama rusak dan dicadangkan.
pub struct Muat {
    pub pengaturan: Pengaturan,
    pub cadangan_rusak: Option<PathBuf>,
}

pub fn muat(jalur: &Path) -> Muat {
    let teks = match fs::read_to_string(jalur) {
        Ok(t) => t,
        Err(_) => return Muat { pengaturan: Pengaturan::default(), cadangan_rusak: None },
    };
    match serde_json::from_str::<Value>(&teks) {
        Ok(v @ Value::Object(_)) => {
            let mut p: Pengaturan = gabung_lunak(&v);
            p.rapikan();
            Muat { pengaturan: p, cadangan_rusak: None }
        }
        _ => {
            let cadangan = jalur.with_extension("json.rusak");
            let _ = fs::remove_file(&cadangan);
            let ok = fs::rename(jalur, &cadangan).is_ok();
            Muat { pengaturan: Pengaturan::default(), cadangan_rusak: ok.then_some(cadangan) }
        }
    }
}

/// Tulis atomik: berkas sementara lalu rename.
pub fn simpan(jalur: &Path, p: &Pengaturan) -> io::Result<()> {
    if let Some(induk) = jalur.parent() {
        fs::create_dir_all(induk)?;
    }
    let json = serde_json::to_string_pretty(p).map_err(io::Error::other)?;
    let sementara = jalur.with_extension("json.tmp");
    fs::write(&sementara, json)?;
    fs::rename(&sementara, jalur)
}

/// Deserialisasi `masuk` ke `T` kolom demi kolom: setiap kolom (termasuk kolom
/// bersarang) yang tidak ada atau tidak sah memakai nilai dari `T::default()`.
///
/// Selalu digabung per kolom, juga bila `masuk` sudah sah: kalau tidak, kolom
/// yang belum ada di berkas lama memakai `Default` milik struct-nya sendiri,
/// bukan bawaan induknya. Contoh: pengaturan v0.1.1-0.1.2 belum punya
/// `opsi.hapus_gps`, lalu terbaca `false` dari `Opsi::default()` (bawaan CLI),
/// padahal bawaan GUI (`opsi_bawaan`) `true`.
pub fn gabung_lunak<T: Serialize + DeserializeOwned + Default>(masuk: &Value) -> T {
    let Ok(mut dasar) = serde_json::to_value(T::default()) else { return T::default() };
    let sah = |v: &Value| serde_json::from_value::<T>(v.clone()).is_ok();
    sisipkan(&mut dasar, masuk, &mut Vec::new(), &sah);
    serde_json::from_value(dasar).unwrap_or_default()
}

fn ambil_mut<'a>(v: &'a mut Value, jalur: &[String]) -> Option<&'a mut Value> {
    let mut v = v;
    for k in jalur {
        v = v.as_object_mut()?.get_mut(k)?;
    }
    Some(v)
}

fn sisipkan(dasar: &mut Value, masuk: &Value, jalur: &mut Vec<String>, sah: &dyn Fn(&Value) -> bool) {
    let Some(obj) = masuk.as_object() else { return };
    for (k, nilai) in obj {
        let Some(induk) = ambil_mut(dasar, jalur).and_then(Value::as_object_mut) else { return };
        // Struct (objek berkolom >= 2) digabung per kolom. Enum bertag menjadi
        // objek berkunci satu: itu diganti utuh, karena menggabungkan dua varian
        // menghasilkan objek yang tidak sah.
        let struct_bawaan = induk.get(k).and_then(Value::as_object).is_some_and(|o| o.len() >= 2);
        if struct_bawaan && nilai.is_object() {
            jalur.push(k.clone());
            sisipkan(dasar, nilai, jalur, sah);
            jalur.pop();
            continue;
        }
        let lama = induk.insert(k.clone(), nilai.clone());
        if sah(dasar) {
            continue;
        }
        // Tidak sah: kembalikan nilai lama, lalu coba per sub-kolom.
        let induk = ambil_mut(dasar, jalur).and_then(Value::as_object_mut).expect("induk masih ada");
        match lama {
            Some(l) => {
                let bisa_turun = l.is_object() && nilai.is_object();
                induk.insert(k.clone(), l);
                if bisa_turun {
                    jalur.push(k.clone());
                    sisipkan(dasar, nilai, jalur, sah);
                    jalur.pop();
                }
            }
            None => {
                induk.remove(k);
            }
        }
    }
}

#[cfg(test)]
mod uji {
    use super::*;
    use imagres_inti::{FormatKeluaran, ModeKompresi, SatuanUkuranMaks};

    #[test]
    fn bawaan_gui_folder_sama_dengan_akhiran_dan_tidak_menyentuh_pengaturan_lama() {
        let p = Pengaturan::default();
        assert!(p.opsi.folder_sama_dengan_masukan);
        assert_eq!(p.opsi.akhiran, "_compressed");
        assert!(p.opsi.pertahankan_struktur);
        assert!(p.opsi.hapus_gps);
        // Bawaan ini aman: tidak menimpa berkas asli.
        assert!(crate::bahaya::periksa(&p.opsi, &[PathBuf::from(r"D:.jpg")]).is_empty());
        // Inti (dipakai CLI) tidak ikut berubah.
        assert_eq!(Opsi::default().akhiran, "");
        assert!(!Opsi::default().folder_sama_dengan_masukan);

        // Berkas pengaturan tanpa bagian opsi -> bawaan GUI.
        let kosong: Pengaturan = gabung_lunak(&serde_json::json!({ "pref": {} }));
        assert_eq!(kosong.opsi.akhiran, "_compressed");
        // Pengguna lama yang sudah menyimpan opsi tetap memakai pilihannya.
        let lama: Pengaturan = gabung_lunak(&serde_json::json!({
            "opsi": { "folder_sama_dengan_masukan": false, "akhiran": "" }
        }));
        assert!(!lama.opsi.folder_sama_dengan_masukan);
        assert_eq!(lama.opsi.akhiran, "");
    }

    #[test]
    fn kolom_baru_yang_belum_ada_di_berkas_lama_pakai_bawaan_gui() {
        // Pengaturan v0.1.2: opsi lengkap (sah) tetapi belum punya hapus_gps.
        let mut lama = serde_json::to_value(Opsi { jpeg_kualitas: 61, ..opsi_bawaan() }).unwrap();
        lama.as_object_mut().unwrap().remove("hapus_gps");
        let p: Pengaturan = gabung_lunak(&serde_json::json!({ "opsi": lama }));
        assert!(p.opsi.hapus_gps, "bawaan GUI, bukan Opsi::default()");
        assert_eq!(p.opsi.jpeg_kualitas, 61);

        // Pilihan yang memang tersimpan tetap dihormati.
        let p: Pengaturan = gabung_lunak(&serde_json::json!({ "opsi": { "hapus_gps": false } }));
        assert!(!p.opsi.hapus_gps);

        // Enum berisi data diganti utuh, termasuk resize yang bawaannya kosong.
        let p: Pengaturan = gabung_lunak(&serde_json::json!({ "opsi": {
            "mode": { "UkuranMaks": { "nilai": 300, "satuan": "Kb" } },
            "resize": { "mode": { "SisiPanjang": 1920 }, "jangan_perbesar": true },
            "tanggal": { "diubah": true }
        } }));
        assert_eq!(p.opsi.mode, ModeKompresi::UkuranMaks { nilai: 300, satuan: SatuanUkuranMaks::Kb });
        assert_eq!(p.opsi.resize.map(|r| r.mode), Some(imagres_inti::Resize::SisiPanjang(1920)));
        assert!(p.opsi.tanggal.diubah && !p.opsi.tanggal.dibuat);
    }

    #[test]
    fn bolak_balik() {
        let d = tempfile::tempdir().unwrap();
        let jalur = d.path().join("Imagres").join("pengaturan.json");
        let mut p = Pengaturan::default();
        p.opsi.jpeg_kualitas = 55;
        p.opsi.format = FormatKeluaran::WebP;
        p.opsi.mode = ModeKompresi::UkuranMaks { nilai: 300, satuan: SatuanUkuranMaks::Kb };
        p.pref.tema = Tema::Gelap;
        p.pref.bahasa = PilihanBahasa::Indonesia;
        p.pref.thread = 1;
        p.jendela = Some(UkuranJendela { lebar: 1200.0, tinggi: 700.0 });
        p.panel.tab_opsi = 2;
        p.panel.rasio_pratinjau = 0.5;
        p.aksi_selesai = AksiSelesai::BukaFolder;
        p.konfirmasi.timpa_asli = true;
        p.folder_terakhir.keluaran = Some(PathBuf::from(r"D:\hasil"));
        simpan(&jalur, &p).unwrap();

        let m = muat(&jalur);
        assert!(m.cadangan_rusak.is_none());
        let b = m.pengaturan;
        assert_eq!(b.opsi.jpeg_kualitas, 55);
        assert_eq!(b.opsi.format, FormatKeluaran::WebP);
        assert_eq!(b.opsi.mode, p.opsi.mode);
        assert_eq!(b.pref, p.pref);
        assert_eq!(b.jendela, p.jendela);
        assert_eq!(b.panel, p.panel);
        assert_eq!(b.aksi_selesai, AksiSelesai::BukaFolder);
        assert_eq!(b.konfirmasi, p.konfirmasi);
        assert_eq!(b.folder_terakhir, p.folder_terakhir);
    }

    #[test]
    fn berkas_tidak_ada_pakai_bawaan() {
        let d = tempfile::tempdir().unwrap();
        let m = muat(&d.path().join("tidak-ada.json"));
        assert!(m.cadangan_rusak.is_none());
        assert_eq!(m.pengaturan.pref, Preferensi::default());
    }

    #[test]
    fn berkas_rusak_dicadangkan() {
        let d = tempfile::tempdir().unwrap();
        let jalur = d.path().join("pengaturan.json");
        fs::write(&jalur, "{ ini bukan json").unwrap();
        let m = muat(&jalur);
        let cadangan = m.cadangan_rusak.expect("harus dicadangkan");
        assert!(cadangan.to_string_lossy().ends_with(".rusak"));
        assert_eq!(fs::read_to_string(&cadangan).unwrap(), "{ ini bukan json");
        assert!(!jalur.exists());
        assert_eq!(m.pengaturan.opsi.jpeg_kualitas, Opsi::default().jpeg_kualitas);

        // JSON sah tapi bukan objek juga dianggap rusak.
        fs::write(&jalur, "[1,2,3]").unwrap();
        assert!(muat(&jalur).cadangan_rusak.is_some());
    }

    #[test]
    fn kolom_asing_dan_salah_pakai_bawaan_per_kolom() {
        let d = tempfile::tempdir().unwrap();
        let jalur = d.path().join("pengaturan.json");
        let json = r#"{
            "versi_masa_depan": 7,
            "opsi": { "jpeg_kualitas": 42, "format": "Avif", "png_kualitas": "tinggi", "kolom_baru": true },
            "pref": { "tema": "Gelap", "thread": 9999, "bahasa": "Klingon" },
            "panel": "bukan objek",
            "aksi_selesai": "Matikan"
        }"#;
        fs::write(&jalur, json).unwrap();
        let m = muat(&jalur);
        assert!(m.cadangan_rusak.is_none());
        let p = m.pengaturan;
        assert_eq!(p.opsi.jpeg_kualitas, 42);
        assert_eq!(p.opsi.format, FormatKeluaran::SamaDenganMasukan);
        assert_eq!(p.opsi.png_kualitas, Opsi::default().png_kualitas);
        assert_eq!(p.pref.tema, Tema::Gelap);
        assert_eq!(p.pref.bahasa, PilihanBahasa::Sistem);
        assert_eq!(p.pref.thread, jumlah_cpu(), "dipotong ke jumlah CPU");
        assert_eq!(p.panel, PanelTerbuka::default());
        // Aksi daya sengaja tidak dipertahankan antarsesi.
        assert_eq!(p.aksi_selesai, AksiSelesai::Tidak);
    }

    #[test]
    fn prarilis_mengikuti_versi() {
        assert!(prarilis_bawaan("0.1.0"));
        assert!(!prarilis_bawaan("1.0.0"));
    }
}
