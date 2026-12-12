//! Perekat antara jendela Slint dan logika (daftar, opsi, pengaturan, kompresi,
//! pratinjau, pembaruan). Semua keadaan hidup di thread UI di dalam `Aplikasi`;
//! thread latar mengirim hasil lewat `slint::invoke_from_event_loop` lalu
//! `dengan_app` mengambil kembali objeknya dari thread-local.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use imagres_inti::{akar_bersama, baca_ukuran, cek_regex, deteksi_format, kompres_banyak, FormatKeluaran, InfoVisual, pindai, HasilBatch, Opsi, OpsiImpor, Status};
use slint::winit_030::{winit, EventResult, WinitWindowAccessor};
use slint::{
    CloseRequestResponse, ComponentHandle, Image, Model, ModelRc, SharedPixelBuffer, SharedString,
    StandardListViewItem, Timer, TimerMode, VecModel,
};

use crate::aksi::{self, folder_hasil, putuskan, AksiDaya, AksiSelesai, HitungMundur, Langkah, PelaksanaSistem};
use crate::bahaya::{self, Bahaya};
use crate::daftar::{teks_ringkasan, BerkasBaru, Butir, Daftar, HasilButir, Kolom, StatusButir};
use crate::format;
use crate::instans::{self, Peran, Permintaan};
use crate::opsi_ui::{dari_ui, ke_ui, opsi_sama};
use crate::pembaruan::{self, Rilis};
use crate::pengaturan::{self, Pengaturan, UkuranJendela};
use crate::peta_ui::{impor_dari_ui, impor_ke_ui, panel_dari_ui, panel_ke_ui, pref_dari_ui, pref_ke_ui};
use crate::pratinjau_ui::{self, HasilPratinjau};
use crate::seleksi::Seleksi;
use crate::terjemah::{atur_bahasa, tr, trf};
use crate::AppWindow;

const VERSI: &str = env!("CARGO_PKG_VERSION");
const IKON: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ikon_jendela.bin"));

thread_local! {
    static APP: RefCell<Option<Rc<Aplikasi>>> = const { RefCell::new(None) };
}

/// Jalankan `f` dengan objek aplikasi (hanya di thread UI).
fn dengan_app(f: impl FnOnce(&Rc<Aplikasi>)) {
    let app = APP.with(|a| a.borrow().clone());
    if let Some(app) = app {
        f(&app);
    }
}

/// Kirim pekerjaan dari thread latar ke thread UI.
fn kirim(f: impl FnOnce(&Rc<Aplikasi>) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || dengan_app(f));
}

struct Batch {
    id: Vec<u64>,
    batal: Arc<AtomicBool>,
    mulai: Instant,
    selesai: usize,
}

type Jawaban = Box<dyn FnOnce(&Rc<Aplikasi>, bool)>;

struct CachePratinjau {
    jalur: PathBuf,
    gambar: Image,
    lebar: u32,
    tinggi: u32,
    ukuran: u64,
}

pub struct Aplikasi {
    ui: slint::Weak<AppWindow>,
    daftar: RefCell<Daftar>,
    baris: Rc<VecModel<ModelRc<StandardListViewItem>>>,
    seleksi: RefCell<Seleksi>,
    /// Penanda terpilih per baris, sejajar dengan `baris`.
    penanda: Rc<VecModel<bool>>,
    pengaturan: RefCell<Pengaturan>,
    jalur_pengaturan: Option<PathBuf>,
    batch: RefCell<Option<Batch>>,
    impor_aktif: Cell<usize>,
    tutup_setelah_selesai: Cell<bool>,
    jawaban: RefCell<Option<Jawaban>>,
    hitung: RefCell<Option<HitungMundur>>,
    rilis: RefCell<Option<Rilis>>,
    seret: RefCell<Vec<PathBuf>>,
    /// Berkas dari menu "Compress now" yang menunggu dikompres.
    kompres_antre: RefCell<Vec<PathBuf>>,
    // pratinjau
    generasi: Cell<u64>,
    pratinjau_jalan: Cell<bool>,
    pratinjau_tertunda: Cell<bool>,
    cache_asli: RefCell<Option<CachePratinjau>>,
    info_hasil: RefCell<Option<InfoHasil>>,
    // timer
    timer_waktu: Timer,
    timer_simpan: Timer,
    timer_pratinjau: Timer,
    timer_seret: Timer,
    timer_hitung: Timer,
    timer_kompres: Timer,
}

pub fn jalankan() -> Result<(), slint::PlatformError> {
    // Paling awal, sebelum UI: proses kedua cukup mengirim berkasnya lalu keluar.
    let permintaan = instans::urai_argumen(std::env::args_os().skip(1));
    let saluran = match instans::ambil_peran(&instans::nama_bawaan(), &permintaan) {
        Peran::Terkirim => return Ok(()),
        Peran::Utama(rx) => Some(rx),
        Peran::Mandiri => None,
    };

    slint::BackendSelector::new().backend_name("winit".into()).select()?;

    let jalur_pengaturan = pengaturan::jalur_bawaan();
    let muat = jalur_pengaturan.as_deref().map(pengaturan::muat);
    let (p, rusak) = match muat {
        Some(m) => (m.pengaturan, m.cadangan_rusak),
        None => (Pengaturan::default(), None),
    };

    let ui = AppWindow::new()?;
    let app = Rc::new(Aplikasi {
        ui: ui.as_weak(),
        daftar: RefCell::new(Daftar::default()),
        baris: Rc::new(VecModel::default()),
        seleksi: RefCell::new(Seleksi::default()),
        penanda: Rc::new(VecModel::default()),
        pengaturan: RefCell::new(p),
        jalur_pengaturan,
        batch: RefCell::new(None),
        impor_aktif: Cell::new(0),
        tutup_setelah_selesai: Cell::new(false),
        jawaban: RefCell::new(None),
        hitung: RefCell::new(None),
        rilis: RefCell::new(None),
        seret: RefCell::new(Vec::new()),
        kompres_antre: RefCell::new(Vec::new()),
        generasi: Cell::new(0),
        pratinjau_jalan: Cell::new(false),
        pratinjau_tertunda: Cell::new(false),
        cache_asli: RefCell::new(None),
        info_hasil: RefCell::new(None),
        timer_waktu: Timer::default(),
        timer_simpan: Timer::default(),
        timer_pratinjau: Timer::default(),
        timer_seret: Timer::default(),
        timer_hitung: Timer::default(),
        timer_kompres: Timer::default(),
    });
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));

    app.siapkan(&ui);
    if let Some(cadangan) = rusak {
        app.info(
            &tr("Settings were reset"),
            &trf("The settings file was damaged and has been backed up to {0}. Default settings are used.", &[&cadangan.display().to_string()]),
        );
    }

    // Sesudah jendela tampil: tema sistem, argumen baris perintah, cek pembaruan.
    Timer::single_shot(Duration::from_millis(50), move || {
        dengan_app(|a| {
            a.baca_tema_sistem();
            a.pas_ke_layar();
            a.terima_permintaan(permintaan);
            // Permintaan dari proses lain (menu Explorer, ikon diklik lagi).
            if let Some(rx) = saluran {
                std::thread::spawn(move || {
                    for p in rx {
                        kirim(move |a| {
                            a.ke_depan();
                            a.terima_permintaan(p);
                        });
                    }
                });
            }
            if a.pengaturan.borrow().pref.cek_pembaruan_saat_mulai {
                a.cek_pembaruan(false);
            }
        })
    });

    let hasil = ui.run();
    dengan_app(|a| a.simpan_sekarang());
    APP.with(|a| *a.borrow_mut() = None);
    hasil
}

