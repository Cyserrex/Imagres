//! Kompres satu berkas. Port `CImage::compress` (src/models/CImage.cpp) dengan
//! beberapa perbaikan yang disengaja (lihat komentar BEDA).
//!
//! Prinsip keamanan data:
//! - libcaesium selalu menulis ke berkas temp di folder keluaran, tidak pernah
//!   langsung ke tujuan. Gagal di tengah = tujuan tidak tersentuh, temp terhapus.
//! - Hasil dipasang dengan rename (MoveFileEx REPLACE_EXISTING), jadi pada
//!   volume yang sama tidak ada jeda "lama sudah hilang, baru belum ada".

use std::fmt;
use std::fs::{self, File, FileTimes};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use image::metadata::Orientation;
use image::{ImageDecoder, ImageFormat, ImageReader};
use caesium::parameters::{ChromaSubsampling, CSParameters, TiffCompression, TiffDeflateLevel};
use caesium::SupportedFileTypes;

use crate::opsi::{
    ukuran_maks_byte, ChromaJpeg, FormatKeluaran, LevelDeflateTiff, MetodeTiff, ModeKompresi, NasibAsli, Opsi,
};
use crate::resize::{self, UkuranAsli};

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

    let ekstensi_asli = masukan.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    let ekstensi_keluaran = opsi.format.ekstensi().map(str::to_owned).unwrap_or_else(|| ekstensi_asli.clone());
    let stem = masukan.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let nama_keluaran = gabung_nama(&stem, &opsi.akhiran, &ekstensi_keluaran);
    let nama_ekstensi_asli = gabung_nama(&stem, &opsi.akhiran, &ekstensi_asli);

    let folder = folder_keluaran(masukan, opsi);
    fs::create_dir_all(&folder).map_err(|e| galat_io("Cannot create output folder", &folder, e))?;
    let mut jalur_keluaran = folder.join(&nama_keluaran);

    // Berkas temp di folder keluaran: rename ke tujuan nanti tetap satu volume.
    let temp = tempfile::Builder::new()
        .prefix(&format!("{stem}."))
        .suffix(&format!(".imagres-tmp.{ekstensi_keluaran}"))
        .tempfile_in(&folder)
        .map_err(|e| galat_io("Cannot create temporary file", &folder, e))?
        .into_temp_path();

    let params = parameter_libcaesium(masukan, opsi)?;
    let mut peringatan = Vec::new();
    if let Err(g) = jalankan_libcaesium(masukan, &temp, opsi, params, konversi, ukuran_asli) {
        // mozjpeg (progresif + optimize_coding) menolak sebagian JPEG nyata dengan
        // "Huffman code size table overflow" (kode 40); terukur 3 dari 40 JPEG
        // bawaan Windows, dan ketiganya lolos dalam mode non-progresif.
        if params.jpeg.progressive && g.0.starts_with("Internal JPEG error") {
            let mut p = params;
            p.jpeg.progressive = false;
            jalankan_libcaesium(masukan, &temp, opsi, p, konversi, ukuran_asli)?;
            peringatan.push(crate::pesan::non_progresif());
        } else {
            return Err(g);
        }
    }

    if opsi.pertahankan_metadata && opsi.hapus_gps {
        if let Err(e) = crate::gps::hapus_gps_berkas(&temp) {
            return Err(galat_io("Cannot remove GPS location", &temp, e));
        }
    }

    let ukuran_temp = fs::metadata(&temp).map_err(|e| galat_io("Cannot read compressed result", &temp, e))?.len();
    let lebih_besar = opsi.lewati_jika_lebih_besar && ukuran_temp >= ukuran_asli;
    // true bila berkas asli sudah tidak ada di tempat semula (tertimpa hasil).
    let mut asli_sudah_diganti = false;

    if lebih_besar {
        // Hasil konversi yang lebih besar dibuang; pakai berkas asli dengan ekstensi aslinya.
        if konversi {
            jalur_keluaran = folder.join(&nama_ekstensi_asli);
        }
        if jalur_keluaran.exists() {
            // Tujuan sudah ada (bisa jadi berkas asli itu sendiri): biarkan apa adanya.
            let ukuran_hasil = fs::metadata(&jalur_keluaran).map(|m| m.len()).unwrap_or(ukuran_asli);
            let dimensi_hasil = baca_ukuran(&jalur_keluaran).ok().map(|u| u.tampak());
            return Ok(Hasil {
                status: Status::Dilewati,
                jalur_hasil: jalur_keluaran,
                ukuran_asli,
                ukuran_hasil,
                peringatan,
                dimensi_asli,
                dimensi_hasil,
            });
        }
        fs::copy(masukan, &jalur_keluaran)
            .map_err(|e| galat_io("Cannot write output file", &jalur_keluaran, e))?;
        drop(temp);
        // Salinan berkas asli: lokasi juga dibuang (berkas asli tidak disentuh).
        if opsi.pertahankan_metadata && opsi.hapus_gps {
            if let Err(e) = crate::gps::hapus_gps_berkas(&jalur_keluaran) {
                peringatan.push(format!("Could not remove GPS location: {e}"));
            }
        }
    } else {
        let tujuan_adalah_asli = sama_jalur(&jalur_keluaran, masukan);
        if jalur_keluaran.exists() && opsi.folder_sama_dengan_masukan && opsi.nasib_asli != Some(NasibAsli::Hapus) {
            // Sama seperti C++: berkas lama di folder masukan dibuang ke Recycle Bin
            // dulu supaya bisa dipulihkan. Kalau gagal (mis. NAS), rename di bawah
            // tetap menimpanya.
            let _ = trash::delete(&jalur_keluaran);
        }
        // BEDA: C++ menghapus tujuan lalu menyalin (ada jeda kehilangan data bila
        // salin gagal). Di sini satu rename yang menimpa.
        if let Err(e) = temp.persist(&jalur_keluaran) {
            // Rename gagal (jarang, mis. berkas tujuan terkunci): coba salin.
            let temp = e.path;
            fs::copy(&temp, &jalur_keluaran)
                .map_err(|e| galat_io("Cannot write output file", &jalur_keluaran, e))?;
        }
        asli_sudah_diganti = tujuan_adalah_asli;
    }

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
    })
}

