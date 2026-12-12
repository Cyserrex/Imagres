//! Uji ujung-ke-ujung: menjalankan biner `imagres-cli` sungguhan pada berkas
//! di folder sementara. Tidak ada uji yang memakai Recycle Bin (`trash`).

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use image::codecs::jpeg::JpegEncoder;
use image::{ImageFormat, ImageReader, RgbImage};
use predicates::prelude::*;

/// Gambar mirip foto: gradasi gelombang halus + derau ringan, deterministik.
/// (Pola XOR/modulo sintetis memicu galat mozjpeg, jadi tidak dipakai.)
fn gambar(lebar: u32, tinggi: u32) -> RgbImage {
    let mut acak: u32 = 12345;
    RgbImage::from_fn(lebar, tinggi, |x, y| {
        acak = acak.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let n = ((acak >> 16) % 24) as f32 - 12.0;
        let (fx, fy) = (x as f32 / lebar as f32, y as f32 / tinggi as f32);
        let v = |a: f32| a.clamp(0.0, 255.0) as u8;
        image::Rgb([
            v(128.0 + 90.0 * (fx * 7.0).sin() * (fy * 3.0).cos() + n),
            v(110.0 + 80.0 * (fy * 5.0 + fx * 2.0).sin() + n),
            v(140.0 + 70.0 * ((fx - fy) * 9.0).cos() + n),
        ])
    })
}

fn tulis_jpeg(jalur: &Path, lebar: u32, tinggi: u32) {
    fs::create_dir_all(jalur.parent().unwrap()).unwrap();
    let f = File::create(jalur).unwrap();
    JpegEncoder::new_with_quality(f, 97).encode_image(&gambar(lebar, tinggi)).unwrap();
}

fn tulis_png(jalur: &Path, lebar: u32, tinggi: u32) {
    fs::create_dir_all(jalur.parent().unwrap()).unwrap();
    gambar(lebar, tinggi).save_with_format(jalur, ImageFormat::Png).unwrap();
}

fn cli() -> Command {
    Command::cargo_bin("imagres-cli").unwrap()
}