fn ikon_jendela() -> Option<Image> {
    if IKON.is_empty() {
        return None;
    }
    let g = image::load_from_memory(IKON).ok()?.into_rgba8();
    Some(Image::from_rgba8(SharedPixelBuffer::clone_from_slice(g.as_raw(), g.width(), g.height())))
}

fn baris_tabel(b: &Butir) -> ModelRc<StandardListViewItem> {
    let sel = b.sel();
    ModelRc::new(VecModel::from(sel.iter().map(|s| StandardListViewItem::from(s.as_str())).collect::<Vec<_>>()))
}

fn ss(s: impl AsRef<str>) -> SharedString {
    SharedString::from(s.as_ref())
}

impl Aplikasi {
    fn ui(&self) -> AppWindow {
        self.ui.upgrade().expect("jendela masih hidup")
    }

    // ------------------------------------------------------------------
    // Persiapan
    // ------------------------------------------------------------------

    fn siapkan(self: &Rc<Self>, ui: &AppWindow) {
        if let Some(ikon) = ikon_jendela() {
            ui.set_ikon(ikon);
        }
        ui.set_versi(ss(VERSI));
        ui.set_cpu_maks(pengaturan::jumlah_cpu() as i32);
        ui.set_baris(ModelRc::from(self.baris.clone()));
        ui.set_seleksi(ModelRc::from(self.penanda.clone()));
        {
            let p = self.pengaturan.borrow();
            ui.set_opsi(ke_ui(&p.opsi, &p.ingatan));
            ui.set_panel(panel_ke_ui(&p.panel));
            ui.set_buka_pratinjau(p.panel.pratinjau);
            ui.set_rasio_pratinjau(p.panel.rasio_pratinjau);
            ui.set_pref(pref_ke_ui(&p.pref));
            ui.set_aksi_selesai(p.aksi_selesai.indeks());
        }
        self.terapkan_bahasa();
        self.segarkan_status_umum();

        // --- daftar & impor ---
        ui.on_tambah_berkas(|| dengan_app(|a| a.tambah_berkas()));
        ui.on_tambah_folder(|| dengan_app(|a| a.tambah_folder()));
        ui.on_buka_impor_lanjutan(|| {
            dengan_app(|a| {
                let ui = a.ui();
                ui.set_impor(impor_ke_ui(&a.pengaturan.borrow().impor));
                ui.set_tampil_impor(true);
            })
        });
        ui.on_impor_pilih_folder(|| {
            dengan_app(|a| {
                let ui = a.ui();
                let mut impor = ui.get_impor();
                let awal = PathBuf::from(impor.folder.as_str());
                if let Some(f) = a.pilih_folder(&tr("Choose a folder to import"), Some(&awal)) {
                    impor.folder = ss(f.to_string_lossy());
                    ui.set_impor(impor);
                }
            })
        });
        ui.on_impor_jalankan(|| dengan_app(|a| a.impor_lanjutan()));
        ui.on_cek_regex(|pola| {
            if pola.is_empty() {
                return SharedString::new();
            }
            match cek_regex(&pola) {
                Ok(()) => SharedString::new(),
                Err(e) => {
                    let rinci = e.0.trim_start_matches("Invalid regular expression: ").lines().last().unwrap_or("").trim().to_owned();
                    ss(trf("Invalid regular expression: {0}", &[&rinci]))
                }
            }
        });
        ui.on_hapus_terpilih(|| dengan_app(|a| a.hapus_terpilih()));
        ui.on_bersihkan(|| dengan_app(|a| a.bersihkan()));
        ui.on_buka_hasil(|| dengan_app(|a| a.buka_hasil()));
        ui.on_tampilkan_di_folder(|| dengan_app(|a| a.tampilkan_di_folder()));
        ui.on_urutkan(|kolom, naik| dengan_app(|a| a.urutkan(kolom, naik)));
        ui.on_baris_dipilih(|i, ctrl, shift| dengan_app(|a| a.baris_diklik(i, ctrl, shift)));
        ui.on_pilih_semua(|| dengan_app(|a| a.pilih_semua()));

        // --- opsi & pengaturan ---
        ui.on_opsi_berubah(|| dengan_app(|a| a.opsi_berubah()));
        ui.on_panel_berubah(|| {
            dengan_app(|a| {
                let ui = a.ui();
                let terbuka = panel_dari_ui(&ui.get_panel(), ui.get_buka_pratinjau(), ui.get_rasio_pratinjau());
                if terbuka == a.pengaturan.borrow().panel {
                    return;
                }
                let pratinjau_baru = terbuka.pratinjau && !a.pengaturan.borrow().panel.pratinjau;
                a.pengaturan.borrow_mut().panel = terbuka;
                a.jadwalkan_simpan();
                if pratinjau_baru {
                    a.jadwalkan_pratinjau(Duration::ZERO);
                }
            })
        });
        ui.on_pilih_folder_keluaran(|| {
            dengan_app(|a| {
                let ui = a.ui();
                let mut o = ui.get_opsi();
                let awal = PathBuf::from(o.folder_keluaran.as_str());
                let awal = if awal.as_os_str().is_empty() { a.pengaturan.borrow().folder_terakhir.keluaran.clone() } else { Some(awal) };
                if let Some(f) = a.pilih_folder(&tr("Choose the output folder"), awal.as_deref()) {
                    a.pengaturan.borrow_mut().folder_terakhir.keluaran = Some(f.clone());
                    o.folder_keluaran = ss(f.to_string_lossy());
                    ui.set_opsi(o);
                }
            })
        });
        ui.on_pref_berubah(|| dengan_app(|a| a.pref_berubah()));
        ui.on_reset_pengaturan(|| {
            dengan_app(|a| {
                a.konfirmasi(
                    &tr("Reset all settings"),
                    &tr("All options and preferences will return to their defaults. Continue?"),
                    &tr("Reset"),
                    move |a, ya| {
                        if ya {
                            a.reset_pengaturan();
                        }
                    },
                )
            })
        });

        // --- kompresi ---
        ui.on_kompres(|| dengan_app(|a| a.kompres(false)));
        ui.on_kompres_gagal(|| dengan_app(|a| a.kompres(true)));
        ui.on_batal(|| dengan_app(|a| a.batalkan()));

        // --- dialog ---
        ui.on_dialog_jawab(|ya| {
            dengan_app(|a| {
                a.ui().set_dialog_jenis(0);
                let j = a.jawaban.borrow_mut().take();
                if let Some(j) = j {
                    j(a, ya);
                }
            })
        });
        ui.on_hitung_batal(|| dengan_app(|a| a.hentikan_hitung_mundur()));
        ui.on_cek_pembaruan(|| dengan_app(|a| a.cek_pembaruan(true)));
        ui.on_pembaruan_pasang(|| dengan_app(|a| a.pasang_pembaruan()));
        ui.on_pembaruan_halaman(|| {
            dengan_app(|a| {
                if let Some(r) = a.rilis.borrow().as_ref() {
                    buka_tautan(&r.url_halaman);
                }
            })
        });
        ui.on_buka_tautan(|url| buka_tautan(&url));
        ui.on_keluar(|| {
            dengan_app(|a| {
                if a.minta_tutup() == CloseRequestResponse::HideWindow {
                    let _ = a.ui().hide();
                }
            })
        });
        ui.window().on_close_requested(|| {
            let mut jawab = CloseRequestResponse::HideWindow;
            dengan_app(|a| jawab = a.minta_tutup());
            jawab
        });

        // --- seret-lepas dari Explorer ---
        ui.window().on_winit_window_event(|_, ev| {
            match ev {
                winit::event::WindowEvent::HoveredFile(_) => dengan_app(|a| a.ui().set_seret_aktif(true)),
                winit::event::WindowEvent::HoveredFileCancelled => dengan_app(|a| a.ui().set_seret_aktif(false)),
                winit::event::WindowEvent::DroppedFile(jalur) => {
                    let jalur = jalur.clone();
                    dengan_app(move |a| a.terima_seret(jalur));
                }
                _ => {}
            }
            EventResult::Propagate
        });
    }

