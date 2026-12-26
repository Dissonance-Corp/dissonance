//! What the app keeps on disk for end-to-end encryption (docs/e2ee.md §8): the device's
//! MLS state and the messages it decrypted.
//!
//! A message decrypts once, and a device cannot decrypt what it sent, so this file is
//! the only copy of the text on this device. It is a SQLite file in which every value
//! is encrypted by the app before it is written (XChaCha20-Poly1305, a random nonce per
//! value), with a key that lives in the OS keychain. What stays readable on disk is what
//! the server knows anyway: ids, sequence numbers and sizes.

use std::path::Path;

use anyhow::{anyhow, Context};
use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
pub use dissonance_e2ee::engine::{Body, Cursor, Notice, NoticeKind, StoredAttachment, StoredMessage};
use dissonance_e2ee::engine::{Batch, Op, Store, StoreError};
use rusqlite::{params, Connection, OptionalExtension};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value BLOB NOT NULL);
-- The device's MLS state, entry by entry (dissonance_e2ee::Changes). Values are sealed.
CREATE TABLE IF NOT EXISTS mls_state (key BLOB PRIMARY KEY, value BLOB NOT NULL);
-- How far this device read each conversation's sequence, and of which group.
CREATE TABLE IF NOT EXISTS cursors (
  conversation_id TEXT PRIMARY KEY, generation INTEGER NOT NULL, seq INTEGER NOT NULL);
-- The conversations this device knows are end-to-end encrypted. Turning encryption on is
-- one way (docs/e2ee.md), so once a conversation is here the server saying otherwise is
-- not believed. A new device forgets its groups (`reset_device`), not this.
CREATE TABLE IF NOT EXISTS encrypted_conversations (
  conversation_id TEXT PRIMARY KEY, protocol TEXT NOT NULL, generation INTEGER NOT NULL);
-- Decrypted messages. `body` is sealed.
CREATE TABLE IF NOT EXISTS messages (
  message_id TEXT PRIMARY KEY, conversation_id TEXT NOT NULL, seq INTEGER NOT NULL,
  author TEXT NOT NULL, body BLOB NOT NULL);
CREATE INDEX IF NOT EXISTS messages_by_conversation ON messages (conversation_id, seq);
-- What this device sent and the server has not relayed back yet, by the hash of the
-- ciphertext: that is how it recognizes its own message when it comes back.
CREATE TABLE IF NOT EXISTS outbox (
  hash BLOB PRIMARY KEY, conversation_id TEXT NOT NULL, body BLOB NOT NULL);
-- Things to show in the conversation: a device joined, left, or should not be there.
CREATE TABLE IF NOT EXISTS notices (
  id INTEGER PRIMARY KEY AUTOINCREMENT, conversation_id TEXT NOT NULL, seq INTEGER NOT NULL,
  body BLOB NOT NULL);
CREATE INDEX IF NOT EXISTS notices_by_conversation ON notices (conversation_id, seq);
-- People whose safety number this account compared, and their fingerprint then. Sealed.
CREATE TABLE IF NOT EXISTS verified (user_id TEXT PRIMARY KEY, fingerprint BLOB NOT NULL);
-- Records still to upload to the account's backup (docs/e2ee.md section 15). Its root key
-- is in `meta`, sealed, under 'backup_root'.
CREATE TABLE IF NOT EXISTS backup_queue (record_id TEXT PRIMARY KEY);
-- People's account keys as the server last listed them (docs/e2ee.md section 15). Sealed:
-- a safety number is computed from them.
CREATE TABLE IF NOT EXISTS account_keys (user_id TEXT PRIMARY KEY, key BLOB NOT NULL);
";

pub struct Vault {
    db: Connection,
    cipher: XChaCha20Poly1305,
}

/// The protocol of a conversation this device only knows as encrypted from what it holds.
pub const DEFAULT_PROTOCOL: &str = "mls1";

/// One atomic change to the vault. Everything an operation changes goes in one of these:
/// the MLS state must never be ahead of, or behind, what was read of the sequence.
pub struct Tx<'a> {
    tx: rusqlite::Transaction<'a>,
    cipher: &'a XChaCha20Poly1305,
}

const VERSION: u8 = 1;

