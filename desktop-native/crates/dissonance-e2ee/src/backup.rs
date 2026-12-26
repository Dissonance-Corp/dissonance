//! The keys of a person's backup (docs/e2ee.md §15): the recovery key they write down, the
//! root key it wraps, and the records the root key seals.
//!
//! ```text
//! recovery key (32 random bytes, written down as 52 characters)
//!   └─ HKDF-SHA256 ─▶ wrapping key ── wraps ─▶ root key (32 random bytes)
//!                                               └─ HKDF-SHA256 ─▶ record key ── seals ─▶ records
//! ```
//!
//! - Every HKDF uses the salt `dissonance-e2ee backup v1` and an `info` naming its use:
//!   `wrap` and `records`.
//! - Wrapping and sealing are XChaCha20-Poly1305 with a random 24-byte nonce, laid out as
//!   `version (1) || nonce (24) || ciphertext and tag`.
//! - The wrapped root key has the associated data `dissonance-e2ee backup root\0` and the
//!   account id: a wrapped key cannot be passed off as another account's.
//! - A record has the associated data `dissonance-e2ee backup record\0` and its id: a
//!   record moved to another id does not open.
//! - A record's content is padded before it is sealed (a 4-byte big-endian length, the
//!   content, zeros to a multiple of 256 bytes), so the server learns its size only roughly.
//!
//! Nothing here is ours but this layout: the primitives are RustCrypto's.

use chacha20poly1305::aead::{Aead, KeyInit, OsRng, Payload};
use chacha20poly1305::{AeadCore, XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::{Error, Result};

/// The layout of what this module seals (the `version` the server keeps with a wrapped root key).
pub const VERSION: u8 = 1;
const SALT: &[u8] = b"dissonance-e2ee backup v1";
const NONCE: usize = 24;
const ROOT_AAD: &[u8] = b"dissonance-e2ee backup root\0";
const RECORD_AAD: &[u8] = b"dissonance-e2ee backup record\0";
/// Records are padded to a multiple of this.
pub const PADDING: usize = 256;
/// Crockford's base32 alphabet.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// Characters of a written recovery key.
const CHARS: usize = 52;

fn refused(what: &str) -> Error {
    Error::Unreadable(format!("backup: {what}"))
}

fn derive(ikm: &[u8; 32], info: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    // 32 bytes from HKDF-SHA256 never fails.
    Hkdf::<Sha256>::new(Some(SALT), ikm).expand(info, &mut out).expect("32 bytes of HKDF");
    out
}

fn seal(key: &[u8; 32], aad: &[u8], plaintext: &[u8]) -> Vec<u8> {
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    seal_with(key, &nonce, aad, plaintext)
}

fn seal_with(key: &[u8; 32], nonce: &XNonce, aad: &[u8], plaintext: &[u8]) -> Vec<u8> {
    let cipher = XChaCha20Poly1305::new(key.into());
    // Encrypting in memory with a valid key never fails.
    let sealed = cipher.encrypt(nonce, Payload { msg: plaintext, aad }).expect("XChaCha20-Poly1305");
    let mut out = Vec::with_capacity(1 + NONCE + sealed.len());
    out.push(VERSION);
    out.extend_from_slice(nonce);
    out.extend_from_slice(&sealed);
    out
}

fn open(key: &[u8; 32], aad: &[u8], sealed: &[u8], what: &str) -> Result<Vec<u8>> {
    match sealed.first() {
        None => return Err(refused(&format!("{what} is empty"))),
        Some(&VERSION) => {}
        Some(_) => return Err(refused(&format!("{what} was made by a newer version"))),
    }
    let Some(rest) = sealed.get(1..).filter(|r| r.len() > NONCE) else { return Err(refused(&format!("{what} is too short"))) };
    let (nonce, body) = rest.split_at(NONCE);
    XChaCha20Poly1305::new(key.into())
        .decrypt(XNonce::from_slice(nonce), Payload { msg: body, aad })
        .map_err(|_| refused(&format!("{what} does not open with this key")))
}

// -- the recovery key -------------------------------------------------------------------------

/// What a person writes down. It never leaves the device that shows it.
#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct RecoveryKey([u8; 32]);

impl std::fmt::Debug for RecoveryKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RecoveryKey(…)")
    }
}

impl RecoveryKey {
    pub fn generate() -> Self {
        let mut bytes = [0u8; 32];
        chacha20poly1305::aead::rand_core::RngCore::fill_bytes(&mut OsRng, &mut bytes);
        Self(bytes)
    }

    #[doc(hidden)]
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// 52 characters of Crockford's base32 in 13 groups of 4, separated by spaces.
    pub fn to_text(&self) -> String {
        let mut chars = Vec::with_capacity(CHARS);
        let (mut acc, mut bits) = (0u32, 0u32);
        for byte in self.0 {
            acc = (acc << 8) | u32::from(byte);
            bits += 8;
            while bits >= 5 {
                bits -= 5;
                chars.push(ALPHABET[((acc >> bits) & 31) as usize]);
            }
        }
        // The last 1 bit, padded with 4 zero bits.
        chars.push(ALPHABET[((acc << (5 - bits)) & 31) as usize]);
        acc.zeroize();
        chars.chunks(4).map(|group| String::from_utf8_lossy(group).into_owned()).collect::<Vec<_>>().join(" ")
    }