    /// Pulihkan ukuran tersimpan, pastikan jendela muat di monitor (mis. ukuran
    /// dari monitor lain atau DPI 150%), lalu letakkan di tengah. Semua lewat
    /// winit sesudah jendela tampil: ukuran klien winit konsisten dengan yang
    /// disimpan `simpan_sekarang` (menu bar asli Windows di luar area klien).
    fn pas_ke_layar(&self) {
        let ui = self.ui();
        let tersimpan = {
            let p = self.pengaturan.borrow();
            if p.pref.ingat_ukuran_jendela { p.jendela } else { None }
        };
        ui.window().with_winit_window(|w| {
            let Some(m) = w.current_monitor() else { return };
            let (posisi, layar) = (m.position(), m.size());
            let skala = w.scale_factor();
            let (luar, dalam) = (w.outer_size(), w.inner_size());
            let bingkai_l = luar.width.saturating_sub(dalam.width);
            let bingkai_t = luar.height.saturating_sub(dalam.height);
            let (mut l, mut t) = match tersimpan {
                Some(j) => ((j.lebar as f64 * skala) as u32, (j.tinggi as f64 * skala) as u32),
                None => (dalam.width, dalam.height),
            };
            // Sisakan ruang untuk taskbar.
            l = l.min((layar.width as f32 * 0.96) as u32 - bingkai_l);
            t = t.min((layar.height as f32 * 0.90) as u32 - bingkai_t);
            if (l, t) != (dalam.width, dalam.height) {
                let _ = w.request_inner_size(winit::dpi::PhysicalSize::new(l, t));
            }
            let x = posisi.x + (layar.width as i32 - (l + bingkai_l) as i32) / 2;
            let y = posisi.y + ((layar.height as i32 - (t + bingkai_t) as i32) / 2 - 16).max(0);
            w.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
        });
    }

    fn baca_tema_sistem(&self) {
        let ui = self.ui();
        let gelap = ui.window().with_winit_window(|w| w.theme() == Some(winit::window::Theme::Dark)).unwrap_or(false);
        ui.set_sistem_gelap(gelap);
    }

    // ------------------------------------------------------------------
    // Bahasa & teks umum
    // ------------------------------------------------------------------

    fn terapkan_bahasa(&self) {
        let pilihan = self.pengaturan.borrow().pref.bahasa;
        let locale = sys_locale::get_locale();
        let bahasa = pilihan.tentukan(locale.as_deref());
        atur_bahasa(bahasa);
        let _ = slint::select_bundled_translation(bahasa.kode_slint());
        self.bangun_ulang_baris();
        self.segarkan_status_umum();
        self.segarkan_info_pratinjau();
    }

    /// Aktifkan grup opsi JPEG/PNG/WebP/TIFF yang relevan untuk isi daftar.
    fn segarkan_format_aktif(&self) {
        let keluaran = self.pengaturan.borrow().opsi.format;
        let [jpeg, png, webp, tiff] = self.daftar.borrow().format_relevan(keluaran);
        let ui = self.ui();
        ui.set_ada_jpeg(jpeg);
        ui.set_ada_png(png);
        ui.set_ada_webp(webp);
        ui.set_ada_tiff(tiff);
    }

    fn segarkan_status_umum(&self) {
        self.segarkan_format_aktif();
        let ui = self.ui();
        if self.batch.borrow().is_some() || self.impor_aktif.get() > 0 {
            return;
        }
        let d = self.daftar.borrow();
        ui.set_jumlah_berkas(d.len() as i32);
        ui.set_ada_gagal(!d.id_gagal().is_empty());
        if d.is_empty() {
            ui.set_teks_status(ss(tr("Ready")));
        }
        if ui.get_pratinjau_pesan().is_empty() || !ui.get_pratinjau_ada() {
            ui.set_pratinjau_pesan(ss(tr("Select a file in the list to preview it")));
        }
    }

    // ------------------------------------------------------------------
    // Dialog umum
    // ------------------------------------------------------------------

    fn info(&self, judul: &str, pesan: &str) {
        let ui = self.ui();
        *self.jawaban.borrow_mut() = None;
        ui.set_dialog_judul(ss(judul));
        ui.set_dialog_pesan(ss(pesan));
        ui.set_dialog_ya(ss(tr("OK")));
        ui.set_dialog_jenis(2);
    }

    fn konfirmasi(&self, judul: &str, pesan: &str, ya: &str, lanjut: impl FnOnce(&Rc<Aplikasi>, bool) + 'static) {
        let ui = self.ui();
        *self.jawaban.borrow_mut() = Some(Box::new(lanjut));
        ui.set_dialog_judul(ss(judul));
        ui.set_dialog_pesan(ss(pesan));
        ui.set_dialog_ya(ss(ya));
        ui.set_dialog_tidak(ss(tr("Cancel")));
        ui.set_dialog_jenis(1);
    }

    /// Dialog berkas sistem, modal terhadap jendela ini.
    /// rfd hanya menyalin handle mentah, jadi tidak ada pinjaman jendela yang
    /// tertahan selama dialog modal memompa event loop.
    fn dengan_induk<T>(&self, dialog: rfd::FileDialog, f: impl FnOnce(rfd::FileDialog) -> T) -> T {
        let ui = self.ui();
        let handle = ui.window().window_handle();
        f(dialog.set_parent(&handle))
    }

    fn pilih_folder(&self, judul: &str, awal: Option<&Path>) -> Option<PathBuf> {
        let mut d = rfd::FileDialog::new().set_title(judul);
        if let Some(a) = awal.filter(|a| a.is_dir()) {
            d = d.set_directory(a);
        }
        self.dengan_induk(d, |d| d.pick_folder())
    }

    // ------------------------------------------------------------------
    // Impor
    // ------------------------------------------------------------------

    fn tambah_berkas(self: &Rc<Self>) {
        if self.sibuk() {
            return;
        }
        let mut d = rfd::FileDialog::new()
            .set_title(tr("Add images"))
            .add_filter(tr("Images"), &["jpg", "jpeg", "png", "webp", "tif", "tiff"])
            .add_filter("JPEG", &["jpg", "jpeg"])
            .add_filter("PNG", &["png"])
            .add_filter("WebP", &["webp"])
            .add_filter("TIFF", &["tif", "tiff"]);
        if let Some(f) = self.pengaturan.borrow().folder_terakhir.tambah_berkas.as_ref().filter(|f| f.is_dir()) {
            d = d.set_directory(f);
        }
        let Some(berkas) = self.dengan_induk(d, |d| d.pick_files()) else { return };
        if let Some(induk) = berkas.first().and_then(|b| b.parent()) {
            self.pengaturan.borrow_mut().folder_terakhir.tambah_berkas = Some(induk.to_path_buf());
        }
        self.impor(berkas, OpsiImpor::default());
    }

