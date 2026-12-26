//! What is inside an encrypted message: a small JSON document with a version
//! (docs/e2ee.md §5). The cases every client must read the same way are in
//! `design/e2ee/envelope.json`.
//!
//! The server used to check these things when it could read the message: the length of
//! the text, that an attachment is a file uploaded to this server. It no longer can, so
//! the same checks run here, on what is sent and on what is received.

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde::Serialize;
use serde_json::Value;

use crate::error::{Error, Result};

/// The version this crate writes.
pub const VERSION: u64 = 1;
/// The longest text of a message, in Unicode characters (the server's limit for a message).
pub const MAX_TEXT_CHARS: usize = 4000;
/// The most files one message carries.
pub const MAX_ATTACHMENTS: usize = 10;
/// The largest envelope accepted, in bytes. Far above what the limits above produce.
pub const MAX_BYTES: usize = 64 * 1024;

/// The content of one message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Envelope {
    /// A message: text, files, or both.
    Text { text: String, attachments: Vec<Attachment> },
    /// The new text of the message `target` (its id on the server). Only its author's
    /// edit counts: the app compares the sender with the author of `target`.
    Edit { target: String, text: String },
    /// A version or a type this app does not know. Shown as "update the app to see this
    /// message", never dropped.
    Unsupported { version: u64, kind: String },
}

/// A file that was encrypted on the device and uploaded as opaque bytes (docs/e2ee.md §7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    /// Where the encrypted file is on this server: `/uploads/<file>` or `/uploads/a/<file>`.
    pub url: String,
    /// The key that decrypts it.
    pub key: [u8; 32],
    /// SHA-256 of the encrypted file, to check the download before decrypting.
    pub sha256: [u8; 32],
    /// The file's name, as the sender had it.
    pub name: String,
    /// Its type, as the sender saw it. A hint: the app decides what it shows inline.
    pub content_type: String,
    /// Size of the file before encryption, in bytes.
    pub size: u64,
    /// Pixels, for images and videos.
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Serialize)]
struct WireText<'a> {
    v: u64,
    #[serde(rename = "type")]
    kind: &'static str,
    text: &'a str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    attachments: Vec<WireAttachment<'a>>,
}

#[derive(Serialize)]
struct WireEdit<'a> {
    v: u64,
    #[serde(rename = "type")]
    kind: &'static str,
    target: &'a str,
    text: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WireAttachment<'a> {
    url: &'a str,
    key: String,
    sha256: String,
    name: &'a str,
    content_type: &'a str,
    size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    height: Option<u32>,
}

fn bad(what: impl Into<String>) -> Error {
    Error::Envelope(what.into())
}

impl Envelope {
    /// A plain text message.
    pub fn text(text: &str) -> Self {
        Envelope::Text { text: text.to_string(), attachments: Vec::new() }
    }

    /// The bytes to encrypt. Fails if the content breaks the rules a receiver enforces.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        self.check()?;
        let json = match self {
            Envelope::Text { text, attachments } => serde_json::to_vec(&WireText {
                v: VERSION,
                kind: "text",
                text,
                attachments: attachments
                    .iter()
                    .map(|a| WireAttachment {
                        url: &a.url,
                        key: B64.encode(a.key),
                        sha256: B64.encode(a.sha256),
                        name: &a.name,
                        content_type: &a.content_type,
                        size: a.size,
                        width: a.width,
                        height: a.height,
                    })
                    .collect(),
            }),
            Envelope::Edit { target, text } => {
                serde_json::to_vec(&WireEdit { v: VERSION, kind: "edit", target, text })
            }
            Envelope::Unsupported { .. } => return Err(bad("an unsupported envelope cannot be sent")),
        }
        .map_err(|e| bad(e.to_string()))?;
        if json.len() > MAX_BYTES {
            return Err(bad("too large"));
        }
        Ok(json)
    }

    /// The content of a decrypted message.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_BYTES {
            return Err(bad("too large"));
        }
        let value: Value = serde_json::from_slice(bytes).map_err(|_| bad("not JSON"))?;
        let object = value.as_object().ok_or_else(|| bad("not an object"))?;
        let version = object.get("v").and_then(Value::as_u64).filter(|v| *v >= 1).ok_or_else(|| bad("no version"))?;
        let kind = object.get("type").and_then(Value::as_str).ok_or_else(|| bad("no type"))?;
        if version != VERSION {
            return Ok(Envelope::Unsupported { version, kind: clip(kind) });
        }
        let text = |key: &str| object.get(key).and_then(Value::as_str).ok_or_else(|| bad(format!("no {key}")));
        let envelope = match kind {
            "text" => {
                let attachments = match object.get("attachments") {
                    None => Vec::new(),
                    Some(Value::Array(items)) => items.iter().map(attachment).collect::<Result<_>>()?,
                    Some(_) => return Err(bad("attachments is not a list")),
                };
                Envelope::Text { text: text("text")?.to_string(), attachments }
            }
            "edit" => Envelope::Edit { target: text("target")?.to_string(), text: text("text")?.to_string() },
            other => return Ok(Envelope::Unsupported { version, kind: clip(other) }),
        };
        envelope.check()?;
        Ok(envelope)
    }

    /// The rules of a version 1 envelope, the same for sending and receiving.
    fn check(&self) -> Result<()> {
        let short_enough = |text: &str| text.chars().count() <= MAX_TEXT_CHARS;
        match self {
            Envelope::Text { text, attachments } => {
                if text.trim().is_empty() && attachments.is_empty() {
                    return Err(bad("empty message"));
                }
                if !short_enough(text) {
                    return Err(bad("text too long"));
                }
                if attachments.len() > MAX_ATTACHMENTS {
                    return Err(bad("too many attachments"));
                }
                attachments.iter().try_for_each(Attachment::check)
            }
            Envelope::Edit { target, text } => {
                if !is_id(target) {
                    return Err(bad("edit target is not a message id"));
                }
                if text.trim().is_empty() {
                    return Err(bad("empty edit"));
                }
                if !short_enough(text) {
                    return Err(bad("text too long"));
                }
                Ok(())
            }
            Envelope::Unsupported { .. } => Ok(()),
        }
    }
}

