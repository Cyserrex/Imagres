//! Mesin kompresi di memori: satu jalur untuk `kompres_satu` dan `pratinjau`,
//! jadi ukuran yang ditampilkan pratinjau selalu sama dengan hasil nyata.
//!
//! Resize, konversi ke JPEG, dan meluruskan foto berorientasi EXIF TIDAK
//! diserahkan ke libcaesium, karena di sana masing-masing merusak hasil:
//! - konversi/resize ke JPEG lewat JPEG antara kualitas 75 (terukur: mentok di
//!   ~40 dB berapa pun kualitasnya);
//! - WebP yang diresize selalu lossy, juga saat diminta lossless;
//! - JPEG -> TIFF memutar piksel lalu tetap menulis tag rotasinya.
//! Di sini piksel disiapkan sekali menjadi berkas antara (PNG, atau JPEG 4:4:4
//! kualitas 100 untuk keluaran JPEG), baru dikompres.

use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::Duration;

use caesium::parameters::{CSParameters, ChromaSubsampling};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType as SaringanPng, PngEncoder};
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageReader};
use img_parts::{DynImage, ImageICC};

use crate::jpegli_enc;
use crate::kompres::{galat, tipe_libcaesium, Galat};
use crate::opsi::{ukuran_maks_byte, EncoderJpeg, FormatKeluaran, ModeKompresi, Opsi};
use crate::visual::{self, InfoVisual};

/// Sisi terpanjang yang bisa disimpan WebP.
const SISI_MAKS_WEBP: u32 = 16383;
/// Segmen JPEG paling besar 65.533 byte, termasuk awalan "Exif\0\0".
const EXIF_MAKS: usize = 65_527;

pub(crate) struct Keluaran {
    pub byte: Vec<u8>,
    pub peringatan: Vec<String>,
    pub visual: Option<InfoVisual>,
}

/// Piksel yang sudah diresize beserta metadatanya.
pub(crate) struct Piksel {
    pub gambar: DynamicImage,
    icc: Option<Vec<u8>>,
    exif: Option<Vec<u8>>,
    pub cmyk: bool,
}

/// Kompres `isi` menurut opsi. `params` dari `parameter_libcaesium`: resize di
/// dalamnya dalam ukuran TAMPAK (sesudah rotasi EXIF). Panic dari encoder pihak
/// ketiga menjadi galat biasa: satu gambar aneh tidak boleh menjatuhkan batch.
pub(crate) fn proses(
    isi: Vec<u8>,
    opsi: &Opsi,
    params: CSParameters,
    masukan: FormatKeluaran,
    batal: &AtomicBool,
) -> Result<Keluaran, Galat> {
    catch_unwind(AssertUnwindSafe(|| proses_dalam(isi, opsi, params, masukan, batal)))
        .unwrap_or_else(|_| Err(galat("The encoder failed on this image")))
}

pub(crate) fn cek_batal(batal: &AtomicBool) -> Result<(), Galat> {
    if batal.load(Ordering::Relaxed) {
        Err(galat("Cancelled"))
    } else {
        Ok(())
    }
}