    fn tambah_folder(self: &Rc<Self>) {
        if self.sibuk() {
            return;
        }
        let awal = self.pengaturan.borrow().folder_terakhir.tambah_folder.clone();
        let Some(folder) = self.pilih_folder(&tr("Add a folder"), awal.as_deref()) else { return };
        self.pengaturan.borrow_mut().folder_terakhir.tambah_folder = Some(folder.clone());
        let sub = self.pengaturan.borrow().pref.impor_subfolder;
        self.impor(vec![folder], OpsiImpor { subfolder: sub, ..Default::default() });
    }

    fn impor_lanjutan(self: &Rc<Self>) {
        let ui = self.ui();
        let t = impor_dari_ui(&ui.get_impor());
        let Some(folder) = t.folder.clone().filter(|f| f.is_dir()) else {
            self.info(&tr("Advanced import"), &tr("The folder does not exist."));
            return;
        };
        ui.set_tampil_impor(false);
        let opsi = OpsiImpor { subfolder: t.subfolder, filter: t.filter.clone(), filter_berkas_langsung: false };
        self.pengaturan.borrow_mut().impor = t;
        self.jadwalkan_simpan();
        self.impor(vec![folder], opsi);
    }

    fn terima_seret(self: &Rc<Self>, jalur: PathBuf) {
        self.ui().set_seret_aktif(false);
        self.seret.borrow_mut().push(jalur);
        // Windows mengirim satu event per berkas; kumpulkan dulu.
        self.timer_seret.start(TimerMode::SingleShot, Duration::from_millis(120), || {
            dengan_app(|a| {
                let semua = std::mem::take(&mut *a.seret.borrow_mut());
                if a.batch.borrow().is_some() {
                    a.ui().set_teks_status(ss(tr("Files cannot be added while compressing")));
                    return;
                }
                let sub = a.pengaturan.borrow().pref.impor_subfolder;
                a.impor(semua, OpsiImpor { subfolder: sub, ..Default::default() });
            })
        });
    }

    /// Pindai berkas/folder di thread latar lalu gabungkan ke daftar.
    fn ke_depan(&self) {
        self.ui().window().with_winit_window(|w| {
            w.set_minimized(false);
            w.focus_window();
        });
    }

    /// Berkas dari baris perintah atau dari proses Imagres lain.
    fn terima_permintaan(self: &Rc<Self>, p: Permintaan) {
        if p.jalur.is_empty() {
            return;
        }
        let sub = self.pengaturan.borrow().pref.impor_subfolder;
        let opsi = OpsiImpor { subfolder: sub, ..Default::default() };
        if p.kompres {
            self.impor_lalu(p.jalur, opsi, true);
        } else {
            self.impor(p.jalur, opsi);
        }
    }

    /// Mulai kompres berkas antrean menu sesudah kiriman berhenti berdatangan
    /// (Explorer mengirim satu proses per berkas).
    fn jadwalkan_kompres_antre(&self) {
        self.timer_kompres.start(TimerMode::SingleShot, Duration::from_millis(700), || {
            dengan_app(|a| {
                if a.kompres_antre.borrow().is_empty() {
                    return;
                }
                if a.sibuk() {
                    a.jadwalkan_kompres_antre();
                    return;
                }
                let jalur = std::mem::take(&mut *a.kompres_antre.borrow_mut());
                let id = a.daftar.borrow().id_jalur(&jalur);
                a.kompres_id(id);
            })
        });
    }

    fn impor(self: &Rc<Self>, masukan: Vec<PathBuf>, opsi: OpsiImpor) {
        self.impor_lalu(masukan, opsi, false);
    }

    fn impor_lalu(self: &Rc<Self>, masukan: Vec<PathBuf>, opsi: OpsiImpor, kompres: bool) {
        if masukan.is_empty() {
            return;
        }
        self.impor_aktif.set(self.impor_aktif.get() + 1);
        let ui = self.ui();
        ui.set_sedang_impor(true);
        ui.set_teks_status(ss(tr("Importing…")));
        std::thread::spawn(move || {
            let mut baru = Vec::new();
            let mut galat = Vec::new();
            for m in &masukan {
                let akar = if m.is_dir() { m.clone() } else { m.parent().map(Path::to_path_buf).unwrap_or_default() };
                match pindai(std::slice::from_ref(m), &opsi) {
                    Ok(v) => {
                        for jalur in v {
                            let ukuran = std::fs::metadata(&jalur).map(|m| m.len()).unwrap_or(0);
                            let dimensi = baca_ukuran(&jalur).ok().map(|u| u.tampak());
                            let format = deteksi_format(&jalur).ok();
                            baru.push(BerkasBaru { jalur, akar: akar.clone(), ukuran, dimensi, format });
                        }
                    }
                    Err(e) => galat.push(e.0),
                }
            }
            kirim(move |a| {
                if kompres {
                    a.kompres_antre.borrow_mut().extend(baru.iter().map(|b| b.jalur.clone()));
                }
                a.selesai_impor(baru, galat);
                if kompres {
                    a.jadwalkan_kompres_antre();
                }
            });
        });
    }

    fn selesai_impor(self: &Rc<Self>, baru: Vec<BerkasBaru>, galat: Vec<String>) {
        let ditemukan = baru.len();
        let ditambah = self.daftar.borrow_mut().tambah(baru);
        self.impor_aktif.set(self.impor_aktif.get().saturating_sub(1));
        let ui = self.ui();
        ui.set_sedang_impor(self.impor_aktif.get() > 0);
        // Baris baru selalu di akhir: cukup tambahkan.
        {
            let d = self.daftar.borrow();
            for b in &d.butir()[d.len() - ditambah..] {
                self.baris.push(baris_tabel(b));
            }
        }
        self.segarkan_status_umum();
        let duplikat = ditemukan - ditambah;
        let mut teks = trf("{0} files added.", &[&ditambah.to_string()]);
        if duplikat > 0 {
            teks.push(' ');
            teks.push_str(&trf("{0} already in the list.", &[&duplikat.to_string()]));
        }
        if ditemukan == 0 {
            teks = tr("No supported images were found.");
        }
        ui.set_teks_status(ss(teks));
        if !galat.is_empty() {
            self.info(&tr("Import"), &galat.join("\n"));
        }
        if ui.get_baris_terpilih() < 0 && ditambah > 0 {
            ui.set_baris_terpilih(0);
            if let Some(id) = self.daftar.borrow().ambil(0).map(|b| b.id) {
                self.seleksi.borrow_mut().pilih_satu(id);
            }
            self.pilihan_berubah();
        }
        self.segarkan_seleksi();
        self.jadwalkan_simpan();
    }

    // ------------------------------------------------------------------
    // Daftar
    // ------------------------------------------------------------------

    fn sibuk(&self) -> bool {
        self.batch.borrow().is_some() || self.impor_aktif.get() > 0
    }

    fn terpilih(&self) -> Option<Butir> {
        let i = self.ui().get_baris_terpilih();
        if i < 0 {
            return None;
        }
        self.daftar.borrow().ambil(i as usize).cloned()
    }

    fn bangun_ulang_baris(&self) {
        {
            let d = self.daftar.borrow();
            self.baris.set_vec(d.butir().iter().map(baris_tabel).collect::<Vec<_>>());
        }
        self.segarkan_seleksi();
    }

