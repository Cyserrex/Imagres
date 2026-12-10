//! Mode "Visually lossless": untuk TIAP gambar, cari hasil terkecil yang masih
//! terlihat sama dengan aslinya menurut SSIMULACRA2.
//!
//! Skor 90 = menurut pembuat metriknya, perbedaan tidak terlihat oleh pengamat
//! rata-rata pada uji kedip (dua gambar ditukar di tempat yang sama, 1:1).
//! Ini model penglihatan, bukan jaminan; yang dijamin di sini: hasil akhir
//! selalu diverifikasi pada gambar PENUH, dan bila tidak ada kualitas yang
//! lolos, dipakai hasil lossless (atau kualitas tertinggi bila formatnya tidak
//! punya jalur lossless).
//!
//! Gambar besar: pencarian memakai mosaik petak yang tersebar merata (cepat dan
//! hemat memori), lalu kualitas yang ditemukan diuji pada gambar penuh dan
//! dinaikkan bila ternyata kurang.

use std::borrow::Cow;
use std::io::Cursor;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};

use caesium::parameters::{CSParameters, ChromaSubsampling};
use fast_ssim2::{
    compute_ssimulacra2, PixelFormat, PixelView, Ssimulacra2Reference,
};
use image::codecs::jpeg::JpegEncoder;
use rayon::prelude::*;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{DynamicImage, ImageEncoder, ImageReader};

use crate::jpegli_enc::Bahan;
use crate::kompres::{galat, Galat};
use crate::mesin::{caesium_sekali, cek_batal, Encoder};
use crate::opsi::{EncoderJpeg, FormatKeluaran};

/// Ambang skor SSIMULACRA2 untuk "terlihat sama".
pub const SKOR_TARGET: f64 = 90.0;

/// Di atas jumlah piksel ini pencarian memakai mosaik petak.
const PIKSEL_PENUH: u64 = 800_000;
const SISI_PETAK: u32 = 256;
const JUMLAH_PETAK: u32 = 12;

/// Verifikasi memotong gambar menjadi kotak kira-kira sebesar ini.
const TINGGI_KOTAK: u32 = 512;
const LEBAR_KOTAK: u32 = 4096;
const KOTAK_BERSAMAAN: usize = 4;
/// Memori kerja SSIMULACRA2 per piksel (dibulatkan ke atas).
const BYTE_PER_PIKSEL: u64 = 110;

/// Jatah memori verifikasi untuk semua berkas yang dikerjakan bersamaan.
/// Gagal mengalokasi memori mematikan seluruh aplikasi, jadi lebih baik antre.
/// Gambar yang melebihi jatah tetap jalan, sendirian.
const JATAH_BYTE: u64 = 1_500_000_000;
static TERPAKAI: Mutex<u64> = Mutex::new(0);
static LONGGAR_LAGI: Condvar = Condvar::new();

struct Jatah(u64);

impl Jatah {
    /// Pemegang jatah tidak boleh menjalankan kerja rayon: pekerja yang menunggu
    /// bisa mengambil berkas lain yang ikut meminta jatah (deadlock).
    fn ambil(byte: u64) -> Self {
        let n = byte.min(JATAH_BYTE);
        let t = TERPAKAI.lock().unwrap_or_else(|e| e.into_inner());
        let mut t = LONGGAR_LAGI.wait_while(t, |t| *t + n > JATAH_BYTE).unwrap_or_else(|e| e.into_inner());
        *t += n;
        Jatah(n)
    }
}

impl Drop for Jatah {
    fn drop(&mut self) {
        *TERPAKAI.lock().unwrap_or_else(|e| e.into_inner()) -= self.0;
        LONGGAR_LAGI.notify_all();
    }
}

/// Kelebihan skor yang dianggap cukup dekat dengan ambang: berhenti mencari.
const LONGGAR: f64 = 0.25;
/// Calon kedua dst. di-encode penuh hanya bila ukuran sampelnya sedekat ini
/// dengan calon terbaik (selisih lebih besar hampir tak pernah terbalik).
const BATAS_CALON: f64 = 1.04;
const KUALITAS_MIN: u32 = 40;
const KUALITAS_MAKS: u32 = 98;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InfoVisual {
    /// Kualitas encoder yang terpilih; `None` = hasil lossless.
    pub kualitas: Option<u32>,
    /// Encoder JPEG yang menang; `None` untuk format lain dan hasil lossless.
    pub encoder: Option<EncoderJpeg>,
    /// Skor SSIMULACRA2 hasil akhir: bagian terburuk dari gambar penuh (100 = identik).
    pub skor: f64,
}

