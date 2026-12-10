//! imagres-cli: alat baris perintah di atas `imagres_inti`. Tidak pernah
//! bertanya interaktif; semua keputusan berbahaya (menimpa berkas asli)
//! harus dinyatakan lewat flag.

mod argumen;
mod keluaran;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use clap::error::ErrorKind;
use clap::{CommandFactory, Parser};
use imagres_inti::{
    akar_bersama, cek_regex, folder_keluaran, kompres_banyak, pindai, pratinjau, HasilBatch, ModeKompresi, Opsi,
    Status,
};
use rayon::prelude::*;

use argumen::Cli;
use keluaran::{baris_teks, ringkasan_teks, LaporanBerkas, Ringkasan, StatusBerkas};

/// Diset oleh Ctrl+C; berkas yang sedang diproses tetap diselesaikan.
static BATAL: AtomicBool = AtomicBool::new(false);

/// Galat pemakaian: pesan gaya clap, keluar dengan kode 2.
fn salah_pakai(jenis: ErrorKind, pesan: impl std::fmt::Display) -> ! {
    Cli::command().error(jenis, pesan).exit()
}

fn absolut(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

/// Jalur tampilan: relatif terhadap folder kerja bila berada di bawahnya.
fn nama_tampil(p: &Path, cwd: &Path) -> String {
    p.strip_prefix(cwd).unwrap_or(p).display().to_string()
}

fn bangun_opsi(cli: &Cli) -> Opsi {
    let bawaan = Opsi::default();
    let q = cli.quality;
    Opsi {
        folder_keluaran: cli.output.as_deref().map(absolut).unwrap_or_default(),
        folder_sama_dengan_masukan: cli.same_folder,
        pertahankan_struktur: cli.keep_structure,
        folder_dasar: PathBuf::new(),
        akhiran: cli.suffix.clone().unwrap_or_default(),
        format: cli.format.into(),
        lewati_jika_lebih_besar: !cli.no_skip_bigger,
        nasib_asli: cli.move_original.map(Into::into),
        tanggal: cli.keep_dates.unwrap_or_default(),
        mode: match cli.max_size {
            _ if cli.visually_lossless => ModeKompresi::Visual,
            Some(m) => m,
            None => ModeKompresi::Kualitas,
        },
        lossless: cli.lossless,
        pertahankan_metadata: !cli.strip_metadata,
        hapus_gps: cli.strip_gps,
        jpeg_kualitas: cli.jpeg_quality.or(q).unwrap_or(bawaan.jpeg_kualitas),
        jpeg_chroma: cli.chroma.into(),
        jpeg_progresif: !cli.no_progressive,
        jpeg_encoder: cli.jpeg_encoder.into(),
        png_kualitas: cli.png_quality.or(q).unwrap_or(bawaan.png_kualitas),
        png_level_optimasi: cli.png_opt_level.unwrap_or(bawaan.png_level_optimasi),
        png_zopfli: cli.zopfli,
        webp_kualitas: cli.webp_quality.or(q).unwrap_or(bawaan.webp_kualitas),
        tiff_metode: cli.tiff_method.into(),
        tiff_level_deflate: cli.tiff_deflate.into(),
        resize: cli.resize(),
    }
}

/// Jalur hasil yang akan ditulis `kompres_satu` (aturan nama sama dengan inti).
fn jalur_tujuan(masukan: &Path, opsi: &Opsi) -> PathBuf {
    let stem = masukan.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ekstensi = opsi
        .format
        .ekstensi()
        .map(str::to_owned)
        .unwrap_or_else(|| masukan.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default());
    let nama = if ekstensi.is_empty() {
        format!("{stem}{}", opsi.akhiran)
    } else {
        format!("{stem}{}.{ekstensi}", opsi.akhiran)
    };
    folder_keluaran(masukan, opsi).join(nama)
}

fn sama(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

fn laporan_dari_batch(masukan: &Path, h: &HasilBatch) -> LaporanBerkas {
    match h {
        HasilBatch::Selesai(h) => {
            let status = match h.status {
                Status::Terkompres => StatusBerkas::Compressed,
                Status::Dilewati => StatusBerkas::Skipped,
            };
            let mut l = LaporanBerkas::baru(masukan, status, false).dengan_ukuran(h.ukuran_asli, h.ukuran_hasil);
            l.output = Some(h.jalur_hasil.clone());
            l.warnings = h.peringatan.clone();
            l.atur_visual(h.visual);
            l
        }
        HasilBatch::Gagal(g) => {
            let mut l = LaporanBerkas::baru(masukan, StatusBerkas::Failed, false);
            l.error = Some(g.to_string());
            l
        }
        HasilBatch::Dibatalkan => LaporanBerkas::baru(masukan, StatusBerkas::Cancelled, false),
    }
}

fn laporan_pratinjau(masukan: &Path, opsi: &Opsi) -> LaporanBerkas {
    if BATAL.load(Ordering::Relaxed) {
        return LaporanBerkas::baru(masukan, StatusBerkas::Cancelled, true);
    }
    match pratinjau(masukan, opsi) {
        Ok(p) => {
            let (status, hasil) = if p.akan_dilewati {
                (StatusBerkas::Skipped, p.ukuran_asli)
            } else {
                (StatusBerkas::Compressed, p.ukuran_hasil())
            };
            let mut l = LaporanBerkas::baru(masukan, status, true).dengan_ukuran(p.ukuran_asli, hasil);
            l.output = Some(jalur_tujuan(masukan, opsi));
            l.warnings = p.peringatan;
            l.atur_visual(p.visual);
            l
        }
        Err(g) => {
            let mut l = LaporanBerkas::baru(masukan, StatusBerkas::Failed, true);
            l.error = Some(g.to_string());
            l
        }
    }
}

struct Pencetak {
    json: bool,
    diam: bool,
    cwd: PathBuf,
}

impl Pencetak {
    fn berkas(&self, l: &LaporanBerkas) {
        if self.json {
            let baris = serde_json::to_string(l).expect("laporan selalu bisa diserialisasi");
            let _ = writeln!(std::io::stdout().lock(), "{baris}");
            return;
        }
        let teks = baris_teks(l, &nama_tampil(&l.input, &self.cwd));
        if !self.diam {
            let _ = writeln!(std::io::stdout().lock(), "{teks}");
        } else if l.status == StatusBerkas::Failed {
            let _ = writeln!(std::io::stderr().lock(), "{teks}");
        }
    }

    fn ringkasan(&self, r: &Ringkasan) {
        if self.json {
            println!("{}", serde_json::to_string(r).expect("ringkasan selalu bisa diserialisasi"));
        } else if !self.diam {
            println!("{}", ringkasan_teks(r));
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    // --- validasi yang tidak bisa dinyatakan lewat atribut clap ---
    if cli.output.is_none() && !cli.same_folder {
        salah_pakai(
            ErrorKind::MissingRequiredArgument,
            "a destination is required: use --output <DIR> or --same-folder",
        );
    }
    if cli.same_folder && cli.suffix.as_deref().unwrap_or("").is_empty() && !cli.overwrite {
        salah_pakai(
            ErrorKind::ArgumentConflict,
            "--same-folder without --suffix replaces the original files; add --overwrite to confirm, or set --suffix",
        );
    }
    if let Some(re) = &cli.include_regex {
        if let Err(e) = cek_regex(re) {
            salah_pakai(ErrorKind::ValueValidation, format_args!("invalid --include-regex: {e}"));
        }
    }
    for m in &cli.input {
        if !m.exists() {
            salah_pakai(ErrorKind::ValueValidation, format_args!("input not found: {}", m.display()));
        }
    }
    if let Some(o) = &cli.output {
        if o.is_file() {
            salah_pakai(ErrorKind::ValueValidation, format_args!("--output is a file, not a folder: {}", o.display()));
        }
    }

    if let Some(n) = cli.threads {
        if let Err(e) = rayon::ThreadPoolBuilder::new().num_threads(n as usize).build_global() {
            eprintln!("warning: could not set the thread count: {e}");
        }
    }

    let cwd = std::env::current_dir().unwrap_or_default();
    let masukan: Vec<PathBuf> = cli.input.iter().map(|p| absolut(p)).collect();
    let mut opsi = bangun_opsi(&cli);
    if cli.keep_structure {
        let folder: Vec<PathBuf> = masukan
            .iter()
            .map(|p| if p.is_dir() { p.clone() } else { p.parent().map(Path::to_path_buf).unwrap_or_default() })
            .collect();
        opsi.folder_dasar = akar_bersama(&folder);
    }

    let berkas = match pindai(&masukan, &cli.opsi_impor()) {
        Ok(b) => b,
        Err(e) => salah_pakai(ErrorKind::ValueValidation, e),
    };

    // Menimpa berkas asli hanya dengan izin eksplisit, apa pun cara tujuannya
    // terbentuk (--same-folder, atau --output yang menunjuk folder masukan).
    if !cli.overwrite {
        let tertimpa: Vec<&PathBuf> = berkas.iter().filter(|b| sama(&jalur_tujuan(b, &opsi), b)).collect();
        if let Some(contoh) = tertimpa.first() {
            salah_pakai(
                ErrorKind::ArgumentConflict,
                format_args!(
                    "{} input file(s) would be replaced by their result (e.g. {}); add --overwrite to confirm, or use --suffix or another --output",
                    tertimpa.len(),
                    nama_tampil(contoh, &cwd)
                ),
            );
        }
    }

    let pencetak = Pencetak { json: cli.json, diam: cli.quiet, cwd };
    if berkas.is_empty() {
        if cli.json {
            pencetak.ringkasan(&Ringkasan::dari(&[], Default::default(), cli.dry_run));
        }
        eprintln!("error: no supported images found (JPEG, PNG, WebP, TIFF); use -r to include subfolders");
        return ExitCode::from(1);
    }

    let _ = ctrlc::set_handler(|| {
        if BATAL.swap(true, Ordering::SeqCst) {
            // Ctrl+C kedua: berhenti sekarang juga.
            std::process::exit(130);
        }
        eprintln!("Cancelling: finishing files in progress (press Ctrl+C again to stop now)...");
    });

    let mulai = Instant::now();
    let laporan: Vec<LaporanBerkas> = if cli.dry_run {
        berkas
            .par_iter()
            .map(|b| {
                let l = laporan_pratinjau(b, &opsi);
                pencetak.berkas(&l);
                l
            })
            .collect()
    } else {
        kompres_banyak(&berkas, &opsi, &BATAL, |i, h| pencetak.berkas(&laporan_dari_batch(&berkas[i], h)))
            .iter()
            .zip(&berkas)
            .map(|(h, b)| laporan_dari_batch(b, h))
            .collect()
    };

    let ringkasan = Ringkasan::dari(&laporan, mulai.elapsed(), cli.dry_run);
    pencetak.ringkasan(&ringkasan);
    if ringkasan.sukses() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
