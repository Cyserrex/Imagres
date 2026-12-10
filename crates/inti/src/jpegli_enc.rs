//! Encoder jpegli (Google, BSD): keluarannya JPEG biasa yang terbaca di mana pun.
//!
//! jpegli hanya menerima piksel, jadi metadata (EXIF, XMP, ICC, komentar)
//! disalin sendiri dari JPEG sumber dengan aturan yang sama seperti jalur
//! mozjpeg. Sesudahnya mozjpeg menata ulang scan tanpa menyentuh koefisien
//! (lossless): sekaligus memenuhi opsi progresif/non-progresif.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::AtomicBool;

use caesium::parameters::{CSParameters, ChromaSubsampling};
use image::metadata::Orientation;
use image::DynamicImage;
use jpegli::{ColorSpace, Compress, Marker};

use crate::kompres::{galat, Galat};
use crate::mesin::{baca_piksel, caesium_sekali, cek_batal, chroma_bawaan, exif_orientasi};
use crate::opsi::FormatKeluaran;

const AWALAN_ICC: &[u8] = b"ICC_PROFILE\0";
const AWALAN_EXIF: &[u8] = b"Exif\0\0";

/// Piksel + metadata dari satu JPEG, siap di-encode berkali-kali.
pub(crate) struct Bahan {
    piksel: Vec<u8>,
    lebar: usize,
    tinggi: usize,
    abu: bool,
    /// (nomor penanda, isi tanpa panjang)
    segmen: Vec<(u8, Vec<u8>)>,
}

impl Bahan {
    /// `jpeg` tanpa resize (sudah disiapkan mesin). `None` = CMYK/YCCK.
    pub fn baru(jpeg: &[u8], params: &CSParameters) -> Result<Option<Self>, Galat> {
        let mut p = *params;
        (p.width, p.height) = (0, 0);
        let px = baca_piksel(jpeg, FormatKeluaran::Jpeg, &p, true)?;
        if px.cmyk {
            return Ok(None);
        }
        Ok(Some(Self::dari_gambar(px.gambar, segmen_metadata(jpeg, params.keep_metadata))))
    }

    pub fn dari_gambar(g: DynamicImage, segmen: Vec<(u8, Vec<u8>)>) -> Self {
        let (lebar, tinggi) = (g.width() as usize, g.height() as usize);
        let abu = !g.color().has_color();
        let piksel = if abu { g.into_luma8().into_raw() } else { g.into_rgb8().into_raw() };
        Bahan { piksel, lebar, tinggi, abu, segmen }
    }

    /// `true` = penataan scan terpaksa non-progresif (lihat mesin.rs).
    pub fn encode(&self, q: u32, chroma: ChromaSubsampling, params: &CSParameters) -> Result<(Vec<u8>, bool), Galat> {
        let mentah = self.encode_mentah(q, chroma)?;
        let mut p = *params;
        (p.width, p.height) = (0, 0);
        p.jpeg.optimize = true;
        // Segmen sudah disaring di sini; jangan disaring lagi.
        p.keep_metadata = true;
        let (rapi, non_progresif) = caesium_sekali(&mentah, FormatKeluaran::Jpeg, FormatKeluaran::Jpeg, p)?;
        // Keluaran jpegli sendiri sudah progresif: pakai yang lebih kecil,
        // kecuali pengguna meminta non-progresif.
        if params.jpeg.progressive && mentah.len() <= rapi.len() {
            return Ok((mentah, false));
        }
        Ok((rapi, non_progresif))
    }

    /// Kualitas tertinggi yang hasilnya masih <= `maks` byte; kalau tidak ada,
    /// hasil terkecil.
    pub fn encode_maks(
        &self,
        maks: usize,
        chroma: ChromaSubsampling,
        params: &CSParameters,
        batal: &AtomicBool,
    ) -> Result<(Vec<u8>, bool), Galat> {
        let (mut rendah, mut tinggi) = (1u32, 100u32);
        let mut terbaik = None;
        while rendah <= tinggi {
            cek_batal(batal)?;
            let q = (rendah + tinggi) / 2;
            let h = self.encode(q, chroma, params)?;
            if h.0.len() <= maks {
                terbaik = Some(h);
                rendah = q + 1;
            } else {
                tinggi = q - 1;
            }
        }
        match terbaik {
            Some(h) => Ok(h),
            None => self.encode(1, chroma, params),
        }
    }

