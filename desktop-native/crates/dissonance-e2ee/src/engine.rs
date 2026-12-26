//! An app's device at work: joining its conversations' groups, reading each
//! conversation's sequence, sending, and looking after the groups (docs/e2ee.md §4).
//!
//! [`Device`] decides what is valid. [`Engine`] decides when to ask the server, what to
//! save and what to do when the server says "not now". It is the same on every client:
//! what differs is how a client reaches the server ([`Server`]) and where it keeps things
//! ([`Store`]), and each client brings those.
//!
//! Three rules shape everything here:
//!
//! - **Save, then send.** What an operation changed in the MLS state is saved before its
//!   result leaves the device.
//! - **Read the sequence in order.** Every item the server numbered is handled once, in
//!   order, and the MLS state, the message it produced and "how far I read" are written
//!   together ([`Batch`]).
//! - **Own things come back.** A message or a commit of this device is settled when the
//!   server relays it back, in its place in the sequence: until then a message waits in
//!   the outbox and a commit stays pending.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use web_time::Instant;
use zeroize::Zeroize;

use crate::account::{self, AccountKey};
use crate::backup::{self, RecoveryKey, RootKey};
use crate::safety::{self, Fingerprint, SafetyNumber};
use crate::{Commit, Device, Directory, Envelope, Error as CryptoError, Identity, Incoming, Member, Problem};

/// One-time key packages kept on the server, and when to top them up.
const KEY_PACKAGES: usize = 20;
const KEY_PACKAGES_LOW: usize = 8;

/// How many times one call goes around "the server moved on, catch up and try again".
const ROUNDS: usize = 5;

/// How often a conversation's group is compared with the server's device list when
/// nothing asked for it. A device whose session ended leaves no trace in the sequence,
/// so this is how the others get to remove it; meanwhile the server already delivers
/// nothing to it.
const REVIEW_EVERY: Duration = Duration::from_secs(600);

// -- what is kept ---------------------------------------------------------------------------

/// How far the device read a conversation's sequence, and of which group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub generation: u32,
    pub seq: u64,
}

/// A file of a message, as the envelope carried it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredAttachment {
    pub url: String,
    pub key: Vec<u8>,
    pub sha256: Vec<u8>,
    pub name: String,
    pub content_type: String,
    pub size: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// What the app has of a message's content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Body {
    /// The text and files. `edited`: an edit by its author replaced the text.
    Text { text: String, attachments: Vec<StoredAttachment>, edited: bool },
    /// Sent by a newer app: "update the app to see this message".
    Unsupported { version: u64, kind: String },
    /// It could not be decrypted, and never will be on this device.
    Unreadable,
}

/// A decrypted message of an encrypted conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredMessage {
    pub message_id: String,
    pub conversation_id: String,
    pub seq: u64,
    /// The account that wrote it (as MLS authenticated it, not as the server said).
    pub author: String,
    pub body: Body,
}

/// Something that happened to a conversation's group, to show in the conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum NoticeKind {
    /// A device joined (`by` is whose commit it was: the device itself when it joined
    /// from outside).
    DeviceAdded { user: String, device: String, by: String },
    DeviceRemoved { user: String, device: String, by: String },
    /// A device was in the group that the server does not vouch for. `problem` is
    /// `not_in_conversation` or `key_mismatch`; this device removed it.
    Suspicious { user: String, device: String, problem: String },
    /// This device had to join the group again (it had lost its place).
    Rejoined,
    /// Someone whose safety number this account had compared has other devices now: the
    /// number changed, and has to be compared again (docs/e2ee.md §6).
    VerificationChanged { user: String },
    /// The account key this device knew for someone is not what the server lists any more:
    /// another one, or none. Their devices are then vouched for by the new key, or by
    /// nothing, and only the server says so (docs/e2ee.md §15): it is always told, to
    /// whoever had not compared numbers too (they get `VerificationChanged`).
    AccountKeyChanged { user: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub conversation_id: String,
    pub seq: u64,
    pub kind: NoticeKind,
}

/// One thing to write, next to the MLS state, in a [`Batch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    SetCursor { conversation_id: String, cursor: Cursor },
    ClearCursor { conversation_id: String },
    PutMessage(StoredMessage),
    DeleteMessage { message_id: String },
    /// Keeps what is about to be sent, by the hash of its ciphertext.
    PutOutbox { hash: Vec<u8>, conversation_id: String, body: Body },
    DeleteOutbox { hash: Vec<u8> },
    AddNotice(Notice),
    /// This account compared its safety number with `user`'s, whose devices then had this
    /// fingerprint (`safety::fingerprint`). Kept when the device is replaced (it is the
    /// person's own judgement), erased with everything else on signing out.
    SetVerified { user: String, fingerprint: Vec<u8> },
    ClearVerified { user: String },
    /// This device has the account's backup open (docs/e2ee.md §15): its root key, which
    /// the store seals like the MLS state. Kept when the device is replaced.
    SetBackupRoot(RootKey),
    /// Forgets the backup's root key and what was still to upload (turned off).
    ClearBackup,
    /// A person's account key as the server last listed it (docs/e2ee.md §15), or None
    /// when they have none. Their safety number is computed from it. Kept when the device
    /// is replaced, erased on signing out.
    SetAccountKey { user: String, key: Option<Vec<u8>> },
    /// Records to upload to the backup (`m:<message>`, `v:<user>`), and records uploaded.
    QueueBackup(Vec<String>),
    DequeueBackup(Vec<String>),
    /// Forgets the device (a new one takes its place): its MLS state, where it was in
    /// each conversation and what it was sending. The messages it decrypted stay.
    ResetDevice,
    /// Erases everything (signing out).
    Wipe,
}

/// Everything one operation changes, to be written together or not at all: the MLS state
/// must never be ahead of, or behind, what was read of the sequence.
#[derive(Default)]
pub struct Batch {
    /// Entries of the MLS state to write. The values hold private keys: the store
    /// encrypts them (docs/e2ee.md §8).
    pub put: Vec<(Vec<u8>, Vec<u8>)>,
    /// Entries of the MLS state to delete.
    pub delete: Vec<Vec<u8>>,
    /// What else to write, in order.
    pub ops: Vec<Op>,
}

impl Batch {
    /// A batch that only does these things (nothing of the MLS state).
    pub fn of(ops: Vec<Op>) -> Self {
        Self { put: Vec::new(), delete: Vec::new(), ops }
    }

    pub fn is_empty(&self) -> bool {
        self.put.is_empty() && self.delete.is_empty() && self.ops.is_empty()
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        for (_, value) in &mut self.put {
            value.zeroize();
        }
    }
}

/// The store could not read or write.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct StoreError(pub String);

/// Where a client keeps the device's state and the messages it decrypted. A message
/// decrypts once, and a device cannot decrypt what it sent, so this is the only copy of
/// the text on the device.
///
/// Every method takes `&mut self`: one engine uses one store, and a store need not be
/// shareable between threads (a SQLite connection is not).
#[allow(async_fn_in_trait)]
pub trait Store {
    /// Every entry of the device's MLS state, to restore it.
    async fn state_entries(&mut self) -> std::result::Result<Vec<(Vec<u8>, Vec<u8>)>, StoreError>;
    async fn cursor(&mut self, conversation_id: &str) -> std::result::Result<Option<Cursor>, StoreError>;
    async fn message(&mut self, message_id: &str) -> std::result::Result<Option<StoredMessage>, StoreError>;
    /// The decrypted messages of a conversation, in the order of its sequence.
    async fn messages(&mut self, conversation_id: &str) -> std::result::Result<Vec<StoredMessage>, StoreError>;
    /// What happened to a conversation's group, oldest first.
    async fn notices(&mut self, conversation_id: &str) -> std::result::Result<Vec<Notice>, StoreError>;
    /// What was sent with the ciphertext of this hash and has not come back yet.
    async fn outbox(&mut self, hash: &[u8]) -> std::result::Result<Option<Body>, StoreError>;
    /// The fingerprint `user` had when this account compared safety numbers with them.
    async fn verified(&mut self, user: &str) -> std::result::Result<Option<Vec<u8>>, StoreError>;
    /// Everyone whose safety number this account compared.
    async fn verified_users(&mut self) -> std::result::Result<Vec<String>, StoreError>;
    /// The ids of every message kept, of every conversation.
    async fn message_ids(&mut self) -> std::result::Result<Vec<String>, StoreError>;
    /// A person's account key (`Op::SetAccountKey`).
    async fn account_key(&mut self, user: &str) -> std::result::Result<Option<Vec<u8>>, StoreError>;
    /// The backup's root key (`Op::SetBackupRoot`), when this device has the backup open.
    async fn backup_root(&mut self) -> std::result::Result<Option<Vec<u8>>, StoreError>;
    /// The records still to upload to the backup.
    async fn backup_pending(&mut self) -> std::result::Result<Vec<String>, StoreError>;
    /// Writes a batch: all of it, or none.
    async fn write(&mut self, batch: Batch) -> std::result::Result<(), StoreError>;
}

// -- what the server says ---------------------------------------------------------------------

/// Why the server did not do what was asked, as far as the engine cares.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    /// Not made in the group's current epoch (or another commit won it, or the group
    /// was reset): catch up and try again.
    #[error("the conversation moved on")]
    WrongEpoch,
    /// Someone else turned encryption on first.
    #[error("someone else did it first")]
    Conflict,
    /// This session already has another device, or the id belongs to another one.
    #[error("the device exists")]
    DeviceExists,
    /// The server has no end-to-end encryption.
    #[error("this server has no end-to-end encryption")]
    Unsupported,
    /// The account has no backup (it was turned off, maybe on another device).
    #[error("this account has no backup")]
    NoBackup,
    /// The backup holds as much as the server allows.
    #[error("the backup is full")]
    BackupFull,
    /// Anything else, in words for a person.
    #[error("{0}")]
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyPackageStatus {
    pub count: usize,
    pub last_resort: bool,
    pub max: usize,
    /// While the instance talks to others: the set for conversations hosted elsewhere,
    /// whose credential names it (docs/federation.md 9.3).
    pub federated: Option<FederatedKeyPackages>,
}