fn proses_dalam(
    isi: Vec<u8>,
    opsi: &Opsi,
    mut params: CSParameters,
    masukan: FormatKeluaran,
    batal: &AtomicBool,
) -> Result<Keluaran, Galat> {
    let ukuran_asli = isi.len() as u64;
    let keluaran = if opsi.format == FormatKeluaran::SamaDenganMasukan { masukan } else { opsi.format };
    let ubah_ukuran = params.width > 0 || params.height > 0;
    let animasi = beranimasi(&isi, masukan);
    let mut peringatan = Vec::new();

    // Hanya libcaesium yang bisa meresize WebP beranimasi per bingkai.
    let webp_gerak = animasi && masukan == FormatKeluaran::WebP && keluaran == masukan;
    let gerak_bertahan = webp_gerak || (animasi && keluaran == masukan && !ubah_ukuran);
    if animasi && !gerak_bertahan {
        peringatan.push(crate::pesan::ANIMASI_HILANG.to_owned());
    }

    let siapkan = if keluaran == FormatKeluaran::Jpeg {
        masukan != keluaran || ubah_ukuran
    } else {
        (ubah_ukuran && !webp_gerak)
            || (masukan == FormatKeluaran::Jpeg && orientasi(&isi) != Orientation::NoTransforms)
    };
    let (isi, masukan) = if siapkan {
        let untuk_jpeg = keluaran == FormatKeluaran::Jpeg;
        let p = baca_piksel(&isi, masukan, &params, untuk_jpeg)?;
        (params.width, params.height) = (0, 0);
        if untuk_jpeg {
            (p.ke_jpeg()?, FormatKeluaran::Jpeg)
        } else {
            (p.ke_png()?, FormatKeluaran::Png)
        }
    } else {
        (isi, masukan)
    };
    if keluaran == FormatKeluaran::WebP && !webp_gerak {
        let d = ImageReader::new(Cursor::new(&isi)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok());
        if d.is_some_and(|(l, t)| l.max(t) > SISI_MAKS_WEBP) {
            return Err(galat("WebP supports at most 16383 x 16383 pixels"));
        }
    }
    cek_batal(batal)?;

    // Gambar beranimasi: jalur lossy PNG membuang animasinya, dan skor visual
    // hanya bisa menilai bingkai pertama. Keduanya memakai jalur lossless.
    let visual = opsi.mode == ModeKompresi::Visual && !opsi.lossless && visual::didukung(keluaran);
    let lossless_gerak = gerak_bertahan && !ubah_ukuran && (visual || keluaran == FormatKeluaran::Png);
    if lossless_gerak {
        params.png.optimize = true;
        params.webp.lossless = true;
    }

    let mut info = None;
    let e = Encoder { isi: &isi, masukan, keluaran, turunan: siapkan, batal };
    let (mut byte, non_progresif) = if lossless_gerak {
        if visual {
            info = Some(InfoVisual { kualitas: None, encoder: None, skor: 100.0 });
        }
        e.caesium(params)?
    } else if visual && !animasi_diresize(webp_gerak, ubah_ukuran) {
        let v = visual::kompres_visual(&e, params)?;
        info = Some(v.info);
        (v.byte, v.non_progresif)
    } else {
        e.biasa(opsi, params, ukuran_asli)?
    };
    if non_progresif {
        peringatan.push(crate::pesan::non_progresif());
    }

    // Zopfli: kompresi DEFLATE paling rapat, tanpa mengubah piksel. Sebagai
    // langkah akhir ia berlaku untuk PNG lossless maupun hasil kuantisasi.
    if opsi.png_zopfli && keluaran == FormatKeluaran::Png {
        if let Some(z) = zopfli(&byte, params, batal)? {
            if z.len() < byte.len() {
                byte = z;
            }
        }
    }

    if !params.keep_metadata {
        byte = pasang_profil_warna(byte, &isi, keluaran);
    }
    if opsi.pertahankan_metadata && opsi.hapus_gps {
        crate::gps::hapus_gps(&mut byte);
    }
    Ok(Keluaran { byte, peringatan, visual: info })
}

/// WebP beranimasi yang diresize dikompres biasa, tanpa klaim visual.
fn animasi_diresize(webp_gerak: bool, ubah_ukuran: bool) -> bool {
    webp_gerak && ubah_ukuran
}

/// Zopfli bisa memakan menit dan tidak punya titik henti. Ia jalan di utas
/// sendiri supaya pembatalan langsung dituruti (utasnya dibiarkan selesai), dan
/// dengan kolam rayon sendiri supaya tidak menunggu pekerja batch yang sedang
/// menunggunya.
fn zopfli(png: &[u8], mut p: CSParameters, batal: &AtomicBool) -> Result<Option<Vec<u8>>, Galat> {
    (p.width, p.height) = (0, 0);
    p.png.optimize = true;
    p.png.force_zopfli = true;
    // Metadata sudah disaring; jangan membuang profil warna di sini.
    p.keep_metadata = true;
    let png = png.to_vec();
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let kerja = || caesium::compress_in_memory(png, &p).ok();
        let hasil = match rayon::ThreadPoolBuilder::new().num_threads(2).build() {
            Ok(kolam) => kolam.install(kerja),
            Err(_) => None,
        };
        let _ = tx.send(hasil);
    });
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(h) => return Ok(h),
            Err(RecvTimeoutError::Timeout) => cek_batal(batal)?,
            // Utasnya panic: Zopfli hanya bonus, pakai hasil sebelumnya.
            Err(RecvTimeoutError::Disconnected) => return Ok(None),
        }
    }
}