    /// Selaraskan penanda baris dan jumlah terpilih dengan isi daftar.
    fn segarkan_seleksi(&self) {
        let urutan = self.daftar.borrow().semua_id();
        let mut s = self.seleksi.borrow_mut();
        s.rapikan(&urutan);
        self.penanda.set_vec(s.penanda(&urutan));
        self.ui().set_jumlah_terpilih(s.jumlah() as i32);
    }

    fn baris_diklik(self: &Rc<Self>, i: i32, ctrl: bool, shift: bool) {
        if i < 0 {
            return;
        }
        let urutan = self.daftar.borrow().semua_id();
        self.seleksi.borrow_mut().klik(&urutan, i as usize, ctrl, shift);
        self.segarkan_seleksi();
        self.pilihan_berubah();
    }

    fn pilih_semua(self: &Rc<Self>) {
        let urutan = self.daftar.borrow().semua_id();
        if urutan.is_empty() {
            return;
        }
        self.seleksi.borrow_mut().pilih_semua(&urutan);
        if self.ui().get_baris_terpilih() < 0 {
            self.ui().set_baris_terpilih(0);
        }
        self.segarkan_seleksi();
        self.pilihan_berubah();
    }

    fn perbarui_baris(&self, i: usize) {
        if let Some(b) = self.daftar.borrow().ambil(i) {
            if i < self.baris.row_count() {
                self.baris.set_row_data(i, baris_tabel(b));
            }
        }
    }

    fn hapus_terpilih(self: &Rc<Self>) {
        if self.sibuk() {
            return;
        }
        let ui = self.ui();
        let urutan = self.daftar.borrow().semua_id();
        let indeks = self.seleksi.borrow().indeks(&urutan);
        let Some(&pertama) = indeks.first() else { return };
        // Dari belakang supaya indeks yang belum dihapus tetap benar.
        for &i in indeks.iter().rev() {
            if self.daftar.borrow_mut().hapus(i).is_some() {
                self.baris.remove(i);
            }
        }
        let n = self.daftar.borrow().len();
        let fokus = if n == 0 { None } else { Some(pertama.min(n - 1)) };
        ui.set_baris_terpilih(fokus.map_or(-1, |i| i as i32));
        {
            let mut s = self.seleksi.borrow_mut();
            s.kosongkan();
            if let Some(id) = fokus.and_then(|i| self.daftar.borrow().ambil(i).map(|b| b.id)) {
                s.pilih_satu(id);
            }
        }
        self.segarkan_seleksi();
        self.segarkan_status_umum();
        self.pilihan_berubah();
    }

    fn bersihkan(self: &Rc<Self>) {
        if self.sibuk() {
            return;
        }
        self.daftar.borrow_mut().bersihkan();
        self.baris.set_vec(Vec::new());
        self.seleksi.borrow_mut().kosongkan();
        self.segarkan_seleksi();
        self.ui().set_baris_terpilih(-1);
        self.segarkan_status_umum();
        self.pilihan_berubah();
    }

    fn urutkan(self: &Rc<Self>, kolom: i32, naik: bool) {
        let Some(k) = Kolom::dari_indeks(kolom) else { return };
        let id_terpilih = self.terpilih().map(|b| b.id);
        self.daftar.borrow_mut().urutkan(k, naik);
        self.bangun_ulang_baris();
        if let Some(id) = id_terpilih {
            if let Some(i) = self.daftar.borrow().indeks_id(id) {
                self.ui().set_baris_terpilih(i as i32);
            }
        }
    }

    fn pilihan_berubah(self: &Rc<Self>) {
        let ui = self.ui();
        let b = self.terpilih();
        ui.set_terpilih_ada_hasil(b.as_ref().and_then(|b| b.hasil()).is_some_and(|h| h.jalur_hasil.exists()));
        self.jadwalkan_pratinjau(Duration::from_millis(120));
    }

    fn buka_hasil(&self) {
        if let Some(h) = self.terpilih().and_then(|b| b.hasil().cloned()) {
            buka_berkas(&h.jalur_hasil);
        }
    }

    fn tampilkan_di_folder(&self) {
        if let Some(b) = self.terpilih() {
            let jalur = b.hasil().map(|h| h.jalur_hasil.clone()).filter(|p| p.exists()).unwrap_or(b.jalur);
            tampilkan_di_explorer(&jalur);
        }
    }

    // ------------------------------------------------------------------
    // Opsi & pengaturan
    // ------------------------------------------------------------------

    fn opsi_berubah(self: &Rc<Self>) {
        let (opsi, ingatan) = dari_ui(&self.ui().get_opsi());
        {
            let p = self.pengaturan.borrow();
            if opsi_sama(&opsi, &p.opsi) && ingatan == p.ingatan {
                return;
            }
        }
        let mut p = self.pengaturan.borrow_mut();
        p.opsi = opsi;
        p.ingatan = ingatan;
        drop(p);
        self.segarkan_format_aktif();
        self.jadwalkan_simpan();
        self.jadwalkan_pratinjau(Duration::from_millis(300));
    }

    fn pref_berubah(self: &Rc<Self>) {
        let baru = pref_dari_ui(&self.ui().get_pref());
        let lama = self.pengaturan.borrow().pref.clone();
        if baru == lama {
            return;
        }
        let bahasa_berubah = baru.bahasa != lama.bahasa;
        self.pengaturan.borrow_mut().pref = baru;
        if bahasa_berubah {
            self.terapkan_bahasa();
        }
        self.jadwalkan_simpan();
    }

    fn reset_pengaturan(self: &Rc<Self>) {
        let ui = self.ui();
        let p = Pengaturan::default();
        ui.set_opsi(ke_ui(&p.opsi, &p.ingatan));
        ui.set_panel(panel_ke_ui(&p.panel));
        ui.set_buka_pratinjau(p.panel.pratinjau);
        ui.set_rasio_pratinjau(p.panel.rasio_pratinjau);
        ui.set_pref(pref_ke_ui(&p.pref));
        ui.set_aksi_selesai(p.aksi_selesai.indeks());
        *self.pengaturan.borrow_mut() = p;
        self.terapkan_bahasa();
        self.simpan_sekarang();
        self.jadwalkan_pratinjau(Duration::ZERO);
    }

    fn jadwalkan_simpan(&self) {
        self.timer_simpan.start(TimerMode::SingleShot, Duration::from_millis(800), || dengan_app(|a| a.simpan_sekarang()));
    }

    fn simpan_sekarang(&self) {
        let Some(jalur) = &self.jalur_pengaturan else { return };
        let Some(ui) = self.ui.upgrade() else { return };
        {
            let mut p = self.pengaturan.borrow_mut();
            p.aksi_selesai = AksiSelesai::dari_indeks(ui.get_aksi_selesai());
            p.jendela = if p.pref.ingat_ukuran_jendela {
                let ukuran = ui.window().with_winit_window(|w| w.inner_size().to_logical::<f32>(w.scale_factor()));
                ukuran
                    .filter(|u| u.width >= 200.0 && u.height >= 200.0)
                    .map(|u| UkuranJendela { lebar: u.width, tinggi: u.height })
                    .or(p.jendela)
            } else {
                None
            };
        }
        let _ = pengaturan::simpan(jalur, &self.pengaturan.borrow());
    }

    // ------------------------------------------------------------------
    // Kompresi
    // ------------------------------------------------------------------