/// The second set of key packages, and the domain their credential names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FederatedKeyPackages {
    pub count: usize,
    pub last_resort: bool,
    pub domain: String,
}

/// A conversation's encryption: which group, in which epoch, how far its sequence went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupState {
    pub generation: u32,
    pub group: String,
    pub epoch: u64,
    pub seq: u64,
    /// Absent where the server leaves it out (refusals).
    pub group_info: Option<Vec<u8>>,
    /// How the conversation names this person, when it spans instances: `user@domain` in
    /// one hosted elsewhere (docs/federation.md 9.3). None: the account id, as always.
    pub you: Option<String>,
}

/// One item of a conversation's sequence.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub seq: u64,
    pub generation: u32,
    /// "message", "edit", "commit" or "proposal".
    pub kind: String,
    pub epoch: u64,
    /// Absent once the message it carried was deleted.
    pub data: Option<Vec<u8>>,
    pub sender_id: Option<String>,
    pub sender_device: Option<String>,
    pub message_id: Option<String>,
    /// The message a "message" item created, as the server shows it (no text). The
    /// engine only carries it to the app.
    pub message: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub events: Vec<Event>,
    pub has_more: bool,
}

/// A welcome waiting for this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingWelcome {
    pub id: String,
    pub conversation_id: String,
    pub generation: u32,
    /// This device reads the conversation's sequence after this number.
    pub seq: u64,
    pub welcome: Vec<u8>,
}

/// A key package taken for a device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claimed {
    pub device: String,
    pub key_package: Vec<u8>,
}

/// The server's list of a conversation's devices (docs/e2ee.md §14), with what it says
/// of account keys (§15): each device's signature by its person's account key, and the
/// account keys of the people who have one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Roster {
    pub devices: Vec<Member>,
    pub signatures: HashMap<Identity, Vec<u8>>,
    /// By person: the account id, or `user@domain` for someone of another instance
    /// ([`Identity::person`]).
    pub account_keys: HashMap<String, Vec<u8>>,
}

impl Roster {
    /// Whether a device counts: signed by its person's account key, when they have one.
    ///
    /// "When they have one" is the server's word (it lists the keys): a server that stops
    /// listing someone's key makes every device of theirs count. The engine cannot refuse
    /// that, because turning the backup off does the same honestly; what it does is never
    /// let it pass unsaid (`Engine::learn_account_keys`, `NoticeKind::AccountKeyChanged`).
    pub fn signed(&self, member: &Member) -> bool {
        let identity = &member.identity;
        match self.account_keys.get(&identity.person()) {
            None => true,
            Some(key) => self
                .signatures
                .get(identity)
                .is_some_and(|signature| account::verify_device(key, &identity.user, &identity.device, &member.signature_key, signature)),
        }
    }
}

/// Turning encryption on (or resetting it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enable {
    pub generation: u32,
    /// The group's epoch after adding the others.
    pub epoch: u64,
    pub group_info: Vec<u8>,
    pub welcome: Vec<u8>,
    /// Who the welcome is for.
    pub devices: Vec<String>,
}

/// Something to add to a conversation's sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Append {
    /// "message", "edit", "commit" or "proposal".
    pub kind: &'static str,
    pub generation: u32,
    /// The epoch it was made in.
    pub epoch: u64,
    pub data: Vec<u8>,
    /// A message: what it replies to.
    pub reply_to: Option<String>,
    /// An edit: the message it changes.
    pub message_id: Option<String>,
    /// A commit: the group information of the epoch it starts.
    pub group_info: Option<Vec<u8>>,
    /// A message: the uploads it holds, as their paths on the server. The server cannot
    /// read them in the ciphertext, and has to know which files belong to a message to
    /// keep them while it exists and delete them with it (docs/e2ee.md §7).
    pub attachments: Vec<String>,
}

/// How a client reaches the server (docs/e2ee.md §14).
#[allow(async_fn_in_trait)]
pub trait Server {
    async fn register_device(&self, id: &str, signature_key: &[u8]) -> std::result::Result<KeyPackageStatus, Refusal>;
    async fn delete_device(&self) -> std::result::Result<(), Refusal>;
    /// `federated`: the set for conversations hosted by other instances.
    async fn publish_key_packages(&self, packages: &[Vec<u8>], last_resort: Option<&[u8]>, federated: bool) -> std::result::Result<(), Refusal>;
    /// The devices of everyone in a conversation, with their signing keys, and their
    /// people's account keys and signatures.
    async fn devices(&self, conversation_id: &str) -> std::result::Result<Roster, Refusal>;
    /// Signatures of this account's devices by its account key: `(device id, signature)`.
    async fn sign_devices(&self, signatures: &[(String, Vec<u8>)]) -> std::result::Result<(), Refusal>;
    /// The account ids of the people in a conversation.
    async fn members(&self, conversation_id: &str) -> std::result::Result<Vec<String>, Refusal>;
    async fn claim_key_packages(&self, conversation_id: &str, devices: &[String]) -> std::result::Result<Vec<Claimed>, Refusal>;
    /// The conversation's encryption, or None when it has none.
    async fn state(&self, conversation_id: &str) -> std::result::Result<Option<GroupState>, Refusal>;
    async fn enable(&self, conversation_id: &str, request: &Enable) -> std::result::Result<GroupState, Refusal>;
    /// The conversation's sequence after number `after`, in order.
    async fn events(&self, conversation_id: &str, after: u64) -> std::result::Result<Page, Refusal>;
    async fn append(&self, conversation_id: &str, item: &Append) -> std::result::Result<Event, Refusal>;
    async fn welcomes(&self) -> std::result::Result<Vec<WaitingWelcome>, Refusal>;
    async fn ack_welcome(&self, id: &str) -> std::result::Result<(), Refusal>;
    /// The account's backup (docs/e2ee.md §15), or None when it has none.
    async fn backup(&self) -> std::result::Result<Option<BackupInfo>, Refusal>;
    /// Starts the backup, or keeps its records and stores the root key wrapped anew.
    /// `account_key`: the account key's public half, or None to keep the one there.
    async fn put_backup(&self, version: u8, wrapped_root: &[u8], account_key: Option<&[u8]>) -> std::result::Result<(), Refusal>;
    /// Turns the backup off: deletes it and every record.
    async fn delete_backup(&self) -> std::result::Result<(), Refusal>;
    /// Writes records, all or none; no data removes one. At most `BACKUP_BATCH`.
    async fn write_backup(&self, records: &[(String, Option<Vec<u8>>)]) -> std::result::Result<(), Refusal>;
    /// The records written after number `after`, in the order written.
    async fn backup_records(&self, after: u64, limit: usize) -> std::result::Result<BackupPage, Refusal>;
}

/// The account's backup, as the server keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupInfo {
    /// The layout of `wrapped_root` (`backup::VERSION`).
    pub version: u8,
    pub wrapped_root: Vec<u8>,
    /// The account key's public half, when the backup has one (docs/e2ee.md §15).
    pub account_key: Option<Vec<u8>>,
    pub records: u64,
    pub bytes: u64,
    /// How much the server lets one account keep.
    pub max_bytes: u64,
}

/// A record of the backup, sealed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupRecord {
    pub id: String,
    pub data: Vec<u8>,
    /// Its place in the order records were written.
    pub seq: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupPage {
    pub records: Vec<BackupRecord>,
    pub has_more: bool,
}

/// How many records go up in one request (the server takes at most this many).
pub const BACKUP_BATCH: usize = 100;
/// How many records come down in one request.
const BACKUP_PAGE: usize = 500;
/// How many batches go up after a write, at most: a backup turned on with a long history
/// goes up a little at a time, without holding the engine.
const BACKUP_BATCHES_AT_ONCE: usize = 3;
/// How long uploads rest after one failed.
const BACKUP_REST: Duration = Duration::from_secs(60);

// -- the engine -------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Server(#[from] Refusal),
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    #[error("e2ee store: {0}")]
    Store(#[from] StoreError),
    /// These people have no app that can read encrypted messages yet.
    #[error("someone in the conversation has no device that supports encryption")]
    MembersWithoutDevices(Vec<String>),
    /// Nobody else's device could be added (none has a key package).
    #[error("no device of the other people can be added right now")]
    NobodyToAdd,
    #[error("the conversation is not encrypted")]
    NotEncrypted,
    /// The server kept refusing; the conversation's state keeps moving.
    #[error("could not catch up with the conversation")]
    Busy,
    #[error("the server sent something this app cannot read: {0}")]
    Protocol(String),
    /// This person has no device in the conversation's group.
    #[error("{0} has no device in this conversation")]
    NotInGroup(String),
    /// The account has no backup.
    #[error("this account has no backup")]
    NoBackup,
    /// The account has a backup this device does not have open: open it with the
    /// recovery key, or turn it off first.
    #[error("this account already has a backup")]
    BackupExists,
    /// The recovery key does not open the backup (a typo, or an old key).
    #[error("this recovery key does not open the backup")]
    WrongRecoveryKey,
    /// The account has an account key and this device is not signed by it yet: it joins
    /// no conversation until the backup is opened here (docs/e2ee.md §15).
    #[error("this device is not signed by the account key yet")]
    NotSigned,
}

/// Where the account's backup stands, for this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupState {
    /// The account has none.
    Off,
    /// The account has one this device does not have open: ask for the recovery key.
    Locked,
    /// This device has it open and uploads to it.
    On,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackupStatus {
    pub state: BackupState,
    /// Records and bytes the server keeps, and how many bytes it allows (0 when off).
    pub records: u64,
    pub bytes: u64,
    pub max_bytes: u64,
    /// Records this device has still to upload.
    pub pending: usize,
}