/// Tanpa metadata, libcaesium ikut membuang profil warna dari PNG/WebP sehingga
/// foto Display P3/Adobe RGB berubah warna. Profil sRGB tidak perlu dipasang.
fn pasang_profil_warna(byte: Vec<u8>, sumber: &[u8], keluaran: FormatKeluaran) -> Vec<u8> {
    if !matches!(keluaran, FormatKeluaran::Png | FormatKeluaran::WebP) {
        return byte;
    }
    let buka = |b: &[u8]| DynImage::from_bytes(b.to_vec().into()).ok().flatten();
    let Some(icc) = buka(sumber).and_then(|d| d.icc_profile()) else { return byte };
    let srgb = icc.windows(4).any(|w| w == b"sRGB") || icc.windows(8).any(|w| w == b"s\0R\0G\0B\0");
    if srgb || !profil_cocok(&icc, true) {
        return byte;
    }
    let Some(mut d) = buka(&byte).filter(|d| d.icc_profile().is_none()) else { return byte };
    d.set_icc_profile(Some(icc));
    let mut v = Vec::with_capacity(byte.len() + 4096);
    if d.encoder().write_to(&mut v).is_ok() {
        v
    } else {
        byte
    }
}

/// Ruang warna profil (byte 16..20) sesuai jumlah kanal gambar.
fn profil_cocok(icc: &[u8], berwarna: bool) -> bool {
    icc.get(16..20) == Some(if berwarna { b"RGB " } else { b"GRAY" })
}

fn beranimasi(isi: &[u8], format: FormatKeluaran) -> bool {
    match format {
        FormatKeluaran::Png => image::codecs::png::PngDecoder::new(Cursor::new(isi)).and_then(|d| d.is_apng()).unwrap_or(false),
        FormatKeluaran::WebP => image::codecs::webp::WebPDecoder::new(Cursor::new(isi)).is_ok_and(|d| d.has_animation()),
        _ => false,
    }
}

fn orientasi(isi: &[u8]) -> Orientation {
    ImageReader::new(Cursor::new(isi))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_decoder().ok())
        .and_then(|mut d| d.orientation().ok())
        .unwrap_or(Orientation::NoTransforms)
}

/// Masukan yang sudah siap + format tujuan.
pub(crate) struct Encoder<'a> {
    pub isi: &'a [u8],
    pub masukan: FormatKeluaran,
    pub keluaran: FormatKeluaran,
    /// `isi` hasil persiapan (resize/konversi), bukan berkas pengguna.
    pub turunan: bool,
    pub batal: &'a AtomicBool,
}

