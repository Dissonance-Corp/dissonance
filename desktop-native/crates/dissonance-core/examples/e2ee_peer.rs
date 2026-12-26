//! A native app's side of an encrypted conversation, driven over stdin and stdout: the
//! engine, this app's store and its way to the server, with no window. The check in
//! `dissonance-e2ee-wasm/tests/engine.mjs` puts it in a conversation with the web's
//! engine, on a real server.
//!
//!   e2ee_peer <server url> <session token> <user id>
//!
//! It prints one JSON line when the device opened, then one per command read:
//!   {"op":"check","conversation":"…"}            -> {"ok":{"texts":[…],"notices":[…]}}
//!   {"op":"say","conversation":"…","text":"…"}   -> {"ok":{"messageId":"…"}}
//!   {"op":"edit","conversation":"…","target":"…","text":"…"} -> {"ok":{}}
//!   {"op":"texts","conversation":"…"}            -> {"ok":{"texts":[…]}}
//!   {"op":"enable","conversation":"…"}           -> {"ok":{}}
//!   {"op":"safety","conversation":"…","user":"…"} -> {"ok":{"digits":"…"}}
//!   {"op":"files","conversation":"…","text":"…","paths":["…"]} -> {"ok":{"messageId":"…"}}
//!     (each file encrypted and uploaded, as the app sends files to an encrypted conversation)
//! A failure is {"error":"…"}. The store is in memory: nothing touches the keychain or
//! the real app's files.

use std::io::{BufRead, Write};

use dissonance_core::api::ApiClient;
use dissonance_core::e2ee::vault::{Body, NoticeKind, Vault};
use dissonance_core::e2ee::{server, Engine, Update};
use dissonance_e2ee::Envelope;
use serde_json::{json, Value};

fn text_of(body: &Body) -> String {
    match body {
        Body::Text { text, edited: false, .. } => text.clone(),
        Body::Text { text, edited: true, .. } => format!("{text} (edited)"),
        Body::Unsupported { .. } => "<unsupported>".into(),
        Body::Unreadable => "<unreadable>".into(),
    }
}

fn notice_of(kind: &NoticeKind) -> Value {
    match kind {
        NoticeKind::DeviceAdded { user, device, .. } => json!({ "kind": "deviceAdded", "user": user, "device": device }),
        NoticeKind::DeviceRemoved { user, device, .. } => json!({ "kind": "deviceRemoved", "user": user, "device": device }),
        NoticeKind::Suspicious { user, device, .. } => json!({ "kind": "suspicious", "user": user, "device": device }),
        NoticeKind::Rejoined => json!({ "kind": "rejoined" }),
        NoticeKind::VerificationChanged { user } => json!({ "kind": "verificationChanged", "user": user }),
        NoticeKind::AccountKeyChanged { user } => json!({ "kind": "accountKeyChanged", "user": user }),
    }
}

async fn run(engine: &mut Engine, api: &ApiClient, user: &str, command: &Value) -> Result<Value, String> {
    let field = |name: &str| command.get(name).and_then(Value::as_str).ok_or(format!("missing {name}"));
    let conversation = field("conversation")?;
    match field("op")? {
        "check" => {
            let updates = engine.check(&server(api), conversation).await.map_err(|e| e.to_string())?;
            let texts: Vec<String> = updates.iter().filter_map(|u| if let Update::Message(m) = u { Some(text_of(&m.body)) } else { None }).collect();
            let notices: Vec<Value> = updates.iter().filter_map(|u| if let Update::Notice(n) = u { Some(notice_of(&n.kind)) } else { None }).collect();
            Ok(json!({ "texts": texts, "notices": notices }))
        }
        "say" => {
            let text = field("text")?;
            let sent = engine.send(&server(api), conversation, &Envelope::text(text), None).await.map_err(|e| e.to_string())?;
            let own = sent.updates.iter().find_map(|u| match u {
                // Its author is this person as the conversation names them: `user@domain` in
                // one hosted by another instance (docs/federation.md 9.3).
                Update::Message(m) if (m.author == user || m.author.starts_with(&format!("{user}@"))) && text_of(&m.body) == text => {
                    Some(m.message_id.clone())
                }
                _ => None,
            });
            Ok(json!({ "messageId": own.ok_or("the sent message did not come back")? }))
        }
        "edit" => {
            let envelope = Envelope::Edit { target: field("target")?.to_string(), text: field("text")?.to_string() };
            engine.send(&server(api), conversation, &envelope, None).await.map_err(|e| e.to_string())?;
            Ok(json!({}))
        }
        "safety" => {
            let number = engine.safety_number(conversation, field("user")?).await.map_err(|e| e.to_string())?;
            Ok(json!({ "digits": number.digits }))
        }
        "enable" => {
            engine.enable(&server(api), conversation, false).await.map_err(|e| e.to_string())?;
            Ok(json!({}))
        }
        "files" => {
            let paths = command.get("paths").and_then(Value::as_array).ok_or("missing paths")?;
            let mut files = Vec::new();
            for path in paths.iter().filter_map(Value::as_str) {
                let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
                let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let content_type = match name.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
                    Some("png") => Some("image/png".to_string()),
                    Some("jpg" | "jpeg") => Some("image/jpeg".to_string()),
                    Some("pdf") => Some("application/pdf".to_string()),
                    Some("txt") => Some("text/plain".to_string()),
                    _ => None,
                };
                files.push((name, bytes, content_type));
            }
            let sealed = dissonance_core::e2ee::glue::seal_and_upload(api, &files).await.map_err(|e| match e {
                dissonance_core::e2ee::glue::UploadError::Api(e, name) => format!("{name}: {e}"),
                dissonance_core::e2ee::glue::UploadError::Other(e) => e,
            })?;
            let envelope = Envelope::Text { text: field("text").unwrap_or_default().to_string(), attachments: sealed };
            let sent = engine.send(&server(api), conversation, &envelope, None).await.map_err(|e| e.to_string())?;
            Ok(json!({ "messageId": sent.event.message_id }))
        }
        "texts" => {
            let messages = engine.store().messages(conversation).map_err(|e| e.to_string())?;
            Ok(json!({ "texts": messages.iter().map(|m| text_of(&m.body)).collect::<Vec<_>>() }))
        }
        other => Err(format!("unknown op {other}")),
    }
}

fn answer(result: Result<Value, String>) {
    let line = match result {
        Ok(value) => json!({ "ok": value }),
        Err(error) => json!({ "error": error }),
    };
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [url, token, user] = args.as_slice() else {
        eprintln!("usage: e2ee_peer <server url> <session token> <user id>");
        std::process::exit(2);
    };
    let opened = async {
        let api = ApiClient::new(url, token).map_err(|e| e.to_string())?;
        let vault = Vault::in_memory(&dissonance_core::e2ee::vault::new_key()).map_err(|e| e.to_string())?;
        let engine = dissonance_core::e2ee::open(&api, vault, user).await.map_err(|e| e.to_string())?;
        Ok::<_, String>((api, engine))
    };
    let (api, mut engine) = match opened.await {
        Ok(opened) => opened,
        Err(error) => return answer(Err(error)),
    };
    answer(Ok(json!({ "device": engine.device_id() })));

    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let result = match serde_json::from_str::<Value>(&line) {
            Ok(command) => run(&mut engine, &api, user, &command).await,
            Err(e) => Err(format!("not a command: {e}")),
        };
        answer(result);
    }
}