/// What a record of the backup holds, as JSON (docs/e2ee.md §15).
#[derive(Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum Saved {
    /// The first record of a backup: a device that opens it knows the root key is the one
    /// the records are sealed with.
    Check,
    Message { message: StoredMessage },
    Verified { user: String, fingerprint: Vec<u8> },
}

const CHECK_RECORD: &str = "check";

fn message_record(message_id: &str) -> String {
    format!("m:{message_id}")
}

fn verified_record(user: &str) -> String {
    format!("v:{user}")
}

/// An id the server takes: 1 to 200 printable ASCII characters.
fn valid_record_id(id: &str) -> bool {
    (1..=200).contains(&id.len()) && id.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

/// Whether this account compared safety numbers with someone (docs/e2ee.md §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    Unverified,
    /// Compared, and their devices are the same since.
    Verified,
    /// Compared, but their devices changed since: compare again.
    Changed,
}

pub type Result<T> = std::result::Result<T, EngineError>;

/// What changed for the app to show, after the engine read some of the sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    /// A message arrived, was sent by this device, or was edited: its current content.
    Message(StoredMessage),
    Notice(Notice),
}

/// The key of a call in an encrypted conversation (docs/e2ee.md §16), from its group's
/// current epoch: every device of the conversation's people has the same, nobody else.
#[derive(Clone, PartialEq, Eq)]
pub struct CallKey {
    pub epoch: u64,
    pub key: Vec<u8>,
}

impl std::fmt::Debug for CallKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CallKey {{ epoch: {}, key: … }}", self.epoch)
    }
}

impl CallKey {
    /// Where LiveKit keeps it in its key ring: a frame says which index it was made with,
    /// so a device still on the previous epoch's key keeps decrypting until it catches up.
    pub fn index(&self) -> u32 {
        (self.epoch % CALL_KEY_RING as u64) as u32
    }

    /// How it goes into LiveKit: as text, which both SDKs stretch the way they stretch a
    /// passphrase (PBKDF2), the derivation the native app and the web already share.
    pub fn as_text(&self) -> String {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.encode(&self.key)
    }
}

/// LiveKit's key ring (its default size).
pub const CALL_KEY_RING: u32 = 16;
const CALL_LABEL: &str = "dissonance call v1";

/// What sending something gave: what changed to show, and the item as the server took it
/// (with the message it created, for a message).
#[derive(Debug, Clone)]
pub struct Sent {
    pub updates: Vec<Update>,
    pub event: Event,
}

/// An app's device, and everything it keeps.
pub struct Engine<T: Store> {
    device: Device,
    store: T,
    /// When this device last looked after each conversation's group in this run, and
    /// the conversations where something changed since (a commit, a request to leave,
    /// joining). Looking after a group costs two requests, so it is done when asked
    /// (`check`), when something changed, and every `REVIEW_EVERY` otherwise.
    tended: HashMap<String, Instant>,
    restless: HashSet<String>,
    /// The backup's root key, when this device has the backup open, and the records it
    /// has still to upload (as the store keeps them).
    backup: Option<RootKey>,
    pending: BTreeSet<String>,
    /// When an upload last failed: the next ones wait `BACKUP_REST`.
    backup_failed: Option<Instant>,
    /// This device made sure in this run that its account key is on the server and that
    /// it is signed by it.
    account_checked: bool,
}

/// What handling one item of the sequence asks of the caller.
enum Step {
    Done,
    /// This device can no longer follow the group (it was removed, or its state is
    /// behind): it has to join again.
    Rejoin,
}

fn group_of(conversation_id: &str, generation: u32) -> String {
    format!("{conversation_id}:{generation}")
}

fn body_of(envelope: &Envelope) -> Body {
    match envelope {
        Envelope::Text { text, attachments } => Body::Text {
            text: text.clone(),
            attachments: attachments
                .iter()
                .map(|a| StoredAttachment {
                    url: a.url.clone(),
                    key: a.key.to_vec(),
                    sha256: a.sha256.to_vec(),
                    name: a.name.clone(),
                    content_type: a.content_type.clone(),
                    size: a.size,
                    width: a.width,
                    height: a.height,
                })
                .collect(),
            edited: false,
        },
        // An edit is never stored as a message of its own.
        Envelope::Edit { text, .. } => Body::Text { text: text.clone(), attachments: Vec::new(), edited: true },
        Envelope::Unsupported { version, kind } => Body::Unsupported { version: *version, kind: kind.clone() },
    }
}

impl<T: Store> Engine<T> {
    // -- the device ---------------------------------------------------------------------

    /// Opens this account's device: the one in `store`, or a new one. Registers it with
    /// the server and makes sure key packages are published. `new_id` makes the id of a
    /// new device (a UUID).
    pub async fn open(server: &impl Server, mut store: T, user_id: &str, new_id: fn() -> String) -> Result<Self> {
        let saved = store.state_entries().await?;
        let restored = if saved.is_empty() { None } else { Device::restore(saved).ok() };
        let mut engine = match restored {
            Some(device) if device.identity().user == user_id => {
                Self::with(device, store)
            }
            // Nothing saved, a state that does not load, or another account's.
            _ => {
                let device = Device::create(Identity::new(user_id, &new_id())?)?;
                let mut engine = Self::with(device, store);
                engine.save_with(vec![Op::ResetDevice]).await?;
                engine
            }
        };
        engine.save().await?;
        engine.backup = engine.store.backup_root().await?.and_then(|b| <[u8; 32]>::try_from(b).ok()).map(RootKey::from_bytes);
        engine.pending = engine.store.backup_pending().await?.into_iter().collect();

        let status = engine.register(server, user_id, new_id).await?;
        engine.publish_key_packages(server, status).await?;
        Ok(engine)
    }

    fn with(device: Device, store: T) -> Self {
        Self {
            device,
            store,
            tended: HashMap::new(),
            restless: HashSet::new(),
            backup: None,
            pending: BTreeSet::new(),
            backup_failed: None,
            account_checked: false,
        }
    }