pub(crate) struct HasilVisual {
    pub byte: Vec<u8>,
    pub info: InfoVisual,
    /// Hasil terpilih memakai fallback JPEG non-progresif.
    pub non_progresif: bool,
}

/// Format yang punya jalur lossy untuk dicari.
pub(crate) fn didukung(format: FormatKeluaran) -> bool {
    matches!(format, FormatKeluaran::Jpeg | FormatKeluaran::Png | FormatKeluaran::WebP)
}

/// Cara encode yang dicoba: encoder JPEG dan subsampling warnanya.
type Cara = (EncoderJpeg, ChromaSubsampling);

/// `params` sudah berisi metadata dan progresif dari opsi pengguna; kualitasnya
/// diabaikan. Resize sudah dikerjakan mesin.
pub(crate) fn kompres_visual(e: &Encoder, params: CSParameters) -> Result<HasilVisual, Galat> {
    let tugas = Tugas { e, params };

    // Kandidat tanpa kehilangan: batas atas ukuran yang selalu aman.
    let mut terbaik = match tugas.lossless() {
        Some(r) => {
            let (byte, non_progresif) = r?;
            let info = InfoVisual { kualitas: None, encoder: None, skor: 100.0 };
            Some(HasilVisual { byte, info, non_progresif })
        }
        None => None,
    };
    match tugas.cari(&mut terbaik) {
        Err(g) => {
            cek_batal(e.batal)?;
            // Hasil yang sudah lolos tetap sah walau pencarian lanjutannya gagal.
            terbaik.ok_or(g)
        }
        Ok(()) => match terbaik {
            Some(t) => Ok(t),
            // Tidak ada jalur lossless dan tidak ada kualitas yang lolos: beri
            // kualitas tertinggi, dengan skor apa adanya.
            None => {
                let cara = (EncoderJpeg::Mozjpeg, ChromaSubsampling::CS444);
                let (byte, non_progresif) = tugas.encode(100, cara)?;
                let skor = verifikasi(e.isi, &byte)?;
                let info = InfoVisual { kualitas: Some(100), encoder: tugas.encoder_info(cara), skor };
                Ok(HasilVisual { byte, info, non_progresif })
            }
        },
    }
}

/// Kualitas terendah (kurang lebih) dengan skor >= target; `None` bila kualitas
/// maksimum pun tidak lolos. Skor naik hampir lurus terhadap kualitas di sekitar
/// ambang, jadi tebakan berikutnya diinterpolasi; batas kiri-kanan menjamin
/// pencarian berakhir.
fn cari_kualitas(mut skor: impl FnMut(u32) -> Result<f64, Galat>) -> Result<Option<u32>, Galat> {
    let (mut gagal, mut lolos) = (KUALITAS_MIN - 1, KUALITAS_MAKS + 1);
    let (mut titik_gagal, mut titik_lolos): (Option<f64>, Option<f64>) = (None, None);
    let (mut q, mut n) = (90, 0);
    while lolos - gagal > 1 {
        n += 1;
        let s = skor(q)?;
        if s >= SKOR_TARGET {
            (lolos, titik_lolos) = (q, Some(s));
            if s <= SKOR_TARGET + LONGGAR {
                break;
            }
        } else {
            (gagal, titik_gagal) = (q, Some(s));
        }
        if lolos - gagal <= 1 {
            break;
        }
        // Dua titik: interpolasi. Satu titik: ~0,7 skor per langkah kualitas.
        let tebakan = match (titik_gagal, titik_lolos) {
            // Interpolasi menyesatkan pada kurva yang tidak lurus: belah dua.
            _ if n > 3 => (gagal + lolos) as f64 / 2.0,
            (Some(g), Some(l)) => gagal as f64 + (SKOR_TARGET - g) / (l - g).max(0.01) * (lolos - gagal) as f64,
            _ => q as f64 + (SKOR_TARGET - s) / 0.7,
        };
        q = (tebakan.ceil() as i64).clamp(gagal as i64 + 1, lolos as i64 - 1) as u32;
    }
    Ok((lolos <= KUALITAS_MAKS).then_some(lolos))
}

