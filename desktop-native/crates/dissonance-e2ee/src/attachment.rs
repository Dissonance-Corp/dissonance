//! Files of an encrypted message (docs/e2ee.md §7).
//!
//! A file is encrypted on the device with a key made for it alone, and uploaded as
//! opaque bytes. The key, and the hash of what was uploaded, travel inside the message
//! (`Attachment` in the envelope), so only the conversation's devices can open the file,
//! and each of them can tell that it is the file the sender uploaded.
//!
//! The encryption is AES-256-GCM over pieces of the file, chained with the STREAM
//! construction (Hoang, Reyhanitabar, Rogaway, Vizár; the `aead::stream` module of
//! RustCrypto): a piece that was changed, dropped, repeated or moved, or a file cut
//! short, does not open. Nothing here is ours but the layout:
//!
//! ```text
//! byte 0        1, the version of this layout
//! bytes 1..8    7 random bytes
//! then pieces   each one up to 65536 bytes of the file, encrypted, followed by its
//!               16-byte tag; every piece is full but the last
//! ```
//!
//! The nonce of piece `i` (from 0) is the 7 random bytes, `i` as 4 bytes (big endian) and
//! one byte that is 1 for the last piece and 0 for the others. The 8-byte header is each
//! piece's associated data. An empty file is one empty piece.

use aes_gcm::aead::generic_array::GenericArray;
use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::aead::stream::{DecryptorBE32, EncryptorBE32};
use aes_gcm::aead::{KeyInit, OsRng, Payload};
use aes_gcm::Aes256Gcm;
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use crate::{Error, Result};

/// The layout this version writes, and the only one it reads.
const VERSION: u8 = 1;
/// The header: the version and the random bytes.
const HEADER: usize = 8;
/// How much of the file goes in each piece.
pub const PIECE: usize = 64 * 1024;
/// What AES-GCM adds to each piece.
const TAG: usize = 16;

/// A file ready to upload, and what the message must carry for it to be opened.
pub struct Sealed {
    /// What to upload.
    pub bytes: Vec<u8>,
    /// The file's key. Goes in the message, never to the server.
    pub key: [u8; 32],
    /// SHA-256 of `bytes`.
    pub sha256: [u8; 32],
}

impl Drop for Sealed {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

fn refused(what: &str) -> Error {
    Error::Unreadable(format!("attachment: {what}"))
}

/// How many bytes a file of `len` bytes is once sealed.
pub fn sealed_len(len: u64) -> u64 {
    let pieces = len.div_ceil(PIECE as u64).max(1);
    HEADER as u64 + len + pieces * TAG as u64
}

/// Encrypts a file with a new key.
pub fn seal(file: &[u8]) -> Result<Sealed> {
    let mut key = [0u8; 32];
    let mut random = [0u8; HEADER - 1];
    OsRng.fill_bytes(&mut key);
    OsRng.fill_bytes(&mut random);
    let bytes = seal_with(file, &key, &random)?;
    let sha256 = Sha256::digest(&bytes).into();
    Ok(Sealed { bytes, key, sha256 })
}

/// [`seal`] with the key and the random bytes given: for the test vectors only. A key
/// must never seal two files.
#[doc(hidden)]
pub fn seal_with(file: &[u8], key: &[u8; 32], random: &[u8; HEADER - 1]) -> Result<Vec<u8>> {
    let mut header = [VERSION; HEADER];
    header[1..].copy_from_slice(random);
    let mut out = Vec::with_capacity(sealed_len(file.len() as u64) as usize);
    out.extend_from_slice(&header);

    let cipher = Aes256Gcm::new(GenericArray::from_slice(key));
    let mut stream = EncryptorBE32::from_aead(cipher, GenericArray::from_slice(random));
    let mut pieces = file.chunks(PIECE);
    // An empty file has no pieces to walk: it is one empty piece, the last.
    let Some(mut piece) = pieces.next() else {
        let last = stream.encrypt_last(Payload { msg: &[], aad: &header }).map_err(|_| refused("could not be encrypted"))?;
        out.extend_from_slice(&last);
        return Ok(out);
    };
    while let Some(next) = pieces.next() {
        let sealed = stream.encrypt_next(Payload { msg: piece, aad: &header }).map_err(|_| refused("could not be encrypted"))?;
        out.extend_from_slice(&sealed);
        piece = next;
    }
    let last = stream.encrypt_last(Payload { msg: piece, aad: &header }).map_err(|_| refused("could not be encrypted"))?;
    out.extend_from_slice(&last);
    Ok(out)
}

/// Decrypts a file downloaded from the server, with the key and the hash its message
/// carried. Refuses anything that is not exactly what the sender uploaded.
pub fn open(sealed: &[u8], key: &[u8; 32], sha256: &[u8; 32]) -> Result<Vec<u8>> {
    // The hash first: it costs no key, and says at once that the server (or the way
    // here) handed over something else.
    if Sha256::digest(sealed).as_slice() != sha256 {
        return Err(refused("is not the file the message refers to"));
    }
    let Some((header, body)) = sealed.split_at_checked(HEADER) else {
        return Err(refused("is too short"));
    };
    if header[0] != VERSION {
        return Err(refused("was made by a newer version"));
    }
    if body.len() < TAG {
        return Err(refused("is too short"));
    }

    let cipher = Aes256Gcm::new(GenericArray::from_slice(key));
    let mut stream = DecryptorBE32::from_aead(cipher, GenericArray::from_slice(&header[1..]));
    let mut out = Vec::with_capacity(body.len());
    let mut pieces = body.chunks(PIECE + TAG).peekable();
    let wrong = || refused("does not open with the key of its message");
    while let Some(piece) = pieces.next() {
        let payload = Payload { msg: piece, aad: header };
        if pieces.peek().is_some() {
            out.extend_from_slice(&stream.decrypt_next(payload).map_err(|_| wrong())?);
        } else {
            out.extend_from_slice(&stream.decrypt_last(payload).map_err(|_| wrong())?);
            break;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i % 251) as u8).collect()
    }

