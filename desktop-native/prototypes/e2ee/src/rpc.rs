//! The [`Device`](crate::Device) API as JSON commands, so one script can drive a native
//! build and a WebAssembly build the same way: `{"op": "...", "device": "...", ...}` in,
//! `{"ok": ...}` or `{"error": "..."}` out. Bytes are base64.

use std::cell::RefCell;
use std::collections::HashMap;

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde_json::{json, Value};

use crate::{Device, Incoming, Res};

thread_local! {
    static DEVICES: RefCell<HashMap<String, Device>> = RefCell::new(HashMap::new());
}

/// Runs one command. Never panics on bad input: the answer says what was wrong.
pub fn handle(command: &str) -> String {
    let answer = match serde_json::from_str::<Value>(command) {
        Ok(command) => match run(&command) {
            Ok(value) => json!({ "ok": value }),
            Err(error) => json!({ "error": error }),
        },
        Err(e) => json!({ "error": format!("not JSON: {e}") }),
    };
    answer.to_string()
}

fn run(c: &Value) -> Res<Value> {
    let op = text(c, "op")?;
    let name = text(c, "device")?;

    // The two commands that create the device instead of using it.
    match op {
        "new_device" => {
            let device = Device::new(text(c, "identity")?)?;
            let public = B64.encode(device.signature_public());
            DEVICES.with(|d| d.borrow_mut().insert(name.to_string(), device));
            return Ok(json!({ "signature_public": public }));
        }
        "import_state" => {
            let device = Device::import_state(&bytes(c, "state")?)?;
            DEVICES.with(|d| d.borrow_mut().insert(name.to_string(), device));
            return Ok(Value::Null);
        }
        _ => {}
    }

    DEVICES.with(|devices| {
        let mut devices = devices.borrow_mut();
        let d = devices.get_mut(name).ok_or_else(|| format!("no device {name}"))?;
        let group = || text(c, "group");
        Ok(match op {
            "export_state" => json!(B64.encode(d.export_state()?)),
            "key_package" => json!(B64.encode(d.key_package()?)),
            "create_group" => {
                d.create_group(group()?)?;
                Value::Null
            }
            "add" => {
                let packages = c
                    .get("key_packages")
                    .and_then(Value::as_array)
                    .ok_or("key_packages must be a list")?
                    .iter()
                    .map(|p| p.as_str().ok_or("a key package must be text".to_string()).and_then(decode))
                    .collect::<Res<Vec<_>>>()?;
                committed(d.add(group()?, &packages)?)
            }
            "remove" => {
                let identities = c
                    .get("identities")
                    .and_then(Value::as_array)
                    .ok_or("identities must be a list")?
                    .iter()
                    .filter_map(|i| i.as_str().map(str::to_string))
                    .collect::<Vec<_>>();
                committed(d.remove(group()?, &identities)?)
            }
            "update" => committed(d.update(group()?)?),
            "leave" => json!(B64.encode(d.leave(group()?)?)),
            "commit_pending_proposals" => committed(d.commit_pending_proposals(group()?)?),
            "merge_pending" => json!({ "group_info": B64.encode(d.merge_pending(group()?)?) }),
            "clear_pending" => {
                d.clear_pending(group()?)?;
                Value::Null
            }
            "group_info" => json!(B64.encode(d.group_info(group()?)?)),
            "join_welcome" => json!({ "group": d.join_welcome(&bytes(c, "welcome")?)? }),
            "join_external" => {
                let (group, commit) = d.join_external(&bytes(c, "group_info")?)?;
                json!({ "group": group, "commit": B64.encode(commit) })
            }
            "encrypt" => {
                let plaintext = text(c, "text")?;
                json!(B64.encode(d.encrypt(group()?, plaintext.as_bytes())?))
            }
            "process" => match d.process(group()?, &bytes(c, "message")?)? {
                Incoming::Message { from, plaintext } => json!({
                    "kind": "message",
                    "from": from,
                    "text": String::from_utf8_lossy(&plaintext),
                }),
                Incoming::Commit { from, epoch, removed_self } => json!({
                    "kind": "commit", "from": from, "epoch": epoch, "removed_self": removed_self,
                }),
                Incoming::Proposal { from } => json!({ "kind": "proposal", "from": from }),
                Incoming::Own => json!({ "kind": "own" }),
            },
            "epoch" => json!(d.epoch(group()?)?),
            "members" => json!(d.members(group()?)?),
            "is_active" => json!(d.is_active(group()?)?),
            other => return Err(format!("unknown op {other}")),
        })
    })
}

fn committed(c: crate::Committed) -> Value {
    json!({
        "commit": B64.encode(c.commit),
        "welcome": c.welcome.map(|w| B64.encode(w)),
    })
}

fn text<'a>(c: &'a Value, key: &str) -> Res<&'a str> {
    c.get(key).and_then(Value::as_str).ok_or_else(|| format!("missing \"{key}\""))
}

fn bytes(c: &Value, key: &str) -> Res<Vec<u8>> {
    decode(text(c, key)?)
}

fn decode(b64: &str) -> Res<Vec<u8>> {
    B64.decode(b64).map_err(|e| format!("not base64: {e}"))
}

/// The WebAssembly build exports `handle`, and nothing else.
#[cfg(target_arch = "wasm32")]
mod wasm {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    pub fn handle(command: &str) -> String {
        super::handle(command)
    }
}
