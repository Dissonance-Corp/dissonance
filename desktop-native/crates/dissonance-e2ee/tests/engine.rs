//! The engine against a server and a store that live in memory: the same flows the native
//! app runs against the real server (`dissonance-core/tests/e2ee_messages_e2e.rs`), here
//! with no network, so they run wherever the crate's tests run.
//!
//! `World` is the server: it keeps what the real one keeps (devices, key packages, each
//! conversation's sequence and welcomes) and applies its two ordering rules.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use dissonance_e2ee::engine::{
    Append, BackupInfo, BackupPage, BackupRecord, BackupState, Batch, Body, Claimed, Cursor, Enable, Engine, EngineError, Event,
    FederatedKeyPackages, GroupState, KeyPackageStatus, Notice, NoticeKind, Op, Page, Refusal, Roster, Server, Store, StoreError, StoredMessage, Trust, Update, WaitingWelcome,
    BACKUP_BATCH,
};
use dissonance_e2ee::account;
use dissonance_e2ee::{attachment, Attachment, Envelope, Identity, Member};

/// Nothing here waits on anything: a future is done the first time it is asked.
fn run<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("a future of the in-memory world waited"),
    }
}

// -- the store ------------------------------------------------------------------------------

#[derive(Default, Clone)]
struct Memory {
    state: BTreeMap<Vec<u8>, Vec<u8>>,
    cursors: HashMap<String, Cursor>,
    messages: Vec<StoredMessage>,
    outbox: HashMap<Vec<u8>, Body>,
    notices: Vec<Notice>,
    verified: HashMap<String, Vec<u8>>,
    backup_root: Option<Vec<u8>>,
    backup_pending: BTreeSet<String>,
    account_keys: HashMap<String, Vec<u8>>,
}

impl Store for Memory {
    async fn account_key(&mut self, user: &str) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(self.account_keys.get(user).cloned())
    }

    async fn state_entries(&mut self) -> Result<Vec<(Vec<u8>, Vec<u8>)>, StoreError> {
        Ok(self.state.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
    }

    async fn cursor(&mut self, conversation_id: &str) -> Result<Option<Cursor>, StoreError> {
        Ok(self.cursors.get(conversation_id).copied())
    }

    async fn message(&mut self, message_id: &str) -> Result<Option<StoredMessage>, StoreError> {
        Ok(self.messages.iter().find(|m| m.message_id == message_id).cloned())
    }

    async fn messages(&mut self, conversation_id: &str) -> Result<Vec<StoredMessage>, StoreError> {
        let mut found: Vec<StoredMessage> = self.messages.iter().filter(|m| m.conversation_id == conversation_id).cloned().collect();
        found.sort_by_key(|m| m.seq);
        Ok(found)
    }

    async fn notices(&mut self, conversation_id: &str) -> Result<Vec<Notice>, StoreError> {
        Ok(self.notices.iter().filter(|n| n.conversation_id == conversation_id).cloned().collect())
    }

    async fn outbox(&mut self, hash: &[u8]) -> Result<Option<Body>, StoreError> {
        Ok(self.outbox.get(hash).cloned())
    }

    async fn verified(&mut self, user: &str) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(self.verified.get(user).cloned())
    }

    async fn verified_users(&mut self) -> Result<Vec<String>, StoreError> {
        Ok(self.verified.keys().cloned().collect())
    }

    async fn message_ids(&mut self) -> Result<Vec<String>, StoreError> {
        Ok(self.messages.iter().map(|m| m.message_id.clone()).collect())
    }

    async fn backup_root(&mut self) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(self.backup_root.clone())
    }

    async fn backup_pending(&mut self) -> Result<Vec<String>, StoreError> {
        Ok(self.backup_pending.iter().cloned().collect())
    }

    async fn write(&mut self, batch: Batch) -> Result<(), StoreError> {
        // Forgetting the device and erasing everything come first, as the trait says.
        for op in &batch.ops {
            if matches!(op, Op::ResetDevice | Op::Wipe) {
                self.state.clear();
                self.cursors.clear();
                self.outbox.clear();
            }
            if matches!(op, Op::Wipe) {
                self.messages.clear();
                self.notices.clear();
                self.verified.clear();
                self.backup_root = None;
                self.backup_pending.clear();
                self.account_keys.clear();
            }
        }
        for (key, value) in &batch.put {
            self.state.insert(key.clone(), value.clone());
        }
        for key in &batch.delete {
            self.state.remove(key);
        }
        for op in &batch.ops {
            match op.clone() {
                Op::SetCursor { conversation_id, cursor } => {
                    self.cursors.insert(conversation_id, cursor);
                }
                Op::ClearCursor { conversation_id } => {
                    self.cursors.remove(&conversation_id);
                }
                Op::PutMessage(message) => {
                    self.messages.retain(|m| m.message_id != message.message_id);
                    self.messages.push(message);
                }
                Op::DeleteMessage { message_id } => self.messages.retain(|m| m.message_id != message_id),
                Op::PutOutbox { hash, body, .. } => {
                    self.outbox.insert(hash, body);
                }
                Op::DeleteOutbox { hash } => {
                    self.outbox.remove(&hash);
                }
                Op::AddNotice(notice) => self.notices.push(notice),
                Op::SetVerified { user, fingerprint } => {
                    self.verified.insert(user, fingerprint);
                }
                Op::ClearVerified { user } => {
                    self.verified.remove(&user);
                }
                Op::SetBackupRoot(root) => self.backup_root = Some(root.to_bytes().to_vec()),
                Op::SetAccountKey { user, key } => {
                    match key {
                        Some(key) => self.account_keys.insert(user, key),
                        None => self.account_keys.remove(&user),
                    };
                }
                Op::ClearBackup => {
                    self.backup_root = None;
                    self.backup_pending.clear();
                }
                Op::QueueBackup(ids) => self.backup_pending.extend(ids),
                Op::DequeueBackup(ids) => {
                    for id in ids {
                        self.backup_pending.remove(&id);
                    }
                }
                Op::ResetDevice | Op::Wipe => {}
            }
        }
        Ok(())
    }
}

// -- the server -----------------------------------------------------------------------------

#[derive(Default)]
struct Conversation {
    members: Vec<String>,
    state: Option<GroupState>,
    events: Vec<Event>,
    /// (device, welcome)
    welcomes: Vec<(String, WaitingWelcome)>,
}

/// An account's backup on the server: (version, wrapped root key, id -> (data, seq)).
type Kept = (u8, Vec<u8>, BTreeMap<String, (Vec<u8>, u64)>);

#[derive(Default)]
struct Shared {
    /// session -> (user, device id, signing key)
    devices: HashMap<usize, (String, String, Vec<u8>)>,
    /// device id -> one-time key packages, and the last-resort one
    packages: HashMap<String, (Vec<Vec<u8>>, Option<Vec<u8>>)>,
    conversations: HashMap<String, Conversation>,
    /// message id -> the uploads it was sent with, as the server was told
    files: HashMap<String, Vec<String>>,
    sessions: usize,
    ids: usize,
    /// user -> their backup: (version, wrapped root key, id -> (data, seq))
    backups: HashMap<String, Kept>,
    backup_seq: u64,
    /// The server refuses every write to a backup (as when it is full).
    backup_refuses: bool,
    /// user -> their account key's public half (with the backup); device id -> its signature.
    account_keys: HashMap<String, Vec<u8>>,
    signatures: HashMap<String, Vec<u8>>,
    /// Sessions the server lies to: it hides everyone's account key from them.
    hide_account_keys: HashSet<usize>,
    /// Sessions the server does not answer when they ask for a conversation's devices.
    refuse_devices: HashSet<usize>,
    /// People of another instance than the hub's (docs/federation.md 9.3): user -> domain.
    /// The server names them `user@domain`, and their devices have a second set of key
    /// packages, which is what conversations hosted here get.
    remote: HashMap<String, String>,
    /// device id -> the second set: one-time key packages, and the last-resort one
    federated_packages: HashMap<String, (Vec<Vec<u8>>, Option<Vec<u8>>)>,
}

