//! Between the engine and the app's session: what the session actor calls when it loads
//! a conversation, receives something on the socket, sends, edits or signs out.
//!
//! The session keeps showing `Message`s as it always did. For an encrypted conversation
//! the server's copy of a message has no text, so the text is put in here, from what this
//! device decrypted ([`show`]), and what happened to the group becomes lines of the
//! conversation, like "Ana added Bruno" in a group.

use std::collections::HashMap;
use std::sync::Arc;

use dissonance_e2ee::engine::StoredAttachment;
use dissonance_e2ee::Envelope;

use super::vault::{Body, Notice, NoticeKind, StoredMessage};
use super::{server, E2eeError, Engine, Refusal, Update};
use crate::api::ApiClient;
use crate::models::{Attachment, Conversation, Message, SealedFile};
use crate::store::Store;
use crate::text::tr;

/// The app's device, once it opened: `None` before that, on a server without end-to-end
/// encryption, or when the store could not be opened (encrypted conversations then show
/// that their messages cannot be read here).
pub type Slot = tokio::sync::Mutex<Option<Engine>>;

/// The kinds of line an encrypted conversation gets about its group.
pub fn is_line(kind: &str) -> bool {
    matches!(
        kind,
        "e2ee_device_added" | "e2ee_device_removed" | "e2ee_suspicious" | "e2ee_rejoined" | "e2ee_verification_changed" | "e2ee_account_key_changed"
    )
}

/// The text of such a line.
pub fn line_text(msg: &Message) -> String {
    let name = if msg.author_name.is_empty() { tr("chat.unknownUser", "Unknown user", &[]) } else { msg.author_name.clone() };
    let with = |key: &str, english: &str| tr(key, english, &[("name", &name)]);
    match msg.kind.as_str() {
        "e2ee_device_added" => with("e2ee.line.deviceAdded", "{name} added a device to this conversation"),
        "e2ee_device_removed" => with("e2ee.line.deviceRemoved", "A device of {name} left this conversation"),
        "e2ee_suspicious" => with("e2ee.line.suspicious", "A device that should not be here was removed ({name}). Check with them."),
        "e2ee_rejoined" => tr("e2ee.line.rejoined", "This device joined the encrypted conversation again", &[]),
        "e2ee_verification_changed" => {
            with("e2ee.line.verificationChanged", "The safety number with {name} changed: their devices are not the ones you compared")
        }
        "e2ee_account_key_changed" => {
            with("e2ee.line.accountKeyChanged", "The key that confirms {name}'s devices changed or was removed. Check with them.")
        }
        _ => String::new(),
    }
}

fn conversation(store: &Store, conversation_id: &str) -> Option<Conversation> {
    store.dms().into_iter().find(|c| c.id == conversation_id)
}

/// Whether the conversation is end-to-end encrypted, as far as the app knows: the server
/// lists it so, or this device knows it is (`Store::known_encrypted`). The second is what
/// keeps a server from getting plain text by listing an encrypted conversation as a plain
/// one, or by leaving it out of the list.
pub fn is_encrypted(store: &Store, conversation_id: &str) -> bool {
    store.known_encrypted(conversation_id).is_some() || conversation(store, conversation_id).is_some_and(|c| c.e2ee.is_some())
}

/// What the device's store holds of encrypted conversations goes to the app, when the
/// store opens: before and whatever the engine does, since the server can make that fail.
fn recall_encrypted(store: &Store, vault: &super::vault::Vault) {
    match vault.encrypted_conversations() {
        Ok(known) => {
            for (id, protocol, generation) in known {
                store.learn_encrypted(&id, &crate::models::ConversationE2ee { protocol, generation });
            }
        }
        Err(e) => tracing::warn!("e2ee: which conversations are encrypted could not be read: {e}"),
    }
}

/// The conversations the server lists as encrypted are written down, so the device
/// still knows after a restart (with `engine` open: without one nothing is kept).
fn remember_encrypted(store: &Store, engine: &Engine, conversations: &[Conversation]) {
    for conv in conversations {
        let Some(e2ee) = &conv.e2ee else { continue };
        if store.learn_encrypted(&conv.id, e2ee) {
            if let Err(e) = engine.store().remember_encrypted(&conv.id, &e2ee.protocol, e2ee.generation) {
                tracing::warn!("e2ee: {} could not be kept as encrypted: {e}", conv.id);
            }
        }
    }
}

/// Something someone wrote, as opposed to a line about the conversation.
fn written(msg: &Message) -> bool {
    !msg.deleted && (msg.kind.is_empty() || msg.kind == "user")
}

/// A written message that came as plain text is not shown as part of an encrypted
/// conversation (docs/e2ee.md, "No silent downgrade"): what it says would look like the
/// other person's words, and only the server vouches for it. A note takes its place.
fn refuse_plain(msg: &mut Message) {
    msg.content = tr(
        "e2ee.plainRefused",
        "This message arrived without end-to-end encryption, in an encrypted conversation. It is not shown.",
        &[],
    );
    msg.attachments.clear();
    msg.embeds.clear();
    msg.undecrypted = true;
}

/// A message that just arrived for a conversation: when the conversation is encrypted and
/// the message is not, it is refused ([`refuse_plain`]). The server refuses plain text in
/// an encrypted conversation too, so an honest one never sends this.
pub fn hold_plain(store: &Store, conversation_id: &str, msg: &mut Message) {
    if !msg.encrypted && written(msg) && is_encrypted(store, conversation_id) {
        tracing::warn!("e2ee: a plain message arrived in the encrypted conversation {conversation_id}; not shown");
        refuse_plain(msg);
    }
}

/// Whether the server may change the text or the link previews of the message `message_id`
/// of this chat: never those of an encrypted one, whose edits come through the
/// conversation's sequence, from its author's device.
pub fn server_may_edit(store: &Store, key: &str, message_id: &str) -> bool {
    !store.messages(key).iter().any(|m| m.id == message_id && m.encrypted)
}

/// Opens this account's device when the session starts. A failure is not the end of the
/// session: the app works, and says so in encrypted conversations.
pub async fn open(store: &Arc<Store>, api: &ApiClient, user_id: &str) {
    let user = user_id.to_string();
    let vault = tokio::task::spawn_blocking(move || -> anyhow::Result<super::vault::Vault> {
        let key = crate::secrets::e2ee_store_key(&user)?;
        super::vault::Vault::open(&crate::config::e2ee_store_path(&user)?, &key)
    })
    .await;
    let vault = match vault {
        Ok(Ok(vault)) => Some(vault),
        Ok(Err(e)) => {
            tracing::warn!("e2ee: the store did not open: {e}");
            None
        }
        Err(e) => {
            tracing::warn!("e2ee: {e}");
            None
        }
    };
    open_with(store, vault, |vault| super::open(api, vault, user_id)).await;
}

