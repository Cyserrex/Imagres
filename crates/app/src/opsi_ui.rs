//! Pemetaan `Opsi` (inti) <-> `OpsiUi` (struct Slint, angka indeks combobox).
//!
//! UI menyimpan nilai untuk mode yang sedang tidak aktif (mis. lebar resize saat
//! resize mati); nilai itu tidak ada di `Opsi`, jadi disimpan di `Ingatan`.

use std::path::PathBuf;

use imagres_inti::{
    ChromaJpeg, EncoderJpeg, FormatKeluaran, LevelDeflateTiff, MetodeTiff, ModeKompresi, NasibAsli, Opsi, OpsiResize,
    PertahankanTanggal, Resize, SatuanUkuranMaks,
};
use serde::{Deserialize, Serialize};
use slint::SharedString;

use crate::OpsiUi;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ingatan {
    pub ukuran_maks_nilai: u64,
    pub ukuran_maks_satuan: SatuanUkuranMaks,
    pub resize_lebar: u32,
    pub resize_tinggi: u32,
    pub resize_persen_lebar: u32,
    pub resize_persen_tinggi: u32,
    pub resize_sisi: u32,
    pub jangan_perbesar: bool,
    pub nasib_asli: NasibAsli,
}

impl Default for Ingatan {
    fn default() -> Self {
        Self {
            ukuran_maks_nilai: 500,
            ukuran_maks_satuan: SatuanUkuranMaks::Kb,
            resize_lebar: 1920,
            resize_tinggi: 1080,
            resize_persen_lebar: 50,
            resize_persen_tinggi: 50,
            resize_sisi: 1920,
            jangan_perbesar: true,
            nasib_asli: NasibAsli::KeSampah,
        }
    }
}

fn satuan_ke_indeks(s: SatuanUkuranMaks) -> i32 {
    match s {
        SatuanUkuranMaks::Byte => 0,
        SatuanUkuranMaks::Kb => 1,
        SatuanUkuranMaks::Mb => 2,
        SatuanUkuranMaks::Persen => 3,
    }
}

fn indeks_ke_satuan(i: i32) -> SatuanUkuranMaks {
    match i {
        0 => SatuanUkuranMaks::Byte,
        2 => SatuanUkuranMaks::Mb,
        3 => SatuanUkuranMaks::Persen,
        _ => SatuanUkuranMaks::Kb,
    }
}

fn format_ke_indeks(f: FormatKeluaran) -> i32 {
    match f {
        FormatKeluaran::SamaDenganMasukan => 0,
        FormatKeluaran::Jpeg => 1,
        FormatKeluaran::Png => 2,
        FormatKeluaran::WebP => 3,
        FormatKeluaran::Tiff => 4,
    }
}

fn indeks_ke_format(i: i32) -> FormatKeluaran {
    match i {
        1 => FormatKeluaran::Jpeg,
        2 => FormatKeluaran::Png,
        3 => FormatKeluaran::WebP,
        4 => FormatKeluaran::Tiff,
        _ => FormatKeluaran::SamaDenganMasukan,
    }
}

fn chroma_ke_indeks(c: ChromaJpeg) -> i32 {
    match c {
        ChromaJpeg::Otomatis => 0,
        ChromaJpeg::Cs444 => 1,
        ChromaJpeg::Cs422 => 2,
        ChromaJpeg::Cs420 => 3,
        ChromaJpeg::Cs411 => 4,
    }
}

fn indeks_ke_chroma(i: i32) -> ChromaJpeg {
    match i {
        1 => ChromaJpeg::Cs444,
        2 => ChromaJpeg::Cs422,
        3 => ChromaJpeg::Cs420,
        4 => ChromaJpeg::Cs411,
        _ => ChromaJpeg::Otomatis,
    }
}

fn tiff_ke_indeks(m: MetodeTiff) -> i32 {
    match m {
        MetodeTiff::TanpaKompresi => 0,
        MetodeTiff::Lzw => 1,
        MetodeTiff::Deflate => 2,
        MetodeTiff::Packbits => 3,
    }
}

fn indeks_ke_tiff(i: i32) -> MetodeTiff {
    match i {
        0 => MetodeTiff::TanpaKompresi,
        2 => MetodeTiff::Deflate,
        3 => MetodeTiff::Packbits,
        _ => MetodeTiff::Lzw,
    }
}

fn deflate_ke_indeks(l: LevelDeflateTiff) -> i32 {
    match l {
        LevelDeflateTiff::Cepat => 0,
        LevelDeflateTiff::Seimbang => 1,
        LevelDeflateTiff::Terbaik => 2,
    }
}

