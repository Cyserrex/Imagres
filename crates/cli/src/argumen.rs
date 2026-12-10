//! Definisi argumen (clap) dan pemetaannya ke `Opsi` / `OpsiImpor` inti.
//! Teks bantuan dalam bahasa Inggris karena tampil ke pengguna.

use std::path::PathBuf;

use clap::{ArgGroup, Parser, ValueEnum};
use imagres_inti::{
    ChromaJpeg, EncoderJpeg, FilterImpor, FilterUkuran, FormatKeluaran, KondisiUkuran, LevelDeflateTiff, MetodeTiff,
    ModeKompresi, NasibAsli, OpsiImpor, OpsiResize, PertahankanTanggal, Resize, SatuanUkuranMaks,
};

const CONTOH: &str = "\
Examples:
  imagres-cli -o out photo.jpg
  imagres-cli -r -o D:\\small --keep-structure D:\\Photos
  imagres-cli --same-folder --suffix _web --format webp --long-edge 1920 D:\\Screenshots
  imagres-cli -o out --max-size 500KB --dry-run pictures

Exit codes: 0 = every file compressed or skipped, 1 = a file failed, the run was
cancelled or no image was found, 2 = invalid usage.";

#[derive(Debug, Parser)]
#[command(
    name = "imagres-cli",
    version,
    about = "Compress JPEG, PNG, WebP and TIFF images (Imagres command-line tool)",
    after_help = CONTOH,
    group(ArgGroup::new("tujuan").args(["output", "same_folder"]).multiple(false)),
    group(ArgGroup::new("resize").args(["width", "percent", "long_edge", "short_edge", "fixed_width", "fixed_height"]).multiple(false)),
)]
pub struct Cli {
    /// Image files and/or folders to compress
    #[arg(required = true, value_name = "INPUT")]
    pub input: Vec<PathBuf>,

    // --- destination ---
    /// Write results to this folder
    #[arg(short, long, value_name = "DIR", help_heading = "Destination")]
    pub output: Option<PathBuf>,

    /// Write results next to each input file (without --suffix this replaces the originals and needs --overwrite)
    #[arg(long, help_heading = "Destination")]
    pub same_folder: bool,

    /// Allow results to replace the input files
    #[arg(long, help_heading = "Destination")]
    pub overwrite: bool,

    /// Append this text to output file names, e.g. _small -> photo_small.jpg
    #[arg(long, value_name = "S", help_heading = "Destination")]
    pub suffix: Option<String>,

    /// Recreate the input subfolder structure inside --output
    #[arg(long, requires = "output", help_heading = "Destination")]
    pub keep_structure: bool,

    /// Output format
    #[arg(long, value_enum, default_value = "same", value_name = "FORMAT", help_heading = "Destination")]
    pub format: ArgFormat,

    // --- quality ---
    /// Quality for JPEG, PNG and WebP [default: JPEG 80, PNG 80, WebP 60]
    #[arg(short, long, value_name = "0-100", value_parser = clap::value_parser!(u32).range(0..=100), help_heading = "Quality")]
    pub quality: Option<u32>,

    /// JPEG quality (overrides --quality)
    #[arg(long, value_name = "0-100", value_parser = clap::value_parser!(u32).range(0..=100), help_heading = "Quality")]
    pub jpeg_quality: Option<u32>,

    /// PNG quality (overrides --quality)
    #[arg(long, value_name = "0-100", value_parser = clap::value_parser!(u32).range(0..=100), help_heading = "Quality")]
    pub png_quality: Option<u32>,

    /// WebP quality (overrides --quality)
    #[arg(long, value_name = "0-100", value_parser = clap::value_parser!(u32).range(0..=100), help_heading = "Quality")]
    pub webp_quality: Option<u32>,

    /// PNG optimization level [default: 3]
    #[arg(long, value_name = "0-6", value_parser = clap::value_parser!(u8).range(0..=6), help_heading = "Quality")]
    pub png_opt_level: Option<u8>,

