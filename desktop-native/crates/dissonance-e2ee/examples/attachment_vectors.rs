//! Writes the cases of `design/e2ee/attachment.json` to stdout: how a file of an encrypted
//! message is laid out (docs/e2ee.md §7), for any other implementation to check itself
//! against. Run it again only if the layout changes (which needs a new version byte):
//!
//!   cargo run -p dissonance-e2ee --example attachment_vectors > ../design/e2ee/attachment.json
//!
//! `tests/vectors.rs` checks this crate against the file.

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use dissonance_e2ee::attachment::{seal_with, PIECE};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const ABOUT: &str = "A file of an end-to-end encrypted message (docs/e2ee.md §7), as it is uploaded. Read by desktop-native/crates/dissonance-e2ee (tests/vectors.rs), which is also the web's implementation through WebAssembly. Layout: byte 0 is the version (1); bytes 1 to 7 are random; then the file in pieces of up to 65536 bytes, each encrypted with AES-256-GCM and followed by its 16-byte tag. Every piece is full but the last; an empty file is one empty piece. The nonce of piece i (from 0) is the 7 random bytes, then i as 4 bytes big endian, then one byte: 1 for the last piece, 0 for the others. The associated data of every piece is the 8-byte header. The message carries the key and the SHA-256 of the uploaded bytes. opens: sealing `file` with `key` and `random` gives exactly `sealed`, and opening `sealed` with `key` and its SHA-256 gives `file`. Large cases give lengths and hashes instead of bytes: byte i of the file is i mod 251. refused: opening `sealed` with `key` and `sha256` must fail (in most of them the hash given is the hash of the changed bytes, so the encryption alone has to refuse it). Bytes are base64.";

fn b64(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

fn sha256(bytes: &[u8]) -> Vec<u8> {
    Sha256::digest(bytes).to_vec()
}

fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

const KEY: [u8; 32] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31,
];
const RANDOM: [u8; 7] = [0xa1, 0xb2, 0xc3, 0xd4, 0xe5, 0xf6, 0x07];

fn small(name: &str, file: &[u8]) -> Value {
    let sealed = seal_with(file, &KEY, &RANDOM).unwrap();
    json!({ "name": name, "key": b64(&KEY), "random": b64(&RANDOM), "file": b64(file), "sealed": b64(&sealed) })
}

fn large(name: &str, len: usize) -> Value {
    let sealed = seal_with(&pattern(len), &KEY, &RANDOM).unwrap();
    json!({
        "name": name, "key": b64(&KEY), "random": b64(&RANDOM),
        "fileLength": len, "sealedLength": sealed.len(), "sealedSha256": b64(&sha256(&sealed)),
    })
}

fn refused(name: &str, sealed: &[u8], key: &[u8; 32], hash: &[u8]) -> Value {
    json!({ "name": name, "key": b64(key), "sha256": b64(hash), "sealed": b64(sealed) })
}

fn main() {
    let opens = vec![
        small("an empty file", b""),
        small("one byte", b"a"),
        small("a short text", "até as 9 ☕".as_bytes()),
        large("one byte short of a piece", PIECE - 1),
        large("exactly one piece", PIECE),
        large("one piece and one byte", PIECE + 1),
        large("three pieces and a bit", 3 * PIECE + 77),
    ];

    let original = seal_with(b"see you at 9", &KEY, &RANDOM).unwrap();
    let changed = |change: &dyn Fn(&mut Vec<u8>)| {
        let mut bytes = original.clone();
        change(&mut bytes);
        bytes
    };
    let rehashed = |name: &str, bytes: Vec<u8>| refused(name, &bytes, &KEY, &sha256(&bytes));
    let mut other_key = KEY;
    other_key[31] ^= 1;
    let refused = vec![
        refused("the hash in the message is of another file", &original, &KEY, &sha256(b"another file")),
        refused("another key", &original, &other_key, &sha256(&original)),
        rehashed("a bit of the encrypted file changed", changed(&|b| b[9] ^= 1)),
        rehashed("a bit of the tag changed", changed(&|b| *b.last_mut().unwrap() ^= 1)),
        rehashed("a bit of the random bytes changed", changed(&|b| b[3] ^= 1)),
        rehashed("a version this layout does not know", changed(&|b| b[0] = 2)),
        rehashed("cut short", changed(&|b| b.truncate(b.len() - 1))),
        rehashed("a byte added at the end", changed(&|b| b.push(0))),
        rehashed("only the header", changed(&|b| b.truncate(8))),
        rehashed("nothing", Vec::new()),
    ];

    let file = json!({ "about": ABOUT, "opens": opens, "refused": refused });
    println!("{}", serde_json::to_string_pretty(&file).unwrap());
}
