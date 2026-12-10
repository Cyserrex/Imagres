//! Hapus data lokasi (GPS) dari berkas gambar TANPA menyusun ulang metadata.
//!
//! Penulis EXIF pada umumnya menyusun ulang seluruh blok, yang bisa merusak
//! MakerNote kamera (berisi offset absolut). Di sini semuanya dikerjakan di
//! tempat dengan panjang tetap:
//! - EXIF: isi GPS IFD diisi nol dan jumlah entrinya dijadikan 0;
//! - XMP: atribut/elemen `exif:GPS*` diganti spasi (XML tetap sah).
//!
//! Ukuran berkas tidak berubah. Wadah: JPEG (APP1), PNG (eXIf, iTXt XMP; CRC
//! dihitung ulang), WebP (EXIF, XMP), TIFF (IFD0 berkas itu sendiri).

use std::fs;
use std::io;
use std::path::Path;

const TAG_GPS_IFD: u16 = 0x8825;
const AWALAN_XMP_JPEG: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const KATA_KUNCI_XMP_PNG: &[u8] = b"XML:com.adobe.xmp\0";

/// Hapus GPS dari isi berkas di memori. `true` bila ada yang diubah.
pub fn hapus_gps(isi: &mut [u8]) -> bool {
    if isi.starts_with(&[0xFF, 0xD8]) {
        jpeg(isi)
    } else if isi.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(isi)
    } else if isi.len() >= 12 && &isi[0..4] == b"RIFF" && &isi[8..12] == b"WEBP" {
        webp(isi)
    } else if isi.starts_with(b"II*\0") || isi.starts_with(b"MM\0*") {
        exif_tiff(isi)
    } else {
        false
    }
}

/// Hapus GPS dari berkas di disk (ditulis ulang hanya bila ada perubahan).
pub fn hapus_gps_berkas(jalur: &Path) -> io::Result<bool> {
    let mut isi = fs::read(jalur)?;
    if !hapus_gps(&mut isi) {
        return Ok(false);
    }
    fs::write(jalur, &isi)?;
    Ok(true)
}

/// Apakah isi berkas masih memuat data GPS (EXIF atau XMP)?
pub fn ada_gps(isi: &[u8]) -> bool {
    let mut salinan = isi.to_vec();
    hapus_gps(&mut salinan)
}

// ---------------------------------------------------------------------------
// Wadah

fn jpeg(b: &mut [u8]) -> bool {
    let mut ubah = false;
    let mut i = 2;
    while i + 4 <= b.len() && b[i] == 0xFF {
        let penanda = b[i + 1];
        if penanda == 0xD9 || penanda == 0xDA {
            break; // EOI / awal data gambar: metadata sudah lewat
        }
        if (0xD0..=0xD7).contains(&penanda) || penanda == 0x01 || penanda == 0xFF {
            i += if penanda == 0xFF { 1 } else { 2 };
            continue;
        }
        let panjang = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        let (awal, akhir) = (i + 4, (i + 2 + panjang).min(b.len()));
        if panjang < 2 || awal > akhir {
            break;
        }
        if penanda == 0xE1 {
            let seg = &mut b[awal..akhir];
            if seg.starts_with(b"Exif\0\0") {
                ubah |= exif_tiff(&mut seg[6..]);
            } else if seg.starts_with(AWALAN_XMP_JPEG) {
                ubah |= xmp(&mut seg[AWALAN_XMP_JPEG.len()..]);
            }
        }
        i = akhir;
    }
    ubah
}

fn png(b: &mut [u8]) -> bool {
    let mut ubah = false;
    let mut i = 8;
    while i + 12 <= b.len() {
        let panjang = u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
        let jenis_awal = i + 4;
        let data_awal = i + 8;
        let data_akhir = data_awal + panjang;
        if data_akhir + 4 > b.len() {
            break;
        }
        let jenis: [u8; 4] = b[jenis_awal..data_awal].try_into().unwrap_or_default();
        let berubah = match &jenis {
            b"eXIf" => exif_tiff(&mut b[data_awal..data_akhir]),
            b"iTXt" => {
                let data = &mut b[data_awal..data_akhir];
                // kata kunci \0, flag kompresi, metode, bahasa \0, terjemahan \0, teks
                if data.starts_with(KATA_KUNCI_XMP_PNG) && data.get(KATA_KUNCI_XMP_PNG.len()) == Some(&0) {
                    let teks = KATA_KUNCI_XMP_PNG.len() + 2;
                    let teks = lewati_nul(data, teks).and_then(|p| lewati_nul(data, p));
                    teks.is_some_and(|t| xmp(&mut data[t..]))
                } else {
                    false
                }
            }
            b"IEND" => break,
            _ => false,
        };
        if berubah {
            let crc = crc32(&b[jenis_awal..data_akhir]);
            b[data_akhir..data_akhir + 4].copy_from_slice(&crc.to_be_bytes());
            ubah = true;
        }
        i = data_akhir + 4;
    }
    ubah
}

