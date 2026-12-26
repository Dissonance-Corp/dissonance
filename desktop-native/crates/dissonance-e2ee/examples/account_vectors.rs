//! Writes the cases of `design/e2ee/account.json` to stdout: the account key, a device's
//! signature by it, and a person's safety-number part with one (docs/e2ee.md §15), for any
//! other implementation to check itself against.
//!
//!   cargo run -p dissonance-e2ee --example account_vectors > ../design/e2ee/account.json
//!
//! `tests/vectors.rs` checks this crate against the file.

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use dissonance_e2ee::account::{self, AccountKey};
use dissonance_e2ee::backup::RootKey;
use serde_json::json;

const ABOUT: &str = "A person's account key (docs/e2ee.md §15). Read by desktop-native/crates/dissonance-e2ee (tests/vectors.rs), which is also the web's implementation through WebAssembly. accountKey: the Ed25519 (RFC 8032) key whose 32-byte seed is HKDF-SHA256(salt 'dissonance-e2ee backup v1', ikm the backup's root key, info 'account', 32 bytes); public is its public key. devices: each signature is Ed25519 by the account key over 'dissonance-e2ee device v1', a zero byte, then for the account id, the device id (UTF-8) and the device's signing key, each: its length (2 bytes, big endian) then its bytes; statement is those bytes. refused: must not check (strict Ed25519 verification). fingerprint: a person's part of a safety number when they have an account key: the construction of design/e2ee/safety.json with version 1 instead of 0 in the input and the account public key as the only key; digits as there. Bytes are base64.";

fn b64(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

fn main() {
    let root = RootKey::from_bytes(core::array::from_fn(|i| (200 - i) as u8));
    let key = AccountKey::from_root(&root);
    let public = key.public();
    let user = "4ac6b925-ff59-4d84-8cc3-f82ab8bbf3d5";
    let devices: Vec<_> = [("6f1e2d3c-0001-4a5b-8c7d-9e0f1a2b3c4d", [7u8; 32]), ("laptop", core::array::from_fn(|i| i as u8))]
        .into_iter()
        .map(|(device, signing)| {
            json!({
                "user": user,
                "device": device,
                "signingKey": b64(&signing),
                "statement": b64(&account::statement(user, device, &signing)),
                "signature": b64(&key.sign_device(user, device, &signing)),
            })
        })
        .collect();
    let signing = [7u8; 32];
    let device = "6f1e2d3c-0001-4a5b-8c7d-9e0f1a2b3c4d";
    let signature = key.sign_device(user, device, &signing);
    let mut changed = signature;
    changed[0] ^= 1;
    let other = AccountKey::from_root(&RootKey::from_bytes([1; 32]));
    let file = json!({
        "about": ABOUT,
        "root": b64(&root.to_bytes()),
        "public": b64(&public),
        "devices": devices,
        "refused": [
            { "name": "another device id", "user": user, "device": "laptop", "signingKey": b64(&signing), "signature": b64(&signature), "public": b64(&public) },
            { "name": "another account id", "user": "someone-else", "device": device, "signingKey": b64(&signing), "signature": b64(&signature), "public": b64(&public) },
            { "name": "another signing key", "user": user, "device": device, "signingKey": b64(&[8u8; 32]), "signature": b64(&signature), "public": b64(&public) },
            { "name": "another account key", "user": user, "device": device, "signingKey": b64(&signing), "signature": b64(&signature), "public": b64(&other.public()) },
            { "name": "a bit changed", "user": user, "device": device, "signingKey": b64(&signing), "signature": b64(&changed), "public": b64(&public) },
        ],
        "fingerprint": { "user": user, "public": b64(&public), "digits": account::fingerprint(user, &public).digits() },
    });
    println!("{}", serde_json::to_string_pretty(&file).unwrap());
}