impl Shared {
    /// How the conversation names `user`.
    fn person(&self, user: &str) -> String {
        match self.remote.get(user) {
            Some(domain) => format!("{user}@{domain}"),
            None => user.to_string(),
        }
    }
}

#[derive(Clone, Default)]
struct World(Rc<RefCell<Shared>>);

/// One signed-in app's way to the server.
struct Session {
    world: World,
    id: usize,
    user: String,
}

impl World {
    fn conversation(&self, id: &str, members: &[&str]) {
        let members = members.iter().map(|m| m.to_string()).collect();
        self.0.borrow_mut().conversations.insert(id.to_string(), Conversation { members, ..Default::default() });
    }

    fn sign_in(&self, user: &str) -> Session {
        let mut shared = self.0.borrow_mut();
        shared.sessions += 1;
        Session { world: self.clone(), id: shared.sessions, user: user.to_string() }
    }

    /// The session ends without a goodbye: the server stops listing its device.
    fn end(&self, session: &Session) {
        let mut shared = self.0.borrow_mut();
        if let Some((_, device, _)) = shared.devices.remove(&session.id) {
            shared.packages.remove(&device);
        }
    }

    fn state(&self, conversation: &str) -> GroupState {
        self.0.borrow().conversations[conversation].state.clone().expect("encrypted")
    }
}

fn other(what: &str) -> Refusal {
    Refusal::Other(what.to_string())
}

impl Session {
    /// The signatures of this account's devices go with its account key.
    fn void_signatures(&self, shared: &mut Shared) {
        let mine: Vec<String> = shared.devices.values().filter(|(user, _, _)| *user == self.user).map(|(_, d, _)| d.clone()).collect();
        for device in mine {
            shared.signatures.remove(&device);
        }
    }

    fn device(&self) -> Result<String, Refusal> {
        self.world.0.borrow().devices.get(&self.id).map(|(_, device, _)| device.clone()).ok_or_else(|| other("no_device"))
    }
}

impl Server for Session {
    async fn register_device(&self, id: &str, signature_key: &[u8]) -> Result<KeyPackageStatus, Refusal> {
        let mut shared = self.world.0.borrow_mut();
        let taken = shared.devices.iter().any(|(session, (_, device, _))| device == id && *session != self.id);
        let differs = shared.devices.get(&self.id).is_some_and(|(_, device, key)| device != id || key != signature_key);
        if taken || differs {
            return Err(Refusal::DeviceExists);
        }
        shared.devices.insert(self.id, (self.user.clone(), id.to_string(), signature_key.to_vec()));
        let federated = shared.remote.get(&self.user).cloned().map(|domain| {
            let (one_time, last_resort) = shared.federated_packages.entry(id.to_string()).or_default();
            FederatedKeyPackages { count: one_time.len(), last_resort: last_resort.is_some(), domain }
        });
        let (one_time, last_resort) = shared.packages.entry(id.to_string()).or_default();
        Ok(KeyPackageStatus { count: one_time.len(), last_resort: last_resort.is_some(), max: 100, federated })
    }

    async fn delete_device(&self) -> Result<(), Refusal> {
        self.world.end(self);
        Ok(())
    }

    async fn publish_key_packages(&self, packages: &[Vec<u8>], last_resort: Option<&[u8]>, federated: bool) -> Result<(), Refusal> {
        let device = self.device()?;
        let mut shared = self.world.0.borrow_mut();
        let entry = if federated { shared.federated_packages.entry(device).or_default() } else { shared.packages.entry(device).or_default() };
        entry.0.extend(packages.iter().cloned());
        if let Some(last_resort) = last_resort {
            entry.1 = Some(last_resort.to_vec());
        }
        Ok(())
    }

    async fn devices(&self, conversation_id: &str) -> Result<Roster, Refusal> {
        let shared = self.world.0.borrow();
        if shared.refuse_devices.contains(&self.id) {
            return Err(other("unreachable"));
        }
        let members = &shared.conversations[conversation_id].members;
        let lie = shared.hide_account_keys.contains(&self.id);
        let mut roster = Roster::default();
        for (user, device, key) in shared.devices.values().filter(|(user, _, _)| members.contains(user)) {
            let identity = match shared.remote.get(user) {
                Some(domain) => Identity::remote(user, domain, device).unwrap(),
                None => Identity::new(user, device).unwrap(),
            };
            if let Some(signature) = shared.signatures.get(device) {
                roster.signatures.insert(identity.clone(), signature.clone());
            }
            if let (Some(account), false) = (shared.account_keys.get(user), lie) {
                roster.account_keys.insert(shared.person(user), account.clone());
            }
            roster.devices.push(Member { identity, signature_key: key.clone() });
        }
        Ok(roster)
    }

    async fn sign_devices(&self, signatures: &[(String, Vec<u8>)]) -> Result<(), Refusal> {
        let mut shared = self.world.0.borrow_mut();
        let account = shared.account_keys.get(&self.user).cloned().ok_or(Refusal::NoBackup)?;
        // Checked against the account key, all of them or none, as the real server does.
        for (device, signature) in signatures {
            let listed = shared.devices.values().find(|(user, d, _)| *user == self.user && d == device);
            let holds = listed.is_some_and(|(user, d, key)| account::verify_device(&account, user, d, key, signature));
            if !holds {
                return Err(other("invalid"));
            }
        }
        for (device, signature) in signatures {
            shared.signatures.insert(device.clone(), signature.clone());
        }
        Ok(())
    }

    async fn members(&self, conversation_id: &str) -> Result<Vec<String>, Refusal> {
        let shared = self.world.0.borrow();
        Ok(shared.conversations[conversation_id].members.iter().map(|m| shared.person(m)).collect())
    }

    async fn claim_key_packages(&self, _conversation_id: &str, devices: &[String]) -> Result<Vec<Claimed>, Refusal> {
        let mut shared = self.world.0.borrow_mut();
        Ok(devices
            .iter()
            .filter_map(|device| {
                // A device of someone of another instance gives one of its second set.
                let remote = shared.devices.values().any(|(user, d, _)| d == device && shared.remote.contains_key(user));
                let set = if remote { &mut shared.federated_packages } else { &mut shared.packages };
                let (one_time, last_resort) = set.get_mut(device)?;
                let key_package = if one_time.is_empty() { last_resort.clone()? } else { one_time.remove(0) };
                Some(Claimed { device: device.clone(), key_package })
            })
            .collect())
    }

    async fn state(&self, conversation_id: &str) -> Result<Option<GroupState>, Refusal> {
        let shared = self.world.0.borrow();
        let you = shared.remote.contains_key(&self.user).then(|| shared.person(&self.user));
        Ok(shared.conversations[conversation_id].state.clone().map(|state| GroupState { you, ..state }))
    }

    async fn enable(&self, conversation_id: &str, request: &Enable) -> Result<GroupState, Refusal> {
        self.device()?;
        let mut shared = self.world.0.borrow_mut();
        let conversation = shared.conversations.get_mut(conversation_id).unwrap();
        let expected = conversation.state.as_ref().map_or(0, |s| s.generation + 1);
        if request.generation != expected {
            return Err(Refusal::Conflict);
        }
        let seq = conversation.state.as_ref().map_or(0, |s| s.seq);
        let state = GroupState {
            generation: request.generation,
            group: format!("{conversation_id}:{}", request.generation),
            epoch: request.epoch,
            seq,
            group_info: Some(request.group_info.clone()),
            you: None,
        };
        conversation.welcomes.clear();
        shared.ids += 1;
        let base = shared.ids;
        let conversation = shared.conversations.get_mut(conversation_id).unwrap();
        for (n, device) in request.devices.iter().enumerate() {
            let welcome = WaitingWelcome {
                id: format!("w{base}-{n}"),
                conversation_id: conversation_id.to_string(),
                generation: request.generation,
                seq,
                welcome: request.welcome.clone(),
            };
            conversation.welcomes.push((device.clone(), welcome));
        }
        conversation.state = Some(state.clone());
        Ok(state)
    }