impl Encoder<'_> {
    /// Satu encode libcaesium. `true` = terpaksa non-progresif.
    pub fn caesium(&self, p: CSParameters) -> Result<(Vec<u8>, bool), Galat> {
        caesium_sekali(self.isi, self.masukan, self.keluaran, p)
    }

    fn biasa(&self, opsi: &Opsi, mut params: CSParameters, ukuran_asli: u64) -> Result<(Vec<u8>, bool), Galat> {
        let maks = match opsi.mode {
            ModeKompresi::UkuranMaks { nilai, satuan } => Some(ukuran_maks_byte(nilai, satuan, ukuran_asli) as usize),
            _ => None,
        };
        if self.keluaran == FormatKeluaran::Jpeg && opsi.jpeg_encoder == EncoderJpeg::Jpegli && !opsi.lossless {
            let bahan = jpegli_enc::Bahan::baru(self.isi, &params)?;
            // CMYK/YCCK tidak ditangani jpegli: pakai mozjpeg di bawah.
            if let Some(bahan) = bahan {
                let Some(m) = maks else {
                    return bahan.encode(params.jpeg.quality, params.jpeg.chroma_subsampling, &params);
                };
                if !self.turunan && self.isi.len() <= m {
                    if let Some(asli) = self.asli_apa_adanya(&params) {
                        return Ok((asli, false));
                    }
                }
                return bahan.encode_maks(m, params.jpeg.chroma_subsampling, &params, self.batal);
            }
        }
        let Some(maks) = maks else { return self.caesium(params) };

        let bawah_batas = self.isi.len() <= maks && self.masukan == self.keluaran;
        let sumber = if self.masukan == self.keluaran {
            self.isi.to_vec()
        } else {
            // Konversi tanpa kehilangan dulu, baru cari kualitas.
            let mut p = params;
            p.png.optimize = true;
            p.webp.lossless = true;
            let b = caesium_sekali(self.isi, self.masukan, self.keluaran, p)?.0;
            (params.width, params.height) = (0, 0);
            b
        };
        // Sudah di bawah batas: berkas apa adanya, atau hasil konversi lossless.
        // Berkas antara buatan mesin belum dirapatkan, jadi tetap dikompres.
        let selesai = if self.masukan == self.keluaran { bawah_batas && !self.turunan } else { sumber.len() <= maks };
        if params.width == 0 && params.height == 0 && selesai {
            if self.masukan != self.keluaran {
                return Ok((sumber, false));
            }
            // Metadata yang tidak bisa dibuang tanpa encode: kompres biasa di bawah.
            if let Some(asli) = self.asli_apa_adanya(&params) {
                return Ok((asli, false));
            }
        }
        let sekali = |mut p: CSParameters| {
            caesium::compress_to_size_in_memory(sumber.clone(), &mut p, maks, true).map_err(|e| galat(e.message))
        };
        dengan_fallback(params, sekali)
    }

    /// Berkas pengguna apa adanya, tetapi tanpa metadata bila pengguna
    /// membuangnya (GPS saja diurus di akhir `proses_dalam`). `None` = metadata
    /// tidak bisa dibuang tanpa encode ulang.
    fn asli_apa_adanya(&self, params: &CSParameters) -> Option<Vec<u8>> {
        if params.keep_metadata {
            return Some(self.isi.to_vec());
        }
        buang_metadata(self.isi, self.masukan, *params).ok()
    }
}

/// Isi berkas asli tanpa metadata. JPEG/PNG/WebP: segmen metadata dibuang,
/// data gambar tidak disentuh. TIFF: ditulis ulang oleh libcaesium (selalu
/// tanpa kehilangan untuk TIFF, dan tidak pernah membawa metadata).
pub(crate) fn buang_metadata(isi: &[u8], format: FormatKeluaran, mut p: CSParameters) -> Result<Vec<u8>, Galat> {
    if format == FormatKeluaran::Tiff {
        (p.width, p.height) = (0, 0);
        p.keep_metadata = false;
        return Ok(caesium_sekali(isi, format, format, p)?.0);
    }
    crate::metadata::buang(isi, format).ok_or_else(|| galat("Unrecognized file structure"))
}

/// Isi yang ditulis bila berkas ASLI dipakai sebagai hasil (hasil kompresi
/// tidak lebih kecil). Pilihan metadata pengguna tetap berlaku: dibuang
/// seluruhnya, atau lokasi GPS saja. `None` = berkas asli apa adanya.
pub(crate) fn versi_asli(
    isi: &[u8],
    format: FormatKeluaran,
    opsi: &Opsi,
    params: CSParameters,
    peringatan: &mut Vec<String>,
) -> Option<Vec<u8>> {
    let hapus_gps = |isi: &[u8]| {
        let mut v = isi.to_vec();
        crate::gps::hapus_gps(&mut v).then_some(v)
    };
    if !opsi.pertahankan_metadata {
        return match buang_metadata(isi, format, params) {
            Ok(b) => (b != isi).then_some(b),
            Err(g) => {
                // Lebih baik berkas asli dengan lokasi terbuang daripada utuh.
                peringatan.push(format!("{}: {g}", crate::pesan::GAGAL_BUANG_METADATA));
                hapus_gps(isi)
            }
        };
    }
    if opsi.hapus_gps {
        return hapus_gps(isi);
    }
    None
}

