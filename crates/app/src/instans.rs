//! Instans tunggal lewat named pipe.
//!
//! Menu klik kanan Explorer menjalankan satu proses PER berkas terpilih. Proses
//! pertama menjadi instans utama dan mendengarkan; proses berikutnya mengirim
//! daftar berkasnya lalu keluar, sehingga semuanya terkumpul di satu jendela.
//! Pemeriksaan ini harus jalan sebelum UI dibuat supaya proses kedua ringan.

use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use interprocess::local_socket::{prelude::*, GenericNamespaced, Listener, ListenerOptions, Stream};
use serde::{Deserialize, Serialize};

/// Batas isi satu pesan (perlindungan terhadap pengirim yang tidak wajar).
const MAKS_PESAN: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Permintaan {
    /// Langsung kompres dengan pengaturan tersimpan ("Compress now").
    pub kompres: bool,
    /// Jalur absolut: instans penerima punya folder kerja sendiri.
    pub jalur: Vec<PathBuf>,
}

/// Argumen baris perintah: `[--compress] <berkas/folder>...`.
pub fn urai_argumen(argumen: impl Iterator<Item = OsString>) -> Permintaan {
    let mut p = Permintaan::default();
    let mut hanya_jalur = false;
    for a in argumen {
        if !hanya_jalur && a == "--compress" {
            p.kompres = true;
        } else if !hanya_jalur && a == "--" {
            hanya_jalur = true;
        } else if !a.is_empty() {
            let jalur = PathBuf::from(a);
            p.jalur.push(std::path::absolute(&jalur).unwrap_or(jalur));
        }
    }
    p
}

/// Nama pipe per pengguna. `IMAGRES_INSTANS` menggantinya (dipakai uji, supaya
/// tidak menyentuh Imagres pengguna yang sedang berjalan).
pub fn nama_bawaan() -> String {
    if let Ok(n) = std::env::var("IMAGRES_INSTANS") {
        return n;
    }
    let pengguna: String = std::env::var("USERNAME")
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("imagres-{pengguna}")
}

pub enum Peran {
    /// Instans utama: permintaan dari proses lain masuk ke saluran ini.
    Utama(Receiver<Permintaan>),
    /// Permintaan sudah diterima instans utama: proses ini boleh keluar.
    Terkirim,
    /// Pipe tidak bisa dipakai: jalan sendiri tanpa instans tunggal.
    Mandiri,
}

pub fn ambil_peran(nama: &str, permintaan: &Permintaan) -> Peran {
    // Beberapa proses bisa mulai bersamaan: yang kalah membuat pipe mencoba mengirim.
    for coba in 0..40 {
        match buat_pendengar(nama) {
            Ok(l) => return Peran::Utama(dengarkan(l)),
            Err(_) => {
                if kirim(nama, permintaan).is_ok() {
                    return Peran::Terkirim;
                }
            }
        }
        if coba < 39 {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    Peran::Mandiri
}

fn buat_pendengar(nama: &str) -> io::Result<Listener> {
    ListenerOptions::new().name(nama.to_ns_name::<GenericNamespaced>()?).create_sync()
}

fn dengarkan(pendengar: Listener) -> Receiver<Permintaan> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for s in pendengar.incoming().flatten() {
            if let Ok(p) = terima(s) {
                if tx.send(p).is_err() {
                    break;
                }
            }
        }
    });
    rx
}

fn terima(s: Stream) -> io::Result<Permintaan> {
    let mut r = BufReader::new(s);
    let mut baris = String::new();
    r.by_ref().take(MAKS_PESAN).read_line(&mut baris)?;
    let p: Permintaan = serde_json::from_str(baris.trim_end()).map_err(io::Error::other)?;
    // Jawaban sesudah pesan terurai: pengirim baru boleh keluar kalau kita benar-benar punya datanya.
    r.get_mut().write_all(b"ok\n")?;
    r.get_mut().flush()?;
    Ok(p)
}