fn indeks_ke_deflate(i: i32) -> LevelDeflateTiff {
    match i {
        0 => LevelDeflateTiff::Cepat,
        2 => LevelDeflateTiff::Terbaik,
        _ => LevelDeflateTiff::Seimbang,
    }
}

/// Indeks combobox mode resize: 0 tidak, 1 dimensi, 2 persen, 3 sisi pendek,
/// 4 sisi panjang, 5 lebar tetap, 6 tinggi tetap.
fn resize_ke_indeks(r: Option<&OpsiResize>) -> i32 {
    match r.map(|r| r.mode) {
        None => 0,
        Some(Resize::Dimensi { .. }) => 1,
        Some(Resize::Persen { .. }) => 2,
        Some(Resize::SisiPendek(_)) => 3,
        Some(Resize::SisiPanjang(_)) => 4,
        Some(Resize::LebarTetap(_)) => 5,
        Some(Resize::TinggiTetap(_)) => 6,
    }
}

fn kuat(v: i32, min: i32, maks: i32) -> u32 {
    v.clamp(min, maks) as u32
}

fn ke_i32(v: u64) -> i32 {
    v.min(i32::MAX as u64) as i32
}

pub fn ke_ui(opsi: &Opsi, ingat: &Ingatan) -> OpsiUi {
    let mut ing = ingat.clone();
    // Nilai aktif di Opsi menimpa ingatan.
    if let ModeKompresi::UkuranMaks { nilai, satuan } = opsi.mode {
        ing.ukuran_maks_nilai = nilai;
        ing.ukuran_maks_satuan = satuan;
    }
    if let Some(r) = &opsi.resize {
        ing.jangan_perbesar = r.jangan_perbesar;
        match r.mode {
            Resize::Dimensi { lebar, tinggi } => {
                ing.resize_lebar = lebar;
                ing.resize_tinggi = tinggi;
            }
            Resize::Persen { lebar, tinggi } => {
                ing.resize_persen_lebar = lebar;
                ing.resize_persen_tinggi = tinggi;
            }
            Resize::SisiPendek(s) | Resize::SisiPanjang(s) => ing.resize_sisi = s,
            Resize::LebarTetap(l) => ing.resize_lebar = l,
            Resize::TinggiTetap(t) => ing.resize_tinggi = t,
        }
    }
    if let Some(n) = opsi.nasib_asli {
        ing.nasib_asli = n;
    }

    OpsiUi {
        mode_kompresi: match opsi.mode {
            ModeKompresi::Kualitas => 0,
            ModeKompresi::UkuranMaks { .. } => 1,
            ModeKompresi::Visual => 2,
        },
        ukuran_maks_nilai: ke_i32(ing.ukuran_maks_nilai),
        ukuran_maks_satuan: satuan_ke_indeks(ing.ukuran_maks_satuan),
        lossless: opsi.lossless,
        metadata: opsi.pertahankan_metadata,
        hapus_gps: opsi.hapus_gps,
        jpeg_kualitas: opsi.jpeg_kualitas as i32,
        jpeg_chroma: chroma_ke_indeks(opsi.jpeg_chroma),
        jpeg_progresif: opsi.jpeg_progresif,
        jpeg_encoder: i32::from(opsi.jpeg_encoder == EncoderJpeg::Jpegli),
        png_kualitas: opsi.png_kualitas as i32,
        png_level: opsi.png_level_optimasi as i32,
        png_zopfli: opsi.png_zopfli,
        webp_kualitas: opsi.webp_kualitas as i32,
        tiff_metode: tiff_ke_indeks(opsi.tiff_metode),
        tiff_deflate: deflate_ke_indeks(opsi.tiff_level_deflate),
        resize_mode: resize_ke_indeks(opsi.resize.as_ref()),
        resize_lebar: ing.resize_lebar as i32,
        resize_tinggi: ing.resize_tinggi as i32,
        resize_persen_lebar: ing.resize_persen_lebar as i32,
        resize_persen_tinggi: ing.resize_persen_tinggi as i32,
        resize_sisi: ing.resize_sisi as i32,
        jangan_perbesar: ing.jangan_perbesar,
        folder_keluaran: SharedString::from(opsi.folder_keluaran.to_string_lossy().as_ref()),
        folder_sama: opsi.folder_sama_dengan_masukan,
        pertahankan_struktur: opsi.pertahankan_struktur,
        akhiran: SharedString::from(opsi.akhiran.as_str()),
        format: format_ke_indeks(opsi.format),
        lewati_lebih_besar: opsi.lewati_jika_lebih_besar,
        tanggal_dibuat: opsi.tanggal.dibuat,
        tanggal_diubah: opsi.tanggal.diubah,
        tanggal_diakses: opsi.tanggal.diakses,
        pindah_asli: opsi.nasib_asli.is_some(),
        nasib_asli: match ing.nasib_asli {
            NasibAsli::KeSampah => 0,
            NasibAsli::Hapus => 1,
        },
    }
}