fn gabung_nama(stem: &str, akhiran: &str, ekstensi: &str) -> String {
    if ekstensi.is_empty() {
        format!("{stem}{akhiran}")
    } else {
        format!("{stem}{akhiran}.{ekstensi}")
    }
}

/// Folder tujuan untuk satu masukan.
pub fn folder_keluaran(masukan: &Path, opsi: &Opsi) -> PathBuf {
    let induk = masukan.parent().map(Path::to_path_buf).unwrap_or_default();
    if opsi.folder_sama_dengan_masukan {
        return induk;
    }
    if opsi.pertahankan_struktur {
        // BEDA: C++ memotong string sepanjang basePath tanpa memeriksa awalan.
        // Di sini hanya kalau induk memang di bawah folder dasar.
        if let Ok(relatif) = induk.strip_prefix(&opsi.folder_dasar) {
            return opsi.folder_keluaran.join(relatif);
        }
    }
    opsi.folder_keluaran.clone()
}

/// Bandingkan dua jalur sebagai berkas yang sama (Windows: tak peka huruf besar).
fn sama_jalur(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a.as_os_str().to_string_lossy().to_lowercase() == b.as_os_str().to_string_lossy().to_lowercase(),
    }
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
    let mut decoder = ImageReader::open(jalur)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| galat_io("Cannot read file", jalur, e))?
        .into_decoder()
        .map_err(|e| galat(format!("Corrupt or unsupported image ({}): {e}", jalur.display())))?;
    let (lebar, tinggi) = decoder.dimensions();
    let terputar_metadata = matches!(
        decoder.orientation(),
        Ok(Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH)
    );
    Ok(UkuranAsli { lebar, tinggi, terputar_metadata })
}

/// Padanan `CImage::getCSParameters`.
pub(crate) fn parameter_libcaesium(masukan: &Path, opsi: &Opsi) -> Result<CSParameters, Galat> {
    let mut p = CSParameters::new();
    p.keep_metadata = opsi.pertahankan_metadata;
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
        let (w, h) = resize::untuk_libcaesium(ukuran, r, opsi.pertahankan_metadata);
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

fn jalankan_libcaesium(
    masukan: &Path,
    temp: &Path,
    opsi: &Opsi,
    mut params: CSParameters,
    konversi: bool,
    ukuran_asli: u64,
) -> Result<(), Galat> {
    let params = &mut params;
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let gagal = |e: caesium::error::CaesiumError| galat(e.message);

    match (opsi.mode, konversi) {
        (ModeKompresi::Kualitas, false) => caesium::compress(s(masukan), s(temp), params).map_err(gagal),
        // BEDA: C++ mengonversi lewat QImage (kualitas 100) lalu mengompres lagi.
        // caesium::convert sudah mengompres dengan parameter yang sama: satu langkah.
        (ModeKompresi::Kualitas, true) => {
            caesium::convert(s(masukan), s(temp), params, tipe_libcaesium(opsi.format)).map_err(gagal)
        }
        (ModeKompresi::UkuranMaks { nilai, satuan }, _) => {
            let maks = ukuran_maks_byte(nilai, satuan, ukuran_asli) as usize;
            let sumber = if konversi {
                // Konversi hampir tanpa kehilangan dulu, baru cari ukuran target.
                let mut p100 = *params;
                p100.jpeg.quality = 100;
                p100.png.quality = 100;
                p100.webp.quality = 100;
                caesium::convert(s(masukan), s(temp), &p100, tipe_libcaesium(opsi.format)).map_err(gagal)?;
                // Resize sudah diterapkan saat konversi.
                params.width = 0;
                params.height = 0;
                temp
            } else {
                masukan
            };
            caesium::compress_to_size(s(sumber), s(temp), params, maks, true).map_err(gagal)
        }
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