    /// Reads a written recovery key: any case, spaces and dashes ignored, and the letters
    /// people mix up read as Crockford's base32 says (I and L as 1, O as 0). A typo makes
    /// a key that does not open the backup, which [`unwrap_root`] says.
    pub fn parse(text: &str) -> Result<Self> {
        let mut values = Vec::with_capacity(CHARS);
        for c in text.chars().filter(|c| !c.is_whitespace() && *c != '-') {
            let c = match c.to_ascii_uppercase() {
                'I' | 'L' => '1',
                'O' => '0',
                c => c,
            };
            let value = ALPHABET.iter().position(|a| char::from(*a) == c).ok_or_else(|| refused("the recovery key has a character it cannot have"))?;
            values.push(value as u32);
        }
        if values.len() != CHARS {
            return Err(refused("the recovery key has 52 characters"));
        }
        let mut bytes = [0u8; 32];
        let (mut acc, mut bits, mut at) = (0u32, 0u32, 0usize);
        for value in &values[..CHARS - 1] {
            acc = (acc << 5) | value;
            bits += 5;
            if bits >= 8 {
                bits -= 8;
                bytes[at] = (acc >> bits) as u8;
                at += 1;
            }
        }
        // 51 characters gave 31 bytes and 3 bits; the last one holds 1 bit more and 4 zeros.
        let last = values[CHARS - 1];
        if last & 0b1111 != 0 {
            return Err(refused("the recovery key does not end as one can"));
        }
        bytes[31] = (((acc << 1) | (last >> 4)) & 0xff) as u8;
        acc.zeroize();
        Ok(Self(bytes))
    }
}

// -- the root key -----------------------------------------------------------------------------

/// What encrypts the backup. Kept by every device that has the backup open; the server has it
/// only wrapped.
#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct RootKey([u8; 32]);

impl std::fmt::Debug for RootKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RootKey(…)")
    }
}

impl RootKey {
    pub fn generate() -> Self {
        let mut bytes = [0u8; 32];
        chacha20poly1305::aead::rand_core::RngCore::fill_bytes(&mut OsRng, &mut bytes);
        Self(bytes)
    }

