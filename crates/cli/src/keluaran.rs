//! Laporan per berkas dan ringkasan, dalam bentuk teks untuk manusia atau JSON.

use std::path::{Path, PathBuf};
use std::time::Duration;

use imagres_inti::InfoVisual;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StatusBerkas {
    Compressed,
    Skipped,
    Failed,
    Cancelled,
}

/// Satu baris laporan (juga bentuk JSON-nya).
#[derive(Debug, Serialize)]
pub struct LaporanBerkas {
    #[serde(rename = "type")]
    pub jenis: &'static str,
    #[serde(serialize_with = "jalur_lossy")]
    pub input: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "jalur_opsional_lossy")]
    pub output: Option<PathBuf>,
    pub status: StatusBerkas,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_percent: Option<f64>,
    /// Hanya --visually-lossless; tanpa `chosen_quality` = hasil lossless.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chosen_quality: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visual_score: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub dry_run: bool,
}

/// Nama berkas Windows boleh berisi UTF-16 yang tidak berpasangan. String JSON
/// tidak bisa memuatnya, jadi serde menolak `Path` seperti itu dan `--json`
/// dulu panic di tengah batch. Bagian yang rusak diganti U+FFFD.
fn jalur_lossy<S: serde::Serializer>(jalur: &Path, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&jalur.to_string_lossy())
}

fn jalur_opsional_lossy<S: serde::Serializer>(jalur: &Option<PathBuf>, s: S) -> Result<S::Ok, S::Error> {
    match jalur {
        Some(j) => s.serialize_some(&*j.to_string_lossy()),
        None => s.serialize_none(),
    }
}

impl LaporanBerkas {
    pub fn baru(input: &Path, status: StatusBerkas, dry_run: bool) -> Self {
        Self {
            jenis: "file",
            input: input.to_path_buf(),
            output: None,
            status,
            original_size: None,
            output_size: None,
            saved_percent: None,
            chosen_quality: None,
            visual_score: None,
            warnings: Vec::new(),
            error: None,
            dry_run,
        }
    }

    pub fn atur_visual(&mut self, v: Option<InfoVisual>) {
        self.chosen_quality = v.and_then(|v| v.kualitas);
        self.visual_score = v.map(|v| (v.skor * 100.0).floor() / 100.0);
    }

