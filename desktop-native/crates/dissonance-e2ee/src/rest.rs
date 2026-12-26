//! The server's API for end-to-end encryption (docs/e2ee.md §14), spoken once for every
//! client: which request each thing the engine asks is, and how to read the answer.
//!
//! A client brings one function, [`Transport::request`]: "make this request as the
//! signed-in session and give me the JSON it answered". [`Rest`] turns that into the
//! engine's [`Server`]. Bytes travel as base64.

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::engine::{
    Append, BackupInfo, BackupPage, BackupRecord, Claimed, Enable, Event, FederatedKeyPackages, GroupState, KeyPackageStatus, Page, Refusal,
    Roster, Server,
    WaitingWelcome,
};
use crate::{Identity, Member};

/// How many items of a conversation's sequence are asked for at a time.
const PAGE: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Delete => "DELETE",
        }
    }
}

/// A request that did not get a 2xx answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// The status the server answered with; None when it was never reached.
    pub status: Option<u16>,
    /// The `error` field of the answer, when it had one (`wrong_epoch`, `conflict`, …).
    pub code: Option<String>,
    /// What happened, in words for a person.
    pub message: String,
}

impl Failure {
    /// The failure of an answer with this status and body. `message` is used when the
    /// body does not say what went wrong.
    pub fn of_answer(status: u16, body: &Value, message: impl FnOnce() -> String) -> Self {
        let code = body.get("error").and_then(Value::as_str).map(str::to_string);
        let message = code.clone().unwrap_or_else(message);
        Self { status: Some(status), code, message }
    }
}

/// How a client makes a request to its server, as the signed-in session.
#[allow(async_fn_in_trait)]
pub trait Transport {
    /// `path` starts with `/api/`. `Ok` is the JSON of a 2xx answer (`Null` when it had
    /// no body); anything else is a [`Failure`].
    async fn request(&self, method: Method, path: &str, body: Option<&Value>) -> Result<Value, Failure>;
}

impl<T: Transport> Transport for &T {
    async fn request(&self, method: Method, path: &str, body: Option<&Value>) -> Result<Value, Failure> {
        (*self).request(method, path, body).await
    }
}

/// The server, reached through a client's [`Transport`].
pub struct Rest<T>(pub T);

