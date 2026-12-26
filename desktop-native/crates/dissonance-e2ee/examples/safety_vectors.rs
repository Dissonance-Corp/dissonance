//! Writes the cases of `design/e2ee/safety.json` to stdout: safety numbers (docs/e2ee.md §6)
//! for any other implementation to check itself against.
//!
//!   cargo run -p dissonance-e2ee --example safety_vectors > ../design/e2ee/safety.json
//!
//! `tests/vectors.rs` checks this crate against the file.

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use dissonance_e2ee::safety::{fingerprint, safety_number};
use serde_json::{json, Value};

const ABOUT: &str = "Safety numbers of end-to-end encrypted conversations (docs/e2ee.md §6), what two people compare to know that their apps encrypt for each other's real devices. Read by desktop-native/crates/dissonance-e2ee (tests/vectors.rs), which is also the web's implementation through WebAssembly. A person's part: sort their devices' public signing keys (bytes) and drop repeats; keys = for each key, its length as 2 bytes big endian, then the key; input = 0 as 2 bytes big endian (the version) || keys || the account id in UTF-8; hash = SHA-512(input), then 5200 times hash = SHA-512(hash || keys); take the first 30 bytes, in 6 pieces of 5, each read as a big-endian number modulo 100000 and written with 5 digits. The safety number is the two people's 30 digits, the one with the smaller account id (compared as strings) first. scannable (base64) is 0 as 2 bytes, then the two people's 30 bytes in the same order. Keys are base64.";

fn person(user: &str, keys: &[Vec<u8>]) -> Value {
    json!({ "user": user, "keys": keys.iter().map(|k| B64.encode(k)).collect::<Vec<_>>() })
}

fn case(name: &str, a: (&str, Vec<Vec<u8>>), b: (&str, Vec<Vec<u8>>)) -> Value {
    let (fa, fb) = (fingerprint(a.0, &a.1), fingerprint(b.0, &b.1));
    let number = safety_number((a.0, &fa), (b.0, &fb));
    json!({
        "name": name,
        "a": person(a.0, &a.1),
        "b": person(b.0, &b.1),
        "aDigits": fa.digits(),
        "bDigits": fb.digits(),
        "digits": number.digits,
        "scannable": B64.encode(&number.scannable),
    })
}

fn key(seed: u8) -> Vec<u8> {
    (0..32u8).map(|i| i.wrapping_mul(31).wrapping_add(seed)).collect()
}

fn main() {
    let ana = "4ac6b925-ff59-4d84-8cc3-f82ab8bbf3d5";
    let bruno = "63eb40fb-ff05-4efe-9b7e-5c68b6b86ec0";
    let cases = vec![
        case("one device each", (ana, vec![key(1)]), (bruno, vec![key(2)])),
        case("the same two, asked from the other side", (bruno, vec![key(2)]), (ana, vec![key(1)])),
        case("two devices on one side, in either order", (ana, vec![key(3), key(1)]), (bruno, vec![key(2)])),
        case("a key repeated counts once", (ana, vec![key(1), key(3), key(1)]), (bruno, vec![key(2)])),
        case("three devices each", (ana, vec![key(1), key(3), key(5)]), (bruno, vec![key(2), key(4), key(6)])),
        case("account ids that are not UUIDs", ("ana", vec![key(1)]), ("ânia ☕", vec![key(2)])),
        // docs/federation.md 9.3: someone of another instance than the hub goes in as user@domain
        // (design/e2ee/identity.json), the same on every side of the conversation.
        case(
            "someone of another instance",
            (ana, vec![key(1)]),
            ("63eb40fb-ff05-4efe-9b7e-5c68b6b86ec0@b.example", vec![key(2)]),
        ),
    ];
    let file = json!({ "about": ABOUT, "cases": cases });
    println!("{}", serde_json::to_string_pretty(&file).unwrap());
}
