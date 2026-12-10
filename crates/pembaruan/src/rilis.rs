//! Memilih rilis pembaruan dari JSON daftar rilis GitHub, tanpa jaringan.

use serde::Deserialize;

use crate::versi::Versi;
use crate::Galat;

/// Satu berkas yang dilampirkan pada rilis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aset {
    pub nama: String,
    /// URL unduhan langsung (`browser_download_url`).
    pub url: String,
    /// Ukuran dalam bita menurut GitHub.
    pub ukuran: u64,
}

/// Rilis yang lebih baru daripada versi yang sedang berjalan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rilis {
    /// Versi tanpa awalan `v`, mis. `0.2.0`.
    pub versi: String,
    /// Nama tag apa adanya, mis. `v0.2.0`.
    pub tag: String,
    /// Judul rilis (jatuh ke tag bila kosong).
    pub judul: String,
    /// Catatan rilis (Markdown), boleh kosong.
    pub catatan: String,
    pub prarilis: bool,
    /// Halaman rilis di GitHub.
    pub url_halaman: String,
    /// `Imagres-<versi>-Setup.exe`, bila dilampirkan.
    pub aset_installer: Option<Aset>,
    /// `SHA256SUMS.txt`, bila dilampirkan.
    pub aset_sha256sums: Option<Aset>,
}

/// Nama berkas installer untuk sebuah versi (sama dengan keluaran installer/imagres.iss).
pub fn nama_installer(versi: &str) -> String {
    format!("Imagres-{versi}-Setup.exe")
}

/// Nama berkas daftar checksum pada setiap rilis.
pub const NAMA_SHA256SUMS: &str = "SHA256SUMS.txt";

#[derive(Deserialize)]
struct RilisGh {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<AsetGh>,
}

#[derive(Deserialize)]
struct AsetGh {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

fn cari_aset(aset: &[AsetGh], nama: &str) -> Option<Aset> {
    aset.iter()
        .find(|a| a.name == nama)
        .or_else(|| aset.iter().find(|a| a.name.eq_ignore_ascii_case(nama)))
        .map(|a| Aset { nama: a.name.clone(), url: a.browser_download_url.clone(), ukuran: a.size })
}

/// Dari JSON `GET /repos/{owner}/{repo}/releases`, pilih rilis dengan versi
/// tertinggi yang **lebih baru** daripada `versi_sekarang`.
///
/// Draf selalu dilewati; rilis bertanda pre-release dilewati kecuali
/// `ikut_prarilis`. Tag yang bukan versi dilewati. `Ok(None)` berarti sudah
/// terbaru.
pub fn pilih_rilis(json_rilis: &str, versi_sekarang: &str, ikut_prarilis: bool) -> Result<Option<Rilis>, Galat> {
    let sekarang = Versi::urai(versi_sekarang).ok_or_else(|| Galat::VersiTidakValid(versi_sekarang.to_owned()))?;
    let daftar: Vec<RilisGh> =
        serde_json::from_str(json_rilis).map_err(|e| Galat::Respons(format!("Unexpected GitHub response: {e}")))?;

    let terbaik = daftar
        .into_iter()
        .filter(|r| !r.draft && (ikut_prarilis || !r.prerelease))
        .filter_map(|r| Versi::urai(&r.tag_name).map(|v| (v, r)))
        .filter(|(v, _)| *v > sekarang)
        .max_by(|(a, _), (b, _)| a.cmp(b));

    Ok(terbaik.map(|(v, r)| {
        let versi = v.to_string();
        let judul = r.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| r.tag_name.clone());
        Rilis {
            aset_installer: cari_aset(&r.assets, &nama_installer(&versi)),
            aset_sha256sums: cari_aset(&r.assets, NAMA_SHA256SUMS),
            versi,
            tag: r.tag_name,
            judul,
            catatan: r.body.unwrap_or_default(),
            prarilis: r.prerelease,
            url_halaman: r.html_url,
        }
    }))
}

#[cfg(test)]
mod uji {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/data/rilis.json");

    #[test]
    fn pilih_terbaru_dengan_prarilis() {
        let r = pilih_rilis(FIXTURE, "0.1.0", true).unwrap().expect("ada pembaruan");
        // v0.10.0 lebih baru daripada v0.9.0 (numerik), draf v9.0.0 dilewati.
        assert_eq!(r.versi, "0.10.0");
        assert_eq!(r.tag, "v0.10.0");
        assert_eq!(r.judul, "Imagres 0.10.0");
        assert!(r.prarilis);
        assert_eq!(r.url_halaman, "https://github.com/Cyserrex/Imagres/releases/tag/v0.10.0");
        assert!(r.catatan.contains("Faster"));
        let inst = r.aset_installer.expect("installer");
        assert_eq!(inst.nama, "Imagres-0.10.0-Setup.exe");
        assert_eq!(inst.ukuran, 9_000_000);
        assert!(inst.url.ends_with("/v0.10.0/Imagres-0.10.0-Setup.exe"));
        assert_eq!(r.aset_sha256sums.expect("sums").nama, "SHA256SUMS.txt");
    }

    #[test]
    fn tanpa_prarilis_hanya_stabil() {
        let r = pilih_rilis(FIXTURE, "0.1.0", false).unwrap().expect("ada rilis stabil");
        assert_eq!(r.versi, "0.3.0");
        assert!(!r.prarilis);
        // Rilis tanpa installer tetap dilaporkan; pemanggil memutuskan.
        assert!(r.aset_installer.is_none());
        // Judul kosong jatuh ke tag.
        assert_eq!(r.judul, "v0.3.0");
    }

    #[test]
    fn sudah_terbaru() {
        assert_eq!(pilih_rilis(FIXTURE, "0.10.0", true).unwrap(), None);
        assert_eq!(pilih_rilis(FIXTURE, "v0.10.0+lokal", true).unwrap(), None);
        assert_eq!(pilih_rilis(FIXTURE, "1.0.0", true).unwrap(), None);
        assert_eq!(pilih_rilis("[]", "0.1.0", true).unwrap(), None);
    }

    #[test]
    fn rilis_stabil_mengalahkan_prarilis_versi_sama() {
        let json = r#"[
            {"tag_name":"v1.0.0-rc.1","prerelease":true,"draft":false,"html_url":"a","assets":[]},
            {"tag_name":"v1.0.0","prerelease":false,"draft":false,"html_url":"b","assets":[]}
        ]"#;
        let r = pilih_rilis(json, "0.9.0", true).unwrap().unwrap();
        assert_eq!(r.tag, "v1.0.0");
        let r = pilih_rilis(json, "1.0.0-beta", true).unwrap().unwrap();
        assert_eq!(r.tag, "v1.0.0");
    }

    #[test]
    fn galat_masukan() {
        assert!(matches!(pilih_rilis(FIXTURE, "bukan versi", true), Err(Galat::VersiTidakValid(_))));
        assert!(matches!(pilih_rilis("{\"message\":\"API rate limit exceeded\"}", "0.1.0", true), Err(Galat::Respons(_))));
    }
}
