//! Kompres satu berkas. Port `CImage::compress` (src/models/CImage.cpp) dengan
//! beberapa perbaikan yang disengaja (lihat komentar BEDA).
//!
//! Prinsip keamanan data:
//! - Hasil selalu ditulis ke berkas temp di folder keluaran, tidak pernah
//!   langsung ke tujuan. Gagal di tengah = tujuan tidak tersentuh, temp terhapus.
//! - Hasil dipasang dengan rename (MoveFileEx REPLACE_EXISTING), jadi pada
//!   volume yang sama tidak ada jeda "lama sudah hilang, baru belum ada".

use std::fmt;
use std::fs::{self, File, FileTimes};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::SystemTime;

use tempfile::TempPath;

use image::metadata::Orientation;
use image::{ImageDecoder, ImageFormat, ImageReader};
use caesium::parameters::{ChromaSubsampling, CSParameters, TiffCompression, TiffDeflateLevel};
use caesium::SupportedFileTypes;

use crate::opsi::{
    ChromaJpeg, FormatKeluaran, LevelDeflateTiff, MetodeTiff, NasibAsli, Opsi,
};
use crate::mesin;
use crate::tujuan::{self, folder_keluaran};
use crate::resize::{self, UkuranAsli};
use crate::visual::InfoVisual;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Hasil kompresi dipakai.
    Terkompres,
    /// Hasil tidak lebih kecil; berkas asli yang disalin/dipertahankan.
    Dilewati,
}

#[derive(Debug, Clone)]
pub struct Hasil {
    pub status: Status,
    pub jalur_hasil: PathBuf,
    pub ukuran_asli: u64,
    pub ukuran_hasil: u64,
    /// Masalah non-fatal (mis. berkas asli gagal dipindah ke sampah).
    pub peringatan: Vec<String>,
    /// Lebar x tinggi seperti tampak (rotasi EXIF diterapkan); None bila tak terbaca.
    pub dimensi_asli: Option<(u32, u32)>,
    pub dimensi_hasil: Option<(u32, u32)>,
    /// Mode visually lossless: kualitas terpilih dan skornya.
    pub visual: Option<InfoVisual>,
}

impl Hasil {
    /// Persen penghematan, 0..=100 (negatif tidak mungkin karena Dilewati).
    pub fn hemat_persen(&self) -> f64 {
        if self.ukuran_asli == 0 {
            return 0.0;
        }
        100.0 - (self.ukuran_hasil as f64 / self.ukuran_asli as f64 * 100.0)
    }
}

#[derive(Debug, Clone)]
pub struct Galat(pub String);

impl fmt::Display for Galat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Galat {}

pub(crate) fn galat(pesan: impl Into<String>) -> Galat {
    Galat(pesan.into())
}

pub(crate) fn galat_io(konteks: &str, jalur: &Path, e: io::Error) -> Galat {
    Galat(format!("{konteks} ({}): {e}", jalur.display()))
}

/// Tanggal berkas asli, dibaca sebelum apa pun disentuh.
struct TanggalAsli {
    dibuat: Option<SystemTime>,
    diubah: Option<SystemTime>,
    diakses: Option<SystemTime>,
}

pub fn kompres_satu(masukan: &Path, opsi: &Opsi) -> Result<Hasil, Galat> {
    kompres_satu_batal(masukan, opsi, &AtomicBool::new(false))
}

