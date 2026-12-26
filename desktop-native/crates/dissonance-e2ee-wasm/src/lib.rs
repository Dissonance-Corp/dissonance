//! `dissonance-e2ee` for the web client. The web runs the very crate the native app
//! links, compiled to WebAssembly, so the two cannot disagree (docs/e2ee.md §2).
//!
//! This file only translates: JavaScript values in, the crate's calls, JavaScript values
//! out. Bytes are `Uint8Array`; the shapes are in the TypeScript section below. A failure
//! throws an `Error` whose `code` says which kind (`WrongEpoch`, `NotAMember`, …).
//!
//! The web app uses [`Engine`]: the engine the native app runs, given how the page makes
//! a request (`Transport`) and where it keeps things (`Store`). It runs in a Web Worker,
//! and the store is IndexedDB, encrypted with a WebCrypto key that cannot be exported
//! (docs/e2ee.md §8). [`Device`] is the layer under it, exposed for the interop check.

#![cfg(target_arch = "wasm32")]

use std::rc::Rc;

use dissonance_e2ee as core;
use dissonance_e2ee::engine::{
    self, BackupState, Batch, Body, Cursor, EngineError, Notice, NoticeKind, Op, Refusal, StoreError, StoredMessage, Trust, Update,
};
use dissonance_e2ee::rest::{self, Failure, Method, Rest};
use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use tokio::sync::Mutex;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &'static str = r#"
/** A device of a person. `domain`: the person's home instance, when it is not the
 * conversation's hub (docs/federation.md 9.3); absent for everyone of the hub's instance. */
export interface Identity { user: string; device: string; domain?: string }
/** A device and the public key it signs with. */
export interface Member extends Identity { signatureKey: Uint8Array }
/** A commit to send to the server, with the group information of the epoch it starts:
 *  pending until confirmCommit (when the server relays it back) or discardCommit. */
export interface Commit { commit: Uint8Array; welcome?: Uint8Array; epoch: number; groupInfo: Uint8Array }
export interface ExternalJoin { group: string; commit: Uint8Array; epoch: number; groupInfo: Uint8Array }
/** Entries to write and keys to delete, before sending what the operation produced. */
export interface Changes { put: Array<[Uint8Array, Uint8Array]>; delete: Uint8Array[] }
export interface Attachment {
  url: string; key: Uint8Array; sha256: Uint8Array; name: string; contentType: string
  size: number; width?: number; height?: number
}
/** A file ready to upload (`bytes`), and what its message carries for it to be opened. */
export interface SealedAttachment { bytes: Uint8Array; key: Uint8Array; sha256: Uint8Array }
export type Envelope =
  | { type: 'text'; text: string; attachments?: Attachment[] }
  | { type: 'edit'; target: string; text: string }
  | { type: 'unsupported'; version: number; kind: string }
export type Incoming =
  | { kind: 'message'; from: Identity; envelope: Envelope }
  | { kind: 'commit'; from: Identity; epoch: number; added: Identity[]; removed: Identity[]; removedSelf: boolean }
  | { kind: 'proposal'; from: Identity }
  | { kind: 'own' }
export type Problem = 'notInConversation' | 'notListed' | 'keyMismatch'
export interface Review { unexpected: Array<Member & { problem: Problem }>; missing: Identity[] }
export interface Inspected {
  kind: 'message' | 'proposal' | 'commit' | 'welcome' | 'groupInfo' | 'keyPackage'
  group?: string; epoch?: number
}

/** How the page makes a request of the server's API, as the signed-in session:
 *  `path` starts with /api/, `body` is JSON text. Resolves with the answer's status and
 *  its body as text, whatever the status; rejects when the server was not reached. */
export type Transport = (method: 'GET' | 'POST' | 'PUT' | 'DELETE', path: string, body?: string) =>
  Promise<{ status: number; body?: string }>

/** How far the device read a conversation's sequence, and of which group. */
export interface Cursor { generation: number; seq: number }
/** One thing to write. A `value` is opaque: keep it (encrypted) and hand it back as is. */
export type StoreOp =
  | { op: 'setCursor'; conversationId: string; generation: number; seq: number }
  | { op: 'clearCursor'; conversationId: string }
  | { op: 'putMessage'; messageId: string; conversationId: string; seq: number; value: Uint8Array }
  | { op: 'deleteMessage'; messageId: string }
  | { op: 'putOutbox'; hash: Uint8Array; conversationId: string; value: Uint8Array }
  | { op: 'deleteOutbox'; hash: Uint8Array }
  | { op: 'addNotice'; conversationId: string; seq: number; value: Uint8Array }
  /** This account compared its safety number with `user`, whose fingerprint was `value`. */
  | { op: 'setVerified'; user: string; value: Uint8Array }
  | { op: 'clearVerified'; user: string }
  /** This device has the account's backup open: `value` is its root key (keep it encrypted,
   *  like the device's state). Kept on `resetDevice`. */
  | { op: 'setBackupRoot'; value: Uint8Array }
  /** Forgets the backup's root key and every queued record. */
  | { op: 'clearBackup' }
  /** `user`'s account key as the server last listed it (docs/e2ee.md §15); none: they have none. */
  | { op: 'setAccountKey'; user: string; value?: Uint8Array }
  /** Records to upload to the backup, and records uploaded (a set of ids). */
  | { op: 'queueBackup'; ids: string[] }
  | { op: 'dequeueBackup'; ids: string[] }
  | { op: 'resetDevice' }
  | { op: 'wipe' }
/** Everything one operation changes. `put` and `delete` are entries of the device's
 *  state: the values hold private keys. */
export interface Batch { put: Array<[Uint8Array, Uint8Array]>; delete: Uint8Array[]; ops: StoreOp[] }
/** Where the page keeps the device's state and the messages it decrypted. */
export interface Store {
  /** Every entry of the device's state written and not deleted, as [key, value]. */
  stateEntries(): Promise<Array<[Uint8Array, Uint8Array]>>
  cursor(conversationId: string): Promise<Cursor | undefined>
  /** The value of the message with this id. */
  message(messageId: string): Promise<Uint8Array | undefined>
  /** The values of a conversation's messages, by seq. */
  messages(conversationId: string): Promise<Uint8Array[]>
  /** The values of a conversation's notices, in the order they were added. */
  notices(conversationId: string): Promise<Uint8Array[]>
  /** The value kept under this hash of something being sent. */
  outbox(hash: Uint8Array): Promise<Uint8Array | undefined>
  /** The value of the last `setVerified` for `user` (none after `clearVerified`). */
  verified(user: string): Promise<Uint8Array | undefined>
  /** Everyone with a `setVerified` (and no `clearVerified` since). */
  verifiedUsers(): Promise<string[]>
  /** The ids of every message kept, of every conversation. */
  messageIds(): Promise<string[]>
  /** The value of the last `setAccountKey` for `user` (none when it had no value). Stays on `resetDevice`. */
  accountKey(user: string): Promise<Uint8Array | undefined>
  /** The value of the last `setBackupRoot` (none after `clearBackup` or `wipe`). */
  backupRoot(): Promise<Uint8Array | undefined>
  /** The ids queued and not dequeued. */
  backupPending(): Promise<string[]>
  /** Writes a batch whole, or nothing of it. In this order: `resetDevice` (erases the
   *  device's state, the cursors and the outbox; verifications and the backup stay) and
   *  `wipe` (erases everything), then
   *  `put` and `delete`, then the other ops as listed. `putMessage` replaces the
   *  message with the same id. */
  write(batch: Batch): Promise<void>
}

export type Body =
  | { type: 'text'; text: string; attachments: Attachment[]; edited: boolean }
  /** Sent by a newer app. */
  | { type: 'unsupported'; version: number; kind: string }
  /** It could not be decrypted, and never will be on this device. */
  | { type: 'unreadable' }
