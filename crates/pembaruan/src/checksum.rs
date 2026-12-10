//! SHA256SUMS.txt dan verifikasi berkas unduhan.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::Galat;

/// Mengurai isi SHA256SUMS.txt (format `sha256sum`: `<hex>  <nama>` atau
/// `<hex> *<nama>`). Baris yang tidak sah dilewati. Hash dikembalikan dalam
/// huruf kecil.
pub fn urai_sha256sums(isi: &str) -> Vec<(String, String)> {
    let isi = isi.strip_prefix('\u{feff}').unwrap_or(isi);
    isi.lines()
        .filter_map(|baris| {
            let baris = baris.trim();
            if baris.is_empty() || baris.starts_with('#') {
                return None;
            }
            let (hash, sisa) = baris.split_once(char::is_whitespace)?;
            if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
                return None;
            }
            let sisa = sisa.trim_start();
            let nama = sisa.strip_prefix('*').unwrap_or(sisa).trim_end();
            if nama.is_empty() {
                return None;
            }
            Some((hash.to_ascii_lowercase(), nama.to_owned()))
        })
        .collect()
}

/// Hash SHA-256 untuk `nama_berkas` dari isi SHA256SUMS.txt. Nama
/// dibandingkan tanpa membedakan huruf besar/kecil (nama berkas Windows).
/// `None` bila tidak ada, atau bila ada beberapa entri yang saling bertentangan.
pub fn cari_checksum(isi: &str, nama_berkas: &str) -> Option<String> {
    let mut hasil: Option<String> = None;
    for (hash, nama) in urai_sha256sums(isi) {
        if nama.eq_ignore_ascii_case(nama_berkas) {
            match &hasil {
                Some(h) if *h != hash => return None,
                _ => hasil = Some(hash),
            }
        }
    }
    hasil
}

/// SHA-256 sebuah berkas, heksadesimal huruf kecil.
pub fn sha256_berkas(jalur: &Path) -> io::Result<String> {
    let mut berkas = File::open(jalur)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = berkas.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(ke_hex(&hasher.finalize()))
}

pub(crate) fn ke_hex(bita: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bita.len() * 2);
    for b in bita {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0xf) as usize] as char);
    }
    s
}

/// Cocokkan SHA-256 berkas dengan hash yang diharapkan. Bila tidak cocok
/// (atau berkas tidak bisa dibaca), berkas **dihapus** dan galat dikembalikan,
/// supaya berkas yang tidak terverifikasi tidak pernah tertinggal untuk dijalankan.
pub fn verifikasi_berkas(jalur: &Path, hash_harap: &str) -> Result<(), Galat> {
    let dapat = match sha256_berkas(jalur) {
        Ok(h) => h,
        Err(e) => {
            let _ = std::fs::remove_file(jalur);
            return Err(Galat::Io(format!("Cannot read {}: {e}", jalur.display())));
        }
    };
    if dapat.eq_ignore_ascii_case(hash_harap.trim()) {
        Ok(())
    } else {
        let _ = std::fs::remove_file(jalur);
        Err(Galat::ChecksumBeda { harap: hash_harap.trim().to_ascii_lowercase(), dapat })
    }
}

#[cfg(test)]
mod uji {
    use super::*;

    const H1: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    const H2: &str = "2CF24DBA5FB0A30E26E83B2AC5B9E29E1B161E5C1FA7425E73043362938B9824";

    #[test]
    fn urai_format_sha256sum() {
        let isi = format!(
            "\u{feff}{H1}  Imagres.exe\r\n{H2} *Imagres-0.2.0-Setup.exe\r\n\r\n# komentar\nbukan-hash  x.exe\n{}  pendek.exe\n",
            &H1[..10]
        );
        let hasil = urai_sha256sums(&isi);
        assert_eq!(
            hasil,
            vec![
                (H1.to_owned(), "Imagres.exe".to_owned()),
                (H2.to_ascii_lowercase(), "Imagres-0.2.0-Setup.exe".to_owned()),
            ]
        );
    }

    #[test]
    fn cari_nama() {
        let isi = format!("{H1}  Imagres.exe\n{H2}  Imagres-0.2.0-Setup.exe\n");
        assert_eq!(cari_checksum(&isi, "imagres-0.2.0-setup.exe").as_deref(), Some(&*H2.to_ascii_lowercase()));
        assert_eq!(cari_checksum(&isi, "Imagres-0.3.0-Setup.exe"), None);
        // Entri ganda yang bertentangan: tolak.
        let ganda = format!("{H1}  a.exe\n{H2}  a.exe\n");
        assert_eq!(cari_checksum(&ganda, "a.exe"), None);
        let ganda_sama = format!("{H1}  a.exe\n{H1}  A.EXE\n");
        assert_eq!(cari_checksum(&ganda_sama, "a.exe").as_deref(), Some(H1));
    }

    #[test]
    fn hash_berkas_benar() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("hello.txt");
        std::fs::write(&p, b"hello").unwrap();
        assert_eq!(sha256_berkas(&p).unwrap(), H2.to_ascii_lowercase());
        verifikasi_berkas(&p, H2).unwrap();
        assert!(p.exists());
    }

    #[test]
    fn berkas_tidak_cocok_dihapus() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("Imagres-0.2.0-Setup.exe");
        std::fs::write(&p, b"bukan installer asli").unwrap();
        match verifikasi_berkas(&p, H1) {
            Err(Galat::ChecksumBeda { harap, dapat }) => {
                assert_eq!(harap, H1);
                assert_ne!(dapat, H1);
            }
            lain => panic!("seharusnya ChecksumBeda, dapat {lain:?}"),
        }
        assert!(!p.exists(), "berkas yang gagal verifikasi harus dihapus");
    }
}