    fn hash(bytes: &[u8]) -> [u8; 32] {
        Sha256::digest(bytes).into()
    }

    /// Opens what was tampered with as if its hash had been recomputed too (someone who
    /// changes the file on the server cannot change the hash in the message, but the
    /// encryption has to hold on its own).
    fn open_rehashed(sealed: &[u8], key: &[u8; 32]) -> Result<Vec<u8>> {
        open(sealed, key, &hash(sealed))
    }

    #[test]
    fn a_file_of_any_size_comes_back_as_it_was() {
        for len in [0, 1, 100, PIECE - 1, PIECE, PIECE + 1, 2 * PIECE, 3 * PIECE + 77] {
            let original = file(len);
            let sealed = seal(&original).unwrap();
            assert_eq!(sealed.bytes.len() as u64, sealed_len(len as u64), "{len} bytes");
            assert_eq!(sealed.sha256, hash(&sealed.bytes));
            assert_eq!(open(&sealed.bytes, &sealed.key, &sealed.sha256).unwrap(), original, "{len} bytes");
        }
    }

    #[test]
    fn nothing_of_the_file_shows_and_no_two_seals_are_alike() {
        let original = b"segredo segredo segredo segredo segredo segredo".repeat(100);
        let (first, second) = (seal(&original).unwrap(), seal(&original).unwrap());
        assert!(!first.bytes.windows(7).any(|w| w == b"segredo"));
        assert_ne!(first.key, second.key);
        assert_ne!(first.bytes[HEADER..], second.bytes[HEADER..]);
    }

    #[test]
    fn another_key_or_another_hash_does_not_open_it() {
        let sealed = seal(&file(1000)).unwrap();
        let mut other_key = sealed.key;
        other_key[0] ^= 1;
        assert!(open(&sealed.bytes, &other_key, &sealed.sha256).is_err());
        let mut other_hash = sealed.sha256;
        other_hash[31] ^= 1;
        assert!(open(&sealed.bytes, &sealed.key, &other_hash).is_err());
    }

    #[test]
    fn a_changed_file_does_not_open_even_with_its_hash_redone() {
        let sealed = seal(&file(3 * PIECE + 500)).unwrap();
        let whole = PIECE + TAG;
        // One bit anywhere: the header, the first piece, a tag, the last piece.
        for at in [0, 1, HEADER, HEADER + whole - 1, HEADER + 2 * whole + 3, sealed.bytes.len() - 1] {
            let mut changed = sealed.bytes.clone();
            changed[at] ^= 1;
            assert!(open(&changed, &sealed.key, &sealed.sha256).is_err(), "byte {at}, same hash");
            assert!(open_rehashed(&changed, &sealed.key).is_err(), "byte {at}, hash redone");
        }
    }

    #[test]
    fn pieces_cannot_be_dropped_repeated_or_moved() {
        let sealed = seal(&file(3 * PIECE + 500)).unwrap();
        let whole = PIECE + TAG;
        let (header, body) = sealed.bytes.split_at(HEADER);
        let piece = |i: usize| &body[i * whole..((i + 1) * whole).min(body.len())];
        let rebuilt = |order: &[usize]| {
            let mut bytes = header.to_vec();
            for &i in order {
                bytes.extend_from_slice(piece(i));
            }
            bytes
        };
        assert_eq!(open_rehashed(&rebuilt(&[0, 1, 2, 3]), &sealed.key).unwrap(), file(3 * PIECE + 500));
        for order in [&[1, 0, 2, 3][..], &[0, 2, 3], &[0, 1, 1, 2, 3], &[0, 1, 2], &[0, 1, 2, 3, 3], &[3]] {
            assert!(open_rehashed(&rebuilt(order), &sealed.key).is_err(), "{order:?}");
        }
    }

    #[test]
    fn a_file_cut_short_or_with_something_added_does_not_open() {
        let sealed = seal(&file(2 * PIECE)).unwrap();
        for len in [0, 1, HEADER, HEADER + TAG - 1, HEADER + PIECE + TAG, sealed.bytes.len() - 1] {
            assert!(open_rehashed(&sealed.bytes[..len], &sealed.key).is_err(), "cut to {len}");
        }
        let mut longer = sealed.bytes.clone();
        longer.push(0);
        assert!(open_rehashed(&longer, &sealed.key).is_err());
    }

    #[test]
    fn a_layout_from_the_future_is_refused_as_such() {
        let mut sealed = seal_with(&file(10), &[7; 32], &[9; 7]).unwrap();
        sealed[0] = 2;
        let error = open_rehashed(&sealed, &[7; 32]).unwrap_err();
        assert!(error.to_string().contains("newer version"), "{error}");
    }
}
