//! (#73) Ikona w pliku .exe (tylko Windows z narzedziami MinGW). Bez windres program buduje sie normalnie, bez ikony.
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=ikona.rc");
    println!("cargo:rerun-if-changed=ikona.ico");
    let z = |n: &str| std::env::var(n).unwrap_or_default();
    if z("CARGO_CFG_TARGET_OS") != "windows" || z("CARGO_CFG_TARGET_ENV") != "gnu" { return; }
    let wynik = format!("{}/ikona.o", z("OUT_DIR"));
    for w in ["x86_64-w64-mingw32-windres", "windres"] {
        if Command::new(w).args(["ikona.rc", "-O", "coff", "-o", &wynik]).status().map(|s| s.success()).unwrap_or(false) {
            println!("cargo:rustc-link-arg-bins={wynik}");
            return;
        }
    }
    println!("cargo:warning=brak windres - program bez ikony");
}
