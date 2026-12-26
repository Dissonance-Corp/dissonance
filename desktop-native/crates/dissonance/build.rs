//! Bakes build identity into the binary: short git commit and release
//! channel (`DISSONANCE_CHANNEL`: dev | testing | stable; CI sets it).

fn main() {
    let commit = std::process::Command::new("git")
        .args(["rev-parse", "--short=8", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".into());
    let dirty = std::process::Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=no"])
        .output()
        .ok()
        .is_some_and(|o| !o.stdout.is_empty());
    let commit = if dirty { format!("{commit}+") } else { commit };
    let channel = std::env::var("DISSONANCE_CHANNEL").unwrap_or_else(|_| "dev".into());
    println!("cargo:rustc-env=DISSONANCE_COMMIT={commit}");
    println!("cargo:rustc-env=DISSONANCE_CHANNEL={channel}");
    println!("cargo:rerun-if-env-changed=DISSONANCE_CHANNEL");
    println!("cargo:rerun-if-changed=../../../.git/HEAD");
    println!("cargo:rerun-if-changed=../../../.git/index");
    windows_resources();
    i18n_catalogs();
}

/// The translations are the web client's catalogs
/// (`frontend/src/i18n/catalog/<area>.json`): bakes every file in, so a new
/// area needs no change here.
fn i18n_catalogs() {
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let dir = manifest.join("../../../frontend/src/i18n/catalog");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("i18n catalogs at {}: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let mut out = String::from("/// `(area, json)` of every translation catalog.\npub const CATALOGS: &[(&str, &str)] = &[\n");
    for path in &files {
        let area = path.file_stem().expect("file name").to_string_lossy();
        let full = path.canonicalize().expect("catalog path");
        out.push_str(&format!("    ({area:?}, include_str!({:?})),\n", full.display().to_string()));
    }
    out.push_str("];\n");
    let dest = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("out dir")).join("i18n_catalogs.rs");
    std::fs::write(dest, out).expect("write i18n_catalogs.rs");
}

/// Windows: the exe carries the app icon (Explorer, taskbar, installer)
/// and version info.
#[cfg(target_os = "windows")]
fn windows_resources() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../assets/icon.ico")
        .set("ProductName", "Dissonance")
        .set("FileDescription", "Dissonance")
        .set("LegalCopyright", "AGPL-3.0-or-later");
    if let Err(e) = res.compile() {
        println!("cargo:warning=windows resources not embedded: {e}");
    }
}

#[cfg(not(target_os = "windows"))]
fn windows_resources() {}