/** A decrypted message. `author` is the account MLS authenticated, not what the server said. */
export interface StoredMessage { messageId: string; conversationId: string; seq: number; author: string; body: Body }
/** Something that happened to a conversation's group, to show in the conversation. */
export type Notice = { conversationId: string; seq: number } & (
  | { kind: 'deviceAdded' | 'deviceRemoved'; user: string; device: string; by: string }
  | { kind: 'suspicious'; user: string; device: string; problem: 'notInConversation' | 'keyMismatch' | 'unsigned' }
  | { kind: 'rejoined' }
  /** Someone whose safety number this account compared has other devices now. */
  | { kind: 'verificationChanged'; user: string }
  /** The account key this device knew for someone was replaced, or is no longer listed. */
  | { kind: 'accountKeyChanged'; user: string })
/** What two people compare (docs/e2ee.md §6): 60 digits, and what a QR code of it carries. */
export interface SafetyNumber { digits: string; scannable: Uint8Array }
/** Whether this account compared safety numbers with someone, and whether it still holds. */
export type Trust = 'unverified' | 'verified' | 'changed'
/** The account's backup (docs/e2ee.md §15), for this device: `off` (the account has none),
 *  `locked` (it has one this device has not opened: ask for the recovery key) or `on`.
 *  `pending`: records this device has still to upload. */
export interface BackupStatus { state: 'off' | 'locked' | 'on'; records: number; bytes: number; maxBytes: number; pending: number }
/** The key of a call in an encrypted conversation (docs/e2ee.md §16): `key` is the text to
 *  give LiveKit (stretched with PBKDF2, as passphrases are), `index` its slot in LiveKit's key
 *  ring, from the group's `epoch`. */
export interface CallKey { epoch: number; index: number; key: string }
export type Update = { kind: 'message'; message: StoredMessage } | { kind: 'notice'; notice: Notice }
/** One item of a conversation's sequence, as the server numbered it. `message` is the
 *  message it created, as the server shows it (no text). */
export interface SequenceItem {
  seq: number; generation: number; kind: string; epoch: number
  senderId?: string; senderDevice?: string; messageId?: string; message?: unknown
}
export interface Sent { updates: Update[]; event: SequenceItem }
/** What an Engine call rejects with. `Server`: the server refused, or was not reached;
 *  `message` is the `error` of its answer when it had one (`rate_limited`, `forbidden`, …).
 *  `users`: with MembersWithoutDevices, who they are. */
export interface EngineFailure extends Error {
  code:
    | 'WrongEpoch' | 'Conflict' | 'DeviceExists' | 'Unsupported' | 'Server'
    | 'MembersWithoutDevices' | 'NobodyToAdd' | 'NotEncrypted' | 'Busy' | 'Protocol' | 'Store' | 'Closed' | 'NotInGroup'
    | 'NoBackup' | 'BackupExists' | 'WrongRecoveryKey' | 'BackupFull' | 'NotSigned'
    | 'UnknownGroup' | 'NotAMember' | 'BadIdentity' | 'NotInDirectory' | 'ProposalsPending' | 'NoSuchMember'
    | 'Malformed' | 'Unreadable' | 'Envelope' | 'State' | 'Mls'
  users?: string[]
}
"#;

type Js<T> = Result<T, JsValue>;

// -- JavaScript values ----------------------------------------------------------------------

fn object() -> Object {
    Object::new()
}

fn set(target: &Object, key: &str, value: impl Into<JsValue>) {
    // Setting a property of a plain object we just made cannot fail.
    let _ = Reflect::set(target, &JsValue::from_str(key), &value.into());
}

fn bytes(data: &[u8]) -> Uint8Array {
    Uint8Array::from(data)
}

fn type_error(what: &str) -> JsValue {
    js_sys::TypeError::new(what).into()
}

fn get(value: &JsValue, key: &str) -> Js<JsValue> {
    Reflect::get(value, &JsValue::from_str(key)).map_err(|_| type_error(&format!("expected an object with {key}")))
}

fn get_string(value: &JsValue, key: &str) -> Js<String> {
    get(value, key)?.as_string().ok_or_else(|| type_error(&format!("{key} must be a string")))
}

fn get_bytes(value: &JsValue, key: &str) -> Js<Vec<u8>> {
    to_bytes(&get(value, key)?).map_err(|_| type_error(&format!("{key} must be a Uint8Array")))
}

fn to_bytes(value: &JsValue) -> Js<Vec<u8>> {
    value.dyn_ref::<Uint8Array>().map(Uint8Array::to_vec).ok_or_else(|| type_error("expected a Uint8Array"))
}

fn to_list(value: &JsValue, what: &str) -> Js<Vec<JsValue>> {
    if Array::is_array(value) {
        Ok(Array::from(value).to_vec())
    } else {
        Err(type_error(&format!("{what} must be an array")))
    }
}

fn error(e: core::Error) -> JsValue {
    coded(crypto_code(&e), &e.to_string()).into()
}

fn coded(code: &str, message: &str) -> js_sys::Error {
    let js = js_sys::Error::new(message);
    set(&js, "code", code);
    js
}

fn crypto_code(e: &core::Error) -> &'static str {
    match e {
        core::Error::UnknownGroup(_) => "UnknownGroup",
        core::Error::NotAMember => "NotAMember",
        core::Error::BadIdentity(_) => "BadIdentity",
        core::Error::NotInDirectory(_) => "NotInDirectory",
        core::Error::ProposalsPending => "ProposalsPending",
        core::Error::NoSuchMember(_) => "NoSuchMember",
        core::Error::Malformed(_) => "Malformed",
        core::Error::WrongEpoch { .. } => "WrongEpoch",
        core::Error::Unreadable(_) => "Unreadable",
        core::Error::Envelope(_) => "Envelope",
        core::Error::State(_) => "State",
        core::Error::Mls(_) => "Mls",
    }
}

// -- the crate's values, as JavaScript ------------------------------------------------------

fn identity_out(identity: &core::Identity) -> Object {
    let o = object();
    set(&o, "user", identity.user.as_str());
    set(&o, "device", identity.device.as_str());
    if let Some(domain) = &identity.domain {
        set(&o, "domain", domain.as_str());
    }
    o
}

fn identity_in(value: &JsValue) -> Js<core::Identity> {
    let (user, device) = (get_string(value, "user")?, get_string(value, "device")?);
    match get(value, "domain")?.as_string() {
        Some(domain) => core::Identity::remote(&user, &domain, &device),
        None => core::Identity::new(&user, &device),
    }
    .map_err(error)
}

fn identities_out(identities: &[core::Identity]) -> Array {
    identities.iter().map(identity_out).collect()
}

fn member_out(member: &core::Member) -> Object {
    let o = identity_out(&member.identity);
    set(&o, "signatureKey", bytes(&member.signature_key));
    o
}

fn directory_in(value: &JsValue) -> Js<core::Directory> {
    let devices = to_list(value, "directory")?
        .iter()
        .map(|d| Ok(core::Member { identity: identity_in(d)?, signature_key: get_bytes(d, "signatureKey")? }))
        .collect::<Js<Vec<_>>>()?;
    Ok(core::Directory::new(devices))
}

fn commit_out(commit: core::Commit) -> JsValue {
    let o = object();
    set(&o, "commit", bytes(&commit.commit));
    if let Some(welcome) = &commit.welcome {
        set(&o, "welcome", bytes(welcome));
    }
    set(&o, "epoch", commit.epoch as f64);
    set(&o, "groupInfo", bytes(&commit.group_info));
    o.into()
}

fn bytes32(value: &JsValue, key: &str) -> Js<[u8; 32]> {
    <[u8; 32]>::try_from(get_bytes(value, key)?).map_err(|_| type_error(&format!("{key} must be 32 bytes")))
}