pub fn dari_ui(ui: &OpsiUi) -> (Opsi, Ingatan) {
    let ing = Ingatan {
        ukuran_maks_nilai: ui.ukuran_maks_nilai.max(1) as u64,
        ukuran_maks_satuan: indeks_ke_satuan(ui.ukuran_maks_satuan),
        resize_lebar: kuat(ui.resize_lebar, 1, i32::MAX),
        resize_tinggi: kuat(ui.resize_tinggi, 1, i32::MAX),
        resize_persen_lebar: kuat(ui.resize_persen_lebar, 1, 1000),
        resize_persen_tinggi: kuat(ui.resize_persen_tinggi, 1, 1000),
        resize_sisi: kuat(ui.resize_sisi, 1, i32::MAX),
        jangan_perbesar: ui.jangan_perbesar,
        nasib_asli: if ui.nasib_asli == 1 { NasibAsli::Hapus } else { NasibAsli::KeSampah },
    };
    let mode_resize = match ui.resize_mode {
        1 => Some(Resize::Dimensi { lebar: ing.resize_lebar, tinggi: ing.resize_tinggi }),
        2 => Some(Resize::Persen { lebar: ing.resize_persen_lebar, tinggi: ing.resize_persen_tinggi }),
        3 => Some(Resize::SisiPendek(ing.resize_sisi)),
        4 => Some(Resize::SisiPanjang(ing.resize_sisi)),
        5 => Some(Resize::LebarTetap(ing.resize_lebar)),
        6 => Some(Resize::TinggiTetap(ing.resize_tinggi)),
        _ => None,
    };
    let opsi = Opsi {
        folder_keluaran: PathBuf::from(ui.folder_keluaran.trim()),
        folder_sama_dengan_masukan: ui.folder_sama,
        pertahankan_struktur: ui.pertahankan_struktur,
        folder_dasar: PathBuf::new(),
        akhiran: ui.akhiran.to_string(),
        format: indeks_ke_format(ui.format),
        lewati_jika_lebih_besar: ui.lewati_lebih_besar,
        nasib_asli: ui.pindah_asli.then_some(ing.nasib_asli),
        tanggal: PertahankanTanggal {
            dibuat: ui.tanggal_dibuat,
            diubah: ui.tanggal_diubah,
            diakses: ui.tanggal_diakses,
        },
        mode: match ui.mode_kompresi {
            1 => ModeKompresi::UkuranMaks { nilai: ing.ukuran_maks_nilai, satuan: ing.ukuran_maks_satuan },
            2 => ModeKompresi::Visual,
            _ => ModeKompresi::Kualitas,
        },
        lossless: ui.lossless,
        pertahankan_metadata: ui.metadata,
        hapus_gps: ui.hapus_gps,
        jpeg_kualitas: kuat(ui.jpeg_kualitas, 0, 100),
        jpeg_chroma: indeks_ke_chroma(ui.jpeg_chroma),
        jpeg_progresif: ui.jpeg_progresif,
        jpeg_encoder: if ui.jpeg_encoder == 1 { EncoderJpeg::Jpegli } else { EncoderJpeg::Mozjpeg },
        png_kualitas: kuat(ui.png_kualitas, 0, 100),
        png_level_optimasi: kuat(ui.png_level, 0, 6) as u8,
        png_zopfli: ui.png_zopfli,
        webp_kualitas: kuat(ui.webp_kualitas, 0, 100),
        tiff_metode: indeks_ke_tiff(ui.tiff_metode),
        tiff_level_deflate: indeks_ke_deflate(ui.tiff_deflate),
        resize: mode_resize.map(|mode| OpsiResize { mode, jangan_perbesar: ing.jangan_perbesar }),
    };
    (opsi, ing)
}

/// Bandingkan dua `Opsi` (tidak mengimplementasikan PartialEq).
pub fn opsi_sama(a: &Opsi, b: &Opsi) -> bool {
    serde_json::to_value(a).ok() == serde_json::to_value(b).ok()
}

#[cfg(test)]
mod uji {
    use super::*;

    fn bolak_balik(opsi: &Opsi) -> Opsi {
        let ui = ke_ui(opsi, &Ingatan::default());
        dari_ui(&ui).0
    }

    #[test]
    fn bawaan_bolak_balik() {
        let o = Opsi::default();
        assert!(opsi_sama(&o, &bolak_balik(&o)));
    }