// ---------------------------------------------------------------------------

struct Tugas<'a> {
    e: &'a Encoder<'a>,
    params: CSParameters,
}

impl Tugas<'_> {
    /// Perbaiki `terbaik` dengan hasil lossy terkecil yang lolos verifikasi.
    fn cari(&self, terbaik: &mut Option<HasilVisual>) -> Result<(), Galat> {
        // Piksel penuh dilepas begitu sampel jadi; verifikasi mendekode ulang.
        let sampel = Sampel::baru(&dekode(self.e.isi)?, self.e.keluaran == FormatKeluaran::Jpeg)?;

        // Cari dulu semuanya di sampel, lalu encode penuh mulai dari yang paling
        // menjanjikan: calon lain sering gugur tanpa perlu diverifikasi.
        let mut calon: Vec<(usize, u32, Cara)> = self
            .daftar_cara()
            .into_par_iter()
            .map(|cara| {
                let Some(q) = cari_kualitas(|q| self.uji_sampel(&sampel, q, cara))? else { return Ok(None) };
                Ok(Some((self.encode_sampel(&sampel, q, cara, true)?.len(), q, cara)))
            })
            .collect::<Result<Vec<_>, Galat>>()?
            .into_iter()
            .flatten()
            .collect();
        drop(sampel);
        calon.sort_by_key(|c| c.0);
        if let Some(&(terkecil, ..)) = calon.first() {
            calon.retain(|c| c.0 as f64 <= terkecil as f64 * BATAS_CALON);
        }

        for (_, awal, cara) in calon {
            let mut q = awal;
            loop {
                cek_batal(self.e.batal)?;
                let (byte, non_progresif) = self.encode(q, cara)?;
                if terbaik.as_ref().is_some_and(|t| t.byte.len() <= byte.len()) {
                    break; // kualitas lebih tinggi hanya akan lebih besar lagi
                }
                cek_batal(self.e.batal)?;
                let skor = verifikasi(self.e.isi, &byte)?;
                if skor >= SKOR_TARGET {
                    let info = InfoVisual { kualitas: Some(q), encoder: self.encoder_info(cara), skor };
                    *terbaik = Some(HasilVisual { byte, info, non_progresif });
                    break;
                }
                if q >= KUALITAS_MAKS {
                    break;
                }
                q = (q + (((SKOR_TARGET - skor) / 0.7).ceil() as u32).clamp(1, 5)).min(KUALITAS_MAKS);
            }
        }
        Ok(())
    }

    fn daftar_cara(&self) -> Vec<Cara> {
        let pilihan = self.params.jpeg.chroma_subsampling;
        if self.e.keluaran != FormatKeluaran::Jpeg {
            return vec![(EncoderJpeg::Mozjpeg, pilihan)];
        }
        let chroma = match pilihan {
            ChromaSubsampling::Auto => vec![ChromaSubsampling::CS420, ChromaSubsampling::CS444],
            c => vec![c],
        };
        let mut encoder = vec![EncoderJpeg::Jpegli, EncoderJpeg::Mozjpeg];
        if crate::jpegli_enc::jumlah_komponen(self.e.isi) == Some(4) {
            encoder.remove(0); // CMYK: hanya mozjpeg
        }
        encoder.into_iter().flat_map(|e| chroma.iter().map(move |c| (e, *c))).collect()
    }

    fn encoder_info(&self, cara: Cara) -> Option<EncoderJpeg> {
        (self.e.keluaran == FormatKeluaran::Jpeg).then_some(cara.0)
    }

    fn dengan_kualitas(&self, q: u32, chroma: ChromaSubsampling) -> CSParameters {
        let mut p = self.params;
        p.jpeg.quality = q;
        p.jpeg.chroma_subsampling = chroma;
        p.jpeg.optimize = false;
        p.png.quality = q;
        p.png.optimize = false;
        p.webp.quality = q;
        p.webp.lossless = false;
        p
    }

    /// Hasil akhir pada kualitas `q` (dengan metadata).
    fn encode(&self, q: u32, (encoder, chroma): Cara) -> Result<(Vec<u8>, bool), Galat> {
        if self.e.keluaran == FormatKeluaran::Jpeg && encoder == EncoderJpeg::Jpegli {
            if let Some(b) = Bahan::baru(self.e.isi, &self.params)? {
                return b.encode(q, chroma, &self.params);
            }
        }
        self.e.caesium(self.dengan_kualitas(q, chroma))
    }

    fn params_lossless(&self) -> CSParameters {
        let mut p = self.params;
        p.jpeg.optimize = true;
        p.png.optimize = true;
        p.webp.lossless = true;
        p
    }

    fn lossless(&self) -> Option<Result<(Vec<u8>, bool), Galat>> {
        // JPEG turunan (resize/konversi) kualitas 100 bukan kandidat yang wajar.
        if self.e.keluaran == FormatKeluaran::Jpeg && self.e.turunan {
            return None;
        }
        Some(self.e.caesium(self.params_lossless()))
    }

    fn uji_sampel(&self, s: &Sampel, q: u32, cara: Cara) -> Result<f64, Galat> {
        cek_batal(self.e.batal)?;
        s.skor(&dekode(&self.encode_sampel(s, q, cara, false)?)?)
    }

    /// `rapat` = penataan scan dan DEFLATE seperti hasil akhir (untuk
    /// membandingkan ukuran). Tanpa itu pikselnya praktis sama tetapi jauh
    /// lebih cepat.
    fn encode_sampel(&self, s: &Sampel, q: u32, (encoder, chroma): Cara, rapat: bool) -> Result<Vec<u8>, Galat> {
        let mut p = self.dengan_kualitas(q, chroma);
        p.keep_metadata = false;
        if !rapat {
            p.jpeg.progressive = false;
            p.png.optimization_level = 0;
        }
        match &s.bahan {
            Some(b) if encoder == EncoderJpeg::Jpegli && !rapat => b.encode_mentah(q, chroma),
            Some(b) if encoder == EncoderJpeg::Jpegli => Ok(b.encode(q, chroma, &p)?.0),
            _ => Ok(caesium_sekali(&s.byte, s.format, self.e.keluaran, p)?.0),
        }
    }
}