pub(crate) fn caesium_sekali(
    isi: &[u8],
    masukan: FormatKeluaran,
    keluaran: FormatKeluaran,
    p: CSParameters,
) -> Result<(Vec<u8>, bool), Galat> {
    dengan_fallback(p, |p| {
        if masukan == keluaran {
            caesium::compress_in_memory(isi.to_vec(), &p)
        } else {
            caesium::convert_in_memory(isi.to_vec(), &p, tipe_libcaesium(keluaran))
        }
        .map_err(|e| galat(e.message))
    })
}

/// mozjpeg (progresif + optimize_coding) hasil kompilasi GCC menolak sebagian
/// JPEG nyata dengan galat 40; build MSVC (rilis) tidak. Ulangi non-progresif.
fn dengan_fallback(
    p: CSParameters,
    f: impl Fn(CSParameters) -> Result<Vec<u8>, Galat>,
) -> Result<(Vec<u8>, bool), Galat> {
    match f(p) {
        Ok(b) => Ok((b, false)),
        Err(g) if p.jpeg.progressive && g.0.contains("Internal JPEG error") => {
            let mut p = p;
            p.jpeg.progressive = false;
            Ok((f(p)?, true))
        }
        Err(g) => Err(g),
    }
}

// ---------------------------------------------------------------------------
// Persiapan piksel

/// `untuk_jpeg`: 8-bit tanpa alfa, dan orientasi tetap sebagai tag. Selain itu
/// kedalaman dan alfa dipertahankan, dan foto JPEG diluruskan pikselnya.
pub(crate) fn baca_piksel(
    isi: &[u8],
    masukan: FormatKeluaran,
    params: &CSParameters,
    untuk_jpeg: bool,
) -> Result<Piksel, Galat> {
    let gagal = |e: image::ImageError| galat(format!("Corrupt or unsupported image: {e}"));
    let mut d = ImageReader::new(Cursor::new(isi))
        .with_guessed_format()
        .map_err(|e| galat(format!("Cannot read image: {e}")))?
        .into_decoder()
        .map_err(gagal)?;
    let cmyk = jpegli_enc::jumlah_komponen(isi) == Some(4)
        || matches!(d.original_color_type(), ExtendedColorType::Cmyk8 | ExtendedColorType::Cmyk16);
    let icc = d.icc_profile().ok().flatten();
    let mut exif = d.exif_metadata().ok().flatten();
    // Hanya JPEG yang lazim ditampilkan menurut tag orientasinya.
    let dari_jpeg = masukan == FormatKeluaran::Jpeg;
    let orientasi = d.orientation().ok().filter(|_| dari_jpeg).unwrap_or(Orientation::NoTransforms);
    let mut gambar = DynamicImage::from_decoder(d).map_err(gagal)?;
    gambar = if untuk_jpeg { rata_8bit(gambar) } else { tanpa_pecahan(gambar) };

    let mut sisa = orientasi;
    if !untuk_jpeg {
        gambar.apply_orientation(orientasi);
        sisa = Orientation::NoTransforms;
    }
    if params.width > 0 || params.height > 0 {
        let tegak_lurus = matches!(
            sisa,
            Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH
        );
        let (l, t) = if tegak_lurus { (params.height, params.width) } else { (params.width, params.height) };
        let (al, at) = (gambar.width().max(1), gambar.height().max(1));
        let skala = |n: u32, a: u32, b: u32| ((n as f64 * a as f64 / b as f64).round() as u32).max(1);
        let (l, t) = match (l, t) {
            (l, 0) => (l, skala(l, at, al)),
            (0, t) => (skala(t, al, at), t),
            lt => lt,
        };
        gambar = gambar.resize_exact(l, t, FilterType::Lanczos3);
    }

    if !params.keep_metadata {
        exif = None;
    } else if sisa == Orientation::NoTransforms {
        // Piksel sudah tegak, atau sumbernya bukan JPEG (PNG/WebP/TIFF umumnya
        // ditampilkan tanpa memutar): tag dinetralkan supaya tampilan tetap.
        if let Some(e) = exif.as_mut() {
            let _ = Orientation::remove_from_exif_chunk(e);
        }
    }
    if untuk_jpeg && exif.as_ref().is_none_or(|e| e.len() > EXIF_MAKS) {
        // Tanpa metadata (atau terlalu besar untuk JPEG), orientasi tetap
        // dibawa: tanpanya foto HP tampil miring.
        exif = (sisa != Orientation::NoTransforms).then(|| exif_orientasi(sisa));
    }
    // Dekoder mengubah CMYK menjadi RGB dan alfa diratakan: profil yang tidak
    // lagi sesuai dengan kanalnya akan merusak warna.
    let icc = icc.filter(|i| !cmyk && profil_cocok(i, gambar.color().has_color()));
    Ok(Piksel { gambar, icc, exif, cmyk })
}

