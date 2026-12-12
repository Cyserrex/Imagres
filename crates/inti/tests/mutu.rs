//! Uji mutu: mode visually lossless, encoder jpegli, Zopfli, serta dua cacat
//! lama (konversi/resize JPEG dikompres dua kali, resize foto potret salah sisi).

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageEncoder, ImageFormat, ImageReader, RgbImage, RgbaImage};
use imagres_inti::*;

/// Mirip foto: gradasi halus + tepi + derau ringan, deterministik.
fn gambar(l: u32, t: u32) -> RgbImage {
    let mut acak = 1u32;
    RgbImage::from_fn(l, t, |x, y| {
        acak = acak.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let n = ((acak >> 16) % 9) as f32 - 4.0;
        let (fx, fy) = (x as f32 / l as f32, y as f32 / t as f32);
        let tepi = if (fx - 0.3).hypot(fy - 0.4) < 0.15 { 50.0 } else { 0.0 };
        let v = |a: f32| (a + n + tepi).clamp(0.0, 255.0) as u8;
        image::Rgb([
            v(110.0 + 80.0 * (fx * 6.0).sin()),
            v(100.0 + 70.0 * (fy * 5.0 + fx).cos()),
            v(130.0 + 60.0 * ((fx + fy) * 4.0).sin()),
        ])
    })
}

fn exif_orientasi(o: u8) -> Vec<u8> {
    let mut t = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    t.extend_from_slice(&[o, 0, 0, 0, 0, 0, 0, 0]);
    t
}

fn jpeg(g: &DynamicImage, q: u8, orientasi: Option<u8>, icc: Option<Vec<u8>>) -> Vec<u8> {
    let mut b = Vec::new();
    let mut e = JpegEncoder::new_with_quality(&mut b, q);
    if let Some(o) = orientasi {
        e.set_exif_metadata(exif_orientasi(o)).unwrap();
    }
    if let Some(i) = icc {
        e.set_icc_profile(i).unwrap();
    }
    // Bukan encode_image: ia mengubah abu-abu menjadi RGB.
    e.write_image(g.as_bytes(), g.width(), g.height(), g.color().into()).unwrap();
    b
}

struct Kotak(tempfile::TempDir);

impl Kotak {
    fn baru() -> Self {
        Kotak(tempfile::tempdir().unwrap())
    }
    fn tulis(&self, nama: &str, isi: &[u8]) -> PathBuf {
        let p = self.0.path().join(nama);
        fs::write(&p, isi).unwrap();
        p
    }
    fn tulis_png(&self, nama: &str, g: &DynamicImage) -> PathBuf {
        let p = self.0.path().join(nama);
        g.save_with_format(&p, ImageFormat::Png).unwrap();
        p
    }
    fn opsi(&self) -> Opsi {
        Opsi { folder_keluaran: self.0.path().join("keluar"), lewati_jika_lebih_besar: false, ..Opsi::default() }
    }
}

fn psnr(a: &RgbImage, b: &RgbImage) -> f64 {
    assert_eq!(a.dimensions(), b.dimensions());
    let j: f64 = a.as_raw().iter().zip(b.as_raw()).map(|(x, y)| (*x as f64 - *y as f64).powi(2)).sum();
    10.0 * (65025.0 / (j / a.as_raw().len() as f64).max(1e-9)).log10()
}

fn buka(p: &Path) -> DynamicImage {
    ImageReader::open(p).unwrap().with_guessed_format().unwrap().decode().unwrap()
}

/// Pratinjau harus sama persis dengan hasil nyata.
fn kompres(p: &Path, o: &Opsi) -> Hasil {
    let pra = pratinjau(p, o).unwrap();
    let h = kompres_satu(p, o).unwrap();
    assert_eq!(pra.byte, fs::read(&h.jalur_hasil).unwrap(), "pratinjau berbeda dari hasil");
    assert_eq!(pra.visual, h.visual);
    h
}