/// Skor hasil akhir pada gambar PENUH: skor terendah dari kotak-kotak yang
/// menutupi seluruh gambar, jadi bagian yang rusak tidak tertutup bagian lain.
fn verifikasi(asal: &[u8], hasil: &[u8]) -> Result<f64, Galat> {
    let (l, t) = ImageReader::new(Cursor::new(asal))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_dimensions().ok())
        .ok_or_else(|| galat("Visually lossless check failed: cannot read the image"))?;
    let (nx, ny) = (l.div_ceil(LEBAR_KOTAK), (t / TINGGI_KOTAK).max(1));
    let kotak: Vec<_> = (0..ny)
        .flat_map(|j| (0..nx).map(move |i| (i, j)))
        .map(|(i, j)| {
            let bagi = |n: u32, k: u32, m: u32| (n as u64 * k as u64 / m as u64) as u32;
            (bagi(l, i, nx), bagi(t, j, ny), bagi(l, i + 1, nx), bagi(t, j + 1, ny))
        })
        .collect();
    let terbesar = kotak.iter().map(|k| (k.2 - k.0) as u64 * (k.3 - k.1) as u64).max().unwrap_or(0);
    let serentak = kotak.len().min(KOTAK_BERSAMAAN);
    let _jatah = Jatah::ambil(l as u64 * t as u64 * 8 + terbesar * serentak as u64 * BYTE_PER_PIKSEL);

    let (a, b) = (dekode(asal)?, dekode(hasil)?);
    if a.width() != b.width() || a.height() != b.height() {
        return Err(galat("Visually lossless check failed: the result has different dimensions"));
    }
    let berikut = AtomicUsize::new(0);
    let nilai = |latar: u8| -> Result<f64, Galat> {
        let (x, y) = (ratakan(&a, latar), ratakan(&b, latar));
        berikut.store(0, Ordering::Relaxed);
        // Utas biasa, bukan rayon (lihat Jatah::ambil).
        std::thread::scope(|sc| {
            let utas: Vec<_> = (0..serentak)
                .map(|_| {
                    sc.spawn(|| {
                        let mut terendah = f64::INFINITY;
                        while let Some(&k) = kotak.get(berikut.fetch_add(1, Ordering::Relaxed)) {
                            let s = compute_ssimulacra2(&potongan(&x, l, k)?, &potongan(&y, l, k)?).map_err(galat_metrik)?;
                            terendah = terendah.min(s);
                        }
                        Ok(terendah)
                    })
                })
                .collect();
            utas.into_iter().try_fold(f64::INFINITY, |m, u| {
                Ok(m.min(u.join().map_err(|_| galat("Visually lossless check failed"))??))
            })
        })
    };
    latar_uji(ada_alfa(&a) || ada_alfa(&b)).iter().try_fold(f64::INFINITY, |m, latar| Ok(m.min(nilai(*latar)?)))
}

