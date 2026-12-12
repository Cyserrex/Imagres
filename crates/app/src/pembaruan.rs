//! Jembatan ke pemeriksa pembaruan (crate `imagres_pembaruan`): cek rilis GitHub,
//! unduh installer, verifikasi SHA-256, jalankan installer. Semua fungsi memblok,
//! jadi panggil dari thread latar.

pub use imagres_pembaruan::{cek_pembaruan, jalankan_installer, unduh_installer, Rilis};

/// Catatan rilis GitHub (Markdown) menjadi teks biasa untuk dialog pembaruan,
/// yang tidak merender Markdown: judul tanpa `#`, butir jadi `•`, tanpa `**`
/// dan backtick, tautan `[teks](url)` jadi teksnya saja, komentar HTML dibuang.
/// URL polos (mis. tautan "Full Changelog") tetap utuh.
pub fn teks_catatan(md: &str) -> String {
    let md = md.replace("\r\n", "\n");
    let md = buang_komentar_html(&md);
    let mut keluar = String::with_capacity(md.len());
    for baris in md.lines() {
        let isi = baris.trim_start();
        let indentasi = &baris[..baris.len() - isi.len()];
        let teks = if let Some(judul) = judul_markdown(isi) {
            judul.to_owned()
        } else if let Some(butir) = ["- ", "* ", "+ "].iter().find_map(|a| isi.strip_prefix(a)) {
            format!("{indentasi}\u{2022} {butir}")
        } else {
            baris.to_owned()
        };
        keluar.push_str(&sebaris(&teks));
        keluar.push('\n');
    }
    // Paling banyak satu baris kosong berturut-turut.
    while keluar.contains("\n\n\n") {
        keluar = keluar.replace("\n\n\n", "\n\n");
    }
    keluar.trim().to_owned()
}

fn judul_markdown(baris: &str) -> Option<&str> {
    let tanpa = baris.trim_start_matches('#');
    let jumlah = baris.len() - tanpa.len();
    ((1..=6).contains(&jumlah) && tanpa.starts_with(' ')).then(|| tanpa.trim())
}

fn buang_komentar_html(s: &str) -> String {
    let mut keluar = String::with_capacity(s.len());
    let mut sisa = s;
    while let Some(awal) = sisa.find("<!--") {
        keluar.push_str(&sisa[..awal]);
        match sisa[awal..].find("-->") {
            Some(akhir) => sisa = &sisa[awal + akhir + 3..],
            None => return keluar,
        }
    }
    keluar.push_str(sisa);
    keluar
}

/// Format sebaris: `**tebal**`, `` `kode` ``, `[teks](url)`, `![alt](url)`.
fn sebaris(s: &str) -> String {
    let s = s.replace("**", "").replace('`', "");
    let mut keluar = String::with_capacity(s.len());
    let mut sisa = s.as_str();
    while let Some(buka) = sisa.find('[') {
        let setelah = &sisa[buka + 1..];
        // Teks tautan berhenti di `]` pertama, yang harus langsung diikuti `(`;
        // `[x] (y)` bukan tautan.
        let tautan = setelah
            .find(']')
            .filter(|&t| setelah[t + 1..].starts_with('('))
            .and_then(|t| setelah[t + 2..].find(')').map(|a| (t, t + 2 + a)));
        match tautan {
            Some((tutup, akhir)) => {
                let sebelum = &sisa[..buka];
                keluar.push_str(sebelum.strip_suffix('!').unwrap_or(sebelum));
                keluar.push_str(&setelah[..tutup]);
                sisa = &setelah[akhir + 1..];
            }
            None => {
                keluar.push_str(&sisa[..=buka]);
                sisa = setelah;
            }
        }
    }
    keluar.push_str(sisa);
    keluar
}

#[cfg(test)]
mod uji {
    use super::*;

    #[test]
    fn catatan_rilis_jadi_teks_biasa() {
        let md = "## What's changed\r\n\r\n### Safety\r\n- Two `photo.jpg` are **no longer** processed.\r\n  * nested [details](https://x/y)\r\n\r\n\r\n\r\n<!-- generated -->**Full Changelog**: https://github.com/Cyserrex/Imagres/compare/v0.1.4...v0.1.5\r\n";
        assert_eq!(
            teks_catatan(md),
            "What's changed\n\nSafety\n\u{2022} Two photo.jpg are no longer processed.\n  \u{2022} nested details\n\nFull Changelog: https://github.com/Cyserrex/Imagres/compare/v0.1.4...v0.1.5"
        );
    }

    #[test]
    fn teks_biasa_dan_tanda_aneh_tetap_aman() {
        assert_eq!(teks_catatan(""), "");
        assert_eq!(teks_catatan("Plain text, no markup."), "Plain text, no markup.");
        // Bukan judul (tanpa spasi), kurung yang tidak berpasangan, gambar.
        assert_eq!(teks_catatan("#hashtag [x] (y) ![logo](a.png) [a](b"), "#hashtag [x] (y) logo [a](b");
        // Komentar HTML yang tidak ditutup: sisanya dibuang.
        assert_eq!(teks_catatan("Satu\n<!-- terbuka"), "Satu");
    }
}
