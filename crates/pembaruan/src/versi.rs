//! Perbandingan versi gaya semver yang longgar.
//!
//! Aturan:
//! - awalan `v`/`V` dibuang (`v1.2.0` = `1.2.0`);
//! - metadata build setelah `+` diabaikan (`1.2.0+abc` = `1.2.0`);
//! - bagian angka dibandingkan sebagai bilangan (`1.10.0 > 1.9.0`), bagian yang
//!   kurang dianggap nol (`1.2` = `1.2.0`);
//! - akhiran pra-rilis setelah `-` membuat versi lebih rendah daripada versi
//!   tanpa akhiran (`1.0.0-beta.2 < 1.0.0`); antar akhiran dibandingkan per
//!   pengenal seperti semver (angka secara numerik, angka < teks, yang lebih
//!   pendek lebih rendah): `alpha < alpha.1 < beta < beta.2 < beta.11 < rc.1`.

use std::cmp::Ordering;
use std::fmt;

#[derive(Debug, Clone)]
pub struct Versi {
    angka: Vec<u64>,
    pra: Vec<String>,
    teks: String,
}

impl Versi {
    /// Mengurai versi; `None` bila bukan versi yang dikenali.
    pub fn urai(masukan: &str) -> Option<Versi> {
        let s = masukan.trim();
        let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
        let s = s.split('+').next().unwrap_or("");
        let (inti, pra) = match s.split_once('-') {
            Some((i, p)) => (i, Some(p)),
            None => (s, None),
        };
        if inti.is_empty() {
            return None;
        }
        let angka = inti
            .split('.')
            .map(|b| if b.is_empty() || !b.bytes().all(|c| c.is_ascii_digit()) { None } else { b.parse::<u64>().ok() })
            .collect::<Option<Vec<u64>>>()?;
        let pra = match pra {
            None => Vec::new(),
            Some(p) => {
                let bagian: Vec<String> = p.split('.').map(str::to_owned).collect();
                if bagian.iter().any(|b| b.is_empty()) {
                    return None;
                }
                bagian
            }
        };
        Some(Versi { angka, pra, teks: s.to_owned() })
    }

    /// Versi ini memakai akhiran pra-rilis (`-beta`, `-rc.1`, ...).
    pub fn pra_rilis(&self) -> bool {
        !self.pra.is_empty()
    }
}

impl fmt::Display for Versi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.teks)
    }
}

fn banding_pengenal(a: &str, b: &str) -> Ordering {
    let angka_a = a.bytes().all(|c| c.is_ascii_digit());
    let angka_b = b.bytes().all(|c| c.is_ascii_digit());
    match (angka_a, angka_b) {
        // Bandingkan angka tanpa batas panjang: buang nol depan, lalu panjang, lalu leksikal.
        (true, true) => {
            let a = a.trim_start_matches('0');
            let b = b.trim_start_matches('0');
            a.len().cmp(&b.len()).then_with(|| a.cmp(b))
        }
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()),
    }
}

impl Ord for Versi {
    fn cmp(&self, lain: &Self) -> Ordering {
        let n = self.angka.len().max(lain.angka.len());
        for i in 0..n {
            let a = self.angka.get(i).copied().unwrap_or(0);
            let b = lain.angka.get(i).copied().unwrap_or(0);
            match a.cmp(&b) {
                Ordering::Equal => {}
                o => return o,
            }
        }
        match (self.pra.is_empty(), lain.pra.is_empty()) {
            (true, true) => return Ordering::Equal,
            (true, false) => return Ordering::Greater,
            (false, true) => return Ordering::Less,
            (false, false) => {}
        }
        for (a, b) in self.pra.iter().zip(&lain.pra) {
            match banding_pengenal(a, b) {
                Ordering::Equal => {}
                o => return o,
            }
        }
        self.pra.len().cmp(&lain.pra.len())
    }
}

impl PartialOrd for Versi {
    fn partial_cmp(&self, lain: &Self) -> Option<Ordering> {
        Some(self.cmp(lain))
    }
}

impl PartialEq for Versi {
    fn eq(&self, lain: &Self) -> bool {
        self.cmp(lain) == Ordering::Equal
    }
}

impl Eq for Versi {}

/// Bandingkan dua string versi. `None` bila salah satunya tidak bisa diurai.
pub fn banding_versi(a: &str, b: &str) -> Option<Ordering> {
    Some(Versi::urai(a)?.cmp(&Versi::urai(b)?))
}

#[cfg(test)]
mod uji {
    use super::*;

    fn v(s: &str) -> Versi {
        Versi::urai(s).unwrap_or_else(|| panic!("gagal mengurai {s}"))
    }

    #[test]
    fn angka_dibanding_numerik() {
        assert!(v("1.10.0") > v("1.9.0"));
        assert!(v("0.2.0") > v("0.1.9"));
        assert!(v("2.0.0") > v("1.99.99"));
        assert!(v("0.1.10") > v("0.1.2"));
    }

    #[test]
    fn awalan_v_dan_build_diabaikan() {
        assert_eq!(v("v1.2.3"), v("1.2.3"));
        assert_eq!(v("V1.2.3"), v("1.2.3"));
        assert_eq!(v("1.2.3+abc.5"), v("1.2.3"));
        assert_eq!(v(" v1.2.3+x "), v("1.2.3"));
    }

    #[test]
    fn bagian_kurang_dianggap_nol() {
        assert_eq!(v("1.2"), v("1.2.0"));
        assert_eq!(v("1"), v("1.0.0"));
        assert!(v("1.2.0.1") > v("1.2"));
    }

    #[test]
    fn pra_rilis_lebih_rendah() {
        assert!(v("1.0.0-beta") < v("1.0.0"));
        assert!(v("1.0.0-rc.1") < v("1.0.0"));
        assert!(v("1.0.0-rc.1") > v("0.9.9"));
        let urut = ["1.0.0-alpha", "1.0.0-alpha.1", "1.0.0-alpha.beta", "1.0.0-beta", "1.0.0-beta.2", "1.0.0-beta.11", "1.0.0-rc.1", "1.0.0"];
        for pasangan in urut.windows(2) {
            assert!(v(pasangan[0]) < v(pasangan[1]), "{} < {}", pasangan[0], pasangan[1]);
        }
        assert!(v("1.0.0-beta").pra_rilis());
        assert!(!v("1.0.0").pra_rilis());
    }

    #[test]
    fn tidak_valid() {
        for s in ["", "v", "abc", "1..2", "1.x", "1.2.", "1.0.0-", "1.0.0-a..b", "-1.0"] {
            assert!(Versi::urai(s).is_none(), "{s} seharusnya tidak valid");
        }
        assert_eq!(banding_versi("1.0", "nightly"), None);
        assert_eq!(banding_versi("1.0.1", "v1.0.0"), Some(Ordering::Greater));
    }
}
