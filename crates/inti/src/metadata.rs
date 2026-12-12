//! Buang metadata dari berkas ASLI tanpa menyentuh data gambarnya.
//!
//! Dipakai bila berkas asli yang dipakai sebagai hasil (hasil kompresi tidak
//! lebih kecil, atau berkas sudah di bawah batas ukuran) padahal pengguna
//! memilih membuang metadata. Aturannya sama dengan jalur encoder: yang dibawa
//! hanya profil warna dan orientasi JPEG (tanpa keduanya warna/arah berubah).
//!
//! `None` = struktur berkas tidak dikenali; pemanggil memutuskan jalan lain.

use std::borrow::Cow;

use image::metadata::Orientation;

use crate::mesin::exif_orientasi;
use crate::opsi::FormatKeluaran;

const AWALAN_EXIF: &[u8] = b"Exif\0\0";
const AWALAN_ICC: &[u8] = b"ICC_PROFILE\0";
const AWALAN_JFIF: &[u8] = b"JFIF\0";

pub(crate) fn buang(isi: &[u8], format: FormatKeluaran) -> Option<Vec<u8>> {
    match format {
        FormatKeluaran::Jpeg => jpeg(isi),
        FormatKeluaran::Png => png(isi),
        FormatKeluaran::WebP => webp(isi),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// JPEG

fn jpeg(b: &[u8]) -> Option<Vec<u8>> {
    if !b.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut keluar = Vec::with_capacity(b.len());
    keluar.extend_from_slice(&[0xFF, 0xD8]);

    // Segmen sebelum data gambar.
    let mut i = 2;
    loop {
        let (a, n) = (*b.get(i)?, *b.get(i + 1)?);
        if a != 0xFF {
            return None;
        }
        match n {
            0xFF => i += 1, // byte pengisi
            0xD9 => {
                keluar.extend_from_slice(&[0xFF, 0xD9]);
                return Some(keluar);
            }
            0x01 | 0xD0..=0xD7 => i += 2,
            _ => {
                let p = u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]) as usize;
                if p < 2 {
                    return None;
                }
                let seg = b.get(i..i + 2 + p)?;
                i += 2 + p;
                if n == 0xDA {
                    keluar.extend_from_slice(seg);
                    break;
                }
                if let Some(s) = segmen_dibawa(n, seg) {
                    keluar.extend_from_slice(&s);
                }
            }
        }
    }

    // Data gambar (bisa beberapa scan) sampai EOI. Sesudah EOI biasanya ada
    // gambar MPF (pratinjau, peta kedalaman) lengkap dengan EXIF-nya: dibuang.
    loop {
        let mut j = i;
        let penanda = loop {
            let Some(&x) = b.get(j) else { break None };
            if x != 0xFF {
                j += 1;
                continue;
            }
            match b.get(j + 1) {
                None => break None,
                Some(0x00 | 0xD0..=0xD7) => j += 2,
                Some(0xFF) => j += 1,
                Some(&n) => break Some(n),
            }
        };
        let Some(n) = penanda else {
            // Berkas terpotong tanpa EOI: biarkan terpotong seperti aslinya.
            keluar.extend_from_slice(&b[i..]);
            return Some(keluar);
        };
        keluar.extend_from_slice(&b[i..j]);
        if n == 0xD9 {
            keluar.extend_from_slice(&[0xFF, 0xD9]);
            return Some(keluar);
        }
        let p = u16::from_be_bytes([*b.get(j + 2)?, *b.get(j + 3)?]) as usize;
        if p < 2 {
            return None;
        }
        let seg = b.get(j..j + 2 + p)?;
        // APPn/komentar di antara scan juga metadata.
        if !matches!(n, 0xE0..=0xEF | 0xFE) {
            keluar.extend_from_slice(seg);
        }
        i = j + 2 + p;
    }
}

/// Segmen sebelum SOS yang tetap ditulis (`seg` lengkap dengan penanda dan panjang).
fn segmen_dibawa(n: u8, seg: &[u8]) -> Option<Cow<'_, [u8]>> {
    let isi = &seg[4..];
    match n {
        0xE0 if isi.starts_with(AWALAN_JFIF) => Some(Cow::Borrowed(seg)),
        // Orientasi tetap dibawa, sendirian.
        0xE1 if isi.starts_with(AWALAN_EXIF) => {
            let o = Orientation::from_exif_chunk(&isi[AWALAN_EXIF.len()..])?;
            if o == Orientation::NoTransforms {
                return None;
            }
            let data = [AWALAN_EXIF, &exif_orientasi(o)].concat();
            let mut s = vec![0xFF, 0xE1];
            s.extend_from_slice(&((data.len() + 2) as u16).to_be_bytes());
            s.extend_from_slice(&data);
            Some(Cow::Owned(s))
        }
        0xE2 if isi.starts_with(AWALAN_ICC) => Some(Cow::Borrowed(seg)),
        // Adobe: menentukan cara membaca warna (YCbCr/CMYK), bukan metadata.
        0xEE => Some(Cow::Borrowed(seg)),
        0xE0..=0xEF | 0xFE => None,
        _ => Some(Cow::Borrowed(seg)),
    }
}

