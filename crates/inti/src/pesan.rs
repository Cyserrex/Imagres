//! Awalan teks peringatan dari inti. UI mencocokkan awalan ini untuk menerjemahkan
//! peringatan, jadi teksnya hanya boleh diubah di sini (bukan disalin ke UI).

pub const NON_PROGRESIF: &str = "Saved as baseline (non-progressive) JPEG";
pub const GAGAL_KE_SAMPAH: &str = "Could not move the original file to the Recycle Bin";
pub const GAGAL_HAPUS_ASLI: &str = "Could not delete the original file";
pub const GAGAL_TANGGAL: &str = "Could not keep file dates";

/// Peringatan lengkap untuk fallback JPEG non-progresif.
pub fn non_progresif() -> String {
    format!("{NON_PROGRESIF}: progressive encoding failed for this image")
}

pub const ANIMASI_HILANG: &str = "Only the first frame was kept: the animation cannot be preserved with these options";

/// Galat bentrok jalur tujuan (lihat `tujuan::Bentrok`).
pub const BENTROK_TUJUAN: &str = "Another file in this batch would be written to the same output file";
pub const BENTROK_MASUKAN: &str = "The result would overwrite another file in this batch";

/// Berkas asli dipakai apa adanya, tetapi metadatanya tidak bisa dibuang.
pub const GAGAL_BUANG_METADATA: &str = "Could not remove metadata from the original file; only the GPS location was removed";