fn optional_u32(value: &JsValue, key: &str) -> Js<Option<u32>> {
    let v = get(value, key)?;
    if v.is_undefined() || v.is_null() {
        return Ok(None);
    }
    let n = v.as_f64().filter(|n| n.fract() == 0.0 && (0.0..=u32::MAX as f64).contains(n));
    n.map(|n| Some(n as u32)).ok_or_else(|| type_error(&format!("{key} must be a whole number")))
}

fn envelope_in(value: &JsValue) -> Js<core::Envelope> {
    match get_string(value, "type")?.as_str() {
        "text" => {
            let listed = get(value, "attachments")?;
            let attachments = if listed.is_undefined() || listed.is_null() {
                Vec::new()
            } else {
                to_list(&listed, "attachments")?
                    .iter()
                    .map(|a| {
                        let size = get(a, "size")?.as_f64().filter(|n| n.fract() == 0.0 && *n >= 0.0);
                        Ok(core::Attachment {
                            url: get_string(a, "url")?,
                            key: bytes32(a, "key")?,
                            sha256: bytes32(a, "sha256")?,
                            name: get_string(a, "name")?,
                            content_type: get_string(a, "contentType")?,
                            size: size.ok_or_else(|| type_error("size must be a whole number"))? as u64,
                            width: optional_u32(a, "width")?,
                            height: optional_u32(a, "height")?,
                        })
                    })
                    .collect::<Js<Vec<_>>>()?
            };
            Ok(core::Envelope::Text { text: get_string(value, "text")?, attachments })
        }
        "edit" => Ok(core::Envelope::Edit { target: get_string(value, "target")?, text: get_string(value, "text")? }),
        _ => Err(type_error("an envelope to send is of type 'text' or 'edit'")),
    }
}

fn envelope_out(envelope: &core::Envelope) -> Object {
    let o = object();
    match envelope {
        core::Envelope::Text { text, attachments } => {
            set(&o, "type", "text");
            set(&o, "text", text.as_str());
            let list: Array = attachments
                .iter()
                .map(|a| {
                    let item = object();
                    set(&item, "url", a.url.as_str());
                    set(&item, "key", bytes(&a.key));
                    set(&item, "sha256", bytes(&a.sha256));
                    set(&item, "name", a.name.as_str());
                    set(&item, "contentType", a.content_type.as_str());
                    set(&item, "size", a.size as f64);
                    if let Some(width) = a.width {
                        set(&item, "width", width);
                    }
                    if let Some(height) = a.height {
                        set(&item, "height", height);
                    }
                    item
                })
                .collect();
            set(&o, "attachments", list);
        }
        core::Envelope::Edit { target, text } => {
            set(&o, "type", "edit");
            set(&o, "target", target.as_str());
            set(&o, "text", text.as_str());
        }
        core::Envelope::Unsupported { version, kind } => {
            set(&o, "type", "unsupported");
            set(&o, "version", *version as f64);
            set(&o, "kind", kind.as_str());
        }
    }
    o
}

fn incoming_out(incoming: &core::Incoming) -> JsValue {
    let o = object();
    match incoming {
        core::Incoming::Message { from, envelope } => {
            set(&o, "kind", "message");
            set(&o, "from", identity_out(from));
            set(&o, "envelope", envelope_out(envelope));
        }
        core::Incoming::Commit { from, epoch, added, removed, removed_self } => {
            set(&o, "kind", "commit");
            set(&o, "from", identity_out(from));
            set(&o, "epoch", *epoch as f64);
            set(&o, "added", identities_out(added));
            set(&o, "removed", identities_out(removed));
            set(&o, "removedSelf", *removed_self);
        }
        core::Incoming::Proposal { from } => {
            set(&o, "kind", "proposal");
            set(&o, "from", identity_out(from));
        }
        core::Incoming::Own => set(&o, "kind", "own"),
    }
    o.into()
}

// -- the API --------------------------------------------------------------------------------

/// What kind of MLS message some bytes are, and its group and epoch, without decrypting.
#[wasm_bindgen(unchecked_return_type = "Inspected")]
pub fn inspect(bytes: &[u8]) -> Js<JsValue> {
    let inspected = core::inspect(bytes).map_err(error)?;
    let o = object();
    let kind = match inspected.kind {
        core::Kind::Message => "message",
        core::Kind::Proposal => "proposal",
        core::Kind::Commit => "commit",
        core::Kind::Welcome => "welcome",
        core::Kind::GroupInfo => "groupInfo",
        core::Kind::KeyPackage => "keyPackage",
    };
    set(&o, "kind", kind);
    if let Some(group) = &inspected.group {
        set(&o, "group", group.as_str());
    }
    if let Some(epoch) = inspected.epoch {
        set(&o, "epoch", epoch as f64);
    }
    Ok(o.into())
}

/// Encrypts a file of a message with a key made for it alone (docs/e2ee.md §7). `bytes`
/// is what to upload; `key` and `sha256` go in the message's `Attachment`, with the path
/// the server gave the upload.
#[wasm_bindgen(js_name = sealAttachment, unchecked_return_type = "SealedAttachment")]
pub fn seal_attachment(file: &[u8]) -> Js<JsValue> {
    let sealed = core::attachment::seal(file).map_err(error)?;
    let o = object();
    set(&o, "bytes", bytes(&sealed.bytes));
    set(&o, "key", bytes(&sealed.key));
    set(&o, "sha256", bytes(&sealed.sha256));
    Ok(o.into())
}

/// Decrypts a file downloaded from the server, with the key and the hash its message
/// carried. Throws (`Unreadable`) for anything that is not exactly what the sender
/// uploaded.
#[wasm_bindgen(js_name = openAttachment)]
pub fn open_attachment(sealed: &[u8], key: &[u8], sha256: &[u8]) -> Js<Vec<u8>> {
    let key = <[u8; 32]>::try_from(key).map_err(|_| type_error("key must be 32 bytes"))?;
    let sha256 = <[u8; 32]>::try_from(sha256).map_err(|_| type_error("sha256 must be 32 bytes"))?;
    core::attachment::open(sealed, &key, &sha256).map_err(error)
}

/// One browser profile of one person (see `dissonance_e2ee::Device`).
#[wasm_bindgen]
pub struct Device(core::Device);

#[wasm_bindgen]
impl Device {
    /// A new device, with a fresh signing key.
    pub fn create(user: &str, device: &str) -> Js<Device> {
        let identity = core::Identity::new(user, device).map_err(error)?;
        core::Device::create(identity).map(Device).map_err(error)
    }

    /// The device as last saved: every entry written and not deleted, as [key, value].
    pub fn restore(#[wasm_bindgen(unchecked_param_type = "Array<[Uint8Array, Uint8Array]>")] entries: JsValue) -> Js<Device> {
        let entries = to_list(&entries, "entries")?
            .iter()
            .map(|pair| {
                let pair = to_list(pair, "an entry")?;
                match pair.as_slice() {
                    [key, value] => Ok((to_bytes(key)?, to_bytes(value)?)),
                    _ => Err(type_error("an entry is [key, value]")),
                }
            })
            .collect::<Js<Vec<_>>>()?;
        core::Device::restore(entries).map(Device).map_err(error)
    }

    #[wasm_bindgen(unchecked_return_type = "Identity")]
    pub fn identity(&self) -> JsValue {
        identity_out(self.0.identity()).into()
    }

    #[wasm_bindgen(js_name = signatureKey)]
    pub fn signature_key(&self) -> Vec<u8> {
        self.0.signature_key()
    }