// ---------------------------------------------------------------------------
// PNG

fn png(b: &[u8]) -> Option<Vec<u8>> {
    const TANDA: &[u8] = b"\x89PNG\r\n\x1a\n";
    if !b.starts_with(TANDA) {
        return None;
    }
    let mut keluar = TANDA.to_vec();
    let mut i = TANDA.len();
    while i + 12 <= b.len() {
        let panjang = u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
        let akhir = i.checked_add(12)?.checked_add(panjang)?;
        let chunk = b.get(i..akhir)?;
        let jenis = &chunk[4..8];
        // Profil warna (iCCP, sRGB, gAMA, cHRM) dan chunk APNG tetap.
        if !matches!(jenis, b"eXIf" | b"tEXt" | b"zTXt" | b"iTXt" | b"tIME") {
            keluar.extend_from_slice(chunk);
        }
        i = akhir;
        if jenis == b"IEND" {
            return Some(keluar);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// WebP

fn webp(b: &[u8]) -> Option<Vec<u8>> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WEBP" {
        return None;
    }
    let mut keluar = b[..12].to_vec();
    let mut vp8x = None;
    let mut i = 12;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let panjang = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        let data_akhir = i.checked_add(8)?.checked_add(panjang)?;
        if data_akhir > b.len() {
            return None;
        }
        // Byte pengisi untuk panjang ganjil (bisa hilang di ujung berkas).
        let akhir = (data_akhir + (panjang & 1)).min(b.len());
        if id != b"EXIF" && id != b"XMP " {
            if id == b"VP8X" {
                vp8x = Some(keluar.len());
            }
            keluar.extend_from_slice(&b[i..akhir]);
        }
        i = akhir;
    }
    // Bendera VP8X: EXIF (0x08) dan XMP (0x04) tidak ada lagi.
    if let Some(v) = vp8x {
        if let Some(bendera) = keluar.get_mut(v + 8) {
            *bendera &= !(0x08 | 0x04);
        }
    }
    let riff = u32::try_from(keluar.len() - 8).ok()?;
    keluar[4..8].copy_from_slice(&riff.to_le_bytes());
    Some(keluar)
}

#[cfg(test)]
mod uji {
    use super::*;
    use crate::gps::uji::{exif_contoh, sisipkan_exif_jpeg};
    use std::io::Cursor;

    fn foto(lebar: u32, tinggi: u32) -> image::RgbImage {
        image::RgbImage::from_fn(lebar, tinggi, |x, y| {
            let v = |a: f32| a.clamp(0.0, 255.0) as u8;
            image::Rgb([v(120.0 + 80.0 * (x as f32 / 9.0).sin()), v(100.0 + 60.0 * (y as f32 / 7.0).cos()), 140])
        })
    }

