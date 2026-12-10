//! Pratinjau: dekode gambar asli dan hasil `imagres_inti::pratinjau` menjadi
//! piksel RGBA untuk Slint. Gambar besar diperkecil supaya memori tetap wajar
//! (dua gambar 50 MP mentah = 400 MB; dibatasi ke sisi terpanjang 2560 px).

use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageReader};
use imagres_inti::{FormatKeluaran, Opsi};
use slint::{Rgba8Pixel, SharedPixelBuffer};

use crate::terjemah::{tr, trf};

pub const SISI_MAKS_TAMPILAN: u32 = 2560;

/// Ukuran tampilan yang muat dalam `maks` dengan rasio tetap; tidak diperbesar.
pub fn ukuran_tampilan(lebar: u32, tinggi: u32, maks: u32) -> (u32, u32) {
    let sisi = lebar.max(tinggi);
    if sisi <= maks || sisi == 0 {
        return (lebar.max(1), tinggi.max(1));
    }
    let skala = maks as f64 / sisi as f64;
    (((lebar as f64 * skala).round() as u32).max(1), ((tinggi as f64 * skala).round() as u32).max(1))
}

/// Gambar siap tampil (Send: dibuat di thread latar, dijadikan `slint::Image` di UI).
pub struct GambarTampil {
    pub piksel: SharedPixelBuffer<Rgba8Pixel>,
    /// Ukuran asli (sesudah rotasi EXIF), untuk zoom 100%.
    pub lebar_asli: u32,
    pub tinggi_asli: u32,
}

fn dekode(reader: ImageReader<impl std::io::BufRead + std::io::Seek>) -> Result<GambarTampil, String> {
    let reader = reader.with_guessed_format().map_err(|e| e.to_string())?;
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let orientasi = decoder.orientation().ok();
    let mut gambar = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    if let Some(o) = orientasi {
        gambar.apply_orientation(o);
    }
    let (la, ta) = (gambar.width(), gambar.height());
    let (l, t) = ukuran_tampilan(la, ta, SISI_MAKS_TAMPILAN);
    if (l, t) != (la, ta) {
        gambar = gambar.resize_exact(l, t, image::imageops::FilterType::Triangle);
    }
    let rgba = gambar.into_rgba8();
    let piksel = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height());
    Ok(GambarTampil { piksel, lebar_asli: la, tinggi_asli: ta })
}

pub fn dekode_berkas(jalur: &Path) -> Result<GambarTampil, String> {
    dekode(ImageReader::open(jalur).map_err(|e| e.to_string())?)
}

pub fn dekode_byte(byte: &[u8]) -> Result<GambarTampil, String> {
    dekode(ImageReader::new(Cursor::new(byte)))
}

/// Hasil lengkap satu permintaan pratinjau.
pub struct HasilPratinjau {
    /// `None` bila gambar asli tidak diminta (sudah ada di cache UI).
    pub asli: Option<Result<GambarTampil, String>>,
    pub hasil: Result<(GambarTampil, imagres_inti::Pratinjau), String>,
}

/// Kerjakan di thread latar: dekode asli (bila diminta) + kompres di memori + dekode hasil.
pub fn buat(jalur: &Path, opsi: &Opsi, dengan_asli: bool) -> HasilPratinjau {
    let asli = dengan_asli.then(|| dekode_berkas(jalur).map_err(|e| trf("Cannot open image: {0}", &[&e])));
    // Zopfli bisa memakan menit dan tidak mengubah piksel: dilewati di sini,
    // keterangan pratinjau menyebut ukurannya "before Zopfli".
    let zopfli = opsi.png_zopfli;
    let opsi = Opsi { png_zopfli: false, ..opsi.clone() };
    let hasil = match imagres_inti::pratinjau(jalur, &opsi) {
        Ok(mut p) => {
            // Zopfli masih bisa membuatnya lebih kecil dari aslinya: belum tentu dilewati.
            p.akan_dilewati &= !(zopfli && p.format == FormatKeluaran::Png);
            match dekode_byte(&p.byte) {
            Ok(g) => Ok((g, p)),
            Err(e) => Err(trf("Cannot display result: {0}", &[&e])),
        }
        }
        Err(e) => Err(if e.0.is_empty() { tr("Compression failed") } else { e.0 }),
    };
    HasilPratinjau { asli, hasil }
}

#[cfg(test)]
mod uji {
    use super::*;

    #[test]
    fn ukuran_tampilan_dibatasi() {
        assert_eq!(ukuran_tampilan(800, 600, 2560), (800, 600));
        assert_eq!(ukuran_tampilan(8000, 6000, 2560), (2560, 1920));
        assert_eq!(ukuran_tampilan(3000, 9000, 2560), (853, 2560));
        assert_eq!(ukuran_tampilan(100000, 1, 2560), (2560, 1));
        assert_eq!(ukuran_tampilan(0, 0, 2560), (1, 1));
    }

    #[test]
    fn dekode_dan_pratinjau_berkas_nyata() {
        let d = tempfile::tempdir().unwrap();
        let jalur = d.path().join("uji.png");
        let img = image::RgbImage::from_fn(3000, 200, |x, y| {
            image::Rgb([((x as f32 / 30.0).sin() * 120.0 + 128.0) as u8, (y % 200) as u8, 90])
        });
        img.save(&jalur).unwrap();
        let g = dekode_berkas(&jalur).unwrap();
        assert_eq!((g.lebar_asli, g.tinggi_asli), (3000, 200));
        assert_eq!((g.piksel.width(), g.piksel.height()), (2560, 171));

        let h = buat(&jalur, &Opsi::default(), true);
        assert!(h.asli.is_some_and(|a| a.is_ok()));
        assert!(buat(&jalur, &Opsi::default(), false).asli.is_none());
        let (gh, p) = h.hasil.expect("pratinjau berhasil");
        assert_eq!(gh.lebar_asli, 3000);
        assert!(p.ukuran_hasil() > 0);
        // Pratinjau tidak menulis apa pun ke folder.
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    }
}