fn encode(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

fn decode(text: &str) -> Option<Vec<u8>> {
    B64.decode(text).ok()
}

/// What the engine needs to know of a refusal; the rest stays as words for a person.
fn refusal(failure: Failure) -> Refusal {
    match (failure.status, failure.code.as_deref()) {
        (Some(409), Some("wrong_epoch")) => Refusal::WrongEpoch,
        (Some(409), Some("conflict")) => Refusal::Conflict,
        (Some(409), Some("device_exists")) => Refusal::DeviceExists,
        (Some(409), Some("no_backup") | Some("no_account_key")) => Refusal::NoBackup,
        (Some(413), Some("backup_full")) => Refusal::BackupFull,
        _ => Refusal::Other(failure.message),
    }
}

fn unreadable(what: &str) -> Refusal {
    Refusal::Other(format!("the server sent {what} this app cannot read"))
}

/// Reads an answer (or its `data` field) as `T`.
fn read<T: DeserializeOwned>(value: Value, what: &str) -> Result<T, Refusal> {
    serde_json::from_value(value).map_err(|_| unreadable(what))
}

fn data(mut answer: Value) -> Value {
    answer.get_mut("data").map(Value::take).unwrap_or(Value::Null)
}

// -- what the server sends ------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireDevice {
    user: String,
    device: String,
    /// The person's instance, in a conversation across instances when it is not the hub
    /// (docs/federation.md 9.3).
    #[serde(default)]
    domain: Option<String>,

    signature_key: String,
    /// Its signature by its person's account key, and that key (docs/e2ee.md §15). Absent
    /// from servers before the account key.
    #[serde(default)]
    account_signature: Option<String>,
    #[serde(default)]
    account_key: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireKeyPackages {
    count: usize,
    last_resort: bool,
    max: usize,
    /// The set for conversations hosted by other instances, while this one talks to them.
    #[serde(default)]
    federated: Option<WireFederated>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireFederated {
    count: usize,
    last_resort: bool,
    domain: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireRegistered {
    key_packages: WireKeyPackages,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireClaimed {
    device: String,
    key_package: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireState {
    generation: u32,
    group: String,
    epoch: u64,
    seq: u64,
    /// Absent where the server leaves it out (pages of the sequence, refusals).
    #[serde(default)]
    group_info: Option<String>,
    /// How the conversation names this person, across instances.
    #[serde(default)]
    you: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireEvent {
    seq: u64,
    generation: u32,
    kind: String,
    epoch: u64,
    /// Absent once the message it carried was deleted.
    #[serde(default)]
    data: Option<String>,
    #[serde(default)]
    sender_id: Option<String>,
    /// The sender as the conversation names them, across instances: what MLS proves.
    #[serde(default)]
    sender_person: Option<String>,
    #[serde(default)]
    sender_device: Option<String>,
    #[serde(default)]
    message_id: Option<String>,
    /// The message a "message" item created, as the server shows it (no text).
    #[serde(default)]
    message: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WirePage {
    events: Vec<WireEvent>,
    has_more: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireWelcome {
    id: String,
    conversation_id: String,
    generation: u32,
    seq: u64,
    welcome: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireBackup {
    version: u8,
    wrapped_root: String,
    #[serde(default)]
    account_key: Option<String>,
    records: u64,
    bytes: u64,
    max_bytes: u64,
}

#[derive(Deserialize)]
struct WireRecord {
    id: String,
    data: String,
    seq: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireRecords {
    records: Vec<WireRecord>,
    has_more: bool,
}

impl From<WireState> for GroupState {
    fn from(s: WireState) -> Self {
        Self { generation: s.generation, group: s.group, epoch: s.epoch, seq: s.seq, group_info: s.group_info.as_deref().and_then(decode), you: s.you }
    }
}

impl From<WireEvent> for Event {
    fn from(e: WireEvent) -> Self {
        Self {
            seq: e.seq,
            generation: e.generation,
            kind: e.kind,
            epoch: e.epoch,
            data: e.data.as_deref().and_then(decode),
            // Across instances the conversation's name for the sender, which MLS proves;
            // else the account id, which is the same thing.
            sender_id: e.sender_person.or(e.sender_id),
            sender_device: e.sender_device,
            message_id: e.message_id,
            message: e.message,
        }
    }
}

/// An item of a conversation's sequence as the server sends it: in an answer, and in the
/// `e2ee_event` it pushes on the conversation's channel. None when it is not one.
pub fn event(payload: &Value) -> Option<Event> {
    WireEvent::deserialize(payload).ok().map(Into::into)
}

// -- the requests ---------------------------------------------------------------------------

impl<T: Transport> Server for Rest<T> {
    async fn register_device(&self, id: &str, signature_key: &[u8]) -> Result<KeyPackageStatus, Refusal> {
        let body = json!({ "id": id, "signatureKey": encode(signature_key) });
        let answer = match self.0.request(Method::Post, "/api/e2ee/device", Some(&body)).await {
            Ok(answer) => answer,
            // A server from before end-to-end encryption has no such route.
            Err(Failure { status: Some(404), .. }) => return Err(Refusal::Unsupported),
            Err(failure) => return Err(refusal(failure)),
        };
        let registered: WireRegistered = read(data(answer), "a device")?;
        let status = registered.key_packages;
        Ok(KeyPackageStatus {
            count: status.count,
            last_resort: status.last_resort,
            max: status.max,
            federated: status.federated.map(|f| FederatedKeyPackages { count: f.count, last_resort: f.last_resort, domain: f.domain }),
        })
    }

    async fn delete_device(&self) -> Result<(), Refusal> {
        self.0.request(Method::Delete, "/api/e2ee/device", None).await.map(|_| ()).map_err(refusal)
    }

    async fn publish_key_packages(&self, packages: &[Vec<u8>], last_resort: Option<&[u8]>, federated: bool) -> Result<(), Refusal> {
        let mut body = json!({ "keyPackages": packages.iter().map(|p| encode(p)).collect::<Vec<_>>() });
        if let Some(last_resort) = last_resort {
            body["lastResort"] = encode(last_resort).into();
        }
        if federated {
            body["federated"] = true.into();
        }
        self.0.request(Method::Post, "/api/e2ee/key-packages", Some(&body)).await.map(|_| ()).map_err(refusal)
    }

    async fn devices(&self, conversation_id: &str) -> Result<Roster, Refusal> {
        let answer = self.0.request(Method::Get, &format!("/api/dm/{conversation_id}/e2ee/devices"), None).await.map_err(refusal)?;
        let listed: Vec<WireDevice> = read(data(answer), "a list of devices")?;
        let mut roster = Roster::default();
        for d in &listed {
            let identity = match &d.domain {
                Some(domain) => Identity::remote(&d.user, domain, &d.device),
                None => Identity::new(&d.user, &d.device),
            }
            .map_err(|_| unreadable("a device"))?;
            let signature_key = decode(&d.signature_key).ok_or_else(|| unreadable("a device"))?;
            // Something that does not decode is no signature, and no account key: a device
            // of someone with one is then not counted, which is the safe side.
            if let Some(signature) = d.account_signature.as_deref().and_then(decode) {
                roster.signatures.insert(identity.clone(), signature);
            }
            if let Some(key) = d.account_key.as_deref().and_then(decode) {
                roster.account_keys.insert(identity.person(), key);
            }
            roster.devices.push(Member { identity, signature_key });
        }
        Ok(roster)
    }

    async fn sign_devices(&self, signatures: &[(String, Vec<u8>)]) -> Result<(), Refusal> {
        let signatures: Vec<Value> = signatures.iter().map(|(device, signature)| json!({ "device": device, "signature": encode(signature) })).collect();
        let body = json!({ "signatures": signatures });
        self.0.request(Method::Post, "/api/e2ee/device-signatures", Some(&body)).await.map(|_| ()).map_err(refusal)
    }

    async fn members(&self, conversation_id: &str) -> Result<Vec<String>, Refusal> {
        let answer = self.0.request(Method::Get, &format!("/api/dm/{conversation_id}"), None).await.map_err(refusal)?;
        let conversation = data(answer);
        let members = conversation.get("members").and_then(Value::as_array).ok_or_else(|| unreadable("a conversation"))?;
        // Across instances each member also has `person`, how the conversation names them.
        Ok(members
            .iter()
            .filter_map(|m| m.get("person").or_else(|| m.get("id")).and_then(Value::as_str).map(str::to_string))
            .collect())
    }

    async fn claim_key_packages(&self, conversation_id: &str, devices: &[String]) -> Result<Vec<Claimed>, Refusal> {
        let body = json!({ "devices": devices });
        let answer =
            self.0.request(Method::Post, &format!("/api/dm/{conversation_id}/e2ee/key-packages"), Some(&body)).await.map_err(refusal)?;
        let claimed: Vec<WireClaimed> = read(data(answer), "key packages")?;
        Ok(claimed.into_iter().filter_map(|c| Some(Claimed { key_package: decode(&c.key_package)?, device: c.device })).collect())
    }

    async fn state(&self, conversation_id: &str) -> Result<Option<GroupState>, Refusal> {
        let answer = self.0.request(Method::Get, &format!("/api/dm/{conversation_id}/e2ee"), None).await.map_err(refusal)?;
        let state: Option<WireState> = read(data(answer), "a conversation's encryption")?;
        Ok(state.map(Into::into))
    }

    async fn enable(&self, conversation_id: &str, request: &Enable) -> Result<GroupState, Refusal> {
        let body = json!({
            "generation": request.generation,
            "epoch": request.epoch,
            "groupInfo": encode(&request.group_info),
            "welcome": encode(&request.welcome),
            "devices": request.devices,
        });
        let answer = self.0.request(Method::Post, &format!("/api/dm/{conversation_id}/e2ee"), Some(&body)).await.map_err(refusal)?;
        let state: WireState = read(data(answer), "a conversation's encryption")?;
        Ok(state.into())
    }

    async fn events(&self, conversation_id: &str, after: u64) -> Result<Page, Refusal> {
        let path = format!("/api/dm/{conversation_id}/e2ee/events?after={after}&limit={PAGE}");
        let answer = self.0.request(Method::Get, &path, None).await.map_err(refusal)?;
        let page: WirePage = read(answer, "a page of the conversation")?;
        Ok(Page { events: page.events.into_iter().map(Into::into).collect(), has_more: page.has_more })
    }

    async fn append(&self, conversation_id: &str, item: &Append) -> Result<Event, Refusal> {
        let mut body = json!({
            "kind": item.kind,
            "generation": item.generation,
            "epoch": item.epoch,
            "data": encode(&item.data),
        });
        if let Some(reply_to) = &item.reply_to {
            body["replyToId"] = reply_to.clone().into();
        }
        if let Some(message_id) = &item.message_id {
            body["messageId"] = message_id.clone().into();
        }
        if let Some(group_info) = &item.group_info {
            body["groupInfo"] = encode(group_info).into();
        }
        if !item.attachments.is_empty() {
            body["attachments"] = item.attachments.clone().into();
        }
        let answer = self.0.request(Method::Post, &format!("/api/dm/{conversation_id}/e2ee/events"), Some(&body)).await.map_err(refusal)?;
        let event: WireEvent = read(data(answer), "an item of the conversation")?;
        Ok(event.into())
    }

    async fn welcomes(&self) -> Result<Vec<WaitingWelcome>, Refusal> {
        let answer = self.0.request(Method::Get, "/api/e2ee/welcomes", None).await.map_err(refusal)?;
        let waiting: Vec<WireWelcome> = read(data(answer), "the welcomes")?;
        Ok(waiting
            .into_iter()
            .filter_map(|w| {
                Some(WaitingWelcome {
                    welcome: decode(&w.welcome)?,
                    id: w.id,
                    conversation_id: w.conversation_id,
                    generation: w.generation,
                    seq: w.seq,
                })
            })
            .collect())
    }

    async fn ack_welcome(&self, id: &str) -> Result<(), Refusal> {
        self.0.request(Method::Delete, &format!("/api/e2ee/welcomes/{id}"), None).await.map(|_| ()).map_err(refusal)
    }

    async fn backup(&self) -> Result<Option<BackupInfo>, Refusal> {
        let answer = self.0.request(Method::Get, "/api/e2ee/backup", None).await.map_err(refusal)?;
        let backup: Option<WireBackup> = read(data(answer), "the backup")?;
        backup
            .map(|b| {
                Ok(BackupInfo {
                    version: b.version,
                    wrapped_root: decode(&b.wrapped_root).ok_or_else(|| unreadable("the backup"))?,
                    account_key: match b.account_key {
                        Some(key) => Some(decode(&key).ok_or_else(|| unreadable("the backup"))?),
                        None => None,
                    },
                    records: b.records,
                    bytes: b.bytes,
                    max_bytes: b.max_bytes,
                })
            })
            .transpose()
    }

    async fn put_backup(&self, version: u8, wrapped_root: &[u8], account_key: Option<&[u8]>) -> Result<(), Refusal> {
        let mut body = json!({ "version": version, "wrappedRoot": encode(wrapped_root) });
        if let Some(key) = account_key {
            body["accountKey"] = encode(key).into();
        }
        self.0.request(Method::Put, "/api/e2ee/backup", Some(&body)).await.map(|_| ()).map_err(refusal)
    }

    async fn delete_backup(&self) -> Result<(), Refusal> {
        self.0.request(Method::Delete, "/api/e2ee/backup", None).await.map(|_| ()).map_err(refusal)
    }

    async fn write_backup(&self, records: &[(String, Option<Vec<u8>>)]) -> Result<(), Refusal> {
        let records: Vec<Value> = records.iter().map(|(id, data)| json!({ "id": id, "data": data.as_deref().map(encode) })).collect();
        let body = json!({ "records": records });
        self.0.request(Method::Post, "/api/e2ee/backup/records", Some(&body)).await.map(|_| ()).map_err(refusal)
    }

    async fn backup_records(&self, after: u64, limit: usize) -> Result<BackupPage, Refusal> {
        let path = format!("/api/e2ee/backup/records?after={after}&limit={limit}");
        let answer = self.0.request(Method::Get, &path, None).await.map_err(refusal)?;
        let page: WireRecords = read(answer, "the backup's records")?;
        let records = page
            .records
            .into_iter()
            .map(|r| Some(BackupRecord { data: decode(&r.data)?, id: r.id, seq: r.seq }))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| unreadable("a record of the backup"))?;
        Ok(BackupPage { records, has_more: page.has_more })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::future::Future;
    use std::task::{Context, Poll, Waker};

    /// Answers each request with the next of the answers it was given, and keeps what
    /// was asked.
    struct Script {
        answers: RefCell<Vec<Result<Value, Failure>>>,
        asked: RefCell<Vec<(Method, String, Option<Value>)>>,
    }

    impl Script {
        fn answering(answer: Result<Value, Failure>) -> Rest<Script> {
            Rest(Script { answers: RefCell::new(vec![answer]), asked: RefCell::new(Vec::new()) })
        }
    }

    impl Transport for Script {
        async fn request(&self, method: Method, path: &str, body: Option<&Value>) -> Result<Value, Failure> {
            self.asked.borrow_mut().push((method, path.to_string(), body.cloned()));
            self.answers.borrow_mut().remove(0)
        }
    }

    fn run<F: Future>(future: F) -> F::Output {
        let mut future = std::pin::pin!(future);
        match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("a scripted answer waited"),
        }
    }

    fn asked(rest: &Rest<Script>) -> (Method, String, Option<Value>) {
        rest.0.asked.borrow()[0].clone()
    }

    fn refused(status: u16, code: &str) -> Result<Value, Failure> {
        Err(Failure::of_answer(status, &json!({ "error": code }), || "server error".into()))
    }

    #[test]
    fn a_device_registers_with_its_id_and_key() {
        let rest = Script::answering(Ok(json!({
            "data": { "device": "d1", "user": "u1", "signatureKey": "AQID", "keyPackages": { "count": 3, "lastResort": true, "max": 100 } }
        })));
        let status = run(rest.register_device("d1", &[1, 2, 3])).unwrap();
        assert_eq!(status, KeyPackageStatus { count: 3, last_resort: true, max: 100, federated: None });
        assert_eq!(asked(&rest), (Method::Post, "/api/e2ee/device".into(), Some(json!({ "id": "d1", "signatureKey": "AQID" }))));

        // While the instance talks to others: the second set, and the domain it names.
        let rest = Script::answering(Ok(json!({
            "data": { "device": "d1", "keyPackages": { "count": 3, "lastResort": true, "max": 100,
                "federated": { "count": 0, "lastResort": false, "domain": "a.example" } } }
        })));
        let status = run(rest.register_device("d1", &[1, 2, 3])).unwrap();
        assert_eq!(status.federated, Some(FederatedKeyPackages { count: 0, last_resort: false, domain: "a.example".into() }));
    }

    #[test]
    fn refusals_the_engine_acts_on_are_told_apart() {
        let register = |answer| run(Script::answering(answer).register_device("d1", &[1])).unwrap_err();
        assert_eq!(register(refused(409, "device_exists")), Refusal::DeviceExists);
        assert_eq!(register(refused(404, "not_found")), Refusal::Unsupported);
        assert_eq!(register(refused(403, "forbidden")), Refusal::Other("forbidden".into()));

        let append = |answer| {
            let item = Append {
                kind: "message",
                generation: 0,
                epoch: 1,
                data: vec![1],
                reply_to: None,
                message_id: None,
                group_info: None,
                attachments: Vec::new(),
            };
            run(Script::answering(answer).append("c1", &item)).unwrap_err()
        };
        assert_eq!(append(refused(409, "wrong_epoch")), Refusal::WrongEpoch);
        assert_eq!(append(refused(409, "conflict")), Refusal::Conflict);
        // The same word under another status is not the refusal the engine knows.
        assert_eq!(append(refused(422, "wrong_epoch")), Refusal::Other("wrong_epoch".into()));
        let unreachable = Failure { status: None, code: None, message: "no network".into() };
        assert_eq!(append(Err(unreachable)), Refusal::Other("no network".into()));
    }

    #[test]
    fn key_packages_are_published_and_claimed() {
        let rest = Script::answering(Ok(json!({ "data": { "count": 2, "lastResort": true, "max": 100 } })));
        run(rest.publish_key_packages(&[vec![1], vec![2]], Some(&[3]), false)).unwrap();
        let body = json!({ "keyPackages": ["AQ==", "Ag=="], "lastResort": "Aw==" });
        assert_eq!(asked(&rest), (Method::Post, "/api/e2ee/key-packages".into(), Some(body)));
        let rest = Script::answering(Ok(json!({ "data": { "count": 1, "lastResort": false, "max": 100 } })));
        run(rest.publish_key_packages(&[vec![1]], None, true)).unwrap();
        let body = json!({ "keyPackages": ["AQ=="], "federated": true });
        assert_eq!(asked(&rest), (Method::Post, "/api/e2ee/key-packages".into(), Some(body)));

        let rest = Script::answering(Ok(json!({
            "data": [{ "user": "u2", "device": "d2", "keyPackage": "BAU=" }],
            "missing": ["d3"]
        })));
        let claimed = run(rest.claim_key_packages("c1", &["d2".into(), "d3".into()])).unwrap();
        assert_eq!(claimed, vec![Claimed { device: "d2".into(), key_package: vec![4, 5] }]);
        assert_eq!(asked(&rest), (Method::Post, "/api/dm/c1/e2ee/key-packages".into(), Some(json!({ "devices": ["d2", "d3"] }))));
    }

    #[test]
    fn devices_and_people_of_a_conversation() {
        let rest = Script::answering(Ok(json!({ "data": [{ "user": "u1", "device": "d1", "signatureKey": "AQID" }] })));
        let roster = run(rest.devices("c1")).unwrap();
        assert_eq!(roster.devices, vec![Member { identity: Identity::new("u1", "d1").unwrap(), signature_key: vec![1, 2, 3] }]);
        assert!(roster.signatures.is_empty() && roster.account_keys.is_empty());

        // With the account key (docs/e2ee.md §15): a signature per device, a key per person.
        let with_keys = Script::answering(Ok(json!({ "data": [
            { "user": "u1", "device": "d1", "signatureKey": "AQID", "accountSignature": "BAU=", "accountKey": "Bgc=" },
            { "user": "u2", "device": "d2", "signatureKey": "AQID", "accountSignature": null, "accountKey": null }
        ] })));
        let roster = run(with_keys.devices("c1")).unwrap();
        assert_eq!(roster.signatures.get(&Identity::new("u1", "d1").unwrap()), Some(&vec![4, 5]));
        assert_eq!(roster.account_keys.get("u1"), Some(&vec![6, 7]));
        assert_eq!((roster.signatures.len(), roster.account_keys.len()), (1, 1));

        let signing = Script::answering(Ok(json!({ "signed": 1 })));
        run(signing.sign_devices(&[("d1".into(), vec![1, 2])])).unwrap();
        let body = json!({ "signatures": [{ "device": "d1", "signature": "AQI=" }] });
        assert_eq!(asked(&signing), (Method::Post, "/api/e2ee/device-signatures".into(), Some(body)));
        assert_eq!(asked(&rest), (Method::Get, "/api/dm/c1/e2ee/devices".into(), None));

        // A device whose key does not decode is not skipped: the list is refused.
        let rest = Script::answering(Ok(json!({ "data": [{ "user": "u1", "device": "d1", "signatureKey": "?" }] })));
        assert!(run(rest.devices("c1")).is_err());

        let rest = Script::answering(Ok(json!({ "data": { "id": "c1", "members": [{ "id": "u1" }, { "id": "u2" }] } })));
        assert_eq!(run(rest.members("c1")).unwrap(), vec!["u1".to_string(), "u2".to_string()]);
        assert_eq!(asked(&rest), (Method::Get, "/api/dm/c1".into(), None));
    }

    #[test]
    fn a_conversation_s_encryption_is_read_and_turned_on() {
        assert_eq!(run(Script::answering(Ok(json!({ "data": null }))).state("c1")).unwrap(), None);

        let rest = Script::answering(Ok(json!({
            "data": { "protocol": "mls1", "generation": 1, "group": "c1:1", "epoch": 4, "seq": 9, "groupInfo": "AQI=" }
        })));
        let state = run(rest.state("c1")).unwrap().unwrap();
        assert_eq!(state, GroupState { generation: 1, group: "c1:1".into(), epoch: 4, seq: 9, group_info: Some(vec![1, 2]), you: None });
        assert_eq!(asked(&rest), (Method::Get, "/api/dm/c1/e2ee".into(), None));

        let rest = Script::answering(Ok(json!({ "data": { "generation": 0, "group": "c1:0", "epoch": 1, "seq": 0 } })));
        let request = Enable { generation: 0, epoch: 1, group_info: vec![1], welcome: vec![2], devices: vec!["d2".into()] };
        let state = run(rest.enable("c1", &request)).unwrap();
        assert_eq!(state.group_info, None);
        let body = json!({ "generation": 0, "epoch": 1, "groupInfo": "AQ==", "welcome": "Ag==", "devices": ["d2"] });
        assert_eq!(asked(&rest), (Method::Post, "/api/dm/c1/e2ee".into(), Some(body)));
    }

    #[test]
    fn the_sequence_is_read_in_pages_and_added_to() {
        let rest = Script::answering(Ok(json!({
            "events": [
                { "seq": 3, "generation": 0, "kind": "message", "epoch": 1, "data": "AQ==", "senderId": "u1", "senderDevice": "d1",
                  "messageId": "m1", "message": { "id": "m1" } },
                { "seq": 4, "generation": 0, "kind": "message", "epoch": 1, "data": null, "messageId": "m2" }
            ],
            "hasMore": true
        })));
        let page = run(rest.events("c1", 2)).unwrap();
        assert!(page.has_more);
        assert_eq!(page.events[0].data, Some(vec![1]));
        assert_eq!(page.events[0].sender_device.as_deref(), Some("d1"));
        assert_eq!(page.events[0].message, Some(json!({ "id": "m1" })));
        assert_eq!(page.events[1].data, None);
        assert_eq!(asked(&rest), (Method::Get, "/api/dm/c1/e2ee/events?after=2&limit=200".into(), None));

        let rest = Script::answering(Ok(json!({ "data": { "seq": 5, "generation": 0, "kind": "edit", "epoch": 1, "data": "AQ==" } })));
        let item = Append {
            kind: "edit",
            generation: 0,
            epoch: 1,
            data: vec![1],
            reply_to: Some("m0".into()),
            message_id: Some("m1".into()),
            group_info: Some(vec![2]),
            attachments: vec!["/uploads/a/f1.bin".into()],
        };
        assert_eq!(run(rest.append("c1", &item)).unwrap().seq, 5);
        let body = json!({
            "kind": "edit", "generation": 0, "epoch": 1, "data": "AQ==", "replyToId": "m0", "messageId": "m1", "groupInfo": "Ag==",
            "attachments": ["/uploads/a/f1.bin"]
        });
        assert_eq!(asked(&rest), (Method::Post, "/api/dm/c1/e2ee/events".into(), Some(body)));
    }

    #[test]
    fn welcomes_are_listed_and_dropped() {
        let rest = Script::answering(Ok(json!({
            "data": [{ "id": "w1", "conversationId": "c1", "generation": 0, "seq": 7, "welcome": "AQ==" }]
        })));
        let waiting = run(rest.welcomes()).unwrap();
        assert_eq!(waiting, vec![WaitingWelcome { id: "w1".into(), conversation_id: "c1".into(), generation: 0, seq: 7, welcome: vec![1] }]);
        assert_eq!(asked(&rest), (Method::Get, "/api/e2ee/welcomes".into(), None));

        let rest = Script::answering(Ok(Value::Null));
        run(rest.ack_welcome("w1")).unwrap();
        assert_eq!(asked(&rest), (Method::Delete, "/api/e2ee/welcomes/w1".into(), None));
    }

    #[test]
    fn the_backup_is_read_started_and_turned_off() {
        assert_eq!(run(Script::answering(Ok(json!({ "data": null }))).backup()).unwrap(), None);

        let rest = Script::answering(Ok(json!({
            "data": { "version": 1, "wrappedRoot": "AQI=", "records": 3, "bytes": 768, "maxBytes": 1000 }
        })));
        let info = run(rest.backup()).unwrap().unwrap();
        assert_eq!(info, BackupInfo { version: 1, wrapped_root: vec![1, 2], account_key: None, records: 3, bytes: 768, max_bytes: 1000 });
        assert_eq!(asked(&rest), (Method::Get, "/api/e2ee/backup".into(), None));

        let rest = Script::answering(Ok(json!({ "data": {} })));
        run(rest.put_backup(1, &[1, 2], None)).unwrap();
        assert_eq!(asked(&rest), (Method::Put, "/api/e2ee/backup".into(), Some(json!({ "version": 1, "wrappedRoot": "AQI=" }))));
        let rest = Script::answering(Ok(json!({ "data": {} })));
        run(rest.put_backup(1, &[1, 2], Some(&[3]))).unwrap();
        let body = json!({ "version": 1, "wrappedRoot": "AQI=", "accountKey": "Aw==" });
        assert_eq!(asked(&rest), (Method::Put, "/api/e2ee/backup".into(), Some(body)));

        let rest = Script::answering(Ok(Value::Null));
        run(rest.delete_backup()).unwrap();
        assert_eq!(asked(&rest), (Method::Delete, "/api/e2ee/backup".into(), None));
    }

    #[test]
    fn backup_records_are_written_and_read_in_pages() {
        let rest = Script::answering(Ok(json!({ "written": 2 })));
        run(rest.write_backup(&[("m:1".into(), Some(vec![1])), ("m:2".into(), None)])).unwrap();
        let body = json!({ "records": [{ "id": "m:1", "data": "AQ==" }, { "id": "m:2", "data": null }] });
        assert_eq!(asked(&rest), (Method::Post, "/api/e2ee/backup/records".into(), Some(body)));

        let write = |answer| run(Script::answering(answer).write_backup(&[("m:1".into(), None)])).unwrap_err();
        assert_eq!(write(refused(409, "no_backup")), Refusal::NoBackup);
        assert_eq!(write(refused(413, "backup_full")), Refusal::BackupFull);

        let rest = Script::answering(Ok(json!({ "records": [{ "id": "m:1", "data": "AQ==", "seq": 7 }], "hasMore": true })));
        let page = run(rest.backup_records(3, 500)).unwrap();
        assert_eq!(page, BackupPage { records: vec![BackupRecord { id: "m:1".into(), data: vec![1], seq: 7 }], has_more: true });
        assert_eq!(asked(&rest), (Method::Get, "/api/e2ee/backup/records?after=3&limit=500".into(), None));
    }

    #[test]
    fn an_item_pushed_on_the_socket_reads_like_one_of_a_page() {
        let pushed = json!({ "seq": 3, "generation": 0, "kind": "commit", "epoch": 1, "data": "AQ==", "senderId": "u1" });
        let item = event(&pushed).unwrap();
        assert_eq!((item.seq, item.kind.as_str(), item.data), (3, "commit", Some(vec![1])));
        assert!(event(&json!({ "hello": "there" })).is_none());
    }

    #[test]
    fn across_instances_people_are_named_as_the_conversation_does() {
        // docs/federation.md 9.3: `person` on members, `domain` on devices, `senderPerson`
        // on items, `you` on the conversation's encryption.
        let rest = Script::answering(Ok(json!({ "data": { "members": [
            { "id": "local-1", "person": "u1@a.example" }, { "id": "card-2", "person": "u2" }, { "id": "u3" }
        ] } })));
        assert_eq!(run(rest.members("c1")).unwrap(), ["u1@a.example", "u2", "u3"]);

        let rest = Script::answering(Ok(json!({ "data": [
            { "user": "u1", "domain": "a.example", "device": "d1", "signatureKey": "AQ==", "accountKey": "Ag==" },
            { "user": "u2", "device": "d2", "signatureKey": "Aw==" }
        ] })));
        let roster = run(rest.devices("c1")).unwrap();
        assert_eq!(roster.devices[0].identity, Identity::remote("u1", "a.example", "d1").unwrap());
        assert_eq!(roster.account_keys.get("u1@a.example"), Some(&vec![2]));
        assert_eq!(roster.devices[1].identity, Identity::new("u2", "d2").unwrap());

        let event = event(&json!({ "seq": 1, "generation": 0, "kind": "message", "epoch": 1, "senderId": "local-1",
            "senderPerson": "u1@a.example", "senderDevice": "d1" })).unwrap();
        assert_eq!(event.sender_id.as_deref(), Some("u1@a.example"));

        let rest = Script::answering(Ok(json!({ "data": { "generation": 0, "group": "c1:0", "epoch": 1, "seq": 0, "you": "u1@a.example" } })));
        assert_eq!(run(rest.state("c1")).unwrap().unwrap().you.as_deref(), Some("u1@a.example"));
    }
}
