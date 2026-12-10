//! Toolchain GNU: tautkan libstdc++ (dipakai jpegli) secara statis.
//!
//! jpegli-sys meminta `-lstdc++` dinamis, sehingga exe butuh libstdc++-6.dll.
//! Folder berisi arsip statisnya saja, yang dicari linker lebih dulu, membuat
//! exe berdiri sendiri. MSVC: lihat +crt-static di .cargo/config.toml.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu") {
        return;
    }
    let keluar = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    for nama in ["libstdc++.a", "libwinpthread.a"] {
        let asal = Command::new("gcc").arg(format!("-print-file-name={nama}")).output();
        let asal = asal.ok().map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()));
        match asal.filter(|p| p.is_absolute() && p.is_file()) {
            Some(p) => {
                std::fs::copy(p, keluar.join(nama)).expect("salin arsip statis");
            }
            None => println!("cargo:warning={nama} tidak ditemukan: exe akan butuh DLL MinGW"),
        }
    }
    println!("cargo:rustc-link-search=native={}", keluar.display());
}
