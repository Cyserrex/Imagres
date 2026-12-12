//! Daftar berkas (view-model tabel): penggabungan impor tanpa duplikat,
//! pengurutan, status per baris, teks sel, dan ringkasan batch. Tanpa Slint,
//! supaya bisa diuji tanpa jendela.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use imagres_inti::{pesan, EncoderJpeg, FormatKeluaran, InfoVisual};

use crate::format::{self, sebelum_sesudah};
use crate::terjemah::{tr, trf};

/// Berkas hasil impor (dibentuk di thread latar).
#[derive(Debug, Clone)]
pub struct BerkasBaru {
    pub jalur: PathBuf,
    /// Folder yang diimpor (atau folder induk untuk berkas langsung); dasar
    /// "pertahankan struktur folder".
    pub akar: PathBuf,
    pub ukuran: u64,
    pub dimensi: Option<(u32, u32)>,
    /// Format dari isi berkas; None bila tak terbaca.
    pub format: Option<FormatKeluaran>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HasilButir {
    pub jalur_hasil: PathBuf,
    pub ukuran_hasil: u64,
    pub dimensi_hasil: Option<(u32, u32)>,
    pub peringatan: Vec<String>,
    /// Mode visually lossless: kualitas terpilih.
    pub visual: Option<InfoVisual>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StatusButir {
    Siap,
    Antre,
    Terkompres(HasilButir),
    Dilewati(HasilButir),
    Gagal(String),
    Dibatalkan,
}

impl StatusButir {
    fn hasil(&self) -> Option<&HasilButir> {
        match self {
            StatusButir::Terkompres(h) | StatusButir::Dilewati(h) => Some(h),
            _ => None,
        }
    }

    /// Kunci urut kolom status.
    fn urutan(&self) -> u8 {
        match self {
            StatusButir::Gagal(_) => 0,
            StatusButir::Dibatalkan => 1,
            StatusButir::Antre => 2,
            StatusButir::Siap => 3,
            StatusButir::Dilewati(_) => 4,
            StatusButir::Terkompres(_) => 5,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Butir {
    pub id: u64,
    pub jalur: PathBuf,
    pub akar: PathBuf,
    pub ukuran_asli: u64,
    pub dimensi_asli: Option<(u32, u32)>,
    pub format_asli: Option<FormatKeluaran>,
    pub status: StatusButir,
}

impl Butir {
    pub fn nama(&self) -> String {
        self.jalur.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    pub fn hasil(&self) -> Option<&HasilButir> {
        self.status.hasil()
    }

    /// Persen hemat bila sudah ada hasil.
    pub fn hemat(&self) -> Option<f64> {
        self.hasil().map(|h| format::hemat_persen(self.ukuran_asli, h.ukuran_hasil))
    }

    /// Format asal, atau "asal -> hasil" bila hasilnya berformat lain.
    pub fn teks_format(&self) -> String {
        let asal = self.format_asli.map(format::nama_format).unwrap_or("?");
        let hasil = self.hasil().and_then(|h| format::format_dari_jalur(&h.jalur_hasil)).map(format::nama_format);
        sebelum_sesudah(asal, hasil)
    }

    /// Teks sel: nama, format, ukuran, resolusi, hemat, status pendek, status
    /// lengkap (kolom terakhir untuk tooltip, tidak tampil sebagai kolom).
    pub fn sel(&self) -> [String; 7] {
        let h = self.hasil();
        let ukuran = sebelum_sesudah(&format::ukuran(self.ukuran_asli), h.map(|h| format::ukuran(h.ukuran_hasil)).as_deref());
        let resolusi = sebelum_sesudah(
            &format::resolusi(self.dimensi_asli),
            h.and_then(|h| h.dimensi_hasil).map(|d| format::resolusi(Some(d))).as_deref(),
        );
        let hemat = self.hemat().map(format::persen).unwrap_or_default();
        [self.nama(), self.teks_format(), ukuran, resolusi, hemat, teks_status_pendek(&self.status), teks_status(&self.status)]
    }
}

/// Peringatan dan galat dari inti yang dikenali diterjemahkan; sisanya apa adanya.
pub fn terjemahkan_peringatan(p: &str) -> String {
    if p.starts_with(pesan::NON_PROGRESIF) {
        tr("Saved as baseline JPEG (progressive encoding failed for this image)")
    } else if p.starts_with(pesan::GAGAL_KE_SAMPAH) {
        tr("The original could not be moved to the Recycle Bin")
    } else if p.starts_with(pesan::GAGAL_HAPUS_ASLI) {
        tr("The original could not be deleted")
    } else if p.starts_with(pesan::GAGAL_TANGGAL) {
        tr("File dates could not be preserved")
    } else if p == pesan::ANIMASI_HILANG {
        tr("Only the first frame was kept (animation lost)")
    } else if p.starts_with(pesan::GAGAL_BUANG_METADATA) {
        tr("Metadata could not be removed from the original copy; only the GPS location was removed")
    } else if let Some(sisa) = p.strip_prefix(pesan::BENTROK_TUJUAN) {
        format!("{}{sisa}", tr("Another file in this batch would be written to the same output file"))
    } else if let Some(sisa) = p.strip_prefix(pesan::BENTROK_MASUKAN) {
        format!("{}{sisa}", tr("The result would overwrite another file in this batch"))
    } else {
        p.to_owned()
    }
}

/// Rincian mode visually lossless (tooltip dan keterangan pratinjau).
pub fn teks_visual(v: &InfoVisual) -> String {
    let Some(q) = v.kualitas else { return tr("Lossless: identical pixels") };
    let encoder = match v.encoder {
        Some(EncoderJpeg::Mozjpeg) => "mozjpeg ",
        Some(EncoderJpeg::Jpegli) => "jpegli ",
        None => "",
    };
    let skor = format!("{:.0}", v.skor.floor());
    if v.skor >= imagres_inti::visual::SKOR_TARGET {
        trf("Visually lossless: {0}q{1}, score {2}/100", &[&encoder, &q.to_string(), &skor])
    } else {
        trf("Highest quality used, small differences may be visible: {0}q{1}, score {2}/100", &[&encoder, &q.to_string(), &skor])
    }
}

/// Label singkat untuk kolom status; rincian ada di `teks_status` (tooltip).
pub fn teks_status_pendek(s: &StatusButir) -> String {
    let catatan = |h: &HasilButir| -> Option<String> {
        if h.peringatan.is_empty() {
            h.visual.map(|v| v.kualitas.map_or_else(|| tr("lossless"), |q| format!("q{q}")))
        } else if h.peringatan.iter().all(|p| p.starts_with(pesan::NON_PROGRESIF)) {
            Some(tr("baseline"))
        } else {
            Some(tr("with warnings"))
        }
    };
    match s {
        StatusButir::Terkompres(h) => match catatan(h) {
            Some(c) => format!("{} ({c})", tr("Compressed")),
            None => tr("Compressed"),
        },
        StatusButir::Dilewati(h) => match catatan(h) {
            Some(c) => format!("{} ({c})", tr("Skipped")),
            None => tr("Skipped"),
        },
        StatusButir::Gagal(_) => tr("Error"),
        lain => teks_status(lain),
    }
}

pub fn teks_status(s: &StatusButir) -> String {
    let dengan_peringatan = |dasar: String, h: &HasilButir| {
        let dasar = match &h.visual {
            Some(v) => format!("{dasar} \u{2014} {}", teks_visual(v)),
            None => dasar,
        };
        if h.peringatan.is_empty() {
            dasar
        } else {
            let p: Vec<String> = h.peringatan.iter().map(|p| terjemahkan_peringatan(p)).collect();
            format!("{dasar} \u{2014} {}", p.join("; "))
        }
    };
    match s {
        StatusButir::Siap => String::new(),
        StatusButir::Antre => tr("Queued"),
        StatusButir::Terkompres(h) => dengan_peringatan(tr("Compressed"), h),
        StatusButir::Dilewati(h) => dengan_peringatan(tr("Skipped: result was not smaller"), h),
        StatusButir::Gagal(g) => trf("Error: {0}", &[&terjemahkan_peringatan(g)]),
        StatusButir::Dibatalkan => tr("Cancelled"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kolom {
    Nama,
    Format,
    Ukuran,
    Resolusi,
    Hemat,
    Status,
}

impl Kolom {
    pub fn dari_indeks(i: i32) -> Option<Self> {
        Some(match i {
            0 => Kolom::Nama,
            1 => Kolom::Format,
            2 => Kolom::Ukuran,
            3 => Kolom::Resolusi,
            4 => Kolom::Hemat,
            5 => Kolom::Status,
            _ => return None,
        })
    }
}

/// Ringkasan satu batch kompresi.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ringkasan {
    pub jumlah: usize,
    pub terkompres: usize,
    pub dilewati: usize,
    pub gagal: usize,
    pub dibatalkan: usize,
    pub total_asli: u64,
    pub total_hasil: u64,
}

impl Ringkasan {
    pub fn hemat_byte(&self) -> i64 {
        self.total_asli as i64 - self.total_hasil as i64
    }

    pub fn hemat_persen(&self) -> f64 {
        format::hemat_persen(self.total_asli, self.total_hasil)
    }

    pub fn diproses(&self) -> usize {
        self.terkompres + self.dilewati
    }
}

#[derive(Debug, Default)]
pub struct Daftar {
    butir: Vec<Butir>,
    id_berikut: u64,
    /// id -> indeks; dibangun ulang tiap urutan berubah.
    indeks: HashMap<u64, usize>,
    kunci: HashSet<String>,
}

fn kunci_jalur(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

impl Daftar {
    pub fn len(&self) -> usize {
        self.butir.len()
    }

    pub fn is_empty(&self) -> bool {
        self.butir.is_empty()
    }

    pub fn butir(&self) -> &[Butir] {
        &self.butir
    }

    pub fn ambil(&self, i: usize) -> Option<&Butir> {
        self.butir.get(i)
    }

    pub fn indeks_id(&self, id: u64) -> Option<usize> {
        self.indeks.get(&id).copied()
    }

    fn bangun_indeks(&mut self) {
        self.indeks = self.butir.iter().enumerate().map(|(i, b)| (b.id, i)).collect();
    }

    /// Tambah berkas baru, buang yang sudah ada di daftar (tak peka huruf besar).
    /// Mengembalikan jumlah yang benar-benar ditambahkan.
    pub fn tambah(&mut self, baru: Vec<BerkasBaru>) -> usize {
        let mut n = 0;
        for b in baru {
            if !self.kunci.insert(kunci_jalur(&b.jalur)) {
                continue;
            }
            let id = self.id_berikut;
            self.id_berikut += 1;
            self.indeks.insert(id, self.butir.len());
            self.butir.push(Butir {
                id,
                jalur: b.jalur,
                akar: b.akar,
                ukuran_asli: b.ukuran,
                dimensi_asli: b.dimensi,
                format_asli: b.format,
                status: StatusButir::Siap,
            });
            n += 1;
        }
        n
    }

    pub fn hapus(&mut self, i: usize) -> Option<Butir> {
        if i >= self.butir.len() {
            return None;
        }
        let b = self.butir.remove(i);
        self.kunci.remove(&kunci_jalur(&b.jalur));
        self.bangun_indeks();
        Some(b)
    }

    pub fn bersihkan(&mut self) {
        self.butir.clear();
        self.indeks.clear();
        self.kunci.clear();
    }

    pub fn atur_status(&mut self, id: u64, status: StatusButir) -> Option<usize> {
        let i = self.indeks_id(id)?;
        self.butir[i].status = status;
        Some(i)
    }

    /// Urutkan stabil. Mengembalikan true (pemanggil membangun ulang baris tabel).
    pub fn urutkan(&mut self, kolom: Kolom, naik: bool) {
        let banding = |a: &Butir, b: &Butir| -> Ordering {
            match kolom {
                Kolom::Nama => a.nama().to_lowercase().cmp(&b.nama().to_lowercase()),
                Kolom::Format => a.teks_format().cmp(&b.teks_format()),
                Kolom::Ukuran => a.ukuran_asli.cmp(&b.ukuran_asli),
                Kolom::Resolusi => {
                    let px = |d: Option<(u32, u32)>| d.map(|(l, t)| l as u64 * t as u64).unwrap_or(0);
                    px(a.dimensi_asli).cmp(&px(b.dimensi_asli))
                }
                Kolom::Hemat => a.hemat().unwrap_or(f64::NEG_INFINITY).total_cmp(&b.hemat().unwrap_or(f64::NEG_INFINITY)),
                Kolom::Status => a.status.urutan().cmp(&b.status.urutan()),
            }
        };
        self.butir.sort_by(|a, b| if naik { banding(a, b) } else { banding(b, a) });
        self.bangun_indeks();
    }

    /// ID butir untuk sekumpulan jalur (yang sudah ada di daftar), urut daftar.
    pub fn id_jalur(&self, jalur: &[PathBuf]) -> Vec<u64> {
        let kunci: HashSet<String> = jalur.iter().map(|j| kunci_jalur(j)).collect();
        self.butir.iter().filter(|b| kunci.contains(&kunci_jalur(&b.jalur))).map(|b| b.id).collect()
    }

    /// Grup opsi format mana yang relevan, urutan [JPEG, PNG, WebP, TIFF]:
    /// format keluaran bila dikonversi, selain itu format yang ada di daftar.
    /// Daftar kosong (atau tak satu pun formatnya terbaca) = semua relevan.
    pub fn format_relevan(&self, keluaran: FormatKeluaran) -> [bool; 4] {
        let urutan = [FormatKeluaran::Jpeg, FormatKeluaran::Png, FormatKeluaran::WebP, FormatKeluaran::Tiff];
        if keluaran != FormatKeluaran::SamaDenganMasukan {
            return urutan.map(|f| f == keluaran);
        }
        let ada: Vec<FormatKeluaran> = self.butir.iter().filter_map(|b| b.format_asli).collect();
        if ada.is_empty() {
            return [true; 4];
        }
        urutan.map(|f| ada.contains(&f))
    }

    pub fn id_gagal(&self) -> Vec<u64> {
        self.butir
            .iter()
            .filter(|b| matches!(b.status, StatusButir::Gagal(_) | StatusButir::Dibatalkan))
            .map(|b| b.id)
            .collect()
    }

    pub fn semua_id(&self) -> Vec<u64> {
        self.butir.iter().map(|b| b.id).collect()
    }

    /// Ringkasan untuk id tertentu (butir yang dikerjakan dalam satu batch).
    pub fn ringkasan(&self, id: &[u64]) -> Ringkasan {
        let mut r = Ringkasan { jumlah: id.len(), ..Default::default() };
        for b in id.iter().filter_map(|i| self.indeks_id(*i)).map(|i| &self.butir[i]) {
            match &b.status {
                StatusButir::Terkompres(h) | StatusButir::Dilewati(h) => {
                    if matches!(b.status, StatusButir::Terkompres(_)) {
                        r.terkompres += 1;
                    } else {
                        r.dilewati += 1;
                    }
                    r.total_asli += b.ukuran_asli;
                    r.total_hasil += h.ukuran_hasil;
                }
                StatusButir::Gagal(_) => r.gagal += 1,
                StatusButir::Dibatalkan | StatusButir::Antre | StatusButir::Siap => r.dibatalkan += 1,
            }
        }
        r
    }
}

/// Teks ringkasan untuk status bar / dialog.
pub fn teks_ringkasan(r: &Ringkasan, waktu: &str) -> String {
    let hemat = r.hemat_byte();
    let teks_hemat = if hemat >= 0 { format::ukuran(hemat as u64) } else { format!("-{}", format::ukuran(hemat.unsigned_abs())) };
    let mut s = trf(
        "{0} of {1} files processed, saved {2} ({3}) in {4}.",
        &[&r.diproses().to_string(), &r.jumlah.to_string(), &teks_hemat, &format::persen(r.hemat_persen()), waktu],
    );
    if r.dilewati > 0 {
        s.push(' ');
        s.push_str(&trf("{0} skipped.", &[&r.dilewati.to_string()]));
    }
    if r.gagal > 0 {
        s.push(' ');
        s.push_str(&trf("{0} failed.", &[&r.gagal.to_string()]));
    }
    if r.dibatalkan > 0 {
        s.push(' ');
        s.push_str(&trf("{0} cancelled.", &[&r.dibatalkan.to_string()]));
    }
    s
}

#[cfg(test)]
mod uji {
    use super::*;
    use crate::terjemah::{atur_bahasa, Bahasa};

    fn baru(jalur: &str, ukuran: u64) -> BerkasBaru {
        BerkasBaru {
            jalur: jalur.into(),
            akar: Path::new(jalur).parent().unwrap().into(),
            ukuran,
            dimensi: Some((ukuran as u32, 10)),
            format: format::format_dari_jalur(Path::new(jalur)),
        }
    }

    #[test]
    fn kolom_format_asal_dan_hasil() {
        let mut d = Daftar::default();
        d.tambah(vec![baru(r"D:\a\1.png", 10), baru(r"D:\a\2.jpg", 10), baru(r"D:\a\3.dat", 10)]);
        assert_eq!(d.butir()[0].sel()[1], "PNG");
        assert_eq!(d.butir()[2].sel()[1], "?");
        let id = d.semua_id();
        // Dikonversi ke WebP.
        d.atur_status(id[0], StatusButir::Terkompres(HasilButir { jalur_hasil: r"D:\a\1_compressed.webp".into(), ..hasil(5) }));
        assert_eq!(d.butir()[0].sel()[1], "PNG \u{2192} WebP");
        // Format sama: cukup satu label.
        d.atur_status(id[1], StatusButir::Terkompres(HasilButir { jalur_hasil: r"D:\a\2_compressed.jpg".into(), ..hasil(5) }));
        assert_eq!(d.butir()[1].sel()[1], "JPEG");
        d.urutkan(Kolom::Format, true);
        assert_eq!(d.butir()[0].nama(), "3.dat", "'?' terurut pertama");
    }

    #[test]
    fn format_relevan_ikut_isi_daftar_dan_konversi() {
        let mut d = Daftar::default();
        assert_eq!(d.format_relevan(FormatKeluaran::SamaDenganMasukan), [true; 4], "daftar kosong: semua aktif");
        d.tambah(vec![baru(r"D:\a\1.jpg", 10), baru(r"D:\a\2.jpeg", 10)]);
        assert_eq!(d.format_relevan(FormatKeluaran::SamaDenganMasukan), [true, false, false, false]);
        d.tambah(vec![baru(r"D:\a\3.png", 10), baru(r"D:\a\4.tiff", 10)]);
        assert_eq!(d.format_relevan(FormatKeluaran::SamaDenganMasukan), [true, true, false, true]);
        // Konversi: hanya format keluaran yang dipakai encoder.
        assert_eq!(d.format_relevan(FormatKeluaran::WebP), [false, false, true, false]);
        // Format tak terbaca semua: jangan kunci apa pun.
        let mut x = Daftar::default();
        x.tambah(vec![baru(r"D:\a\z.dat", 10)]);
        assert_eq!(x.format_relevan(FormatKeluaran::SamaDenganMasukan), [true; 4]);
    }

    fn hasil(u: u64) -> HasilButir {
        HasilButir { jalur_hasil: "x".into(), ukuran_hasil: u, dimensi_hasil: Some((5, 5)), peringatan: vec![], visual: None }
    }

    #[test]
    fn tambah_tanpa_duplikat() {
        let mut d = Daftar::default();
        assert_eq!(d.tambah(vec![baru(r"D:\a\1.jpg", 10), baru(r"D:\a\2.jpg", 20)]), 2);
        assert_eq!(d.tambah(vec![baru(r"d:\A\1.JPG", 10), baru(r"D:\a\3.jpg", 5)]), 1);
        assert_eq!(d.len(), 3);
        d.hapus(0);
        assert_eq!(d.tambah(vec![baru(r"D:\a\1.jpg", 10)]), 1, "boleh ditambah lagi sesudah dihapus");
        d.bersihkan();
        assert!(d.is_empty());
        assert_eq!(d.tambah(vec![baru(r"D:\a\1.jpg", 10)]), 1);
    }

    #[test]
    fn urut_dan_indeks_id() {
        let mut d = Daftar::default();
        d.tambah(vec![baru(r"D:\a\b.jpg", 30), baru(r"D:\a\a.jpg", 10), baru(r"D:\a\c.jpg", 20)]);
        let id_c = d.butir()[2].id;
        d.urutkan(Kolom::Ukuran, true);
        let u: Vec<u64> = d.butir().iter().map(|b| b.ukuran_asli).collect();
        assert_eq!(u, vec![10, 20, 30]);
        assert_eq!(d.indeks_id(id_c), Some(1));
        d.urutkan(Kolom::Nama, false);
        let n: Vec<String> = d.butir().iter().map(Butir::nama).collect();
        assert_eq!(n, vec!["c.jpg", "b.jpg", "a.jpg"]);
        assert_eq!(d.indeks_id(id_c), Some(0));

        // Hemat: yang belum ada hasil di bawah.
        let id_a = d.butir()[2].id;
        d.atur_status(id_a, StatusButir::Terkompres(hasil(5)));
        d.urutkan(Kolom::Hemat, false);
        assert_eq!(d.butir()[0].id, id_a);
        d.atur_status(id_c, StatusButir::Gagal("x".into()));
        d.urutkan(Kolom::Status, true);
        assert_eq!(d.butir()[0].id, id_c);
        assert_eq!(d.id_gagal(), vec![id_c]);
    }

    #[test]
    fn sel_dan_ringkasan() {
        atur_bahasa(Bahasa::Inggris);
        let mut d = Daftar::default();
        d.tambah(vec![baru(r"D:\a\1.jpg", 2048), baru(r"D:\a\2.jpg", 1000), baru(r"D:\a\3.jpg", 1000), baru(r"D:\a\4.jpg", 1)]);
        let id = d.semua_id();
        let sel = d.butir()[0].sel();
        assert_eq!(sel[0], "1.jpg");
        assert_eq!(sel[1], "JPEG");
        assert_eq!(sel[2], "2.00 KB");
        assert_eq!(sel[4], "");
        d.atur_status(id[0], StatusButir::Terkompres(hasil(1024)));
        d.atur_status(id[1], StatusButir::Dilewati(hasil(1000)));
        d.atur_status(id[2], StatusButir::Gagal("rusak".into()));
        d.atur_status(id[3], StatusButir::Dibatalkan);
        let sel = d.butir()[0].sel();
        assert_eq!(sel[2], "2.00 KB \u{2192} 1.00 KB");
        assert_eq!(sel[3], "2048\u{d7}10 \u{2192} 5\u{d7}5");
        assert_eq!(sel[4], "50.0%");
        assert_eq!(sel[5], "Compressed");
        assert_eq!(sel[6], "Compressed");
        assert_eq!(d.butir()[2].sel()[5], "Error");
        assert_eq!(d.butir()[2].sel()[6], "Error: rusak");
        assert_eq!(d.butir()[1].sel()[5], "Skipped");

        let r = d.ringkasan(&id);
        assert_eq!((r.jumlah, r.terkompres, r.dilewati, r.gagal, r.dibatalkan), (4, 1, 1, 1, 1));
        assert_eq!((r.total_asli, r.total_hasil), (3048, 2024));
        assert_eq!(r.hemat_byte(), 1024);
        assert!((r.hemat_persen() - 33.595).abs() < 0.01);
        let t = teks_ringkasan(&r, "0:03");
        assert!(t.starts_with("2 of 4 files processed, saved 1.00 KB (33.6%) in 0:03."), "{t}");
        assert!(t.contains("1 failed."));
    }

    #[test]
    fn status_menyebut_kualitas_visual() {
        atur_bahasa(Bahasa::Inggris);
        let s = |kualitas, skor| {
            let visual = Some(InfoVisual { kualitas, encoder: kualitas.map(|_| EncoderJpeg::Jpegli), skor });
            StatusButir::Terkompres(HasilButir { visual, ..hasil(1) })
        };
        assert_eq!(teks_status_pendek(&s(Some(92), 90.4)), "Compressed (q92)");
        assert!(teks_status(&s(Some(92), 90.4)).ends_with("Visually lossless: jpegli q92, score 90/100"));
        assert_eq!(teks_status_pendek(&s(None, 100.0)), "Compressed (lossless)");
        // Tidak lolos ambang: jangan mengaku visually lossless (dan 89,9 bukan 90).
        let t = teks_status(&s(Some(100), 89.9));
        assert!(!t.contains("Visually lossless") && t.contains("89/100"), "{t}");
    }

    #[test]
    fn peringatan_inti_diterjemahkan() {
        atur_bahasa(Bahasa::Inggris);
        let h = HasilButir {
            peringatan: vec![pesan::non_progresif()],
            ..hasil(1)
        };
        let t = teks_status(&StatusButir::Terkompres(h.clone()));
        assert!(t.contains("baseline JPEG"), "{t}");
        assert_eq!(teks_status_pendek(&StatusButir::Terkompres(h)), "Compressed (baseline)");
    }
}