/// Seperti `kompres_satu`, tetapi berhenti dengan galat begitu `batal` menyala.
/// Pembatalan hanya terjadi sebelum hasil dipasang, jadi tujuan tetap utuh.
pub fn kompres_satu_batal(masukan: &Path, opsi: &Opsi, batal: &AtomicBool) -> Result<Hasil, Galat> {
    let meta = fs::metadata(masukan).map_err(|_| galat(format!("Input file does not exist: {}", masukan.display())))?;
    if !meta.is_file() {
        return Err(galat(format!("Not a file: {}", masukan.display())));
    }
    let ukuran_asli = meta.len();
    let dimensi_asli = baca_ukuran(masukan).ok().map(|u| u.tampak());
    let tanggal_asli = TanggalAsli {
        dibuat: meta.created().ok(),
        diubah: meta.modified().ok(),
        diakses: meta.accessed().ok(),
    };

    let format_masukan = deteksi_format(masukan)?;
    let konversi = match opsi.format {
        FormatKeluaran::SamaDenganMasukan => false,
        f => f != format_masukan,
    };

    let folder = folder_keluaran(masukan, opsi);
    fs::create_dir_all(&folder).map_err(|e| galat_io("Cannot create output folder", &folder, e))?;
    let mut jalur_keluaran = folder.join(tujuan::nama_hasil(masukan, opsi));

    // Berkas temp di folder keluaran: rename ke tujuan nanti tetap satu volume.
    let stem = masukan.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ekstensi_keluaran = jalur_keluaran.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    let temp = tempfile::Builder::new()
        .prefix(&format!("{stem}."))
        .suffix(&format!(".imagres-tmp.{ekstensi_keluaran}"))
        .tempfile_in(&folder)
        .map_err(|e| galat_io("Cannot create temporary file", &folder, e))?
        .into_temp_path();

    let isi = fs::read(masukan).map_err(|e| galat_io("Cannot read file", masukan, e))?;
    let params = parameter_libcaesium(masukan, opsi)?;
    let hasil = mesin::proses(isi, opsi, params, format_masukan, batal)?;
    let (info_visual, mut peringatan) = (hasil.visual, hasil.peringatan);
    let lebih_besar = opsi.lewati_jika_lebih_besar && hasil.byte.len() as u64 >= ukuran_asli;

    let byte = if lebih_besar {
        drop(hasil.byte);
        // Hasil tidak dipakai: berkas asli, dengan ekstensi aslinya bila dikonversi.
        if konversi {
            jalur_keluaran = folder.join(tujuan::nama_cadangan(masukan, opsi));
        }
        let isi = fs::read(masukan).map_err(|e| galat_io("Cannot read file", masukan, e))?;
        // BEDA: dulu salinan asli selalu utuh, jadi "buang metadata" membiarkan
        // EXIF dan GPS ikut tersalin. Pilihan metadata tetap berlaku di sini.
        let ubahan = mesin::versi_asli(&isi, format_masukan, opsi, params, &mut peringatan);
        if ubahan.is_none() && tujuan::sama_berkas(&jalur_keluaran, masukan) {
            // Tujuan = berkas asli itu sendiri dan tidak ada yang perlu diubah.
            return Ok(Hasil {
                status: Status::Dilewati,
                jalur_hasil: jalur_keluaran,
                ukuran_asli,
                ukuran_hasil: ukuran_asli,
                peringatan,
                dimensi_asli,
                dimensi_hasil: dimensi_asli,
                visual: None,
            });
        }
        // BEDA: dulu berkas yang sudah ada di tujuan dibiarkan dan dilaporkan
        // sebagai hasil, padahal bisa jadi sisa jalan sebelumnya dengan opsi lain.
        ubahan.unwrap_or(isi)
    } else {
        hasil.byte
    };
    fs::write(&temp, &byte).map_err(|e| galat_io("Cannot write output file", &temp, e))?;
    drop(byte);

    // true bila berkas asli sudah tidak ada di tempat semula (tertimpa hasil).
    let asli_sudah_diganti = pasang(temp, &jalur_keluaran, masukan, opsi)?;

    // BEDA: C++ melewatkan pemindahan asli setiap kali berkas keluaran lama ada
    // di folder masukan, walau itu bukan berkas asli. Di sini hanya dilewati
    // bila berkas asli memang sudah tertimpa.
    if let Some(nasib) = opsi.nasib_asli {
        if !asli_sudah_diganti {
            let hasil = match nasib {
                NasibAsli::KeSampah => trash::delete(masukan).map_err(|e| e.to_string()),
                NasibAsli::Hapus => fs::remove_file(masukan).map_err(|e| e.to_string()),
            };
            if let Err(e) = hasil {
                peringatan.push(match nasib {
                    NasibAsli::KeSampah => format!("{}: {e}", crate::pesan::GAGAL_KE_SAMPAH),
                    NasibAsli::Hapus => format!("{}: {e}", crate::pesan::GAGAL_HAPUS_ASLI),
                });
            }
        }
    }

    if opsi.tanggal.ada() {
        if let Err(e) = salin_tanggal(&jalur_keluaran, &tanggal_asli, opsi) {
            peringatan.push(format!("{}: {e}", crate::pesan::GAGAL_TANGGAL));
        }
    }

    let ukuran_hasil = fs::metadata(&jalur_keluaran)
        .map_err(|e| galat_io("Cannot read output file", &jalur_keluaran, e))?
        .len();

    let dimensi_hasil = baca_ukuran(&jalur_keluaran).ok().map(|u| u.tampak());
    Ok(Hasil {
        status: if lebih_besar { Status::Dilewati } else { Status::Terkompres },
        jalur_hasil: jalur_keluaran,
        ukuran_asli,
        ukuran_hasil,
        peringatan,
        dimensi_asli,
        dimensi_hasil,
        visual: info_visual.filter(|_| !lebih_besar),
    })
}