/// Kotak (x0, y0, x1, y1) dari gambar RGB8 selebar `lebar`, tanpa menyalin.
fn potongan(rgb: &[u8], lebar: u32, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> Result<PixelView<'_>, Galat> {
    let baris = lebar as usize * 3;
    let awal = y0 as usize * baris + x0 as usize * 3;
    let akhir = (y1 as usize - 1) * baris + x1 as usize * 3;
    PixelView::new(&rgb[awal..akhir], x1 - x0, y1 - y0, baris, PixelFormat::RGB8_SRGB).map_err(galat_metrik)
}

// ---------------------------------------------------------------------------

/// Gambar kecil: utuh. Gambar besar: mosaik petak. Petak sejajar kelipatan 16,
/// jadi blok JPEG/WebP di mosaik tidak memotong batas petak.
struct Sampel {
    /// Isi sampel nyaris tanpa kehilangan: JPEG 4:4:4 q100 untuk keluaran JPEG
    /// (libcaesium merusak konversi ke JPEG, lihat mesin.rs), selain itu PNG.
    byte: Vec<u8>,
    format: FormatKeluaran,
    bahan: Option<Bahan>,
    acuan: Vec<(u8, Ssimulacra2Reference)>,
    dimensi: (u32, u32),
}

impl Sampel {
    fn baru(asli: &DynamicImage, untuk_jpeg: bool) -> Result<Self, Galat> {
        let mosaik;
        let g = if asli.width() as u64 * asli.height() as u64 > PIKSEL_PENUH {
            mosaik = buat_mosaik(asli);
            &mosaik
        } else {
            asli
        };
        let (l, t) = (g.width(), g.height());
        let mut acuan = Vec::new();
        for latar in latar_uji(ada_alfa(g)) {
            let rgb = ratakan(g, *latar);
            acuan.push((*latar, Ssimulacra2Reference::new(&tampak(&rgb, l, t)?).map_err(galat_metrik)?));
        }
        let mut byte = Vec::new();
        let rusak = |e: image::ImageError| galat(format!("Cannot prepare sample: {e}"));
        if untuk_jpeg {
            let rgb = image::RgbImage::from_raw(l, t, ratakan(g, 0).into_owned()).ok_or_else(|| galat("Cannot prepare sample"))?;
            JpegEncoder::new_with_quality(&mut byte, 100).encode_image(&rgb).map_err(rusak)?;
            let bahan = Some(Bahan::dari_gambar(rgb.into(), Vec::new()));
            return Ok(Sampel { byte, format: FormatKeluaran::Jpeg, bahan, acuan, dimensi: (l, t) });
        }
        let enc = PngEncoder::new_with_quality(Cursor::new(&mut byte), CompressionType::Fast, FilterType::Sub);
        // Tanpa alfa ditulis RGB supaya encoder memilih jalur yang sama dengan aslinya.
        let hasil = if ada_alfa(g) {
            enc.write_image(g.to_rgba8().as_raw(), l, t, image::ExtendedColorType::Rgba8)
        } else {
            enc.write_image(&ratakan(g, 0), l, t, image::ExtendedColorType::Rgb8)
        };
        hasil.map_err(rusak)?;
        Ok(Sampel { byte, format: FormatKeluaran::Png, bahan: None, acuan, dimensi: (l, t) })
    }

