//! Preferensi, panel, dan impor lanjutan <-> struct Slint.

use std::path::PathBuf;

use imagres_inti::{FilterImpor, FilterUkuran, KondisiUkuran};

use crate::pengaturan::{jumlah_cpu, ImporTersimpan, PanelTerbuka, Preferensi, Tema};
use crate::terjemah::PilihanBahasa;
use crate::{ImporUi, PanelUi, PrefUi};

pub fn pref_ke_ui(p: &Preferensi) -> PrefUi {
    PrefUi {
        bahasa: p.bahasa.indeks(),
        tema: p.tema.indeks(),
        thread: p.thread.clamp(1, jumlah_cpu()) as i32,
        cek_pembaruan: p.cek_pembaruan_saat_mulai,
        prarilis: p.ikut_prarilis,
        tanya_tutup: p.tanya_sebelum_tutup,
        ingat_jendela: p.ingat_ukuran_jendela,
        impor_subfolder: p.impor_subfolder,
    }
}

pub fn pref_dari_ui(u: &PrefUi) -> Preferensi {
    Preferensi {
        bahasa: PilihanBahasa::dari_indeks(u.bahasa),
        tema: Tema::dari_indeks(u.tema),
        thread: (u.thread.max(1) as usize).min(jumlah_cpu()),
        cek_pembaruan_saat_mulai: u.cek_pembaruan,
        ikut_prarilis: u.prarilis,
        tanya_sebelum_tutup: u.tanya_tutup,
        ingat_ukuran_jendela: u.ingat_jendela,
        impor_subfolder: u.impor_subfolder,
    }
}

pub fn panel_ke_ui(p: &PanelTerbuka) -> PanelUi {
    PanelUi {
        kompresi: p.kompresi,
        jpeg: p.jpeg,
        png: p.png,
        webp: p.webp,
        tiff: p.tiff,
        resize: p.resize,
        keluaran: p.keluaran,
    }
}

pub fn panel_dari_ui(u: &PanelUi, pratinjau: bool) -> PanelTerbuka {
    PanelTerbuka {
        kompresi: u.kompresi,
        jpeg: u.jpeg,
        png: u.png,
        webp: u.webp,
        tiff: u.tiff,
        resize: u.resize,
        keluaran: u.keluaran,
        pratinjau,
    }
}

/// Indeks combobox satuan: byte, KB, MB.
const SATUAN_IMPOR: [u64; 3] = [1, 1 << 10, 1 << 20];

pub fn impor_ke_ui(t: &ImporTersimpan) -> ImporUi {
    let (filter_ukuran, kondisi, nilai, satuan) = match &t.filter.ukuran {
        Some(f) => {
            // Satuan terbesar yang membagi habis, supaya nilai tidak berubah.
            let s = (0..SATUAN_IMPOR.len())
                .rev()
                .find(|&i| f.batas_byte % SATUAN_IMPOR[i] == 0)
                .unwrap_or(0);
            let k = match f.kondisi {
                KondisiUkuran::LebihBesarDari => 0,
                KondisiUkuran::SamaDengan => 1,
                KondisiUkuran::LebihKecilDari => 2,
            };
            (true, k, (f.batas_byte / SATUAN_IMPOR[s]).min(i32::MAX as u64) as i32, s as i32)
        }
        None => (false, 0, 1, 2),
    };
    ImporUi {
        folder: t.folder.as_ref().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default().into(),
        subfolder: t.subfolder,
        filter_ukuran,
        kondisi,
        nilai,
        satuan,
        regex: t.filter.regex_nama.clone().unwrap_or_default().into(),
    }
}

pub fn impor_dari_ui(u: &ImporUi) -> ImporTersimpan {
    let ukuran = u.filter_ukuran.then(|| FilterUkuran {
        kondisi: match u.kondisi {
            1 => KondisiUkuran::SamaDengan,
            2 => KondisiUkuran::LebihKecilDari,
            _ => KondisiUkuran::LebihBesarDari,
        },
        batas_byte: u.nilai.max(0) as u64 * SATUAN_IMPOR[u.satuan.clamp(0, 2) as usize],
    });
    let folder = u.folder.trim();
    ImporTersimpan {
        folder: (!folder.is_empty()).then(|| PathBuf::from(folder)),
        subfolder: u.subfolder,
        filter: FilterImpor { ukuran, regex_nama: (!u.regex.is_empty()).then(|| u.regex.to_string()) },
    }
}

#[cfg(test)]
mod uji {
    use super::*;

    #[test]
    fn pref_bolak_balik() {
        let p = Preferensi {
            bahasa: PilihanBahasa::Indonesia,
            tema: Tema::Gelap,
            thread: 1,
            cek_pembaruan_saat_mulai: false,
            ikut_prarilis: false,
            tanya_sebelum_tutup: false,
            ingat_ukuran_jendela: false,
            impor_subfolder: false,
        };
        assert_eq!(pref_dari_ui(&pref_ke_ui(&p)), p);
        let b = Preferensi::default();
        assert_eq!(pref_dari_ui(&pref_ke_ui(&b)), b);
    }

    #[test]
    fn panel_bolak_balik() {
        let p = PanelTerbuka { png: true, kompresi: false, pratinjau: false, ..PanelTerbuka::default() };
        assert_eq!(panel_dari_ui(&panel_ke_ui(&p), false), p);
    }

    #[test]
    fn impor_bolak_balik_dan_satuan() {
        let t = ImporTersimpan {
            folder: Some(PathBuf::from(r"D:\foto")),
            subfolder: true,
            filter: FilterImpor {
                ukuran: Some(FilterUkuran { kondisi: KondisiUkuran::LebihKecilDari, batas_byte: 3 << 20 }),
                regex_nama: Some("^IMG".into()),
            },
        };
        let ui = impor_ke_ui(&t);
        assert_eq!((ui.nilai, ui.satuan, ui.kondisi), (3, 2, 2));
        assert_eq!(impor_dari_ui(&ui), t);

        let ganjil = ImporTersimpan {
            filter: FilterImpor {
                ukuran: Some(FilterUkuran { kondisi: KondisiUkuran::SamaDengan, batas_byte: 1500 }),
                regex_nama: None,
            },
            ..Default::default()
        };
        let ui = impor_ke_ui(&ganjil);
        assert_eq!((ui.nilai, ui.satuan), (1500, 0));
        assert_eq!(impor_dari_ui(&ui), ganjil);
        assert_eq!(impor_dari_ui(&impor_ke_ui(&ImporTersimpan::default())), ImporTersimpan::default());
    }
}