/// The part of [`open`] after the store: `opened` opens the engine on it (a test passes
/// a fake one).
async fn open_with<F, Fut>(store: &Arc<Store>, vault: Option<super::vault::Vault>, opened: F)
where
    F: FnOnce(super::vault::Vault) -> Fut,
    Fut: std::future::Future<Output = Result<Engine, E2eeError>>,
{
    let engine = match vault {
        Some(vault) => {
            // Without an engine these conversations still count as encrypted, so what is
            // typed in them is refused (`unavailable`) rather than sent in plain text.
            recall_encrypted(store, &vault);
            match opened(vault).await {
                Ok(engine) => Some(engine),
                // A server from before end-to-end encryption: nothing to open.
                Err(E2eeError::Server(Refusal::Unsupported)) => None,
                Err(e) => {
                    tracing::warn!("e2ee: the device did not open: {e}");
                    None
                }
            }
        }
        None => None,
    };
    store.set_e2ee_ready(engine.is_some());
    *store.e2ee().lock().await = engine;
}

/// Signing out: leaves the groups, stops being a device, erases the store and its key.
pub async fn sign_out(store: &Arc<Store>, api: &ApiClient) {
    let engine = store.e2ee().lock().await.take();
    store.set_e2ee_ready(false);
    store.forget_encrypted();
    if let Some(engine) = engine {
        if let Err(e) = engine.sign_out(&server(api)).await {
            tracing::warn!("e2ee: signing out: {e}");
        }
    }
    if let Some(me) = store.me() {
        let user = me.id;
        let _ = tokio::task::spawn_blocking(move || {
            crate::secrets::clear_e2ee_store_key(&user);
            if let Ok(path) = crate::config::e2ee_store_path(&user) {
                for suffix in ["", "-wal", "-shm"] {
                    let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
                }
            }
        })
        .await;
    }
}

// -- showing ------------------------------------------------------------------------------

/// What an encrypted message shows when this device has no text for it.
fn placeholder(stored: Option<&StoredMessage>) -> String {
    match stored.map(|m| &m.body) {
        Some(Body::Unsupported { .. }) => {
            tr("e2ee.unsupported", "This message was sent by a newer version of Dissonance. Update the app to see it.", &[])
        }
        Some(_) => tr("e2ee.unreadable", "This message could not be decrypted on this device.", &[]),
        // Never read by this device: it was sent before it joined.
        None => tr("e2ee.beforeJoin", "This message was sent before this device joined the encrypted conversation.", &[]),
    }
}

/// Puts into an encrypted message what this device decrypted of it.
fn fill(msg: &mut Message, stored: Option<&StoredMessage>) {
    if !msg.encrypted || msg.deleted {
        return;
    }
    // The server's link previews and picture links are its own words, not the sender's
    // (docs/e2ee.md): none under an encrypted message.
    msg.embeds.clear();
    msg.images.clear();
    match stored.map(|m| &m.body) {
        Some(Body::Text { text, attachments, .. }) => {
            msg.content = text.clone();
            msg.undecrypted = false;
            msg.attachments = files(&msg.attachments, attachments);
        }
        _ => {
            msg.content = placeholder(stored);
            msg.undecrypted = true;
            // What the server lists are encrypted bytes nobody here can open.
            msg.attachments.clear();
        }
    }
}

/// The files of an encrypted message, as the app shows them: name, type and size from the
/// envelope, with the key and hash that open them (docs/e2ee.md §7).
///
/// Where each is downloaded from is the server's attachment at the same place in the list
/// (with signed links on it is a private path, not the one in the envelope); the envelope's
/// path otherwise. Either way it is a file of this server, and the hash says whether what
/// comes back is the file the message refers to.
fn files(served: &[Attachment], kept: &[StoredAttachment]) -> Vec<Attachment> {
    kept.iter()
        .enumerate()
        .filter_map(|(i, file)| {
            let sealed = SealedFile { key: file.key.as_slice().try_into().ok()?, sha256: file.sha256.as_slice().try_into().ok()? };
            let served = served.get(i).filter(|s| s.url.starts_with("/uploads/"));
            Some(Attachment {
                id: served.and_then(|s| s.id.clone()),
                url: served.map_or_else(|| file.url.clone(), |s| s.url.clone()),
                filename: Some(file.name.clone()),
                size: Some(file.size),
                content_type: Some(file.content_type.clone()),
                width: file.width.map(u64::from),
                height: file.height.map(u64::from),
                sealed: Some(sealed),
                ..Default::default()
            })
        })
        .collect()
}

fn notice_line(conv: Option<&Conversation>, notice: &Notice, n: usize, at: Option<String>) -> Message {
    let (kind, user, device, problem) = match &notice.kind {
        NoticeKind::DeviceAdded { user, device, .. } => ("e2ee_device_added", user.as_str(), device.as_str(), ""),
        NoticeKind::DeviceRemoved { user, device, .. } => ("e2ee_device_removed", user.as_str(), device.as_str(), ""),
        NoticeKind::Suspicious { user, device, problem } => ("e2ee_suspicious", user.as_str(), device.as_str(), problem.as_str()),
        NoticeKind::Rejoined => ("e2ee_rejoined", "", "", ""),
        NoticeKind::VerificationChanged { user } => ("e2ee_verification_changed", user.as_str(), "", ""),
        NoticeKind::AccountKeyChanged { user } => ("e2ee_account_key_changed", user.as_str(), "", ""),
    };
    // The engine names people as the conversation does; the app shows its own accounts.
    let member = member_named(conv, user);
    let name = member.map(|m| m.display_name.clone()).unwrap_or_default();
    Message {
        id: format!("e2ee-notice:{}:{}:{n}", notice.conversation_id, notice.seq),
        conversation_id: Some(notice.conversation_id.clone()),
        author_id: member.map_or_else(|| user.to_string(), |m| m.id.clone()),
        author_name: name,
        kind: kind.to_string(),
        meta: serde_json::json!({ "device": device, "problem": problem }),
        inserted_at: at,
        ..Default::default()
    }
}

/// The member a person of the engine's is: across instances it names them as the
/// conversation does (`person`, docs/federation.md 9.3), else by their account id.
fn member_named<'a>(conv: Option<&'a Conversation>, person: &str) -> Option<&'a crate::models::DmUser> {
    let members = &conv?.members;
    members.iter().find(|m| m.person.as_deref() == Some(person)).or_else(|| members.iter().find(|m| m.person.is_none() && m.id == person))
}

