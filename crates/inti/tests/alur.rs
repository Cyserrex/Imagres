//! Uji alur kompresi dengan berkas sungguhan. Fokus pada perilaku yang bisa
//! merusak data pengguna: menimpa, menghapus, berkas temp yang tertinggal.
//!
//! Catatan: jalur "ke Recycle Bin" tidak diuji otomatis supaya Recycle Bin
//! pengguna tidak terisi sampah uji; semua uji di sini memakai `NasibAsli::Hapus`.

use std::fs::{self, File, FileTimes};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use image::codecs::jpeg::JpegEncoder;
use image::{ImageFormat, RgbImage};
use imagres_inti::*;

/// Gambar mirip foto: gradasi gelombang halus + derau ringan, deterministik.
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

fn tulis_jpeg(jalur: &Path, lebar: u32, tinggi: u32, kualitas: u8) {
    let f = File::create(jalur).unwrap();
    JpegEncoder::new_with_quality(f, kualitas).encode_image(&gambar(lebar, tinggi)).unwrap();
}

fn tulis_png(jalur: &Path, lebar: u32, tinggi: u32) {
    gambar(lebar, tinggi).save_with_format(jalur, ImageFormat::Png).unwrap();
}

fn isi_folder(folder: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn opsi_ke(folder: &Path) -> Opsi {
    Opsi { folder_keluaran: folder.to_path_buf(), ..Opsi::default() }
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
fn kompres_ke_folder_lain_dengan_akhiran() {
    let s = sandbox();
    let asli = s.masuk.join("foto.jpg");
    tulis_jpeg(&asli, 1200, 900, 98);
    let byte_asli = fs::read(&asli).unwrap();

    let opsi = Opsi { akhiran: "_kecil".into(), ..opsi_ke(&s.keluar) };
    let h = kompres_satu(&asli, &opsi).unwrap();

    assert_eq!(h.status, Status::Terkompres);
    assert_eq!(h.jalur_hasil, s.keluar.join("foto_kecil.jpg"));
    assert!(h.ukuran_hasil < h.ukuran_asli, "{} >= {}", h.ukuran_hasil, h.ukuran_asli);
    assert_eq!(fs::read(&asli).unwrap(), byte_asli, "berkas asli tidak boleh berubah");
    assert_eq!(isi_folder(&s.keluar), vec!["foto_kecil.jpg"], "tidak boleh ada berkas temp tertinggal");
}

#[test]
fn lewati_jika_hasil_lebih_besar_menyalin_asli() {
    let s = sandbox();
    let asli = s.masuk.join("kecil.jpg");
    tulis_jpeg(&asli, 400, 300, 20);

    let opsi = Opsi { jpeg_kualitas: 100, ..opsi_ke(&s.keluar) };
    let h = kompres_satu(&asli, &opsi).unwrap();

    assert_eq!(h.status, Status::Dilewati);
    assert_eq!(fs::read(&h.jalur_hasil).unwrap(), fs::read(&asli).unwrap());
    assert_eq!(isi_folder(&s.keluar), vec!["kecil.jpg"]);
}

#[test]
fn lewati_di_folder_sama_tidak_menyentuh_asli() {
    let s = sandbox();
    let asli = s.masuk.join("kecil.jpg");
    tulis_jpeg(&asli, 400, 300, 20);
    let byte_asli = fs::read(&asli).unwrap();

    let opsi = Opsi {
        folder_sama_dengan_masukan: true,
        jpeg_kualitas: 100,
        nasib_asli: Some(NasibAsli::Hapus),
        ..Opsi::default()
    };
    let h = kompres_satu(&asli, &opsi).unwrap();

    assert_eq!(h.status, Status::Dilewati);
    assert_eq!(fs::read(&asli).unwrap(), byte_asli);
    assert_eq!(isi_folder(&s.masuk), vec!["kecil.jpg"]);
}

#[test]
fn timpa_asli_di_folder_sama() {
    let s = sandbox();
    let asli = s.masuk.join("foto.jpg");
    tulis_jpeg(&asli, 1200, 900, 98);
    let ukuran_awal = fs::metadata(&asli).unwrap().len();

    let opsi = Opsi {
        folder_sama_dengan_masukan: true,
        nasib_asli: Some(NasibAsli::Hapus),
        ..Opsi::default()
    };
    let h = kompres_satu(&asli, &opsi).unwrap();

    assert_eq!(h.status, Status::Terkompres);
    assert_eq!(fs::canonicalize(&h.jalur_hasil).unwrap(), fs::canonicalize(&asli).unwrap());
    assert!(fs::metadata(&asli).unwrap().len() < ukuran_awal);
    assert!(h.peringatan.is_empty(), "{:?}", h.peringatan);
    assert_eq!(isi_folder(&s.masuk), vec!["foto.jpg"]);
}

#[test]
fn folder_sama_dengan_akhiran_lalu_hapus_asli() {
    let s = sandbox();
    let asli = s.masuk.join("foto.jpg");
    tulis_jpeg(&asli, 1200, 900, 98);
    // Hasil lama dari proses sebelumnya. C++ 2.8.5 lupa menghapus asli di kasus ini.
    fs::write(s.masuk.join("foto_k.jpg"), b"hasil lama").unwrap();

    let opsi = Opsi {
        folder_sama_dengan_masukan: true,
        akhiran: "_k".into(),
        nasib_asli: Some(NasibAsli::Hapus),
        ..Opsi::default()
    };
    let h = kompres_satu(&asli, &opsi).unwrap();

    assert_eq!(h.status, Status::Terkompres);
    assert_eq!(isi_folder(&s.masuk), vec!["foto_k.jpg"]);
    assert_ne!(fs::read(s.masuk.join("foto_k.jpg")).unwrap(), b"hasil lama");
}

#[test]
fn pertahankan_struktur_folder() {
    let s = sandbox();
    let sub = s.masuk.join("2025").join("januari");
    fs::create_dir_all(&sub).unwrap();
    let asli = sub.join("a.jpg");
    tulis_jpeg(&asli, 800, 600, 95);

    let opsi = Opsi { pertahankan_struktur: true, folder_dasar: s.masuk.clone(), ..opsi_ke(&s.keluar) };
    let h = kompres_satu(&asli, &opsi).unwrap();

    assert_eq!(h.jalur_hasil, s.keluar.join("2025").join("januari").join("a.jpg"));
    assert!(h.jalur_hasil.exists());
}

#[test]
fn konversi_png_ke_jpg() {
    let s = sandbox();
    let asli = s.masuk.join("layar.png");
    tulis_png(&asli, 800, 600);

    let opsi = Opsi { format: FormatKeluaran::Jpeg, ..opsi_ke(&s.keluar) };
    let h = kompres_satu(&asli, &opsi).unwrap();

    assert_eq!(h.status, Status::Terkompres);
    assert_eq!(h.jalur_hasil, s.keluar.join("layar.jpg"));
    let format = image::ImageReader::open(&h.jalur_hasil).unwrap().with_guessed_format().unwrap().format();
    assert_eq!(format, Some(ImageFormat::Jpeg));
}

#[test]
fn resize_sisi_panjang() {
    let s = sandbox();
    let asli = s.masuk.join("besar.jpg");
    tulis_jpeg(&asli, 1600, 1000, 95);

    let opsi = Opsi {
        resize: Some(OpsiResize { mode: Resize::SisiPanjang(800), jangan_perbesar: true }),
        ..opsi_ke(&s.keluar)
    };
    let h = kompres_satu(&asli, &opsi).unwrap();

    let u = baca_ukuran(&h.jalur_hasil).unwrap();
    assert_eq!((u.lebar, u.tinggi), (800, 500));
}

#[test]
fn mode_ukuran_maks() {
    let s = sandbox();
    let asli = s.masuk.join("foto.jpg");
    tulis_jpeg(&asli, 1200, 900, 98);
    let batas = 60 * 1024;
    assert!(fs::metadata(&asli).unwrap().len() > batas, "berkas uji harus lebih besar dari batas");

    let opsi = Opsi {
        mode: ModeKompresi::UkuranMaks { nilai: 60, satuan: SatuanUkuranMaks::Kb },
        ..opsi_ke(&s.keluar)
    };
    let h = kompres_satu(&asli, &opsi).unwrap();

    assert_eq!(h.status, Status::Terkompres);
    assert!(h.ukuran_hasil <= batas, "{} > {batas}", h.ukuran_hasil);
}

#[test]
fn pertahankan_tanggal_diubah() {
    let s = sandbox();
    let asli = s.masuk.join("lama.jpg");
    tulis_jpeg(&asli, 800, 600, 95);
    let waktu = SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
    File::options().write(true).open(&asli).unwrap().set_times(FileTimes::new().set_modified(waktu)).unwrap();

    let opsi = Opsi {
        tanggal: PertahankanTanggal { diubah: true, ..Default::default() },
        ..opsi_ke(&s.keluar)
    };
    let h = kompres_satu(&asli, &opsi).unwrap();

    assert_eq!(fs::metadata(&h.jalur_hasil).unwrap().modified().unwrap(), waktu);
}

#[test]
fn masukan_rusak_gagal_tanpa_sisa() {
    let s = sandbox();
    let asli = s.masuk.join("rusak.jpg");
    // Header JPEG sah lalu sampah: lolos deteksi format, gagal di libcaesium.
    let mut isi = vec![0xFF, 0xD8, 0xFF, 0xE0];
    isi.extend(std::iter::repeat(0x42).take(2000));
    fs::write(&asli, &isi).unwrap();

    let hasil = kompres_satu(&asli, &opsi_ke(&s.keluar));

    assert!(hasil.is_err(), "harus gagal: {hasil:?}");
    assert_eq!(fs::read(&asli).unwrap(), isi, "asli tidak boleh berubah");
    let sisa = if s.keluar.exists() { isi_folder(&s.keluar) } else { vec![] };
    assert!(sisa.is_empty(), "berkas tertinggal: {sisa:?}");
}

#[test]
fn bukan_gambar_ditolak() {
    let s = sandbox();
    let asli = s.masuk.join("catatan.jpg");
    fs::write(&asli, "bukan gambar").unwrap();
    assert!(kompres_satu(&asli, &opsi_ke(&s.keluar)).is_err());
}

#[test]
fn jpeg_progresif_gagal_jatuh_ke_non_progresif() {
    // Gambar ini (800x600 q95 dari `gambar`) ditolak mozjpeg di mode progresif
    // (Internal JPEG error 40) bila mozjpeg dikompilasi GCC (target *-windows-gnu).
    // Build MSVC (CI dan rilis) mengompresnya progresif tanpa masalah: terukur di
    // CI 10-12-2026. Di MSVC uji ini cukup memastikan hasilnya benar.
    let s = sandbox();
    let asli = s.masuk.join("progresif.jpg");
    tulis_jpeg(&asli, 800, 600, 95);

    let h = kompres_satu(&asli, &opsi_ke(&s.keluar)).unwrap();

    assert_eq!(h.status, Status::Terkompres);
    assert_eq!(isi_folder(&s.keluar), vec!["progresif.jpg"]);
    assert!(h.peringatan.iter().all(|p| p.contains("non-progressive")), "{:?}", h.peringatan);
    if cfg!(target_env = "gnu") {
        // Kalau ini gagal di GNU, mozjpeg mungkin sudah membaik: tinjau fallback-nya.
        assert!(h.peringatan.iter().any(|p| p.contains("non-progressive")), "{:?}", h.peringatan);
    }
}

#[test]
fn batch_paralel_dan_batal() {
    let s = sandbox();
    let berkas: Vec<PathBuf> = (0..4)
        .map(|i| {
            let p = s.masuk.join(format!("f{i}.jpg"));
            tulis_jpeg(&p, 600, 400, 95);
            p
        })
        .collect();
    let opsi = opsi_ke(&s.keluar);

    let dipanggil = AtomicUsize::new(0);
    let hasil = kompres_banyak(&berkas, &opsi, &AtomicBool::new(false), |_, _| {
        dipanggil.fetch_add(1, Ordering::Relaxed);
    });
    assert_eq!(dipanggil.load(Ordering::Relaxed), 4);
    assert!(hasil.iter().all(|h| matches!(h, HasilBatch::Selesai(_))), "{hasil:?}");

    let batal = AtomicBool::new(true);
    let hasil = kompres_banyak(&berkas, &opsi, &batal, |_, _| {});
    assert!(hasil.iter().all(|h| matches!(h, HasilBatch::Dibatalkan)));
}

#[test]
fn pratinjau_sama_dengan_hasil_nyata_dan_tidak_menulis() {
    let s = sandbox();
    let asli = s.masuk.join("foto.jpg");
    tulis_jpeg(&asli, 1024, 768, 98);
    let opsi = Opsi {
        resize: Some(OpsiResize { mode: Resize::SisiPanjang(640), jangan_perbesar: true }),
        ..opsi_ke(&s.keluar)
    };

    let p = pratinjau(&asli, &opsi).unwrap();
    assert!(!s.keluar.exists(), "pratinjau tidak boleh menulis ke folder keluaran");
    assert_eq!(isi_folder(&s.masuk), vec!["foto.jpg"]);
    assert_eq!(p.format, FormatKeluaran::Jpeg);
    assert!(!p.akan_dilewati);

    let h = kompres_satu(&asli, &opsi).unwrap();
    assert_eq!(p.ukuran_hasil(), h.ukuran_hasil, "angka pratinjau harus sama dengan hasil nyata");
    assert_eq!(h.dimensi_asli, Some((1024, 768)));
    assert_eq!(h.dimensi_hasil, Some((640, 480)));
}

#[test]
fn pratinjau_konversi_dan_mode_ukuran() {
    let s = sandbox();
    let asli = s.masuk.join("layar.png");
    tulis_png(&asli, 800, 600);

    let p = pratinjau(&asli, &Opsi { format: FormatKeluaran::WebP, ..opsi_ke(&s.keluar) }).unwrap();
    assert_eq!(p.format, FormatKeluaran::WebP);
    let fmt = image::guess_format(&p.byte).unwrap();
    assert_eq!(fmt, ImageFormat::WebP);

    let batas = 40 * 1024;
    let opsi = Opsi { mode: ModeKompresi::UkuranMaks { nilai: 40, satuan: SatuanUkuranMaks::Kb }, format: FormatKeluaran::Jpeg, ..opsi_ke(&s.keluar) };
    let p = pratinjau(&asli, &opsi).unwrap();
    assert!(p.ukuran_hasil() <= batas, "{} > {batas}", p.ukuran_hasil());
}

// ---------------------------------------------------------------------------
// Bentrok jalur tujuan, salinan asli, dan metadata

/// EXIF (TIFF LE): Make="Imagres" di IFD0 + GPS IFD berisi GPSLatitudeRef="S".
fn exif_gps() -> Vec<u8> {
    let mut t = b"II*\0".to_vec();
    t.extend_from_slice(&8u32.to_le_bytes());
    t.extend_from_slice(&2u16.to_le_bytes());
    // Make ASCII 8 -> data di 38
    t.extend_from_slice(&0x010Fu16.to_le_bytes());
    t.extend_from_slice(&2u16.to_le_bytes());
    t.extend_from_slice(&8u32.to_le_bytes());
    t.extend_from_slice(&38u32.to_le_bytes());
    // GPS IFD di 46
    t.extend_from_slice(&0x8825u16.to_le_bytes());
    t.extend_from_slice(&4u16.to_le_bytes());
    t.extend_from_slice(&1u32.to_le_bytes());
    t.extend_from_slice(&46u32.to_le_bytes());
    t.extend_from_slice(&0u32.to_le_bytes());
    t.extend_from_slice(b"Imagres\0");
    t.extend_from_slice(&1u16.to_le_bytes());
    t.extend_from_slice(&1u16.to_le_bytes()); // GPSLatitudeRef ASCII 2
    t.extend_from_slice(&2u16.to_le_bytes());
    t.extend_from_slice(&2u32.to_le_bytes());
    t.extend_from_slice(b"S\0\0\0");
    t.extend_from_slice(&0u32.to_le_bytes());
    t
}

/// JPEG kualitas rendah (dikompres ulang pasti lebih besar) dengan EXIF + GPS.
fn tulis_jpeg_gps(jalur: &Path) {
    let mut jpg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpg, 20).encode_image(&gambar(400, 300)).unwrap();
    let mut seg = b"Exif\0\0".to_vec();
    seg.extend_from_slice(&exif_gps());
    let mut b = jpg[..2].to_vec();
    b.extend_from_slice(&[0xFF, 0xE1]);
    b.extend_from_slice(&((seg.len() + 2) as u16).to_be_bytes());
    b.extend_from_slice(&seg);
    b.extend_from_slice(&jpg[2..]);
    fs::write(jalur, b).unwrap();
}

/// Semua medan EXIF berkas (kosong bila tidak ada EXIF).
fn medan_exif(jalur: &Path) -> Vec<exif::Tag> {
    let f = File::open(jalur).unwrap();
    match exif::Reader::new().read_from_container(&mut std::io::BufReader::new(f)) {
        Ok(r) => r.fields().map(|f| f.tag).collect(),
        Err(_) => Vec::new(),
    }
}

fn piksel(jalur: &Path) -> Vec<u8> {
    image::open(jalur).unwrap().to_rgb8().into_raw()
}

#[test]
fn nama_sama_dari_dua_folder_tidak_dikerjakan_dan_asli_utuh() {
    let s = sandbox();
    let (x, y) = (s.masuk.join("x"), s.masuk.join("y"));
    fs::create_dir_all(&x).unwrap();
    fs::create_dir_all(&y).unwrap();
    tulis_jpeg(&x.join("foto.jpg"), 300, 200, 95);
    tulis_jpeg(&y.join("foto.jpg"), 320, 240, 95);
    tulis_jpeg(&y.join("lain.jpg"), 320, 240, 95);
    let berkas = vec![x.join("foto.jpg"), y.join("foto.jpg"), y.join("lain.jpg")];

    // Sebelumnya: satu hasil tersisa, kedua foto.jpg asli terhapus permanen.
    let opsi = Opsi { nasib_asli: Some(NasibAsli::Hapus), ..opsi_ke(&s.keluar) };
    let hasil = kompres_banyak(&berkas, &opsi, &AtomicBool::new(false), |_, _| {});

    for h in &hasil[..2] {
        match h {
            HasilBatch::Gagal(g) => assert!(g.0.starts_with(pesan::BENTROK_TUJUAN), "{g}"),
            lain => panic!("seharusnya gagal: {lain:?}"),
        }
    }
    assert!(matches!(hasil[2], HasilBatch::Selesai(_)));
    assert!(berkas[0].exists() && berkas[1].exists(), "berkas asli yang bentrok tidak boleh disentuh");
    assert!(!berkas[2].exists(), "berkas tanpa bentrok tetap diproses (asli dihapus)");
    assert_eq!(isi_folder(&s.keluar), vec!["lain.jpg"]);
}

#[test]
fn buang_metadata_berlaku_juga_untuk_salinan_asli() {
    let s = sandbox();
    let asli = s.masuk.join("foto.jpg");
    tulis_jpeg_gps(&asli);
    assert!(medan_exif(&asli).contains(&exif::Tag::GPSLatitudeRef));

    let opsi = Opsi { pertahankan_metadata: false, jpeg_kualitas: 100, ..opsi_ke(&s.keluar) };
    let h = kompres_satu(&asli, &opsi).unwrap();

    assert_eq!(h.status, Status::Dilewati);
    assert!(medan_exif(&h.jalur_hasil).is_empty(), "{:?}", medan_exif(&h.jalur_hasil));
    // Data gambar tidak di-encode ulang.
    assert_eq!(piksel(&h.jalur_hasil), piksel(&asli));
    assert!(h.ukuran_hasil < h.ukuran_asli);
}

#[test]
fn buang_metadata_saat_sudah_di_bawah_batas_ukuran() {
    let s = sandbox();
    let asli = s.masuk.join("foto.jpg");
    tulis_jpeg_gps(&asli);

    for encoder in [EncoderJpeg::Mozjpeg, EncoderJpeg::Jpegli] {
        let opsi = Opsi {
            pertahankan_metadata: false,
            jpeg_encoder: encoder,
            mode: ModeKompresi::UkuranMaks { nilai: 5, satuan: SatuanUkuranMaks::Mb },
            ..opsi_ke(&s.keluar)
        };
        let h = kompres_satu(&asli, &opsi).unwrap();
        assert!(medan_exif(&h.jalur_hasil).is_empty(), "{encoder:?}: {:?}", medan_exif(&h.jalur_hasil));
        assert_eq!(piksel(&h.jalur_hasil), piksel(&asli), "{encoder:?}");
    }
}

#[test]
fn hapus_gps_pada_salinan_asli_tetap_bawa_exif_lain() {
    let s = sandbox();
    let asli = s.masuk.join("foto.jpg");
    tulis_jpeg_gps(&asli);

    let opsi = Opsi { hapus_gps: true, jpeg_kualitas: 100, ..opsi_ke(&s.keluar) };
    let h = kompres_satu(&asli, &opsi).unwrap();

    assert_eq!(h.status, Status::Dilewati);
    let medan = medan_exif(&h.jalur_hasil);
    assert!(medan.contains(&exif::Tag::Make) && !medan.contains(&exif::Tag::GPSLatitudeRef), "{medan:?}");
}

#[test]
fn hasil_lama_di_tujuan_tidak_dilaporkan_sebagai_hasil() {
    let s = sandbox();
    let asli = s.masuk.join("kecil.jpg");
    tulis_jpeg(&asli, 400, 300, 20);

    // Jalan pertama: diperkecil.
    let kecil = Opsi {
        resize: Some(OpsiResize { mode: Resize::SisiPanjang(100), jangan_perbesar: false }),
        ..opsi_ke(&s.keluar)
    };
    let h = kompres_satu(&asli, &kecil).unwrap();
    assert_eq!(h.dimensi_hasil, Some((100, 75)));

    // Jalan kedua tanpa resize, hasilnya lebih besar: salinan asli menggantikan
    // hasil lama (dulu hasil 100x75 dibiarkan dan dilaporkan sebagai hasil).
    let h = kompres_satu(&asli, &Opsi { jpeg_kualitas: 100, ..opsi_ke(&s.keluar) }).unwrap();
    assert_eq!(h.status, Status::Dilewati);
    assert_eq!(h.dimensi_hasil, Some((400, 300)));
    assert_eq!(fs::read(&h.jalur_hasil).unwrap(), fs::read(&asli).unwrap());
}