    fn jpeg_kecil() -> Vec<u8> {
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 90).encode_image(&foto(64, 48)).unwrap();
        jpg
    }

    fn segmen_app(b: &[u8]) -> Vec<(u8, Vec<u8>)> {
        let mut v = Vec::new();
        let mut i = 2;
        while i + 4 <= b.len() && b[i] == 0xFF && b[i + 1] != 0xDA {
            let p = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
            v.push((b[i + 1], b[i + 4..i + 2 + p].to_vec()));
            i += 2 + p;
        }
        v
    }

    #[test]
    fn jpeg_buang_exif_xmp_komentar_dan_ekor_mpf_piksel_sama() {
        let jpg = jpeg_kecil();
        let mut b = sisipkan_exif_jpeg(&jpg, &exif_contoh());
        // Sisipkan XMP, komentar, dan ICC sesudah SOI+EXIF.
        let sisip = |b: &mut Vec<u8>, n: u8, isi: &[u8]| {
            let mut s = vec![0xFF, n];
            s.extend_from_slice(&((isi.len() + 2) as u16).to_be_bytes());
            s.extend_from_slice(isi);
            b.splice(2..2, s);
        };
        sisip(&mut b, 0xE1, b"http://ns.adobe.com/xap/1.0/\0<x exif:GPSLatitude=\"3\"/>");
        sisip(&mut b, 0xFE, b"komentar");
        sisip(&mut b, 0xE2, b"ICC_PROFILE\0\x01\x01profil");
        // Gambar kedua (MPF) sesudah EOI.
        b.extend_from_slice(&sisipkan_exif_jpeg(&jpg, &exif_contoh()));

        let bersih = buang(&b, FormatKeluaran::Jpeg).unwrap();
        let app = segmen_app(&bersih);
        assert!(app.iter().all(|(n, _)| *n != 0xE1 && *n != 0xFE), "{:?}", app.iter().map(|a| a.0).collect::<Vec<_>>());
        assert!(app.iter().any(|(n, isi)| *n == 0xE2 && isi.starts_with(AWALAN_ICC)));
        assert!(bersih.ends_with(&[0xFF, 0xD9]));
        assert!(!crate::gps::ada_gps(&bersih));
        assert!(bersih.windows(8).all(|w| w != b"komentar"));
        // Ekor MPF terbuang: panjangnya kira-kira satu gambar.
        assert!(bersih.len() < jpg.len() + 200, "{} vs {}", bersih.len(), jpg.len());
        let piksel = |b: &[u8]| image::load_from_memory(b).unwrap().to_rgb8().into_raw();
        assert_eq!(piksel(&bersih), piksel(&jpg));
    }

    #[test]
    fn jpeg_orientasi_tetap_dibawa() {
        let jpg = jpeg_kecil();
        let b = sisipkan_exif_jpeg(&jpg, &exif_orientasi(Orientation::Rotate90));
        let bersih = buang(&b, FormatKeluaran::Jpeg).unwrap();
        let app = segmen_app(&bersih);
        let exif = app.iter().find(|(n, _)| *n == 0xE1).expect("EXIF orientasi");
        assert_eq!(Orientation::from_exif_chunk(&exif.1[6..]), Some(Orientation::Rotate90));
    }

    #[test]
    fn png_buang_teks_dan_exif_crc_tetap_sah() {
        let mut png = Vec::new();
        foto(16, 16).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let iend = png.len() - 12;
        let chunk = |jenis: &[u8], data: &[u8]| {
            let mut c = (data.len() as u32).to_be_bytes().to_vec();
            c.extend_from_slice(jenis);
            c.extend_from_slice(data);
            c.extend_from_slice(&[0, 0, 0, 0]);
            c
        };
        let mut b = png[..iend].to_vec();
        b.extend(chunk(b"eXIf", &exif_contoh()));
        b.extend(chunk(b"tEXt", b"Comment\0rahasia"));
        b.extend_from_slice(&png[iend..]);
        let bersih = buang(&b, FormatKeluaran::Png).unwrap();
        assert_eq!(bersih, png);
    }

    #[test]
    fn webp_buang_exif_dan_bendera_vp8x() {
        // VP8X (bendera EXIF) + VP8L kecil + EXIF.
        let mut lossless = Vec::new();
        image::codecs::webp::WebPEncoder::new_lossless(&mut lossless).encode(foto(8, 8).as_raw(), 8, 8, image::ExtendedColorType::Rgb8).unwrap();
        let vp8l = &lossless[12..];
        let mut isi = b"WEBP".to_vec();
        isi.extend_from_slice(b"VP8X");
        isi.extend_from_slice(&10u32.to_le_bytes());
        isi.extend_from_slice(&[0x08, 0, 0, 0, 7, 0, 0, 7, 0, 0]);
        isi.extend_from_slice(vp8l);
        let exif = exif_contoh();
        isi.extend_from_slice(b"EXIF");
        isi.extend_from_slice(&(exif.len() as u32).to_le_bytes());
        isi.extend_from_slice(&exif);
        if exif.len() % 2 == 1 {
            isi.push(0);
        }
        let mut b = b"RIFF".to_vec();
        b.extend_from_slice(&(isi.len() as u32).to_le_bytes());
        b.extend_from_slice(&isi);

        let bersih = buang(&b, FormatKeluaran::WebP).unwrap();
        assert!(!crate::gps::ada_gps(&bersih));
        assert_eq!(bersih[12 + 8] & 0x08, 0);
        assert_eq!(u32::from_le_bytes(bersih[4..8].try_into().unwrap()) as usize, bersih.len() - 8);
        image::load_from_memory_with_format(&bersih, image::ImageFormat::WebP).unwrap();
    }

    #[test]
    fn bukan_struktur_dikenal() {
        assert!(buang(b"bukan gambar", FormatKeluaran::Jpeg).is_none());
        assert!(buang(b"\x89PNG\r\n\x1a\n", FormatKeluaran::Png).is_none());
    }
}