fn webp(b: &mut [u8]) -> bool {
    let mut ubah = false;
    let mut i = 12;
    while i + 8 <= b.len() {
        let id: [u8; 4] = b[i..i + 4].try_into().unwrap_or_default();
        let panjang = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        let (awal, akhir) = (i + 8, i + 8 + panjang);
        if akhir > b.len() {
            break;
        }
        match &id {
            b"EXIF" => {
                let data = &mut b[awal..akhir];
                // Sebagian penulis menyertakan awalan "Exif\0\0".
                let lewat = if data.starts_with(b"Exif\0\0") { 6 } else { 0 };
                ubah |= exif_tiff(&mut data[lewat..]);
            }
            b"XMP " => ubah |= xmp(&mut b[awal..akhir]),
            _ => {}
        }
        i = akhir + (panjang & 1);
    }
    ubah
}

fn lewati_nul(data: &[u8], dari: usize) -> Option<usize> {
    data.get(dari..)?.iter().position(|&c| c == 0).map(|p| dari + p + 1)
}

// ---------------------------------------------------------------------------
// EXIF (struktur TIFF)

struct Tiff<'a> {
    b: &'a mut [u8],
    le: bool,
}

impl Tiff<'_> {
    fn u16(&self, o: usize) -> Option<u16> {
        let x: [u8; 2] = self.b.get(o..o + 2)?.try_into().ok()?;
        Some(if self.le { u16::from_le_bytes(x) } else { u16::from_be_bytes(x) })
    }
    fn u32(&self, o: usize) -> Option<u32> {
        let x: [u8; 4] = self.b.get(o..o + 4)?.try_into().ok()?;
        Some(if self.le { u32::from_le_bytes(x) } else { u32::from_be_bytes(x) })
    }
    fn nolkan(&mut self, awal: usize, panjang: usize) {
        if let Some(r) = self.b.get_mut(awal..awal.saturating_add(panjang)) {
            r.fill(0);
        }
    }
}

fn ukuran_tipe(t: u16) -> usize {
    match t {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 | 13 => 4,
        5 | 10 | 12 => 8,
        _ => 0,
    }
}

/// `b` dimulai dari header TIFF ("II*\0" / "MM\0*").
fn exif_tiff(b: &mut [u8]) -> bool {
    let le = match b.get(0..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return false,
    };
    let mut t = Tiff { b, le };
    if t.u16(2) != Some(42) {
        return false;
    }
    let Some(ifd0) = t.u32(4).map(|o| o as usize) else { return false };
    let Some(n0) = t.u16(ifd0) else { return false };
    let mut gps = None;
    for k in 0..n0 as usize {
        let e = ifd0 + 2 + 12 * k;
        if t.u16(e) == Some(TAG_GPS_IFD) {
            gps = t.u32(e + 8).map(|o| o as usize);
            break;
        }
    }
    let Some(gps) = gps else { return false };
    let Some(n) = t.u16(gps) else { return false };
    if n == 0 {
        return false;
    }
    for k in 0..n as usize {
        let e = gps + 2 + 12 * k;
        let (Some(tipe), Some(jumlah), Some(nilai)) = (t.u16(e + 2), t.u32(e + 4), t.u32(e + 8)) else { break };
        let ukuran = ukuran_tipe(tipe).saturating_mul(jumlah as usize);
        if ukuran > 4 {
            t.nolkan(nilai as usize, ukuran);
        }
        t.nolkan(e, 12);
    }
    // Jumlah entri 0. Penunjuk IFD berikutnya kini terbaca dari byte yang sudah
    // dinolkan (= tidak ada IFD berikutnya).
    t.nolkan(gps, 2);
    true
}

// ---------------------------------------------------------------------------
// XMP

/// Ganti atribut `exif:GPS...="..."` dan elemen `<exif:GPS...>...</exif:GPS...>`
/// dengan spasi (panjang tetap).
fn xmp(b: &mut [u8]) -> bool {
    const KUNCI: &[u8] = b"exif:GPS";
    let mut ubah = false;
    let mut i = 0;
    while let Some(p) = cari(b, KUNCI, i) {
        let elemen = p > 0 && b[p - 1] == b'<';
        let rentang = if elemen {
            let awal = p - 1;
            cari(b, b"</exif:GPS", p).and_then(|t| cari(b, b">", t)).map(|akhir| (awal, akhir + 1))
        } else if p > 0 && b[p - 1] == b'/' {
            None // bagian tag penutup yang sudah ditangani
        } else {
            // Atribut: nama="nilai" atau nama='nilai'.
            cari(b, b"=", p).and_then(|q| {
                let kutip = *b.get(q + 1)?;
                if kutip != b'"' && kutip != b'\'' {
                    return None;
                }
                cari(b, &[kutip], q + 2).map(|z| (p, z + 1))
            })
        };
        match rentang {
            Some((a, z)) => {
                b[a..z].fill(b' ');
                ubah = true;
                i = z;
            }
            None => i = p + KUNCI.len(),
        }
    }
    ubah
}