fn seal(cipher: &XChaCha20Poly1305, what: &[u8], plaintext: &[u8]) -> anyhow::Result<Vec<u8>> {
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    let sealed = cipher
        .encrypt(&nonce, Payload { msg: plaintext, aad: what })
        .map_err(|_| anyhow!("could not encrypt a value of the e2ee store"))?;
    let mut out = Vec::with_capacity(1 + nonce.len() + sealed.len());
    out.push(VERSION);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// `what` says which row the value belongs to, so a value moved to another row (by
/// someone who can write the file) does not open.
fn open(cipher: &XChaCha20Poly1305, what: &[u8], sealed: &[u8]) -> anyhow::Result<Vec<u8>> {
    let wrong = || anyhow!("a value of the e2ee store does not open (another key, or a damaged file)");
    if sealed.len() < 1 + 24 || sealed[0] != VERSION {
        return Err(wrong());
    }
    let (nonce, body) = sealed[1..].split_at(24);
    cipher.decrypt(XNonce::from_slice(nonce), Payload { msg: body, aad: what }).map_err(|_| wrong())
}

fn label(table: &str, key: &[u8]) -> Vec<u8> {
    [table.as_bytes(), b"/", key].concat()
}

/// A new random key for a store (kept in the OS keychain: `crate::secrets`).
pub fn new_key() -> [u8; 32] {
    XChaCha20Poly1305::generate_key(&mut OsRng).into()
}

impl Vault {
    /// Opens (or creates) the store at `path`, whose values are encrypted with `key`.
    pub fn open(path: &Path, key: &[u8; 32]) -> anyhow::Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).context("cannot create the folder of the e2ee store")?;
        }
        let db = Connection::open(path).context("cannot open the e2ee store")?;
        // The file survives a crash mid-write, and readers never wait for a write.
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "FULL")?;
        Self::with(db, key)
    }

    /// A store that lives in memory (tests).
    pub fn in_memory(key: &[u8; 32]) -> anyhow::Result<Self> {
        Self::with(Connection::open_in_memory()?, key)
    }

    fn with(db: Connection, key: &[u8; 32]) -> anyhow::Result<Self> {
        db.execute_batch(SCHEMA).context("cannot prepare the e2ee store")?;
        let vault = Self { db, cipher: XChaCha20Poly1305::new(Key::from_slice(key)) };
        // A store written with another key is not this account's: say so now, not at
        // the first message.
        match vault.db.query_row("SELECT value FROM meta WHERE key = 'check'", [], |r| r.get::<_, Vec<u8>>(0)).optional()? {
            Some(sealed) => {
                open(&vault.cipher, b"meta/check", &sealed)?;
            }
            None => {
                let sealed = seal(&vault.cipher, b"meta/check", b"dissonance")?;
                vault.db.execute("INSERT INTO meta (key, value) VALUES ('check', ?1)", params![sealed])?;
            }
        }
        Ok(vault)
    }

    /// Runs `f` as one atomic change: all of it is written, or none.
    pub fn write<T>(&mut self, f: impl FnOnce(&Tx) -> anyhow::Result<T>) -> anyhow::Result<T> {
        let tx = Tx { tx: self.db.transaction()?, cipher: &self.cipher };
        let value = f(&tx)?;
        tx.tx.commit()?;
        Ok(value)
    }

    /// Every entry of the device's MLS state, to restore it.
    pub fn state_entries(&self) -> anyhow::Result<Vec<(Vec<u8>, Vec<u8>)>> {
        let mut query = self.db.prepare("SELECT key, value FROM mls_state")?;
        let rows = query.query_map([], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
        rows.map(|row| {
            let (key, sealed) = row?;
            let value = open(&self.cipher, &label("mls_state", &key), &sealed)?;
            Ok((key, value))
        })
        .collect()
    }

    pub fn cursor(&self, conversation_id: &str) -> anyhow::Result<Option<Cursor>> {
        Ok(self
            .db
            .query_row("SELECT generation, seq FROM cursors WHERE conversation_id = ?1", params![conversation_id], |r| {
                Ok(Cursor { generation: r.get(0)?, seq: r.get::<_, i64>(1)? as u64 })
            })
            .optional()?)
    }

    /// The conversations this device knows are encrypted, with the protocol and group it
    /// last knew: the ones it was told about (`remember_encrypted`), and any it holds
    /// something of (a place in the sequence, a decrypted message, a line), which is
    /// where a store from before that table gets them from.
    pub fn encrypted_conversations(&self) -> anyhow::Result<Vec<(String, String, u32)>> {
        let mut known: Vec<(String, String, u32)> = self
            .db
            .prepare("SELECT conversation_id, protocol, generation FROM encrypted_conversations")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u32)))?
            .collect::<Result<_, _>>()?;
        let held: Vec<(String, i64)> = self
            .db
            .prepare(
                "SELECT conversation_id, generation FROM cursors
                 UNION SELECT conversation_id, 0 FROM messages
                 UNION SELECT conversation_id, 0 FROM notices",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (id, generation) in held {
            match known.iter_mut().find(|(known_id, _, _)| *known_id == id) {
                Some(entry) => entry.2 = entry.2.max(generation as u32),
                None => known.push((id, DEFAULT_PROTOCOL.to_string(), generation as u32)),
            }
        }
        Ok(known)
    }

    /// This device learned that a conversation is encrypted (or that its group was made
    /// again): kept from now on. The generation only goes up.
    pub fn remember_encrypted(&self, conversation_id: &str, protocol: &str, generation: u32) -> anyhow::Result<()> {
        self.db.execute(
            "INSERT INTO encrypted_conversations (conversation_id, protocol, generation) VALUES (?1, ?2, ?3)
             ON CONFLICT (conversation_id) DO UPDATE SET protocol = excluded.protocol, generation = excluded.generation
             WHERE excluded.generation >= encrypted_conversations.generation",
            params![conversation_id, protocol, generation as i64],
        )?;
        Ok(())
    }

    fn message_from(&self, row: (String, String, i64, String, Vec<u8>)) -> anyhow::Result<StoredMessage> {
        let (message_id, conversation_id, seq, author, sealed) = row;
        let body = open(&self.cipher, &label("messages", message_id.as_bytes()), &sealed)?;
        Ok(StoredMessage { message_id, conversation_id, seq: seq as u64, author, body: serde_json::from_slice(&body)? })
    }

    /// The decrypted message with this id, if this device has it.
    pub fn message(&self, message_id: &str) -> anyhow::Result<Option<StoredMessage>> {
        let row = self
            .db
            .query_row(
                "SELECT message_id, conversation_id, seq, author, body FROM messages WHERE message_id = ?1",
                params![message_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        row.map(|row| self.message_from(row)).transpose()
    }

    /// The decrypted messages of a conversation, in the order of its sequence.
    pub fn messages(&self, conversation_id: &str) -> anyhow::Result<Vec<StoredMessage>> {
        let mut query = self.db.prepare(
            "SELECT message_id, conversation_id, seq, author, body FROM messages WHERE conversation_id = ?1 ORDER BY seq",
        )?;
        let rows = query.query_map(params![conversation_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
        rows.map(|row| self.message_from(row?)).collect()
    }

    /// What happened to a conversation's group, oldest first.
    pub fn notices(&self, conversation_id: &str) -> anyhow::Result<Vec<Notice>> {
        let mut query = self.db.prepare("SELECT id, seq, body FROM notices WHERE conversation_id = ?1 ORDER BY seq, id")?;
        let rows = query.query_map(params![conversation_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, Vec<u8>>(2)?)))?;
        rows.map(|row| {
            let (id, seq, sealed) = row?;
            let body = open(&self.cipher, &label("notices", &id.to_be_bytes()), &sealed)?;
            Ok(Notice { conversation_id: conversation_id.to_string(), seq: seq as u64, kind: serde_json::from_slice(&body)? })
        })
        .collect()
    }

    /// What was sent with the ciphertext of this hash and has not come back yet.
    pub fn outbox(&self, hash: &[u8]) -> anyhow::Result<Option<Body>> {
        let sealed = self.db.query_row("SELECT body FROM outbox WHERE hash = ?1", params![hash], |r| r.get::<_, Vec<u8>>(0)).optional()?;
        sealed.map(|sealed| Ok(serde_json::from_slice(&open(&self.cipher, &label("outbox", hash), &sealed)?)?)).transpose()
    }

    /// The fingerprint `user` had when this account compared safety numbers with them.
    pub fn verified(&self, user: &str) -> anyhow::Result<Option<Vec<u8>>> {
        let sealed = self.db.query_row("SELECT fingerprint FROM verified WHERE user_id = ?1", params![user], |r| r.get::<_, Vec<u8>>(0)).optional()?;
        sealed.map(|sealed| open(&self.cipher, &label("verified", user.as_bytes()), &sealed)).transpose()
    }

    /// Everyone whose safety number this account compared.
    pub fn verified_users(&self) -> anyhow::Result<Vec<String>> {
        let mut query = self.db.prepare("SELECT user_id FROM verified")?;
        let rows = query.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The ids of every message kept.
    pub fn message_ids(&self) -> anyhow::Result<Vec<String>> {
        let mut query = self.db.prepare("SELECT message_id FROM messages ORDER BY conversation_id, seq")?;
        let rows = query.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// A person's account key, as the server last listed it.
    pub fn account_key(&self, user: &str) -> anyhow::Result<Option<Vec<u8>>> {
        let sealed = self.db.query_row("SELECT key FROM account_keys WHERE user_id = ?1", params![user], |r| r.get::<_, Vec<u8>>(0)).optional()?;
        sealed.map(|sealed| open(&self.cipher, &label("account_keys", user.as_bytes()), &sealed)).transpose()
    }

    /// The backup's root key, when this device has the backup open.
    pub fn backup_root(&self) -> anyhow::Result<Option<Vec<u8>>> {
        let sealed = self.db.query_row("SELECT value FROM meta WHERE key = 'backup_root'", [], |r| r.get::<_, Vec<u8>>(0)).optional()?;
        sealed.map(|sealed| open(&self.cipher, b"meta/backup_root", &sealed)).transpose()
    }

    /// The records still to upload to the backup.
    pub fn backup_pending(&self) -> anyhow::Result<Vec<String>> {
        let mut query = self.db.prepare("SELECT record_id FROM backup_queue ORDER BY record_id")?;
        let rows = query.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// How many messages wait in the outbox (sent, not yet relayed back).
    pub fn outbox_len(&self) -> anyhow::Result<usize> {
        Ok(self.db.query_row("SELECT count(*) FROM outbox", [], |r| r.get::<_, i64>(0))? as usize)
    }
}

impl Tx<'_> {
    /// Writes an entry of the device's MLS state.
    pub fn put_state(&self, key: &[u8], value: &[u8]) -> anyhow::Result<()> {
        let sealed = seal(self.cipher, &label("mls_state", key), value)?;
        self.tx.execute("INSERT OR REPLACE INTO mls_state (key, value) VALUES (?1, ?2)", params![key, sealed])?;
        Ok(())
    }

    pub fn delete_state(&self, key: &[u8]) -> anyhow::Result<()> {
        self.tx.execute("DELETE FROM mls_state WHERE key = ?1", params![key])?;
        Ok(())
    }

    /// Everything one operation of the engine changed. Forgetting the device and erasing
    /// everything come first, whatever their place in the batch: what the batch writes
    /// is what is there afterwards.
    pub fn apply(&self, batch: &Batch) -> anyhow::Result<()> {
        for op in &batch.ops {
            match op {
                Op::ResetDevice => self.reset_device()?,
                Op::Wipe => self.wipe()?,
                _ => {}
            }
        }
        for (key, value) in &batch.put {
            self.put_state(key, value)?;
        }
        for key in &batch.delete {
            self.delete_state(key)?;
        }
        for op in &batch.ops {
            match op {
                Op::SetCursor { conversation_id, cursor } => self.set_cursor(conversation_id, *cursor)?,
                Op::ClearCursor { conversation_id } => self.clear_cursor(conversation_id)?,
                Op::PutMessage(message) => self.put_message(message)?,
                Op::DeleteMessage { message_id } => self.delete_message(message_id)?,
                Op::PutOutbox { hash, conversation_id, body } => self.put_outbox(hash, conversation_id, body)?,
                Op::DeleteOutbox { hash } => {
                    self.tx.execute("DELETE FROM outbox WHERE hash = ?1", params![hash])?;
                }
                Op::AddNotice(notice) => self.add_notice(notice)?,
                Op::SetVerified { user, fingerprint } => {
                    let sealed = seal(self.cipher, &label("verified", user.as_bytes()), fingerprint)?;
                    self.tx.execute("INSERT OR REPLACE INTO verified (user_id, fingerprint) VALUES (?1, ?2)", params![user, sealed])?;
                }
                Op::ClearVerified { user } => {
                    self.tx.execute("DELETE FROM verified WHERE user_id = ?1", params![user])?;
                }
                Op::SetBackupRoot(root) => {
                    let sealed = seal(self.cipher, b"meta/backup_root", &root.to_bytes())?;
                    self.tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('backup_root', ?1)", params![sealed])?;
                }
                Op::ClearBackup => self.clear_backup()?,
                Op::SetAccountKey { user, key: Some(key) } => {
                    let sealed = seal(self.cipher, &label("account_keys", user.as_bytes()), key)?;
                    self.tx.execute("INSERT OR REPLACE INTO account_keys (user_id, key) VALUES (?1, ?2)", params![user, sealed])?;
                }
                Op::SetAccountKey { user, key: None } => {
                    self.tx.execute("DELETE FROM account_keys WHERE user_id = ?1", params![user])?;
                }
                Op::QueueBackup(ids) => {
                    for id in ids {
                        self.tx.execute("INSERT OR IGNORE INTO backup_queue (record_id) VALUES (?1)", params![id])?;
                    }
                }
                Op::DequeueBackup(ids) => {
                    for id in ids {
                        self.tx.execute("DELETE FROM backup_queue WHERE record_id = ?1", params![id])?;
                    }
                }
                Op::ResetDevice | Op::Wipe => {}
            }
        }
        Ok(())
    }

    pub fn set_cursor(&self, conversation_id: &str, cursor: Cursor) -> anyhow::Result<()> {
        self.tx.execute(
            "INSERT OR REPLACE INTO cursors (conversation_id, generation, seq) VALUES (?1, ?2, ?3)",
            params![conversation_id, cursor.generation, cursor.seq as i64],
        )?;
        Ok(())
    }

    pub fn clear_cursor(&self, conversation_id: &str) -> anyhow::Result<()> {
        self.tx.execute("DELETE FROM cursors WHERE conversation_id = ?1", params![conversation_id])?;
        Ok(())
    }

    pub fn put_message(&self, message: &StoredMessage) -> anyhow::Result<()> {
        let body = serde_json::to_vec(&message.body)?;
        let sealed = seal(self.cipher, &label("messages", message.message_id.as_bytes()), &body)?;
        self.tx.execute(
            "INSERT OR REPLACE INTO messages (message_id, conversation_id, seq, author, body) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![message.message_id, message.conversation_id, message.seq as i64, message.author, sealed],
        )?;
        Ok(())
    }

    /// A message, read inside this change (an edit reads, then writes).
    pub fn message(&self, message_id: &str) -> anyhow::Result<Option<StoredMessage>> {
        let row = self
            .tx
            .query_row(
                "SELECT conversation_id, seq, author, body FROM messages WHERE message_id = ?1",
                params![message_id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, Vec<u8>>(3)?)),
            )
            .optional()?;
        row.map(|(conversation_id, seq, author, sealed)| {
            let body = open(self.cipher, &label("messages", message_id.as_bytes()), &sealed)?;
            Ok(StoredMessage {
                message_id: message_id.to_string(),
                conversation_id,
                seq: seq as u64,
                author,
                body: serde_json::from_slice(&body)?,
            })
        })
        .transpose()
    }

    pub fn delete_message(&self, message_id: &str) -> anyhow::Result<()> {
        self.tx.execute("DELETE FROM messages WHERE message_id = ?1", params![message_id])?;
        Ok(())
    }

    /// Keeps what is about to be sent, by the hash of its ciphertext.
    pub fn put_outbox(&self, hash: &[u8], conversation_id: &str, body: &Body) -> anyhow::Result<()> {
        let sealed = seal(self.cipher, &label("outbox", hash), &serde_json::to_vec(body)?)?;
        self.tx.execute(
            "INSERT OR REPLACE INTO outbox (hash, conversation_id, body) VALUES (?1, ?2, ?3)",
            params![hash, conversation_id, sealed],
        )?;
        Ok(())
    }

    /// Takes out of the outbox what was sent with this ciphertext, if it is there.
    pub fn take_outbox(&self, hash: &[u8]) -> anyhow::Result<Option<Body>> {
        let sealed = self.tx.query_row("SELECT body FROM outbox WHERE hash = ?1", params![hash], |r| r.get::<_, Vec<u8>>(0)).optional()?;
        let Some(sealed) = sealed else { return Ok(None) };
        self.tx.execute("DELETE FROM outbox WHERE hash = ?1", params![hash])?;
        Ok(Some(serde_json::from_slice(&open(self.cipher, &label("outbox", hash), &sealed)?)?))
    }

    pub fn add_notice(&self, notice: &Notice) -> anyhow::Result<()> {
        // The row's id is part of what the value is bound to, so it is made first.
        self.tx.execute(
            "INSERT INTO notices (conversation_id, seq, body) VALUES (?1, ?2, x'')",
            params![notice.conversation_id, notice.seq as i64],
        )?;
        let id = self.tx.last_insert_rowid();
        let sealed = seal(self.cipher, &label("notices", &id.to_be_bytes()), &serde_json::to_vec(&notice.kind)?)?;
        self.tx.execute("UPDATE notices SET body = ?2 WHERE id = ?1", params![id, sealed])?;
        Ok(())
    }

    /// Forgets the device (a new one takes its place): its MLS state, where it was in
    /// each conversation and what it was sending. The messages it decrypted stay.
    pub fn reset_device(&self) -> anyhow::Result<()> {
        self.tx.execute_batch("DELETE FROM mls_state; DELETE FROM cursors; DELETE FROM outbox;")?;
        Ok(())
    }

    /// Erases everything (signing out).
    pub fn wipe(&self) -> anyhow::Result<()> {
        self.tx.execute_batch(
            "DELETE FROM mls_state; DELETE FROM cursors; DELETE FROM outbox; DELETE FROM messages; DELETE FROM notices; DELETE FROM verified; DELETE FROM account_keys; DELETE FROM encrypted_conversations;",
        )?;
        self.clear_backup()
    }

    /// Forgets the backup's root key and what was still to upload.
    pub fn clear_backup(&self) -> anyhow::Result<()> {
        self.tx.execute_batch("DELETE FROM meta WHERE key = 'backup_root'; DELETE FROM backup_queue;")?;
        Ok(())
    }
}

fn failed(e: anyhow::Error) -> StoreError {
    StoreError(format!("{e:#}"))
}

/// The engine's store, on this file. SQLite is fast enough to be called where it is
/// needed; nothing here waits on anything else.
impl Store for Vault {
    async fn state_entries(&mut self) -> Result<Vec<(Vec<u8>, Vec<u8>)>, StoreError> {
        Vault::state_entries(self).map_err(failed)
    }

    async fn cursor(&mut self, conversation_id: &str) -> Result<Option<Cursor>, StoreError> {
        Vault::cursor(self, conversation_id).map_err(failed)
    }

    async fn message(&mut self, message_id: &str) -> Result<Option<StoredMessage>, StoreError> {
        Vault::message(self, message_id).map_err(failed)
    }

    async fn messages(&mut self, conversation_id: &str) -> Result<Vec<StoredMessage>, StoreError> {
        Vault::messages(self, conversation_id).map_err(failed)
    }

    async fn notices(&mut self, conversation_id: &str) -> Result<Vec<Notice>, StoreError> {
        Vault::notices(self, conversation_id).map_err(failed)
    }

    async fn outbox(&mut self, hash: &[u8]) -> Result<Option<Body>, StoreError> {
        Vault::outbox(self, hash).map_err(failed)
    }

    async fn verified(&mut self, user: &str) -> Result<Option<Vec<u8>>, StoreError> {
        Vault::verified(self, user).map_err(failed)
    }

    async fn verified_users(&mut self) -> Result<Vec<String>, StoreError> {
        Vault::verified_users(self).map_err(failed)
    }

    async fn message_ids(&mut self) -> Result<Vec<String>, StoreError> {
        Vault::message_ids(self).map_err(failed)
    }

    async fn backup_root(&mut self) -> Result<Option<Vec<u8>>, StoreError> {
        Vault::backup_root(self).map_err(failed)
    }

    async fn account_key(&mut self, user: &str) -> Result<Option<Vec<u8>>, StoreError> {
        Vault::account_key(self, user).map_err(failed)
    }

    async fn backup_pending(&mut self) -> Result<Vec<String>, StoreError> {
        Vault::backup_pending(self).map_err(failed)
    }

    async fn write(&mut self, batch: Batch) -> Result<(), StoreError> {
        Vault::write(self, |tx| tx.apply(&batch)).map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 32] = [7; 32];

    fn text(text: &str) -> Body {
        Body::Text { text: text.into(), attachments: vec![], edited: false }
    }

    fn message(id: &str, seq: u64, body: Body) -> StoredMessage {
        StoredMessage { message_id: id.into(), conversation_id: "conv".into(), seq, author: "ana".into(), body }
    }

    #[test]
    fn a_conversation_known_as_encrypted_stays_known() {
        let mut vault = Vault::in_memory(&KEY).unwrap();
        let known = |vault: &Vault| {
            let mut all = vault.encrypted_conversations().unwrap();
            all.sort();
            all
        };
        assert!(known(&vault).is_empty());

        // Told by the server's list; and the group made again: the generation only goes up.
        vault.remember_encrypted("told", "mls1", 0).unwrap();
        vault.remember_encrypted("told", "mls1", 2).unwrap();
        vault.remember_encrypted("told", "mls1", 1).unwrap();
        // Held from before this was kept: a place in the sequence, a message, a line.
        vault
            .write(|tx| {
                tx.set_cursor("joined", Cursor { generation: 3, seq: 9 })?;
                tx.put_message(&StoredMessage { conversation_id: "read".into(), ..message("m1", 1, text("oi")) })?;
                tx.set_cursor("told", Cursor { generation: 1, seq: 4 })
            })
            .unwrap();
        let expected = vec![("joined".to_string(), "mls1".to_string(), 3), ("read".to_string(), "mls1".to_string(), 0), ("told".to_string(), "mls1".to_string(), 2)];
        assert_eq!(known(&vault), expected);

        // A new device forgets its groups, not which conversations are encrypted.
        vault.write(|tx| tx.reset_device()).unwrap();
        vault.remember_encrypted("joined", "mls1", 3).unwrap();
        assert_eq!(known(&vault), expected);

        // Signing out forgets everything.
        vault.write(|tx| tx.wipe()).unwrap();
        assert!(known(&vault).is_empty());
    }

    #[test]
    fn messages_come_back_in_order_and_edits_replace_them() {
        let mut vault = Vault::in_memory(&KEY).unwrap();
        vault
            .write(|tx| {
                tx.put_message(&message("m2", 5, text("second")))?;
                tx.put_message(&message("m1", 2, text("first")))?;
                tx.put_message(&StoredMessage { conversation_id: "other".into(), ..message("m9", 1, text("elsewhere")) })?;
                tx.set_cursor("conv", Cursor { generation: 0, seq: 5 })
            })
            .unwrap();

        let ids: Vec<String> = vault.messages("conv").unwrap().into_iter().map(|m| m.message_id).collect();
        assert_eq!(ids, ["m1", "m2"]);
        assert_eq!(vault.cursor("conv").unwrap(), Some(Cursor { generation: 0, seq: 5 }));
        assert_eq!(vault.cursor("nope").unwrap(), None);

        vault
            .write(|tx| {
                let mut first = tx.message("m1")?.unwrap();
                assert_eq!((first.author.as_str(), first.seq, &first.body), ("ana", 2, &text("first")));
                first.body = Body::Text { text: "edited".into(), attachments: vec![], edited: true };
                tx.put_message(&first)?;
                assert_eq!(tx.message("nope")?, None);
                tx.delete_message("m2")
            })
            .unwrap();
        let left = vault.messages("conv").unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].body, Body::Text { text: "edited".into(), attachments: vec![], edited: true });
        assert_eq!(vault.message("m2").unwrap(), None);
    }

    #[test]
    fn a_batch_is_written_whole_and_a_new_device_starts_clean() {
        let mut vault = Vault::in_memory(&KEY).unwrap();
        let entry = |k: &str, v: &str| (k.as_bytes().to_vec(), v.as_bytes().to_vec());
        let write = |vault: &mut Vault, batch: Batch| vault.write(|tx| tx.apply(&batch)).unwrap();

        write(&mut vault, Batch {
            put: vec![entry("old-key", "old device"), entry("gone", "x")],
            delete: vec![],
            ops: vec![
                Op::SetCursor { conversation_id: "conv".into(), cursor: Cursor { generation: 0, seq: 4 } },
                Op::PutMessage(message("m1", 4, text("kept"))),
                Op::PutOutbox { hash: b"h1".to_vec(), conversation_id: "conv".into(), body: text("waiting") },
                Op::AddNotice(Notice { conversation_id: "conv".into(), seq: 4, kind: NoticeKind::Rejoined }),
            ],
        });
        assert_eq!(vault.outbox(b"h1").unwrap(), Some(text("waiting")));
        assert_eq!(vault.outbox(b"h1").unwrap(), Some(text("waiting")), "reading it does not take it out");

        // What is written with "forget the device" is the new device's state, not erased
        // by it, wherever the op sits in the batch.
        write(&mut vault, Batch { put: vec![entry("new-key", "new device")], delete: vec![], ops: vec![Op::ResetDevice] });
        assert_eq!(vault.state_entries().unwrap(), [entry("new-key", "new device")]);
        assert_eq!(vault.cursor("conv").unwrap(), None);
        assert_eq!(vault.outbox(b"h1").unwrap(), None);
        assert_eq!(vault.messages("conv").unwrap().len(), 1, "its messages stay");

        write(&mut vault, Batch {
            put: vec![],
            delete: vec![b"new-key".to_vec()],
            ops: vec![Op::DeleteMessage { message_id: "m1".into() }, Op::ClearCursor { conversation_id: "conv".into() }],
        });
        assert!(vault.state_entries().unwrap().is_empty());
        assert!(vault.messages("conv").unwrap().is_empty());
    }

    #[test]
    fn a_failed_change_writes_nothing() {
        let mut vault = Vault::in_memory(&KEY).unwrap();
        let result: anyhow::Result<()> = vault.write(|tx| {
            tx.put_message(&message("m1", 1, text("half done")))?;
            tx.set_cursor("conv", Cursor { generation: 0, seq: 1 })?;
            Err(anyhow!("the operation failed after that"))
        });
        assert!(result.is_err());
        assert!(vault.messages("conv").unwrap().is_empty());
        assert_eq!(vault.cursor("conv").unwrap(), None);
    }

    #[test]
    fn the_outbox_gives_back_what_was_sent_once() {
        let mut vault = Vault::in_memory(&KEY).unwrap();
        vault.write(|tx| tx.put_outbox(b"hash-1", "conv", &text("sent"))).unwrap();
        assert_eq!(vault.outbox_len().unwrap(), 1);
        assert_eq!(vault.write(|tx| tx.take_outbox(b"other")).unwrap(), None);
        assert_eq!(vault.write(|tx| tx.take_outbox(b"hash-1")).unwrap(), Some(text("sent")));
        assert_eq!(vault.write(|tx| tx.take_outbox(b"hash-1")).unwrap(), None);
    }

    #[test]
    fn notices_are_kept_in_order() {
        let mut vault = Vault::in_memory(&KEY).unwrap();
        let added = NoticeKind::DeviceAdded { user: "ana".into(), device: "laptop".into(), by: "ana/laptop".into() };
        vault
            .write(|tx| {
                tx.add_notice(&Notice { conversation_id: "conv".into(), seq: 7, kind: NoticeKind::Rejoined })?;
                tx.add_notice(&Notice { conversation_id: "conv".into(), seq: 3, kind: added.clone() })
            })
            .unwrap();
        let kinds: Vec<NoticeKind> = vault.notices("conv").unwrap().into_iter().map(|n| n.kind).collect();
        assert_eq!(kinds, [added, NoticeKind::Rejoined]);
    }

    #[test]
    fn what_is_on_disk_is_not_the_text_and_opens_only_with_the_key() {
        let dir = std::env::temp_dir().join(format!("dissonance-vault-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("e2ee.db");
        {
            let mut vault = Vault::open(&path, &KEY).unwrap();
            vault.write(|tx| tx.put_message(&message("m1", 1, text("the secret meeting is at nine")))).unwrap();
        }
        // Everything SQLite wrote (the file and its write-ahead log).
        let on_disk: Vec<u8> = std::fs::read_dir(&dir).unwrap().flat_map(|f| std::fs::read(f.unwrap().path()).unwrap()).collect();
        assert!(!on_disk.windows(14).any(|w| w == b"secret meeting"), "the text is readable on disk");
        assert!(on_disk.windows(2).any(|w| w == b"m1"), "ids are not hidden, by design");

        // The same key reads it back; another key is refused at once.
        let vault = Vault::open(&path, &KEY).unwrap();
        assert_eq!(vault.message("m1").unwrap().unwrap().body, text("the secret meeting is at nine"));
        drop(vault);
        assert!(Vault::open(&path, &[8; 32]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_value_moved_to_another_row_does_not_open() {
        let mut vault = Vault::in_memory(&KEY).unwrap();
        vault
            .write(|tx| {
                tx.put_message(&message("m1", 1, text("one")))?;
                tx.put_message(&message("m2", 2, text("two")))
            })
            .unwrap();
        vault.db.execute("UPDATE messages SET body = (SELECT body FROM messages WHERE message_id = 'm2') WHERE message_id = 'm1'", []).unwrap();
        assert!(vault.message("m1").is_err());
        assert_eq!(vault.message("m2").unwrap().unwrap().body, text("two"));
    }

    #[test]
    fn a_new_device_keeps_the_messages_and_signing_out_erases_them() {
        let mut vault = Vault::in_memory(&KEY).unwrap();
        vault
            .write(|tx| {
                tx.put_message(&message("m1", 1, text("kept")))?;
                tx.set_cursor("conv", Cursor { generation: 0, seq: 1 })?;
                tx.put_outbox(b"h", "conv", &text("pending"))
            })
            .unwrap();
        vault.write(|tx| tx.reset_device()).unwrap();
        assert_eq!(vault.messages("conv").unwrap().len(), 1);
        assert_eq!(vault.cursor("conv").unwrap(), None);
        assert_eq!(vault.outbox_len().unwrap(), 0);

        vault.write(|tx| tx.wipe()).unwrap();
        assert!(vault.messages("conv").unwrap().is_empty());
    }

    #[test]
    fn whom_this_account_verified_is_kept_sealed_through_a_new_device_until_signing_out() {
        let mut vault = Vault::in_memory(&KEY).unwrap();
        let write = |vault: &mut Vault, batch: Batch| vault.write(|tx| tx.apply(&batch)).unwrap();
        assert_eq!(vault.verified("bruno").unwrap(), None);
        write(&mut vault, Batch::of(vec![Op::SetVerified { user: "bruno".into(), fingerprint: b"fingerprint".to_vec() }]));
        assert_eq!(vault.verified("bruno").unwrap().as_deref(), Some(&b"fingerprint"[..]));
        let stored: Vec<u8> = vault.db.query_row("SELECT fingerprint FROM verified", [], |r| r.get(0)).unwrap();
        assert!(!stored.windows(11).any(|w| w == b"fingerprint"));

        write(&mut vault, Batch { put: vec![(b"k".to_vec(), b"new".to_vec())], delete: vec![], ops: vec![Op::ResetDevice] });
        assert!(vault.verified("bruno").unwrap().is_some());
        write(&mut vault, Batch::of(vec![Op::ClearVerified { user: "bruno".into() }]));
        assert_eq!(vault.verified("bruno").unwrap(), None);
        write(&mut vault, Batch::of(vec![Op::SetVerified { user: "carla".into(), fingerprint: vec![1] }]));
        write(&mut vault, Batch::of(vec![Op::Wipe]));
        assert_eq!(vault.verified("carla").unwrap(), None);
    }

    #[test]
    fn the_backup_s_root_key_is_kept_sealed_with_what_is_left_to_upload() {
        use dissonance_e2ee::backup::RootKey;
        let mut vault = Vault::in_memory(&KEY).unwrap();
        let write = |vault: &mut Vault, batch: Batch| vault.write(|tx| tx.apply(&batch)).unwrap();
        assert_eq!(vault.backup_root().unwrap(), None);
        write(&mut vault, Batch::of(vec![Op::SetBackupRoot(RootKey::from_bytes([9; 32])), Op::QueueBackup(vec!["m:2".into(), "m:1".into()])]));
        assert_eq!(vault.backup_root().unwrap(), Some(vec![9; 32]));
        let stored: Vec<u8> = vault.db.query_row("SELECT value FROM meta WHERE key = 'backup_root'", [], |r| r.get(0)).unwrap();
        assert!(!stored.windows(32).any(|w| w == [9; 32]), "the root key is sealed");
        write(&mut vault, Batch::of(vec![Op::QueueBackup(vec!["m:1".into(), "v:bruno".into()]), Op::DequeueBackup(vec!["m:2".into()])]));
        assert_eq!(vault.backup_pending().unwrap(), ["m:1", "v:bruno"]);

        // A new device keeps it; turning it off or signing out forgets it.
        write(&mut vault, Batch::of(vec![Op::ResetDevice]));
        assert!(vault.backup_root().unwrap().is_some());
        write(&mut vault, Batch::of(vec![Op::ClearBackup]));
        assert_eq!((vault.backup_root().unwrap(), vault.backup_pending().unwrap().len()), (None, 0));
        write(&mut vault, Batch::of(vec![Op::SetBackupRoot(RootKey::from_bytes([9; 32])), Op::QueueBackup(vec!["m:1".into()])]));
        write(&mut vault, Batch::of(vec![Op::Wipe]));
        assert_eq!((vault.backup_root().unwrap(), vault.backup_pending().unwrap().len()), (None, 0));

        write(&mut vault, Batch::of(vec![
            Op::PutMessage(message("m1", 1, text("a"))),
            Op::SetVerified { user: "bruno".into(), fingerprint: vec![1] },
        ]));
        assert_eq!((vault.message_ids().unwrap(), vault.verified_users().unwrap()), (vec!["m1".to_string()], vec!["bruno".to_string()]));
    }

    #[test]
    fn account_keys_are_kept_sealed_through_a_new_device_until_signing_out() {
        let mut vault = Vault::in_memory(&KEY).unwrap();
        let write = |vault: &mut Vault, batch: Batch| vault.write(|tx| tx.apply(&batch)).unwrap();
        assert_eq!(vault.account_key("ana").unwrap(), None);
        write(&mut vault, Batch::of(vec![Op::SetAccountKey { user: "ana".into(), key: Some(vec![5; 32]) }]));
        assert_eq!(vault.account_key("ana").unwrap(), Some(vec![5; 32]));
        let stored: Vec<u8> = vault.db.query_row("SELECT key FROM account_keys", [], |r| r.get(0)).unwrap();
        assert!(!stored.windows(32).any(|w| w == [5; 32]));
        write(&mut vault, Batch::of(vec![Op::ResetDevice]));
        assert!(vault.account_key("ana").unwrap().is_some());
        write(&mut vault, Batch::of(vec![Op::SetAccountKey { user: "ana".into(), key: None }]));
        assert_eq!(vault.account_key("ana").unwrap(), None);
        write(&mut vault, Batch::of(vec![Op::SetAccountKey { user: "bruno".into(), key: Some(vec![1; 32]) }, Op::Wipe]));
        assert_eq!(vault.account_key("bruno").unwrap(), Some(vec![1; 32]), "the batch's own ops come after its wipe");
        write(&mut vault, Batch::of(vec![Op::Wipe]));
        assert_eq!(vault.account_key("bruno").unwrap(), None);
    }
}