/// Semua berkas (relatif, `/` sebagai pemisah) di bawah `akar`, terurut.
fn isi(akar: &Path) -> Vec<String> {
    fn jelajah(akar: &Path, d: &Path, v: &mut Vec<String>) {
        let Ok(rd) = fs::read_dir(d) else { return };
        for e in rd.map(Result::unwrap) {
            let p = e.path();
            if p.is_dir() {
                jelajah(akar, &p, v);
            } else {
                v.push(p.strip_prefix(akar).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut v = Vec::new();
    jelajah(akar, akar, &mut v);
    v.sort();
    v
}

struct Sandbox {
    _dir: tempfile::TempDir,
    masuk: PathBuf,
    keluar: PathBuf,
}

fn sandbox() -> Sandbox {
    let dir = tempfile::tempdir().unwrap();
    let masuk = dir.path().join("masuk");
    let keluar = dir.path().join("keluar");
    fs::create_dir_all(&masuk).unwrap();
    Sandbox { masuk, keluar, _dir: dir }
}

#[test]
fn tujuan_wajib() {
    let s = sandbox();
    tulis_jpeg(&s.masuk.join("a.jpg"), 300, 200);
    cli()
        .arg(&s.masuk)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--output").and(predicate::str::contains("--same-folder")));
}

#[test]
fn folder_sama_tanpa_akhiran_butuh_overwrite() {
    let s = sandbox();
    let asli = s.masuk.join("a.jpg");
    tulis_jpeg(&asli, 300, 200);
    let byte = fs::read(&asli).unwrap();
    cli().arg("--same-folder").arg(&s.masuk).assert().code(2).stderr(predicate::str::contains("--overwrite"));
    assert_eq!(fs::read(&asli).unwrap(), byte, "berkas asli tidak boleh tersentuh");

    // --output yang menunjuk folder masukan juga dianggap menimpa.
    cli().arg("-o").arg(&s.masuk).arg(&s.masuk).assert().code(2).stderr(predicate::str::contains("--overwrite"));
    assert_eq!(isi(&s.masuk), vec!["a.jpg"]);
}

#[test]
fn bentuk_lain_folder_masukan_tetap_butuh_overwrite() {
    let s = sandbox();
    tulis_jpeg(&s.masuk.join("a.jpg"), 300, 200);
    // Garis miring biasa dan `.` di ujung: dulu lolos karena dibandingkan sebagai teks.
    let lain = format!("{}/.", s.masuk.to_string_lossy().replace('\\', "/"));
    cli().arg("-o").arg(&lain).arg(&s.masuk).assert().code(2).stderr(predicate::str::contains("--overwrite"));
    assert_eq!(isi(&s.masuk), vec!["a.jpg"]);
}

#[test]
fn dua_berkas_ke_satu_jalur_hasil_ditolak() {
    let s = sandbox();
    tulis_jpeg(&s.masuk.join("x/foto.jpg"), 300, 200);
    tulis_jpeg(&s.masuk.join("y/foto.jpg"), 320, 240);
    let sebelum = isi(&s.masuk);
    cli()
        .args(["-r", "--move-original", "delete", "-o"])
        .arg(&s.keluar)
        .arg(&s.masuk)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("conflicting output paths"));
    assert_eq!(isi(&s.masuk), sebelum, "berkas asli tidak boleh tersentuh");
    assert!(!s.keluar.exists());

    // Dengan --keep-structure jalurnya berbeda: boleh.
    cli().args(["-r", "--keep-structure", "-o"]).arg(&s.keluar).arg(&s.masuk).assert().success();
    assert_eq!(isi(&s.keluar), vec!["x/foto.jpg", "y/foto.jpg"]);

    // Dua format ke satu nama lewat konversi.
    let t = sandbox();
    tulis_jpeg(&t.masuk.join("a.jpg"), 300, 200);
    tulis_png(&t.masuk.join("a.png"), 300, 200);
    cli()
        .args(["--format", "webp", "-o"])
        .arg(&t.keluar)
        .arg(&t.masuk)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("would both be written to"));
}

#[test]
fn folder_rekursif_dan_struktur() {
    let s = sandbox();
    tulis_jpeg(&s.masuk.join("a.jpg"), 600, 400);
    tulis_png(&s.masuk.join("sub/b.png"), 300, 200);
    tulis_jpeg(&s.masuk.join("sub/dalam/c.jpg"), 500, 300);
    fs::write(s.masuk.join("catatan.txt"), "bukan gambar").unwrap();

    // Tanpa -r hanya isi folder teratas.
    cli().arg("-o").arg(&s.keluar).arg(&s.masuk).assert().success();
    assert_eq!(isi(&s.keluar), vec!["a.jpg"]);

    let keluar2 = s.keluar.with_file_name("keluar2");
    cli()
        .args(["-r", "--keep-structure", "-o"])
        .arg(&keluar2)
        .arg(&s.masuk)
        .assert()
        .success()
        .stdout(predicate::str::contains("3 files"));
    assert_eq!(isi(&keluar2), vec!["a.jpg", "sub/b.png", "sub/dalam/c.jpg"]);
}

#[test]
fn akhiran_di_folder_sama() {
    let s = sandbox();
    let asli = s.masuk.join("foto.jpg");
    tulis_jpeg(&asli, 800, 600);
    let byte = fs::read(&asli).unwrap();
    cli()
        .args(["--same-folder", "--suffix", "_kecil"])
        .arg(&asli)
        .assert()
        .success()
        .stdout(predicate::str::contains("OK").and(predicate::str::contains("->")));
    assert_eq!(isi(&s.masuk), vec!["foto.jpg", "foto_kecil.jpg"]);
    assert_eq!(fs::read(&asli).unwrap(), byte);
    assert!(fs::metadata(s.masuk.join("foto_kecil.jpg")).unwrap().len() < byte.len() as u64);
}

#[test]
fn konversi_ke_webp() {
    let s = sandbox();
    tulis_png(&s.masuk.join("layar.png"), 600, 400);
    cli().args(["--format", "webp", "-o"]).arg(&s.keluar).arg(&s.masuk).assert().success();
    assert_eq!(isi(&s.keluar), vec!["layar.webp"]);
    let fmt = ImageReader::open(s.keluar.join("layar.webp")).unwrap().with_guessed_format().unwrap().format();
    assert_eq!(fmt, Some(ImageFormat::WebP));
}

#[test]
fn ukuran_maks_dipatuhi() {
    let s = sandbox();
    let asli = s.masuk.join("besar.jpg");
    tulis_jpeg(&asli, 1600, 1200);
    assert!(fs::metadata(&asli).unwrap().len() > 40 * 1024);
    cli().args(["--max-size", "40KB", "-o"]).arg(&s.keluar).arg(&asli).assert().success();
    let ukuran = fs::metadata(s.keluar.join("besar.jpg")).unwrap().len();
    assert!(ukuran <= 40 * 1024, "{ukuran} > 40 KB");
}

#[test]
fn resize_sisi_panjang() {
    let s = sandbox();
    tulis_jpeg(&s.masuk.join("lebar.jpg"), 1200, 800);
    cli().args(["--long-edge", "600", "-o"]).arg(&s.keluar).arg(&s.masuk).assert().success();
    let dim = image::image_dimensions(s.keluar.join("lebar.jpg")).unwrap();
    assert_eq!(dim, (600, 400));
}

#[test]
fn resize_saling_eksklusif() {
    let s = sandbox();
    cli()
        .args(["--long-edge", "600", "--percent", "50", "-o"])
        .arg(&s.keluar)
        .arg(&s.masuk)
        .assert()
        .code(2);
}

#[test]
fn dry_run_tidak_menulis() {
    let s = sandbox();
    let asli = s.masuk.join("a.jpg");
    tulis_jpeg(&asli, 800, 600);
    let byte = fs::read(&asli).unwrap();
    cli()
        .args(["--dry-run", "--move-original", "delete", "-o"])
        .arg(&s.keluar)
        .arg(&s.masuk)
        .assert()
        .success()
        .stdout(predicate::str::contains("Dry run").and(predicate::str::contains("->")));
    assert!(!s.keluar.exists(), "folder keluaran tidak boleh dibuat");
    assert_eq!(isi(&s.masuk), vec!["a.jpg"]);
    assert_eq!(fs::read(&asli).unwrap(), byte);
}

#[test]
fn json_terbaca() {
    let s = sandbox();
    tulis_jpeg(&s.masuk.join("a.jpg"), 800, 600);
    tulis_png(&s.masuk.join("b.png"), 400, 300);
    let out = cli().args(["--json", "-o"]).arg(&s.keluar).arg(&s.masuk).assert().success().get_output().stdout.clone();
    let baris: Vec<serde_json::Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).expect("setiap baris harus JSON"))
        .collect();
    assert_eq!(baris.len(), 3);
    let berkas: Vec<_> = baris.iter().filter(|v| v["type"] == "file").collect();
    assert_eq!(berkas.len(), 2);
    for b in &berkas {
        assert!(matches!(b["status"].as_str(), Some("compressed" | "skipped")), "{b}");
        assert!(b["original_size"].as_u64().unwrap() > 0);
        assert!(Path::new(b["output"].as_str().unwrap()).exists());
    }
    let r = baris.last().unwrap();
    assert_eq!(r["type"], "summary");
    assert_eq!(r["files"], 2);
    assert_eq!(r["failed"], 0);
}

