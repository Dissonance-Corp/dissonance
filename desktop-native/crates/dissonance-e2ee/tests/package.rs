//! The web app runs this crate as a WebAssembly package that is committed to the
//! repository (`frontend/src/e2ee/pkg`), not built on deploy. This test fails while that
//! package is older than the code here, so the web never runs something else than what
//! the native app links.
//!
//! To fix it: `node frontend/scripts/build-e2ee.mjs`, and commit `frontend/src/e2ee/pkg`
//! (see `dissonance-e2ee-wasm/README.md`).

use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The crates whose code ends up in the package.
const CRATES: [&str; 2] = ["crates/dissonance-e2ee", "crates/dissonance-e2ee-wasm"];

fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap().map(Result::unwrap) {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

/// The same hash as `frontend/scripts/e2ee-source.mjs`: each file's path (relative to
/// `desktop-native/`, forward slashes, sorted) and content (line endings as LF), each
/// followed by a zero byte.
fn source_hash(native: &Path) -> String {
    let mut files = Vec::new();
    for krate in CRATES {
        files.push(native.join(krate).join("Cargo.toml"));
        rust_files(&native.join(krate).join("src"), &mut files);
    }
    let mut named: Vec<(String, PathBuf)> =
        files.into_iter().map(|path| (path.strip_prefix(native).unwrap().to_string_lossy().replace('\\', "/"), path)).collect();
    named.sort();

    let mut hash = Sha256::new();
    for (name, path) in named {
        let content = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        hash.update(name.as_bytes());
        hash.update([0]);
        hash.update(content.as_bytes());
        hash.update([0]);
    }
    hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn the_web_package_was_built_from_this_code() {
    let native = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let recorded = native.join("../frontend/src/e2ee/pkg/source-hash.txt");
    let Ok(recorded) = fs::read_to_string(&recorded) else {
        // The crate on its own, without the web app next to it.
        return;
    };
    assert_eq!(
        recorded.trim(),
        source_hash(&native),
        "the web's package is out of date: run `node frontend/scripts/build-e2ee.mjs` and commit frontend/src/e2ee/pkg"
    );
}
