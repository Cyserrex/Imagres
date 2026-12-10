//! Pratinjau: kompres di memori tanpa menulis apa pun ke disk. Dipakai panel
//! perbandingan sebelum/sesudah di UI. Parameter dan fallback progresif sama
//! persis dengan `kompres_satu`, jadi ukuran yang ditampilkan = ukuran nyata.

use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use crate::kompres::{deteksi_format, galat_io, parameter_libcaesium, Galat};
use crate::mesin;
use crate::opsi::{FormatKeluaran, Opsi};
use crate::visual::InfoVisual;

#[derive(Debug, Clone)]
pub struct Pratinjau {
    /// Isi berkas hasil (JPEG/PNG/WebP/TIFF), siap didekode.
    pub byte: Vec<u8>,
    pub format: FormatKeluaran,
    pub ukuran_asli: u64,
    /// True bila hasil tidak lebih kecil dan `lewati_jika_lebih_besar` aktif:
    /// `kompres_satu` akan memakai berkas asli.
    pub akan_dilewati: bool,
    pub peringatan: Vec<String>,
    /// Mode visually lossless: kualitas terpilih dan skornya.
    pub visual: Option<InfoVisual>,
}

impl Pratinjau {
    pub fn ukuran_hasil(&self) -> u64 {
        self.byte.len() as u64
    }
}

pub fn pratinjau(masukan: &Path, opsi: &Opsi) -> Result<Pratinjau, Galat> {
    let isi = fs::read(masukan).map_err(|e| galat_io("Cannot read file", masukan, e))?;
    let ukuran_asli = isi.len() as u64;
    let format_masukan = deteksi_format(masukan)?;
    let format = if opsi.format == FormatKeluaran::SamaDenganMasukan { format_masukan } else { opsi.format };
    let k = mesin::proses(isi, opsi, parameter_libcaesium(masukan, opsi)?, format_masukan, &AtomicBool::new(false))?;
    let akan_dilewati = opsi.lewati_jika_lebih_besar && k.byte.len() as u64 >= ukuran_asli;
    Ok(Pratinjau { byte: k.byte, format, ukuran_asli, akan_dilewati, peringatan: k.peringatan, visual: k.visual })
}