    /// What changed since the last call. Save it before sending what the operation made.
    #[wasm_bindgen(js_name = takeChanges, unchecked_return_type = "Changes")]
    pub fn take_changes(&mut self) -> JsValue {
        let changes = self.0.take_changes();
        let put: Array = changes
            .put()
            .iter()
            .map(|(key, value)| Array::of2(&bytes(key).into(), &bytes(value).into()))
            .collect();
        let delete: Array = changes.delete().iter().map(|key| bytes(key)).collect();
        let o = object();
        set(&o, "put", put);
        set(&o, "delete", delete);
        o.into()
    }

    #[wasm_bindgen(js_name = keyPackages, unchecked_return_type = "Uint8Array[]")]
    pub fn key_packages(&mut self, count: usize) -> Js<Array> {
        Ok(self.0.key_packages(count).map_err(error)?.iter().map(|p| bytes(p)).collect())
    }

    #[wasm_bindgen(js_name = lastResortKeyPackage)]
    pub fn last_resort_key_package(&mut self) -> Js<Vec<u8>> {
        self.0.last_resort_key_package().map_err(error)
    }

    #[wasm_bindgen(unchecked_return_type = "string[]")]
    pub fn groups(&self) -> Array {
        self.0.groups().iter().map(|g| JsValue::from_str(g)).collect()
    }

    #[wasm_bindgen(js_name = createGroup)]
    pub fn create_group(&mut self, group: &str) -> Js<()> {
        self.0.create_group(group).map_err(error)
    }

    #[wasm_bindgen(js_name = forgetGroup)]
    pub fn forget_group(&mut self, group: &str) -> Js<()> {
        self.0.forget_group(group).map_err(error)
    }

    /// A commit adding the devices of these key packages. Each must be in `directory`.
    #[wasm_bindgen(unchecked_return_type = "Commit")]
    pub fn add(
        &mut self,
        group: &str,
        #[wasm_bindgen(js_name = keyPackages, unchecked_param_type = "Uint8Array[]")] key_packages: JsValue,
        #[wasm_bindgen(unchecked_param_type = "Member[]")] directory: JsValue,
    ) -> Js<JsValue> {
        let packages = to_list(&key_packages, "keyPackages")?.iter().map(to_bytes).collect::<Js<Vec<_>>>()?;
        self.0.add(group, &packages, &directory_in(&directory)?).map(commit_out).map_err(error)
    }

    #[wasm_bindgen(unchecked_return_type = "Commit")]
    pub fn remove(&mut self, group: &str, #[wasm_bindgen(unchecked_param_type = "Identity[]")] devices: JsValue) -> Js<JsValue> {
        let devices = to_list(&devices, "devices")?.iter().map(identity_in).collect::<Js<Vec<_>>>()?;
        self.0.remove(group, &devices).map(commit_out).map_err(error)
    }

    #[wasm_bindgen(unchecked_return_type = "Commit")]
    pub fn refresh(&mut self, group: &str) -> Js<JsValue> {
        self.0.refresh(group).map(commit_out).map_err(error)
    }

    /// This device asks to leave. Returns the proposal; another member commits it.
    pub fn leave(&mut self, group: &str) -> Js<Vec<u8>> {
        self.0.leave(group).map_err(error)
    }

    #[wasm_bindgen(js_name = hasProposals)]
    pub fn has_proposals(&self, group: &str) -> Js<bool> {
        self.0.has_proposals(group).map_err(error)
    }

    #[wasm_bindgen(js_name = commitProposals, unchecked_return_type = "Commit")]
    pub fn commit_proposals(&mut self, group: &str) -> Js<JsValue> {
        self.0.commit_proposals(group).map(commit_out).map_err(error)
    }

    /// The server accepted the pending commit. Returns the new group information.
    #[wasm_bindgen(js_name = confirmCommit)]
    pub fn confirm_commit(&mut self, group: &str) -> Js<Vec<u8>> {
        self.0.confirm_commit(group).map_err(error)
    }

    #[wasm_bindgen(js_name = hasPendingCommit)]
    pub fn has_pending_commit(&self, group: &str) -> Js<bool> {
        self.0.has_pending_commit(group).map_err(error)
    }

    #[wasm_bindgen(js_name = discardCommit)]
    pub fn discard_commit(&mut self, group: &str) -> Js<()> {
        self.0.discard_commit(group).map_err(error)
    }

    #[wasm_bindgen(js_name = groupInfo)]
    pub fn group_info(&self, group: &str) -> Js<Vec<u8>> {
        self.0.group_info(group).map_err(error)
    }

    /// Joins the group a welcome invites this device to. Returns its id.
    pub fn join(&mut self, welcome: &[u8]) -> Js<String> {
        self.0.join(welcome).map_err(error)
    }

    #[wasm_bindgen(js_name = joinExternal, unchecked_return_type = "ExternalJoin")]
    pub fn join_external(&mut self, #[wasm_bindgen(js_name = groupInfo)] group_info: &[u8]) -> Js<JsValue> {
        let joined = self.0.join_external(group_info).map_err(error)?;
        let o = object();
        set(&o, "group", joined.group.as_str());
        set(&o, "commit", bytes(&joined.commit));
        set(&o, "epoch", joined.epoch as f64);
        set(&o, "groupInfo", bytes(&joined.group_info));
        Ok(o.into())
    }

    pub fn encrypt(&mut self, group: &str, #[wasm_bindgen(unchecked_param_type = "Envelope")] envelope: JsValue) -> Js<Vec<u8>> {
        self.0.encrypt(group, &envelope_in(&envelope)?).map_err(error)
    }

    #[wasm_bindgen(unchecked_return_type = "Incoming")]
    pub fn process(&mut self, group: &str, message: &[u8]) -> Js<JsValue> {
        self.0.process(group, message).map(|i| incoming_out(&i)).map_err(error)
    }

    pub fn epoch(&self, group: &str) -> Js<f64> {
        self.0.epoch(group).map(|e| e as f64).map_err(error)
    }

    #[wasm_bindgen(js_name = isMember)]
    pub fn is_member(&self, group: &str) -> Js<bool> {
        self.0.is_member(group).map_err(error)
    }

    #[wasm_bindgen(unchecked_return_type = "Member[]")]
    pub fn members(&self, group: &str) -> Js<Array> {
        Ok(self.0.members(group).map_err(error)?.iter().map(member_out).collect())
    }

    /// The group compared with the server's device list for the conversation's people.
    #[wasm_bindgen(unchecked_return_type = "Review")]
    pub fn review(
        &self,
        group: &str,
        #[wasm_bindgen(unchecked_param_type = "Member[]")] directory: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string[]")] users: JsValue,
    ) -> Js<JsValue> {
        let users = to_list(&users, "users")?
            .iter()
            .map(|u| u.as_string().ok_or_else(|| type_error("users must be strings")))
            .collect::<Js<Vec<_>>>()?;
        let users: Vec<&str> = users.iter().map(String::as_str).collect();
        let review = self.0.review(group, &directory_in(&directory)?, &users).map_err(error)?;
        let unexpected: Array = review
            .unexpected
            .iter()
            .map(|(member, problem)| {
                let item = member_out(member);
                let problem = match problem {
                    core::Problem::NotInConversation => "notInConversation",
                    core::Problem::NotListed => "notListed",
                    core::Problem::KeyMismatch => "keyMismatch",
                };
                set(&item, "problem", problem);
                item
            })
            .collect();
        let o = object();
        set(&o, "unexpected", unexpected);
        set(&o, "missing", identities_out(&review.missing));
        Ok(o.into())
    }
}

// -- the engine: what the page brings -------------------------------------------------------

/// What a rejected promise or a thrown value says.
fn thrown(value: &JsValue) -> String {
    value
        .dyn_ref::<js_sys::Error>()
        .map(|e| String::from(e.message()))
        .or_else(|| value.as_string())
        .unwrap_or_else(|| "the request failed".to_string())
}

