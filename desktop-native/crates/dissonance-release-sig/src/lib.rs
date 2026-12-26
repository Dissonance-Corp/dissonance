//! Who made a build of the desktop app (docs/desktop-code-signing.md, "The update signature").
//!
//! An installed app asks the server it talks to for a newer version, downloads what the
//! server names and, on Windows, runs it without asking. The server is not who makes the
//! builds: it can be any instance, and the one that publishes them holds only a token. So
//! every build is signed where it is made, by the release job, with a key the servers
//! never see, and the app carries the public half ([`TRUSTED`]). A server can then only
//! hand out builds the project made, for the platform that asks, byte for byte.
//!
//! What is signed (Ed25519) is these lines joined by `\n`, with no line break at the end:
//!
//! ```text
//! dissonance-desktop-update-v1
//! <client>      native
//! <version>     0.26.0
//! <platform>    windows-x86_64
//! <kind>        installer
//! <file name>   dissonance-0.26.0-windows-x86_64-setup.exe
//! <size>        bytes, in decimal
//! <sha256>      of the file, lowercase hex
//! ```
//!
//! The signature travels as base64 (64 bytes) beside the other fields of a release. The
//! address a file is downloaded from is not signed: whatever comes from it must have that
//! size and that hash.

use base64::Engine;
pub use ed25519_dalek::VerifyingKey;
use ed25519_dalek::{Signer, SigningKey};
use sha2::Digest;

/// The client these builds are of (the server also keeps the Electron app's).
pub const CLIENT: &str = "native";

const LABEL: &str = "dissonance-desktop-update-v1";

/// The public keys builds of this source tree accept updates from: one per line, base64 of
/// the 32 bytes; `#` starts a comment. More than one while a key is being replaced.
pub const TRUSTED: &str = include_str!("../../../update-signing-keys.pub");

/// A build as its signature describes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Build<'a> {
    pub client: &'a str,
    pub version: &'a str,
    pub platform: &'a str,
    pub kind: &'a str,
    pub file_name: &'a str,
    pub size: u64,
    pub sha256: &'a str,
}

/// Why a build is not taken.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Refusal {
    /// This build of the app carries no key: it takes no update at all.
    NoKeys,
    /// A field that could not have been signed (empty, odd characters, no size or hash).
    BadFields,
    /// No signature, or not one of a trusted key over these fields.
    BadSignature,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Refusal::NoKeys => "this build of the app has no update key",
            Refusal::BadFields => "the release is not described as a signed one is",
            Refusal::BadSignature => "not signed by a key this app trusts",
        })
    }
}

impl std::error::Error for Refusal {}

/// A field as a release has it: a short run of letters, digits and `. _ - +`. No spaces,
/// no line breaks (the fields are lines), nothing a path or a command line reads.
pub fn plain(field: &str) -> bool {
    !field.is_empty() && field.len() <= 160 && field.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
}

/// A name a downloaded build may be saved under: [`plain`], and neither hidden nor a step
/// up a folder.
pub fn file_name_ok(name: &str) -> bool {
    plain(name) && !name.starts_with('.') && !name.contains("..")
}

fn sha256_ok(hex: &str) -> bool {
    hex.len() == 64 && hex.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

impl Build<'_> {
    /// The bytes that are signed; `None` when a field could not be part of them.
    pub fn message(&self) -> Option<Vec<u8>> {
        let fields = [self.client, self.version, self.platform, self.kind];
        if !fields.iter().all(|f| plain(f)) || !file_name_ok(self.file_name) || self.size == 0 || !sha256_ok(self.sha256) {
            return None;
        }
        Some(format!("{LABEL}\n{}\n{}\n{}\n{}\n{}\n{}\n{}", self.client, self.version, self.platform, self.kind, self.file_name, self.size, self.sha256).into_bytes())
    }
}

/// The keys in a key file's text. A line that is not a key is skipped.
pub fn parse_keys(text: &str) -> Vec<VerifyingKey> {
    text.lines()
        .map(|line| line.split('#').next().unwrap_or("").trim())
        .filter(|line| !line.is_empty())
        .filter_map(|line| {
            let bytes: [u8; 32] = base64::engine::general_purpose::STANDARD.decode(line).ok()?.try_into().ok()?;
            VerifyingKey::from_bytes(&bytes).ok()
        })
        .collect()
}