    fn kompres(self: &Rc<Self>, hanya_gagal: bool) {
        if self.sibuk() {
            return;
        }
        let id = {
            let d = self.daftar.borrow();
            if hanya_gagal { d.id_gagal() } else { d.semua_id() }
        };
        self.kompres_id(id);
    }

    fn kompres_id(self: &Rc<Self>, id: Vec<u64>) {
        if id.is_empty() || self.sibuk() {
            return;
        }
        // Ambil nilai terbaru langsung dari UI (changed-callback bisa tertunda).
        self.opsi_berubah();
        let mut opsi = self.pengaturan.borrow().opsi.clone();
        if !opsi.folder_sama_dengan_masukan
            && (opsi.folder_keluaran.as_os_str().is_empty() || !opsi.folder_keluaran.is_absolute())
        {
            self.info(
                &tr("Output folder"),
                &tr("Choose an output folder (full path), or enable 'Same folder as input'."),
            );
            return;
        }
        let (jalur, akar): (Vec<PathBuf>, Vec<PathBuf>) = {
            let d = self.daftar.borrow();
            id.iter()
                .filter_map(|i| d.indeks_id(*i).and_then(|i| d.ambil(i)))
                .map(|b| (b.jalur.clone(), b.akar.clone()))
                .unzip()
        };
        let mut akar_unik: Vec<PathBuf> = Vec::new();
        let mut sudah = HashSet::new();
        for a in akar {
            if sudah.insert(a.to_string_lossy().to_lowercase()) {
                akar_unik.push(a);
            }
        }
        opsi.folder_dasar = akar_bersama(&akar_unik);

        let bahaya = bahaya::periksa(&opsi, &jalur);
        let perlu = bahaya::perlu_konfirmasi(&bahaya, &self.pengaturan.borrow().konfirmasi);
        if perlu.is_empty() {
            self.mulai_batch(id, jalur, opsi);
            return;
        }
        let mut pesan = Vec::new();
        if perlu.contains(&Bahaya::TimpaAsli) {
            pesan.push(tr("The original files will be OVERWRITTEN by the compressed files (same folder, no suffix)."));
        }
        if perlu.contains(&Bahaya::HapusAsli) {
            pesan.push(tr("The original files will be PERMANENTLY DELETED after compression. They will not go to the Recycle Bin."));
        }
        pesan.push(tr("This cannot be undone. This question will not be asked again for this setting. Continue?"));
        self.konfirmasi(&tr("Originals will be changed"), &pesan.join("\n\n"), &tr("Continue"), move |a, ya| {
            if ya {
                bahaya::setujui(&perlu, &mut a.pengaturan.borrow_mut().konfirmasi);
                a.simpan_sekarang();
                a.mulai_batch(id, jalur, opsi);
            }
        });
    }

    fn mulai_batch(self: &Rc<Self>, id: Vec<u64>, jalur: Vec<PathBuf>, opsi: Opsi) {
        // Hitung mundur tidur/matikan dari batch sebelumnya dibatalkan: tanpa
        // ini "Compress now" dari Explorer selama hitung mundur memulai batch
        // baru, lalu komputer dimatikan di tengah batch itu.
        self.hentikan_hitung_mundur();
        let ui = self.ui();
        {
            let mut d = self.daftar.borrow_mut();
            for i in &id {
                d.atur_status(*i, StatusButir::Antre);
            }
        }
        self.bangun_ulang_baris();
        let batal = Arc::new(AtomicBool::new(false));
        *self.batch.borrow_mut() = Some(Batch { id: id.clone(), batal: batal.clone(), mulai: Instant::now(), selesai: 0 });
        ui.set_sedang_kompres(true);
        ui.set_sedang_batal(false);
        ui.set_kemajuan(0.0);
        ui.set_teks_kemajuan(ss(format!("0 / {}", id.len())));
        ui.set_teks_waktu(ss("0:00"));
        ui.set_teks_status(ss(tr("Compressing…")));
        ui.set_ada_gagal(false);
        self.timer_waktu.start(TimerMode::Repeated, Duration::from_millis(500), || {
            dengan_app(|a| {
                if let Some(b) = a.batch.borrow().as_ref() {
                    a.ui().set_teks_waktu(ss(format::durasi(b.mulai.elapsed())));
                }
            })
        });

        let thread = self.pengaturan.borrow().pref.thread.max(1);
        std::thread::spawn(move || {
            let kerja = |ids: &[u64]| {
                kompres_banyak(&jalur, &opsi, &batal, |i, h| {
                    let id = ids[i];
                    let status = status_dari(h);
                    kirim(move |a| a.terapkan_hasil(id, status));
                })
            };
            match rayon::ThreadPoolBuilder::new().num_threads(thread).build() {
                Ok(pool) => {
                    pool.install(|| kerja(&id));
                }
                Err(_) => {
                    kerja(&id);
                }
            }
            let dibatalkan = batal.load(Ordering::Relaxed);
            kirim(move |a| a.selesai_batch(dibatalkan));
        });
    }

    fn terapkan_hasil(self: &Rc<Self>, id: u64, status: StatusButir) {
        let i = self.daftar.borrow_mut().atur_status(id, status);
        if let Some(i) = i {
            self.perbarui_baris(i);
            if self.ui().get_baris_terpilih() == i as i32 {
                let ada = self.daftar.borrow().ambil(i).and_then(|b| b.hasil()).is_some();
                self.ui().set_terpilih_ada_hasil(ada);
            }
        }
        let mut b = self.batch.borrow_mut();
        if let Some(b) = b.as_mut() {
            b.selesai += 1;
            let ui = self.ui();
            let total = b.id.len().max(1);
            ui.set_kemajuan(b.selesai as f32 / total as f32);
            ui.set_teks_kemajuan(ss(format!("{} / {}", b.selesai, b.id.len())));
        }
    }

    fn batalkan(&self) {
        if let Some(b) = self.batch.borrow().as_ref() {
            b.batal.store(true, Ordering::Relaxed);
            let ui = self.ui();
            ui.set_sedang_batal(true);
            ui.set_teks_status(ss(tr("Cancelling: waiting for the files in progress…")));
        }
    }

    fn selesai_batch(self: &Rc<Self>, dibatalkan: bool) {
        self.timer_waktu.stop();
        let Some(batch) = self.batch.borrow_mut().take() else { return };
        // Batal yang ditekan sesudah pekerja selesai tetapi sebelum pesan ini
        // diproses juga dihitung: jangan sampai hitung mundur tetap dimulai.
        let dibatalkan = dibatalkan || batch.batal.load(Ordering::Relaxed);
        let waktu = format::durasi(batch.mulai.elapsed());
        let ui = self.ui();
        ui.set_sedang_kompres(false);
        ui.set_sedang_batal(false);
        ui.set_teks_waktu(ss(waktu.clone()));

        let (ringkasan, hasil): (_, Vec<PathBuf>) = {
            let d = self.daftar.borrow();
            let hasil = batch
                .id
                .iter()
                .filter_map(|i| d.indeks_id(*i).and_then(|i| d.ambil(i)))
                .filter_map(|b| b.hasil().map(|h| h.jalur_hasil.clone()))
                .collect();
            (d.ringkasan(&batch.id), hasil)
        };
        let teks = teks_ringkasan(&ringkasan, &waktu);
        ui.set_teks_status(ss(&teks));
        self.segarkan_status_umum();
        self.pilihan_berubah();

        if self.tutup_setelah_selesai.get() {
            self.simpan_sekarang();
            let _ = slint::quit_event_loop();
            return;
        }

        let aksi = AksiSelesai::dari_indeks(ui.get_aksi_selesai());
        match putuskan(aksi, dibatalkan, ringkasan.diproses(), folder_hasil(&hasil)) {
            Langkah::Tidak => {
                let judul = if dibatalkan { tr("Compression cancelled") } else { tr("Compression finished") };
                self.info(&judul, &teks);
            }
            Langkah::BukaFolder(f) => buka_berkas(&f),
            Langkah::Tutup => {
                self.simpan_sekarang();
                let _ = slint::quit_event_loop();
            }
            Langkah::HitungMundur(daya) => self.mulai_hitung_mundur(daya),
        }
    }