fn cari(b: &[u8], pola: &[u8], dari: usize) -> Option<usize> {
    b.get(dari..)?.windows(pola.len()).position(|w| w == pola).map(|p| dari + p)
}

// ---------------------------------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &x in data {
        crc ^= x as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

#[cfg(test)]
pub(crate) mod uji {
    use super::*;

    /// EXIF (TIFF LE) berisi Make="Imagres" di IFD0 dan GPS IFD dengan
    /// GPSLatitudeRef="S" + GPSLatitude (3 rasional, di luar entri).
    pub(crate) fn exif_contoh() -> Vec<u8> {
        let mut t = Vec::new();
        t.extend_from_slice(b"II*\0");
        t.extend_from_slice(&8u32.to_le_bytes()); // IFD0 di 8
        // IFD0: 2 entri -> 8 + 2 + 24 + 4 = 38
        t.extend_from_slice(&2u16.to_le_bytes());
        // Make (0x010F) ASCII 8 -> data di 38
        t.extend_from_slice(&0x010Fu16.to_le_bytes());
        t.extend_from_slice(&2u16.to_le_bytes());
        t.extend_from_slice(&8u32.to_le_bytes());
        t.extend_from_slice(&38u32.to_le_bytes());
        // GPS IFD pointer -> 46
        t.extend_from_slice(&TAG_GPS_IFD.to_le_bytes());
        t.extend_from_slice(&4u16.to_le_bytes());
        t.extend_from_slice(&1u32.to_le_bytes());
        t.extend_from_slice(&46u32.to_le_bytes());
        t.extend_from_slice(&0u32.to_le_bytes()); // tidak ada IFD1
        t.extend_from_slice(b"Imagres\0"); // 38..46
        // GPS IFD di 46: 2 entri -> 46 + 2 + 24 + 4 = 76 (data rasional)
        t.extend_from_slice(&2u16.to_le_bytes());
        t.extend_from_slice(&1u16.to_le_bytes()); // GPSLatitudeRef ASCII 2
        t.extend_from_slice(&2u16.to_le_bytes());
        t.extend_from_slice(&2u32.to_le_bytes());
        t.extend_from_slice(b"S\0\0\0");
        t.extend_from_slice(&2u16.to_le_bytes()); // GPSLatitude RATIONAL 3
        t.extend_from_slice(&5u16.to_le_bytes());
        t.extend_from_slice(&3u32.to_le_bytes());
        t.extend_from_slice(&76u32.to_le_bytes());
        t.extend_from_slice(&0u32.to_le_bytes());
        for (a, b) in [(3u32, 1u32), (19, 1), (5000, 100)] {
            t.extend_from_slice(&a.to_le_bytes());
            t.extend_from_slice(&b.to_le_bytes());
        }
        t
    }

    pub(crate) fn sisipkan_exif_jpeg(jpeg: &[u8], exif: &[u8]) -> Vec<u8> {
        let mut seg = b"Exif\0\0".to_vec();
        seg.extend_from_slice(exif);
        let mut keluar = jpeg[..2].to_vec();
        keluar.extend_from_slice(&[0xFF, 0xE1]);
        keluar.extend_from_slice(&((seg.len() + 2) as u16).to_be_bytes());
        keluar.extend_from_slice(&seg);
        keluar.extend_from_slice(&jpeg[2..]);
        keluar
    }

    fn medan(exif: &[u8]) -> Vec<(exif::Tag, String)> {
        let r = exif::Reader::new().read_raw(exif.to_vec()).unwrap();
        r.fields().map(|f| (f.tag, f.display_value().to_string())).collect()
    }

    #[test]
    fn exif_gps_dinolkan_make_tetap_panjang_sama() {
        let mut e = exif_contoh();
        let sebelum = medan(&e);
        assert!(sebelum.iter().any(|(t, _)| *t == exif::Tag::GPSLatitude));
        let panjang = e.len();
        assert!(exif_tiff(&mut e));
        assert_eq!(e.len(), panjang);
        let sesudah = medan(&e);
        assert!(!sesudah.iter().any(|(t, _)| t.context() == exif::Context::Gps), "{sesudah:?}");
        assert!(sesudah.iter().any(|(t, v)| *t == exif::Tag::Make && v.contains("Imagres")));
        // Kedua kali: tidak ada lagi yang diubah.
        assert!(!exif_tiff(&mut e));
    }