/// Waits for what a JavaScript call returned, whether it is a promise or a plain value.
async fn settled(returned: JsValue) -> Js<JsValue> {
    JsFuture::from(Promise::resolve(&returned)).await
}

/// The page's function that makes a request (`Transport`).
struct JsTransport(Function);

impl rest::Transport for JsTransport {
    async fn request(&self, method: Method, path: &str, body: Option<&serde_json::Value>) -> Result<serde_json::Value, Failure> {
        let unreached = |e: JsValue| Failure { status: None, code: None, message: thrown(&e) };
        let body = body.map_or(JsValue::UNDEFINED, |b| JsValue::from_str(&b.to_string()));
        let returned = self.0.call3(&JsValue::NULL, &method.as_str().into(), &path.into(), &body).map_err(unreached)?;
        let answer = settled(returned).await.map_err(unreached)?;

        let status = get(&answer, "status").ok().and_then(|s| s.as_f64()).filter(|s| (100.0..600.0).contains(s));
        let Some(status) = status.map(|s| s as u16) else {
            return Err(Failure { status: None, code: None, message: "the transport answered without a status".to_string() });
        };
        let text = get(&answer, "body").ok().and_then(|b| b.as_string()).unwrap_or_default();
        let parsed = if text.trim().is_empty() { Ok(serde_json::Value::Null) } else { serde_json::from_str(&text) };
        match parsed {
            Ok(json) if (200..300).contains(&status) => Ok(json),
            Ok(json) => Err(Failure::of_answer(status, &json, || format!("server error ({status})"))),
            // An answer that is not JSON: an error page of something in front of the server.
            Err(_) => Err(Failure { status: Some(status), code: None, message: format!("server error ({status})") }),
        }
    }
}

/// The page's store (`Store`). Messages, notices and what is being sent cross as opaque
/// bytes, so what the store keeps is exactly what this crate wrote.
#[derive(Clone)]
struct JsStore(JsValue);

fn store_failed(e: JsValue) -> StoreError {
    StoreError(thrown(&e))
}

fn stored<T: serde::Serialize>(value: &T) -> Uint8Array {
    // These are plain structs of strings, numbers and bytes: they always serialize.
    bytes(&serde_json::to_vec(value).unwrap_or_default())
}

fn loaded<T: serde::de::DeserializeOwned>(value: &JsValue) -> Result<T, StoreError> {
    let raw = to_bytes(value).map_err(|_| StoreError("the store returned something that is not bytes".to_string()))?;
    serde_json::from_slice(&raw).map_err(|_| StoreError("the store returned a value this app did not write".to_string()))
}

fn absent(value: &JsValue) -> bool {
    value.is_undefined() || value.is_null()
}

impl JsStore {
    async fn call(&self, name: &str, args: &[JsValue]) -> Result<JsValue, StoreError> {
        let method = Reflect::get(&self.0, &JsValue::from_str(name)).ok().and_then(|m| m.dyn_into::<Function>().ok());
        let method = method.ok_or_else(|| StoreError(format!("the store has no {name}()")))?;
        let returned = method.apply(&self.0, &args.iter().collect::<Array>()).map_err(store_failed)?;
        settled(returned).await.map_err(store_failed)
    }

    async fn list<T: serde::de::DeserializeOwned>(&self, name: &str, conversation_id: &str) -> Result<Vec<T>, StoreError> {
        let listed = self.call(name, &[conversation_id.into()]).await?;
        let items = to_list(&listed, name).map_err(store_failed)?;
        items.iter().map(loaded).collect()
    }

    async fn strings(&self, name: &str) -> Result<Vec<String>, StoreError> {
        let listed = self.call(name, &[]).await?;
        let items = to_list(&listed, name).map_err(store_failed)?;
        items.iter().map(|item| item.as_string().ok_or_else(|| StoreError(format!("{name}() returned something that is not a string")))).collect()
    }

    async fn one<T: serde::de::DeserializeOwned>(&self, name: &str, key: JsValue) -> Result<Option<T>, StoreError> {
        let found = self.call(name, &[key]).await?;
        if absent(&found) {
            Ok(None)
        } else {
            loaded(&found).map(Some)
        }
    }
}

fn op_out(op: &Op) -> Object {
    let o = object();
    match op {
        Op::SetCursor { conversation_id, cursor } => {
            set(&o, "op", "setCursor");
            set(&o, "conversationId", conversation_id.as_str());
            set(&o, "generation", cursor.generation);
            set(&o, "seq", cursor.seq as f64);
        }
        Op::ClearCursor { conversation_id } => {
            set(&o, "op", "clearCursor");
            set(&o, "conversationId", conversation_id.as_str());
        }
        Op::PutMessage(message) => {
            set(&o, "op", "putMessage");
            set(&o, "messageId", message.message_id.as_str());
            set(&o, "conversationId", message.conversation_id.as_str());
            set(&o, "seq", message.seq as f64);
            set(&o, "value", stored(message));
        }
        Op::DeleteMessage { message_id } => {
            set(&o, "op", "deleteMessage");
            set(&o, "messageId", message_id.as_str());
        }
        Op::PutOutbox { hash, conversation_id, body } => {
            set(&o, "op", "putOutbox");
            set(&o, "hash", bytes(hash));
            set(&o, "conversationId", conversation_id.as_str());
            set(&o, "value", stored(body));
        }
        Op::DeleteOutbox { hash } => {
            set(&o, "op", "deleteOutbox");
            set(&o, "hash", bytes(hash));
        }
        Op::AddNotice(notice) => {
            set(&o, "op", "addNotice");
            set(&o, "conversationId", notice.conversation_id.as_str());
            set(&o, "seq", notice.seq as f64);
            set(&o, "value", stored(notice));
        }
        Op::SetVerified { user, fingerprint } => {
            set(&o, "op", "setVerified");
            set(&o, "user", user.as_str());
            set(&o, "value", bytes(fingerprint));
        }
        Op::ClearVerified { user } => {
            set(&o, "op", "clearVerified");
            set(&o, "user", user.as_str());
        }
        Op::SetBackupRoot(root) => {
            set(&o, "op", "setBackupRoot");
            set(&o, "value", bytes(&root.to_bytes()));
        }
        Op::ClearBackup => set(&o, "op", "clearBackup"),
        Op::SetAccountKey { user, key } => {
            set(&o, "op", "setAccountKey");
            set(&o, "user", user.as_str());
            if let Some(key) = key {
                set(&o, "value", bytes(key));
            }
        }
        Op::QueueBackup(ids) | Op::DequeueBackup(ids) => {
            set(&o, "op", if matches!(op, Op::QueueBackup(_)) { "queueBackup" } else { "dequeueBackup" });
            set(&o, "ids", ids.iter().map(|id| JsValue::from_str(id)).collect::<Array>());
        }
        Op::ResetDevice => set(&o, "op", "resetDevice"),
        Op::Wipe => set(&o, "op", "wipe"),
    }
    o
}

fn entries_in(value: &JsValue) -> Js<Vec<(Vec<u8>, Vec<u8>)>> {
    to_list(value, "entries")?
        .iter()
        .map(|pair| {
            let pair = to_list(pair, "an entry")?;
            match pair.as_slice() {
                [key, value] => Ok((to_bytes(key)?, to_bytes(value)?)),
                _ => Err(type_error("an entry is [key, value]")),
            }
        })
        .collect()
}

impl engine::Store for JsStore {
    async fn state_entries(&mut self) -> Result<Vec<(Vec<u8>, Vec<u8>)>, StoreError> {
        entries_in(&self.call("stateEntries", &[]).await?).map_err(store_failed)
    }