    pub fn encode_mentah(&self, q: u32, chroma: ChromaSubsampling) -> Result<Vec<u8>, Galat> {
        // Galat C dilaporkan pembungkus `jpegli` sebagai panic.
        catch_unwind(AssertUnwindSafe(|| -> std::io::Result<Vec<u8>> {
            let mut c = Compress::new(if self.abu { ColorSpace::JCS_GRAYSCALE } else { ColorSpace::JCS_RGB });
            c.set_size(self.lebar, self.tinggi);
            c.set_quality(q as f32);
            c.set_optimize_coding(true);
            if !self.abu {
                let px = match chroma_bawaan(chroma) {
                    ChromaSubsampling::CS444 => (1, 1),
                    ChromaSubsampling::CS422 => (2, 1),
                    ChromaSubsampling::CS411 => (4, 1),
                    _ => (2, 2),
                };
                c.set_chroma_sampling_pixel_sizes(px, px);
            }
            let mut c = c.start_compress(Vec::new())?;
            for (nomor, isi) in &self.segmen {
                c.write_marker(penanda(*nomor), isi);
            }
            c.write_scanlines(&self.piksel)?;
            c.finish()
        }))
        .map_err(|_| galat("jpegli could not encode this image"))?
        .map_err(|e| galat(format!("jpegli could not encode this image: {e}")))
    }
}

fn penanda(nomor: u8) -> Marker {
    if nomor == 0xFE {
        Marker::COM
    } else {
        Marker::APP(nomor - 0xE0)
    }
}

/// Segmen metadata yang dibawa: semuanya bila dipertahankan; kalau tidak, hanya
/// profil warna dan orientasi (tanpanya warna/arah gambar berubah).
fn segmen_metadata(jpeg: &[u8], pertahankan: bool) -> Vec<(u8, Vec<u8>)> {
    let mut v = Vec::new();
    for (nomor, isi) in (SegmenJpeg { b: jpeg, i: 2 }) {
        let simpan = match nomor {
            0xE2 if isi.starts_with(AWALAN_ICC) => true,
            // MPF menunjuk gambar kedua lewat offset berkas: tidak sah lagi.
            0xE2 if isi.starts_with(b"MPF\0") => false,
            0xE1 if !pertahankan && isi.starts_with(AWALAN_EXIF) => {
                if let Some(o) = Orientation::from_exif_chunk(&isi[AWALAN_EXIF.len()..]) {
                    if o != Orientation::NoTransforms {
                        v.push((0xE1, [AWALAN_EXIF, &exif_orientasi(o)].concat()));
                    }
                }
                false
            }
            // APP0 (JFIF) dan APP14 (Adobe) ditulis encoder sendiri.
            0xE0 | 0xEE => false,
            0xE1..=0xEF | 0xFE => pertahankan,
            _ => false,
        };
        if simpan {
            v.push((nomor, isi.to_vec()));
        }
    }
    v
}

/// Jumlah komponen warna dari SOF (4 = CMYK/YCCK); `None` bila bukan JPEG.
pub(crate) fn jumlah_komponen(jpeg: &[u8]) -> Option<u8> {
    if !jpeg.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    SegmenJpeg { b: jpeg, i: 2 }
        .find(|(n, _)| (0xC0..=0xCF).contains(n) && !matches!(n, 0xC4 | 0xC8 | 0xCC))
        .and_then(|(_, isi)| isi.get(5).copied())
}

/// Segmen sebelum data gambar: (nomor penanda, isi tanpa panjang).
struct SegmenJpeg<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Iterator for SegmenJpeg<'a> {
    type Item = (u8, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let (a, n) = (*self.b.get(self.i)?, *self.b.get(self.i + 1)?);
            if a != 0xFF || n == 0xDA || n == 0xD9 {
                return None;
            }
            if n == 0xFF {
                self.i += 1; // byte pengisi
                continue;
            }
            if (0xD0..=0xD7).contains(&n) || n == 0x01 {
                self.i += 2;
                continue;
            }
            let p = u16::from_be_bytes([*self.b.get(self.i + 2)?, *self.b.get(self.i + 3)?]) as usize;
            let isi = self.b.get(self.i + 4..self.i + 2 + p)?;
            self.i += 2 + p;
            return Some((n, isi));
        }
    }
}
