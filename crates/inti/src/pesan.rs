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