impl Attachment {
    fn check(&self) -> Result<()> {
        if !is_upload_path(&self.url) {
            // Without this, a message could make every reader's app fetch any address.
            return Err(bad("attachment is not a file uploaded to this server"));
        }
        let name_length = self.name.chars().count();
        if name_length == 0 || name_length > 255 || self.name.chars().any(char::is_control) {
            return Err(bad("attachment name"));
        }
        if self.content_type.is_empty() || self.content_type.len() > 255 || !self.content_type.is_ascii() {
            return Err(bad("attachment type"));
        }
        if self.size == 0 {
            return Err(bad("attachment size"));
        }
        Ok(())
    }
}

fn attachment(value: &Value) -> Result<Attachment> {
    let object = value.as_object().ok_or_else(|| bad("attachment is not an object"))?;
    let text = |key: &str| object.get(key).and_then(Value::as_str).ok_or_else(|| bad(format!("attachment has no {key}")));
    let bytes32 = |key: &str| -> Result<[u8; 32]> {
        B64.decode(text(key)?)
            .ok()
            .and_then(|b| <[u8; 32]>::try_from(b).ok())
            .ok_or_else(|| bad(format!("attachment {key} is not 32 bytes of base64")))
    };
    let pixels = |key: &str| -> Result<Option<u32>> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .map(Some)
                .ok_or_else(|| bad(format!("attachment {key}"))),
        }
    };
    Ok(Attachment {
        url: text("url")?.to_string(),
        key: bytes32("key")?,
        sha256: bytes32("sha256")?,
        name: text("name")?.to_string(),
        content_type: text("contentType")?.to_string(),
        size: object.get("size").and_then(Value::as_u64).ok_or_else(|| bad("attachment has no size"))?,
        width: pixels("width")?,
        height: pixels("height")?,
    })
}

/// `/uploads/<file>` or `/uploads/a/<file>`, the file name of `A-Z a-z 0-9 . _ -`: the
/// same shape the server accepts for an attachment (`DirectMessage.valid_attachment?/1`).
fn is_upload_path(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("/uploads/") else { return false };
    let file = rest.strip_prefix("a/").unwrap_or(rest);
    !file.is_empty()
        && file.len() <= 255
        && file.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && file != "."
        && file != ".."
}

/// A server id (a UUID in practice).
fn is_id(text: &str) -> bool {
    !text.is_empty() && text.len() <= 64 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn clip(text: &str) -> String {
    text.chars().take(40).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> Attachment {
        Attachment {
            url: "/uploads/a/3f0c9a1e.bin".into(),
            key: [7; 32],
            sha256: [9; 32],
            name: "mapa.png".into(),
            content_type: "image/png".into(),
            size: 48213,
            width: Some(800),
            height: Some(600),
        }
    }

    #[test]
    fn what_is_written_is_what_is_read() {
        for envelope in [
            Envelope::text("até as 9 ☕"),
            Envelope::Text { text: String::new(), attachments: vec![file()] },
            Envelope::Text { text: "olha".into(), attachments: vec![file(), Attachment { width: None, height: None, ..file() }] },
            Envelope::Edit { target: "0b5c8f2e-6a1d-4c3b-9e7f-112233445566".into(), text: "até as 10".into() },
        ] {
            assert_eq!(Envelope::from_bytes(&envelope.to_bytes().unwrap()).unwrap(), envelope);
        }
    }

    #[test]
    fn the_sender_is_held_to_the_same_rules_as_the_receiver() {
        let refused = |e: Envelope| assert!(matches!(e.to_bytes(), Err(Error::Envelope(_))), "{e:?}");
        refused(Envelope::text("   "));
        refused(Envelope::text(&"a".repeat(MAX_TEXT_CHARS + 1)));
        refused(Envelope::Text { text: "x".into(), attachments: vec![file(); MAX_ATTACHMENTS + 1] });
        refused(Envelope::Text { text: "x".into(), attachments: vec![Attachment { url: "https://evil.example/a.png".into(), ..file() }] });
        refused(Envelope::Text { text: "x".into(), attachments: vec![Attachment { url: "/uploads/../secret".into(), ..file() }] });
        refused(Envelope::Text { text: "x".into(), attachments: vec![Attachment { size: 0, ..file() }] });
        refused(Envelope::Edit { target: "not an id!".into(), text: "x".into() });
        refused(Envelope::Edit { target: "abc".into(), text: " ".into() });
        refused(Envelope::Unsupported { version: 2, kind: "text".into() });
        // The limit counts characters, not bytes.
        assert!(Envelope::text(&"é".repeat(MAX_TEXT_CHARS)).to_bytes().is_ok());
    }

    #[test]
    fn upload_paths() {
        for ok in ["/uploads/x.png", "/uploads/a/3f0c-9a1e_b.bin", "/uploads/a/a"] {
            assert!(is_upload_path(ok), "{ok}");
        }
        for bad in [
            "", "/uploads/", "/uploads/a/", "uploads/x.png", "/uploads/x/y.png", "/uploads/a/b/c",
            "/uploads/..", "/uploads/a/..", "/uploads/x.png?e=1&s=2", "//evil.example/uploads/x",
            "https://example.com/uploads/x.png", "/uploads/x y.png", "/uploads/é.png",
        ] {
            assert!(!is_upload_path(bad), "{bad}");
        }
    }
}
