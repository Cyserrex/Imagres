//! Terjemahan teks dari sisi Rust. Teks di `.slint` diterjemahkan Slint lewat
//! `@tr` + terjemahan terbundel; teks yang dibentuk di Rust (status baris,
//! ringkasan, pesan dialog) memakai `tr`/`trf` di sini dengan berkas `.po` yang SAMA,
//! jadi cukup satu berkas terjemahan.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

const PO_INDONESIA: &str = include_str!("../lang/id/LC_MESSAGES/imagres_app.po");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bahasa {
    Inggris,
    Indonesia,
}

impl Bahasa {
    /// Kode untuk `slint::select_bundled_translation` ("" = bahasa asli/Inggris).
    pub fn kode_slint(self) -> &'static str {
        match self {
            Bahasa::Inggris => "",
            Bahasa::Indonesia => "id",
        }
    }
}

/// Pilihan bahasa di Preferensi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PilihanBahasa {
    #[default]
    Sistem,
    Inggris,
    Indonesia,
}

impl PilihanBahasa {
    /// Bahasa efektif. `locale_sistem` mis. "id-ID", "en-US".
    pub fn tentukan(self, locale_sistem: Option<&str>) -> Bahasa {
        match self {
            PilihanBahasa::Inggris => Bahasa::Inggris,
            PilihanBahasa::Indonesia => Bahasa::Indonesia,
            PilihanBahasa::Sistem => match locale_sistem {
                Some(l) if l.to_ascii_lowercase().starts_with("id") || l.to_ascii_lowercase().starts_with("in-") => {
                    Bahasa::Indonesia
                }
                _ => Bahasa::Inggris,
            },
        }
    }

    pub fn indeks(self) -> i32 {
        match self {
            PilihanBahasa::Sistem => 0,
            PilihanBahasa::Inggris => 1,
            PilihanBahasa::Indonesia => 2,
        }
    }

    pub fn dari_indeks(i: i32) -> Self {
        match i {
            1 => PilihanBahasa::Inggris,
            2 => PilihanBahasa::Indonesia,
            _ => PilihanBahasa::Sistem,
        }
    }
}

static AKTIF: AtomicU8 = AtomicU8::new(0);

pub fn bahasa_aktif() -> Bahasa {
    match AKTIF.load(Ordering::Relaxed) {
        1 => Bahasa::Indonesia,
        _ => Bahasa::Inggris,
    }
}

pub fn atur_bahasa(b: Bahasa) {
    AKTIF.store(if b == Bahasa::Indonesia { 1 } else { 0 }, Ordering::Relaxed);
}

fn kamus() -> &'static HashMap<String, String> {
    static KAMUS: OnceLock<HashMap<String, String>> = OnceLock::new();
    KAMUS.get_or_init(|| urai_po(PO_INDONESIA))
}

/// Terjemahkan `teks` (msgid bahasa Inggris) ke bahasa aktif.
pub fn tr(teks: &str) -> String {
    terjemahkan(teks, bahasa_aktif())
}

pub fn terjemahkan(teks: &str, bahasa: Bahasa) -> String {
    match bahasa {
        Bahasa::Inggris => teks.to_owned(),
        Bahasa::Indonesia => match kamus().get(teks) {
            Some(t) if !t.is_empty() => t.clone(),
            _ => teks.to_owned(),
        },
    }
}

/// `tr` lalu ganti `{0}`, `{1}`, ... dengan argumen.
pub fn trf(teks: &str, argumen: &[&str]) -> String {
    let mut hasil = tr(teks);
    for (i, a) in argumen.iter().enumerate() {
        hasil = hasil.replace(&format!("{{{i}}}"), a);
    }
    hasil
}

/// Urai berkas gettext `.po` sederhana (tanpa konteks/jamak) ke msgid -> msgstr.
pub fn urai_po(isi: &str) -> HashMap<String, String> {
    #[derive(PartialEq)]
    enum Bagian {
        Tidak,
        Id,
        Str,
    }
    let mut peta = HashMap::new();
    let (mut id, mut str_) = (String::new(), String::new());
    let mut bagian = Bagian::Tidak;
    let mut simpan = |id: &mut String, str_: &mut String| {
        if !id.is_empty() {
            peta.insert(std::mem::take(id), std::mem::take(str_));
        } else {
            str_.clear();
        }
    };
    for baris in isi.lines() {
        let baris = baris.trim();
        if baris.is_empty() || baris.starts_with('#') {
            continue;
        }
        if let Some(sisa) = baris.strip_prefix("msgid ") {
            if bagian == Bagian::Str {
                simpan(&mut id, &mut str_);
            }
            id = buka_kutip(sisa);
            bagian = Bagian::Id;
        } else if let Some(sisa) = baris.strip_prefix("msgstr ") {
            str_ = buka_kutip(sisa);
            bagian = Bagian::Str;
        } else if baris.starts_with('"') {
            match bagian {
                Bagian::Id => id.push_str(&buka_kutip(baris)),
                Bagian::Str => str_.push_str(&buka_kutip(baris)),
                Bagian::Tidak => {}
            }
        }
    }
    if bagian == Bagian::Str {
        simpan(&mut id, &mut str_);
    }
    peta
}