/// Pasang berkas temp di `tujuan` dengan satu rename yang menimpa. `true` bila
/// tujuan adalah berkas asli itu sendiri (kini sudah tertimpa).
fn pasang(temp: TempPath, tujuan: &Path, masukan: &Path, opsi: &Opsi) -> Result<bool, Galat> {
    let tujuan_adalah_asli = tujuan::sama_berkas(tujuan, masukan);
    if tujuan.exists() {
        let di_folder_masukan = match (tujuan.parent(), masukan.parent()) {
            (Some(a), Some(b)) => tujuan::sama_folder(a, b),
            _ => false,
        };
        if perlu_ke_sampah(tujuan_adalah_asli, di_folder_masukan, opsi.nasib_asli) {
            // Kalau gagal (mis. NAS), rename di bawah tetap menimpanya.
            let _ = trash::delete(tujuan);
        }
    }
    // BEDA: C++ menghapus tujuan lalu menyalin (ada jeda kehilangan data bila
    // salin gagal). Di sini satu rename yang menimpa.
    if let Err(e) = temp.persist(tujuan) {
        // Rename gagal (jarang, mis. berkas tujuan terkunci): coba salin.
        fs::copy(&e.path, tujuan).map_err(|e| galat_io("Cannot write output file", tujuan, e))?;
    }
    Ok(tujuan_adalah_asli)
}

/// Berkas yang sudah ada di tujuan dibuang ke Recycle Bin dulu bila letaknya
/// di folder masukan: di sana ia bisa jadi foto lain milik pengguna (mis.
/// `a.jpg` saat `a.jpeg` dikompres ke JPEG), bukan hasil lama. Di folder
/// keluaran terpisah hasil lama cukup ditimpa, seperti Caesium. Berkas asli
/// sendiri tidak dibuang ke sana bila pengguna memilih hapus permanen.
fn perlu_ke_sampah(tujuan_adalah_asli: bool, di_folder_masukan: bool, nasib: Option<NasibAsli>) -> bool {
    di_folder_masukan && (!tujuan_adalah_asli || nasib != Some(NasibAsli::Hapus))
}

/// Format dari isi berkas (bukan ekstensi).
pub fn deteksi_format(jalur: &Path) -> Result<FormatKeluaran, Galat> {
    let reader = ImageReader::open(jalur)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| galat_io("Cannot read file", jalur, e))?;
    match reader.format() {
        Some(ImageFormat::Jpeg) => Ok(FormatKeluaran::Jpeg),
        Some(ImageFormat::Png) => Ok(FormatKeluaran::Png),
        Some(ImageFormat::WebP) => Ok(FormatKeluaran::WebP),
        Some(ImageFormat::Tiff) => Ok(FormatKeluaran::Tiff),
        _ => Err(galat(format!("Unsupported image format: {}", jalur.display()))),
    }
}

/// Ukuran piksel + apakah EXIF memutar gambar 90 derajat.
pub fn baca_ukuran(jalur: &Path) -> Result<UkuranAsli, Galat> {
    let reader = ImageReader::open(jalur)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| galat_io("Cannot read file", jalur, e))?;
    // Hanya JPEG yang lazim ditampilkan terputar menurut EXIF.
    let jpeg = reader.format() == Some(ImageFormat::Jpeg);
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| galat(format!("Corrupt or unsupported image ({}): {e}", jalur.display())))?;
    let (lebar, tinggi) = decoder.dimensions();
    let terputar_metadata = jpeg && matches!(
        decoder.orientation(),
        Ok(Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH)
    );
    Ok(UkuranAsli { lebar, tinggi, terputar_metadata })
}