    // ------------------------------------------------------------------
    // Aksi sesudah kompresi: hitung mundur tidur/matikan
    // ------------------------------------------------------------------

    fn mulai_hitung_mundur(self: &Rc<Self>, daya: AksiDaya) {
        *self.hitung.borrow_mut() = Some(HitungMundur::baru(daya));
        let ui = self.ui();
        ui.set_hitung_judul(ss(match daya {
            AksiDaya::Tidur => tr("Going to sleep"),
            AksiDaya::Matikan => tr("Shutting down"),
        }));
        self.segarkan_hitung_mundur();
        ui.set_tampil_hitung_mundur(true);
        self.timer_hitung.start(TimerMode::Repeated, Duration::from_secs(1), || {
            dengan_app(|a| {
                let selesai = {
                    let mut h = a.hitung.borrow_mut();
                    match h.as_mut() {
                        Some(h) => h.detak(&PelaksanaSistem).unwrap_or(true),
                        None => true,
                    }
                };
                if selesai {
                    a.hentikan_hitung_mundur();
                } else {
                    a.segarkan_hitung_mundur();
                }
            })
        });
    }

    fn segarkan_hitung_mundur(&self) {
        let ui = self.ui();
        if let Some(h) = self.hitung.borrow().as_ref() {
            let detik = h.sisa.to_string();
            ui.set_hitung_teks(ss(match h.aksi {
                AksiDaya::Tidur => trf("Compression finished. The computer will go to sleep in {0} seconds.", &[&detik]),
                AksiDaya::Matikan => trf("Compression finished. The computer will shut down in {0} seconds.", &[&detik]),
            }));
            ui.set_hitung_kemajuan(h.sisa as f32 / aksi::DETIK_HITUNG_MUNDUR as f32);
        }
    }

    fn hentikan_hitung_mundur(&self) {
        self.timer_hitung.stop();
        *self.hitung.borrow_mut() = None;
        self.ui().set_tampil_hitung_mundur(false);
    }

    // ------------------------------------------------------------------
    // Menutup jendela
    // ------------------------------------------------------------------

    fn minta_tutup(self: &Rc<Self>) -> CloseRequestResponse {
        if self.batch.borrow().is_none() {
            self.simpan_sekarang();
            return CloseRequestResponse::HideWindow;
        }
        if self.pengaturan.borrow().pref.tanya_sebelum_tutup {
            self.konfirmasi(
                &tr("Compression in progress"),
                &tr("Imagres is still compressing. Stop and close? Files already in progress will be finished first."),
                &tr("Stop and close"),
                |a, ya| {
                    if ya {
                        a.tutup_saat_kompres();
                    }
                },
            );
        } else {
            self.tutup_saat_kompres();
        }
        CloseRequestResponse::KeepWindowShown
    }

    fn tutup_saat_kompres(&self) {
        self.tutup_setelah_selesai.set(true);
        self.batalkan();
        self.ui().set_teks_status(ss(tr("Closing after the files in progress are finished…")));
    }

    // ------------------------------------------------------------------
    // Pratinjau
    // ------------------------------------------------------------------

    fn jadwalkan_pratinjau(&self, tunda: Duration) {
        self.timer_pratinjau.start(TimerMode::SingleShot, tunda, || dengan_app(|a| a.mulai_pratinjau()));
    }

    fn mulai_pratinjau(self: &Rc<Self>) {
        let ui = self.ui();
        let generasi = self.generasi.get() + 1;
        self.generasi.set(generasi);
        if !ui.get_buka_pratinjau() {
            return;
        }
        let Some(b) = self.terpilih() else {
            *self.cache_asli.borrow_mut() = None;
            ui.set_pratinjau_ada(false);
            ui.set_pratinjau_sibuk(false);
            ui.set_pratinjau_pesan(ss(tr("Select a file in the list to preview it")));
            return;
        };
        if self.pratinjau_jalan.get() {
            // Satu pratinjau sekaligus; yang terbaru menyusul sesudahnya.
            self.pratinjau_tertunda.set(true);
            return;
        }
        let dengan_asli = self.cache_asli.borrow().as_ref().is_none_or(|c| c.jalur != b.jalur);
        if dengan_asli {
            ui.set_pratinjau_ada(false);
            ui.set_pratinjau_pesan(ss(tr("Loading preview…")));
        }
        ui.set_pratinjau_sibuk(true);
        self.pratinjau_jalan.set(true);
        let opsi = self.pengaturan.borrow().opsi.clone();
        let jalur = b.jalur.clone();
        let ukuran = b.ukuran_asli;
        std::thread::spawn(move || {
            let h = pratinjau_ui::buat(&jalur, &opsi, dengan_asli);
            kirim(move |a| a.terapkan_pratinjau(generasi, jalur, ukuran, h));
        });
    }

    fn terapkan_pratinjau(self: &Rc<Self>, generasi: u64, jalur: PathBuf, ukuran: u64, h: HasilPratinjau) {
        self.pratinjau_jalan.set(false);
        let ui = self.ui();
        if let Some(asli) = h.asli {
            match asli {
                Ok(g) => {
                    *self.cache_asli.borrow_mut() = Some(CachePratinjau {
                        jalur: jalur.clone(),
                        gambar: Image::from_rgba8(g.piksel),
                        lebar: g.lebar_asli,
                        tinggi: g.tinggi_asli,
                        ukuran,
                    });
                }
                Err(e) => {
                    *self.cache_asli.borrow_mut() = None;
                    if generasi == self.generasi.get() {
                        ui.set_pratinjau_ada(false);
                        ui.set_pratinjau_sibuk(false);
                        ui.set_pratinjau_pesan(ss(e));
                    }
                }
            }
        }
        let berlaku = generasi == self.generasi.get() && !self.pratinjau_tertunda.get();
        if berlaku {
            if let Some(c) = self.cache_asli.borrow().as_ref().filter(|c| c.jalur == jalur) {
                ui.set_pratinjau_asli(c.gambar.clone());
                ui.set_pratinjau_lebar(c.lebar as i32);
                ui.set_pratinjau_tinggi(c.tinggi as i32);
                ui.set_pratinjau_ada(true);
                match h.hasil {
                    Ok((g, p)) => {
                        ui.set_pratinjau_hasil(Image::from_rgba8(g.piksel));
                        *self.info_hasil.borrow_mut() = Some(InfoHasil {
                            ukuran: p.ukuran_hasil(),
                            ukuran_asli: p.ukuran_asli,
                            dimensi: (g.lebar_asli, g.tinggi_asli),
                            dilewati: p.akan_dilewati,
                            peringatan: p.peringatan,
                            visual: p.visual,
                            sebelum_zopfli: p.format == FormatKeluaran::Png && self.pengaturan.borrow().opsi.png_zopfli,
                            galat: None,
                        });
                    }
                    Err(e) => {
                        ui.set_pratinjau_hasil(Image::default());
                        *self.info_hasil.borrow_mut() = Some(InfoHasil { galat: Some(e), ..InfoHasil::default() });
                    }
                }
                self.segarkan_info_pratinjau();
            }
            ui.set_pratinjau_sibuk(false);
        }
        if self.pratinjau_tertunda.replace(false) {
            self.mulai_pratinjau();
        }
    }