#[test]
fn konversi_dan_resize_jpeg_tidak_dikompres_dua_kali() {
    let k = Kotak::baru();
    let g = gambar(640, 480);
    let p = k.tulis_png("a.png", &g.clone().into());
    for encoder in [EncoderJpeg::Mozjpeg, EncoderJpeg::Jpegli] {
        let o = Opsi { format: FormatKeluaran::Jpeg, jpeg_kualitas: 98, jpeg_chroma: ChromaJpeg::Cs444, jpeg_encoder: encoder, ..k.opsi() };
        let d = psnr(&g, &buka(&kompres(&p, &o).jalur_hasil).into_rgb8());
        // Lewat JPEG antara kualitas 75 (cacat lama) derau gambar ini hilang: < 40 dB.
        assert!(d > 43.0, "{encoder:?}: {d:.1} dB");
    }
}

#[test]
fn resize_foto_potret_menurut_ukuran_tampak() {
    let k = Kotak::baru();
    // Tersimpan 600x400, EXIF memutar 90 derajat -> tampak 400x600.
    let p = k.tulis("hp.jpg", &jpeg(&gambar(600, 400).into(), 92, Some(6), None));
    let kasus = [
        (Resize::SisiPanjang(300), (200, 300)),
        (Resize::SisiPendek(200), (200, 300)),
        (Resize::LebarTetap(100), (100, 150)),
        (Resize::TinggiTetap(300), (200, 300)),
        (Resize::Persen { lebar: 50, tinggi: 50 }, (200, 300)),
        (Resize::Dimensi { lebar: 120, tinggi: 180 }, (120, 180)),
    ];
    for (mode, harap) in kasus {
        for format in [FormatKeluaran::SamaDenganMasukan, FormatKeluaran::WebP, FormatKeluaran::Png, FormatKeluaran::Tiff] {
            for metadata in [true, false] {
                let o = Opsi {
                    resize: Some(OpsiResize { mode, jangan_perbesar: false }),
                    format,
                    pertahankan_metadata: metadata,
                    ..k.opsi()
                };
                let h = kompres(&p, &o);
                assert_eq!(h.dimensi_hasil, Some(harap), "{mode:?} {format:?} metadata={metadata}");
            }
        }
    }
}

#[test]
fn membuang_metadata_tidak_membuat_foto_miring() {
    let k = Kotak::baru();
    let p = k.tulis("hp.jpg", &jpeg(&gambar(300, 200).into(), 92, Some(6), None));
    for encoder in [EncoderJpeg::Mozjpeg, EncoderJpeg::Jpegli] {
        for format in [FormatKeluaran::SamaDenganMasukan, FormatKeluaran::WebP] {
            let o = Opsi { pertahankan_metadata: false, jpeg_encoder: encoder, format, ..k.opsi() };
            assert_eq!(kompres(&p, &o).dimensi_hasil, Some((200, 300)), "{encoder:?} {format:?}");
        }
    }
}

#[test]
fn jpegli_membawa_profil_warna_abu_abu_dan_batas_ukuran() {
    let k = Kotak::baru();
    let icc: Vec<u8> = (0..70_000u32).map(|i| (i % 251) as u8).collect(); // > 64 KB: terpecah dua segmen
    let o = Opsi { jpeg_encoder: EncoderJpeg::Jpegli, ..k.opsi() };
    let p = k.tulis("icc.jpg", &jpeg(&gambar(400, 300).into(), 95, Some(3), Some(icc.clone())));
    for metadata in [true, false] {
        let h = kompres(&p, &Opsi { pertahankan_metadata: metadata, ..o.clone() });
        let mut d = ImageReader::open(&h.jalur_hasil).unwrap().into_decoder().unwrap();
        use image::ImageDecoder;
        assert_eq!(d.icc_profile().unwrap().as_deref(), Some(&icc[..]), "metadata={metadata}");
        assert_eq!(d.orientation().unwrap(), image::metadata::Orientation::Rotate180);
    }

    let abu = DynamicImage::from(gambar(300, 200)).into_luma8();
    let p = k.tulis("abu.jpg", &jpeg(&abu.into(), 95, None, None));
    for encoder in [EncoderJpeg::Mozjpeg, EncoderJpeg::Jpegli] {
        // Juga lewat jalur persiapan (resize).
        let resize = Some(OpsiResize { mode: Resize::LebarTetap(100), jangan_perbesar: false });
        let h = kompres(&p, &Opsi { resize, jpeg_encoder: encoder, ..o.clone() });
        assert!(!buka(&h.jalur_hasil).color().has_color(), "{encoder:?}: abu-abu tetap satu kanal");
    }
    let h = kompres(&p, &o);
    assert!(!buka(&h.jalur_hasil).color().has_color(), "abu-abu tetap satu kanal");

    let p = k.tulis("besar.jpg", &jpeg(&gambar(800, 600).into(), 98, None, None));
    let h = kompres(&p, &Opsi { mode: ModeKompresi::UkuranMaks { nilai: 30, satuan: SatuanUkuranMaks::Kb }, ..o });
    assert!(h.ukuran_hasil <= 30 * 1024 && h.ukuran_hasil > 20 * 1024, "{}", h.ukuran_hasil);
}

