//! Phoenix Channels v2 protocol over WebSocket.
//!
//! Frames are `[join_ref, ref, topic, event, payload]` arrays:
//! - client → server join:    ["<ref>", "<ref>", topic, "phx_join", {}]
//! - client → server push:    [join_ref, ref, topic, event, payload]
//!   (join_ref = the ref the topic joined with; null for phoenix-level pushes)
//! - server → client reply:   [.., ref, topic, "phx_reply", {status, response}]
//! - server → client push:    [.., null, topic, event, payload]
//! - heartbeat every ~30 s:   [null, "phx", "phoenix", "heartbeat", {}]

use anyhow::{anyhow, bail, Context, Result};
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Utf8Bytes;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

#[derive(Debug, Clone)]
pub struct Frame {
    pub join_ref: Option<String>,
    pub ref_of: Option<String>,
    pub topic: String,
    pub event: String,
    pub payload: Value,
}

/// Parse one incoming frame.
pub fn parse_frame(text: &str) -> Result<Frame> {
    let arr: Vec<Value> = serde_json::from_str(text).context("frame is not a JSON array")?;
    if arr.len() != 5 {
        bail!("frame has {} elements, expected 5", arr.len());
    }
    Ok(Frame {
        join_ref: opt_str(&arr[0]),
        ref_of: opt_str(&arr[1]),
        topic: opt_str(&arr[2]).context("missing topic")?.to_string(),
        event: opt_str(&arr[3]).context("missing event")?.to_string(),
        payload: arr[4].clone(),
    })
}

fn opt_str(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

/// Serialize a client push into text form. `join_ref`:
/// - the topic's join ref for channel pushes and join/leave frames,
///   (Phoenix routes channel pushes by comparing join_ref with the one the
///   topic joined with)
/// - JSON null for phoenix-level pushes (heartbeat).
pub fn push_frame(
    join_ref: Option<&str>,
    ref_value: &str,
    topic: &str,
    event: &str,
    payload: Value,
) -> String {
    let jr = join_ref
        .map(|s| serde_json::Value::String(s.to_string()))
        .unwrap_or(serde_json::Value::Null);
    serde_json::json!([jr, ref_value, topic, event, payload]).to_string()
}

/// A connected socket shell: connect, then take the split halves
/// (a writer for arbitrary pushes and a reader delivering parsed frames).
pub struct Socket;

type WsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub struct Writer(pub SplitSink<WsStream, Message>);
pub struct Reader(pub SplitStream<WsStream>);

impl Socket {
    /// Connect over wss:// (https) or ws:// (http); the session token rides
    /// the `?token=` query param, `vsn=2.0.0` pins the wire version.
    pub async fn connect(base_url: &str, token: &str) -> Result<(Writer, Reader)> {
        let ws_url = ws_endpoint(base_url)?;
        let mut out = ws_url.clone();
        out.push('?');
        out.push_str(
            &url::form_urlencoded::Serializer::new(String::new())
                .append_pair("vsn", "2.0.0")
                .append_pair("token", token)
                .finish(),
        );
        let (stream, _resp) =
            connect_async(out.as_str()).await.map_err(|e| anyhow!("socket connect failed: {e}"))?;
        let (sink, stream) = stream.split();
        Ok((Writer(sink), Reader(stream)))
    }
}

impl Writer {
    pub async fn send_raw(&mut self, text: &str) -> Result<()> {
        self.0.send(Message::Text(Utf8Bytes::from(text))).await.context("socket send failed")
    }

    pub async fn close(mut self) {
        let _ = self.0.send(Message::Close(None)).await;
        let _ = self.0.close().await;
    }
}

impl Reader {
    /// Next text frame, transparently answering pings; `None` = connection over.
    pub async fn next_frame(&mut self) -> Option<Frame> {
        while let Some(item) = self.0.next().await {
            match item {
                Ok(Message::Text(t)) => match parse_frame(t.as_str()) {
                    Ok(f) => return Some(f),
                    Err(e) => {
                        tracing::debug!("dropping malformed frame: {e}");
                        continue;
                    }
                },
                Ok(Message::Ping(p)) => {
                    // The split halves leave the reader without a send path,
                    // and Phoenix doesn't rely on WS-level pongs anyway: it
                    // has its own heartbeat frames, which we send.
                    tracing::trace!("ws ping received ({} bytes)", p.len());
                }
                Ok(Message::Close(_)) | Err(_) => return None,
                _ => continue, // binary / pongs are not used by Phoenix
            }
        }
        None
    }
}

/// `https://example.com` → `wss://example.com/socket/websocket`.
pub fn ws_endpoint(base_url: &str) -> Result<String> {
    let url = url::Url::parse(base_url).context("invalid server URL")?;
    let scheme = match url.scheme() {
        "http" => "ws",
        "https" => "wss",
        other => bail!("unsupported server scheme: {other}"),
    };
    let host = url.host_str().context("URL has no host")?;
    let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
    Ok(format!("{scheme}://{host}{port}/socket/websocket"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_reply_frames() {
        let text =
            r#"["null","9","channel:abc","phx_reply",{"status":"ok","response":{}}]"#;
        let frame = parse_frame(text).unwrap();
        assert_eq!(frame.ref_of.as_deref(), Some("9"));
        assert_eq!(frame.topic, "channel:abc");
        assert_eq!(frame.event, "phx_reply");
        assert_eq!(frame.payload["status"], "ok");
    }

    #[test]
    fn parses_server_push_frame() {
        let text =
            r#"["n/a",null,"user:u1","new_message",{"message":{"id":"m1"}}]"#;
        let frame = parse_frame(text).unwrap();
        assert_eq!(frame.ref_of, None);
        assert_eq!(frame.event, "new_message");
        assert_eq!(frame.payload["message"]["id"], "m1");
    }

    #[test]
    fn rejects_broken_frames() {
        assert!(parse_frame("[]").is_err());
        assert!(parse_frame("{\"a\":1}").is_err());
        assert!(parse_frame("not json").is_err());
        assert!(parse_frame(r#"["a","b","c"]"#).is_err());
    }

    #[test]
    fn push_frame_serializes_with_join_ref() {
        let f = push_frame(
            Some("4"),
            "12",
            "channel:x",
            "new_message",
            serde_json::json!({"content": "hi"}),
        );
        let frame = parse_frame(&f).unwrap();
        assert_eq!(frame.join_ref.as_deref(), Some("4"));
        assert_eq!(frame.ref_of.as_deref(), Some("12"));
        assert_eq!(frame.payload["content"], "hi");
    }

    #[test]
    fn phoenix_level_frame_uses_json_null_join_ref() {
        let f = push_frame(None, "phx1", "phoenix", "heartbeat", serde_json::json!({}));
        let arr: Vec<serde_json::Value> = serde_json::from_str(&f).unwrap();
        assert_eq!(arr[0], serde_json::Value::Null);
    }

    #[test]
    fn ws_endpoint_upgrades_scheme() {
        assert_eq!(
            ws_endpoint("https://example.com").unwrap(),
            "wss://example.com/socket/websocket"
        );
        assert_eq!(
            ws_endpoint("http://localhost:4000").unwrap(),
            "ws://localhost:4000/socket/websocket"
        );
    }
}