/// The keys this build of the app trusts ([`TRUSTED`]).
pub fn trusted_keys() -> Vec<VerifyingKey> {
    parse_keys(TRUSTED)
}

/// Whether `signature` (base64) is one of `keys`' over `build`.
pub fn verify_with(keys: &[VerifyingKey], build: &Build, signature: &str) -> Result<(), Refusal> {
    if keys.is_empty() {
        return Err(Refusal::NoKeys);
    }
    let message = build.message().ok_or(Refusal::BadFields)?;
    let bytes: [u8; 64] =
        base64::engine::general_purpose::STANDARD.decode(signature.trim()).ok().and_then(|b| b.try_into().ok()).ok_or(Refusal::BadSignature)?;
    let signature = ed25519_dalek::Signature::from_bytes(&bytes);
    if keys.iter().any(|key| key.verify_strict(&message, &signature).is_ok()) {
        Ok(())
    } else {
        Err(Refusal::BadSignature)
    }
}

/// [`verify_with`] the keys this build trusts.
pub fn verify(build: &Build, signature: &str) -> Result<(), Refusal> {
    verify_with(&trusted_keys(), build, signature)
}

fn signing_key(private_key: &str) -> Result<SigningKey, String> {
    let bytes: [u8; 32] = base64::engine::general_purpose::STANDARD
        .decode(private_key.trim())
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or("the signing key is not 32 bytes in base64")?;
    Ok(SigningKey::from_bytes(&bytes))
}

/// Signs `build` with `private_key` (base64 of its 32 bytes): the signature, in base64.
pub fn sign(private_key: &str, build: &Build) -> Result<String, String> {
    let message = build.message().ok_or_else(|| Refusal::BadFields.to_string())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(signing_key(private_key)?.sign(&message).to_bytes()))
}

/// The public half of `private_key`, as a line of the key file.
pub fn public_key_of(private_key: &str) -> Result<String, String> {
    Ok(base64::engine::general_purpose::STANDARD.encode(signing_key(private_key)?.verifying_key().to_bytes()))
}