/// Padanan `CImage::getCSParameters`.
pub(crate) fn parameter_libcaesium(masukan: &Path, opsi: &Opsi) -> Result<CSParameters, Galat> {
    let mut p = CSParameters::new();
    p.keep_metadata = opsi.pertahankan_metadata;
    // Tanpa ini membuang metadata membuat foto HP tampil miring.
    p.keep_rotation = true;
    p.jpeg.quality = opsi.jpeg_kualitas;
    p.jpeg.progressive = opsi.jpeg_progresif;
    p.jpeg.optimize = opsi.lossless;
    p.jpeg.chroma_subsampling = match opsi.jpeg_chroma {
        ChromaJpeg::Otomatis => ChromaSubsampling::Auto,
        ChromaJpeg::Cs444 => ChromaSubsampling::CS444,
        ChromaJpeg::Cs422 => ChromaSubsampling::CS422,
        ChromaJpeg::Cs420 => ChromaSubsampling::CS420,
        ChromaJpeg::Cs411 => ChromaSubsampling::CS411,
    };
    p.png.quality = opsi.png_kualitas;
    p.png.optimization_level = opsi.png_level_optimasi;
    p.png.optimize = opsi.lossless;
    p.png.force_zopfli = false;
    p.gif.quality = 20;
    p.webp.quality = opsi.webp_kualitas;
    p.webp.lossless = opsi.lossless;
    p.tiff.algorithm = match opsi.tiff_metode {
        MetodeTiff::TanpaKompresi => TiffCompression::Uncompressed,
        MetodeTiff::Lzw => TiffCompression::Lzw,
        MetodeTiff::Deflate => TiffCompression::Deflate,
        MetodeTiff::Packbits => TiffCompression::Packbits,
    };
    p.tiff.deflate_level = match opsi.tiff_level_deflate {
        LevelDeflateTiff::Cepat => TiffDeflateLevel::Fast,
        LevelDeflateTiff::Seimbang => TiffDeflateLevel::Balanced,
        LevelDeflateTiff::Terbaik => TiffDeflateLevel::Best,
    };
    if let Some(r) = opsi.resize {
        let ukuran = baca_ukuran(masukan)?;
        let (w, h) = resize::untuk_libcaesium(ukuran, r);
        p.width = w;
        p.height = h;
    }
    Ok(p)
}

pub(crate) fn tipe_libcaesium(f: FormatKeluaran) -> SupportedFileTypes {
    match f {
        FormatKeluaran::Jpeg => SupportedFileTypes::Jpeg,
        FormatKeluaran::Png => SupportedFileTypes::Png,
        FormatKeluaran::WebP => SupportedFileTypes::WebP,
        FormatKeluaran::Tiff => SupportedFileTypes::Tiff,
        FormatKeluaran::SamaDenganMasukan => SupportedFileTypes::Unkn,
    }
}

fn salin_tanggal(jalur: &Path, asli: &TanggalAsli, opsi: &Opsi) -> io::Result<()> {
    let mut waktu = FileTimes::new();
    if opsi.tanggal.diubah {
        if let Some(t) = asli.diubah {
            waktu = waktu.set_modified(t);
        }
    }
    if opsi.tanggal.diakses {
        if let Some(t) = asli.diakses {
            waktu = waktu.set_accessed(t);
        }
    }
    #[cfg(windows)]
    if opsi.tanggal.dibuat {
        use std::os::windows::fs::FileTimesExt;
        if let Some(t) = asli.dibuat {
            waktu = waktu.set_created(t);
        }
    }
    File::options().write(true).open(jalur)?.set_times(waktu)
}

#[cfg(test)]
mod uji {
    use super::*;

    #[test]
    fn berkas_di_folder_masukan_dibuang_ke_sampah_dulu() {
        let hapus = Some(NasibAsli::Hapus);
        // Berkas lain di folder masukan (mis. a.jpg saat a.jpeg dikompres): selalu.
        assert!(perlu_ke_sampah(false, true, None));
        assert!(perlu_ke_sampah(false, true, hapus));
        // Berkas asli sendiri: kecuali pengguna memilih hapus permanen.
        assert!(perlu_ke_sampah(true, true, None));
        assert!(!perlu_ke_sampah(true, true, hapus));
        // Hasil lama di folder keluaran terpisah: cukup ditimpa.
        assert!(!perlu_ke_sampah(false, false, None));
    }
}
