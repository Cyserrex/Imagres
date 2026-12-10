//! Kompilasi UI Slint (gaya fluent + terjemahan terbundel) dan ikon aplikasi.
//!
//! Ikon (`assets/imagres.ico` / `assets/imagres.png` di akar repo) bersifat
//! opsional: bila belum ada, exe dibangun tanpa ikon dan jendela tanpa ikon.

use std::path::{Path, PathBuf};

fn main() {
    let konfigurasi = slint_build::CompilerConfiguration::new()
        .with_style("fluent".into())
        .with_bundled_translations("lang")
        .with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/app.slint", konfigurasi).expect("kompilasi ui/app.slint");

    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let aset = manifest.join("../../assets");
    let ico = aset.join("imagres.ico");
    let png = aset.join("imagres.png");
    println!("cargo:rerun-if-changed={}", ico.display());
    println!("cargo:rerun-if-changed={}", png.display());
    println!("cargo:rerun-if-changed=lang");

    // Ikon jendela: byte PNG (atau ICO) disalin ke OUT_DIR; kosong = tanpa ikon.
    let keluar = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("ikon_jendela.bin");
    match [&png, &ico].into_iter().find(|p| p.is_file()) {
        Some(p) => {
            std::fs::copy(p, &keluar).expect("salin ikon jendela");
        }
        None => std::fs::write(&keluar, []).expect("tulis ikon kosong"),
    }

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        pasang_sumber_daya(&ico);
    }
}

/// Ikon exe + info versi, hanya bila berkas .ico ada.
fn pasang_sumber_daya(ico: &Path) {
    if !ico.is_file() {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon(&ico.to_string_lossy());
    res.set("ProductName", "Imagres");
    res.set("FileDescription", "Imagres image compressor");
    res.set("CompanyName", "Cyserrex");
    res.set("LegalCopyright", "Copyright (C) 2026 Cyserrex. GPL-3.0-only");
    if let Err(e) = res.compile() {
        println!("cargo:warning=ikon exe tidak terpasang: {e}");
    }
}