    fn skor(&self, hasil: &DynamicImage) -> Result<f64, Galat> {
        let (l, t) = self.dimensi;
        if (hasil.width(), hasil.height()) != (l, t) {
            return Err(galat("Visually lossless check failed: the sample has different dimensions"));
        }
        let mut skor = f64::INFINITY;
        for (latar, r) in &self.acuan {
            let rgb = ratakan(hasil, *latar);
            skor = skor.min(r.compare(&tampak(&rgb, l, t)?).map_err(galat_metrik)?);
        }
        Ok(skor)
    }
}

/// Susunan petak mengikuti bentuk gambar (12 x 1 untuk panorama, 1 x 12 untuk
/// tangkapan layar panjang), jadi sampel selalu kecil.
fn buat_mosaik(g: &DynamicImage) -> DynamicImage {
    let (l, t) = (g.width(), g.height());
    let (pl, pt) = (SISI_PETAK.min(l), SISI_PETAK.min(t));
    let (muat_x, muat_y) = (l / pl, t / pt);
    let ideal = (JUMLAH_PETAK as f64 * l as f64 / t as f64).sqrt().round() as u32;
    let nx = ideal.clamp(1, JUMLAH_PETAK).min(muat_x);
    let ny = (JUMLAH_PETAK / nx).clamp(1, muat_y);
    let letak = |i: u32, n: u32, ukuran: u32, petak: u32| {
        // Petak tunggal diambil dari tengah.
        let (i, n) = if n == 1 { (1, 2) } else { (i, n - 1) };
        ((ukuran - petak) as u64 * i as u64 / n as u64) as u32 & !15
    };
    let mut m = if g.color().has_alpha() {
        DynamicImage::new_rgba8(nx * pl, ny * pt)
    } else {
        DynamicImage::new_rgb8(nx * pl, ny * pt)
    };
    for j in 0..ny {
        for i in 0..nx {
            let petak = g.crop_imm(letak(i, nx, l, pl), letak(j, ny, t, pt), pl, pt);
            image::imageops::replace(&mut m, &petak, (i * pl) as i64, (j * pt) as i64);
        }
    }
    m
}

/// RGB8, atau RGBA8 bila gambarnya punya kanal alfa.
fn dekode(isi: &[u8]) -> Result<DynamicImage, Galat> {
    let g = ImageReader::new(Cursor::new(isi))
        .with_guessed_format()
        .map_err(|e| galat(format!("Cannot read image: {e}")))?
        .decode()
        .map_err(|e| galat(format!("Corrupt or unsupported image: {e}")))?;
    Ok(if g.color().has_alpha() { g.into_rgba8().into() } else { g.into_rgb8().into() })
}

fn ada_alfa(g: &DynamicImage) -> bool {
    g.as_rgba8().is_some_and(|g| g.pixels().any(|p| p[3] != 255))
}

/// Transparansi dinilai di atas latar hitam DAN putih; warna di piksel yang
/// sepenuhnya transparan tidak terlihat, jadi tidak ikut dinilai.
fn latar_uji(transparan: bool) -> &'static [u8] {
    if transparan {
        &[0, 255]
    } else {
        &[0]
    }
}

fn ratakan(g: &DynamicImage, latar: u8) -> Cow<'_, [u8]> {
    let Some(rgba) = g.as_rgba8() else { return Cow::Borrowed(g.as_bytes()) };
    let mut v = Vec::with_capacity(rgba.width() as usize * rgba.height() as usize * 3);
    for p in rgba.pixels() {
        let a = p[3] as u32;
        if a == 255 {
            v.extend_from_slice(&p.0[..3]);
        } else {
            v.extend(p.0[..3].iter().map(|&c| ((c as u32 * a + latar as u32 * (255 - a) + 127) / 255) as u8));
        }
    }
    Cow::Owned(v)
}