/// How the conversation names one of its members, for the engine.
fn person_of(conv: Option<&Conversation>, user_id: &str) -> String {
    conv.and_then(|c| c.members.iter().find(|m| m.id == user_id)).and_then(|m| m.person.clone()).unwrap_or_else(|| user_id.to_string())
}

/// A conversation with someone of another instance is encrypted from its first message
/// (docs/federation.md 9.1): the app of one of its hub's people turns it on by itself, and
/// the others wait for it. True when it is encrypted now.
pub async fn ensure_encrypted(store: &Arc<Store>, api: &ApiClient, conversation_id: &str) -> bool {
    if is_encrypted(store, conversation_id) {
        return true;
    }
    match conversation(store, conversation_id) {
        Some(c) if c.e2ee_required && c.hub.is_none() => {}
        _ => return false,
    }
    if enable(store, api, conversation_id, false).await.is_err() {
        return false;
    }
    if let Ok(mut dms) = api.dm_list().await {
        show_previews(store, &mut dms).await;
        store.set_dms(dms);
    }
    is_encrypted(store, conversation_id)
}

/// Encrypted from the start, and not yet: messages wait (docs/federation.md 9.1).
pub fn waiting_for_encryption(store: &Store, conversation_id: &str) -> bool {
    !is_encrypted(store, conversation_id) && conversation(store, conversation_id).is_some_and(|c| c.e2ee_required)
}

/// A page of a conversation's history, as loaded from the server: fills in the text of
/// its encrypted messages and puts the lines about the group where they happened.
pub async fn show(store: &Arc<Store>, conversation_id: &str, messages: &mut Vec<Message>, latest: bool) {
    if !messages.iter().any(|m| m.encrypted) && !is_encrypted(store, conversation_id) {
        return;
    }
    let guard = store.e2ee().lock().await;
    let (stored, notices) = match guard.as_ref() {
        Some(engine) => (
            engine.store().messages(conversation_id).unwrap_or_default(),
            engine.store().notices(conversation_id).unwrap_or_default(),
        ),
        None => (Vec::new(), Vec::new()),
    };
    drop(guard);
    let by_id: HashMap<&str, &StoredMessage> = stored.iter().map(|m| (m.message_id.as_str(), m)).collect();
    let locked = locked_here(store);
    for msg in messages.iter_mut() {
        let kept = by_id.get(msg.id.as_str()).copied();
        fill(msg, kept);
        if locked && kept.is_none() && msg.undecrypted {
            msg.content = locked_note();
        }
    }
    hold_plain_after_encrypted(messages);
    if notices.is_empty() {
        return;
    }

    // A line goes after the last message that came before it in the conversation's
    // sequence, never first in the list (the list's first id is what "load older" asks
    // from), and those older than this page are left for the page they belong to.
    let conv = conversation(store, conversation_id);
    let seq_of = |m: &Message| by_id.get(m.id.as_str()).map(|s| s.seq);
    let Some(first) = messages.iter().find_map(seq_of) else { return };
    let mut pending = notices.iter().enumerate().filter(|(_, n)| n.seq > first).peekable();
    let mut out: Vec<Message> = Vec::with_capacity(messages.len() + notices.len());
    for msg in messages.drain(..) {
        if let Some(seq) = seq_of(&msg) {
            while let Some((n, notice)) = pending.next_if(|(_, notice)| notice.seq < seq) {
                if !out.is_empty() {
                    out.push(notice_line(conv.as_ref(), notice, n, msg.inserted_at.clone()));
                }
            }
        }
        out.push(msg);
    }
    if latest {
        let at = out.last().and_then(|m| m.inserted_at.clone());
        for (n, notice) in pending {
            out.push(notice_line(conv.as_ref(), notice, n, at.clone()));
        }
    }
    *messages = out;
}

/// In a page of history (oldest first): what was written in plain text before the
/// conversation was encrypted stays as it is, and anything written in plain text after an
/// encrypted message is refused ([`refuse_plain`]). Encryption is never turned off, so
/// nothing honest is there.
fn hold_plain_after_encrypted(messages: &mut [Message]) {
    let mut encrypted_before = false;
    for msg in messages.iter_mut() {
        if msg.encrypted {
            encrypted_before = true;
        } else if encrypted_before && written(msg) {
            refuse_plain(msg);
        }
    }
}

/// Messages of a conversation as `engine` has them: their text and files filled in. For a
/// test that holds its own engine (the app goes through `show`).
pub fn show_with(engine: &Engine, conversation_id: &str, messages: &mut [Message]) {
    let stored = engine.store().messages(conversation_id).unwrap_or_default();
    for msg in messages.iter_mut() {
        fill(msg, stored.iter().find(|s| s.message_id == msg.id));
    }
}

/// One message that just arrived (`new_message`, `new_dm`).
pub async fn show_one(store: &Arc<Store>, msg: &mut Message) {
    if !msg.encrypted {
        return;
    }
    let guard = store.e2ee().lock().await;
    let stored = guard.as_ref().and_then(|engine| engine.store().message(&msg.id).ok().flatten());
    drop(guard);
    fill(msg, stored.as_ref());
    if stored.is_none() && msg.undecrypted && locked_here(store) {
        msg.content = locked_note();
    }
}

/// The account has a backup this device has not opened: it is kept out of the account's
/// encrypted conversations until the recovery key is typed (docs/e2ee.md §15).
fn locked_here(store: &Store) -> bool {
    store.backup().status.is_some_and(|s| s.state == super::BackupState::Locked)
}

fn locked_note() -> String {
    tr("e2ee.lockedHere", "Open your backup with your recovery key to read encrypted messages on this device.", &[])
}

/// What the conversation list shows for an encrypted conversation's last message: its
/// text if this device has it, a neutral line otherwise.
pub async fn show_previews(store: &Arc<Store>, conversations: &mut [Conversation]) {
    let guard = store.e2ee().lock().await;
    if let Some(engine) = guard.as_ref() {
        remember_encrypted(store, engine, conversations);
    }
    for conv in conversations.iter_mut() {
        let Some(last) = conv.last_message.as_mut().filter(|l| l.encrypted) else { continue };
        let stored = guard.as_ref().and_then(|engine| engine.store().message(&last.id).ok().flatten());
        last.content = match stored.map(|m| m.body) {
            Some(Body::Text { text, .. }) => text,
            _ => tr("e2ee.preview", "Encrypted message", &[]),
        };
    }
}

// -- what changed -------------------------------------------------------------------------