    async fn register(&mut self, server: &impl Server, user_id: &str, new_id: fn() -> String) -> Result<KeyPackageStatus> {
        for attempt in 0..3 {
            let identity = self.device.identity().clone();
            match server.register_device(&identity.device, &self.device.signature_key()).await {
                Ok(status) => return Ok(status),
                Err(Refusal::DeviceExists) => {
                    if attempt == 0 {
                        // This session has another device on the server (this app's
                        // store was lost or replaced): that one is gone for good.
                        server.delete_device().await?;
                    } else {
                        // The id is someone else's now. Start over as a new device.
                        self.device = Device::create(Identity::new(user_id, &new_id())?)?;
                        self.save_with(vec![Op::ResetDevice]).await?;
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err(EngineError::Busy)
    }

    async fn publish_key_packages(&mut self, server: &impl Server, status: KeyPackageStatus) -> Result<()> {
        let wanted = KEY_PACKAGES.min(status.max);
        self.top_up(server, None, status.count, status.last_resort, wanted).await?;
        // The set for conversations hosted by other instances, while this one talks to them.
        if let Some(federated) = &status.federated {
            self.top_up(server, Some(&federated.domain), federated.count, federated.last_resort, wanted).await?;
        }
        Ok(())
    }

    async fn top_up(&mut self, server: &impl Server, domain: Option<&str>, count: usize, has_last_resort: bool, wanted: usize) -> Result<()> {
        let packages = if count < KEY_PACKAGES_LOW.min(wanted) { self.device.key_packages_as(domain, wanted - count)? } else { Vec::new() };
        let last_resort = if has_last_resort { None } else { Some(self.device.last_resort_key_package_as(domain)?) };
        if packages.is_empty() && last_resort.is_none() {
            return Ok(());
        }
        // Their private parts are saved before anyone can use the public ones.
        self.save().await?;
        server.publish_key_packages(&packages, last_resort.as_deref(), domain.is_some()).await?;
        Ok(())
    }

    /// Tops up the key packages others take to add this device (call now and then).
    pub async fn refresh_key_packages(&mut self, server: &impl Server) -> Result<()> {
        let identity = self.device.identity().clone();
        let status = server.register_device(&identity.device, &self.device.signature_key()).await?;
        self.publish_key_packages(server, status).await
    }

    /// This device's id on the server.
    pub fn device_id(&self) -> &str {
        &self.device.identity().device
    }

    /// Signing out: asks to leave every group, stops being a device, erases the store.
    pub async fn sign_out(mut self, server: &impl Server) -> Result<()> {
        for group in self.device.groups() {
            let Some((conversation_id, generation)) = group.rsplit_once(':') else { continue };
            let (Ok(generation), Ok(epoch)) = (generation.parse::<u32>(), self.device.epoch(&group)) else { continue };
            if let Ok(proposal) = self.device.leave(&group) {
                // Best effort: a group that does not hear it removes this device anyway,
                // once the server stops listing it.
                let item = Append {
                    kind: "proposal",
                    generation,
                    epoch,
                    data: proposal,
                    reply_to: None,
                    message_id: None,
                    group_info: None,
                    attachments: Vec::new(),
                };
                let _ = server.append(conversation_id, &item).await;
            }
        }
        let _ = server.delete_device().await;
        self.store.write(Batch::of(vec![Op::Wipe])).await?;
        Ok(())
    }

    // -- what the app shows -------------------------------------------------------------

    /// The store, to read what this device keeps (its messages, its notices).
    pub fn store(&self) -> &T {
        &self.store
    }

    // -- saving -------------------------------------------------------------------------

    /// Writes what changed in the MLS state.
    async fn save(&mut self) -> Result<()> {
        self.save_with(Vec::new()).await
    }

    /// Writes what changed in the MLS state together with something else.
    /// With the backup open, what changes in it is queued for upload in the same write.
    async fn save_with(&mut self, mut ops: Vec<Op>) -> Result<()> {
        let queued = if self.backup.is_some() { backed_up(&ops) } else { Vec::new() };
        if !queued.is_empty() {
            ops.push(Op::QueueBackup(queued.clone()));
        }
        let changes = self.device.take_changes();
        let batch = Batch { put: changes.put().to_vec(), delete: changes.delete().to_vec(), ops };
        if !batch.is_empty() {
            self.store.write(batch).await?;
        }
        self.pending.extend(queued);
        Ok(())
    }

    // -- turning encryption on ----------------------------------------------------------

    /// Turns encryption on in a conversation: creates the group with every device that
    /// can be added, and tells the server. If someone else did it at the same moment,
    /// joins theirs. `reset` starts a new group for a conversation already encrypted.
    pub async fn enable(&mut self, server: &impl Server, conversation_id: &str, reset: bool) -> Result<Vec<Update>> {
        let state = server.state(conversation_id).await?;
        let generation = match (&state, reset) {
            (None, _) => 0,
            (Some(state), true) => state.generation + 1,
            // Already encrypted: nothing to turn on, only to catch up with.
            (Some(_), false) => return self.catch_up(server, conversation_id).await,
        };

        let roster = server.devices(conversation_id).await?;
        if !roster.signed(&self.me()) {
            return Err(EngineError::NotSigned);
        }
        // A device of someone with an account key counts only with its signature.
        let listed: Vec<Member> = roster.devices.iter().filter(|d| roster.signed(d)).cloned().collect();
        let members = server.members(conversation_id).await?;
        let without: Vec<String> = members.iter().filter(|m| !listed.iter().any(|d| d.identity.person() == **m)).cloned().collect();
        if !without.is_empty() {
            return Err(EngineError::MembersWithoutDevices(without));
        }

        let others: Vec<String> =
            listed.iter().filter(|d| d.identity.device != self.device_id()).map(|d| d.identity.device.clone()).collect();
        let claimed = server.claim_key_packages(conversation_id, &others).await?;
        if claimed.is_empty() {
            return Err(EngineError::NobodyToAdd);
        }
        let packages: Vec<Vec<u8>> = claimed.iter().map(|c| c.key_package.clone()).collect();

        // An older group of this conversation, or a leftover of an attempt that failed.
        self.forget_groups_of(conversation_id).await?;
        let group = group_of(conversation_id, generation);
        self.device.create_group(&group)?;
        let commit = match self.device.add(&group, &packages, &Directory::new(listed)) {
            Ok(commit) => commit,
            Err(e) => {
                self.forget_groups_of(conversation_id).await?;
                return Err(e.into());
            }
        };
        self.save().await?;

        let request = Enable {
            generation,
            epoch: commit.epoch + 1,
            group_info: commit.group_info.clone(),
            welcome: commit.welcome.clone().unwrap_or_default(),
            devices: claimed.iter().map(|c| c.device.clone()).collect(),
        };
        match server.enable(conversation_id, &request).await {
            Ok(state) => {
                // Nobody else is in the group yet, so this commit is not relayed back:
                // it is applied now.
                self.device.confirm_commit(&group)?;
                let cursor = Cursor { generation, seq: state.seq };
                self.save_with(vec![Op::SetCursor { conversation_id: conversation_id.to_string(), cursor }]).await?;
                Ok(Vec::new())
            }
            Err(e) => {
                self.forget_groups_of(conversation_id).await?;
                if e == Refusal::Conflict {
                    // Someone else turned it on first: theirs is the group.
                    self.catch_up(server, conversation_id).await
                } else {
                    Err(e.into())
                }
            }
        }
    }

    /// Drops every group this device has of the conversation.
    async fn forget_groups_of(&mut self, conversation_id: &str) -> Result<()> {
        let prefix = format!("{conversation_id}:");
        let mut dropped = false;
        for group in self.device.groups() {
            if group.starts_with(&prefix) {
                self.device.forget_group(&group)?;
                dropped = true;
            }
        }
        if dropped {
            self.save_with(vec![Op::ClearCursor { conversation_id: conversation_id.to_string() }]).await?;
        }
        Ok(())
    }

    // -- joining ------------------------------------------------------------------------

    /// Makes sure this device is in the conversation's current group, joining if it has
    /// to: with a welcome that waits for it, or from outside. `returning`: it had a place
    /// in this conversation before, so joining from outside is coming back.
    async fn join(
        &mut self,
        server: &impl Server,
        conversation_id: &str,
        mut state: GroupState,
        returning: bool,
        updates: &mut Vec<Update>,
    ) -> Result<GroupState> {
        let mut allowed = None;
        for _ in 0..ROUNDS {
            let group = state.group.clone();
            let has = self.device.groups().contains(&group);
            let placed = self.store.cursor(conversation_id).await?.is_some_and(|c| c.generation == state.generation);
            if has && placed && self.device.is_member(&group)? {
                return Ok(state);
            }
            // A device of an account with an account key joins only once signed by it:
            // the others would remove it (docs/e2ee.md §15).
            if allowed.is_none() {
                let me = Member { identity: self.identity_as(state.you.as_deref()), signature_key: self.device.signature_key() };
                allowed = Some(server.devices(conversation_id).await?.signed(&me));
            }
            if allowed == Some(false) {
                return Err(EngineError::NotSigned);
            }
            // A group it was removed from, an older generation, or one it has no
            // position in: nothing of it is of use.
            self.forget_groups_of(conversation_id).await?;
            self.restless.insert(conversation_id.to_string());

            for welcome in server.welcomes().await? {
                if welcome.conversation_id != conversation_id {
                    continue;
                }
                let usable = welcome.generation == state.generation
                    && matches!(self.device.join(&welcome.welcome), Ok(joined) if joined == group);
                if usable {
                    let cursor = Cursor { generation: welcome.generation, seq: welcome.seq };
                    self.save_with(vec![Op::SetCursor { conversation_id: conversation_id.to_string(), cursor }]).await?;
                } else {
                    // An old group's, or one this device cannot open: of no use.
                    self.forget_groups_of(conversation_id).await?;
                }
                let _ = server.ack_welcome(&welcome.id).await;
                if usable {
                    return Ok(state);
                }
            }

            // Nobody invited this device: it joins from outside, with the group
            // information the server keeps.
            let info = state.group_info.as_deref().ok_or_else(|| EngineError::Protocol("no group information".into()))?;
            let domain = self.identity_as(state.you.as_deref()).domain;
            let joined = self.device.join_external_as(info, domain.as_deref())?;
            self.save().await?;
            let item = Append {
                kind: "commit",
                generation: state.generation,
                epoch: joined.epoch,
                data: joined.commit,
                reply_to: None,
                message_id: None,
                group_info: Some(joined.group_info),
                attachments: Vec::new(),
            };
            match server.append(conversation_id, &item).await {
                Ok(event) => {
                    let cursor = Cursor { generation: state.generation, seq: event.seq };
                    let mut ops = vec![Op::SetCursor { conversation_id: conversation_id.to_string(), cursor }];
                    // The first time is a device arriving, which the others show; a
                    // return is worth telling its own person too.
                    if returning {
                        let notice = Notice { conversation_id: conversation_id.to_string(), seq: event.seq, kind: NoticeKind::Rejoined };
                        ops.push(Op::AddNotice(notice.clone()));
                        updates.push(Update::Notice(notice));
                    }
                    self.save_with(ops).await?;
                    return Ok(state);
                }
                Err(Refusal::WrongEpoch) => {
                    // The group moved while this device was joining: take the new state.
                    self.forget_groups_of(conversation_id).await?;
                    state = server.state(conversation_id).await?.ok_or(EngineError::NotEncrypted)?;
                }
                Err(e) => {
                    self.forget_groups_of(conversation_id).await?;
                    return Err(e.into());
                }
            }
        }
        Err(EngineError::Busy)
    }

    // -- reading the sequence -----------------------------------------------------------

    /// `sync`, and looks after the group whether or not something changed: when the
    /// conversation is opened, so a device the server stopped listing is removed then.
    pub async fn check(&mut self, server: &impl Server, conversation_id: &str) -> Result<Vec<Update>> {
        self.restless.insert(conversation_id.to_string());
        self.sync(server, conversation_id).await
    }

    /// Catches up with a conversation: joins its group if needed, reads everything new in
    /// its sequence, and does what the group needs of this device (commit a request to
    /// leave, remove a device the server no longer lists). An unencrypted conversation
    /// has nothing to read.
    pub async fn sync(&mut self, server: &impl Server, conversation_id: &str) -> Result<Vec<Update>> {
        let updates = self.catch_up(server, conversation_id).await?;
        self.back_up_some(server).await;
        Ok(updates)
    }

    async fn catch_up(&mut self, server: &impl Server, conversation_id: &str) -> Result<Vec<Update>> {
        let mut updates = Vec::new();
        let returning = self.store.cursor(conversation_id).await?.is_some();
        for _ in 0..ROUNDS {
            let Some(state) = server.state(conversation_id).await? else {
                return Ok(updates);
            };
            let state = self.join(server, conversation_id, state, returning, &mut updates).await?;
            if !self.read(server, conversation_id, &state.group, &mut updates).await? {
                // It lost its place while reading: join again and read from there.
                self.forget_groups_of(conversation_id).await?;
                continue;
            }
            let overdue = self.tended.get(conversation_id).is_none_or(|at| at.elapsed() >= REVIEW_EVERY);
            let due = self.restless.contains(conversation_id) || overdue;
            if !due {
                return Ok(updates);
            }
            // The conversation stays restless until a review of its group ends: if this
            // one fails (the server did not answer), nothing is sent to whoever is in the
            // group before another one is done (`send_now`).
            self.restless.insert(conversation_id.to_string());
            let committed = self.tend(server, conversation_id, &state, &mut updates).await?;
            self.tended.insert(conversation_id.to_string(), Instant::now());
            if !committed {
                self.restless.remove(conversation_id);
                return Ok(updates);
            }
            // It committed something (or lost a race doing so): read what came of it.
        }
        Err(EngineError::Busy)
    }

    /// Reads the sequence from where this device stopped. False: it has to join again.
    async fn read(&mut self, server: &impl Server, conversation_id: &str, group: &str, updates: &mut Vec<Update>) -> Result<bool> {
        loop {
            let after = self.store.cursor(conversation_id).await?.map(|c| c.seq).unwrap_or(0);
            let page = server.events(conversation_id, after).await?;
            for event in &page.events {
                if let Step::Rejoin = self.handle(conversation_id, group, event, updates).await? {
                    return Ok(false);
                }
            }
            if !page.has_more {
                return Ok(true);
            }
        }
    }

    /// An item of the sequence that arrived on the socket. In order: handled at once.
    /// Anything else (a gap, another group, a commit, which may ask something of this
    /// device): catches up through the server.
    pub async fn ingest(&mut self, server: &impl Server, conversation_id: &str, event: &Event) -> Result<Vec<Update>> {
        let updates = self.take(server, conversation_id, event).await?;
        self.back_up_some(server).await;
        Ok(updates)
    }

    async fn take(&mut self, server: &impl Server, conversation_id: &str, event: &Event) -> Result<Vec<Update>> {
        let Some(cursor) = self.store.cursor(conversation_id).await? else {
            return self.catch_up(server, conversation_id).await;
        };
        if event.generation == cursor.generation && event.seq <= cursor.seq {
            return Ok(Vec::new());
        }
        let group = group_of(conversation_id, cursor.generation);
        let next = event.generation == cursor.generation && event.seq == cursor.seq + 1 && self.device.groups().contains(&group);
        if !next || event.kind == "commit" {
            return self.catch_up(server, conversation_id).await;
        }
        let mut updates = Vec::new();
        match self.handle(conversation_id, &group, event, &mut updates).await? {
            Step::Done => Ok(updates),
            Step::Rejoin => {
                self.forget_groups_of(conversation_id).await?;
                updates.extend(self.catch_up(server, conversation_id).await?);
                Ok(updates)
            }
        }
    }

    /// Handles one item, and writes what it changed together with "read up to here".
    async fn handle(&mut self, conversation_id: &str, group: &str, event: &Event, updates: &mut Vec<Update>) -> Result<Step> {
        let Some(cursor) = self.store.cursor(conversation_id).await? else { return Ok(Step::Rejoin) };
        if event.generation != cursor.generation || event.seq <= cursor.seq {
            return Ok(Step::Done);
        }
        let read_to = Op::SetCursor {
            conversation_id: conversation_id.to_string(),
            cursor: Cursor { generation: cursor.generation, seq: event.seq },
        };
        let mine = event.sender_device.as_deref() == Some(self.device_id());
        if matches!(event.kind.as_str(), "commit" | "proposal") {
            self.restless.insert(conversation_id.to_string());
        }

        // What a message or an edit holds: this device's own (its text is in the outbox,
        // under the hash of the ciphertext), or what was read (None: unreadable).
        enum Content {
            Own([u8; 32]),
            Read(String, Option<Body>),
        }
        let mut content: Option<(String, Content)> = None;
        let mut notices: Vec<Notice> = Vec::new();
        let notice = |kind| Notice { conversation_id: conversation_id.to_string(), seq: event.seq, kind };
        // Who of the people this account verified still matched before a commit.
        let matched_before = if event.kind == "commit" { self.verified_matching(group).await? } else { Vec::new() };

        match (event.kind.as_str(), event.data.as_deref()) {
            // A deleted message: its ciphertext is gone from the server, and its text
            // goes from here too.
            ("message", None) => {
                if let Some(message_id) = event.message_id.clone() {
                    self.save_with(vec![Op::DeleteMessage { message_id }, read_to]).await?;
                    return Ok(Step::Done);
                }
            }
            (_, None) => {}

            ("commit", Some(_)) if mine => {
                // This device's own commit, in its place in the sequence: applied now.
                if self.device.has_pending_commit(group)? {
                    self.device.confirm_commit(group)?;
                }
            }
            ("commit", Some(bytes)) => {
                // Someone else's commit took this epoch: one of this device's that was
                // still waiting lost.
                self.device.discard_commit(group)?;
                match self.device.process(group, bytes) {
                    Ok(Incoming::Commit { from, added, removed, removed_self, .. }) => {
                        if removed_self {
                            self.save().await?;
                            return Ok(Step::Rejoin);
                        }
                        let by = from.to_string();
                        // A device that came back replaces its old entry: one line, not two.
                        let me = self.own_identity(group);
                        for device in added.iter().filter(|d| **d != me) {
                            notices.push(notice(NoticeKind::DeviceAdded { user: device.person(), device: device.device.clone(), by: by.clone() }));
                        }
                        for device in removed.iter().filter(|d| !added.contains(d)) {
                            notices.push(notice(NoticeKind::DeviceRemoved { user: device.person(), device: device.device.clone(), by: by.clone() }));
                        }
                    }
                    // The group went somewhere this device cannot follow.
                    _ => {
                        self.save().await?;
                        return Ok(Step::Rejoin);
                    }
                }
            }

            ("proposal", Some(bytes)) if !mine => {
                // A request to leave. One this device cannot read changes nothing here:
                // whoever can read it commits it.
                let _ = self.device.process(group, bytes);
            }
            ("proposal", Some(_)) => {}

            (kind @ ("message" | "edit"), Some(bytes)) => {
                let Some(message_id) = event.message_id.clone() else {
                    return Err(EngineError::Protocol("a message without an id".into()));
                };
                if mine {
                    // What this device sent, relayed back: its text is in the outbox.
                    content = Some((message_id, Content::Own(Sha256::digest(bytes).into())));
                } else {
                    match self.device.process(group, bytes) {
                        Ok(Incoming::Message { from, envelope }) => {
                            // The server says who sent it; MLS proves it. They must agree. Both name
                            // people as the conversation does (`Identity::person`).
                            let sender = from.person();
                            let agrees = event.sender_id.as_deref() == Some(sender.as_str())
                                && event.sender_device.as_deref() == Some(from.device.as_str());
                            let fits = matches!((kind, &envelope), ("message", Envelope::Text { .. } | Envelope::Unsupported { .. }))
                                || matches!((kind, &envelope), ("edit", Envelope::Edit { target, .. }) if *target == message_id);
                            let body = (agrees && fits).then(|| body_of(&envelope));
                            content = Some((message_id, Content::Read(sender, body)));
                        }
                        // Made in an epoch this device is not in: it is behind.
                        Err(CryptoError::WrongEpoch { .. } | CryptoError::NotAMember | CryptoError::UnknownGroup(_)) => {
                            self.save().await?;
                            return Ok(Step::Rejoin);
                        }
                        // It does not decrypt, or what it holds is not valid.
                        _ => {
                            let author = event.sender_id.clone().unwrap_or_default();
                            content = Some((message_id, Content::Read(author, None)));
                        }
                    }
                }
            }
            // A kind a newer server knows: nothing this device can do with it.
            _ => {}
        }

        // A commit changed someone's devices whose safety number this account had
        // compared: the number is not the one compared any more. Said once, when it stops
        // matching.
        if event.kind == "commit" {
            let matched_after = self.verified_matching(group).await?;
            for user in matched_before.into_iter().filter(|user| !matched_after.contains(user)) {
                notices.push(notice(NoticeKind::VerificationChanged { user }));
            }
        }

        // One write: the MLS state, the message (taken out of the outbox if it is this
        // device's), the notices and "read up to here".
        let mut ops = Vec::new();
        let stored = match content {
            None => None,
            Some((message_id, Content::Own(hash))) => {
                let sent = self.store.outbox(&hash).await?;
                ops.push(Op::DeleteOutbox { hash: hash.to_vec() });
                let me = self.own_identity(group).person();
                self.place(conversation_id, event, &message_id, &me, sent).await?
            }
            Some((message_id, Content::Read(author, body))) => self.place(conversation_id, event, &message_id, &author, body).await?,
        };
        ops.extend(stored.clone().map(Op::PutMessage));
        ops.extend(notices.iter().cloned().map(Op::AddNotice));
        ops.push(read_to);
        self.save_with(ops).await?;
        updates.extend(stored.into_iter().map(Update::Message));
        updates.extend(notices.into_iter().map(Update::Notice));
        Ok(Step::Done)
    }

    // -- safety numbers ------------------------------------------------------------------

    /// The group of a conversation this device is in.
    async fn current_group(&mut self, conversation_id: &str) -> Result<String> {
        let cursor = self.store.cursor(conversation_id).await?.ok_or(EngineError::NotEncrypted)?;
        Ok(group_of(conversation_id, cursor.generation))
    }

    /// A person's fingerprint: their account key, when they have one (their devices in the
    /// group are signed by it), or their devices in `group` as MLS has them (not as the
    /// server lists them). None when they have no device there.
    async fn fingerprint_in(&mut self, group: &str, user: &str) -> Result<Option<Fingerprint>> {
        let keys: Vec<Vec<u8>> =
            self.device.members(group)?.into_iter().filter(|m| m.identity.person() == user).map(|m| m.signature_key).collect();
        if keys.is_empty() {
            return Ok(None);
        }
        Ok(Some(match self.store.account_key(user).await? {
            Some(account) => account::fingerprint(user, &account),
            None => safety::fingerprint(user, &keys),
        }))
    }

    /// This device as `group` names it ([`Identity::person`] gives its person): its own
    /// leaf, `user@domain/device` in a conversation hosted by another instance; this
    /// device's identity in a group it is not in.
    fn own_identity(&self, group: &str) -> Identity {
        self.device.own_identity(group).unwrap_or_else(|_| self.device.identity().clone())
    }

    /// This device as a conversation names it before it is in its group: from `you`, how the
    /// server says the conversation names this person (docs/federation.md 9.3).
    fn identity_as(&self, you: Option<&str>) -> Identity {
        let mine = self.device.identity();
        match you.and_then(|you| you.split_once('@')) {
            Some((user, domain)) if user == mine.user => {
                Identity::remote(user, domain, &mine.device).unwrap_or_else(|_| mine.clone())
            }
            _ => mine.clone(),
        }
    }

    /// This device, as a member of a group.
    fn me(&self) -> Member {
        Member { identity: self.device.identity().clone(), signature_key: self.device.signature_key() }
    }

    /// Keeps the account keys the server lists for the people of a conversation. When one
    /// changed, the safety number of whom this account verified changed too: told once.
    ///
    /// A key this device knew that is replaced, or no longer listed, is told to everyone
    /// else as well: from then on that person's devices are vouched for by another key or
    /// by none, on the server's word alone. It is what a server does before adding a
    /// device of its own in someone's name, and what turning the backup off (or making a
    /// new one) looks like too, so the line asks the person to check with them.
    async fn learn_account_keys(&mut self, conversation_id: &str, group: &str, roster: &Roster, seq: u64, updates: &mut Vec<Update>) -> Result<()> {
        let mut users: Vec<String> = roster.devices.iter().map(|d| d.identity.person()).collect();
        users.sort();
        users.dedup();
        let me = self.own_identity(group).person();
        let mut ops = Vec::new();
        let mut replaced = Vec::new();
        for user in users {
            let listed = roster.account_keys.get(&user).cloned();
            let known = self.store.account_key(&user).await?;
            if known != listed {
                if known.is_some() && user != me {
                    replaced.push(user.clone());
                }
                ops.push(Op::SetAccountKey { user, key: listed });
            }
        }
        if ops.is_empty() {
            return Ok(());
        }
        let before = self.verified_matching(group).await?;
        self.save_with(ops).await?;
        let after = self.verified_matching(group).await?;
        let notice = |kind| Notice { conversation_id: conversation_id.to_string(), seq, kind };
        let unverified: Vec<String> = before.into_iter().filter(|user| !after.contains(user)).collect();
        let notices: Vec<Notice> = replaced
            .into_iter()
            .filter(|user| !unverified.contains(user))
            .map(|user| notice(NoticeKind::AccountKeyChanged { user }))
            .chain(unverified.iter().cloned().map(|user| notice(NoticeKind::VerificationChanged { user })))
            .collect();
        if !notices.is_empty() {
            let mut ops: Vec<Op> = notices.iter().cloned().map(Op::AddNotice).collect();
            ops.extend(self.notices_elsewhere(conversation_id, &notices).await?.into_iter().map(Op::AddNotice));
            self.save_with(ops).await?;
            updates.extend(notices.into_iter().map(Update::Notice));
        }
        Ok(())
    }

    /// The same lines for every other conversation this device is in whose group has the
    /// person: the key is remembered once per person, so a later review of those finds
    /// nothing changed, and the server could otherwise spend the line where no one looks.
    /// Kept for when they are opened (the updates are of the conversation reviewed).
    async fn notices_elsewhere(&mut self, conversation_id: &str, notices: &[Notice]) -> Result<Vec<Notice>> {
        let mut elsewhere = Vec::new();
        for group in self.device.groups() {
            let Some((other, _)) = group.rsplit_once(':') else { continue };
            if other == conversation_id {
                continue;
            }
            let Some(cursor) = self.store.cursor(other).await? else { continue };
            let Ok(members) = self.device.members(&group) else { continue };
            if group_of(other, cursor.generation) != group {
                continue;
            }
            for told in notices {
                let (NoticeKind::AccountKeyChanged { user } | NoticeKind::VerificationChanged { user }) = &told.kind else { continue };
                if members.iter().any(|m| m.identity.person() == *user) {
                    elsewhere.push(Notice { conversation_id: other.to_string(), seq: cursor.seq, kind: told.kind.clone() });
                }
            }
        }
        Ok(elsewhere)
    }

    /// The people of `group` this account verified whose devices still match.
    async fn verified_matching(&mut self, group: &str) -> Result<Vec<String>> {
        let Ok(members) = self.device.members(group) else { return Ok(Vec::new()) };
        let me = self.own_identity(group).person();
        let mut users: Vec<String> = members.into_iter().map(|m| m.identity.person()).filter(|u| *u != me).collect();
        users.sort();
        users.dedup();
        let mut matching = Vec::new();
        for user in users {
            if let Some(kept) = self.store.verified(&user).await? {
                if self.fingerprint_in(group, &user).await?.is_some_and(|now| now.0.as_slice() == kept.as_slice()) {
                    matching.push(user);
                }
            }
        }
        Ok(matching)
    }

    /// The safety number of this account and `user` in a conversation: from both people's
    /// devices in its group (docs/e2ee.md §6).
    pub async fn safety_number(&mut self, conversation_id: &str, user: &str) -> Result<SafetyNumber> {
        let group = self.current_group(conversation_id).await?;
        let me = self.own_identity(&group).person();
        let mine = self.fingerprint_in(&group, &me).await?.ok_or_else(|| EngineError::NotInGroup(me.clone()))?;
        let theirs = self.fingerprint_in(&group, user).await?.ok_or_else(|| EngineError::NotInGroup(user.to_string()))?;
        Ok(safety::safety_number((&me, &mine), (user, &theirs)))
    }

    /// The person compared the safety number with `user` and it matched: kept, so that a
    /// change of their devices later is told.
    pub async fn verify(&mut self, conversation_id: &str, user: &str) -> Result<()> {
        let group = self.current_group(conversation_id).await?;
        let fingerprint = self.fingerprint_in(&group, user).await?.ok_or_else(|| EngineError::NotInGroup(user.to_string()))?;
        self.save_with(vec![Op::SetVerified { user: user.to_string(), fingerprint: fingerprint.0.to_vec() }]).await
    }

    /// The key of a call in this conversation (docs/e2ee.md §16), from its group's current
    /// epoch. Catch up first (`sync`) so it is the epoch the others are in.
    pub async fn call_key(&mut self, conversation_id: &str) -> Result<CallKey> {
        let group = self.current_group(conversation_id).await?;
        if !self.device.is_member(&group)? {
            return Err(EngineError::NotEncrypted);
        }
        let key = self.device.export_secret(&group, CALL_LABEL, conversation_id.as_bytes(), 32)?;
        Ok(CallKey { epoch: self.device.epoch(&group)?, key })
    }

    /// The key of a call in this conversation when it is encrypted, after catching up so it
    /// is the epoch the others are in; None when the conversation is not encrypted. A device
    /// that cannot have the key (not signed yet, not in the group) gets the error: it must
    /// not join such a call unencrypted.
    pub async fn call_key_if_encrypted(&mut self, server: &impl Server, conversation_id: &str) -> Result<Option<CallKey>> {
        if server.state(conversation_id).await?.is_none() {
            return Ok(None);
        }
        self.sync(server, conversation_id).await?;
        self.call_key(conversation_id).await.map(Some)
    }

    /// Whether `user`'s safety number comes from their account key (docs/e2ee.md §15): it
    /// then covers all their devices, and a new one does not change it.
    pub async fn has_account_key(&mut self, user: &str) -> Result<bool> {
        Ok(self.store.account_key(user).await?.is_some())
    }

    /// Forgets that the safety number with `user` was compared.
    pub async fn unverify(&mut self, user: &str) -> Result<()> {
        self.save_with(vec![Op::ClearVerified { user: user.to_string() }]).await
    }

    /// Whether this account compared safety numbers with `user`, and whether their devices
    /// in this conversation are still the ones it compared.
    pub async fn trust(&mut self, conversation_id: &str, user: &str) -> Result<Trust> {
        let Some(kept) = self.store.verified(user).await? else { return Ok(Trust::Unverified) };
        let group = self.current_group(conversation_id).await?;
        let now = self.fingerprint_in(&group, user).await?;
        Ok(if now.is_some_and(|now| now.0.as_slice() == kept.as_slice()) { Trust::Verified } else { Trust::Changed })
    }

    /// What a message or an edit turns into in the store. `body` is None when it could
    /// not be read. An edit counts only if it is by the author of the message it edits.
    async fn place(
        &mut self,
        conversation_id: &str,
        event: &Event,
        message_id: &str,
        author: &str,
        body: Option<Body>,
    ) -> Result<Option<StoredMessage>> {
        if event.kind == "message" {
            return Ok(Some(StoredMessage {
                message_id: message_id.to_string(),
                conversation_id: conversation_id.to_string(),
                seq: event.seq,
                author: author.to_string(),
                body: body.unwrap_or(Body::Unreadable),
            }));
        }
        let (Some(mut message), Some(Body::Text { text, .. })) = (self.store.message(message_id).await?, body) else {
            return Ok(None);
        };
        match &mut message.body {
            Body::Text { text: current, edited, .. } if message.author == author => {
                *current = text;
                *edited = true;
                Ok(Some(message))
            }
            _ => Ok(None),
        }
    }

    // -- what the group needs of this device --------------------------------------------

    /// After reading: commits a request to leave that waits, and removes devices the
    /// server does not vouch for. True if it sent a commit (or lost a race trying): the
    /// caller reads the sequence again.
    async fn tend(&mut self, server: &impl Server, conversation_id: &str, state: &GroupState, updates: &mut Vec<Update>) -> Result<bool> {
        let group = &state.group;
        // Everything the server has was read, and a commit of this device is still
        // pending: the server never got it.
        if self.device.has_pending_commit(group)? {
            self.device.discard_commit(group)?;
            self.save().await?;
        }

        if self.device.has_proposals(group)? {
            let commit = self.device.commit_proposals(group)?;
            self.send_commit(server, conversation_id, state.generation, commit).await?;
            return Ok(true);
        }

        let roster = server.devices(conversation_id).await?;
        let seq = self.store.cursor(conversation_id).await?.map(|c| c.seq).unwrap_or(0);
        self.learn_account_keys(conversation_id, group, &roster, seq, updates).await?;
        let members = server.members(conversation_id).await?;
        let members: Vec<&str> = members.iter().map(String::as_str).collect();
        let review = self.device.review(group, &Directory::new(roster.devices.clone()), &members)?;
        // A device in the group of someone with an account key, without a signature that
        // holds: nothing honest joins like that (docs/e2ee.md §15).
        let mut unexpected: Vec<(Member, &str)> = review
            .unexpected
            .iter()
            .map(|(member, problem)| {
                let problem = match problem {
                    Problem::NotListed => "not_listed",
                    Problem::NotInConversation => "not_in_conversation",
                    Problem::KeyMismatch => "key_mismatch",
                };
                (member.clone(), problem)
            })
            .collect();
        for member in self.device.members(group)? {
            if !roster.signed(&member) && !unexpected.iter().any(|(m, _)| m.identity == member.identity) {
                unexpected.push((member, "unsigned"));
            }
        }
        let me = self.own_identity(group);
        if unexpected.iter().any(|(m, _)| m.identity == me) {
            // The server does not list this very device, or it is not signed: it is not
            // for it to fix.
            return Ok(false);
        }
        if unexpected.is_empty() {
            return Ok(false);
        }

        // A device whose session ended is simply not listed: it leaves quietly. The other
        // cases do not happen honestly, and are worth a line in the conversation.
        let suspicious: Vec<Notice> = unexpected
            .iter()
            .filter(|(_, problem)| *problem != "not_listed")
            .map(|(member, problem)| Notice {
                conversation_id: conversation_id.to_string(),
                seq,
                kind: NoticeKind::Suspicious { user: member.identity.person(), device: member.identity.device.clone(), problem: problem.to_string() },
            })
            .collect();
        let out: Vec<Identity> = unexpected.iter().map(|(member, _)| member.identity.clone()).collect();
        let commit = self.device.remove(group, &out)?;
        self.save_with(suspicious.iter().cloned().map(Op::AddNotice).collect()).await?;
        updates.extend(suspicious.into_iter().map(Update::Notice));
        self.send_commit(server, conversation_id, state.generation, commit).await?;
        Ok(true)
    }

    /// Sends a commit this device made. It stays pending: it is applied when the server
    /// relays it back, or dropped if another one took the epoch.
    async fn send_commit(&mut self, server: &impl Server, conversation_id: &str, generation: u32, commit: Commit) -> Result<()> {
        self.save().await?;
        let item = Append {
            kind: "commit",
            generation,
            epoch: commit.epoch,
            data: commit.commit,
            reply_to: None,
            message_id: None,
            group_info: Some(commit.group_info),
            attachments: Vec::new(),
        };
        match server.append(conversation_id, &item).await {
            Ok(_) => Ok(()),
            Err(Refusal::WrongEpoch) => {
                let group = group_of(conversation_id, generation);
                if self.device.groups().contains(&group) {
                    self.device.discard_commit(&group)?;
                    self.save().await?;
                }
                Ok(())
            }
            Err(e) => Err(e.into()),
        }
    }

    // -- sending ------------------------------------------------------------------------

    /// The group may hold a device nobody vouched for: it changed since its last review,
    /// or no review of it ended since this engine opened.
    fn unreviewed(&self, conversation_id: &str) -> bool {
        self.restless.contains(conversation_id) || !self.tended.contains_key(conversation_id)
    }

    /// Sends a message, or (an `Envelope::Edit`) the new text of one of this account's
    /// messages. The updates include the message itself once the server took it.
    pub async fn send(&mut self, server: &impl Server, conversation_id: &str, envelope: &Envelope, reply_to: Option<&str>) -> Result<Sent> {
        let sent = self.send_now(server, conversation_id, envelope, reply_to).await?;
        self.back_up_some(server).await;
        Ok(sent)
    }

    async fn send_now(&mut self, server: &impl Server, conversation_id: &str, envelope: &Envelope, reply_to: Option<&str>) -> Result<Sent> {
        let mut updates = Vec::new();
        for _ in 0..ROUNDS {
            let Some(cursor) = self.store.cursor(conversation_id).await? else {
                updates.extend(self.catch_up(server, conversation_id).await?);
                if self.store.cursor(conversation_id).await?.is_none() {
                    return Err(EngineError::NotEncrypted);
                }
                continue;
            };
            // The group changed (a commit was read, this device joined) and has not been
            // looked at since: whoever is in it now may be a device nobody vouches for,
            // which the review removes. Nothing is encrypted for them before it. The mark
            // lives in memory, so a conversation not reviewed since the engine opened
            // counts too: a restart must not forget a review that failed.
            if self.unreviewed(conversation_id) {
                updates.extend(self.catch_up(server, conversation_id).await?);
                if self.unreviewed(conversation_id) {
                    return Err(EngineError::Busy);
                }
                continue;
            }
            let group = group_of(conversation_id, cursor.generation);
            let ciphertext = match self.device.encrypt(&group, envelope) {
                Ok(ciphertext) => ciphertext,
                // A request to leave has to be committed first; or this device has to
                // (re)join. Catching up does both.
                Err(CryptoError::ProposalsPending | CryptoError::NotAMember | CryptoError::UnknownGroup(_)) => {
                    self.forget_if_out(conversation_id, &group).await?;
                    updates.extend(self.catch_up(server, conversation_id).await?);
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            let epoch = self.device.epoch(&group)?;
            let hash: [u8; 32] = Sha256::digest(&ciphertext).into();
            let waiting = Op::PutOutbox { hash: hash.to_vec(), conversation_id: conversation_id.to_string(), body: body_of(envelope) };
            let take_back = Batch::of(vec![Op::DeleteOutbox { hash: hash.to_vec() }]);
            // Saved before it leaves: the MLS state it advanced, and the text, which
            // this device could not decrypt back.
            self.save_with(vec![waiting]).await?;

            let (kind, message_id) = match envelope {
                Envelope::Edit { target, .. } => ("edit", Some(target.clone())),
                _ => ("message", None),
            };
            let item = Append {
                kind,
                generation: cursor.generation,
                epoch,
                data: ciphertext,
                reply_to: reply_to.filter(|_| kind == "message").map(str::to_string),
                message_id,
                group_info: None,
                attachments: match envelope {
                    Envelope::Text { attachments, .. } => attachments.iter().map(|a| a.url.clone()).collect(),
                    _ => Vec::new(),
                },
            };
            match server.append(conversation_id, &item).await {
                Ok(event) => {
                    // It is in the sequence. Reading up to it settles it from the outbox.
                    updates.extend(self.take(server, conversation_id, &event).await?);
                    return Ok(Sent { updates, event });
                }
                Err(Refusal::WrongEpoch) => {
                    // The group moved on before the server got it: nobody could read
                    // this ciphertext. Catch up and encrypt again.
                    self.store.write(take_back).await?;
                    updates.extend(self.catch_up(server, conversation_id).await?);
                }
                Err(e) => {
                    self.store.write(take_back).await?;
                    return Err(e.into());
                }
            }
        }
        Err(EngineError::Busy)
    }

    /// A group this device is no longer in is dropped, so the next catch-up joins again.
    async fn forget_if_out(&mut self, conversation_id: &str, group: &str) -> Result<()> {
        let out = !self.device.groups().iter().any(|g| g == group) || !self.device.is_member(group)?;
        if out {
            self.forget_groups_of(conversation_id).await?;
        }
        Ok(())
    }

    // -- the backup (docs/e2ee.md §15) ---------------------------------------------------

    /// Where the account's backup stands for this device. A device whose root key no
    /// longer opens the backup (it was turned off and on again elsewhere) forgets it.
    pub async fn backup_status(&mut self, server: &impl Server) -> Result<BackupStatus> {
        let Some(info) = server.backup().await? else {
            if self.backup.is_some() {
                self.forget_backup().await?;
            }
            return Ok(BackupStatus { state: BackupState::Off, records: 0, bytes: 0, max_bytes: 0, pending: 0 });
        };
        if let Some(root) = self.backup.clone() {
            // The first record ever written (the check, unless it was removed) opens with
            // the root key the backup was started with.
            let page = server.backup_records(0, 1).await?;
            match page.records.first() {
                Some(first) if backup::open_record(&root, &first.id, &first.data).is_err() => self.forget_backup().await?,
                Some(_) => {}
                None => self.write_check(server, &root).await?,
            }
        }
        if let Some(root) = self.backup.clone() {
            if !self.account_checked {
                self.check_account(server, &info, &root).await;
            }
        }
        let state = if self.backup.is_some() { BackupState::On } else { BackupState::Locked };
        Ok(BackupStatus { state, records: info.records, bytes: info.bytes, max_bytes: info.max_bytes, pending: self.pending.len() })
    }

    /// Turns the backup on for the account: a new root key, wrapped under a new recovery
    /// key, which the caller shows once. What this device keeps goes up a little at a time
    /// ([`Engine::back_up`]).
    pub async fn enable_backup(&mut self, server: &impl Server) -> Result<RecoveryKey> {
        if server.backup().await?.is_some() {
            return Err(EngineError::BackupExists);
        }
        let root = RootKey::generate();
        let recovery = RecoveryKey::generate();
        let me = self.device.identity().user.clone();
        let account = AccountKey::from_root(&root);
        server.put_backup(backup::VERSION, &backup::wrap_root(&root, &recovery, &me), Some(&account.public())).await?;
        self.write_check(server, &root).await?;
        self.store.write(Batch::of(vec![Op::SetBackupRoot(root.clone())])).await?;
        self.backup = Some(root);
        self.backup_failed = None;
        // This device, and the person's other devices in its groups (it already trusted
        // them): signed, so turning the backup on keeps them in their conversations.
        self.sign_own_devices(server, &account).await?;
        self.account_checked = true;
        let everything = self.everything_kept().await?;
        self.queue(everything).await?;
        Ok(recovery)
    }

    /// A new recovery key for the backup this device has open: the old one stops working.
    pub async fn new_recovery_key(&mut self, server: &impl Server) -> Result<RecoveryKey> {
        let Some(root) = self.backup.clone() else { return Err(EngineError::NoBackup) };
        if server.backup().await?.is_none() {
            self.forget_backup().await?;
            return Err(EngineError::NoBackup);
        }
        let recovery = RecoveryKey::generate();
        let me = self.device.identity().user.clone();
        // The same root key: the same account key, which stays as it is.
        server.put_backup(backup::VERSION, &backup::wrap_root(&root, &recovery, &me), None).await?;
        Ok(recovery)
    }

    /// Opens the account's backup with the recovery key the person typed: keeps the root
    /// key, and writes what the backup holds that this device lacks (messages it never
    /// read, or could not; whom the person verified). What this device has that the backup
    /// lacks goes up. The messages it restored, for the app to show.
    pub async fn open_backup(&mut self, server: &impl Server, recovery_key: &str) -> Result<Vec<StoredMessage>> {
        let info = server.backup().await?.ok_or(EngineError::NoBackup)?;
        let recovery = RecoveryKey::parse(recovery_key).map_err(|_| EngineError::WrongRecoveryKey)?;
        let me = self.device.identity().user.clone();
        let root = backup::unwrap_root(&info.wrapped_root, &recovery, &me).map_err(|_| EngineError::WrongRecoveryKey)?;

        let mut restored = Vec::new();
        // Records the backup has as this device would write them: nothing to upload.
        let mut there = HashSet::new();
        let mut after = 0;
        loop {
            let page = server.backup_records(after, BACKUP_PAGE).await?;
            let mut ops = Vec::new();
            for record in &page.records {
                after = after.max(record.seq);
                // One that does not open (made by a newer app, or damaged) is left alone.
                let Ok(content) = backup::open_record(&root, &record.id, &record.data) else { continue };
                let Ok(saved) = serde_json::from_slice::<Saved>(&content) else { continue };
                match saved {
                    Saved::Message { message } if record.id == message_record(&message.message_id) => {
                        let kept = self.store.message(&message.message_id).await?;
                        if kept.as_ref().is_none_or(|kept| kept.body == Body::Unreadable) {
                            there.insert(record.id.clone());
                            restored.push(message.clone());
                            ops.push(Op::PutMessage(message));
                        } else if kept.as_ref() == Some(&message) {
                            there.insert(record.id.clone());
                        }
                    }
                    Saved::Verified { user, fingerprint } if record.id == verified_record(&user) => match self.store.verified(&user).await? {
                        None => {
                            there.insert(record.id.clone());
                            ops.push(Op::SetVerified { user, fingerprint });
                        }
                        Some(kept) if kept == fingerprint => {
                            there.insert(record.id.clone());
                        }
                        Some(_) => {}
                    },
                    _ => {}
                }
            }
            // Written as they are: they are in the backup already.
            if !ops.is_empty() {
                self.store.write(Batch::of(ops)).await?;
            }
            if !page.has_more {
                break;
            }
        }

        self.store.write(Batch::of(vec![Op::SetBackupRoot(root.clone())])).await?;
        self.backup = Some(root.clone());
        self.backup_failed = None;
        // Signed now: it can join the account's conversations.
        self.check_account(server, &info, &root).await;
        let missing = self.everything_kept().await?.into_iter().filter(|id| !there.contains(id)).collect();
        self.queue(missing).await?;
        Ok(restored)
    }

    /// Makes sure the backup's account key is on the server (a backup from before the
    /// account key gets it) and that this device is signed by it. Best effort: it is tried
    /// again on the next status.
    async fn check_account(&mut self, server: &impl Server, info: &BackupInfo, root: &RootKey) {
        let account = AccountKey::from_root(root);
        let public = account.public();
        match info.account_key.as_deref() {
            Some(key) if key == public => {}
            // The backup's account key is not this root key's: nothing to sign with.
            Some(_) => return,
            None => {
                if server.put_backup(info.version, &info.wrapped_root, Some(&public)).await.is_err() {
                    return;
                }
            }
        }
        let identity = self.device.identity().clone();
        let signature = account.sign_device(&identity.user, &identity.device, &self.device.signature_key());
        if server.sign_devices(&[(identity.device.clone(), signature.to_vec())]).await.is_ok() {
            self.account_checked = true;
        }
    }

    /// Signs this device, then each other device of the person in this device's groups, one
    /// at a time: one the server no longer lists is refused without the others.
    async fn sign_own_devices(&mut self, server: &impl Server, account: &AccountKey) -> Result<()> {
        let me = self.device.identity().clone();
        let signature = account.sign_device(&me.user, &me.device, &self.device.signature_key());
        server.sign_devices(&[(me.device.clone(), signature.to_vec())]).await?;
        let mut done: HashSet<String> = HashSet::from([me.device.clone()]);
        for group in self.device.groups() {
            let Ok(members) = self.device.members(&group) else { continue };
            for member in members.into_iter().filter(|m| m.identity.person() == me.person()) {
                if done.insert(member.identity.device.clone()) {
                    let signature = account.sign_device(&me.user, &member.identity.device, &member.signature_key);
                    let _ = server.sign_devices(&[(member.identity.device.clone(), signature.to_vec())]).await;
                }
            }
        }
        Ok(())
    }

    /// Turns the backup off for the account: the server deletes it.
    pub async fn disable_backup(&mut self, server: &impl Server) -> Result<()> {
        server.delete_backup().await?;
        self.forget_backup().await
    }

    /// Uploads what is queued for the backup, up to a few batches. How many records are
    /// still queued. Apps call it now and then; reading and sending call it too.
    pub async fn back_up(&mut self, server: &impl Server) -> Result<usize> {
        let Some(root) = self.backup.clone() else { return Ok(0) };
        for _ in 0..BACKUP_BATCHES_AT_ONCE {
            if self.pending.is_empty() {
                break;
            }
            let ids: Vec<String> = self.pending.iter().take(BACKUP_BATCH).cloned().collect();
            let mut records = Vec::new();
            for id in &ids {
                if let Some(content) = self.record_content(id).await? {
                    records.push((id.clone(), content.map(|content| backup::seal_record(&root, id, &content))));
                }
            }
            if !records.is_empty() {
                match server.write_backup(&records).await {
                    Ok(()) => {}
                    Err(Refusal::NoBackup) => {
                        self.forget_backup().await?;
                        return Ok(0);
                    }
                    Err(e) => {
                        self.backup_failed = Some(Instant::now());
                        return Err(e.into());
                    }
                }
            }
            self.store.write(Batch::of(vec![Op::DequeueBackup(ids.clone())])).await?;
            for id in &ids {
                self.pending.remove(id);
            }
        }
        self.backup_failed = None;
        Ok(self.pending.len())
    }

    /// After reading or sending: uploads what that queued. A failure waits for the next
    /// time (the records stay queued) and does not fail what the app asked.
    async fn back_up_some(&mut self, server: &impl Server) {
        let resting = self.backup_failed.is_some_and(|at| at.elapsed() < BACKUP_REST);
        if self.backup.is_some() && !self.pending.is_empty() && !resting {
            let _ = self.back_up(server).await;
        }
    }

    /// What goes up for a record: Some(None) removes it, None writes nothing.
    async fn record_content(&mut self, id: &str) -> Result<Option<Option<Vec<u8>>>> {
        let saved = if let Some(message_id) = id.strip_prefix("m:") {
            match self.store.message(message_id).await? {
                // One this device could not read says nothing another device could not:
                // it never replaces what that device wrote.
                Some(message) if message.body == Body::Unreadable => return Ok(None),
                Some(message) => Saved::Message { message },
                None => return Ok(Some(None)),
            }
        } else if let Some(user) = id.strip_prefix("v:") {
            match self.store.verified(user).await? {
                Some(fingerprint) => Saved::Verified { user: user.to_string(), fingerprint },
                None => return Ok(Some(None)),
            }
        } else {
            return Ok(None);
        };
        Ok(Some(Some(serde_json::to_vec(&saved).map_err(|e| EngineError::Protocol(e.to_string()))?)))
    }

    /// The record that tells a device whether its root key is the backup's.
    async fn write_check(&mut self, server: &impl Server, root: &RootKey) -> Result<()> {
        let check = serde_json::to_vec(&Saved::Check).map_err(|e| EngineError::Protocol(e.to_string()))?;
        server.write_backup(&[(CHECK_RECORD.to_string(), Some(backup::seal_record(root, CHECK_RECORD, &check)))]).await?;
        Ok(())
    }

    /// The records of everything this device keeps that belongs in the backup.
    async fn everything_kept(&mut self) -> Result<Vec<String>> {
        let mut ids: Vec<String> = self.store.message_ids().await?.iter().map(|id| message_record(id)).collect();
        ids.extend(self.store.verified_users().await?.iter().map(|user| verified_record(user)));
        Ok(ids.into_iter().filter(|id| valid_record_id(id)).collect())
    }

    async fn queue(&mut self, ids: Vec<String>) -> Result<()> {
        if !ids.is_empty() {
            self.store.write(Batch::of(vec![Op::QueueBackup(ids.clone())])).await?;
            self.pending.extend(ids);
        }
        Ok(())
    }

    async fn forget_backup(&mut self) -> Result<()> {
        self.store.write(Batch::of(vec![Op::ClearBackup])).await?;
        self.backup = None;
        self.pending.clear();
        self.backup_failed = None;
        Ok(())
    }
}

/// The backup's records that these writes change.
fn backed_up(ops: &[Op]) -> Vec<String> {
    ops.iter()
        .filter_map(|op| match op {
            Op::PutMessage(message) if message.body != Body::Unreadable => Some(message_record(&message.message_id)),
            Op::DeleteMessage { message_id } => Some(message_record(message_id)),
            Op::SetVerified { user, .. } | Op::ClearVerified { user } => Some(verified_record(user)),
            _ => None,
        })
        .filter(|id| valid_record_id(id))
        .collect()
}
