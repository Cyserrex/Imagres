//! Pembaruan Imagres lewat GitHub Releases.
//!
//! Alur yang dipakai GUI:
//! 1. [`cek_pembaruan`] membaca daftar rilis repo dan mengembalikan rilis
//!    terbaru yang lebih baru daripada versi yang berjalan (atau `None`).
//! 2. [`unduh_installer`] mengunduh `Imagres-<versi>-Setup.exe` dan
//!    memverifikasi SHA-256-nya terhadap `SHA256SUMS.txt` rilis yang sama.
//!    Berkas yang tidak terverifikasi dihapus dan tidak pernah dikembalikan.
//! 3. [`jalankan_installer`] menjalankan installer (terlepas dari proses ini);
//!    GUI sebaiknya langsung keluar sesudahnya supaya installer bisa menimpa
//!    `Imagres.exe` tanpa harus meminta aplikasi ditutup.
//!
//! Semua fungsi memblokir; panggil dari thread latar, bukan thread UI.
//! Tidak ada data pribadi yang dikirim: hanya User-Agent `Imagres/<versi>`.

mod checksum;
mod rilis;
mod versi;

use std::fmt;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub use checksum::{cari_checksum, sha256_berkas, urai_sha256sums, verifikasi_berkas};
pub use rilis::{nama_installer, pilih_rilis, Aset, Rilis, NAMA_SHA256SUMS};
pub use versi::{banding_versi, Versi};

/// Endpoint daftar rilis (daftar, bukan `/latest`, supaya pre-release ikut terlihat).
pub const URL_DAFTAR_RILIS: &str = "https://api.github.com/repos/Cyserrex/Imagres/releases";

/// Batas ukuran installer yang mau diunduh.
const BATAS_INSTALLER: u64 = 512 * 1024 * 1024;
/// Batas ukuran SHA256SUMS.txt.
const BATAS_SHA256SUMS: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Galat {
    /// Gagal terhubung atau HTTP galat.
    Jaringan(String),
    /// Respons GitHub tidak sesuai harapan.
    Respons(String),
    /// Versi yang diberikan pemanggil tidak bisa diurai.
    VersiTidakValid(String),
    /// Rilis tidak melampirkan installer (nama berkas yang dicari).
    AsetTidakAda(String),
    /// SHA256SUMS.txt tidak ada atau tidak memuat installer (nama berkas).
    ChecksumTidakAda(String),
    /// Hash installer tidak cocok; berkas sudah dihapus.
    ChecksumBeda { harap: String, dapat: String },
    /// Galat berkas lokal.
    Io(String),
}

impl fmt::Display for Galat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Galat::Jaringan(p) => write!(f, "Network error: {p}"),
            Galat::Respons(p) => f.write_str(p),
            Galat::VersiTidakValid(v) => write!(f, "Invalid version: {v}"),
            Galat::AsetTidakAda(n) => write!(f, "The release has no installer ({n})"),
            Galat::ChecksumTidakAda(n) => write!(f, "No SHA-256 checksum published for {n}; the download was refused"),
            Galat::ChecksumBeda { harap, dapat } => write!(
                f,
                "The downloaded installer is corrupted or was tampered with (SHA-256 {dapat}, expected {harap}); it was deleted"
            ),
            Galat::Io(p) => f.write_str(p),
        }
    }
}

impl std::error::Error for Galat {}

fn user_agent() -> String {
    format!("Imagres/{}", env!("CARGO_PKG_VERSION"))
}

fn agen(batas_waktu: Duration) -> ureq::Agent {
    // TLS lewat SChannel Windows dengan trust store sistem (seperti browser), dan
    // proxy dari pengaturan Windows: updater tetap jalan di jaringan kantor yang
    // memakai proxy/inspeksi TLS. Tanpa kode C (aws-lc) yang harus dikompilasi.
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_global(Some(batas_waktu))
        .build()
        .into()
}