/// `"a\"b\n"` -> `a"b` + baris baru.
fn buka_kutip(s: &str) -> String {
    let s = s.trim();
    let s = s.strip_prefix('"').unwrap_or(s);
    let s = s.strip_suffix('"').unwrap_or(s);
    let mut hasil = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => hasil.push('\n'),
                Some('t') => hasil.push('\t'),
                Some(lain) => hasil.push(lain),
                None => {}
            }
        } else {
            hasil.push(c);
        }
    }
    hasil
}

#[cfg(test)]
mod uji {
    use super::*;
    use std::fs;
    use std::path::Path;

    #[test]
    fn urai_po_dasar() {
        let po = "msgid \"\"\nmsgstr \"Content-Type: text/plain\\n\"\n\n# komentar\nmsgid \"Hello\"\nmsgstr \"Halo\"\n\nmsgid \"\"\n\"Two \"\n\"lines\"\nmsgstr \"Dua \\\"baris\\\"\"\n";
        let p = urai_po(po);
        assert_eq!(p.get("Hello").map(String::as_str), Some("Halo"));
        assert_eq!(p.get("Two lines").map(String::as_str), Some("Dua \"baris\""));
        assert!(!p.contains_key(""));
    }

    #[test]
    fn pilihan_bahasa_sistem() {
        assert_eq!(PilihanBahasa::Sistem.tentukan(Some("id-ID")), Bahasa::Indonesia);
        assert_eq!(PilihanBahasa::Sistem.tentukan(Some("en-US")), Bahasa::Inggris);
        assert_eq!(PilihanBahasa::Sistem.tentukan(None), Bahasa::Inggris);
        assert_eq!(PilihanBahasa::Inggris.tentukan(Some("id-ID")), Bahasa::Inggris);
        for i in 0..3 {
            assert_eq!(PilihanBahasa::dari_indeks(i).indeks(), i);
        }
    }

    #[test]
    fn terjemahan_dan_argumen() {
        assert_eq!(terjemahkan("Compress", Bahasa::Indonesia), "Kompres");
        assert_eq!(terjemahkan("Compress", Bahasa::Inggris), "Compress");
        assert_eq!(terjemahkan("tidak ada di kamus", Bahasa::Indonesia), "tidak ada di kamus");
    }

    /// Ambil semua literal string sesudah `penanda` (mis. `@tr(`) dari `isi`.
    fn ambil_literal(isi: &str, penanda: &str) -> Vec<String> {
        let mut hasil = Vec::new();
        let mut sisa = isi;
        while let Some(i) = sisa.find(penanda) {
            // Lewati pemanggilan seperti `xtr(` (penanda harus diawali bukan-huruf).
            let sebelum = sisa[..i].chars().last();
            sisa = &sisa[i + penanda.len()..];
            if sebelum.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-') {
                continue;
            }
            let t = sisa.trim_start();
            let Some(t) = t.strip_prefix('"') else { continue };
            let mut lit = String::new();
            let mut chars = t.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => match chars.next() {
                        Some('n') => lit.push('\n'),
                        Some(x) => lit.push(x),
                        None => break,
                    },
                    '"' => break,
                    c => lit.push(c),
                }
            }
            hasil.push(lit);
        }
        hasil
    }

    fn baca_semua(folder: &Path, ekstensi: &str) -> Vec<(String, String)> {
        let mut v = Vec::new();
        for e in fs::read_dir(folder).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == ekstensi) {
                v.push((p.display().to_string(), fs::read_to_string(&p).unwrap()));
            }
        }
        v
    }

    /// Setiap teks `@tr(...)` di .slint dan `tr(...)`/`trf(...)` di Rust harus
    /// punya terjemahan Indonesia yang tidak kosong.
    #[test]
    fn semua_teks_punya_terjemahan() {
        let akar = Path::new(env!("CARGO_MANIFEST_DIR"));
        let kamus = urai_po(PO_INDONESIA);
        let mut hilang = Vec::new();
        let mut jumlah = 0;
        for (nama, isi) in baca_semua(&akar.join("ui"), "slint") {
            for lit in ambil_literal(&isi, "@tr(") {
                jumlah += 1;
                if kamus.get(&lit).is_none_or(|s| s.is_empty()) {
                    hilang.push(format!("{nama}: {lit:?}"));
                }
            }
        }
        for (nama, isi) in baca_semua(&akar.join("src"), "rs") {
            if nama.ends_with("terjemah.rs") {
                continue;
            }
            for penanda in ["tr(", "trf("] {
                for lit in ambil_literal(&isi, penanda) {
                    jumlah += 1;
                    if kamus.get(&lit).is_none_or(|s| s.is_empty()) {
                        hilang.push(format!("{nama}: {lit:?}"));
                    }
                }
            }
        }
        assert!(jumlah > 50, "terlalu sedikit teks ditemukan ({jumlah}), pemindai rusak?");
        assert!(hilang.is_empty(), "teks tanpa terjemahan Indonesia:\n{}", hilang.join("\n"));
    }
}