    async fn cursor(&mut self, conversation_id: &str) -> Result<Option<Cursor>, StoreError> {
        let found = self.call("cursor", &[conversation_id.into()]).await?;
        if absent(&found) {
            return Ok(None);
        }
        let number = |key: &str| get(&found, key).ok().and_then(|n| n.as_f64()).filter(|n| n.fract() == 0.0 && *n >= 0.0);
        match (number("generation"), number("seq")) {
            (Some(generation), Some(seq)) => Ok(Some(Cursor { generation: generation as u32, seq: seq as u64 })),
            _ => Err(StoreError("the store returned a cursor without generation and seq".to_string())),
        }
    }

    async fn message(&mut self, message_id: &str) -> Result<Option<StoredMessage>, StoreError> {
        self.one("message", message_id.into()).await
    }

    async fn messages(&mut self, conversation_id: &str) -> Result<Vec<StoredMessage>, StoreError> {
        self.list("messages", conversation_id).await
    }

    async fn notices(&mut self, conversation_id: &str) -> Result<Vec<Notice>, StoreError> {
        self.list("notices", conversation_id).await
    }

    async fn outbox(&mut self, hash: &[u8]) -> Result<Option<Body>, StoreError> {
        self.one("outbox", bytes(hash).into()).await
    }

    async fn verified(&mut self, user: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let found = self.call("verified", &[user.into()]).await?;
        if absent(&found) {
            return Ok(None);
        }
        to_bytes(&found).map(Some).map_err(|_| StoreError("the store returned something that is not bytes".to_string()))
    }

    async fn verified_users(&mut self) -> Result<Vec<String>, StoreError> {
        self.strings("verifiedUsers").await
    }

    async fn message_ids(&mut self) -> Result<Vec<String>, StoreError> {
        self.strings("messageIds").await
    }

    async fn account_key(&mut self, user: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let found = self.call("accountKey", &[user.into()]).await?;
        if absent(&found) {
            return Ok(None);
        }
        to_bytes(&found).map(Some).map_err(|_| StoreError("the store returned something that is not bytes".to_string()))
    }

    async fn backup_root(&mut self) -> Result<Option<Vec<u8>>, StoreError> {
        let found = self.call("backupRoot", &[]).await?;
        if absent(&found) {
            return Ok(None);
        }
        to_bytes(&found).map(Some).map_err(|_| StoreError("the store returned something that is not bytes".to_string()))
    }

    async fn backup_pending(&mut self) -> Result<Vec<String>, StoreError> {
        self.strings("backupPending").await
    }

    async fn write(&mut self, batch: Batch) -> Result<(), StoreError> {
        let put: Array = batch.put.iter().map(|(key, value)| Array::of2(&bytes(key).into(), &bytes(value).into())).collect();
        let delete: Array = batch.delete.iter().map(|key| bytes(key)).collect();
        let ops: Array = batch.ops.iter().map(op_out).collect();
        let o = object();
        set(&o, "put", put);
        set(&o, "delete", delete);
        set(&o, "ops", ops);
        self.call("write", &[o.into()]).await.map(|_| ())
    }
}

// -- the engine: what it hands back ---------------------------------------------------------

fn body_out(body: &Body) -> Object {
    let o = object();
    match body {
        Body::Text { text, attachments, edited } => {
            set(&o, "type", "text");
            set(&o, "text", text.as_str());
            let list: Array = attachments
                .iter()
                .map(|a| {
                    let item = object();
                    set(&item, "url", a.url.as_str());
                    set(&item, "key", bytes(&a.key));
                    set(&item, "sha256", bytes(&a.sha256));
                    set(&item, "name", a.name.as_str());
                    set(&item, "contentType", a.content_type.as_str());
                    set(&item, "size", a.size as f64);
                    if let Some(width) = a.width {
                        set(&item, "width", width);
                    }
                    if let Some(height) = a.height {
                        set(&item, "height", height);
                    }
                    item
                })
                .collect();
            set(&o, "attachments", list);
            set(&o, "edited", *edited);
        }
        Body::Unsupported { version, kind } => {
            set(&o, "type", "unsupported");
            set(&o, "version", *version as f64);
            set(&o, "kind", kind.as_str());
        }
        Body::Unreadable => set(&o, "type", "unreadable"),
    }
    o
}

fn message_out(message: &StoredMessage) -> Object {
    let o = object();
    set(&o, "messageId", message.message_id.as_str());
    set(&o, "conversationId", message.conversation_id.as_str());
    set(&o, "seq", message.seq as f64);
    set(&o, "author", message.author.as_str());
    set(&o, "body", body_out(&message.body));
    o
}

fn notice_out(notice: &Notice) -> Object {
    let o = object();
    set(&o, "conversationId", notice.conversation_id.as_str());
    set(&o, "seq", notice.seq as f64);
    let device_of = |kind: &str, user: &str, device: &str| {
        set(&o, "kind", kind);
        set(&o, "user", user);
        set(&o, "device", device);
    };
    match &notice.kind {
        NoticeKind::DeviceAdded { user, device, by } => {
            device_of("deviceAdded", user, device);
            set(&o, "by", by.as_str());
        }
        NoticeKind::DeviceRemoved { user, device, by } => {
            device_of("deviceRemoved", user, device);
            set(&o, "by", by.as_str());
        }
        NoticeKind::Suspicious { user, device, problem } => {
            device_of("suspicious", user, device);
            let problem = match problem.as_str() {
                "key_mismatch" => "keyMismatch",
                "unsigned" => "unsigned",
                _ => "notInConversation",
            };
            set(&o, "problem", problem);
        }
        NoticeKind::Rejoined => set(&o, "kind", "rejoined"),
        NoticeKind::VerificationChanged { user } => {
            set(&o, "kind", "verificationChanged");
            set(&o, "user", user.as_str());
        }
        NoticeKind::AccountKeyChanged { user } => {
            set(&o, "kind", "accountKeyChanged");
            set(&o, "user", user.as_str());
        }
    }
    o
}

fn updates_out(updates: &[Update]) -> Array {
    updates
        .iter()
        .map(|update| {
            let o = object();
            match update {
                Update::Message(message) => {
                    set(&o, "kind", "message");
                    set(&o, "message", message_out(message));
                }
                Update::Notice(notice) => {
                    set(&o, "kind", "notice");
                    set(&o, "notice", notice_out(notice));
                }
            }
            o
        })
        .collect()
}

fn item_out(event: &engine::Event) -> Object {
    let o = object();
    set(&o, "seq", event.seq as f64);
    set(&o, "generation", event.generation);
    set(&o, "kind", event.kind.as_str());
    set(&o, "epoch", event.epoch as f64);
    for (key, value) in [("senderId", &event.sender_id), ("senderDevice", &event.sender_device), ("messageId", &event.message_id)] {
        if let Some(value) = value {
            set(&o, key, value.as_str());
        }
    }
    if let Some(message) = event.message.as_ref().and_then(|m| js_sys::JSON::parse(&m.to_string()).ok()) {
        set(&o, "message", message);
    }
    o
}

fn engine_error(e: EngineError) -> JsValue {
    let code = match &e {
        EngineError::Server(Refusal::WrongEpoch) => "WrongEpoch",
        EngineError::Server(Refusal::Conflict) => "Conflict",
        EngineError::Server(Refusal::DeviceExists) => "DeviceExists",
        EngineError::Server(Refusal::Unsupported) => "Unsupported",
        EngineError::Server(Refusal::NoBackup) | EngineError::NoBackup => "NoBackup",
        EngineError::Server(Refusal::BackupFull) => "BackupFull",
        EngineError::Server(Refusal::Other(_)) => "Server",
        EngineError::Crypto(e) => crypto_code(e),
        EngineError::Store(_) => "Store",
        EngineError::MembersWithoutDevices(_) => "MembersWithoutDevices",
        EngineError::NobodyToAdd => "NobodyToAdd",
        EngineError::NotEncrypted => "NotEncrypted",
        EngineError::Busy => "Busy",
        EngineError::Protocol(_) => "Protocol",
        EngineError::NotInGroup(_) => "NotInGroup",
        EngineError::BackupExists => "BackupExists",
        EngineError::WrongRecoveryKey => "WrongRecoveryKey",
        EngineError::NotSigned => "NotSigned",
    };
    let js = coded(code, &e.to_string());
    if let EngineError::MembersWithoutDevices(users) = &e {
        set(&js, "users", users.iter().map(|u| JsValue::from_str(u)).collect::<Array>());
    }
    js.into()
}