    /// Lossless compression
    #[arg(long, help_heading = "Quality")]
    pub lossless: bool,

    /// For each image, find the smallest result that still looks identical to the original
    /// (SSIMULACRA2 score of at least 90). Slower; ignores the quality options
    #[arg(long, help_heading = "Quality", conflicts_with_all = ["lossless", "max_size", "quality", "jpeg_quality", "png_quality", "webp_quality"])]
    pub visually_lossless: bool,

    /// JPEG encoder (--visually-lossless tries both, --lossless always uses mozjpeg)
    #[arg(long, value_enum, default_value = "mozjpeg", value_name = "ENCODER", help_heading = "Quality")]
    pub jpeg_encoder: ArgEncoder,

    /// Recompress PNG with Zopfli: a few percent smaller, same pixels, much slower
    #[arg(long, help_heading = "Quality")]
    pub zopfli: bool,

    /// Remove metadata (EXIF and others); kept by default
    #[arg(long, help_heading = "Quality")]
    pub strip_metadata: bool,

    /// Keep metadata but remove the GPS location (EXIF and XMP)
    #[arg(long, help_heading = "Quality", conflicts_with = "strip_metadata")]
    pub strip_gps: bool,

    /// JPEG chroma subsampling
    #[arg(long, value_enum, default_value = "auto", value_name = "MODE", help_heading = "Quality")]
    pub chroma: ArgChroma,

    /// Save JPEG as baseline instead of progressive
    #[arg(long, help_heading = "Quality")]
    pub no_progressive: bool,

    /// TIFF compression method
    #[arg(long, value_enum, default_value = "lzw", value_name = "METHOD", help_heading = "Quality")]
    pub tiff_method: ArgTiff,

    /// TIFF deflate level (with --tiff-method deflate)
    #[arg(long, value_enum, default_value = "balanced", value_name = "LEVEL", help_heading = "Quality")]
    pub tiff_deflate: ArgDeflate,

    /// Find the best quality under this size: 500KB, 2MB, 123456 (bytes) or 30% of the original
    #[arg(long, value_name = "SIZE", value_parser = parse_ukuran_maks, help_heading = "Quality")]
    pub max_size: Option<ModeKompresi>,

    // --- resize ---
    /// Resize to exactly this width (use with --height)
    #[arg(long, value_name = "PX", requires = "height", value_parser = clap::value_parser!(u32).range(1..), help_heading = "Resize")]
    pub width: Option<u32>,

    /// Resize to exactly this height (use with --width)
    #[arg(long, value_name = "PX", requires = "width", value_parser = clap::value_parser!(u32).range(1..), help_heading = "Resize")]
    pub height: Option<u32>,

    /// Resize to this percentage of the original size
    #[arg(long, value_name = "P", value_parser = clap::value_parser!(u32).range(1..), help_heading = "Resize")]
    pub percent: Option<u32>,

    /// Resize so the longer side is this many pixels
    #[arg(long, value_name = "PX", value_parser = clap::value_parser!(u32).range(1..), help_heading = "Resize")]
    pub long_edge: Option<u32>,

    /// Resize so the shorter side is this many pixels
    #[arg(long, value_name = "PX", value_parser = clap::value_parser!(u32).range(1..), help_heading = "Resize")]
    pub short_edge: Option<u32>,

    /// Resize to this width, keeping the aspect ratio
    #[arg(long, value_name = "PX", value_parser = clap::value_parser!(u32).range(1..), help_heading = "Resize")]
    pub fixed_width: Option<u32>,

    /// Resize to this height, keeping the aspect ratio
    #[arg(long, value_name = "PX", value_parser = clap::value_parser!(u32).range(1..), help_heading = "Resize")]
    pub fixed_height: Option<u32>,

    /// Never enlarge images that are already smaller than the target
    #[arg(long, requires = "resize", help_heading = "Resize")]
    pub no_enlarge: bool,