    #[test]
    fn semua_mode_resize_bolak_balik() {
        let mode = [
            Resize::Dimensi { lebar: 800, tinggi: 600 },
            Resize::Persen { lebar: 25, tinggi: 75 },
            Resize::SisiPendek(720),
            Resize::SisiPanjang(2048),
            Resize::LebarTetap(1000),
            Resize::TinggiTetap(500),
        ];
        for (i, m) in mode.into_iter().enumerate() {
            let o = Opsi { resize: Some(OpsiResize { mode: m, jangan_perbesar: i % 2 == 0 }), ..Opsi::default() };
            let ui = ke_ui(&o, &Ingatan::default());
            assert_eq!(ui.resize_mode, i as i32 + 1);
            assert!(opsi_sama(&o, &dari_ui(&ui).0), "mode {m:?}");
        }
    }

    #[test]
    fn semua_kolom_lain_bolak_balik() {
        let o = Opsi {
            folder_keluaran: PathBuf::from(r"D:\hasil kompres"),
            folder_sama_dengan_masukan: true,
            pertahankan_struktur: true,
            akhiran: "_min".into(),
            format: FormatKeluaran::Tiff,
            lewati_jika_lebih_besar: false,
            nasib_asli: Some(NasibAsli::Hapus),
            tanggal: PertahankanTanggal { dibuat: true, diubah: false, diakses: true },
            mode: ModeKompresi::UkuranMaks { nilai: 2, satuan: SatuanUkuranMaks::Mb },
            lossless: true,
            pertahankan_metadata: false,
            hapus_gps: true,
            jpeg_kualitas: 33,
            jpeg_chroma: ChromaJpeg::Cs420,
            jpeg_progresif: false,
            jpeg_encoder: EncoderJpeg::Jpegli,
            png_kualitas: 44,
            png_level_optimasi: 6,
            png_zopfli: true,
            webp_kualitas: 55,
            tiff_metode: MetodeTiff::Packbits,
            tiff_level_deflate: LevelDeflateTiff::Terbaik,
            ..Opsi::default()
        };
        assert!(opsi_sama(&o, &bolak_balik(&o)));
        for f in 0..5 {
            for c in 0..5 {
                let mut ui = ke_ui(&o, &Ingatan::default());
                ui.format = f;
                ui.jpeg_chroma = c;
                ui.ukuran_maks_satuan = c % 4;
                ui.tiff_metode = c % 4;
                ui.tiff_deflate = c % 3;
                let (balik, ing) = dari_ui(&ui);
                let ui2 = ke_ui(&balik, &ing);
                assert_eq!((ui2.format, ui2.jpeg_chroma, ui2.ukuran_maks_satuan), (f, c, c % 4));
                assert_eq!((ui2.tiff_metode, ui2.tiff_deflate), (c % 4, c % 3));
            }
        }
    }

    #[test]
    fn nilai_mode_tidak_aktif_diingat() {
        let o = Opsi::default();
        let mut ui = ke_ui(&o, &Ingatan::default());
        ui.resize_mode = 0;
        ui.resize_sisi = 1234;
        ui.mode_kompresi = 0;
        ui.ukuran_maks_nilai = 77;
        ui.pindah_asli = false;
        ui.nasib_asli = 1;
        let (opsi, ing) = dari_ui(&ui);
        assert!(opsi.resize.is_none());
        assert_eq!(opsi.mode, ModeKompresi::Kualitas);
        let visual = Opsi { mode: ModeKompresi::Visual, ..Opsi::default() };
        assert_eq!(dari_ui(&ke_ui(&visual, &Ingatan::default())).0.mode, ModeKompresi::Visual);
        assert_eq!(opsi.nasib_asli, None);
        let ui2 = ke_ui(&opsi, &ing);
        assert_eq!(ui2.resize_sisi, 1234);
        assert_eq!(ui2.ukuran_maks_nilai, 77);
        assert_eq!(ui2.nasib_asli, 1);
    }

    #[test]
    fn nilai_di_luar_batas_dipotong() {
        let mut ui = ke_ui(&Opsi::default(), &Ingatan::default());
        ui.jpeg_kualitas = 150;
        ui.png_level = 9;
        ui.webp_kualitas = -5;
        ui.resize_mode = 4;
        ui.resize_sisi = 0;
        ui.folder_keluaran = "  D:\\x  ".into();
        let (o, _) = dari_ui(&ui);
        assert_eq!(o.jpeg_kualitas, 100);
        assert_eq!(o.png_level_optimasi, 6);
        assert_eq!(o.webp_kualitas, 0);
        assert_eq!(o.resize.unwrap().mode, Resize::SisiPanjang(1));
        assert_eq!(o.folder_keluaran, PathBuf::from(r"D:\x"));
    }
}
