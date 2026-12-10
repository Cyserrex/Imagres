//! Pratinjau: kompres di memori tanpa menulis apa pun ke disk. Dipakai panel
//! perbandingan sebelum/sesudah di UI. Parameter dan fallback progresif sama
//! persis dengan `kompres_satu`, jadi ukuran yang ditampilkan = ukuran nyata.

use std::fs;
use std::path::Path;

use caesium::parameters::CSParameters;

use crate::kompres::{deteksi_format, galat, galat_io, parameter_libcaesium, tipe_libcaesium, Galat};
use crate::opsi::{ukuran_maks_byte, FormatKeluaran, ModeKompresi, Opsi};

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
    let konversi = match opsi.format {
        FormatKeluaran::SamaDenganMasukan => false,
        f => f != format_masukan,
    };
    let format = if konversi { opsi.format } else { format_masukan };

    let params = parameter_libcaesium(masukan, opsi)?;
    let mut peringatan = Vec::new();
    let byte = match jalankan(isi.clone(), opsi, params, konversi, ukuran_asli) {
        Ok(b) => b,
        Err(g) if params.jpeg.progressive && g.0.starts_with("Internal JPEG error") => {
            let mut p = params;
            p.jpeg.progressive = false;
            peringatan.push(crate::pesan::non_progresif());
            jalankan(isi, opsi, p, konversi, ukuran_asli)?
        }
        Err(g) => return Err(g),
    };

    let mut byte = byte;
    if opsi.pertahankan_metadata && opsi.hapus_gps {
        crate::gps::hapus_gps(&mut byte);
    }
    let akan_dilewati = opsi.lewati_jika_lebih_besar && byte.len() as u64 >= ukuran_asli;
    Ok(Pratinjau { byte, format, ukuran_asli, akan_dilewati, peringatan })
}

fn jalankan(
    isi: Vec<u8>,
    opsi: &Opsi,
    mut params: CSParameters,
    konversi: bool,
    ukuran_asli: u64,
) -> Result<Vec<u8>, Galat> {
    let gagal = |e: caesium::error::CaesiumError| galat(e.message);
    match (opsi.mode, konversi) {
        (ModeKompresi::Kualitas, false) => caesium::compress_in_memory(isi, &params).map_err(gagal),
        (ModeKompresi::Kualitas, true) => {
            caesium::convert_in_memory(isi, &params, tipe_libcaesium(opsi.format)).map_err(gagal)
        }
        (ModeKompresi::UkuranMaks { nilai, satuan }, _) => {
            let maks = ukuran_maks_byte(nilai, satuan, ukuran_asli) as usize;
            let sumber = if konversi {
                let mut p100 = params;
                p100.jpeg.quality = 100;
                p100.png.quality = 100;
                p100.webp.quality = 100;
                let b = caesium::convert_in_memory(isi, &p100, tipe_libcaesium(opsi.format)).map_err(gagal)?;
                params.width = 0;
                params.height = 0;
                b
            } else {
                isi
            };
            // Sama dengan caesium::compress_to_size: sudah di bawah batas dan
            // tanpa resize -> berkas apa adanya.
            if params.width == 0 && params.height == 0 && sumber.len() <= maks {
                return Ok(sumber);
            }
            caesium::compress_to_size_in_memory(sumber, &mut params, maks, true).map_err(gagal)
        }
    }
}
