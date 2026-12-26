//! A person's account key (docs/e2ee.md §15): one Ed25519 key per person, that signs each
//! of their devices, so the others check a person's devices against one key instead of
//! trusting the server's list, and compare one key in the safety number.
//!
//! ```text
//! root key of the backup
//!   └─ HKDF-SHA256 (salt `dissonance-e2ee backup v1`, info `account`) ─▶ 32-byte Ed25519 seed
//! ```
//!
//! Every device that opened the backup derives the same key; its public half goes to the
//! server. A device's signature is Ed25519 (RFC 8032) by the account key over:
//!
//! ```text
//! `dissonance-e2ee device v1` || 0x00
//! || length of the account id (2 bytes, big endian) || account id (UTF-8)
//! || length of the device id (2 bytes, big endian)  || device id (UTF-8)
//! || length of the signing key (2 bytes, big endian) || the device's MLS signing key
//! ```
//!
//! A signature binds the key to the device and to the account: one moved to another
//! device, account or key does not check. Checking uses Ed25519's strict rules (no small
//! order keys, canonical signatures).

use ed25519_dalek::{Signer, SigningKey, VerifyingKey};

use crate::backup::RootKey;
use crate::safety::{self, Fingerprint};

const STATEMENT: &[u8] = b"dissonance-e2ee device v1\0";
/// Bytes of an account's public key.
pub const PUBLIC_KEY: usize = 32;
/// Bytes of a device's signature.
pub const SIGNATURE: usize = 64;

/// The account key, from the backup's root key. Only on devices that opened the backup.
pub struct AccountKey(SigningKey);

impl std::fmt::Debug for AccountKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AccountKey(…)")
    }
}

impl AccountKey {
    pub fn from_root(root: &RootKey) -> Self {
        let mut seed = root.account_seed();
        let key = SigningKey::from_bytes(&seed);
        zeroize::Zeroize::zeroize(&mut seed);
        Self(key)
    }

    /// What goes to the server, and into the safety number.
    pub fn public(&self) -> [u8; PUBLIC_KEY] {
        self.0.verifying_key().to_bytes()
    }

    /// Signs a device of this account: its id and its MLS signing key.
    pub fn sign_device(&self, user: &str, device: &str, signature_key: &[u8]) -> [u8; SIGNATURE] {
        self.0.sign(&statement(user, device, signature_key)).to_bytes()
    }
}

/// What a device's signature covers.
pub fn statement(user: &str, device: &str, signature_key: &[u8]) -> Vec<u8> {
    let mut out = STATEMENT.to_vec();
    for part in [user.as_bytes(), device.as_bytes(), signature_key] {
        // Ids are at most 64 bytes and keys 32: 2 bytes hold any length they have.
        out.extend_from_slice(&(part.len() as u16).to_be_bytes());
        out.extend_from_slice(part);
    }
    out
}

/// Whether `signature` is the account key `account`'s signature of this device.
pub fn verify_device(account: &[u8], user: &str, device: &str, signature_key: &[u8], signature: &[u8]) -> bool {
    let (Ok(account), Ok(signature)) = (<[u8; PUBLIC_KEY]>::try_from(account), <[u8; SIGNATURE]>::try_from(signature)) else {
        return false;
    };
    let Ok(account) = VerifyingKey::from_bytes(&account) else { return false };
    let signature = ed25519_dalek::Signature::from_bytes(&signature);
    account.verify_strict(&statement(user, device, signature_key), &signature).is_ok()
}

/// A person's part of a safety number when they have an account key: the account key,
/// not their devices (docs/e2ee.md §6). A new device of theirs does not change it.
pub fn fingerprint(user: &str, account: &[u8]) -> Fingerprint {
    safety::fingerprint_of(safety::ACCOUNT_VERSION, user, &[account.to_vec()])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(n: u8) -> RootKey {
        RootKey::from_bytes([n; 32])
    }

    #[test]
    fn every_device_with_the_backup_derives_the_same_key() {
        assert_eq!(AccountKey::from_root(&root(1)).public(), AccountKey::from_root(&root(1)).public());
        assert_ne!(AccountKey::from_root(&root(1)).public(), AccountKey::from_root(&root(2)).public());
        assert_eq!(format!("{:?}", AccountKey::from_root(&root(1))), "AccountKey(…)");
    }

    #[test]
    fn a_signature_holds_only_for_its_device_account_and_key() {
        let key = AccountKey::from_root(&root(7));
        let public = key.public();
        let signed = key.sign_device("ana", "pc", &[3; 32]);
        assert!(verify_device(&public, "ana", "pc", &[3; 32], &signed));
        assert!(!verify_device(&public, "ana", "laptop", &[3; 32], &signed), "another device");
        assert!(!verify_device(&public, "bruno", "pc", &[3; 32], &signed), "another account");
        assert!(!verify_device(&public, "ana", "pc", &[4; 32], &signed), "another signing key");
        assert!(!verify_device(&AccountKey::from_root(&root(8)).public(), "ana", "pc", &[3; 32], &signed), "another account key");
        let mut changed = signed;
        changed[10] ^= 1;
        assert!(!verify_device(&public, "ana", "pc", &[3; 32], &changed));
        assert!(!verify_device(&public[..31], "ana", "pc", &[3; 32], &signed), "a key too short");
        assert!(!verify_device(&public, "ana", "pc", &[3; 32], &signed[..63]), "a signature too short");
        // Lengths keep the parts apart: "an" + "apc" is not "ana" + "pc".
        assert!(!verify_device(&public, "an", "apc", &[3; 32], &signed));
    }

    #[test]
    fn an_account_fingerprint_is_not_a_device_fingerprint() {
        let public = AccountKey::from_root(&root(1)).public();
        assert_ne!(fingerprint("ana", &public), safety::fingerprint("ana", &[public.to_vec()]));
        assert_ne!(fingerprint("ana", &public), fingerprint("bruno", &public));
    }
}