    #[test]
    fn xmp_atribut_dan_elemen() {
        let mut x = br#"<rdf:Description exif:GPSLatitude="3,19.5S" tiff:Make="X" exif:GPSLongitude='114,35E'>
<exif:GPSAltitude>12/1</exif:GPSAltitude><dc:title>Foto</dc:title></rdf:Description>"#
            .to_vec();
        let panjang = x.len();
        assert!(xmp(&mut x));
        let t = String::from_utf8(x).unwrap();
        assert_eq!(t.len(), panjang);
        assert!(!t.contains("GPS"), "{t}");
        assert!(t.contains(r#"tiff:Make="X""#) && t.contains("<dc:title>Foto</dc:title>"), "{t}");
    }

    #[test]
    fn png_exif_dan_crc_tetap_sah() {
        // PNG kecil + chunk eXIf sebelum IEND.
        let mut png_asli = Vec::new();
        image::RgbImage::new(4, 4).write_to(&mut std::io::Cursor::new(&mut png_asli), image::ImageFormat::Png).unwrap();
        let iend = png_asli.len() - 12;
        let exif = exif_contoh();
        let mut chunk = (exif.len() as u32).to_be_bytes().to_vec();
        chunk.extend_from_slice(b"eXIf");
        chunk.extend_from_slice(&exif);
        chunk.extend_from_slice(&crc32(&chunk[4..]).to_be_bytes());
        let mut b = png_asli[..iend].to_vec();
        b.extend_from_slice(&chunk);
        b.extend_from_slice(&png_asli[iend..]);

        assert!(ada_gps(&b));
        assert!(hapus_gps(&mut b));
        assert!(!ada_gps(&b));
        // CRC dihitung ulang: dekoder ketat tetap menerima berkasnya.
        image::load_from_memory_with_format(&b, image::ImageFormat::Png).unwrap();
    }

    fn jpeg_dengan_gps(jalur: &Path) {
        let img = image::RgbImage::from_fn(320, 240, |x, y| {
            let v = |a: f32| a.clamp(0.0, 255.0) as u8;
            image::Rgb([v(120.0 + 80.0 * (x as f32 / 40.0).sin()), v(100.0 + 60.0 * (y as f32 / 30.0).cos()), 140])
        });
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 95).encode_image(&img).unwrap();
        fs::write(jalur, sisipkan_exif_jpeg(&jpg, &exif_contoh())).unwrap();
    }

    fn exif_jpeg(jalur: &Path) -> Vec<(exif::Tag, String)> {
        let f = fs::File::open(jalur).unwrap();
        let r = exif::Reader::new().read_from_container(&mut std::io::BufReader::new(f)).unwrap();
        r.fields().map(|f| (f.tag, f.display_value().to_string())).collect()
    }

    #[test]
    fn kompres_buang_gps_pertahankan_exif_lain_asli_utuh() {
        use crate::opsi::Opsi;
        let d = tempfile::tempdir().unwrap();
        let asli = d.path().join("foto.jpg");
        jpeg_dengan_gps(&asli);
        let byte_asli = fs::read(&asli).unwrap();

        let ada = |medan: &[(exif::Tag, String)]| medan.iter().any(|(t, _)| t.context() == exif::Context::Gps);
        let opsi = |gps: bool, sub: &str| Opsi {
            folder_keluaran: d.path().join(sub),
            pertahankan_metadata: true,
            hapus_gps: gps,
            lewati_jika_lebih_besar: false,
            ..Opsi::default()
        };

        // Tanpa opsi: libcaesium memang ikut menyalin GPS (uji ini bermakna).
        let h = crate::kompres_satu(&asli, &opsi(false, "biasa")).unwrap();
        assert!(ada(&exif_jpeg(&h.jalur_hasil)), "GPS seharusnya ikut tersalin tanpa opsi");

        // Dengan opsi: GPS hilang, Make tetap.
        let h = crate::kompres_satu(&asli, &opsi(true, "bersih")).unwrap();
        let medan = exif_jpeg(&h.jalur_hasil);
        assert!(!ada(&medan), "{medan:?}");
        assert!(medan.iter().any(|(t, v)| *t == exif::Tag::Make && v.contains("Imagres")), "{medan:?}");

        // Pratinjau: ukuran sama dengan hasil nyata (penghapusan tidak mengubah panjang).
        let p = crate::pratinjau(&asli, &opsi(true, "bersih")).unwrap();
        assert_eq!(p.ukuran_hasil(), h.ukuran_hasil);
        assert!(!ada_gps(&p.byte));

        assert_eq!(fs::read(&asli).unwrap(), byte_asli, "berkas asli tidak boleh berubah");
    }

    #[test]
    fn crc32_vektor_standar() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn bukan_gambar_tidak_disentuh() {
        let mut b = b"bukan gambar".to_vec();
        assert!(!hapus_gps(&mut b));
    }
}
