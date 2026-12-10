//! Opsi kompresi. Padanan `CompressionOptions` di versi C++ (src/utils/Utils.h),
//! tapi memakai enum alih-alih angka indeks combobox.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Format keluaran. `SamaDenganMasukan` = tidak ada konversi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FormatKeluaran {
    #[default]
    SamaDenganMasukan,
    Jpeg,
    Png,
    WebP,
    Tiff,
}

impl FormatKeluaran {
    /// Ekstensi berkas (huruf kecil, tanpa titik). `None` untuk `SamaDenganMasukan`.
    pub fn ekstensi(self) -> Option<&'static str> {
        match self {
            FormatKeluaran::SamaDenganMasukan => None,
            FormatKeluaran::Jpeg => Some("jpg"),
            FormatKeluaran::Png => Some("png"),
            FormatKeluaran::WebP => Some("webp"),
            FormatKeluaran::Tiff => Some("tiff"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ChromaJpeg {
    #[default]
    Otomatis,
    Cs444,
    Cs422,
    Cs420,
    Cs411,
}

/// Encoder untuk JPEG lossy. Keduanya menghasilkan JPEG biasa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EncoderJpeg {
    #[default]
    Mozjpeg,
    Jpegli,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MetodeTiff {
    TanpaKompresi,
    Lzw,
    #[default]
    Deflate,
    Packbits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LevelDeflateTiff {
    Cepat,
    #[default]
    Seimbang,
    Terbaik,
}

/// Mode resize. Padanan `ResizeMode` C++ (tanpa `NO_RESIZE`: itu `Option::None`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Resize {
    /// Lebar x tinggi tepat (piksel).
    Dimensi { lebar: u32, tinggi: u32 },
    /// Persen dari ukuran asli, per sumbu.
    Persen { lebar: u32, tinggi: u32 },
    SisiPendek(u32),
    SisiPanjang(u32),
    LebarTetap(u32),
    TinggiTetap(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpsiResize {
    pub mode: Resize,
    /// Jangan perbesar gambar yang sudah lebih kecil dari target.
    pub jangan_perbesar: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SatuanUkuranMaks {
    Byte,
    Kb,
    Mb,
    /// Persen dari ukuran berkas asli.
    Persen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ModeKompresi {
    /// Kompres dengan kualitas tetap per format.
    #[default]
    Kualitas,
    /// Cari hasil terkecil yang masih terlihat sama, per gambar (lihat visual.rs).
    Visual,
    /// Cari kualitas terbaik di bawah batas ukuran.
    UkuranMaks { nilai: u64, satuan: SatuanUkuranMaks },
}

/// Ke mana berkas asli dibawa sesudah berhasil dikompres.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NasibAsli {
    /// Recycle Bin (bisa dipulihkan).
    KeSampah,
    /// Dihapus permanen.
    Hapus,
}

/// Tanggal berkas asli mana yang disalin ke hasil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PertahankanTanggal {
    pub dibuat: bool,
    pub diubah: bool,
    pub diakses: bool,
}

impl PertahankanTanggal {
    pub fn semua() -> Self {
        Self { dibuat: true, diubah: true, diakses: true }
    }

    pub fn ada(&self) -> bool {
        self.dibuat || self.diubah || self.diakses
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Opsi {
    // --- keluaran ---
    /// Folder keluaran. Diabaikan bila `folder_sama_dengan_masukan`.
    pub folder_keluaran: PathBuf,
    pub folder_sama_dengan_masukan: bool,
    /// Pertahankan struktur subfolder relatif terhadap `folder_dasar`.
    pub pertahankan_struktur: bool,
    /// Akar bersama berkas masukan (dipakai `pertahankan_struktur`).
    pub folder_dasar: PathBuf,
    /// Akhiran nama berkas, mis. `_kecil` -> `foto_kecil.jpg`.
    pub akhiran: String,
    pub format: FormatKeluaran,
    /// Jangan pakai hasil kalau tidak lebih kecil dari asli.
    pub lewati_jika_lebih_besar: bool,
    pub nasib_asli: Option<NasibAsli>,
    pub tanggal: PertahankanTanggal,

    // --- kompresi ---
    pub mode: ModeKompresi,
    pub lossless: bool,
    pub pertahankan_metadata: bool,
    /// Bila metadata dipertahankan: tetap buang lokasi GPS (EXIF dan XMP).
    pub hapus_gps: bool,
    pub jpeg_kualitas: u32,
    pub jpeg_chroma: ChromaJpeg,
    pub jpeg_progresif: bool,
    /// Diabaikan mode `Visual` (keduanya dicoba) dan `lossless` (selalu mozjpeg).
    pub jpeg_encoder: EncoderJpeg,
    pub png_kualitas: u32,
    /// 0..=6 (oxipng).
    pub png_level_optimasi: u8,
    /// Langkah akhir Zopfli: PNG sedikit lebih kecil tanpa mengubah piksel, jauh lebih lambat.
    pub png_zopfli: bool,
    pub webp_kualitas: u32,
    pub tiff_metode: MetodeTiff,
    pub tiff_level_deflate: LevelDeflateTiff,

    pub resize: Option<OpsiResize>,
}

impl Default for Opsi {
    /// Nilai bawaan mengikuti bawaan UI Caesium 2.8.5.
    fn default() -> Self {
        Self {
            folder_keluaran: PathBuf::new(),
            folder_sama_dengan_masukan: false,
            pertahankan_struktur: false,
            folder_dasar: PathBuf::new(),
            akhiran: String::new(),
            format: FormatKeluaran::SamaDenganMasukan,
            lewati_jika_lebih_besar: true,
            nasib_asli: None,
            tanggal: PertahankanTanggal::default(),
            mode: ModeKompresi::Kualitas,
            lossless: false,
            pertahankan_metadata: true,
            hapus_gps: false,
            jpeg_kualitas: 80,
            jpeg_chroma: ChromaJpeg::Otomatis,
            jpeg_progresif: true,
            jpeg_encoder: EncoderJpeg::Mozjpeg,
            png_kualitas: 80,
            png_level_optimasi: 3,
            png_zopfli: false,
            webp_kualitas: 60,
            tiff_metode: MetodeTiff::Lzw,
            tiff_level_deflate: LevelDeflateTiff::Seimbang,
            resize: None,
        }
    }
}

/// Batas ukuran dalam byte. Padanan `CImage::getMaxOutputSizeInBytes`.
pub fn ukuran_maks_byte(nilai: u64, satuan: SatuanUkuranMaks, ukuran_asli: u64) -> u64 {
    match satuan {
        SatuanUkuranMaks::Persen => ukuran_asli.saturating_mul(nilai) / 100,
        SatuanUkuranMaks::Byte => nilai,
        SatuanUkuranMaks::Kb => nilai.saturating_mul(1 << 10),
        SatuanUkuranMaks::Mb => nilai.saturating_mul(1 << 20),
    }
}

#[cfg(test)]
mod uji {
    use super::*;

    #[test]
    fn opsi_bolak_balik_json_dan_kolom_hilang_pakai_bawaan() {
        let opsi = Opsi {
            format: FormatKeluaran::WebP,
            mode: ModeKompresi::UkuranMaks { nilai: 500, satuan: SatuanUkuranMaks::Kb },
            resize: Some(OpsiResize { mode: Resize::SisiPanjang(1920), jangan_perbesar: true }),
            nasib_asli: Some(NasibAsli::KeSampah),
            ..Opsi::default()
        };
        let json = serde_json::to_string(&opsi).unwrap();
        let balik: Opsi = serde_json::from_str(&json).unwrap();
        assert_eq!(format!("{opsi:?}"), format!("{balik:?}"));

        // Pengaturan lama yang belum punya kolom baru tetap terbaca.
        let sebagian: Opsi = serde_json::from_str(r#"{"jpeg_kualitas": 55}"#).unwrap();
        assert_eq!(sebagian.jpeg_kualitas, 55);
        assert_eq!(sebagian.png_kualitas, Opsi::default().png_kualitas);
    }
}
