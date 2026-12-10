//! Pemformatan angka untuk tampilan: ukuran berkas, persen, durasi, resolusi.
//! Pemisah desimal mengikuti bahasa aktif (titik untuk Inggris, koma untuk Indonesia).

use std::path::Path;
use std::time::Duration;

use imagres_inti::FormatKeluaran;

use crate::terjemah::{bahasa_aktif, Bahasa};

/// Label format untuk tabel. `SamaDenganMasukan` tidak pernah muncul di sini.
pub fn nama_format(f: FormatKeluaran) -> &'static str {
    match f {
        FormatKeluaran::Jpeg => "JPEG",
        FormatKeluaran::Png => "PNG",
        FormatKeluaran::WebP => "WebP",
        FormatKeluaran::Tiff => "TIFF",
        FormatKeluaran::SamaDenganMasukan => "",
    }
}

/// Format berkas hasil dari ekstensinya (berkas hasil ditulis Imagres sendiri,
/// jadi ekstensinya selalu sesuai isi).
pub fn format_dari_jalur(jalur: &Path) -> Option<FormatKeluaran> {
    let e = jalur.extension()?.to_string_lossy().to_ascii_lowercase();
    Some(match e.as_str() {
        "jpg" | "jpeg" => FormatKeluaran::Jpeg,
        "png" => FormatKeluaran::Png,
        "webp" => FormatKeluaran::WebP,
        "tif" | "tiff" => FormatKeluaran::Tiff,
        _ => return None,
    })
}

/// Ganti pemisah desimal sesuai bahasa.
fn desimal(teks: String, bahasa: Bahasa) -> String {
    match bahasa {
        Bahasa::Inggris => teks,
        Bahasa::Indonesia => teks.replace('.', ","),
    }
}

/// Ukuran berkas dalam satuan biner (1 KB = 1024 B), mis. `1.46 MB`.
pub fn ukuran_dengan(byte: u64, bahasa: Bahasa) -> String {
    const SATUAN: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if byte < 1024 {
        return format!("{byte} B");
    }
    let mut nilai = byte as f64;
    let mut i = 0;
    while nilai >= 1024.0 && i < SATUAN.len() - 1 {
        nilai /= 1024.0;
        i += 1;
    }
    // 3 angka penting: 1.46 MB, 14.6 MB, 146 MB.
    // Ambang memakai nilai sesudah pembulatan (99.97 -> "100", bukan "100.0").
    let teks = if nilai >= 99.95 {
        format!("{nilai:.0} {}", SATUAN[i])
    } else if nilai >= 9.995 {
        format!("{nilai:.1} {}", SATUAN[i])
    } else {
        format!("{nilai:.2} {}", SATUAN[i])
    };
    desimal(teks, bahasa)
}

pub fn ukuran(byte: u64) -> String {
    ukuran_dengan(byte, bahasa_aktif())
}

/// Persen penghematan dengan satu desimal, mis. `67.3%`. Negatif = membesar.
pub fn persen_dengan(nilai: f64, bahasa: Bahasa) -> String {
    let nilai = if nilai.abs() < 0.05 { 0.0 } else { nilai };
    desimal(format!("{nilai:.1}%"), bahasa)
}

pub fn persen(nilai: f64) -> String {
    persen_dengan(nilai, bahasa_aktif())
}

/// Persen hemat dari ukuran asli ke hasil. 0 bila asli kosong.
pub fn hemat_persen(asli: u64, hasil: u64) -> f64 {
    if asli == 0 {
        return 0.0;
    }
    (1.0 - hasil as f64 / asli as f64) * 100.0
}

/// Durasi `m:ss` atau `h:mm:ss`.
pub fn durasi(d: Duration) -> String {
    let s = d.as_secs();
    let (j, m, d) = (s / 3600, (s / 60) % 60, s % 60);
    if j > 0 {
        format!("{j}:{m:02}:{d:02}")
    } else {
        format!("{m}:{d:02}")
    }
}

pub fn resolusi(dimensi: Option<(u32, u32)>) -> String {
    match dimensi {
        Some((l, t)) => format!("{l}\u{d7}{t}"),
        None => "-".to_owned(),
    }
}

/// `sebelum -> sesudah`; tanpa panah bila belum ada hasil atau sama.
pub fn sebelum_sesudah(sebelum: &str, sesudah: Option<&str>) -> String {
    match sesudah {
        Some(s) if s != sebelum => format!("{sebelum} \u{2192} {s}"),
        _ => sebelum.to_owned(),
    }
}

#[cfg(test)]
mod uji {
    use super::*;

    #[test]
    fn ukuran_berkas() {
        let en = Bahasa::Inggris;
        assert_eq!(ukuran_dengan(0, en), "0 B");
        assert_eq!(ukuran_dengan(1023, en), "1023 B");
        assert_eq!(ukuran_dengan(1024, en), "1.00 KB");
        assert_eq!(ukuran_dengan(1536, en), "1.50 KB");
        assert_eq!(ukuran_dengan(15 * 1024 + 300, en), "15.3 KB");
        assert_eq!(ukuran_dengan(150 * 1024, en), "150 KB");
        assert_eq!(ukuran_dengan(1_530_000, en), "1.46 MB");
        assert_eq!(ukuran_dengan(3 << 30, en), "3.00 GB");
        assert_eq!(ukuran_dengan(1536, Bahasa::Indonesia), "1,50 KB");
        assert_eq!(ukuran_dengan(102_361, en), "100 KB");
        assert_eq!(ukuran_dengan(10_235, en), "10.0 KB");
    }

    #[test]
    fn persen_dan_hemat() {
        assert_eq!(persen_dengan(67.345, Bahasa::Inggris), "67.3%");
        assert_eq!(persen_dengan(-0.01, Bahasa::Inggris), "0.0%");
        assert_eq!(persen_dengan(-12.5, Bahasa::Indonesia), "-12,5%");
        assert_eq!(hemat_persen(1000, 250), 75.0);
        assert_eq!(hemat_persen(0, 10), 0.0);
        assert!(hemat_persen(100, 150) < 0.0);
    }

    #[test]
    fn durasi_dan_resolusi() {
        assert_eq!(durasi(Duration::from_secs(5)), "0:05");
        assert_eq!(durasi(Duration::from_secs(125)), "2:05");
        assert_eq!(durasi(Duration::from_secs(3725)), "1:02:05");
        assert_eq!(resolusi(Some((4000, 3000))), "4000\u{d7}3000");
        assert_eq!(resolusi(None), "-");
        assert_eq!(sebelum_sesudah("1 MB", Some("300 KB")), "1 MB \u{2192} 300 KB");
        assert_eq!(sebelum_sesudah("1 MB", Some("1 MB")), "1 MB");
        assert_eq!(sebelum_sesudah("1 MB", None), "1 MB");
    }
}