fn closed() -> JsValue {
    coded("Closed", "this device signed out").into()
}

// -- the engine -----------------------------------------------------------------------------

type Core = engine::Engine<JsStore>;

/// The id of a new device: a random UUID.
fn new_device_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// This browser profile's device at work (see `dissonance_e2ee::engine::Engine`): it
/// joins the groups of the person's encrypted conversations, reads each conversation's
/// sequence in order, sends, and looks after the groups.
///
/// Calls may be made at any time: each waits for the ones made before it.
#[wasm_bindgen]
pub struct Engine {
    core: Rc<Mutex<Option<Core>>>,
    server: Rc<Rest<JsTransport>>,
    store: JsStore,
    device_id: String,
}

#[wasm_bindgen]
impl Engine {
    /// Opens this account's device: the one in `store`, or a new one. Registers it with
    /// the server and makes sure key packages are published. Rejects with `Unsupported`
    /// on a server without end-to-end encryption.
    #[wasm_bindgen(unchecked_return_type = "Promise<Engine>")]
    pub fn open(
        #[wasm_bindgen(unchecked_param_type = "Transport")] transport: JsValue,
        #[wasm_bindgen(unchecked_param_type = "Store")] store: JsValue,
        #[wasm_bindgen(js_name = userId)] user_id: String,
    ) -> Js<Promise> {
        let transport = transport.dyn_into::<Function>().map_err(|_| type_error("transport must be a function"))?;
        if !store.is_object() {
            return Err(type_error("store must be an object"));
        }
        let server = Rc::new(Rest(JsTransport(transport)));
        let store = JsStore(store);
        Ok(future_to_promise(async move {
            let core = Core::open(&*server, store.clone(), &user_id, new_device_id).await.map_err(engine_error)?;
            let device_id = core.device_id().to_string();
            Ok(Engine { core: Rc::new(Mutex::new(Some(core))), server, store, device_id }.into())
        }))
    }

    /// This device's id on the server.
    #[wasm_bindgen(getter, js_name = deviceId)]
    pub fn device_id(&self) -> String {
        self.device_id.clone()
    }