/// Shows in the open conversation what the engine read: an edit replaces a message's
/// text, a notice becomes a line. (A new message is shown when its `new_message` arrives.)
fn apply(store: &Arc<Store>, conversation_id: &str, updates: &[Update]) {
    let key = format!("dm:{conversation_id}");
    let shown = store.messages(&key);
    let conv = conversation(store, conversation_id);
    for (n, update) in updates.iter().enumerate() {
        match update {
            Update::Message(stored) => {
                let Some(current) = shown.iter().find(|m| m.id == stored.message_id) else { continue };
                if let Body::Text { text, edited, .. } = &stored.body {
                    let edited_at = if *edited {
                        current.edited_at.clone().or_else(|| Some(chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S").to_string()))
                    } else {
                        current.edited_at.clone()
                    };
                    if current.content != *text || current.edited_at != edited_at {
                        store.edit_message(&key, &stored.message_id, text.clone(), edited_at, Default::default());
                    }
                }
            }
            Update::Notice(notice) => {
                // Only where the conversation is on screen (or was loaded): the rest
                // finds the line when it is opened.
                if !shown.is_empty() {
                    let at = Some(chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S").to_string());
                    store.push_message(&key, notice_line(conv.as_ref(), notice, 1_000_000 + n, at));
                }
            }
        }
    }
}

/// Catches up with an encrypted conversation: before loading it (`opening`, which also
/// checks its devices against the server's list), when something arrived for it while it
/// was closed, or when a welcome waits.
pub async fn catch_up(store: &Arc<Store>, api: &ApiClient, conversation_id: &str, opening: bool) {
    let mut guard = store.e2ee().lock().await;
    let Some(engine) = guard.as_mut() else { return };
    let result = if opening { engine.check(&server(api), conversation_id).await } else { engine.sync(&server(api), conversation_id).await };
    match result {
        Ok(updates) => {
            drop(guard);
            apply(store, conversation_id, &updates);
        }
        Err(E2eeError::NotSigned) => tracing::debug!("e2ee: {conversation_id}: this device is not signed by the account key yet"),
        Err(e) => tracing::warn!("e2ee: catching up with {conversation_id}: {e}"),
    }
}

/// An item of the conversation's sequence arrived on the socket (`e2ee_event`).
pub async fn on_event(store: &Arc<Store>, api: &ApiClient, conversation_id: &str, payload: &serde_json::Value) {
    let Some(event) = dissonance_e2ee::rest::event(payload) else {
        tracing::debug!("e2ee: an event this app cannot read");
        return;
    };
    let mut guard = store.e2ee().lock().await;
    let Some(engine) = guard.as_mut() else { return };
    match engine.ingest(&server(api), conversation_id, &event).await {
        Ok(updates) => {
            drop(guard);
            apply(store, conversation_id, &updates);
        }
        Err(e) => tracing::warn!("e2ee: an event of {conversation_id}: {e}"),
    }
}

// -- sending ------------------------------------------------------------------------------

/// Why something could not be done, in words for a toast.
pub fn explain(store: &Store, conversation_id: &str, error: &E2eeError) -> String {
    match error {
        E2eeError::MembersWithoutDevices(users) => {
            let conv = conversation(store, conversation_id);
            let names: Vec<String> = users
                .iter()
                .map(|id| {
                    conv.as_ref()
                        .and_then(|c| c.members.iter().find(|m| &m.id == id))
                        .map(|m| m.display_name.clone())
                        .unwrap_or_else(|| tr("chat.unknownUser", "Unknown user", &[]))
                })
                .collect();
            tr(
                "e2ee.error.membersWithoutDevices",
                "Encryption can't be turned on yet: {names} must open a version of Dissonance that supports it first.",
                &[("names", &names.join(", "))],
            )
        }
        E2eeError::NobodyToAdd => tr("e2ee.error.nobodyToAdd", "Encryption can't be turned on right now. Try again in a moment.", &[]),
        // The account has an account key and this device is not signed by it (docs/e2ee.md §15).
        E2eeError::NotSigned => tr("e2ee.error.notSigned", "Open your backup with your recovery key first: this device isn't signed by your account yet.", &[]),
        // What the server answered, in its words.
        E2eeError::Server(Refusal::Other(message)) => crate::text::server_error(message),
        _ => tr("e2ee.error.generic", "Something went wrong with this conversation's encryption. Try again.", &[]),
    }
}

fn unavailable() -> String {
    tr("e2ee.error.unavailable", "End-to-end encryption isn't available on this device right now.", &[])
}

/// Sends a message to an encrypted conversation: its text, and the files already sealed
/// and uploaded (`seal_and_upload`). The message as the server keeps it, with the text
/// and the files filled in for showing.
pub async fn send(
    store: &Arc<Store>,
    api: &ApiClient,
    conversation_id: &str,
    text: &str,
    attachments: Vec<dissonance_e2ee::Attachment>,
    reply_to: Option<&str>,
) -> Result<Message, String> {
    let envelope = Envelope::Text { text: text.to_string(), attachments };
    let mut guard = store.e2ee().lock().await;
    let engine = guard.as_mut().ok_or_else(unavailable)?;
    let sent = engine.send(&server(api), conversation_id, &envelope, reply_to).await.map_err(|e| explain(store, conversation_id, &e))?;
    drop(guard);
    apply(store, conversation_id, &sent.updates);
    let mut message: Message = sent
        .event
        .message
        .and_then(|m| serde_json::from_value(m).ok())
        .ok_or_else(|| tr("e2ee.error.generic", "Something went wrong with this conversation's encryption. Try again.", &[]))?;
    let kept = match &envelope {
        Envelope::Text { attachments, .. } => attachments.iter().map(stored_attachment).collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    message.content = text.to_string();
    message.undecrypted = false;
    message.attachments = files(&message.attachments, &kept);
    Ok(message)
}

fn stored_attachment(a: &dissonance_e2ee::Attachment) -> StoredAttachment {
    StoredAttachment {
        url: a.url.clone(),
        key: a.key.to_vec(),
        sha256: a.sha256.to_vec(),
        name: a.name.clone(),
        content_type: a.content_type.clone(),
        size: a.size,
        width: a.width,
        height: a.height,
    }
}

/// Why a file could not go out with an encrypted message.
pub enum UploadError {
    /// The server refused or could not be reached (`file`: the file's name).
    Api(crate::api::ApiError, String),
    Other(String),
}

/// Encrypts each file with a key of its own and uploads the encrypted bytes, in order
/// (docs/e2ee.md §7). What the message carries for each: where it is, its key and hash,
/// and its name, type and size, which the server never sees.
pub async fn seal_and_upload(api: &ApiClient, files: &[(String, Vec<u8>, Option<String>)]) -> Result<Vec<dissonance_e2ee::Attachment>, UploadError> {
    let mut out = Vec::with_capacity(files.len());
    for (name, bytes, content_type) in files {
        let mut sealed = dissonance_e2ee::attachment::seal(bytes).map_err(|e| UploadError::Other(e.to_string()))?;
        let upload = std::mem::take(&mut sealed.bytes);
        let up = api.upload_file("file.bin".into(), Some("application/octet-stream"), upload).await.map_err(|e| UploadError::Api(e, name.clone()))?;
        // The envelope takes a name of at most 255 characters, none of them a control one.
        let name: String = name.chars().filter(|c| !c.is_control()).take(255).collect();
        out.push(dissonance_e2ee::Attachment {
            url: up.url,
            key: sealed.key,
            sha256: sealed.sha256,
            name: if name.is_empty() { "file".into() } else { name },
            content_type: content_type.clone().filter(|t| !t.is_empty() && t.is_ascii() && t.len() <= 255).unwrap_or_else(|| "application/octet-stream".into()),
            size: bytes.len() as u64,
            width: None,
            height: None,
        });
    }
    Ok(out)
}

/// Downloads a file of an encrypted message (`url`, absolute) and decrypts it. Refuses
/// anything that is not the file its message refers to.
pub async fn open_file(url: &str, file: &SealedFile) -> Result<Arc<[u8]>, String> {
    let sealed = crate::player::fetch(url).await.map_err(|e| e.to_string())?;
    dissonance_e2ee::attachment::open(&sealed, &file.key, &file.sha256).map(Arc::from).map_err(|e| e.to_string())
}

/// Edits one of this account's messages in an encrypted conversation.
pub async fn edit(store: &Arc<Store>, api: &ApiClient, conversation_id: &str, message_id: &str, text: &str) -> Result<(), String> {
    let mut guard = store.e2ee().lock().await;
    let engine = guard.as_mut().ok_or_else(unavailable)?;
    let envelope = Envelope::Edit { target: message_id.to_string(), text: text.to_string() };
    let sent = engine.send(&server(api), conversation_id, &envelope, None).await.map_err(|e| explain(store, conversation_id, &e))?;
    drop(guard);
    apply(store, conversation_id, &sent.updates);
    Ok(())
}

/// The safety numbers of a conversation with each other person in it, and whether this
/// account verified them (docs/e2ee.md §6). Catches up first, and compares the group with
/// the server's device list (a device that left is removed), so the number is of the
/// devices that are really there.
pub async fn safety_numbers(store: &Arc<Store>, api: &ApiClient, conversation_id: &str) {
    let me = store.me().map(|m| m.id).unwrap_or_default();
    let conv = conversation(store, conversation_id);
    let others: Vec<String> = conv.as_ref().map(|c| c.members.iter().map(|m| m.id.clone()).filter(|id| *id != me).collect()).unwrap_or_default();
    let mut guard = store.e2ee().lock().await;
    let Some(engine) = guard.as_mut() else { return };
    let updates = engine.check(&server(api), conversation_id).await.unwrap_or_default();
    let mut entries = Vec::with_capacity(others.len());
    for user in others {
        // The engine knows them as the conversation names them.
        let person = person_of(conv.as_ref(), &user);
        let digits = engine.safety_number(conversation_id, &person).await.ok().map(|n| n.digits);
        let trust = engine.trust(conversation_id, &person).await.unwrap_or(super::Trust::Unverified);
        let account = engine.has_account_key(&person).await.unwrap_or(false);
        entries.push(crate::store::SafetyEntry { user, digits, trust, account });
    }
    drop(guard);
    apply(store, conversation_id, &updates);
    store.set_safety_numbers(conversation_id, entries);
}

/// The person compared the safety number with `user` and it matched (`verified`), or takes
/// that back. Then the numbers are loaded again.
pub async fn verify(store: &Arc<Store>, api: &ApiClient, conversation_id: &str, user: &str, verified: bool) -> Result<(), String> {
    {
        let person = person_of(conversation(store, conversation_id).as_ref(), user);
        let mut guard = store.e2ee().lock().await;
        let engine = guard.as_mut().ok_or_else(unavailable)?;
        let done = if verified { engine.verify(conversation_id, &person).await } else { engine.unverify(&person).await };
        done.map_err(|e| explain(store, conversation_id, &e))?;
    }
    safety_numbers(store, api, conversation_id).await;
    Ok(())
}

/// The key of a call in an encrypted conversation (docs/e2ee.md §16), after catching up so
/// it is the epoch the others are in. In words for the person when there is none.
pub async fn call_key(store: &Arc<Store>, api: &ApiClient, conversation_id: &str) -> Result<dissonance_e2ee::engine::CallKey, String> {
    let mut guard = store.e2ee().lock().await;
    let engine = guard.as_mut().ok_or_else(unavailable)?;
    let updates = engine.sync(&server(api), conversation_id).await;
    let key = match updates {
        Err(E2eeError::NotSigned) => Err(E2eeError::NotSigned),
        _ => engine.call_key(conversation_id).await,
    };
    drop(guard);
    key.map_err(|e| match e {
        E2eeError::NotSigned => explain(store, conversation_id, &e),
        _ => tr("e2ee.call.noKey", "This call is end-to-end encrypted, and this device has no key for it yet. Try again in a moment.", &[]),
    })
}

/// Turns end-to-end encryption on in a conversation (`reset`: starts a new group).
pub async fn enable(store: &Arc<Store>, api: &ApiClient, conversation_id: &str, reset: bool) -> Result<(), String> {
    let mut guard = store.e2ee().lock().await;
    let engine = guard.as_mut().ok_or_else(unavailable)?;
    let updates = engine.enable(&server(api), conversation_id, reset).await.map_err(|e| explain(store, conversation_id, &e))?;
    drop(guard);
    apply(store, conversation_id, &updates);
    Ok(())
}

// -- the backup (docs/e2ee.md §15) --------------------------------------------------------

/// What a failed backup call says to the person.
pub fn backup_error(error: &E2eeError) -> String {
    match error {
        E2eeError::WrongRecoveryKey => tr("e2ee.backup.wrongKey", "This recovery key doesn't open the backup. Check it and try again.", &[]),
        E2eeError::BackupExists => tr("e2ee.backup.error.exists", "Your account already has a backup. Open it with your recovery key.", &[]),
        E2eeError::NoBackup | E2eeError::Server(Refusal::NoBackup) => tr("e2ee.backup.error.noBackup", "Your account no longer has a backup.", &[]),
        E2eeError::Server(Refusal::BackupFull) => tr("e2ee.backup.error.full", "The backup is full. Ask whoever runs the server for more room.", &[]),
        _ => tr("e2ee.backup.error.generic", "Something went wrong with the backup. Try again.", &[]),
    }
}

/// Asks the engine where the backup stands, and keeps the answer for the screens.
pub async fn backup_status(store: &Arc<Store>, api: &ApiClient) {
    let mut guard = store.e2ee().lock().await;
    let Some(engine) = guard.as_mut() else { return };
    let status = engine.backup_status(&server(api)).await;
    drop(guard);
    match status {
        Ok(status) => store.update_backup(|b| b.status = Some(status)),
        Err(e) => tracing::debug!("e2ee: the backup's status: {e}"),
    }
}

/// Uploads what is queued for the backup, a few batches at a time, letting everything
/// else take its turn with the engine in between. Stops at the first failure: the engine
/// tries again after its next read or send.
pub async fn drain_backup(store: &Arc<Store>, api: &ApiClient) {
    loop {
        let mut guard = store.e2ee().lock().await;
        let Some(engine) = guard.as_mut() else { return };
        let left = engine.back_up(&server(api)).await;
        drop(guard);
        match left {
            Ok(0) => break,
            Ok(_) => tokio::task::yield_now().await,
            Err(e) => {
                tracing::debug!("e2ee: uploading to the backup: {e}");
                break;
            }
        }
    }
    backup_status(store, api).await;
}

/// One of the backup's actions, with the screens told it is running and how it ended.
async fn backup_action<T>(
    store: &Arc<Store>,
    api: &ApiClient,
    work: impl AsyncFnOnce(&mut Engine) -> Result<T, E2eeError>,
) -> Option<T> {
    store.update_backup(|b| {
        b.busy = true;
        b.error = None;
    });
    let mut guard = store.e2ee().lock().await;
    let result = match guard.as_mut() {
        Some(engine) => work(engine).await.map_err(|e| backup_error(&e)),
        None => Err(unavailable()),
    };
    drop(guard);
    store.update_backup(|b| b.busy = false);
    backup_status(store, api).await;
    match result {
        Ok(value) => Some(value),
        Err(message) => {
            store.update_backup(|b| b.error = Some(message));
            None
        }
    }
}

/// Turns the backup on: the recovery key goes to the screens, to show once.
pub async fn enable_backup(store: &Arc<Store>, api: &ApiClient) {
    let server = server(api);
    if let Some(key) = backup_action(store, api, async |engine| engine.enable_backup(&server).await).await {
        store.update_backup(|b| b.recovery_key = Some((key.to_text(), false)));
        drain_backup(store, api).await;
    }
}

/// A new recovery key; the old one stops working.
pub async fn new_recovery_key(store: &Arc<Store>, api: &ApiClient) {
    let server = server(api);
    if let Some(key) = backup_action(store, api, async |engine| engine.new_recovery_key(&server).await).await {
        store.update_backup(|b| b.recovery_key = Some((key.to_text(), true)));
    }
}

/// Opens the account's backup with the key the person typed, and shows at once what came
/// back in the conversations that are loaded.
pub async fn open_backup(store: &Arc<Store>, api: &ApiClient, recovery_key: &str) {
    let server = server(api);
    let Some(restored) = backup_action(store, api, async |engine| engine.open_backup(&server, recovery_key).await).await else { return };
    let mut by_conversation: HashMap<&str, Vec<&StoredMessage>> = HashMap::new();
    for message in &restored {
        by_conversation.entry(message.conversation_id.as_str()).or_default().push(message);
    }
    for (conversation_id, messages) in by_conversation {
        let key = format!("dm:{conversation_id}");
        let mut shown: Vec<Message> = store.messages(&key).as_ref().clone();
        let mut changed = false;
        for msg in shown.iter_mut() {
            if let Some(stored) = messages.iter().find(|s| s.message_id == msg.id) {
                fill(msg, Some(stored));
                changed = true;
            }
        }
        if changed {
            store.set_messages(&key, shown, store.has_more(&key));
        }
    }
    let count = restored.len().to_string();
    store.emit(crate::CoreEvent::Toast { message: tr("e2ee.backup.restored", "Messages restored: {count}.", &[("count", &count)]) });
    drain_backup(store, api).await;
}

/// Turns the backup off for the account: the server deletes it.
pub async fn disable_backup(store: &Arc<Store>, api: &ApiClient) {
    let server = server(api);
    if backup_action(store, api, async |engine| engine.disable_backup(&server).await).await.is_some() {
        store.emit(crate::CoreEvent::Toast { message: tr("e2ee.backup.turnedOff", "Backup turned off.", &[]) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encrypted(id: &str) -> Message {
        Message { id: id.into(), content: "Mensagem criptografada. Atualize o Dissonance para ler.".into(), encrypted: true, ..Default::default() }
    }

    fn stored(id: &str, body: Body) -> StoredMessage {
        StoredMessage { message_id: id.into(), conversation_id: "c".into(), seq: 1, author: "ana".into(), body }
    }

    fn plain(id: &str, text: &str) -> Message {
        Message { id: id.into(), content: text.into(), kind: "user".into(), ..Default::default() }
    }

    fn listed(id: &str, e2ee: Option<u32>) -> Conversation {
        Conversation {
            id: id.into(),
            e2ee: e2ee.map(|generation| crate::models::ConversationE2ee { protocol: "mls1".into(), generation }),
            ..Default::default()
        }
    }

    fn a_store() -> Store {
        Store::new(std::sync::mpsc::channel().0, false, false)
    }

    #[test]
    fn a_conversation_this_device_knows_as_encrypted_stays_encrypted() {
        let store = a_store();
        store.set_dms(vec![listed("c1", Some(0)), listed("c2", None)]);
        assert!(is_encrypted(&store, "c1"));
        assert!(!is_encrypted(&store, "c2"));

        // The server lists it as a plain conversation now, or adds it again as one: here
        // it is still encrypted, for the screen and for what decides how to send.
        store.set_dms(vec![listed("c1", None), listed("c2", None)]);
        assert!(is_encrypted(&store, "c1"));
        assert_eq!(store.dms()[0].e2ee.as_ref().map(|e| e.protocol.as_str()), Some("mls1"));
        store.add_or_update_dm(listed("c1", None));
        assert!(store.dms()[0].e2ee.is_some());
        // Left out of the list altogether: the same.
        store.set_dms(vec![listed("c2", None)]);
        assert!(is_encrypted(&store, "c1"));
        assert!(!is_encrypted(&store, "c2"));

        // The group made again is learned; an older group is not put back.
        store.set_dms(vec![listed("c1", Some(2))]);
        store.set_dms(vec![listed("c1", Some(1))]);
        assert_eq!(store.known_encrypted("c1").map(|e| e.generation), Some(2));

        // Signing out forgets: the next account's list is taken as it comes.
        store.forget_encrypted();
        store.set_dms(vec![listed("c1", None)]);
        assert!(!is_encrypted(&store, "c1"));
    }

    #[test]
    fn what_the_device_store_holds_is_known_when_it_opens_and_kept_when_listed() {
        let key = [7u8; 32];
        let vault = super::super::vault::Vault::in_memory(&key).unwrap();
        vault.remember_encrypted("kept", "mls1", 1).unwrap();
        assert_eq!(vault.encrypted_conversations().unwrap(), vec![("kept".to_string(), "mls1".to_string(), 1)]);
    }

    #[test]
    fn plain_text_is_not_shown_as_part_of_an_encrypted_conversation() {
        let store = a_store();
        store.set_dms(vec![listed("c1", Some(0)), listed("c2", None)]);

        // Arriving now, in the encrypted conversation: a note, not what it says.
        let mut msg = plain("m1", "manda a senha do banco");
        msg.attachments.push(Attachment::default());
        hold_plain(&store, "c1", &mut msg);
        assert!(msg.undecrypted && msg.attachments.is_empty());
        assert!(msg.content.contains("without end-to-end encryption"), "{}", msg.content);

        // In a conversation that is not encrypted, and for an encrypted message, a line
        // about the group or a deleted message: left alone.
        let mut elsewhere = plain("m2", "oi");
        hold_plain(&store, "c2", &mut elsewhere);
        assert_eq!((elsewhere.content.as_str(), elsewhere.undecrypted), ("oi", false));
        let mut theirs = Message { content: "até as 9".into(), ..encrypted("m3") };
        hold_plain(&store, "c1", &mut theirs);
        assert_eq!(theirs.content, "até as 9");
        let mut line = Message { kind: "member_added".into(), ..plain("m4", "") };
        hold_plain(&store, "c1", &mut line);
        assert!(!line.undecrypted);
        let mut gone = Message { deleted: true, ..plain("m5", "") };
        hold_plain(&store, "c1", &mut gone);
        assert!(!gone.undecrypted);

        // The same when the server stops listing the conversation as encrypted.
        store.set_dms(vec![listed("c1", None)]);
        let mut later = plain("m6", "pode mandar aqui mesmo");
        hold_plain(&store, "c1", &mut later);
        assert!(later.undecrypted);
    }

    #[test]
    fn in_history_plain_text_is_kept_only_from_before_the_encryption() {
        let mut page = vec![
            plain("old1", "antes de ligar a criptografia"),
            plain("old2", "isto também"),
            Message { content: "cifrada".into(), ..encrypted("e1") },
            plain("x1", "posta pelo servidor"),
            Message { kind: "renamed".into(), ..plain("line", "") },
            Message { content: "outra cifrada".into(), ..encrypted("e2") },
            plain("x2", "e mais esta"),
        ];
        hold_plain_after_encrypted(&mut page);
        let refused: Vec<&str> = page.iter().filter(|m| m.undecrypted).map(|m| m.id.as_str()).collect();
        assert_eq!(refused, ["x1", "x2"]);
        assert_eq!(page[0].content, "antes de ligar a criptografia");
        assert_eq!(page[2].content, "cifrada");
    }

    #[test]
    fn the_server_does_not_change_the_text_of_an_encrypted_message() {
        let store = a_store();
        store.set_messages("dm:c1", vec![Message { content: "até as 9".into(), ..encrypted("e1") }, plain("p1", "de antes")], false);
        assert!(!server_may_edit(&store, "dm:c1", "e1"));
        // A plain message from before the encryption is its author's to edit as always.
        assert!(server_may_edit(&store, "dm:c1", "p1"));
        assert!(server_may_edit(&store, "dm:c1", "not-loaded"));
    }

    #[test]
    fn an_encrypted_message_shows_what_this_device_decrypted() {
        let mut msg = encrypted("m1");
        fill(&mut msg, Some(&stored("m1", Body::Text { text: "até as 9".into(), attachments: vec![], edited: false })));
        assert_eq!((msg.content.as_str(), msg.undecrypted), ("até as 9", false));

        // Never the server's line for old apps: one that says what happened here.
        for (body, expected) in [
            (Some(Body::Unreadable), "could not be decrypted"),
            (Some(Body::Unsupported { version: 2, kind: "text".into() }), "newer version"),
            (None, "before this device joined"),
        ] {
            let mut msg = encrypted("m1");
            fill(&mut msg, body.map(|b| stored("m1", b)).as_ref());
            assert!(msg.content.contains(expected), "{}", msg.content);
            assert!(msg.undecrypted);
        }

        // A deleted message and one that was never encrypted are left alone.
        let mut deleted = Message { deleted: true, content: String::new(), ..encrypted("m2") };
        fill(&mut deleted, None);
        assert_eq!(deleted.content, "");
        let mut plain = Message { id: "m3".into(), content: "em claro".into(), ..Default::default() };
        fill(&mut plain, None);
        assert_eq!(plain.content, "em claro");
    }

    #[test]
    fn an_encrypted_message_shows_no_link_previews_from_the_server() {
        let mut msg = encrypted("e1");
        msg.embeds = vec![crate::models::LinkEmbed {
            url: "https://evil.example".into(),
            title: Some("x".into()),
            description: None,
            site_name: None,
            image: None,
        }];
        msg.images.insert("https://a".into(), "https://evil.example/i.png".into());
        fill(&mut msg, Some(&stored("e1", Body::Text { text: "oi".into(), attachments: vec![], edited: false })));
        assert!(msg.embeds.is_empty() && msg.images.is_empty(), "embeds={} images={}", msg.embeds.len(), msg.images.len());
    }

    #[test]
    fn an_encrypted_message_shows_its_files_from_the_envelope_and_downloads_them_from_the_server() {
        let kept = |n: u8| StoredAttachment {
            url: format!("/uploads/{n}.bin"),
            key: vec![n; 32],
            sha256: vec![n + 100; 32],
            name: format!("foto {n}.png"),
            content_type: "image/png".into(),
            size: 1000 + u64::from(n),
            width: Some(800),
            height: None,
        };
        // As the server serves it: the private, signed path, a neutral name and type.
        let served = |n: u8| Attachment {
            id: Some(format!("id{n}")),
            url: format!("/uploads/a/{n}.bin?e=1&s=x"),
            filename: Some("encrypted.bin".into()),
            content_type: Some("application/octet-stream".into()),
            ..Default::default()
        };
        let mut msg = Message { attachments: vec![served(1), served(2)], ..encrypted("m1") };
        let body = Body::Text { text: "olha".into(), attachments: vec![kept(1), kept(2)], edited: false };
        fill(&mut msg, Some(&stored("m1", body)));

        let shown: Vec<_> = msg.attachments.iter().map(|a| (a.url.as_str(), a.filename.as_deref(), a.content_type.as_deref(), a.size, a.width, a.height)).collect();
        assert_eq!(
            shown,
            [
                ("/uploads/a/1.bin?e=1&s=x", Some("foto 1.png"), Some("image/png"), Some(1001), Some(800), None),
                ("/uploads/a/2.bin?e=1&s=x", Some("foto 2.png"), Some("image/png"), Some(1002), Some(800), None),
            ]
        );
        assert_eq!(msg.attachments[0].sealed, Some(SealedFile { key: [1; 32], sha256: [101; 32] }));
        assert_eq!(msg.attachments[1].id.as_deref(), Some("id2"));
        // The key never shows in a log.
        assert!(!format!("{:?}", msg.attachments[0]).contains("[1, 1"));

        // Without the server's list, or with an address that is not one of its files, the
        // envelope's path is used.
        let mut msg = Message { attachments: vec![Attachment { url: "https://elsewhere.example/x".into(), ..served(1) }], ..encrypted("m1") };
        fill(&mut msg, Some(&stored("m1", Body::Text { text: String::new(), attachments: vec![kept(1), kept(2)], edited: false })));
        assert_eq!(msg.attachments.iter().map(|a| a.url.as_str()).collect::<Vec<_>>(), ["/uploads/1.bin", "/uploads/2.bin"]);

        // A file whose key or hash is not 32 bytes is not shown at all.
        let mut msg = Message { attachments: vec![served(1)], ..encrypted("m1") };
        fill(&mut msg, Some(&stored("m1", Body::Text { text: "x".into(), attachments: vec![StoredAttachment { key: vec![1; 3], ..kept(1) }], edited: false })));
        assert!(msg.attachments.is_empty());

        // A message this device cannot read shows none of the encrypted bytes as files.
        let mut msg = Message { attachments: vec![served(1)], ..encrypted("m1") };
        fill(&mut msg, None);
        assert!(msg.undecrypted && msg.attachments.is_empty());
    }

    #[test]
    fn a_notice_becomes_a_line_of_the_conversation() {
        let conv = Conversation {
            id: "c".into(),
            members: vec![crate::models::DmUser { id: "ana".into(), display_name: "Ana".into(), ..Default::default() }],
            ..Default::default()
        };
        let notice = |kind| Notice { conversation_id: "c".into(), seq: 7, kind };
        let added = notice_line(Some(&conv), &notice(NoticeKind::DeviceAdded { user: "ana".into(), device: "d1".into(), by: "ana/d1".into() }), 0, None);
        assert!(is_line(&added.kind));
        assert_eq!(line_text(&added), "Ana added a device to this conversation");
        assert_eq!(added.id, "e2ee-notice:c:7:0");

        // Someone who is not in the conversation has no name here.
        let stranger = notice_line(
            Some(&conv),
            &notice(NoticeKind::Suspicious { user: "mallory".into(), device: "d9".into(), problem: "not_in_conversation".into() }),
            1,
            None,
        );
        assert!(line_text(&stranger).contains("Unknown user"));
        assert!(line_text(&notice_line(None, &notice(NoticeKind::Rejoined), 2, None)).contains("again"));
        assert!(!is_line("default") && !is_line("member_added"));
    }

    #[test]
    fn backup_failures_are_told_in_words() {
        assert!(backup_error(&E2eeError::WrongRecoveryKey).contains("doesn't open the backup"));
        assert!(backup_error(&E2eeError::BackupExists).contains("already has a backup"));
        assert!(backup_error(&E2eeError::Server(Refusal::NoBackup)).contains("no longer has a backup"));
        assert!(backup_error(&E2eeError::Server(Refusal::BackupFull)).contains("full"));
        assert!(backup_error(&E2eeError::Busy).contains("Try again"));
    }

    #[test]
    fn a_recovery_key_is_handed_to_the_screens_once() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let store = Store::new(tx, false, false);
        store.update_backup(|b| b.recovery_key = Some(("ABCD EFGH".into(), false)));
        assert_eq!(store.backup().recovery_key, None, "never in the copy the screens read every frame");
        assert_eq!(store.take_recovery_key(), Some(("ABCD EFGH".into(), false)));
        assert_eq!(store.take_recovery_key(), None);
    }

    #[test]
    fn across_instances_the_engine_s_names_are_this_app_s_accounts() {
        // docs/federation.md 9.3: the engine names people as the conversation does; the app
        // shows its own accounts (a card for someone of another instance).
        let conv = Conversation {
            id: "c".into(),
            members: vec![
                crate::models::DmUser { id: "local-ana".into(), display_name: "Ana".into(), person: Some("ana-home".into()), ..Default::default() },
                crate::models::DmUser { id: "me".into(), display_name: "Eu".into(), person: Some("me@b.example".into()), ..Default::default() },
            ],
            e2ee_required: true,
            hub: Some("a.example".into()),
            ..Default::default()
        };
        let added = Notice {
            conversation_id: "c".into(),
            seq: 1,
            kind: NoticeKind::DeviceAdded { user: "ana-home".into(), device: "d1".into(), by: "ana-home/d1".into() },
        };
        let line = notice_line(Some(&conv), &added, 0, None);
        assert_eq!((line.author_id.as_str(), line.author_name.as_str()), ("local-ana", "Ana"));
        assert_eq!(person_of(Some(&conv), "me"), "me@b.example");
        assert_eq!(person_of(Some(&conv), "local-ana"), "ana-home");
        // Someone the conversation names short is not mistaken for an account with that id.
        assert!(member_named(Some(&conv), "local-ana").is_none());
    }

    /// A server that makes the device fail to open (here: refusing it as if it had no
    /// end-to-end encryption) does not make it forget which conversations are encrypted:
    /// listed as plain, the conversation stays encrypted, and sending to it is refused
    /// instead of going in plain text.
    #[tokio::test]
    async fn known_encrypted_conversations_are_recalled_when_the_engine_fails_to_open() {
        let store = Arc::new(a_store());
        let vault = super::super::vault::Vault::in_memory(&[7u8; 32]).unwrap();
        vault.remember_encrypted("c1", "mls1", 0).unwrap();
        open_with(&store, Some(vault), |_vault| async { Err::<Engine, _>(E2eeError::Server(Refusal::Unsupported)) }).await;
        store.set_dms(vec![listed("c1", None)]);
        assert!(is_encrypted(&store, "c1"));
        let api = ApiClient::new("http://127.0.0.1:9", "").unwrap();
        assert_eq!(send(&store, &api, "c1", "oi", Vec::new(), None).await.unwrap_err(), unavailable());
    }
}
