//! GTCRN (AI noise suppression): compiles the vendored C in `vendor/gtcrn`
//! (see its README). Always optimised: unoptimised it is too slow for
//! real-time audio, even in a debug build.
//!
//! Linux: libwebrtc's desktop capturer (xdg-desktop-portal / PipeWire path
//! for Wayland screen sharing) is compiled against GLib/GIO, but webrtc-sys
//! leaves linking them to the final binary. GIO is part of every desktop
//! session (GTK depends on it), so link the system copies here.

fn main() {
    build_gtcrn();
    bake_sounds();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        for lib in ["gio-2.0", "gobject-2.0", "glib-2.0"] {
            if let Err(e) = pkg_config::Config::new().probe(lib) {
                panic!("{lib} development files are required for screen sharing: {e}");
            }
        }
    }
}

fn build_gtcrn() {
    let dir = std::path::Path::new("vendor/gtcrn");
    println!("cargo:rerun-if-changed=vendor/gtcrn");
    let base = || {
        let mut b = cc::Build::new();
        b.opt_level(2)
            .include(dir.join("pffft"))
            // Generated and third-party code: its warnings are not ours to fix.
            .warnings(false)
            .extra_warnings(false)
            // M_PI on MSVC.
            .define("_USE_MATH_DEFINES", None)
            // NEON in pffft on Apple Silicon (SSE is picked up on x86_64).
            .define("PFFFT_ENABLE_NEON", None)
            // Static pffft: on MSVC its header otherwise marks every function
            // dllimport, and defining them fails (C2491).
            .define("PFFFT_STATIC_DEFINE", None);
        // The generated parts make their helpers `static` only for C99+,
        // which MSVC reports only in C11 mode; without it the three parts
        // would export same-named helpers and clash at link time.
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            b.flag("/std:c11");
        } else {
            b.flag_if_supported("-w");
        }
        b
    };
    // onnx2c names every part's function `entry`: renamed per part, as upstream does.
    for i in 0..3 {
        base()
            .define("entry", Some(format!("entry_p{i}").as_str()))
            .file(dir.join(format!("generated/gtcrn_part{i}.c")))
            .compile(&format!("gtcrn_part{i}"));
    }
    base()
        .file(dir.join("generated/gtcrn_glue.c"))
        .file(dir.join("generated/gtcrn_gru_weights.c"))
        .file(dir.join("gtcrn_gru.c"))
        .file(dir.join("gtcrn_dsp.c"))
        .file(dir.join("pffft/pffft.c"))
        .file(dir.join("pffft/pffft_common.c"))
        .compile("gtcrn");
}

/// The app's sound library (`frontend/src/assets/sounds/library`, made by
/// `design/sounds/library/make_library.py`) and its catalog, the same files the web plays:
/// every MP3 baked in by name (`crate::cues::LIBRARY`).
fn bake_sounds() {
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let frontend = manifest.join("../../../frontend/src");
    let dir = frontend.join("assets/sounds/library");
    let catalog = frontend.join("lib/sounds/catalog.json");
    println!("cargo:rerun-if-changed={}", dir.display());
    println!("cargo:rerun-if-changed={}", catalog.display());
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("the sound library {} is missing: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "mp3"))
        .collect();
    // By id (the name without `.mp3`): `cues::builtin_file` searches them that way.
    files.sort_by_key(|p| p.file_stem().unwrap().to_string_lossy().into_owned());
    let mut out = String::from("pub static FILES: &[(&str, &[u8])] = &[
");
    for path in &files {
        let id = path.file_stem().unwrap().to_string_lossy();
        let abs = std::fs::canonicalize(path).unwrap();
        out.push_str(&format!("    ({id:?}, include_bytes!({:?})),
", abs.display().to_string()));
    }
    out.push_str("];
");
    let abs = std::fs::canonicalize(&catalog).unwrap_or_else(|e| panic!("{} is missing: {e}", catalog.display()));
    out.push_str(&format!("pub static CATALOG: &str = include_str!({:?});
", abs.display().to_string()));
    let dest = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("sound_library.rs");
    std::fs::write(dest, out).unwrap();
}