fn tampak(rgb: &[u8], lebar: u32, tinggi: u32) -> Result<PixelView<'_>, Galat> {
    PixelView::new(rgb, lebar, tinggi, lebar as usize * 3, PixelFormat::RGB8_SRGB).map_err(galat_metrik)
}

fn galat_metrik(e: impl std::fmt::Display) -> Galat {
    galat(format!("Visually lossless check failed: {e}"))
}

#[cfg(test)]
mod uji {
    use super::*;

    #[test]
    fn pencarian_menemukan_kualitas_terendah() {
        // Kurva nyata kira-kira: naik makin landai mendekati 100.
        for target_q in [45, 60, 73, 88, 95, 98] {
            let mut n = 0;
            let q = cari_kualitas(|q| {
                n += 1;
                Ok(90.0 + (q as f64 - target_q as f64) * 0.6)
            });
            assert_eq!(q.unwrap(), Some(target_q));
            assert!(n <= 6, "q {target_q}: {n} percobaan");
        }
        // Undakan tajam (interpolasi menyesatkan): tetap benar dan berakhir.
        assert_eq!(cari_kualitas(|q| Ok(if q >= 73 { 99.0 } else { 10.0 })).unwrap(), Some(73));
        assert_eq!(cari_kualitas(|_| Ok(99.0)).unwrap(), Some(KUALITAS_MIN));
        assert_eq!(cari_kualitas(|_| Ok(50.0)).unwrap(), None);
    }

    #[test]
    fn mosaik_petak_sejajar_dan_dari_sudut_ke_sudut() {
        let g = image::RgbImage::from_fn(4000, 3000, |x, y| image::Rgb([(x / 16) as u8, (y / 16) as u8, 7]));
        let m = buat_mosaik(&g.clone().into()).into_rgb8();
        assert_eq!(m.dimensions(), (1024, 768));
        assert_eq!(m.get_pixel(0, 0), g.get_pixel(0, 0));
        // Petak terakhir menyentuh sisi kanan-bawah (selisih < 16 px).
        assert_eq!(m.get_pixel(1023, 767), g.get_pixel((4000 - 256) / 16 * 16 + 255, (3000 - 256) / 16 * 16 + 255));
    }

    #[test]
    fn sampel_kecil_untuk_segala_bentuk() {
        for (l, t) in [(750, 30_000), (30_000, 400), (100, 20_000), (1025, 800), (12_000, 9_000), (3_000_000, 1)] {
            let m = buat_mosaik(&DynamicImage::new_luma8(l, t));
            assert!(m.width() as u64 * m.height() as u64 <= 12 * 256 * 256, "{l}x{t} -> {}x{}", m.width(), m.height());
        }
    }

    #[test]
    fn verifikasi_menemukan_satu_bagian_yang_rusak() {
        let asli = image::RgbImage::from_fn(1200, 1600, |x, y| image::Rgb([(x / 5) as u8, (y / 7) as u8, ((x ^ y) / 8) as u8]));
        let png = |g: &image::RgbImage| {
            let mut v = Vec::new();
            g.write_to(&mut Cursor::new(&mut v), image::ImageFormat::Png).unwrap();
            v
        };
        let mut rusak = asli.clone();
        for (x, y, p) in rusak.enumerate_pixels_mut() {
            if y > 1300 && (x / 8 + y / 8) % 2 == 0 {
                p.0 = p.0.map(|c| c.saturating_add(24));
            }
        }
        assert_eq!(verifikasi(&png(&asli), &png(&asli)).unwrap(), 100.0);
        assert!(verifikasi(&png(&asli), &png(&rusak)).unwrap() < SKOR_TARGET);
    }

    #[test]
    fn warna_tersembunyi_di_piksel_transparan_diabaikan() {
        let polos = |p| DynamicImage::from(image::RgbaImage::from_pixel(32, 32, image::Rgba(p)));
        let (a, b) = (polos([200, 10, 10, 0]), polos([0, 0, 0, 0]));
        assert_eq!(ratakan(&a, 255), ratakan(&b, 255));
        assert_eq!(ratakan(&a, 0), ratakan(&b, 0));
    }
}