#[test]
fn zopfli_tidak_mengubah_piksel_dan_tidak_membesarkan() {
    let k = Kotak::baru();
    let mut g = DynamicImage::from(gambar(160, 120)).into_rgba8();
    g.pixels_mut().take(4000).for_each(|p| p[3] = 90);
    let p = k.tulis_png("a.png", &g.into());
    for lossless in [true, false] {
        let biasa = Opsi { lossless, ..k.opsi() };
        let a = kompres(&p, &biasa);
        let piksel = buka(&a.jalur_hasil).into_rgba8();
        let b = kompres(&p, &Opsi { png_zopfli: true, ..biasa });
        assert!(b.ukuran_hasil <= a.ukuran_hasil, "lossless={lossless}: {} > {}", b.ukuran_hasil, a.ukuran_hasil);
        assert_eq!(buka(&b.jalur_hasil).into_rgba8(), piksel, "lossless={lossless}");
    }
}

#[test]
fn visual_lolos_ambang_dan_tidak_pernah_lebih_besar_dari_lossless() {
    let k = Kotak::baru();
    let g = gambar(700, 500);
    let mut alfa: RgbaImage = DynamicImage::from(g.clone()).into_rgba8();
    alfa.enumerate_pixels_mut().for_each(|(x, _, p)| p[3] = (x * 255 / 700) as u8);
    let berkas = [
        k.tulis("a.jpg", &jpeg(&g.clone().into(), 97, Some(6), None)),
        k.tulis_png("b.png", &g.into()),
        k.tulis_png("c.png", &alfa.into()),
    ];
    for p in &berkas {
        for format in [FormatKeluaran::SamaDenganMasukan, FormatKeluaran::Jpeg, FormatKeluaran::WebP] {
            let o = Opsi { mode: ModeKompresi::Visual, format, ..k.opsi() };
            let h = kompres(p, &o);
            let v = h.visual.expect("info visual");
            assert!(v.skor >= visual::SKOR_TARGET, "{} {format:?}: {v:?}", p.display());
            let jpeg_ke_jpeg = p.extension().unwrap() == "jpg" && format != FormatKeluaran::WebP;
            if jpeg_ke_jpeg || format != FormatKeluaran::Jpeg {
                let l = kompres(p, &Opsi { mode: ModeKompresi::Kualitas, lossless: true, format, ..k.opsi() });
                assert!(h.ukuran_hasil <= l.ukuran_hasil, "{} {format:?}", p.display());
            }
        }
    }
}

#[test]
fn visual_gambar_besar_lewat_sampel_dan_resize() {
    let k = Kotak::baru();
    let p = k.tulis("besar.jpg", &jpeg(&gambar(2000, 1500).into(), 97, None, None));
    let o = Opsi { mode: ModeKompresi::Visual, ..k.opsi() };
    let h = kompres(&p, &o);
    assert!(h.visual.unwrap().skor >= visual::SKOR_TARGET);
    assert!(h.ukuran_hasil < h.ukuran_asli);
    let o = Opsi { resize: Some(OpsiResize { mode: Resize::SisiPanjang(800), jangan_perbesar: true }), ..o };
    for format in [FormatKeluaran::SamaDenganMasukan, FormatKeluaran::WebP] {
        let h = kompres(&p, &Opsi { format, ..o.clone() });
        assert_eq!(h.dimensi_hasil, Some((800, 600)));
        assert!(h.visual.unwrap().skor >= visual::SKOR_TARGET);
    }
}