    fn segarkan_info_pratinjau(&self) {
        let ui = self.ui();
        if let Some(c) = self.cache_asli.borrow().as_ref() {
            ui.set_pratinjau_info_asli(ss(format!(
                "{} \u{b7} {} \u{b7} {}",
                tr("Original"),
                format::ukuran(c.ukuran),
                format::resolusi(Some((c.lebar, c.tinggi)))
            )));
        }
        let info = self.info_hasil.borrow();
        let Some(i) = info.as_ref() else { return };
        let teks = match &i.galat {
            Some(g) => trf("Error: {0}", &[g]),
            None => {
                let persen = format::hemat_persen(i.ukuran_asli, i.ukuran);
                let mut t = format!(
                    "{} \u{b7} {} ({}) \u{b7} {}",
                    tr("Compressed"),
                    format::ukuran(i.ukuran),
                    format::persen(-persen),
                    format::resolusi(Some(i.dimensi))
                );
                if i.dilewati {
                    t.push_str(" \u{b7} ");
                    t.push_str(&tr("will be skipped: not smaller than the original"));
                }
                let visual = i.visual.as_ref().map(crate::daftar::teks_visual);
                let zopfli = i.sebelum_zopfli.then(|| tr("before Zopfli"));
                for x in visual.iter().chain(&zopfli) {
                    t.push_str(" \u{b7} ");
                    t.push_str(x);
                }
                for p in &i.peringatan {
                    t.push_str(" \u{b7} ");
                    t.push_str(&crate::daftar::terjemahkan_peringatan(p));
                }
                t
            }
        };
        ui.set_pratinjau_dilewati(i.dilewati);
        ui.set_pratinjau_info_hasil(ss(teks));
    }

    // ------------------------------------------------------------------
    // Pembaruan
    // ------------------------------------------------------------------

    fn cek_pembaruan(&self, manual: bool) {
        let prarilis = self.pengaturan.borrow().pref.ikut_prarilis;
        if manual {
            self.ui().set_teks_status(ss(tr("Checking for updates…")));
        }
        std::thread::spawn(move || {
            let hasil = pembaruan::cek_pembaruan(VERSI, prarilis).map_err(|e| e.to_string());
            kirim(move |a| a.hasil_cek_pembaruan(hasil, manual));
        });
    }

    fn hasil_cek_pembaruan(&self, hasil: Result<Option<Rilis>, String>, manual: bool) {
        let ui = self.ui();
        match hasil {
            Ok(Some(r)) => {
                ui.set_pembaruan_versi(ss(&r.versi));
                ui.set_pembaruan_judul(ss(if r.judul.is_empty() { &r.tag } else { &r.judul }));
                ui.set_pembaruan_catatan(ss(pembaruan::teks_catatan(&r.catatan)));
                ui.set_pembaruan_prarilis(r.prarilis);
                ui.set_pembaruan_pesan(SharedString::new());
                ui.set_pembaruan_sibuk(false);
                *self.rilis.borrow_mut() = Some(r);
                ui.set_tampil_pembaruan(true);
                if manual {
                    ui.set_teks_status(SharedString::new());
                }
            }
            Ok(None) if manual => {
                ui.set_teks_status(SharedString::new());
                self.info(&tr("Check for updates"), &trf("You are using the latest version ({0}).", &[VERSI]));
            }
            Err(e) if manual => {
                ui.set_teks_status(SharedString::new());
                self.info(&tr("Check for updates"), &trf("Could not check for updates: {0}", &[&e]));
            }
            _ => {}
        }
    }

    fn pasang_pembaruan(&self) {
        let Some(r) = self.rilis.borrow().clone() else { return };
        let ui = self.ui();
        if self.batch.borrow().is_some() {
            ui.set_pembaruan_pesan(ss(tr("Wait until compression is finished.")));
            return;
        }
        ui.set_pembaruan_sibuk(true);
        ui.set_pembaruan_pesan(ss(tr("Downloading the installer…")));
        std::thread::spawn(move || {
            let folder = std::env::temp_dir().join("Imagres-pembaruan");
            let hasil = std::fs::create_dir_all(&folder)
                .map_err(|e| e.to_string())
                .and_then(|_| pembaruan::unduh_installer(&r, &folder).map_err(|e| e.to_string()));
            match hasil {
                Ok(installer) => {
                    kirim(|a| a.ui().set_pembaruan_pesan(ss(tr("Starting the installer…"))));
                    match pembaruan::jalankan_installer(&installer) {
                        Ok(()) => kirim(|a| {
                            a.simpan_sekarang();
                            let _ = slint::quit_event_loop();
                        }),
                        Err(e) => {
                            let e = e.to_string();
                            kirim(move |a| a.gagal_pembaruan(e));
                        }
                    }
                }
                Err(e) => kirim(move |a| a.gagal_pembaruan(e)),
            }
        });
    }

    fn gagal_pembaruan(&self, e: String) {
        let ui = self.ui();
        ui.set_pembaruan_sibuk(false);
        ui.set_pembaruan_pesan(ss(trf("Update failed: {0}", &[&e])));
    }
}

/// Ringkasan hasil pratinjau yang ditampilkan (disimpan supaya bisa
/// diterjemahkan ulang saat bahasa berganti).
#[derive(Default)]
struct InfoHasil {
    ukuran: u64,
    ukuran_asli: u64,
    dimensi: (u32, u32),
    dilewati: bool,
    peringatan: Vec<String>,
    visual: Option<InfoVisual>,
    sebelum_zopfli: bool,
    galat: Option<String>,
}

fn status_dari(h: &HasilBatch) -> StatusButir {
    match h {
        HasilBatch::Selesai(h) => {
            let hb = HasilButir {
                jalur_hasil: h.jalur_hasil.clone(),
                ukuran_hasil: h.ukuran_hasil,
                dimensi_hasil: h.dimensi_hasil,
                peringatan: h.peringatan.clone(),
                visual: h.visual,
            };
            match h.status {
                Status::Terkompres => StatusButir::Terkompres(hb),
                Status::Dilewati => StatusButir::Dilewati(hb),
            }
        }
        HasilBatch::Gagal(g) => StatusButir::Gagal(g.0.clone()),
        HasilBatch::Dibatalkan => StatusButir::Dibatalkan,
    }
}

// ----------------------------------------------------------------------
// Membuka berkas/folder/tautan lewat Explorer
// ----------------------------------------------------------------------

fn buka_berkas(jalur: &Path) {
    let _ = std::process::Command::new("explorer.exe").arg(jalur).spawn();
}

fn tampilkan_di_explorer(jalur: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", jalur.display()))
            .spawn();
    }
    #[cfg(not(windows))]
    {
        if let Some(induk) = jalur.parent() {
            buka_berkas(induk);
        }
    }
}

fn buka_tautan(url: &str) {
    if url.starts_with("https://") {
        let _ = std::process::Command::new("explorer.exe").arg(url).spawn();
    }
}