    /// Tops up the key packages others take to add this device (call now and then).
    #[wasm_bindgen(js_name = refreshKeyPackages, unchecked_return_type = "Promise<void>")]
    pub fn refresh_key_packages(&self) -> Promise {
        let (core, server) = (self.core.clone(), self.server.clone());
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            core.refresh_key_packages(&*server).await.map_err(engine_error)?;
            Ok(JsValue::UNDEFINED)
        })
    }

    /// Signing out: asks to leave every group, stops being a device, erases the store.
    /// Every later call rejects with `Closed`.
    #[wasm_bindgen(js_name = signOut, unchecked_return_type = "Promise<void>")]
    pub fn sign_out(&self) -> Promise {
        let (core, server) = (self.core.clone(), self.server.clone());
        future_to_promise(async move {
            let core = core.lock().await.take().ok_or_else(closed)?;
            core.sign_out(&*server).await.map_err(engine_error)?;
            Ok(JsValue::UNDEFINED)
        })
    }

    /// Turns encryption on in a conversation (or joins the group if someone just did).
    /// `reset` starts a new group in a conversation that is already encrypted.
    #[wasm_bindgen(unchecked_return_type = "Promise<Update[]>")]
    pub fn enable(&self, #[wasm_bindgen(js_name = conversationId)] conversation_id: String, reset: bool) -> Promise {
        let (core, server) = (self.core.clone(), self.server.clone());
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            let updates = core.enable(&*server, &conversation_id, reset).await.map_err(engine_error)?;
            Ok(updates_out(&updates).into())
        })
    }

    /// Catches up with a conversation and compares its group with the server's device
    /// list. Call it when the person opens the conversation.
    #[wasm_bindgen(unchecked_return_type = "Promise<Update[]>")]
    pub fn check(&self, #[wasm_bindgen(js_name = conversationId)] conversation_id: String) -> Promise {
        let (core, server) = (self.core.clone(), self.server.clone());
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            let updates = core.check(&*server, &conversation_id).await.map_err(engine_error)?;
            Ok(updates_out(&updates).into())
        })
    }

    /// Catches up with a conversation: joins its group if this device is not in it, and
    /// reads what it has not read of the sequence. Call it when a welcome arrives
    /// (`e2ee_welcome`) and after reconnecting.
    #[wasm_bindgen(unchecked_return_type = "Promise<Update[]>")]
    pub fn sync(&self, #[wasm_bindgen(js_name = conversationId)] conversation_id: String) -> Promise {
        let (core, server) = (self.core.clone(), self.server.clone());
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            let updates = core.sync(&*server, &conversation_id).await.map_err(engine_error)?;
            Ok(updates_out(&updates).into())
        })
    }

    /// An item of the conversation's sequence arrived on the socket: the payload of
    /// `e2ee_event`, as it came.
    #[wasm_bindgen(unchecked_return_type = "Promise<Update[]>")]
    pub fn ingest(
        &self,
        #[wasm_bindgen(js_name = conversationId)] conversation_id: String,
        #[wasm_bindgen(unchecked_param_type = "unknown")] event: JsValue,
    ) -> Js<Promise> {
        let text = js_sys::JSON::stringify(&event).ok().and_then(|t| t.as_string());
        let payload = text.and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
        let event = payload.as_ref().and_then(rest::event).ok_or_else(|| type_error("not an item of a conversation's sequence"))?;
        let (core, server) = (self.core.clone(), self.server.clone());
        Ok(future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            let updates = core.ingest(&*server, &conversation_id, &event).await.map_err(engine_error)?;
            Ok(updates_out(&updates).into())
        }))
    }

    /// Encrypts and sends a message or an edit. It is settled (and in `updates`) once
    /// the server took it.
    #[wasm_bindgen(unchecked_return_type = "Promise<Sent>")]
    pub fn send(
        &self,
        #[wasm_bindgen(js_name = conversationId)] conversation_id: String,
        #[wasm_bindgen(unchecked_param_type = "Envelope")] envelope: JsValue,
        #[wasm_bindgen(js_name = replyTo)] reply_to: Option<String>,
    ) -> Js<Promise> {
        let envelope = envelope_in(&envelope)?;
        let (core, server) = (self.core.clone(), self.server.clone());
        Ok(future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            let sent = core.send(&*server, &conversation_id, &envelope, reply_to.as_deref()).await.map_err(engine_error)?;
            let o = object();
            set(&o, "updates", updates_out(&sent.updates));
            set(&o, "event", item_out(&sent.event));
            Ok(o.into())
        }))
    }

    /// The safety number of this account and `user` in a conversation (docs/e2ee.md §6).
    #[wasm_bindgen(js_name = safetyNumber, unchecked_return_type = "Promise<SafetyNumber>")]
    pub fn safety_number(&self, #[wasm_bindgen(js_name = conversationId)] conversation_id: String, user: String) -> Promise {
        let core = self.core.clone();
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            let number = core.safety_number(&conversation_id, &user).await.map_err(engine_error)?;
            let o = object();
            set(&o, "digits", number.digits.as_str());
            set(&o, "scannable", bytes(&number.scannable));
            Ok(o.into())
        })
    }

    /// The person compared the safety number with `user` and it matched.
    #[wasm_bindgen(unchecked_return_type = "Promise<void>")]
    pub fn verify(&self, #[wasm_bindgen(js_name = conversationId)] conversation_id: String, user: String) -> Promise {
        let core = self.core.clone();
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            core.verify(&conversation_id, &user).await.map_err(engine_error)?;
            Ok(JsValue::UNDEFINED)
        })
    }

    /// Forgets that the safety number with `user` was compared.
    #[wasm_bindgen(unchecked_return_type = "Promise<void>")]
    pub fn unverify(&self, user: String) -> Promise {
        let core = self.core.clone();
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            core.unverify(&user).await.map_err(engine_error)?;
            Ok(JsValue::UNDEFINED)
        })
    }

    /// The key of a call in this conversation when it is encrypted (catching up first),
    /// or null when it is not (docs/e2ee.md §16). Rejects when the conversation is encrypted
    /// and this browser has no key for it (`NotSigned`, `NotEncrypted`).
    #[wasm_bindgen(js_name = callKey, unchecked_return_type = "Promise<CallKey | null>")]
    pub fn call_key(&self, #[wasm_bindgen(js_name = conversationId)] conversation_id: String) -> Promise {
        let (core, server) = (self.core.clone(), self.server.clone());
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            let Some(key) = core.call_key_if_encrypted(&*server, &conversation_id).await.map_err(engine_error)? else {
                return Ok(JsValue::NULL);
            };
            let o = object();
            set(&o, "epoch", key.epoch as f64);
            set(&o, "index", key.index());
            set(&o, "key", key.as_text());
            Ok(o.into())
        })
    }

    /// Whether `user`'s safety number comes from their account key (docs/e2ee.md §15).
    #[wasm_bindgen(js_name = hasAccountKey, unchecked_return_type = "Promise<boolean>")]
    pub fn has_account_key(&self, user: String) -> Promise {
        let core = self.core.clone();
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            Ok(JsValue::from_bool(core.has_account_key(&user).await.map_err(engine_error)?))
        })
    }

    /// Whether this account compared safety numbers with `user`, and whether it still holds.
    #[wasm_bindgen(unchecked_return_type = "Promise<Trust>")]
    pub fn trust(&self, #[wasm_bindgen(js_name = conversationId)] conversation_id: String, user: String) -> Promise {
        let core = self.core.clone();
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            let trust = match core.trust(&conversation_id, &user).await.map_err(engine_error)? {
                Trust::Unverified => "unverified",
                Trust::Verified => "verified",
                Trust::Changed => "changed",
            };
            Ok(JsValue::from_str(trust))
        })
    }

    /// What this device decrypted of a conversation, by seq.
    #[wasm_bindgen(unchecked_return_type = "Promise<StoredMessage[]>")]
    pub fn messages(&self, #[wasm_bindgen(js_name = conversationId)] conversation_id: String) -> Promise {
        let store = self.store.clone();
        future_to_promise(async move {
            let messages: Vec<StoredMessage> = store.list("messages", &conversation_id).await.map_err(|e| engine_error(e.into()))?;
            Ok(messages.iter().map(message_out).collect::<Array>().into())
        })
    }

    /// What this device decrypted of one message, if it did.
    #[wasm_bindgen(unchecked_return_type = "Promise<StoredMessage | undefined>")]
    pub fn message(&self, #[wasm_bindgen(js_name = messageId)] message_id: String) -> Promise {
        let store = self.store.clone();
        future_to_promise(async move {
            let message: Option<StoredMessage> = store.one("message", message_id.into()).await.map_err(|e| engine_error(e.into()))?;
            Ok(message.map_or(JsValue::UNDEFINED, |m| message_out(&m).into()))
        })
    }

    /// What happened to a conversation's group, in order.
    #[wasm_bindgen(unchecked_return_type = "Promise<Notice[]>")]
    pub fn notices(&self, #[wasm_bindgen(js_name = conversationId)] conversation_id: String) -> Promise {
        let store = self.store.clone();
        future_to_promise(async move {
            let notices: Vec<Notice> = store.list("notices", &conversation_id).await.map_err(|e| engine_error(e.into()))?;
            Ok(notices.iter().map(notice_out).collect::<Array>().into())
        })
    }

    // -- the backup (docs/e2ee.md §15) ---------------------------------------------------

    /// Where the account's backup stands for this device.
    #[wasm_bindgen(js_name = backupStatus, unchecked_return_type = "Promise<BackupStatus>")]
    pub fn backup_status(&self) -> Promise {
        let (core, server) = (self.core.clone(), self.server.clone());
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            let status = core.backup_status(&*server).await.map_err(engine_error)?;
            let o = object();
            let state = match status.state {
                BackupState::Off => "off",
                BackupState::Locked => "locked",
                BackupState::On => "on",
            };
            set(&o, "state", state);
            set(&o, "records", status.records as f64);
            set(&o, "bytes", status.bytes as f64);
            set(&o, "maxBytes", status.max_bytes as f64);
            set(&o, "pending", status.pending as f64);
            Ok(o.into())
        })
    }

    /// Turns the backup on for the account. Resolves with the recovery key, to show once
    /// (52 characters in groups of 4). Rejects with `BackupExists` when the account has one.
    #[wasm_bindgen(js_name = enableBackup, unchecked_return_type = "Promise<string>")]
    pub fn enable_backup(&self) -> Promise {
        let (core, server) = (self.core.clone(), self.server.clone());
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            let key = core.enable_backup(&*server).await.map_err(engine_error)?;
            Ok(JsValue::from_str(&key.to_text()))
        })
    }

    /// A new recovery key for the backup this device has open; the old one stops working.
    #[wasm_bindgen(js_name = newRecoveryKey, unchecked_return_type = "Promise<string>")]
    pub fn new_recovery_key(&self) -> Promise {
        let (core, server) = (self.core.clone(), self.server.clone());
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            let key = core.new_recovery_key(&*server).await.map_err(engine_error)?;
            Ok(JsValue::from_str(&key.to_text()))
        })
    }

    /// Opens the account's backup with the recovery key the person typed, and restores
    /// what it holds. Resolves with the messages it restored; rejects with
    /// `WrongRecoveryKey` when the key does not open it.
    #[wasm_bindgen(js_name = openBackup, unchecked_return_type = "Promise<StoredMessage[]>")]
    pub fn open_backup(&self, #[wasm_bindgen(js_name = recoveryKey)] recovery_key: String) -> Promise {
        let (core, server) = (self.core.clone(), self.server.clone());
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            let restored = core.open_backup(&*server, &recovery_key).await.map_err(engine_error)?;
            Ok(restored.iter().map(message_out).collect::<Array>().into())
        })
    }

    /// Turns the backup off for the account: the server deletes it.
    #[wasm_bindgen(js_name = disableBackup, unchecked_return_type = "Promise<void>")]
    pub fn disable_backup(&self) -> Promise {
        let (core, server) = (self.core.clone(), self.server.clone());
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            core.disable_backup(&*server).await.map_err(engine_error)?;
            Ok(JsValue::UNDEFINED)
        })
    }

    /// Uploads some of what is queued for the backup. Resolves with how many records are
    /// still queued: call it again (now and then) until none are.
    #[wasm_bindgen(js_name = backUp, unchecked_return_type = "Promise<number>")]
    pub fn back_up(&self) -> Promise {
        let (core, server) = (self.core.clone(), self.server.clone());
        future_to_promise(async move {
            let mut guard = core.lock().await;
            let core = guard.as_mut().ok_or_else(closed)?;
            let left = core.back_up(&*server).await.map_err(engine_error)?;
            Ok(JsValue::from_f64(left as f64))
        })
    }
}