#[test]
fn transparansi_menjadi_putih_di_jpeg() {
    let k = Kotak::baru();
    // Piksel transparan menyimpan merah tersembunyi: tidak boleh muncul.
    let g = RgbaImage::from_pixel(64, 64, image::Rgba([255, 0, 0, 0]));
    let p = k.tulis_png("t.png", &g.into());
    let h = kompres(&p, &Opsi { format: FormatKeluaran::Jpeg, ..k.opsi() });
    assert!(buka(&h.jalur_hasil).into_rgb8().pixels().all(|p| p.0.iter().all(|c| *c > 250)));
}

#[test]
fn tulis_dan_baca_png_16_bit() {
    let k = Kotak::baru();
    let g: DynamicImage = DynamicImage::from(gambar(80, 60)).into_rgb16().into();
    let mut b = Vec::new();
    g.write_to(&mut Cursor::new(&mut b), ImageFormat::Png).unwrap();
    let p = k.tulis("16.png", &b);
    for format in [FormatKeluaran::SamaDenganMasukan, FormatKeluaran::Jpeg] {
        assert!(kompres(&p, &Opsi { mode: ModeKompresi::Visual, format, ..k.opsi() }).visual.unwrap().skor >= visual::SKOR_TARGET);
    }
}

fn orientasi(p: &Path) -> image::metadata::Orientation {
    use image::ImageDecoder;
    ImageReader::open(p).unwrap().with_guessed_format().unwrap().into_decoder().unwrap().orientation().unwrap()
}

#[test]
fn foto_diluruskan_sekali_saja_di_format_lain() {
    let k = Kotak::baru();
    let p = k.tulis("hp.jpg", &jpeg(&gambar(300, 200).into(), 95, Some(6), None));
    let mut tegak = buka(&p);
    tegak.apply_orientation(image::metadata::Orientation::Rotate90);
    for format in [FormatKeluaran::Tiff, FormatKeluaran::Png, FormatKeluaran::WebP] {
        for metadata in [true, false] {
            let o = Opsi { format, pertahankan_metadata: metadata, lossless: true, ..k.opsi() };
            let h = kompres(&p, &o);
            // Piksel sudah tegak, jadi tag rotasi tidak boleh tersisa.
            assert_eq!(orientasi(&h.jalur_hasil), image::metadata::Orientation::NoTransforms, "{format:?} {metadata}");
            assert_eq!(buka(&h.jalur_hasil).into_rgb8(), tegak.to_rgb8(), "{format:?} {metadata}");
        }
    }
}

#[test]
fn webp_lossless_tetap_lossless_saat_diresize() {
    let k = Kotak::baru();
    let p = k.tulis_png("a.png", &gambar(500, 400).into());
    let resize = Some(OpsiResize { mode: Resize::SisiPanjang(250), jangan_perbesar: false });
    let o = Opsi { resize, lossless: true, ..k.opsi() };
    let acuan = buka(&kompres(&p, &Opsi { format: FormatKeluaran::Png, ..o.clone() }).jalur_hasil).into_rgb8();
    let webp = Opsi { format: FormatKeluaran::WebP, ..o };
    assert_eq!(buka(&kompres(&p, &webp).jalur_hasil).into_rgb8(), acuan);
    // Mode visual: klaim "lossless" harus benar, dan skornya terhadap piksel asli.
    let h = kompres(&p, &Opsi { lossless: false, mode: ModeKompresi::Visual, ..webp });
    if h.visual.unwrap().kualitas.is_none() {
        assert_eq!(buka(&h.jalur_hasil).into_rgb8(), acuan);
    }
}

/// Dua bingkai: yang pertama polos, yang kedua penuh detail.
fn bingkai() -> [RgbaImage; 2] {
    [RgbaImage::from_pixel(160, 120, image::Rgba([240, 240, 240, 255])), DynamicImage::from(gambar(160, 120)).into_rgba8()]
}

