//! Safety numbers (docs/e2ee.md §6): what two people compare, in person or over another
//! channel, to know that the keys their apps encrypt for are really each other's.
//!
//! The server hands out every device's public signing key. A server that wanted to read a
//! conversation would list a device of its own under someone's name. Two people who read
//! the same number on their screens know that each one's devices, as the other's app sees
//! them, are the ones the other really has.
//!
//! A person without an account key is the set of their devices' keys: a new device, or one
//! that leaves, changes their part of the number. A person with one (docs/e2ee.md §15) is
//! that key alone (`account::fingerprint`): the same construction with version 1 in the
//! input, so it is never the fingerprint of a set of devices.
//!
//! The construction is Signal's numeric fingerprint, with a set of keys where Signal has one:
//!
//! ```text
//! keys     the person's device signing keys, sorted, without repeats
//! input    version (2 bytes, big endian, 0)
//!          || for each key: its length (2 bytes, big endian) || the key
//!          || the account id (UTF-8)
//! hash     SHA-512(input), then 5200 times: hash = SHA-512(hash || keys part of input)
//! digits   the first 30 bytes of the hash in 6 pieces of 5; each piece, read as a
//!          big-endian number, modulo 100000, written with 5 digits
//! ```
//!
//! The number of a pair is the two people's 30 digits, the one of the smaller account id
//! first, so both read the same 60 digits. `scannable` is what a QR code would carry: the
//! version and the first 30 bytes of each hash, in the same order.

use sha2::{Digest, Sha512};

/// The version of this construction, in the input and in `scannable`.
pub const VERSION: u16 = 0;
/// In the input instead of `VERSION` when the key is a person's account key.
pub const ACCOUNT_VERSION: u16 = 1;
const ITERATIONS: usize = 5200;
/// Bytes of a person's hash that count.
const USED: usize = 30;

/// A person's part of a safety number.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Fingerprint(pub [u8; USED]);

impl Fingerprint {
    /// The 30 digits of this person.
    pub fn digits(&self) -> String {
        self.0
            .chunks(5)
            .map(|piece| {
                let n = piece.iter().fold(0u64, |n, b| (n << 8) | u64::from(*b));
                format!("{:05}", n % 100_000)
            })
            .collect()
    }
}

/// What two people compare.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SafetyNumber {
    /// 60 digits.
    pub digits: String,
    /// What a QR code of it carries.
    pub scannable: Vec<u8>,
}

/// A person's fingerprint: their account id and their devices' public signing keys.
pub fn fingerprint(user: &str, keys: &[Vec<u8>]) -> Fingerprint {
    fingerprint_of(VERSION, user, keys)
}

pub(crate) fn fingerprint_of(version: u16, user: &str, keys: &[Vec<u8>]) -> Fingerprint {
    let mut keys: Vec<&[u8]> = keys.iter().map(Vec::as_slice).collect();
    keys.sort();
    keys.dedup();
    let mut part = Vec::new();
    for key in keys {
        // A signing key is 32 bytes; 2 bytes hold any length a key could have.
        part.extend_from_slice(&(key.len() as u16).to_be_bytes());
        part.extend_from_slice(key);
    }
    let mut hash = Sha512::new().chain_update(version.to_be_bytes()).chain_update(&part).chain_update(user.as_bytes()).finalize();
    for _ in 0..ITERATIONS {
        hash = Sha512::new().chain_update(hash).chain_update(&part).finalize();
    }
    let mut used = [0u8; USED];
    used.copy_from_slice(&hash[..USED]);
    Fingerprint(used)
}

/// The safety number of two people: the same, whichever of them asks.
pub fn safety_number(a: (&str, &Fingerprint), b: (&str, &Fingerprint)) -> SafetyNumber {
    let (first, second) = if a.0 <= b.0 { (a.1, b.1) } else { (b.1, a.1) };
    let mut scannable = VERSION.to_be_bytes().to_vec();
    scannable.extend_from_slice(&first.0);
    scannable.extend_from_slice(&second.0);
    SafetyNumber { digits: first.digits() + &second.digits(), scannable }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u8) -> Vec<u8> {
        vec![n; 32]
    }

    #[test]
    fn both_people_read_the_same_number() {
        let (ana, bruno) = (fingerprint("ana", &[key(1), key(2)]), fingerprint("bruno", &[key(3)]));
        let from_ana = safety_number(("ana", &ana), ("bruno", &bruno));
        let from_bruno = safety_number(("bruno", &bruno), ("ana", &ana));
        assert_eq!(from_ana, from_bruno);
        assert_eq!(from_ana.digits.len(), 60);
        assert!(from_ana.digits.chars().all(|c| c.is_ascii_digit()));
        assert_eq!(&from_ana.digits[..30], ana.digits());
        assert_eq!(from_ana.scannable.len(), 2 + 60);
    }

    #[test]
    fn the_order_of_the_devices_does_not_matter_but_each_device_does() {
        let base = fingerprint("ana", &[key(1), key(2)]);
        assert_eq!(fingerprint("ana", &[key(2), key(1)]), base);
        assert_eq!(fingerprint("ana", &[key(2), key(1), key(1)]), base);
        // A device more, a device less, another key, another account: another number.
        assert_ne!(fingerprint("ana", &[key(1), key(2), key(3)]), base);
        assert_ne!(fingerprint("ana", &[key(1)]), base);
        assert_ne!(fingerprint("ana", &[key(1), key(4)]), base);
        assert_ne!(fingerprint("bruno", &[key(1), key(2)]), base);
    }

    #[test]
    fn keys_cannot_be_shifted_into_one_another() {
        // The same bytes split into keys another way are another set of devices.
        let joined = fingerprint("ana", &[[key(1), key(2)].concat()]);
        assert_ne!(joined, fingerprint("ana", &[key(1), key(2)]));
    }
}