    /// The bytes, for the device's own store (which seals them, docs/e2ee.md §8).
    pub fn to_bytes(&self) -> [u8; 32] {
        self.0
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    fn record_key(&self) -> [u8; 32] {
        derive(&self.0, b"records")
    }

    /// The seed of the account key (`account::AccountKey`).
    pub(crate) fn account_seed(&self) -> [u8; 32] {
        derive(&self.0, b"account")
    }
}

fn root_aad(user: &str) -> Vec<u8> {
    [ROOT_AAD, user.as_bytes()].concat()
}

/// The root key wrapped under the recovery key, for the server to keep.
pub fn wrap_root(root: &RootKey, recovery: &RecoveryKey, user: &str) -> Vec<u8> {
    let mut wrapping = derive(&recovery.0, b"wrap");
    let wrapped = seal(&wrapping, &root_aad(user), &root.0);
    wrapping.zeroize();
    wrapped
}

#[doc(hidden)]
pub fn wrap_root_with(root: &RootKey, recovery: &RecoveryKey, user: &str, nonce: &[u8; NONCE]) -> Vec<u8> {
    let mut wrapping = derive(&recovery.0, b"wrap");
    let wrapped = seal_with(&wrapping, XNonce::from_slice(nonce), &root_aad(user), &root.0);
    wrapping.zeroize();
    wrapped
}

/// The root key, from what the server kept and the recovery key the person typed. A wrong key
/// (or one of another account) is refused.
pub fn unwrap_root(wrapped: &[u8], recovery: &RecoveryKey, user: &str) -> Result<RootKey> {
    let mut wrapping = derive(&recovery.0, b"wrap");
    let opened = open(&wrapping, &root_aad(user), wrapped, "the backup key");
    wrapping.zeroize();
    let mut opened = opened?;
    let bytes: [u8; 32] = opened.as_slice().try_into().map_err(|_| refused("the backup key is not 32 bytes"))?;
    opened.zeroize();
    Ok(RootKey(bytes))
}

// -- records ----------------------------------------------------------------------------------

fn record_aad(id: &str) -> Vec<u8> {
    [RECORD_AAD, id.as_bytes()].concat()
}

fn padded(content: &[u8]) -> Vec<u8> {
    let length = content.len() + 4;
    let mut out = Vec::with_capacity(length.div_ceil(PADDING) * PADDING);
    out.extend_from_slice(&(content.len() as u32).to_be_bytes());
    out.extend_from_slice(content);
    out.resize(length.div_ceil(PADDING) * PADDING, 0);
    out
}

/// One record of the backup (a message, a line about devices, a verification), under `id`.
pub fn seal_record(root: &RootKey, id: &str, content: &[u8]) -> Vec<u8> {
    let mut key = root.record_key();
    let mut plain = padded(content);
    let sealed = seal(&key, &record_aad(id), &plain);
    plain.zeroize();
    key.zeroize();
    sealed
}

#[doc(hidden)]
pub fn seal_record_with(root: &RootKey, id: &str, content: &[u8], nonce: &[u8; NONCE]) -> Vec<u8> {
    let mut key = root.record_key();
    let sealed = seal_with(&key, XNonce::from_slice(nonce), &record_aad(id), &padded(content));
    key.zeroize();
    sealed
}

/// What a record holds. Refuses one that was changed, moved to another id, or sealed with
/// another root key.
pub fn open_record(root: &RootKey, id: &str, sealed: &[u8]) -> Result<Vec<u8>> {
    let mut key = root.record_key();
    let opened = open(&key, &record_aad(id), sealed, "a backup record");
    key.zeroize();
    let mut plain = opened?;
    let length = plain.get(..4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let content = match length {
        Some(length) if 4 + length <= plain.len() && plain[4 + length..].iter().all(|b| *b == 0) => plain[4..4 + length].to_vec(),
        _ => {
            plain.zeroize();
            return Err(refused("a backup record is not laid out as it should be"));
        }
    };
    plain.zeroize();
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recovery_key_is_written_and_read_back() {
        for _ in 0..50 {
            let key = RecoveryKey::generate();
            let text = key.to_text();
            assert_eq!(text.len(), 52 + 12);
            assert_eq!(text.split(' ').count(), 13);
            assert!(text.split(' ').all(|g| g.len() == 4));
            assert_eq!(RecoveryKey::parse(&text).unwrap(), key);
        }
    }

    #[test]
    fn a_recovery_key_reads_as_people_type_it() {
        let key = RecoveryKey::from_bytes([0x5a; 32]);
        let text = key.to_text();
        let typed = text.to_lowercase().replace(' ', "-").replace('1', "l").replace('0', "o");
        assert_eq!(RecoveryKey::parse(&typed).unwrap(), key);
        assert_eq!(RecoveryKey::parse(&format!("  {}  ", text.replace(' ', ""))).unwrap(), key);
        // Too short, too long, a character not in the alphabet, a last character with bits set.
        assert!(RecoveryKey::parse(&text[..text.len() - 1]).is_err());
        assert!(RecoveryKey::parse(&format!("{text}0")).is_err());
        assert!(RecoveryKey::parse(&text.replacen(&text[..1], "U", 1)).is_err());
        let last_bits_set = format!("{}Z", &text.replace(' ', "")[..51]);
        assert!(RecoveryKey::parse(&last_bits_set).is_err());
    }

    #[test]
    fn the_root_key_opens_only_with_its_recovery_key_and_account() {
        let (root, recovery) = (RootKey::generate(), RecoveryKey::generate());
        let wrapped = wrap_root(&root, &recovery, "ana");
        assert_eq!(unwrap_root(&wrapped, &recovery, "ana").unwrap(), root);
        assert!(unwrap_root(&wrapped, &RecoveryKey::generate(), "ana").is_err());
        assert!(unwrap_root(&wrapped, &recovery, "bruno").is_err());
        let mut changed = wrapped.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert!(unwrap_root(&changed, &recovery, "ana").is_err());
        // A new recovery key wraps the same root key.
        let other = RecoveryKey::generate();
        assert_eq!(unwrap_root(&wrap_root(&root, &other, "ana"), &other, "ana").unwrap(), root);
    }

    #[test]
    fn a_record_opens_only_under_its_id_and_root_key_and_hides_its_exact_size() {
        let root = RootKey::generate();
        let sealed = seal_record(&root, "m1", b"ate as 9");
        assert_eq!(open_record(&root, "m1", &sealed).unwrap(), b"ate as 9");
        assert!(open_record(&root, "m2", &sealed).is_err());
        assert!(open_record(&RootKey::generate(), "m1", &sealed).is_err());
        // Short or a little longer: the same size on the server.
        assert_eq!(seal_record(&root, "m", b"").len(), seal_record(&root, "m", &[7; 200]).len());
        assert_ne!(seal_record(&root, "m", &[7; 200]).len(), seal_record(&root, "m", &[7; 300]).len());
        assert!(!sealed.windows(8).any(|w| w == b"ate as 9"));
    }

    #[test]
    fn something_from_a_newer_version_is_refused_as_such() {
        let root = RootKey::generate();
        let mut sealed = seal_record(&root, "m1", b"x");
        sealed[0] = 2;
        assert!(open_record(&root, "m1", &sealed).unwrap_err().to_string().contains("newer version"));
    }

    #[test]
    fn keys_never_show_in_a_log() {
        assert_eq!(format!("{:?}", RecoveryKey::from_bytes([1; 32])), "RecoveryKey(…)");
        assert_eq!(format!("{:?}", RootKey::from_bytes([1; 32])), "RootKey(…)");
    }
}