fn galat_ureq(e: ureq::Error) -> Galat {
    match e {
        ureq::Error::StatusCode(403) | ureq::Error::StatusCode(429) => {
            Galat::Jaringan("GitHub refused the request (rate limit?), try again later".to_owned())
        }
        ureq::Error::StatusCode(kode) => Galat::Jaringan(format!("HTTP {kode}")),
        lain => Galat::Jaringan(lain.to_string()),
    }
}

fn galat_io(konteks: &str, jalur: &Path, e: io::Error) -> Galat {
    Galat::Io(format!("{konteks} ({}): {e}", jalur.display()))
}

/// Cek apakah ada rilis yang lebih baru daripada `versi_sekarang`
/// (biasanya `env!("CARGO_PKG_VERSION")`). Selama Imagres 0.x semua rilis
/// adalah pre-release, jadi `ikut_prarilis` harus `true` agar ada yang terlihat.
pub fn cek_pembaruan(versi_sekarang: &str, ikut_prarilis: bool) -> Result<Option<Rilis>, Galat> {
    // Validasi dulu supaya versi salah tidak memakan permintaan jaringan.
    Versi::urai(versi_sekarang).ok_or_else(|| Galat::VersiTidakValid(versi_sekarang.to_owned()))?;
    let json = agen(Duration::from_secs(30))
        .get(URL_DAFTAR_RILIS)
        .query("per_page", "50")
        .header("User-Agent", &user_agent())
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(galat_ureq)?
        .body_mut()
        .read_to_string()
        .map_err(galat_ureq)?;
    pilih_rilis(&json, versi_sekarang, ikut_prarilis)
}

/// Folder unduhan bawaan: `%TEMP%\Imagres-pembaruan`.
pub fn folder_unduhan_bawaan() -> PathBuf {
    std::env::temp_dir().join("Imagres-pembaruan")
}

/// Nama aset harus nama berkas polos (tanpa folder) sebelum dipakai sebagai jalur.
fn nama_berkas_aman(nama: &str) -> bool {
    !nama.is_empty()
        && !nama.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !nama.chars().any(char::is_control)
        && nama != "."
        && nama != ".."
}

/// Unduh installer rilis ke `folder` dan verifikasi SHA-256-nya terhadap
/// `SHA256SUMS.txt` rilis tersebut. Mengembalikan jalur installer yang sudah
/// terverifikasi. Bila checksum tidak tersedia, unduhan ditolak sebelum
/// dimulai; bila hash tidak cocok, berkas dihapus dan galat dikembalikan.
pub fn unduh_installer(rilis: &Rilis, folder: &Path) -> Result<PathBuf, Galat> {
    let nama_harap = nama_installer(&rilis.versi);
    let installer = rilis.aset_installer.as_ref().ok_or_else(|| Galat::AsetTidakAda(nama_harap.clone()))?;
    let sums = rilis.aset_sha256sums.as_ref().ok_or_else(|| Galat::ChecksumTidakAda(installer.nama.clone()))?;
    if !nama_berkas_aman(&installer.nama) {
        return Err(Galat::Respons(format!("Unsafe asset name: {}", installer.nama)));
    }

    let ua = user_agent();
    let isi_sums = agen(Duration::from_secs(60))
        .get(&sums.url)
        .header("User-Agent", &ua)
        .call()
        .map_err(galat_ureq)?
        .body_mut()
        .with_config()
        .limit(BATAS_SHA256SUMS)
        .read_to_string()
        .map_err(galat_ureq)?;
    let hash = cari_checksum(&isi_sums, &installer.nama).ok_or_else(|| Galat::ChecksumTidakAda(installer.nama.clone()))?;

    fs::create_dir_all(folder).map_err(|e| galat_io("Cannot create the download folder", folder, e))?;
    let tujuan = folder.join(&installer.nama);
    let sementara = folder.join(format!("{}.part", installer.nama));

    let hasil = (|| {
        let respons = agen(Duration::from_secs(30 * 60))
            .get(&installer.url)
            .header("User-Agent", &ua)
            .call()
            .map_err(galat_ureq)?;
        let mut pembaca = respons.into_body().into_with_config().limit(BATAS_INSTALLER).reader();
        let mut berkas = File::create(&sementara).map_err(|e| galat_io("Cannot create file", &sementara, e))?;
        io::copy(&mut pembaca, &mut berkas).map_err(|e| Galat::Jaringan(format!("Download interrupted: {e}")))?;
        berkas.sync_all().map_err(|e| galat_io("Cannot write file", &sementara, e))?;
        drop(berkas);
        // Menghapus berkas sendiri bila hash tidak cocok.
        verifikasi_berkas(&sementara, &hash)
    })();
    if let Err(e) = hasil {
        let _ = fs::remove_file(&sementara);
        return Err(e);
    }

    if tujuan.exists() {
        fs::remove_file(&tujuan).map_err(|e| {
            let _ = fs::remove_file(&sementara);
            galat_io("Cannot replace the previous download", &tujuan, e)
        })?;
    }
    fs::rename(&sementara, &tujuan).map_err(|e| {
        let _ = fs::remove_file(&sementara);
        galat_io("Cannot rename the download", &tujuan, e)
    })?;
    Ok(tujuan)
}