#[test]
fn regex_salah_kode_2() {
    let s = sandbox();
    tulis_jpeg(&s.masuk.join("a.jpg"), 300, 200);
    cli()
        .args(["--include-regex", "(", "-o"])
        .arg(&s.keluar)
        .arg(&s.masuk)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--include-regex"));
}

#[test]
fn regex_menyaring_nama() {
    let s = sandbox();
    tulis_jpeg(&s.masuk.join("IMG_1.jpg"), 300, 200);
    tulis_jpeg(&s.masuk.join("lain.jpg"), 300, 200);
    cli().args(["--include-regex", "^IMG_", "-o"]).arg(&s.keluar).arg(&s.masuk).assert().success();
    assert_eq!(isi(&s.keluar), vec!["IMG_1.jpg"]);
}

#[test]
fn pindahkan_asli_hapus() {
    let s = sandbox();
    let asli = s.masuk.join("a.jpg");
    tulis_jpeg(&asli, 800, 600);
    cli().args(["--move-original", "delete", "-o"]).arg(&s.keluar).arg(&asli).assert().success();
    assert!(!asli.exists(), "berkas asli harus terhapus");
    assert_eq!(isi(&s.keluar), vec!["a.jpg"]);
}

#[test]
fn masukan_tidak_ada_dan_kosong() {
    let s = sandbox();
    cli().arg("-o").arg(&s.keluar).arg(s.masuk.join("tidak_ada.jpg")).assert().code(2);
    // Folder tanpa gambar: bukan salah pakai, tapi tidak ada yang dikerjakan.
    cli().arg("-o").arg(&s.keluar).arg(&s.masuk).assert().code(1).stderr(predicate::str::contains("no supported"));
}