#[test]
fn animasi_png_bertahan_dan_kehilangannya_diberitahukan() {
    let k = Kotak::baru();
    let mut b = Vec::new();
    let mut e = png::Encoder::new(&mut b, 160, 120);
    e.set_color(png::ColorType::Rgba);
    e.set_animated(2, 0).unwrap();
    let mut w = e.write_header().unwrap();
    bingkai().iter().for_each(|f| w.write_image_data(f.as_raw()).unwrap());
    w.finish().unwrap();
    let p = k.tulis("a.png", &b);
    let hitung = |p: &Path| {
        let d = png::Decoder::new(std::io::BufReader::new(fs::File::open(p).unwrap())).read_info().unwrap();
        d.info().animation_control().map_or(1, |a| a.num_frames)
    };
    for mode in [ModeKompresi::Visual, ModeKompresi::Kualitas] {
        for zopfli in [false, true] {
            let h = kompres(&p, &Opsi { mode, png_zopfli: zopfli, ..k.opsi() });
            assert_eq!(hitung(&h.jalur_hasil), 2, "{mode:?} zopfli={zopfli}");
            assert!(h.peringatan.is_empty());
        }
    }
    let h = kompres(&p, &Opsi { format: FormatKeluaran::Jpeg, ..k.opsi() });
    assert_eq!(h.peringatan, [pesan::ANIMASI_HILANG]);
}

#[test]
fn animasi_webp_di_mode_visual_tidak_dinilai_dari_bingkai_pertama() {
    let k = Kotak::baru();
    let mut c = webp::WebPConfig::new().unwrap();
    c.quality = 95.0;
    let f = bingkai();
    let mut e = webp::AnimEncoder::new(160, 120, &c);
    f.iter().enumerate().for_each(|(i, f)| e.add_frame(webp::AnimFrame::from_rgba(f.as_raw(), 160, 120, i as i32 * 100)));
    let p = k.tulis("a.webp", &e.encode());
    let baca = |p: &Path| {
        let b = fs::read(p).unwrap();
        let a = webp::AnimDecoder::new(&b).decode().unwrap();
        a.into_iter().map(|f| f.get_image().to_vec()).collect::<Vec<_>>()
    };
    let asli = baca(&p);
    let h = kompres(&p, &Opsi { mode: ModeKompresi::Visual, ..k.opsi() });
    assert_eq!(asli.len(), 2);
    assert_eq!(baca(&h.jalur_hasil), asli, "semua bingkai identik");
    let resize = Some(OpsiResize { mode: Resize::SisiPanjang(80), jangan_perbesar: false });
    let h = kompres(&p, &Opsi { mode: ModeKompresi::Visual, resize, ..k.opsi() });
    assert_eq!((baca(&h.jalur_hasil).len(), h.dimensi_hasil, h.visual), (2, Some((80, 60)), None));
}

fn icc(p: &Path) -> Option<Vec<u8>> {
    use image::ImageDecoder;
    ImageReader::open(p).unwrap().with_guessed_format().unwrap().into_decoder().unwrap().icc_profile().unwrap()
}

#[test]
fn profil_warna_bertahan_tanpa_metadata_dan_dibuang_bila_tak_cocok() {
    let k = Kotak::baru();
    let profil = |ruang: &[u8; 4]| {
        let mut v: Vec<u8> = (0..400u32).map(|i| (i % 200) as u8).collect();
        v[16..20].copy_from_slice(ruang);
        v
    };
    let p = k.tulis("p3.jpg", &jpeg(&gambar(200, 150).into(), 95, None, Some(profil(b"RGB "))));
    for mode in [ModeKompresi::Kualitas, ModeKompresi::Visual] {
        for format in [FormatKeluaran::SamaDenganMasukan, FormatKeluaran::Png, FormatKeluaran::WebP] {
            let h = kompres(&p, &Opsi { mode, format, pertahankan_metadata: false, ..k.opsi() });
            assert_eq!(icc(&h.jalur_hasil), Some(profil(b"RGB ")), "{mode:?} {format:?}");
        }
    }
    // Profil CMYK pada piksel RGB merusak warna: harus dibuang saat disiapkan.
    let p = k.tulis("cmyk.jpg", &jpeg(&gambar(200, 150).into(), 95, None, Some(profil(b"CMYK"))));
    let resize = Some(OpsiResize { mode: Resize::SisiPanjang(100), jangan_perbesar: false });
    assert_eq!(icc(&kompres(&p, &Opsi { resize, ..k.opsi() }).jalur_hasil), None);
}