    // --- output behavior ---
    /// Keep the result even when it is not smaller than the original
    #[arg(long, help_heading = "Output")]
    pub no_skip_bigger: bool,

    /// After a successful compression, move the original to the Recycle Bin or delete it
    #[arg(long, value_enum, value_name = "ACTION", help_heading = "Output")]
    pub move_original: Option<ArgNasib>,

    /// Copy file dates from the original: created, modified, accessed (comma separated) or all
    #[arg(
        long,
        value_name = "DATES",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "all",
        value_parser = parse_tanggal,
        help_heading = "Output"
    )]
    pub keep_dates: Option<PertahankanTanggal>,

    // --- import ---
    /// Include subfolders of input folders
    #[arg(short, long, help_heading = "Import")]
    pub recursive: bool,

    /// Only take files whose name matches this regular expression
    #[arg(long, value_name = "RE", help_heading = "Import")]
    pub include_regex: Option<String>,

    /// Skip files larger than SIZE (e.g. 20MB)
    #[arg(long, value_name = "SIZE", value_parser = parse_byte, conflicts_with = "skip_smaller_than", help_heading = "Import")]
    pub skip_larger_than: Option<u64>,

    /// Skip files smaller than SIZE (e.g. 50KB)
    #[arg(long, value_name = "SIZE", value_parser = parse_byte, help_heading = "Import")]
    pub skip_smaller_than: Option<u64>,

    // --- run ---
    /// Number of worker threads [default: number of CPUs]
    #[arg(short = 'j', long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=256), help_heading = "Run")]
    pub threads: Option<u32>,

    /// Compress in memory only and print the projected sizes; nothing is written
    #[arg(long, help_heading = "Run")]
    pub dry_run: bool,

    /// Print one JSON object per file and a final summary object
    #[arg(long, help_heading = "Run")]
    pub json: bool,

    /// Only print failures
    #[arg(long, conflicts_with = "json", help_heading = "Run")]
    pub quiet: bool,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ArgFormat {
    Same,
    #[value(alias = "jpeg")]
    Jpg,
    Png,
    Webp,
    #[value(alias = "tif")]
    Tiff,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ArgEncoder {
    Mozjpeg,
    Jpegli,
}

impl From<ArgEncoder> for EncoderJpeg {
    fn from(a: ArgEncoder) -> Self {
        match a {
            ArgEncoder::Mozjpeg => EncoderJpeg::Mozjpeg,
            ArgEncoder::Jpegli => EncoderJpeg::Jpegli,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ArgChroma {
    Auto,
    #[value(name = "444")]
    C444,
    #[value(name = "422")]
    C422,
    #[value(name = "420")]
    C420,
    #[value(name = "411")]
    C411,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ArgTiff {
    None,
    Lzw,
    Deflate,
    Packbits,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ArgDeflate {
    Fast,
    Balanced,
    Best,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ArgNasib {
    /// Move to the Recycle Bin (recoverable)
    Trash,
    /// Delete permanently
    Delete,
}

impl From<ArgFormat> for FormatKeluaran {
    fn from(f: ArgFormat) -> Self {
        match f {
            ArgFormat::Same => FormatKeluaran::SamaDenganMasukan,
            ArgFormat::Jpg => FormatKeluaran::Jpeg,
            ArgFormat::Png => FormatKeluaran::Png,
            ArgFormat::Webp => FormatKeluaran::WebP,
            ArgFormat::Tiff => FormatKeluaran::Tiff,
        }
    }
}

impl From<ArgChroma> for ChromaJpeg {
    fn from(c: ArgChroma) -> Self {
        match c {
            ArgChroma::Auto => ChromaJpeg::Otomatis,
            ArgChroma::C444 => ChromaJpeg::Cs444,
            ArgChroma::C422 => ChromaJpeg::Cs422,
            ArgChroma::C420 => ChromaJpeg::Cs420,
            ArgChroma::C411 => ChromaJpeg::Cs411,
        }
    }
}

impl From<ArgTiff> for MetodeTiff {
    fn from(t: ArgTiff) -> Self {
        match t {
            ArgTiff::None => MetodeTiff::TanpaKompresi,
            ArgTiff::Lzw => MetodeTiff::Lzw,
            ArgTiff::Deflate => MetodeTiff::Deflate,
            ArgTiff::Packbits => MetodeTiff::Packbits,
        }
    }
}

impl From<ArgDeflate> for LevelDeflateTiff {
    fn from(d: ArgDeflate) -> Self {
        match d {
            ArgDeflate::Fast => LevelDeflateTiff::Cepat,
            ArgDeflate::Balanced => LevelDeflateTiff::Seimbang,
            ArgDeflate::Best => LevelDeflateTiff::Terbaik,
        }
    }
}

impl From<ArgNasib> for NasibAsli {
    fn from(n: ArgNasib) -> Self {
        match n {
            ArgNasib::Trash => NasibAsli::KeSampah,
            ArgNasib::Delete => NasibAsli::Hapus,
        }
    }
}

impl Cli {
    pub fn resize(&self) -> Option<OpsiResize> {
        let mode = if let (Some(lebar), Some(tinggi)) = (self.width, self.height) {
            Resize::Dimensi { lebar, tinggi }
        } else if let Some(p) = self.percent {
            Resize::Persen { lebar: p, tinggi: p }
        } else if let Some(n) = self.long_edge {
            Resize::SisiPanjang(n)
        } else if let Some(n) = self.short_edge {
            Resize::SisiPendek(n)
        } else if let Some(n) = self.fixed_width {
            Resize::LebarTetap(n)
        } else if let Some(n) = self.fixed_height {
            Resize::TinggiTetap(n)
        } else {
            return None;
        };
        Some(OpsiResize { mode, jangan_perbesar: self.no_enlarge })
    }

    pub fn opsi_impor(&self) -> OpsiImpor {
        let ukuran = match (self.skip_larger_than, self.skip_smaller_than) {
            (Some(b), _) => Some(FilterUkuran { kondisi: KondisiUkuran::LebihBesarDari, batas_byte: b }),
            (_, Some(b)) => Some(FilterUkuran { kondisi: KondisiUkuran::LebihKecilDari, batas_byte: b }),
            _ => None,
        };
        OpsiImpor {
            subfolder: self.recursive,
            filter: FilterImpor { ukuran, regex_nama: self.include_regex.clone() },
            // Di baris perintah filter juga berlaku untuk berkas yang disebut langsung
            // (mis. hasil wildcard), tidak seperti seret-lepas di GUI.
            filter_berkas_langsung: true,
        }
    }
}

/// Pisahkan angka dan satuan, mis. "1.5mb" -> (1.5, "MB").
fn pisah_angka(teks: &str) -> Result<(f64, String), String> {
    let t = teks.trim();
    let batas = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
    let (angka, satuan) = t.split_at(batas);
    let nilai: f64 = angka.parse().map_err(|_| format!("'{teks}' is not a size (examples: 500KB, 2MB, 123456)"))?;
    if !nilai.is_finite() || nilai < 0.0 {
        return Err(format!("'{teks}' is not a valid size"));
    }
    Ok((nilai, satuan.trim().to_ascii_uppercase()))
}

/// Ukuran dalam byte: `123456`, `123456B`, `500KB`, `2MB`, `1.5GB` (basis 1024).
pub fn parse_byte(teks: &str) -> Result<u64, String> {
    let (nilai, satuan) = pisah_angka(teks)?;
    let kali: f64 = match satuan.as_str() {
        "" | "B" => 1.0,
        "K" | "KB" | "KIB" => 1024.0,
        "M" | "MB" | "MIB" => 1024.0 * 1024.0,
        "G" | "GB" | "GIB" => 1024.0 * 1024.0 * 1024.0,
        _ => return Err(format!("unknown size unit in '{teks}' (use B, KB, MB or GB)")),
    };
    Ok((nilai * kali).round() as u64)
}

/// `--max-size`: seperti `parse_byte`, ditambah persen dari ukuran asli.
pub fn parse_ukuran_maks(teks: &str) -> Result<ModeKompresi, String> {
    let (nilai, satuan) = pisah_angka(teks)?;
    let mode = match satuan.as_str() {
        "%" => {
            if nilai.fract() != 0.0 || !(1.0..=100.0).contains(&nilai) {
                return Err(format!("'{teks}': percentage must be a whole number from 1 to 100"));
            }
            ModeKompresi::UkuranMaks { nilai: nilai as u64, satuan: SatuanUkuranMaks::Persen }
        }
        "KB" | "K" | "KIB" if nilai.fract() == 0.0 => {
            ModeKompresi::UkuranMaks { nilai: nilai as u64, satuan: SatuanUkuranMaks::Kb }
        }
        "MB" | "M" | "MIB" if nilai.fract() == 0.0 => {
            ModeKompresi::UkuranMaks { nilai: nilai as u64, satuan: SatuanUkuranMaks::Mb }
        }
        _ => ModeKompresi::UkuranMaks { nilai: parse_byte(teks)?, satuan: SatuanUkuranMaks::Byte },
    };
    if let ModeKompresi::UkuranMaks { nilai: 0, .. } = mode {
        return Err("maximum size must be greater than zero".to_owned());
    }
    Ok(mode)
}

/// `--keep-dates=created,modified` atau `all`.
pub fn parse_tanggal(teks: &str) -> Result<PertahankanTanggal, String> {
    let mut t = PertahankanTanggal::default();
    for bagian in teks.split(',').map(|s| s.trim().to_ascii_lowercase()) {
        match bagian.as_str() {
            "all" => t = PertahankanTanggal::semua(),
            "created" => t.dibuat = true,
            "modified" => t.diubah = true,
            "accessed" => t.diakses = true,
            "" => {}
            lain => return Err(format!("unknown date '{lain}' (use created, modified, accessed or all)")),
        }
    }
    if !t.ada() {
        return Err("no date given (use created, modified, accessed or all)".to_owned());
    }
    Ok(t)
}

#[cfg(test)]
mod uji {
    use super::*;

    #[test]
    fn ukuran_maks_dari_teks() {
        let um = |n, s| ModeKompresi::UkuranMaks { nilai: n, satuan: s };
        assert_eq!(parse_ukuran_maks("500KB").unwrap(), um(500, SatuanUkuranMaks::Kb));
        assert_eq!(parse_ukuran_maks("2mb").unwrap(), um(2, SatuanUkuranMaks::Mb));
        assert_eq!(parse_ukuran_maks("123456").unwrap(), um(123456, SatuanUkuranMaks::Byte));
        assert_eq!(parse_ukuran_maks("100b").unwrap(), um(100, SatuanUkuranMaks::Byte));
        assert_eq!(parse_ukuran_maks("30%").unwrap(), um(30, SatuanUkuranMaks::Persen));
        assert_eq!(parse_ukuran_maks("1.5MB").unwrap(), um(1_572_864, SatuanUkuranMaks::Byte));
        assert!(parse_ukuran_maks("0").is_err());
        assert!(parse_ukuran_maks("150%").is_err());
        assert!(parse_ukuran_maks("abc").is_err());
        assert!(parse_ukuran_maks("5TB").is_err());
    }

    #[test]
    fn tanggal_dari_teks() {
        assert_eq!(parse_tanggal("all").unwrap(), PertahankanTanggal::semua());
        let t = parse_tanggal("created, Modified").unwrap();
        assert!(t.dibuat && t.diubah && !t.diakses);
        assert!(parse_tanggal("kemarin").is_err());
    }
}