/// Jalankan installer sebagai proses terlepas lalu kembali segera. Pemanggil
/// (GUI) memutuskan kapan, dan sebaiknya keluar sesudahnya. Installer
/// dijalankan dengan wizard biasa supaya pengguna masih bisa membatalkan.
pub fn jalankan_installer(jalur: &Path) -> Result<(), Galat> {
    let mut perintah = Command::new(jalur);
    if let Some(folder) = jalur.parent() {
        perintah.current_dir(folder);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        perintah.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    perintah
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| galat_io("Cannot start the installer", jalur, e))
}

#[cfg(test)]
mod uji {
    use super::*;

    fn rilis_contoh(installer: Option<Aset>, sums: Option<Aset>) -> Rilis {
        Rilis {
            versi: "0.2.0".into(),
            tag: "v0.2.0".into(),
            judul: "Imagres 0.2.0".into(),
            catatan: String::new(),
            prarilis: true,
            url_halaman: String::new(),
            aset_installer: installer,
            aset_sha256sums: sums,
        }
    }

    fn aset(nama: &str) -> Aset {
        // Alamat yang tidak bisa diresolusi: uji ini tidak boleh sampai ke jaringan.
        Aset { nama: nama.into(), url: "https://invalid.invalid/x".into(), ukuran: 1 }
    }

    #[test]
    fn tolak_tanpa_installer_atau_checksum() {
        let dir = tempfile::tempdir().unwrap();
        let r = rilis_contoh(None, Some(aset("SHA256SUMS.txt")));
        assert_eq!(unduh_installer(&r, dir.path()), Err(Galat::AsetTidakAda("Imagres-0.2.0-Setup.exe".into())));
        let r = rilis_contoh(Some(aset("Imagres-0.2.0-Setup.exe")), None);
        assert_eq!(unduh_installer(&r, dir.path()), Err(Galat::ChecksumTidakAda("Imagres-0.2.0-Setup.exe".into())));
        let r = rilis_contoh(Some(aset("..\\evil.exe")), Some(aset("SHA256SUMS.txt")));
        assert!(matches!(unduh_installer(&r, dir.path()), Err(Galat::Respons(_))));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn nama_aman() {
        assert!(nama_berkas_aman("Imagres-0.2.0-Setup.exe"));
        for n in ["", ".", "..", "a/b.exe", "a\\b.exe", "C:x.exe", "a\nb"] {
            assert!(!nama_berkas_aman(n), "{n:?}");
        }
    }

    #[test]
    fn user_agent_tanpa_data_pribadi() {
        assert_eq!(user_agent(), format!("Imagres/{}", env!("CARGO_PKG_VERSION")));
    }

    #[test]
    #[ignore = "butuh jaringan ke api.github.com"]
    fn cek_ke_github_sungguhan() {
        let hasil = cek_pembaruan("0.0.1", true).expect("API GitHub dapat diakses");
        if let Some(r) = hasil {
            assert!(Versi::urai(&r.versi).unwrap() > Versi::urai("0.0.1").unwrap());
        }
    }
}
