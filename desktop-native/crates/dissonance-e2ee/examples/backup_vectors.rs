//! Writes the cases of `design/e2ee/backup.json` to stdout: the backup's keys and records
//! (docs/e2ee.md §15), for any other implementation to check itself against.
//!
//!   cargo run -p dissonance-e2ee --example backup_vectors > ../design/e2ee/backup.json
//!
//! `tests/vectors.rs` checks this crate against the file.

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use dissonance_e2ee::backup::{seal_record_with, wrap_root_with, RecoveryKey, RootKey};
use serde_json::{json, Value};

const ABOUT: &str = "The keys and records of a person's backup of their end-to-end encrypted conversations (docs/e2ee.md §15). Read by desktop-native/crates/dissonance-e2ee (tests/vectors.rs), which is also the web's implementation through WebAssembly. recoveryKeys: 32 bytes written as Crockford base32 (alphabet 0123456789ABCDEFGHJKMNPQRSTVWXYZ), most significant bits first, 52 characters (the last one carries 1 bit and 4 zero bits), in 13 groups of 4 separated by spaces; reading ignores case, spaces and dashes, and reads I and L as 1 and O as 0. wrapped: the root key sealed under HKDF-SHA256(salt 'dissonance-e2ee backup v1', ikm the recovery key, info 'wrap', 32 bytes) with XChaCha20-Poly1305, associated data 'dissonance-e2ee backup root' then a zero byte then the account id (UTF-8), laid out as version byte 1 || 24-byte nonce || ciphertext and tag. records: the content padded (4-byte big-endian length || content || zeros to a multiple of 256 bytes) and sealed the same way under HKDF-SHA256(same salt, ikm the root key, info 'records'), associated data 'dissonance-e2ee backup record' then a zero byte then the record id. refused: must not open. Bytes are base64.";

fn b64(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

fn main() {
    let keys: Vec<Value> = [[0u8; 32], [0xff; 32], core::array::from_fn(|i| i as u8), core::array::from_fn(|i| (i * 37 + 11) as u8)]
        .into_iter()
        .map(|bytes| json!({ "bytes": b64(&bytes), "text": RecoveryKey::from_bytes(bytes).to_text() }))
        .collect();

    let recovery = RecoveryKey::from_bytes(core::array::from_fn(|i| (i * 7 + 3) as u8));
    let root = RootKey::from_bytes(core::array::from_fn(|i| (200 - i) as u8));
    let nonce: [u8; 24] = core::array::from_fn(|i| (i * 13) as u8);
    let user = "4ac6b925-ff59-4d84-8cc3-f82ab8bbf3d5";
    let wrapped = wrap_root_with(&root, &recovery, user, &nonce);

    let records: Vec<Value> = [("m1", "até as 9 ☕".as_bytes().to_vec()), ("empty", Vec::new()), ("long", vec![b'x'; 300])]
        .into_iter()
        .map(|(id, content)| json!({ "id": id, "content": b64(&content), "sealed": b64(&seal_record_with(&root, id, &content, &nonce)) }))
        .collect();

    let changed = |mut bytes: Vec<u8>, at: usize| {
        bytes[at] ^= 1;
        b64(&bytes)
    };
    let record = seal_record_with(&root, "m1", b"x", &nonce);
    let newer = {
        let mut r = record.clone();
        r[0] = 2;
        b64(&r)
    };
    let file = json!({
        "about": ABOUT,
        "recoveryKeys": keys,
        "wrapped": {
            "recoveryKey": recovery.to_text(),
            "user": user,
            "root": b64(&root.to_bytes()),
            "nonce": b64(&nonce),
            "wrapped": b64(&wrapped),
        },
        "root": b64(&root.to_bytes()),
        "nonce": b64(&nonce),
        "records": records,
        "refused": [
            { "name": "the wrapped key with another account id", "kind": "wrapped", "user": "someone-else", "data": b64(&wrapped) },
            { "name": "the wrapped key with a bit changed", "kind": "wrapped", "user": user, "data": changed(wrapped.clone(), 30) },
            { "name": "a record under another id", "kind": "record", "id": "m2", "data": b64(&record) },
            { "name": "a record with a bit changed", "kind": "record", "id": "m1", "data": changed(record.clone(), record.len() - 1) },
            { "name": "a record from a newer version", "kind": "record", "id": "m1", "data": newer },
        ],
    });
    println!("{}", serde_json::to_string_pretty(&file).unwrap());
}