    async fn events(&self, conversation_id: &str, after: u64) -> Result<Page, Refusal> {
        let shared = self.world.0.borrow();
        let conversation = &shared.conversations[conversation_id];
        let generation = conversation.state.as_ref().map_or(0, |s| s.generation);
        // In pages of three, so reading across pages is exercised.
        let mut events: Vec<Event> = conversation.events.iter().filter(|e| e.generation == generation && e.seq > after).cloned().collect();
        let has_more = events.len() > 3;
        events.truncate(3);
        Ok(Page { events, has_more })
    }

    async fn append(&self, conversation_id: &str, item: &Append) -> Result<Event, Refusal> {
        let device = self.device()?;
        let mut shared = self.world.0.borrow_mut();
        shared.ids += 1;
        let message_id = format!("m{}", shared.ids);
        let person = shared.person(&self.user);
        let conversation = shared.conversations.get_mut(conversation_id).unwrap();
        let state = conversation.state.as_mut().ok_or_else(|| other("not_encrypted"))?;
        // The two rules: only what was made in the current epoch, and one commit per epoch.
        if item.generation != state.generation || item.epoch != state.epoch {
            return Err(Refusal::WrongEpoch);
        }
        if item.kind == "edit" {
            let target = item.message_id.clone().unwrap_or_default();
            let author = conversation.events.iter().find(|e| e.kind == "message" && e.message_id.as_deref() == Some(target.as_str()));
            match author {
                Some(event) if event.sender_id.as_deref() == Some(person.as_str()) => {}
                Some(_) => return Err(other("not_author")),
                None => return Err(other("message not found")),
            }
        }
        if item.kind == "message" && !item.attachments.is_empty() {
            shared.files.insert(message_id.clone(), item.attachments.clone());
        }
        let conversation = shared.conversations.get_mut(conversation_id).unwrap();
        let state = conversation.state.as_mut().unwrap();
        state.seq += 1;
        if item.kind == "commit" {
            state.epoch += 1;
            state.group_info = item.group_info.clone();
        }
        let event = Event {
            seq: state.seq,
            generation: state.generation,
            kind: item.kind.to_string(),
            epoch: item.epoch,
            data: Some(item.data.clone()),
            sender_id: Some(person),
            sender_device: Some(device),
            message_id: match item.kind {
                "message" => Some(message_id),
                "edit" => item.message_id.clone(),
                _ => None,
            },
            message: None,
        };
        conversation.events.push(event.clone());
        Ok(event)
    }

    async fn welcomes(&self) -> Result<Vec<WaitingWelcome>, Refusal> {
        let device = self.device()?;
        let shared = self.world.0.borrow();
        Ok(shared.conversations.values().flat_map(|c| c.welcomes.iter()).filter(|(d, _)| *d == device).map(|(_, w)| w.clone()).collect())
    }

    async fn ack_welcome(&self, id: &str) -> Result<(), Refusal> {
        for conversation in self.world.0.borrow_mut().conversations.values_mut() {
            conversation.welcomes.retain(|(_, w)| w.id != id);
        }
        Ok(())
    }

    async fn backup(&self) -> Result<Option<BackupInfo>, Refusal> {
        let shared = self.world.0.borrow();
        Ok(shared.backups.get(&self.user).map(|(version, wrapped, records)| BackupInfo {
            version: *version,
            wrapped_root: wrapped.clone(),
            account_key: shared.account_keys.get(&self.user).cloned(),
            records: records.len() as u64,
            bytes: records.values().map(|(data, _)| data.len() as u64).sum(),
            max_bytes: 100 * 1_048_576,
        }))
    }

    async fn put_backup(&self, version: u8, wrapped_root: &[u8], account_key: Option<&[u8]>) -> Result<(), Refusal> {
        let mut shared = self.world.0.borrow_mut();
        let entry = shared.backups.entry(self.user.clone()).or_default();
        entry.0 = version;
        entry.1 = wrapped_root.to_vec();
        if let Some(key) = account_key {
            if shared.account_keys.insert(self.user.clone(), key.to_vec()).is_some_and(|before| before != key) {
                self.void_signatures(&mut shared);
            }
        }
        Ok(())
    }

    async fn delete_backup(&self) -> Result<(), Refusal> {
        let mut shared = self.world.0.borrow_mut();
        shared.backups.remove(&self.user);
        shared.account_keys.remove(&self.user);
        self.void_signatures(&mut shared);
        Ok(())
    }

    async fn write_backup(&self, records: &[(String, Option<Vec<u8>>)]) -> Result<(), Refusal> {
        let mut shared = self.world.0.borrow_mut();
        if shared.backup_refuses {
            return Err(Refusal::BackupFull);
        }
        assert!((1..=BACKUP_BATCH).contains(&records.len()), "{} records in one request", records.len());
        let mut seq = shared.backup_seq;
        let (_, _, kept) = shared.backups.get_mut(&self.user).ok_or(Refusal::NoBackup)?;
        for (id, data) in records {
            match data {
                Some(data) => {
                    seq += 1;
                    kept.insert(id.clone(), (data.clone(), seq));
                }
                None => {
                    kept.remove(id);
                }
            }
        }
        shared.backup_seq = seq;
        Ok(())
    }

    async fn backup_records(&self, after: u64, limit: usize) -> Result<BackupPage, Refusal> {
        let shared = self.world.0.borrow();
        let (_, _, kept) = shared.backups.get(&self.user).ok_or(Refusal::NoBackup)?;
        let mut records: Vec<BackupRecord> = kept
            .iter()
            .filter(|(_, (_, seq))| *seq > after)
            .map(|(id, (data, seq))| BackupRecord { id: id.clone(), data: data.clone(), seq: *seq })
            .collect();
        records.sort_by_key(|r| r.seq);
        // In pages of at most three, so reading across pages is exercised.
        let limit = limit.min(3);
        let has_more = records.len() > limit;
        records.truncate(limit);
        Ok(BackupPage { records, has_more })
    }
}

// -- apps -------------------------------------------------------------------------------------

const CONV: &str = "3f0c9a1e-7b2d-4e5f-8a90-1b2c3d4e5f60";

struct App {
    session: Session,
    engine: Engine<Memory>,
}

