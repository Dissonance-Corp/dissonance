//! The native side of `crates/dissonance-e2ee-wasm/tests/interop.mjs`, which checks that
//! a native build and a WebAssembly build of this crate understand each other.
//!
//! One JSON command per line on stdin, one answer per line on stdout: `{"ok": …}` or
//! `{"error": "…"}`. Bytes are base64. Only what that script needs.

use std::collections::HashMap;
use std::io::{BufRead, Write};

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use dissonance_e2ee::{Commit, Device, Directory, Envelope, Identity, Incoming, Member};
use serde_json::{json, Value};

type Res<T> = Result<T, String>;

fn text<'a>(c: &'a Value, key: &str) -> Res<&'a str> {
    c.get(key).and_then(Value::as_str).ok_or_else(|| format!("missing \"{key}\""))
}

fn bytes(c: &Value, key: &str) -> Res<Vec<u8>> {
    B64.decode(text(c, key)?).map_err(|e| format!("{key}: {e}"))
}

fn list<'a>(c: &'a Value, key: &str) -> Res<&'a Vec<Value>> {
    c.get(key).and_then(Value::as_array).ok_or_else(|| format!("\"{key}\" must be a list"))
}

fn identity(v: &Value) -> Res<Identity> {
    Identity::new(text(v, "user")?, text(v, "device")?).map_err(|e| e.to_string())
}

fn directory(c: &Value) -> Res<Directory> {
    let devices = list(c, "directory")?
        .iter()
        .map(|d| Ok(Member { identity: identity(d)?, signature_key: bytes(d, "signatureKey")? }))
        .collect::<Res<Vec<_>>>()?;
    Ok(Directory::new(devices))
}

fn commit(c: Commit) -> Value {
    json!({ "commit": B64.encode(c.commit), "welcome": c.welcome.map(|w| B64.encode(w)), "epoch": c.epoch })
}

fn names(identities: &[Identity]) -> Vec<String> {
    identities.iter().map(Identity::to_string).collect()
}

fn run(devices: &mut HashMap<String, Device>, c: &Value) -> Res<Value> {
    let name = text(c, "name")?.to_string();
    let e = |e: dissonance_e2ee::Error| e.to_string();
    match text(c, "op")? {
        "create" => {
            let device = Device::create(identity(c)?).map_err(e)?;
            let key = B64.encode(device.signature_key());
            devices.insert(name, device);
            return Ok(json!({ "signatureKey": key }));
        }
        "restore" => {
            let entries = list(c, "entries")?
                .iter()
                .map(|pair| Ok((b64(&pair[0])?, b64(&pair[1])?)))
                .collect::<Res<Vec<_>>>()?;
            devices.insert(name, Device::restore(entries).map_err(e)?);
            return Ok(Value::Null);
        }
        _ => {}
    }
    let d = devices.get_mut(&name).ok_or_else(|| format!("no device {name}"))?;
    let group = || text(c, "group");
    Ok(match text(c, "op")? {
        "key_package" => json!(B64.encode(d.key_packages(1).map_err(e)?.remove(0))),
        "create_group" => {
            d.create_group(group()?).map_err(e)?;
            Value::Null
        }
        "add" => {
            let packages = list(c, "keyPackages")?.iter().map(b64).collect::<Res<Vec<_>>>()?;
            commit(d.add(group()?, &packages, &directory(c)?).map_err(e)?)
        }
        "remove" => {
            let gone = list(c, "devices")?.iter().map(identity).collect::<Res<Vec<_>>>()?;
            commit(d.remove(group()?, &gone).map_err(e)?)
        }
        "confirm" => json!(B64.encode(d.confirm_commit(group()?).map_err(e)?)),
        "group_info" => json!(B64.encode(d.group_info(group()?).map_err(e)?)),
        "join" => json!(d.join(&bytes(c, "welcome")?).map_err(e)?),
        "join_external" => {
            let joined = d.join_external(&bytes(c, "groupInfo")?).map_err(e)?;
            json!({
                "group": joined.group,
                "commit": B64.encode(joined.commit),
                "epoch": joined.epoch,
                "groupInfo": B64.encode(joined.group_info),
            })
        }
        "say" => json!(B64.encode(d.encrypt(group()?, &Envelope::text(text(c, "text")?)).map_err(e)?)),
        "process" => match d.process(group()?, &bytes(c, "message")?).map_err(e)? {
            Incoming::Message { from, envelope: Envelope::Text { text, attachments } } => {
                json!({ "kind": "message", "from": from.to_string(), "text": text, "attachments": attachments.len() })
            }
            Incoming::Message { from, envelope } => {
                json!({ "kind": "message", "from": from.to_string(), "other": format!("{envelope:?}") })
            }
            Incoming::Commit { from, epoch, added, removed, removed_self } => json!({
                "kind": "commit",
                "from": from.to_string(),
                "epoch": epoch,
                "added": names(&added),
                "removed": names(&removed),
                "removedSelf": removed_self,
            }),
            Incoming::Proposal { from } => json!({ "kind": "proposal", "from": from.to_string() }),
            Incoming::Own => json!({ "kind": "own" }),
        },
        "members" => {
            json!(d.members(group()?).map_err(e)?.iter().map(|m| m.identity.to_string()).collect::<Vec<_>>())
        }
        "save" => {
            let changes = d.take_changes();
            json!({
                "put": changes.put().iter().map(|(k, v)| json!([B64.encode(k), B64.encode(v)])).collect::<Vec<_>>(),
                "delete": changes.delete().iter().map(|k| B64.encode(k)).collect::<Vec<_>>(),
            })
        }
        other => return Err(format!("unknown op {other}")),
    })
}

fn b64(v: &Value) -> Res<Vec<u8>> {
    B64.decode(v.as_str().ok_or("expected base64 text")?).map_err(|e| e.to_string())
}

fn main() {
    let mut devices = HashMap::new();
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let line = line.expect("stdin");
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str::<Value>(&line) {
            Ok(command) => match run(&mut devices, &command) {
                Ok(value) => json!({ "ok": value }),
                Err(error) => json!({ "error": error }),
            },
            Err(e) => json!({ "error": format!("not JSON: {e}") }),
        };
        writeln!(out, "{answer}").expect("stdout");
        out.flush().expect("stdout");
    }
}