#[test]
fn gagal_kode_1() {
    let s = sandbox();
    // Ekstensi gambar, isi bukan gambar.
    fs::write(s.masuk.join("rusak.jpg"), b"bukan jpeg").unwrap();
    tulis_jpeg(&s.masuk.join("baik.jpg"), 300, 200);
    cli()
        .arg("-o")
        .arg(&s.keluar)
        .arg(&s.masuk)
        .assert()
        .code(1)
        .stdout(predicate::str::contains("FAIL").and(predicate::str::contains("1 failed")));
}

#[test]
fn versi() {
    cli().arg("--version").assert().success().stdout(predicate::str::contains(env!("CARGO_PKG_VERSION")));
}

/// EXIF minimal: GPS IFD berisi GPSLatitudeRef="S".
fn exif_gps() -> Vec<u8> {
    let mut t = b"II*\0".to_vec();
    t.extend_from_slice(&8u32.to_le_bytes());
    t.extend_from_slice(&1u16.to_le_bytes());
    t.extend_from_slice(&0x8825u16.to_le_bytes()); // penunjuk GPS IFD
    t.extend_from_slice(&4u16.to_le_bytes());
    t.extend_from_slice(&1u32.to_le_bytes());
    t.extend_from_slice(&26u32.to_le_bytes());
    t.extend_from_slice(&0u32.to_le_bytes());
    t.extend_from_slice(&1u16.to_le_bytes());
    t.extend_from_slice(&1u16.to_le_bytes()); // GPSLatitudeRef
    t.extend_from_slice(&2u16.to_le_bytes());
    t.extend_from_slice(&2u32.to_le_bytes());
    t.extend_from_slice(b"S\0\0\0");
    t.extend_from_slice(&0u32.to_le_bytes());
    t
}

#[test]
fn strip_gps_membuang_lokasi_saja() {
    let s = sandbox();
    let asli = s.masuk.join("hp.jpg");
    tulis_jpeg(&asli, 400, 300);
    let jpg = std::fs::read(&asli).unwrap();
    let exif = exif_gps();
    let mut b = jpg[..2].to_vec();
    b.extend_from_slice(&[0xFF, 0xE1]);
    b.extend_from_slice(&((exif.len() + 8) as u16).to_be_bytes());
    b.extend_from_slice(b"Exif\0\0");
    b.extend_from_slice(&exif);
    b.extend_from_slice(&jpg[2..]);
    std::fs::write(&asli, &b).unwrap();

    let keluar = |sub: &str| s.keluar.join(sub);
    cli().args(["-o"]).arg(keluar("biasa")).arg(&asli).assert().success();
    cli().args(["--strip-gps", "-o"]).arg(keluar("bersih")).arg(&asli).assert().success();
    let baca = |sub: &str| std::fs::read(keluar(sub).join("hp.jpg")).unwrap();
    assert!(imagres_inti::gps::ada_gps(&baca("biasa")), "tanpa opsi GPS ikut tersalin");
    assert!(!imagres_inti::gps::ada_gps(&baca("bersih")));

    cli().args(["--strip-gps", "--strip-metadata", "-o"]).arg(keluar("x")).arg(&asli).assert().code(2);
}

#[test]
fn visually_lossless_melaporkan_skor_dan_encoder_bisa_dipilih() {
    let s = sandbox();
    let asli = s.masuk.join("foto.jpg");
    tulis_jpeg(&asli, 500, 400);
    let baca = |arg: &[&str], sub: &str| -> serde_json::Value {
        let k = cli().args(arg).arg("--json").arg("-o").arg(s.keluar.join(sub)).arg(&asli).assert().success();
        let teks = String::from_utf8(k.get_output().stdout.clone()).unwrap();
        serde_json::from_str(teks.lines().next().unwrap()).unwrap()
    };
    let v = baca(&["--visually-lossless"], "visual");
    assert!(v["visual_score"].as_f64().unwrap() >= 90.0, "{v}");
    assert!(baca(&["-q", "85"], "biasa").get("visual_score").is_none());
    let (m, j) = (baca(&["--jpeg-encoder", "mozjpeg"], "m"), baca(&["--jpeg-encoder", "jpegli"], "j"));
    assert_ne!(m["output_size"], j["output_size"], "encoder benar-benar berganti");
    for konflik in [["--lossless", "--zopfli"], ["--max-size", "50KB"], ["-q", "80"]] {
        cli().arg("--visually-lossless").args(konflik).arg("-o").arg(s.keluar.join("x")).arg(&asli).assert().code(2);
    }
}