fn new_id() -> String {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    format!("device-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

fn app(world: &World, user: &str) -> App {
    app_with(world, user, Memory::default())
}

fn app_with(world: &World, user: &str, store: Memory) -> App {
    let session = world.sign_in(user);
    let engine = run(Engine::open(&session, store, user, new_id)).expect("the device opens");
    App { session, engine }
}

impl App {
    /// What opening the conversation does: catches up, and checks the group's devices.
    fn open(&mut self) -> Vec<Update> {
        run(self.engine.check(&self.session, CONV)).expect("catches up")
    }

    fn say(&mut self, text: &str) -> String {
        let sent = run(self.engine.send(&self.session, CONV, &Envelope::text(text), None)).expect("sends");
        sent.event.message_id.expect("a message has an id")
    }

    fn texts(&mut self) -> Vec<String> {
        run(self.engine.store().clone().messages(CONV)).unwrap().iter().map(text_of).collect()
    }

    fn device(&self) -> String {
        self.engine.device_id().to_string()
    }
}

fn text_of(message: &StoredMessage) -> String {
    match &message.body {
        Body::Text { text, edited: false, .. } => text.clone(),
        Body::Text { text, edited: true, .. } => format!("{text} (edited)"),
        Body::Unsupported { .. } => "<unsupported>".into(),
        Body::Unreadable => "<unreadable>".into(),
    }
}

fn texts_in(updates: &[Update]) -> Vec<String> {
    updates.iter().filter_map(|u| if let Update::Message(m) = u { Some(text_of(m)) } else { None }).collect()
}

fn notices_in(updates: &[Update]) -> Vec<NoticeKind> {
    updates.iter().filter_map(|u| if let Update::Notice(n) = u { Some(n.kind.clone()) } else { None }).collect()
}

/// Ana and Bruno, one app each, in an encrypted conversation.
fn pair() -> (World, App, App) {
    let world = World::default();
    world.conversation(CONV, &["ana", "bruno"]);
    let (mut ana, mut bruno) = (app(&world, "ana"), app(&world, "bruno"));
    run(ana.engine.enable(&ana.session, CONV, false)).expect("encryption turns on");
    bruno.open();
    (world, ana, bruno)
}

// -- the flows --------------------------------------------------------------------------------

#[test]
fn turning_encryption_on_and_talking() {
    let (world, mut ana, mut bruno) = pair();
    assert_eq!((world.state(CONV).generation, world.state(CONV).epoch), (0, 1));

    let first = ana.say("até as 9 ☕");
    assert_eq!(texts_in(&bruno.open()), ["até as 9 ☕"]);
    bruno.say("combinado");
    assert_eq!(texts_in(&ana.open()), ["combinado"]);
    assert_eq!(ana.texts(), ["até as 9 ☕", "combinado"]);
    assert_eq!(bruno.texts(), ["até as 9 ☕", "combinado"]);

    // An edit reaches the other side; someone else's is refused by the server.
    let edit = Envelope::Edit { target: first.clone(), text: "até as 10".into() };
    run(ana.engine.send(&ana.session, CONV, &edit, None)).expect("the author edits");
    assert_eq!(texts_in(&bruno.open()), ["até as 10 (edited)"]);
    let forged = Envelope::Edit { target: first, text: "nunca disse isso".into() };
    assert!(matches!(run(bruno.engine.send(&bruno.session, CONV, &forged, None)), Err(EngineError::Server(Refusal::Other(_)))));
    assert_eq!(bruno.texts(), ["até as 10 (edited)", "combinado"]);

    // Several messages in a row are read across pages, in order.
    for n in 1..=8 {
        ana.say(&format!("mensagem {n}"));
    }
    let read = texts_in(&bruno.open());
    assert_eq!(read.len(), 8);
    assert_eq!((read[0].as_str(), read[7].as_str()), ("mensagem 1", "mensagem 8"));
}

#[test]
fn a_conversation_with_someone_who_has_no_device_is_not_encrypted() {
    let world = World::default();
    world.conversation(CONV, &["ana", "bruno"]);
    let mut ana = app(&world, "ana");
    assert_eq!(run(ana.engine.enable(&ana.session, CONV, false)), Err(EngineError::MembersWithoutDevices(vec!["bruno".into()])));
    // Nothing was left behind: once Bruno has an app, it works.
    let mut bruno = app(&world, "bruno");
    run(ana.engine.enable(&ana.session, CONV, false)).expect("now it turns on");
    bruno.open();
    ana.say("agora sim");
    assert_eq!(texts_in(&bruno.open()), ["agora sim"]);
}

#[test]
fn two_people_turn_it_on_at_once_and_end_in_one_group() {
    let world = World::default();
    world.conversation(CONV, &["ana", "bruno"]);
    let (mut ana, mut bruno) = (app(&world, "ana"), app(&world, "bruno"));
    run(ana.engine.enable(&ana.session, CONV, false)).unwrap();
    // Bruno had not heard yet: his attempt finds it on, and he joins Ana's group.
    run(bruno.engine.enable(&bruno.session, CONV, false)).unwrap();
    assert_eq!(world.state(CONV).generation, 0);
    bruno.say("um grupo só");
    assert_eq!(texts_in(&ana.open()), ["um grupo só"]);
}

#[test]
fn a_new_device_joins_from_outside_and_the_others_are_told() {
    let (world, mut ana, mut bruno) = pair();
    ana.say("antes do notebook");
    bruno.open();

    let mut laptop = app(&world, "ana");
    assert!(laptop.open().is_empty(), "it joins with nobody's help");
    assert!(laptop.texts().is_empty(), "and has no history");
    let added = NoticeKind::DeviceAdded { user: "ana".into(), device: laptop.device(), by: format!("ana/{}", laptop.device()) };
    assert_eq!(notices_in(&ana.open()), [added.clone()]);
    assert_eq!(notices_in(&bruno.open()), [added]);

    laptop.say("do notebook");
    assert_eq!(texts_in(&bruno.open()), ["do notebook"]);
    bruno.say("bem-vindo");
    assert_eq!(texts_in(&laptop.open()), ["bem-vindo"]);
    assert_eq!(texts_in(&ana.open()), ["do notebook", "bem-vindo"]);
}

#[test]
fn the_app_closes_and_opens_again_as_the_same_device() {
    let (_world, mut ana, mut bruno) = pair();
    ana.say("antes de fechar");
    bruno.open();

    let device = bruno.device();
    let saved = bruno.engine.store().clone();
    let session = bruno.session;
    drop(bruno.engine);
    // The same session, the same store: the same device, with its place and messages.
    let engine = run(Engine::open(&session, saved, "bruno", new_id)).unwrap();
    let mut bruno = App { session, engine };
    assert_eq!(bruno.device(), device);
    assert_eq!(bruno.texts(), ["antes de fechar"]);
    ana.say("depois de reabrir");
    assert_eq!(texts_in(&bruno.open()), ["depois de reabrir"]);
    bruno.say("ainda sou eu");
    assert_eq!(texts_in(&ana.open()), ["ainda sou eu"]);
}

#[test]
fn signing_out_leaves_the_group_and_erases_the_store() {
    let (world, mut ana, mut bruno) = pair();
    let mut phone = app(&world, "bruno");
    phone.open();
    ana.open();
    bruno.open();
    let gone = phone.device();

    run(phone.engine.sign_out(&phone.session)).expect("signs out");
    // It asked to leave: the next app that opens the conversation commits it.
    let seen = [notices_in(&ana.open()), notices_in(&bruno.open())].concat();
    assert!(seen.iter().any(|n| matches!(n, NoticeKind::DeviceRemoved { device, .. } if *device == gone)), "{seen:?}");
    // Bruno writes right after, with his app one commit behind: it catches up and
    // encrypts again.
    bruno.say("sem o celular");
    assert_eq!(texts_in(&ana.open()), ["sem o celular"]);
}

#[test]
fn a_device_the_server_stops_listing_is_removed_and_can_come_back() {
    let (world, mut ana, mut bruno) = pair();
    let mut phone = app(&world, "bruno");
    phone.open();
    ana.open();
    bruno.open();
    let (device, saved) = (phone.device(), phone.engine.store().clone());

    // The phone's session ends without a goodbye.
    world.end(&phone.session);
    // Nothing in the sequence says so: catching up in the background does not notice.
    assert!(run(ana.engine.sync(&ana.session, CONV)).unwrap().is_empty());
    // Opening the conversation does, and removes it.
    let seen = [notices_in(&ana.open()), notices_in(&bruno.open())].concat();
    assert!(seen.iter().any(|n| matches!(n, NoticeKind::DeviceRemoved { device: d, .. } if *d == device)), "{seen:?}");
    ana.say("sem o celular");
    bruno.open();

    // The phone signs in again with what it had: it finds itself removed, joins again
    // from outside, and reads from then on.
    let mut phone = app_with(&world, "bruno", saved);
    assert_eq!(phone.device(), device, "the same device, under a new session");
    assert!(notices_in(&phone.open()).contains(&NoticeKind::Rejoined));
    assert!(!phone.texts().contains(&"sem o celular".to_string()));
    ana.open();
    ana.say("o celular voltou");
    assert_eq!(texts_in(&phone.open()), ["o celular voltou"]);
    phone.say("voltei");
    assert_eq!(texts_in(&bruno.open()), ["o celular voltou", "voltei"]);
}

#[test]
fn a_device_that_should_not_be_there_is_removed_with_a_warning() {
    let (world, mut ana, mut bruno) = pair();
    // Someone outside the conversation got the group information and joined.
    let mut mallory = app(&world, "mallory");
    mallory.open();
    let intruder = mallory.device();

    let seen = notices_in(&ana.open());
    assert!(
        seen.contains(&NoticeKind::Suspicious { user: "mallory".into(), device: intruder.clone(), problem: "not_in_conversation".into() }),
        "{seen:?}"
    );
    bruno.open();
    // After that, what is said is not for it.
    ana.say("só entre nós");
    assert_eq!(texts_in(&bruno.open()), ["só entre nós"]);
    assert!(mallory.texts().is_empty());
}

#[test]
fn a_reset_starts_a_new_group_and_keeps_what_was_read() {
    let (world, mut ana, mut bruno) = pair();
    ana.say("no primeiro grupo");
    bruno.open();

    run(ana.engine.enable(&ana.session, CONV, true)).expect("reset");
    assert_eq!(world.state(CONV).generation, 1);
    bruno.open();
    ana.say("no grupo novo");
    assert_eq!(texts_in(&bruno.open()), ["no grupo novo"]);
    bruno.say("recebido");
    assert_eq!(texts_in(&ana.open()), ["recebido"]);
    assert_eq!(bruno.texts(), ["no primeiro grupo", "no grupo novo", "recebido"]);
}

#[test]
fn an_item_from_the_socket_is_handled_in_order_or_fetched() {
    let (world, mut ana, mut bruno) = pair();
    ana.say("um");
    ana.say("dois");
    let events = world.0.borrow().conversations[CONV].events.clone();

    // The second arrives first: there is a gap, so the app reads from the server, in order.
    assert_eq!(texts_in(&run(bruno.engine.ingest(&bruno.session, CONV, &events[1])).unwrap()), ["um", "dois"]);
    // The same items again change nothing.
    for event in &events {
        assert!(run(bruno.engine.ingest(&bruno.session, CONV, event)).unwrap().is_empty());
    }
    // The next one, in order, is handled as it comes.
    ana.say("três");
    let next = world.0.borrow().conversations[CONV].events.last().cloned().unwrap();
    assert_eq!(texts_in(&run(bruno.engine.ingest(&bruno.session, CONV, &next)).unwrap()), ["três"]);
}

#[test]
fn a_file_travels_with_its_message_and_the_server_is_told_which_upload_it_is() {
    let (world, mut ana, mut bruno) = pair();

    // Ana's app encrypts the file and uploads the result; the server gives it a path.
    let photo: Vec<u8> = (0..150_000).map(|i| (i % 251) as u8).collect();
    let sealed = attachment::seal(&photo).unwrap();
    let url = "/uploads/a/9d8c7b6a-1111-4222-8333-444455556666.bin".to_string();
    let file = Attachment {
        url: url.clone(),
        key: sealed.key,
        sha256: sealed.sha256,
        name: "praia.png".into(),
        content_type: "image/png".into(),
        size: photo.len() as u64,
        width: Some(800),
        height: Some(600),
    };
    let envelope = Envelope::Text { text: "olha".into(), attachments: vec![file] };
    let sent = run(ana.engine.send(&ana.session, CONV, &envelope, None)).expect("sends");

    // The server knows which upload the message holds, and nothing else about it.
    let message_id = sent.event.message_id.clone().unwrap();
    assert_eq!(world.0.borrow().files[&message_id], vec![url.clone()]);

    // Bruno's app gets what it needs to fetch the file and open it.
    let updates = bruno.open();
    let [Update::Message(message)] = updates.as_slice() else { panic!("{updates:?}") };
    let Body::Text { text, attachments, .. } = &message.body else { panic!("{:?}", message.body) };
    assert_eq!(text, "olha");
    let [received] = attachments.as_slice() else { panic!("{attachments:?}") };
    assert_eq!((received.url.as_str(), received.name.as_str(), received.content_type.as_str()), (url.as_str(), "praia.png", "image/png"));
    assert_eq!((received.size, received.width, received.height), (150_000, Some(800), Some(600)));
    let key: [u8; 32] = received.key.clone().try_into().unwrap();
    let hash: [u8; 32] = received.sha256.clone().try_into().unwrap();
    assert_eq!(attachment::open(&sealed.bytes, &key, &hash).unwrap(), photo);

    // An edit holds no files, and tells the server of none.
    let edit = Envelope::Edit { target: message_id, text: "olha só".into() };
    run(ana.engine.send(&ana.session, CONV, &edit, None)).expect("edits");
    assert_eq!(world.0.borrow().files.len(), 1);
}

#[test]
fn two_people_read_the_same_safety_number_and_are_told_when_it_changes() {
    let (world, mut ana, mut bruno) = pair();
    bruno.open();
    ana.open();
    let from_ana = run(ana.engine.safety_number(CONV, "bruno")).unwrap();
    let from_bruno = run(bruno.engine.safety_number(CONV, "ana")).unwrap();
    assert_eq!(from_ana, from_bruno);
    assert_eq!(from_ana.digits.len(), 60);
    assert!(matches!(run(ana.engine.safety_number(CONV, "carla")), Err(EngineError::NotInGroup(_))));

    // Ana compares it with Bruno and says it matched.
    assert_eq!(run(ana.engine.trust(CONV, "bruno")).unwrap(), Trust::Unverified);
    run(ana.engine.verify(CONV, "bruno")).unwrap();
    assert_eq!(run(ana.engine.trust(CONV, "bruno")).unwrap(), Trust::Verified);
    // A message changes nothing.
    bruno.say("oi");
    assert!(notices_in(&ana.open()).is_empty());

    // Ana's own new device changes the number, not Bruno's part of it: still verified.
    let mut ana_laptop = app(&world, "ana");
    ana_laptop.open();
    ana.open();
    assert_ne!(run(ana.engine.safety_number(CONV, "bruno")).unwrap(), from_ana);
    assert_eq!(run(ana.engine.trust(CONV, "bruno")).unwrap(), Trust::Verified);

    // Bruno gets a new device: Ana is told once, and has to compare again.
    let mut bruno_phone = app(&world, "bruno");
    bruno_phone.open();
    let told = notices_in(&ana.open());
    assert!(told.contains(&NoticeKind::VerificationChanged { user: "bruno".into() }), "{told:?}");
    assert_eq!(run(ana.engine.trust(CONV, "bruno")).unwrap(), Trust::Changed);
    bruno.say("de novo");
    assert!(!notices_in(&ana.open()).iter().any(|n| matches!(n, NoticeKind::VerificationChanged { .. })));

    // Compared again: verified again. Forgotten: unverified, and nothing more is told.
    run(ana.engine.verify(CONV, "bruno")).unwrap();
    assert_eq!(run(ana.engine.trust(CONV, "bruno")).unwrap(), Trust::Verified);
    run(ana.engine.unverify("bruno")).unwrap();
    assert_eq!(run(ana.engine.trust(CONV, "bruno")).unwrap(), Trust::Unverified);
    let mut bruno_tablet = app(&world, "bruno");
    bruno_tablet.open();
    assert!(!notices_in(&ana.open()).iter().any(|n| matches!(n, NoticeKind::VerificationChanged { .. })));
}

// -- the backup -------------------------------------------------------------------------------

impl App {
    /// Uploads everything queued, as an app does now and then.
    fn back_up_all(&mut self) {
        while run(self.engine.back_up(&self.session)).expect("uploads") > 0 {}
    }

    fn backup_state(&mut self) -> BackupState {
        run(self.engine.backup_status(&self.session)).expect("the backup's status").state
    }
}

#[test]
fn a_new_device_gets_the_history_from_the_backup() {
    let (world, mut ana, mut bruno) = pair();
    let first = ana.say("antes do backup");
    bruno.say("oi");
    ana.open();
    run(ana.engine.verify(CONV, "bruno")).unwrap();
    assert_eq!(ana.backup_state(), BackupState::Off);

    // Ana turns it on: what her app keeps goes up, and so does what comes after.
    let key = run(ana.engine.enable_backup(&ana.session)).expect("the backup turns on");
    assert_eq!(ana.backup_state(), BackupState::On);
    assert_eq!(run(ana.engine.enable_backup(&ana.session)).unwrap_err(), EngineError::BackupExists);
    ana.back_up_all();
    let edit = Envelope::Edit { target: first, text: "antes do backup, editado".into() };
    run(ana.engine.send(&ana.session, CONV, &edit, None)).unwrap();
    bruno.say("depois");
    ana.open();
    let status = run(ana.engine.backup_status(&ana.session)).unwrap();
    assert_eq!(status.pending, 0, "sent and read messages go up on their own");
    // The check, three messages and one verification; the server reads none of it.
    assert_eq!(status.records, 5);
    let stored: Vec<Vec<u8>> = world.0.borrow().backups["ana"].2.values().map(|(data, _)| data.clone()).collect();
    assert!(stored.iter().all(|data| !String::from_utf8_lossy(data).contains("backup")));
    // Bruno's backup is his own.
    assert_eq!(bruno.backup_state(), BackupState::Off);

    // Ana's new laptop: not signed by her account key yet, it stays out of the
    // conversation (docs/e2ee.md §15), has no history, and asks for the key.
    let mut laptop = app(&world, "ana");
    assert_eq!(run(laptop.engine.check(&laptop.session, CONV)).unwrap_err(), EngineError::NotSigned);
    assert!(laptop.texts().is_empty());
    assert_eq!(laptop.backup_state(), BackupState::Locked);
    let written = key.to_text();
    let typo = format!("{}{}", if written.starts_with('Z') { 'Y' } else { 'Z' }, &written[1..]);
    assert_eq!(run(laptop.engine.open_backup(&laptop.session, &typo)), Err(EngineError::WrongRecoveryKey));
    assert_eq!(run(laptop.engine.open_backup(&laptop.session, "not a key")), Err(EngineError::WrongRecoveryKey));
    // Typed in lower case, without spaces: it opens.
    let typed = written.to_lowercase().replace(' ', "");
    let restored = run(laptop.engine.open_backup(&laptop.session, &typed)).unwrap();
    // In the order they were written to the backup (the edited one last).
    assert_eq!(restored.iter().map(text_of).collect::<Vec<_>>(), ["oi", "antes do backup, editado (edited)", "depois"]);
    assert_eq!(laptop.texts(), ["antes do backup, editado (edited)", "oi", "depois"]);
    assert_eq!(laptop.backup_state(), BackupState::On);
    // Signed by opening the backup: now it joins.
    laptop.open();
    assert_eq!(run(laptop.engine.trust(CONV, "bruno")).unwrap(), Trust::Verified, "whom Ana verified came too");
    // Nothing of it goes up again.
    assert_eq!(run(laptop.engine.backup_status(&laptop.session)).unwrap().pending, 0);

    // From then on both devices write the same records.
    bruno.say("vi o notebook");
    laptop.open();
    ana.open();
    assert_eq!(run(laptop.engine.backup_status(&laptop.session)).unwrap().records, 6);
}

#[test]
fn a_new_recovery_key_replaces_the_old_one() {
    let (world, mut ana, _bruno) = pair();
    ana.say("guardado");
    let old = run(ana.engine.enable_backup(&ana.session)).unwrap();
    let new = run(ana.engine.new_recovery_key(&ana.session)).unwrap();
    ana.back_up_all();

    let mut laptop = app(&world, "ana");
    assert_eq!(run(laptop.engine.open_backup(&laptop.session, &old.to_text())), Err(EngineError::WrongRecoveryKey));
    assert_eq!(run(laptop.engine.open_backup(&laptop.session, &new.to_text())).unwrap().len(), 1);
    assert_eq!(laptop.texts(), ["guardado"]);
}

#[test]
fn turned_off_on_one_device_the_others_stop_and_a_new_backup_locks_them() {
    let (world, mut ana, _bruno) = pair();
    let key = run(ana.engine.enable_backup(&ana.session)).unwrap();
    let mut laptop = app(&world, "ana");
    run(laptop.engine.open_backup(&laptop.session, &key.to_text())).unwrap();

    run(laptop.engine.disable_backup(&laptop.session)).unwrap();
    assert!(!world.0.borrow().backups.contains_key("ana"));
    // Ana's app finds out when it next writes: it stops, and starts nothing again.
    ana.say("sem backup");
    assert!(!world.0.borrow().backups.contains_key("ana"));
    assert_eq!(ana.backup_state(), BackupState::Off);
    assert_eq!(run(ana.engine.new_recovery_key(&ana.session)).unwrap_err(), EngineError::NoBackup);

    // The laptop starts a new one: Ana's app has nothing that opens it.
    run(laptop.engine.enable_backup(&laptop.session)).unwrap();
    assert_eq!(ana.backup_state(), BackupState::Locked);
    assert_eq!(run(ana.engine.enable_backup(&ana.session)).unwrap_err(), EngineError::BackupExists);
}

#[test]
fn a_device_with_an_old_root_key_finds_out() {
    let (world, mut ana, _bruno) = pair();
    run(ana.engine.enable_backup(&ana.session)).unwrap();
    // Turned off and on again elsewhere, before Ana's app wrote anything.
    let mut laptop = app(&world, "ana");
    run(laptop.engine.disable_backup(&laptop.session)).unwrap();
    run(laptop.engine.enable_backup(&laptop.session)).unwrap();
    assert_eq!(ana.backup_state(), BackupState::Locked);
}

#[test]
fn a_long_history_goes_up_in_batches_and_what_fails_waits() {
    let world = World::default();
    world.conversation(CONV, &["ana", "bruno"]);
    // An app that kept a long history, some of it unreadable.
    let mut kept = Memory::default();
    for n in 0..450 {
        let body = Body::Text { text: format!("antiga {n}"), attachments: Vec::new(), edited: false };
        kept.messages.push(StoredMessage { message_id: format!("old-{n}"), conversation_id: "old".into(), seq: n, author: "ana".into(), body });
    }
    kept.messages.push(StoredMessage { message_id: "lost".into(), conversation_id: "old".into(), seq: 450, author: "bruno".into(), body: Body::Unreadable });
    let mut ana = app_with(&world, "ana", kept);
    let _bruno = app(&world, "bruno");
    run(ana.engine.enable(&ana.session, CONV, false)).unwrap();

    run(ana.engine.enable_backup(&ana.session)).unwrap();
    // Three batches at a time, so the app is never held long.
    assert_eq!(run(ana.engine.back_up(&ana.session)), Ok(151));
    ana.back_up_all();
    // The unreadable one never goes up: it would replace what another device read.
    assert_eq!(run(ana.engine.backup_status(&ana.session)).unwrap().records, 451);

    // The server refuses for a while: what was asked still works, and nothing is lost.
    world.0.borrow_mut().backup_refuses = true;
    ana.say("mesmo assim");
    assert_eq!(run(ana.engine.backup_status(&ana.session)).unwrap().pending, 1);
    assert_eq!(run(ana.engine.back_up(&ana.session)), Err(EngineError::Server(Refusal::BackupFull)));
    world.0.borrow_mut().backup_refuses = false;
    ana.back_up_all();
    assert_eq!(run(ana.engine.backup_status(&ana.session)).unwrap().records, 452);
}

// -- the account key (docs/e2ee.md §15) -----------------------------------------------------

#[test]
fn the_account_key_signs_the_person_s_devices_and_settles_their_safety_number() {
    let (world, mut ana, mut bruno) = pair();
    let mut laptop = app(&world, "ana");
    laptop.open();
    ana.open();
    bruno.open();
    run(bruno.engine.verify(CONV, "ana")).unwrap();

    // Ana turns the backup on: her account key signs the PC and the laptop, which were in
    // the PC's group. Bruno is told once that Ana's number changed (it is now her key).
    let key = run(ana.engine.enable_backup(&ana.session)).unwrap();
    let told = notices_in(&bruno.open());
    assert!(told.contains(&NoticeKind::VerificationChanged { user: "ana".into() }), "{told:?}");
    assert!(!told.iter().any(|n| matches!(n, NoticeKind::Suspicious { .. })), "nobody is removed: {told:?}");
    assert_eq!(run(bruno.engine.trust(CONV, "ana")).unwrap(), Trust::Changed);
    assert!(run(bruno.engine.has_account_key("ana")).unwrap());
    assert!(!run(ana.engine.has_account_key("bruno")).unwrap());
    // The laptop is still in, and reads.
    ana.say("com a chave da conta");
    assert_eq!(texts_in(&laptop.open()), ["com a chave da conta"]);
    // Both sides read the same number, and Bruno compares again.
    ana.open();
    assert_eq!(run(ana.engine.safety_number(CONV, "bruno")).unwrap(), run(bruno.engine.safety_number(CONV, "ana")).unwrap());
    run(bruno.engine.verify(CONV, "ana")).unwrap();
    let number = run(bruno.engine.safety_number(CONV, "ana")).unwrap();

    // A new device of Ana's stays out until the recovery key is typed on it.
    let mut tablet = app(&world, "ana");
    assert_eq!(run(tablet.engine.check(&tablet.session, CONV)).unwrap_err(), EngineError::NotSigned);
    assert_eq!(run(tablet.engine.enable(&tablet.session, CONV, true)).unwrap_err(), EngineError::NotSigned);
    run(tablet.engine.open_backup(&tablet.session, &key.to_text())).unwrap();
    tablet.open();
    ana.say("para o tablet");
    assert_eq!(texts_in(&tablet.open()), ["para o tablet"]);

    // For Bruno, a new device of Ana's changes nothing any more: same number, still verified.
    let seen = notices_in(&bruno.open());
    assert!(!seen.iter().any(|n| matches!(n, NoticeKind::VerificationChanged { .. } | NoticeKind::Suspicious { .. })), "{seen:?}");
    assert_eq!(run(bruno.engine.safety_number(CONV, "ana")).unwrap(), number);
    assert_eq!(run(bruno.engine.trust(CONV, "ana")).unwrap(), Trust::Verified);
}

#[test]
fn a_device_without_the_account_s_signature_is_removed_with_a_warning() {
    let (world, mut ana, mut bruno) = pair();
    run(ana.engine.enable_backup(&ana.session)).unwrap();
    bruno.open();

    // A device under Ana's name, to which the server hides that Ana has an account key:
    // it joins, unsigned.
    let mut rogue = app(&world, "ana");
    world.0.borrow_mut().hide_account_keys.insert(rogue.session.id);
    rogue.open();
    let device = rogue.device();

    let seen = notices_in(&bruno.open());
    assert!(seen.contains(&NoticeKind::Suspicious { user: "ana".into(), device, problem: "unsigned".into() }), "{seen:?}");
    ana.open();
    ana.say("não para o intruso");
    assert_eq!(texts_in(&bruno.open()), ["não para o intruso"]);
    assert!(!rogue.texts().contains(&"não para o intruso".to_string()));
}

/// The kinds of the items in the conversation's sequence, in order.
fn sequence(world: &World) -> Vec<String> {
    world.0.borrow().conversations[CONV].events.iter().map(|e| e.kind.clone()).collect()
}

#[test]
fn an_account_key_this_device_knew_that_changes_or_goes_is_always_told() {
    let (world, mut ana, mut bruno) = pair();
    let about_keys = |seen: &[NoticeKind]| -> Vec<NoticeKind> {
        seen.iter().filter(|n| matches!(n, NoticeKind::AccountKeyChanged { .. } | NoticeKind::VerificationChanged { .. })).cloned().collect()
    };
    let changed = NoticeKind::AccountKeyChanged { user: "ana".into() };

    // Ana turns the backup on. Bruno, who never compared numbers with her, learns her
    // account key: the first time, there is nothing to say.
    run(ana.engine.enable_backup(&ana.session)).unwrap();
    assert!(about_keys(&notices_in(&bruno.open())).is_empty());
    assert!(run(bruno.engine.has_account_key("ana")).unwrap());

    // The server stops listing her key to him: her devices now count without it. That is
    // what it does before adding a device of its own in her name, so it is said, once.
    world.0.borrow_mut().hide_account_keys.insert(bruno.session.id);
    assert_eq!(about_keys(&notices_in(&bruno.open())), [changed.clone()]);
    assert!(about_keys(&notices_in(&bruno.open())).is_empty());
    assert!(!run(bruno.engine.has_account_key("ana")).unwrap());
    // It stays in the conversation's lines, where the app shows it.
    let kept: Vec<NoticeKind> = run(bruno.engine.store().clone().notices(CONV)).unwrap().into_iter().map(|n| n.kind).collect();
    assert_eq!(kept.iter().filter(|n| **n == changed).count(), 1);

    // Listed again: known from now on, nothing to say. Replaced by another: said.
    world.0.borrow_mut().hide_account_keys.remove(&bruno.session.id);
    assert!(about_keys(&notices_in(&bruno.open())).is_empty());
    world.0.borrow_mut().account_keys.insert("ana".into(), vec![7; 32]);
    assert_eq!(about_keys(&notices_in(&bruno.open())), [changed]);

    // Ana is told nothing about her own key by this.
    let hers: Vec<NoticeKind> = run(ana.engine.store().clone().notices(CONV)).unwrap().into_iter().map(|n| n.kind).collect();
    assert!(about_keys(&hers).is_empty(), "{hers:?}");
}

#[test]
fn someone_who_compared_numbers_is_told_as_before_and_not_twice() {
    let (world, mut ana, mut bruno) = pair();
    run(ana.engine.enable_backup(&ana.session)).unwrap();
    bruno.open();
    run(bruno.engine.verify(CONV, "ana")).unwrap();
    assert_eq!(run(bruno.engine.trust(CONV, "ana")).unwrap(), Trust::Verified);

    world.0.borrow_mut().hide_account_keys.insert(bruno.session.id);
    let told = notices_in(&bruno.open());
    assert!(told.contains(&NoticeKind::VerificationChanged { user: "ana".into() }), "{told:?}");
    assert!(!told.iter().any(|n| matches!(n, NoticeKind::AccountKeyChanged { .. })), "{told:?}");
    assert_eq!(run(bruno.engine.trust(CONV, "ana")).unwrap(), Trust::Changed);
}

#[test]
fn a_device_gets_in_under_a_hidden_account_key_only_after_it_was_said() {
    let (world, mut ana, mut bruno) = pair();
    run(ana.engine.enable_backup(&ana.session)).unwrap();
    bruno.open();

    // The server hides Ana's key from Bruno, and from a device it puts in under her name.
    let mut rogue = app(&world, "ana");
    world.0.borrow_mut().hide_account_keys.extend([bruno.session.id, rogue.session.id]);
    rogue.open();
    let device = rogue.device();

    // Bruno cannot refuse it (turning the backup off looks the same), but he reads, in
    // the conversation, that her key is gone and that a device of hers came in.
    let told = notices_in(&bruno.open());
    assert!(told.contains(&NoticeKind::AccountKeyChanged { user: "ana".into() }), "{told:?}");
    assert!(told.iter().any(|n| matches!(n, NoticeKind::DeviceAdded { user, device: d, .. } if user == "ana" && *d == device)), "{told:?}");
    // Ana's own app, which the server does not lie to, removes it.
    let seen = notices_in(&ana.open());
    assert!(seen.contains(&NoticeKind::Suspicious { user: "ana".into(), device, problem: "unsigned".into() }), "{seen:?}");
}

#[test]
fn an_account_key_change_is_told_in_every_conversation_with_them() {
    const C2: &str = "9a1e3f0c-2d7b-4e5f-8a90-5f601b2c3d4e";
    let (world, mut ana, mut bruno) = pair();
    world.conversation(C2, &["ana", "bruno"]);
    run(ana.engine.enable(&ana.session, C2, false)).expect("C2 encrypted");
    run(bruno.engine.check(&bruno.session, C2)).expect("bruno joins C2");

    run(ana.engine.enable_backup(&ana.session)).unwrap();
    bruno.open();
    run(bruno.engine.check(&bruno.session, C2)).unwrap();
    assert!(run(bruno.engine.has_account_key("ana")).unwrap());

    // The server stops listing Ana's key to Bruno; he reviews the first conversation.
    let changed = NoticeKind::AccountKeyChanged { user: "ana".into() };
    world.0.borrow_mut().hide_account_keys.insert(bruno.session.id);
    assert!(notices_in(&bruno.open()).contains(&changed));

    // Then a device of the server's, under her name, enters the second one.
    let mut rogue = app(&world, "ana");
    world.0.borrow_mut().hide_account_keys.insert(rogue.session.id);
    run(rogue.engine.check(&rogue.session, C2)).expect("rogue joins C2");
    let device = rogue.device();
    let told = notices_in(&run(bruno.engine.check(&bruno.session, C2)).unwrap());
    assert!(told.iter().any(|n| matches!(n, NoticeKind::DeviceAdded { user, device: d, .. } if user == "ana" && *d == device)), "{told:?}");

    // The second conversation has the line too, once, where the app shows it.
    let kept: Vec<NoticeKind> = run(bruno.engine.store().clone().notices(C2)).unwrap().into_iter().map(|n| n.kind).collect();
    assert_eq!(kept.iter().filter(|n| **n == changed).count(), 1, "{kept:?}");
    assert!(!told.contains(&changed), "not told again when the second conversation is reviewed: {told:?}");
}

#[test]
fn nothing_is_sent_to_a_group_that_changed_before_it_is_looked_at() {
    let (world, mut ana, mut bruno) = pair();
    // Someone outside the conversation got the group information and joined.
    let mut mallory = app(&world, "mallory");
    mallory.open();

    // Ana reads that commit, and the server does not answer when she asks who should be
    // in the group: the review does not happen.
    world.0.borrow_mut().refuse_devices.insert(ana.session.id);
    assert!(run(ana.engine.sync(&ana.session, CONV)).is_err());
    // She sends nothing into that group, however many times it is tried.
    let before = sequence(&world);
    for _ in 0..2 {
        assert!(run(ana.engine.send(&ana.session, CONV, &Envelope::text("segredo"), None)).is_err());
    }
    assert_eq!(sequence(&world), before);

    // The server answers again: the intruder is removed first, then the message goes.
    world.0.borrow_mut().refuse_devices.remove(&ana.session.id);
    ana.say("só entre nós");
    let after = sequence(&world);
    assert_eq!(after[before.len()..], ["commit", "message"], "{after:?}");
    assert_eq!(texts_in(&bruno.open()), ["só entre nós"]);
    assert!(mallory.texts().is_empty());
}

#[test]
fn a_group_left_unreviewed_still_gets_nothing_after_a_restart() {
    let (world, mut ana, mut bruno) = pair();
    let mut mallory = app(&world, "mallory");
    mallory.open();

    // Ana reads the commit; the review fails, and the app closes before another one.
    world.0.borrow_mut().refuse_devices.insert(ana.session.id);
    assert!(run(ana.engine.sync(&ana.session, CONV)).is_err());
    let before = sequence(&world);
    let saved = ana.engine.store().clone();
    let session = ana.session;
    drop(ana.engine);

    // Opened again on the same store, with the server still not answering: nothing goes.
    let mut engine = run(Engine::open(&session, saved, "ana", new_id)).expect("reopens");
    assert!(run(engine.send(&session, CONV, &Envelope::text("segredo"), None)).is_err());
    assert_eq!(sequence(&world), before);

    // Once the server answers, the review removes the intruder before the message.
    world.0.borrow_mut().refuse_devices.remove(&session.id);
    run(engine.send(&session, CONV, &Envelope::text("só entre nós"), None)).expect("sent after the review");
    let after = sequence(&world);
    assert_eq!(after[before.len()..], ["commit", "message"], "{after:?}");
    assert_eq!(texts_in(&bruno.open()), ["só entre nós"]);
    assert!(mallory.texts().is_empty());
}

#[test]
fn a_backup_from_before_the_account_key_gets_one_when_opened() {
    let (world, mut ana, _bruno) = pair();
    let key = run(ana.engine.enable_backup(&ana.session)).unwrap();
    // As an older app left it: the backup, without the account key.
    world.0.borrow_mut().account_keys.remove("ana");
    let mut laptop = app(&world, "ana");
    run(laptop.engine.open_backup(&laptop.session, &key.to_text())).unwrap();
    assert!(world.0.borrow().account_keys.contains_key("ana"), "the opening device put it there");
    let laptop_device = laptop.device();
    assert!(world.0.borrow().signatures.contains_key(&laptop_device), "and signed itself");
    laptop.open();
}

// -- calls (docs/e2ee.md §16) ------------------------------------------------------------------

#[test]
fn everyone_in_the_conversation_gets_the_same_call_key_and_a_new_one_when_the_group_changes() {
    let (world, mut ana, mut bruno) = pair();
    ana.open();
    bruno.open();
    let from_ana = run(ana.engine.call_key(CONV)).unwrap();
    let from_bruno = run(bruno.engine.call_key(CONV)).unwrap();
    assert_eq!(from_ana, from_bruno);
    assert_eq!(from_ana.key.len(), 32);
    assert_eq!(from_ana.index(), (from_ana.epoch % 16) as u32);
    assert!(format!("{from_ana:?}").contains("key: …"), "the key never shows in a log");

    // Someone outside the conversation has nothing to compute it from.
    let mut carla = app(&world, "carla");
    assert_eq!(run(carla.engine.call_key(CONV)).unwrap_err(), EngineError::NotEncrypted);

    // A device joins: a new epoch, a new key, and everyone in it agrees again.
    let mut laptop = app(&world, "ana");
    laptop.open();
    ana.open();
    bruno.open();
    let after = run(ana.engine.call_key(CONV)).unwrap();
    assert_ne!(after.key, from_ana.key);
    assert!(after.epoch > from_ana.epoch);
    assert_eq!(run(bruno.engine.call_key(CONV)).unwrap(), after);
    assert_eq!(run(laptop.engine.call_key(CONV)).unwrap(), after);

    // Asked from a call: the key when the conversation is encrypted, none when it is not.
    assert_eq!(run(bruno.engine.call_key_if_encrypted(&bruno.session, CONV)).unwrap(), Some(after));
    world.conversation("plain", &["ana", "bruno"]);
    assert_eq!(run(bruno.engine.call_key_if_encrypted(&bruno.session, "plain")).unwrap(), None);
}


// -- across instances (docs/federation.md section 9) -------------------------------------------

/// Ana, of the instance that hosts the conversation, and Bruno, of `b.example`.
fn across() -> (World, App, App) {
    let world = World::default();
    world.0.borrow_mut().remote.insert("bruno".into(), "b.example".into());
    world.conversation(CONV, &["ana", "bruno"]);
    let (ana, bruno) = (app(&world, "ana"), app(&world, "bruno"));
    (world, ana, bruno)
}

#[test]
fn someone_of_another_instance_is_in_the_group_under_their_instance_s_name() {
    let (world, mut ana, mut bruno) = across();
    // His app also published the set for conversations hosted elsewhere.
    assert!(world.0.borrow().federated_packages.get(&bruno.device()).is_some_and(|(one_time, last)| !one_time.is_empty() && last.is_some()));

    run(ana.engine.enable(&ana.session, CONV, false)).expect("encryption turns on");
    bruno.open();
    ana.say("oi, daqui");
    assert_eq!(texts_in(&bruno.open()), ["oi, daqui"]);
    bruno.say("oi, de b.example");
    assert_eq!(texts_in(&ana.open()), ["oi, de b.example"]);

    // His own message is his, by the name the conversation knows him by, on both sides.
    let read = |app: &App| run(app.engine.store().clone().messages(CONV)).unwrap();
    assert_eq!(read(&bruno)[1].author, "bruno@b.example");
    assert_eq!(read(&ana)[1].author, "bruno@b.example");

    // The two read the same safety number, and nobody is warned about a device.
    let from_ana = run(ana.engine.safety_number(CONV, "bruno@b.example")).unwrap();
    let from_bruno = run(bruno.engine.safety_number(CONV, "ana")).unwrap();
    assert_eq!(from_ana.digits, from_bruno.digits);
    assert!(notices_in(&ana.open()).is_empty());
    assert!(notices_in(&bruno.open()).is_empty());
}

#[test]
fn a_new_device_of_someone_of_another_instance_joins_from_outside_under_that_name() {
    let (world, mut ana, mut bruno) = across();
    run(ana.engine.enable(&ana.session, CONV, false)).unwrap();
    bruno.open();

    let mut laptop = app(&world, "bruno");
    assert!(laptop.open().is_empty(), "it joins with nobody's help");
    let added = NoticeKind::DeviceAdded {
        user: "bruno@b.example".into(),
        device: laptop.device(),
        by: format!("bruno@b.example/{}", laptop.device()),
    };
    assert_eq!(notices_in(&ana.open()), [added.clone()]);
    assert_eq!(notices_in(&bruno.open()), [added]);

    laptop.say("do notebook");
    assert_eq!(texts_in(&ana.open()), ["do notebook"]);
    assert_eq!(texts_in(&bruno.open()), ["do notebook"]);
}