/// A new private key (base64 of 32 random bytes).
pub fn new_private_key() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).map_err(|e| e.to_string())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// A file's name, size and SHA-256, as its signature has them.
pub fn describe_file(path: &std::path::Path) -> std::io::Result<(String, u64, String)> {
    use std::io::Read;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
    let mut file = std::fs::File::open(path)?;
    let mut hasher = sha2::Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut size = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size += read as u64;
    }
    Ok((name, size, format!("{:x}", hasher.finalize())))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Keys of these tests only: the 32 bytes are "1" and "2" repeated.
    const KEY: &str = "MTExMTExMTExMTExMTExMTExMTExMTExMTExMTExMTE=";
    const OTHER: &str = "MjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjI=";
    const SHA: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    fn build() -> Build<'static> {
        Build {
            client: CLIENT,
            version: "0.26.0",
            platform: "windows-x86_64",
            kind: "installer",
            file_name: "dissonance-0.26.0-windows-x86_64-setup.exe",
            size: 48_211_968,
            sha256: SHA,
        }
    }

    fn keys(private: &str) -> Vec<VerifyingKey> {
        parse_keys(&public_key_of(private).unwrap())
    }

    #[test]
    fn signs_exactly_these_bytes() {
        let expected = format!("dissonance-desktop-update-v1\nnative\n0.26.0\nwindows-x86_64\ninstaller\ndissonance-0.26.0-windows-x86_64-setup.exe\n48211968\n{SHA}");
        assert_eq!(build().message().unwrap(), expected.into_bytes());
        // Ed25519 gives the same signature for the same key and bytes: a second
        // implementation can check itself against this one.
        assert_eq!(sign(KEY, &build()).unwrap(), sign(KEY, &build()).unwrap());
        assert_eq!(public_key_of(KEY).unwrap().len(), 44);
    }

    #[test]
    fn a_build_is_taken_only_as_it_was_signed() {
        let signature = sign(KEY, &build()).unwrap();
        let trusted = keys(KEY);
        assert_eq!(verify_with(&trusted, &build(), &signature), Ok(()));

        // Any field changed: another version, another platform's file, another file, a
        // file of another size or with other bytes.
        let changed = [
            Build { client: "electron", ..build() },
            Build { version: "0.27.0", ..build() },
            Build { version: "0.26.0-beta.1", ..build() },
            Build { platform: "linux-x86_64", ..build() },
            Build { kind: "package", ..build() },
            Build { file_name: "dissonance-0.26.0-windows-x86_64.zip", ..build() },
            Build { size: 48_211_969, ..build() },
            Build { sha256: "0f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08", ..build() },
        ];
        for other in changed {
            assert_eq!(verify_with(&trusted, &other, &signature), Err(Refusal::BadSignature), "{other:?}");
        }

        // No signature, half of one, not base64, or another key's.
        for bad in ["", "AAAA", "not base64 at all!", &signature[..40], &sign(OTHER, &build()).unwrap()] {
            assert_eq!(verify_with(&trusted, &build(), bad), Err(Refusal::BadSignature), "{bad}");
        }
        // A key the app doesn't carry signed it: the same.
        assert_eq!(verify_with(&keys(OTHER), &build(), &signature), Err(Refusal::BadSignature));
        // While a key is being replaced the app carries both.
        let both = parse_keys(&format!("{}\n{}", public_key_of(OTHER).unwrap(), public_key_of(KEY).unwrap()));
        assert_eq!(verify_with(&both, &build(), &signature), Ok(()));
    }

    #[test]
    fn an_app_without_a_key_takes_nothing() {
        let signature = sign(KEY, &build()).unwrap();
        assert_eq!(verify_with(&[], &build(), &signature), Err(Refusal::NoKeys));
    }

    #[test]
    fn fields_that_could_not_be_signed_are_refused_before_anything_else() {
        let trusted = keys(KEY);
        let odd = [
            Build { file_name: "..\\..\\Startup\\x.exe", ..build() },
            Build { file_name: "../x.exe", ..build() },
            Build { file_name: "C:\\Windows\\x.exe", ..build() },
            Build { file_name: "a\" & calc & \".exe", ..build() },
            Build { file_name: ".hidden.exe", ..build() },
            Build { file_name: "a..b.exe", ..build() },
            Build { file_name: "", ..build() },
            Build { version: "0.26.0\nnative", ..build() },
            Build { version: " 0.26.0", ..build() },
            Build { platform: "", ..build() },
            Build { size: 0, ..build() },
            Build { sha256: "", ..build() },
            Build { sha256: "9F86D081884C7D659A2FEAA0C55AD015A3BF4F1B2B0B822CD15D6C15B0F00A08", ..build() },
        ];
        for build in odd {
            assert!(build.message().is_none(), "{build:?}");
            assert!(sign(KEY, &build).is_err(), "{build:?}");
            assert_eq!(verify_with(&trusted, &build, "AAAA"), Err(Refusal::BadFields), "{build:?}");
        }
    }

    #[test]
    fn a_key_file_holds_keys_and_comments() {
        let public = public_key_of(KEY).unwrap();
        let text = format!("# the release key\n\n  {public}  # since 0.26.0\nnot a key\nAAAA\n");
        assert_eq!(parse_keys(&text), keys(KEY));
        assert!(parse_keys("# nothing yet\n").is_empty());
    }

    #[test]
    fn the_key_file_of_this_tree_has_only_keys_in_it() {
        let lines = TRUSTED.lines().map(|l| l.split('#').next().unwrap_or("").trim()).filter(|l| !l.is_empty()).count();
        assert_eq!(trusted_keys().len(), lines, "a line of update-signing-keys.pub is not a key");
    }

    #[test]
    fn a_new_key_signs_and_its_public_half_checks() {
        let private = new_private_key().unwrap();
        assert_ne!(private, new_private_key().unwrap());
        let signature = sign(&private, &build()).unwrap();
        assert_eq!(verify_with(&keys(&private), &build(), &signature), Ok(()));
        assert!(sign("too short", &build()).is_err());
    }

    #[test]
    fn a_file_is_described_by_its_name_size_and_hash() {
        let dir = std::env::temp_dir().join(format!("dissonance-sig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("setup.exe");
        std::fs::write(&path, b"test").unwrap();
        assert_eq!(describe_file(&path).unwrap(), ("setup.exe".to_string(), 4, SHA.to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