impl Piksel {
    /// JPEG 4:4:4 kualitas 100: nyaris tanpa kehilangan.
    fn ke_jpeg(&self) -> Result<Vec<u8>, Galat> {
        let mut byte = Vec::new();
        self.tulis(JpegEncoder::new_with_quality(&mut byte, 100))?;
        Ok(byte)
    }

    fn ke_png(&self) -> Result<Vec<u8>, Galat> {
        let mut byte = Vec::new();
        self.tulis(PngEncoder::new_with_quality(&mut byte, CompressionType::Fast, SaringanPng::Sub))?;
        Ok(byte)
    }

    fn tulis(&self, mut enc: impl ImageEncoder) -> Result<(), Galat> {
        if let Some(icc) = &self.icc {
            let _ = enc.set_icc_profile(icc.clone());
        }
        if let Some(exif) = &self.exif {
            let _ = enc.set_exif_metadata(exif.clone());
        }
        // Bukan encode_image: ia mengubah abu-abu menjadi RGB.
        let g = &self.gambar;
        enc.write_image(g.as_bytes(), g.width(), g.height(), g.color().into())
            .map_err(|e| galat(format!("Cannot prepare image: {e}")))
    }
}

/// PNG tidak menyimpan piksel pecahan (TIFF 32-bit): jadikan 16-bit.
fn tanpa_pecahan(g: DynamicImage) -> DynamicImage {
    match g {
        DynamicImage::ImageRgb32F(_) => g.into_rgb16().into(),
        DynamicImage::ImageRgba32F(_) => g.into_rgba16().into(),
        g => g,
    }
}

/// L8 atau RGB8; transparansi diratakan di atas putih (JPEG tidak punya alfa).
fn rata_8bit(g: DynamicImage) -> DynamicImage {
    let berwarna = g.color().has_color();
    if !g.color().has_alpha() {
        return if berwarna { g.into_rgb8().into() } else { g.into_luma8().into() };
    }
    let rata = |c: u8, a: u8| ((c as u32 * a as u32 + 255 * (255 - a as u32) + 127) / 255) as u8;
    if !berwarna {
        let la = g.into_luma_alpha8();
        return image::GrayImage::from_fn(la.width(), la.height(), |x, y| {
            let p = la.get_pixel(x, y);
            image::Luma([rata(p[0], p[1])])
        })
        .into();
    }
    let rgba = g.into_rgba8();
    image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let p = rgba.get_pixel(x, y);
        image::Rgb([0, 1, 2].map(|k| rata(p[k], p[3])))
    })
    .into()
}

/// Blok EXIF (TIFF) yang hanya berisi tag Orientation.
pub(crate) fn exif_orientasi(o: Orientation) -> Vec<u8> {
    let mut t = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    t.extend_from_slice(&[o.to_exif(), 0, 0, 0, 0, 0, 0, 0]);
    t
}

/// Subsampling yang dipakai bila pengguna memilih otomatis.
pub(crate) fn chroma_bawaan(c: ChromaSubsampling) -> ChromaSubsampling {
    if c == ChromaSubsampling::Auto {
        ChromaSubsampling::CS420
    } else {
        c
    }
}