#[test]
fn exif_raksasa_tidak_merusak_jpeg() {
    let k = Kotak::baru();
    let mut exif = exif_orientasi(1);
    exif.resize(90_000, 0);
    let g = gambar(120, 90);
    let mut b = Vec::new();
    let mut e = image::codecs::png::PngEncoder::new(&mut b);
    e.set_exif_metadata(exif).unwrap();
    e.write_image(g.as_raw(), 120, 90, image::ExtendedColorType::Rgb8).unwrap();
    let h = kompres(&k.tulis("a.png", &b), &Opsi { format: FormatKeluaran::Jpeg, ..k.opsi() });
    assert_eq!(buka(&h.jalur_hasil).width(), 120);
}

#[test]
fn ukuran_ekstrem_menjadi_galat_atau_hasil_bukan_panic() {
    let k = Kotak::baru();
    let pita = k.tulis_png("pita.png", &gambar(3000, 2).into());
    let resize = |l| Some(OpsiResize { mode: Resize::SisiPanjang(l), jangan_perbesar: false });
    for format in [FormatKeluaran::WebP, FormatKeluaran::Jpeg, FormatKeluaran::Png] {
        let h = kompres(&pita, &Opsi { format, resize: resize(100), ..k.opsi() });
        assert_eq!(h.dimensi_hasil, Some((100, 1)), "{format:?}");
    }
    let o = Opsi { format: FormatKeluaran::WebP, resize: resize(17_000), ..k.opsi() };
    assert!(kompres_satu(&pita, &o).unwrap_err().0.contains("16383"));
    for (l, t) in [(1, 1), (3, 200), (2000, 5)] {
        let p = k.tulis_png("kecil.png", &gambar(l, t).into());
        for format in [FormatKeluaran::WebP, FormatKeluaran::Jpeg, FormatKeluaran::Png] {
            let h = kompres(&p, &Opsi { format, mode: ModeKompresi::Visual, ..k.opsi() });
            assert_eq!(h.dimensi_hasil, Some((l, t)), "{l}x{t} {format:?}");
        }
    }
}

#[test]
fn pembatalan_menghentikan_langkah_panjang() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let k = Kotak::baru();
    // Derau acak: Zopfli pada gambar ini memakan jauh lebih dari satu detik.
    let mut x = 7u32;
    let g = RgbImage::from_fn(1400, 1000, |_, _| {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        image::Rgb([(x >> 24) as u8 & 0x3F, (x >> 16) as u8 & 0x1F, 9])
    });
    let p = k.tulis_png("a.png", &g.into());
    let o = Opsi { png_zopfli: true, lossless: true, ..k.opsi() };
    let batal = AtomicBool::new(false);
    let (hasil, lama) = std::thread::scope(|s| {
        s.spawn(|| {
            // Dulu 4 detik: di runner CI yang cepat Zopfli kadang sudah selesai
            // (4,02 dtk) sebelum tombol batal. Batal lebih awal tetap menguji hal
            // yang sama: langkah panjang tidak boleh berjalan sampai habis.
            std::thread::sleep(std::time::Duration::from_secs(1));
            batal.store(true, Ordering::Relaxed);
        });
        let t = std::time::Instant::now();
        (kompres_banyak(std::slice::from_ref(&p), &o, &batal, |_, _| {}), t.elapsed())
    });
    assert!(matches!(hasil[0], HasilBatch::Dibatalkan), "{hasil:?} sesudah {lama:?}");
    assert!(lama.as_secs_f32() < 8.0, "{lama:?}");
    assert_eq!(fs::read_dir(k.0.path().join("keluar")).unwrap().count(), 0, "tidak ada sisa berkas");
}