    pub fn dengan_ukuran(mut self, asli: u64, hasil: u64) -> Self {
        self.original_size = Some(asli);
        self.output_size = Some(hasil);
        self.saved_percent = Some(hemat_persen(asli, hasil));
        self
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Ringkasan {
    #[serde(rename = "type")]
    pub jenis: &'static str,
    pub files: usize,
    pub compressed: usize,
    pub skipped: usize,
    pub failed: usize,
    pub cancelled: usize,
    pub original_bytes: u64,
    pub output_bytes: u64,
    pub saved_bytes: i64,
    pub saved_percent: f64,
    pub elapsed_ms: u128,
    pub dry_run: bool,
}

impl Ringkasan {
    pub fn dari(laporan: &[LaporanBerkas], lama: Duration, dry_run: bool) -> Self {
        let mut r = Ringkasan { jenis: "summary", files: laporan.len(), dry_run, ..Default::default() };
        for l in laporan {
            match l.status {
                StatusBerkas::Compressed => r.compressed += 1,
                StatusBerkas::Skipped => r.skipped += 1,
                StatusBerkas::Failed => r.failed += 1,
                StatusBerkas::Cancelled => r.cancelled += 1,
            }
            if let (Some(a), Some(h)) = (l.original_size, l.output_size) {
                r.original_bytes += a;
                r.output_bytes += h;
            }
        }
        r.saved_bytes = r.original_bytes as i64 - r.output_bytes as i64;
        r.saved_percent = hemat_persen(r.original_bytes, r.output_bytes);
        r.elapsed_ms = lama.as_millis();
        r
    }

    pub fn sukses(&self) -> bool {
        self.failed == 0 && self.cancelled == 0
    }
}

/// Persen penghematan, dibulatkan 1 desimal (negatif = membesar).
pub fn hemat_persen(asli: u64, hasil: u64) -> f64 {
    if asli == 0 {
        return 0.0;
    }
    let p = 100.0 - hasil as f64 / asli as f64 * 100.0;
    (p * 10.0).round() / 10.0
}

/// Ukuran yang mudah dibaca, basis 1024: `512 B`, `34.5 KB`, `340 KB`, `1.2 MB`.
pub fn ukuran(byte: u64) -> String {
    const SATUAN: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if byte < 1024 {
        return format!("{byte} B");
    }
    let mut n = byte as f64 / 1024.0;
    let mut i = 0;
    while n >= 1024.0 && i < SATUAN.len() - 1 {
        n /= 1024.0;
        i += 1;
    }
    if n >= 100.0 {
        format!("{n:.0} {}", SATUAN[i])
    } else {
        format!("{n:.1} {}", SATUAN[i])
    }
}

/// `1.2 MB -> 340 KB (-72%)`.
pub fn perubahan(asli: u64, hasil: u64) -> String {
    let p = -hemat_persen(asli, hasil);
    let persen = if p == 0.0 { "0%".to_owned() } else { format!("{p:+.0}%") };
    format!("{} -> {} ({persen})", ukuran(asli), ukuran(hasil))
}

/// Teks satu berkas untuk manusia (bisa beberapa baris: peringatan menjorok).
pub fn baris_teks(l: &LaporanBerkas, nama: &str) -> String {
    let label = match l.status {
        StatusBerkas::Compressed => "OK",
        StatusBerkas::Skipped => "SKIP",
        StatusBerkas::Failed => "FAIL",
        StatusBerkas::Cancelled => "CANCEL",
    };
    let mut s = format!("{label:<6} {nama}");
    match l.status {
        StatusBerkas::Compressed => {
            if let (Some(a), Some(h)) = (l.original_size, l.output_size) {
                s.push_str(&format!("  {}", perubahan(a, h)));
            }
            match (l.chosen_quality, l.visual_score) {
                (Some(q), Some(v)) => s.push_str(&format!("  q{q}, score {v:.1}")),
                (None, Some(_)) => s.push_str("  lossless"),
                _ => {}
            }
        }
        StatusBerkas::Skipped => {
            if let Some(a) = l.original_size {
                s.push_str(&format!("  {} (result not smaller, original kept)", ukuran(a)));
            }
        }
        StatusBerkas::Failed => {
            if let Some(e) = &l.error {
                s.push_str(&format!("  {e}"));
            }
        }
        StatusBerkas::Cancelled => {}
    }
    for w in &l.warnings {
        s.push_str(&format!("\n       warning: {w}"));
    }
    s
}

pub fn ringkasan_teks(r: &Ringkasan) -> String {
    let detik = r.elapsed_ms as f64 / 1000.0;
    let hemat = if r.saved_bytes >= 0 {
        format!("saved {} ({:.0}%)", ukuran(r.saved_bytes as u64), r.saved_percent)
    } else {
        format!("grew by {}", ukuran(r.saved_bytes.unsigned_abs()))
    };
    let awal = if r.dry_run { "Dry run, nothing written. " } else { "" };
    format!(
        "{awal}{} file{}: {} compressed, {} skipped, {} failed, {} cancelled; {} -> {}, {hemat}; {detik:.1} s",
        r.files,
        if r.files == 1 { "" } else { "s" },
        r.compressed,
        r.skipped,
        r.failed,
        r.cancelled,
        ukuran(r.original_bytes),
        ukuran(r.output_bytes),
    )
}

#[cfg(test)]
mod uji {
    use super::*;

    #[test]
    fn format_ukuran() {
        assert_eq!(ukuran(512), "512 B");
        assert_eq!(ukuran(340 * 1024), "340 KB");
        assert_eq!(ukuran(1_258_291), "1.2 MB");
        assert_eq!(perubahan(1_258_291, 348_160), "1.2 MB -> 340 KB (-72%)");
        assert_eq!(perubahan(100, 100), "100 B -> 100 B (0%)");
    }

    #[cfg(windows)]
    #[test]
    fn json_tahan_nama_berkas_bukan_utf8() {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;
        // "a" + surrogate tinggi tanpa pasangan + ".jpg"
        let mut nama: Vec<u16> = "C:\\x\\a".encode_utf16().collect();
        nama.push(0xD800);
        nama.extend(".jpg".encode_utf16());
        let jalur = PathBuf::from(OsString::from_wide(&nama));
        assert!(jalur.to_str().is_none(), "uji harus memakai jalur yang bukan UTF-8");

        let mut l = LaporanBerkas::baru(&jalur, StatusBerkas::Compressed, false);
        l.output = Some(jalur.clone());
        let json: serde_json::Value = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(json["input"], "C:\\x\\a\u{FFFD}.jpg");
        assert_eq!(json["output"], json["input"]);
    }
}