fn kirim(nama: &str, p: &Permintaan) -> io::Result<()> {
    let mut s = Stream::connect(nama.to_ns_name::<GenericNamespaced>()?)?;
    izinkan_jendela_depan();
    let mut isi = serde_json::to_string(p).map_err(io::Error::other)?;
    isi.push('\n');
    s.write_all(isi.as_bytes())?;
    s.flush()?;
    let mut jawab = String::new();
    BufReader::new(s).take(16).read_line(&mut jawab)?;
    if jawab.trim_end() == "ok" {
        Ok(())
    } else {
        Err(io::Error::other("no acknowledgement"))
    }
}

/// Proses ini baru saja dijalankan pengguna, jadi berhak menaruh jendela di
/// depan; hak itu diteruskan ke instans utama (kalau tidak, Windows hanya
/// mengedipkan taskbar).
fn izinkan_jendela_depan() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
        AllowSetForegroundWindow(ASFW_ANY);
    }
}

#[cfg(test)]
mod uji {
    use super::*;

    fn nama_unik(x: &str) -> String {
        format!("imagres-uji-{}-{x}", std::process::id())
    }

    #[test]
    fn argumen_compress_dan_jalur_absolut() {
        let p = urai_argumen(["--compress", r"D:\a\1.jpg", "relatif.png"].iter().map(OsString::from));
        assert!(p.kompres);
        assert_eq!(p.jalur[0], PathBuf::from(r"D:\a\1.jpg"));
        assert!(p.jalur[1].is_absolute() && p.jalur[1].ends_with("relatif.png"));
        // Sesudah `--`, teks mirip opsi dianggap jalur.
        let q = urai_argumen(["--", "--compress"].iter().map(OsString::from));
        assert!(!q.kompres);
        assert_eq!(q.jalur.len(), 1);
    }

    #[test]
    fn proses_kedua_mengirim_ke_instans_utama() {
        let nama = nama_unik("kirim");
        let Peran::Utama(rx) = ambil_peran(&nama, &Permintaan::default()) else { panic!("harus utama") };
        let kiriman = Permintaan { kompres: true, jalur: vec![PathBuf::from(r"D:\foto\a b.jpg")] };
        assert!(matches!(ambil_peran(&nama, &kiriman), Peran::Terkirim));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), kiriman);
    }

    #[test]
    fn banyak_proses_serentak_tak_ada_yang_hilang() {
        // Meniru Explorer dengan 30 berkas terpilih: tepat satu utama, semua kiriman sampai.
        let nama = nama_unik("serentak");
        let untai: Vec<_> = (0..30)
            .map(|i| {
                let nama = nama.clone();
                std::thread::spawn(move || {
                    let p = Permintaan { kompres: true, jalur: vec![PathBuf::from(format!(r"D:\f\{i}.jpg"))] };
                    (i, ambil_peran(&nama, &p))
                })
            })
            .collect();
        let mut utama = Vec::new();
        let mut terkirim = 0;
        for u in untai {
            match u.join().unwrap() {
                (i, Peran::Utama(rx)) => utama.push((i, rx)),
                (_, Peran::Terkirim) => terkirim += 1,
                (i, Peran::Mandiri) => panic!("{i} tidak terhubung"),
            }
        }
        assert_eq!((utama.len(), terkirim), (1, 29));
        let (i_utama, rx) = &utama[0];
        let mut sampai: Vec<PathBuf> = Vec::new();
        while sampai.len() < 29 {
            sampai.extend(rx.recv_timeout(Duration::from_secs(5)).unwrap().jalur);
        }
        sampai.push(PathBuf::from(format!(r"D:\f\{i_utama}.jpg")));
        sampai.sort();
        sampai.dedup();
        assert_eq!(sampai.len(), 30);
    }

    #[test]
    fn pesan_rusak_tidak_mematikan_pendengar() {
        let nama = nama_unik("rusak");
        let Peran::Utama(rx) = ambil_peran(&nama, &Permintaan::default()) else { panic!("harus utama") };
        let mut s = Stream::connect(nama.as_str().to_ns_name::<GenericNamespaced>().unwrap()).unwrap();
        s.write_all(b"{bukan json\n").unwrap();
        drop(s);
        let baik = Permintaan { kompres: false, jalur: vec![PathBuf::from(r"D:\x.png")] };
        assert!(matches!(ambil_peran(&nama, &baik), Peran::Terkirim));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), baik);
    }
}
