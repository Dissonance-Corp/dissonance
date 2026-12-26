//! One Cast session with a TV, over an open channel: open the Dissonance
//! Receiver, hand it the launch token, keep the connection alive, close it.
//!
//! The Receiver (`cast-receiver/`) joins the call through LiveKit by itself:
//! nothing but the launch token goes to the TV. The same namespaces and
//! messages as Google's senders (receiver, connection, heartbeat), all JSON.
//! The Receiver closes 5 s after its last sender leaves (`SENDER_GONE_MS`),
//! so this connection stays open, with heartbeats, for as long as the cast.

use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncWrite, WriteHalf};
use tokio::sync::mpsc::{self, UnboundedReceiver};
use tokio::time::Instant;

use super::channel::{read_message, write_message, ReadError};
use super::proto::CastMessage;

pub const SENDER: &str = "sender-0";
pub const RECEIVER: &str = "receiver-0";
pub const NS_CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
pub const NS_HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
pub const NS_RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
/// The Receiver's own channel (cast-receiver/receiver/js/screencast.js).
pub const NS_SCREEN_CAST: &str = "urn:x-cast:com.dissonance.screencast";

/// Asks a running session to end (closing the Receiver on the TV).
#[derive(Debug)]
pub enum Ctl {
    Stop,
}

/// How a session ended without an error.
#[derive(Debug, PartialEq, Eq)]
pub enum End {
    /// Stopped from here.
    Stopped,
    /// The TV closed it (its remote, another sender, the Receiver's own end).
    ClosedByTv,
    /// The call or the live it was playing is gone.
    NotWanted,
}

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("cast channel: {0}")]
    Io(#[from] std::io::Error),
    #[error("cast channel: {0}")]
    Read(#[from] ReadError),
    #[error("the TV closed the connection")]
    Gone,
    #[error("the TV did not open the Receiver: {0}")]
    LaunchRefused(String),
    #[error("the TV did not answer ({0})")]
    Timeout(&'static str),
    #[error("no launch token: {0}")]
    Token(String),
}

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub heartbeat: Duration,
    /// For the TV to open the Receiver.
    pub launch: Duration,
    /// Nothing heard from the TV for this long: it is gone.
    pub silence: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self { heartbeat: Duration::from_secs(5), launch: Duration::from_secs(25), silence: Duration::from_secs(20) }
    }
}

/// Misses of `still_wanted` in a row before the cast ends (the member list
/// can lag behind the call for a moment).
const NOT_WANTED_MISSES: u32 = 2;

/// Runs a session to its end.
///
/// - `launch_token` is awaited once the Receiver is open, so the token (single
///   use, short lived) is asked for only when the TV is ready for it.
/// - `still_wanted` is asked on each heartbeat: false twice ends the cast.
/// - `on_casting` runs once, when the TV got the token.
pub async fn run<S, F>(
    stream: S,
    app_id: &str,
    launch_token: F,
    mut still_wanted: impl FnMut() -> bool,
    on_casting: impl FnOnce(),
    mut ctl: UnboundedReceiver<Ctl>,
    timing: Timing,
) -> Result<End, SessionError>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
    F: std::future::Future<Output = Result<String, String>>,
{
    let (read, mut write) = tokio::io::split(stream);
    let (tx, mut inbox) = mpsc::unbounded_channel::<Result<CastMessage, SessionError>>();
    let reader = tokio::spawn(async move {
        let mut read = read;
        loop {
            let next = match read_message(&mut read).await {
                Ok(Some(msg)) => Ok(msg),
                Ok(None) => Err(SessionError::Gone),
                Err(e) => Err(e.into()),
            };
            let stop = next.is_err();
            if tx.send(next).is_err() || stop {
                break;
            }
        }
    });
    let _reader = AbortOnDrop(reader);

    send(&mut write, RECEIVER, NS_CONNECTION, json!({ "type": "CONNECT" })).await?;
    send(&mut write, RECEIVER, NS_RECEIVER, json!({ "type": "LAUNCH", "appId": app_id, "requestId": 1 })).await?;

    // The Receiver opens: its session and the transport to talk to it.
    let deadline = Instant::now() + timing.launch;
    let (session_id, transport) = loop {
        let msg = tokio::select! {
            msg = inbox.recv() => msg.ok_or(SessionError::Gone)??,
            _ = tokio::time::sleep_until(deadline) => return Err(SessionError::Timeout("launch")),
            _ = ctl.recv() => {
                close(&mut write, RECEIVER).await;
                return Ok(End::Stopped);
            }
        };
        answer_ping(&mut write, &msg).await?;
        if msg.namespace != NS_RECEIVER {
            continue;
        }
        let body = payload(&msg);
        match body["type"].as_str() {
            Some("RECEIVER_STATUS") => {
                if let Some(app) = running_app(&body, app_id) {
                    break app;
                }
            }
            Some(kind @ ("LAUNCH_ERROR" | "INVALID_REQUEST")) => {
                close(&mut write, RECEIVER).await;
                let reason = body["reason"].as_str().unwrap_or(kind).to_string();
                return Err(SessionError::LaunchRefused(reason));
            }
            _ => {}
        }
    };

    send(&mut write, &transport, NS_CONNECTION, json!({ "type": "CONNECT" })).await?;
    let token = tokio::select! {
        token = launch_token => token.map_err(SessionError::Token),
        _ = ctl.recv() => {
            stop_receiver(&mut write, &transport, &session_id).await;
            return Ok(End::Stopped);
        }
    };
    let token = match token {
        Ok(token) => token,
        Err(e) => {
            stop_receiver(&mut write, &transport, &session_id).await;
            return Err(e);
        }
    };
    send(&mut write, &transport, NS_SCREEN_CAST, json!({ "type": "launch", "launchToken": token })).await?;
    on_casting();

    let mut beat = tokio::time::interval(timing.heartbeat);
    beat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    beat.tick().await;
    let mut last_heard = Instant::now();
    let mut misses = 0;
    loop {
        tokio::select! {
            _ = beat.tick() => {
                if last_heard.elapsed() > timing.silence {
                    return Err(SessionError::Timeout("heartbeat"));
                }
                send(&mut write, RECEIVER, NS_HEARTBEAT, json!({ "type": "PING" })).await?;
                misses = if still_wanted() { 0 } else { misses + 1 };
                if misses >= NOT_WANTED_MISSES {
                    stop_receiver(&mut write, &transport, &session_id).await;
                    return Ok(End::NotWanted);
                }
            }
            msg = inbox.recv() => {
                let msg = msg.ok_or(SessionError::Gone)??;
                last_heard = Instant::now();
                answer_ping(&mut write, &msg).await?;
                let body = payload(&msg);
                let closed = msg.namespace == NS_CONNECTION && msg.source == transport && body["type"] == "CLOSE";
                let replaced = msg.namespace == NS_RECEIVER
                    && body["type"] == "RECEIVER_STATUS"
                    && running_app(&body, app_id).is_none_or(|(id, _)| id != session_id);
                if closed || replaced {
                    close(&mut write, RECEIVER).await;
                    return Ok(End::ClosedByTv);
                }
            }
            _ = ctl.recv() => {
                stop_receiver(&mut write, &transport, &session_id).await;
                return Ok(End::Stopped);
            }
        }
    }
}

struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

type Writer<S> = WriteHalf<S>;

async fn send<S: AsyncWrite>(write: &mut Writer<S>, to: &str, namespace: &str, body: Value) -> std::io::Result<()> {
    write_message(write, &CastMessage::new(SENDER, to, namespace, body.to_string())).await
}

/// The TV pings too: it drops a sender that does not answer.
async fn answer_ping<S: AsyncWrite>(write: &mut Writer<S>, msg: &CastMessage) -> std::io::Result<()> {
    if msg.namespace == NS_HEARTBEAT && payload(msg)["type"] == "PING" {
        send(write, &msg.source, NS_HEARTBEAT, json!({ "type": "PONG" })).await?;
    }
    Ok(())
}

/// Closes the Receiver on the TV and the connection to it. Best effort: the
/// TV may already be gone.
async fn stop_receiver<S: AsyncWrite>(write: &mut Writer<S>, transport: &str, session_id: &str) {
    let _ = send(write, transport, NS_CONNECTION, json!({ "type": "CLOSE" })).await;
    let _ = send(write, RECEIVER, NS_RECEIVER, json!({ "type": "STOP", "sessionId": session_id, "requestId": 2 })).await;
    close(write, RECEIVER).await;
}

async fn close<S: AsyncWrite>(write: &mut Writer<S>, to: &str) {
    let _ = send(write, to, NS_CONNECTION, json!({ "type": "CLOSE" })).await;
}

fn payload(msg: &CastMessage) -> Value {
    msg.payload.as_deref().and_then(|p| serde_json::from_str(p).ok()).unwrap_or(Value::Null)
}

/// `(sessionId, transportId)` of `app_id` in a RECEIVER_STATUS, if it runs.
fn running_app(status: &Value, app_id: &str) -> Option<(String, String)> {
    status["status"]["applications"].as_array()?.iter().find_map(|app| {
        if app["appId"].as_str()? != app_id {
            return None;
        }
        Some((app["sessionId"].as_str()?.to_string(), app["transportId"].as_str()?.to_string()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use tokio::io::DuplexStream;

    const APP: &str = "ABC12345";

    fn fast() -> Timing {
        Timing { heartbeat: Duration::from_millis(30), launch: Duration::from_millis(500), silence: Duration::from_secs(5) }
    }

    /// The TV's end of the channel.
    struct Tv {
        io: DuplexStream,
    }

    impl Tv {
        async fn next(&mut self) -> (CastMessage, Value) {
            let msg = tokio::time::timeout(Duration::from_secs(2), read_message(&mut self.io)).await.expect("sender went quiet").unwrap().unwrap();
            let body = payload(&msg);
            (msg, body)
        }

        /// The next message that is not a heartbeat.
        async fn next_real(&mut self) -> (CastMessage, Value) {
            loop {
                let (msg, body) = self.next().await;
                if msg.namespace != NS_HEARTBEAT {
                    return (msg, body);
                }
            }
        }

        async fn say(&mut self, from: &str, namespace: &str, body: Value) {
            write_message(&mut self.io, &CastMessage::new(from, SENDER, namespace, body.to_string())).await.unwrap();
        }

        async fn status(&mut self, apps: Value) {
            self.say(RECEIVER, NS_RECEIVER, json!({ "type": "RECEIVER_STATUS", "requestId": 1, "status": { "applications": apps } })).await;
        }

        /// Answers CONNECT + LAUNCH by opening the Receiver, and checks the
        /// sender then connects to it and hands it the token.
        async fn open_receiver(&mut self) {
            let (m, b) = self.next_real().await;
            assert_eq!((m.destination.as_str(), m.namespace.as_str(), b["type"].as_str()), (RECEIVER, NS_CONNECTION, Some("CONNECT")));
            let (m, b) = self.next_real().await;
            assert_eq!((m.namespace.as_str(), b["type"].as_str(), b["appId"].as_str()), (NS_RECEIVER, Some("LAUNCH"), Some(APP)));
            // Another app first (the TV's backdrop): not ours, keep waiting.
            self.status(json!([{ "appId": "E8C28D3C", "sessionId": "x", "transportId": "x" }])).await;
            self.status(json!([{ "appId": APP, "sessionId": "s-1", "transportId": "t-1" }])).await;
            let (m, b) = self.next_real().await;
            assert_eq!((m.destination.as_str(), m.namespace.as_str(), b["type"].as_str()), ("t-1", NS_CONNECTION, Some("CONNECT")));
            let (m, b) = self.next_real().await;
            assert_eq!((m.destination.as_str(), m.namespace.as_str()), ("t-1", NS_SCREEN_CAST));
            assert_eq!(b, json!({ "type": "launch", "launchToken": "tok" }));
        }

        async fn expect_stop(&mut self) {
            let (m, b) = self.next_real().await;
            assert_eq!((m.destination.as_str(), b["type"].as_str()), ("t-1", Some("CLOSE")));
            let (m, b) = self.next_real().await;
            assert_eq!((m.namespace.as_str(), b["type"].as_str(), b["sessionId"].as_str()), (NS_RECEIVER, Some("STOP"), Some("s-1")));
        }
    }

    struct Run {
        tv: Tv,
        ctl: mpsc::UnboundedSender<Ctl>,
        casting: Arc<AtomicBool>,
        wanted: Arc<AtomicBool>,
        handle: tokio::task::JoinHandle<Result<End, SessionError>>,
    }

    fn start(token: Result<String, String>) -> Run {
        let (sender_io, tv_io) = tokio::io::duplex(64 * 1024);
        let (ctl, rx) = mpsc::unbounded_channel();
        let casting = Arc::new(AtomicBool::new(false));
        let wanted = Arc::new(AtomicBool::new(true));
        let (c, w) = (casting.clone(), wanted.clone());
        let handle = tokio::spawn(async move {
            run(sender_io, APP, async move { token }, move || w.load(Ordering::SeqCst), move || c.store(true, Ordering::SeqCst), rx, fast()).await
        });
        Run { tv: Tv { io: tv_io }, ctl, casting, wanted, handle }
    }

    #[tokio::test]
    async fn opens_the_receiver_hands_it_the_token_and_stops_it() {
        let mut r = start(Ok("tok".into()));
        r.tv.open_receiver().await;
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(r.casting.load(Ordering::SeqCst));

        r.ctl.send(Ctl::Stop).unwrap();
        r.tv.expect_stop().await;
        assert_eq!(r.handle.await.unwrap().unwrap(), End::Stopped);
    }

    #[tokio::test]
    async fn keeps_the_connection_alive_and_answers_the_tv_pings() {
        let mut r = start(Ok("tok".into()));
        r.tv.open_receiver().await;
        // The sender pings on its own...
        let (m, b) = r.tv.next().await;
        assert_eq!((m.namespace.as_str(), b["type"].as_str()), (NS_HEARTBEAT, Some("PING")));
        // ...and answers the TV's.
        r.tv.say(RECEIVER, NS_HEARTBEAT, json!({ "type": "PING" })).await;
        loop {
            let (m, b) = r.tv.next().await;
            if b["type"] == "PONG" {
                assert_eq!((m.namespace.as_str(), m.destination.as_str()), (NS_HEARTBEAT, RECEIVER));
                break;
            }
        }
        r.ctl.send(Ctl::Stop).unwrap();
        assert_eq!(r.handle.await.unwrap().unwrap(), End::Stopped);
    }

    #[tokio::test]
    async fn ends_when_the_tv_closes_the_receiver() {
        let mut r = start(Ok("tok".into()));
        r.tv.open_receiver().await;
        r.tv.status(json!([{ "appId": "E8C28D3C", "sessionId": "b", "transportId": "b" }])).await;
        assert_eq!(r.handle.await.unwrap().unwrap(), End::ClosedByTv);
    }

    #[tokio::test]
    async fn ends_when_the_receiver_closes_its_connection() {
        let mut r = start(Ok("tok".into()));
        r.tv.open_receiver().await;
        r.tv.say("t-1", NS_CONNECTION, json!({ "type": "CLOSE" })).await;
        assert_eq!(r.handle.await.unwrap().unwrap(), End::ClosedByTv);
    }

    #[tokio::test]
    async fn the_volume_status_of_our_own_session_does_not_end_it() {
        let mut r = start(Ok("tok".into()));
        r.tv.open_receiver().await;
        r.tv.status(json!([{ "appId": APP, "sessionId": "s-1", "transportId": "t-1" }])).await;
        tokio::time::sleep(Duration::from_millis(80)).await;
        assert!(!r.handle.is_finished());
        r.ctl.send(Ctl::Stop).unwrap();
        assert_eq!(r.handle.await.unwrap().unwrap(), End::Stopped);
    }

    #[tokio::test]
    async fn stops_the_tv_when_the_call_or_the_live_is_gone() {
        let mut r = start(Ok("tok".into()));
        r.tv.open_receiver().await;
        r.wanted.store(false, Ordering::SeqCst);
        r.tv.expect_stop().await;
        assert_eq!(r.handle.await.unwrap().unwrap(), End::NotWanted);
    }

    #[tokio::test]
    async fn one_miss_is_not_enough_to_stop() {
        let mut r = start(Ok("tok".into()));
        r.tv.open_receiver().await;
        // A single false, then true again: the member list lagging for a moment.
        r.wanted.store(false, Ordering::SeqCst);
        loop {
            let (_, b) = r.tv.next().await;
            if b["type"] == "PING" {
                r.wanted.store(true, Ordering::SeqCst);
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!r.handle.is_finished());
        r.ctl.send(Ctl::Stop).unwrap();
        assert_eq!(r.handle.await.unwrap().unwrap(), End::Stopped);
    }

    #[tokio::test]
    async fn a_refused_launch_is_an_error() {
        let mut r = start(Ok("tok".into()));
        r.tv.next_real().await;
        r.tv.next_real().await;
        r.tv.say(RECEIVER, NS_RECEIVER, json!({ "type": "LAUNCH_ERROR", "reason": "NOT_FOUND", "requestId": 1 })).await;
        assert!(matches!(r.handle.await.unwrap(), Err(SessionError::LaunchRefused(reason)) if reason == "NOT_FOUND"));
        assert!(!r.casting.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn a_tv_that_never_opens_the_receiver_times_out() {
        let r = start(Ok("tok".into()));
        let _tv = r.tv;
        assert!(matches!(r.handle.await.unwrap(), Err(SessionError::Timeout("launch"))));
    }

    #[tokio::test]
    async fn without_a_token_the_receiver_is_closed_again() {
        let mut r = start(Err("403".into()));
        r.tv.next_real().await;
        r.tv.next_real().await;
        r.tv.status(json!([{ "appId": APP, "sessionId": "s-1", "transportId": "t-1" }])).await;
        r.tv.next_real().await; // CONNECT to the Receiver
        r.tv.expect_stop().await;
        assert!(matches!(r.handle.await.unwrap(), Err(SessionError::Token(_))));
        assert!(!r.casting.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn a_tv_that_drops_the_connection_ends_with_an_error() {
        let mut r = start(Ok("tok".into()));
        r.tv.open_receiver().await;
        drop(r.tv);
        assert!(matches!(r.handle.await.unwrap(), Err(SessionError::Gone)));
    }

    #[test]
    fn finds_the_running_app() {
        let status = json!({ "status": { "applications": [
            { "appId": "OTHER", "sessionId": "o", "transportId": "o" },
            { "appId": APP, "sessionId": "s", "transportId": "t" },
        ] } });
        assert_eq!(running_app(&status, APP), Some(("s".into(), "t".into())));
        assert_eq!(running_app(&json!({ "status": {} }), APP), None);
        assert_eq!(running_app(&json!({ "status": { "applications": [{ "appId": APP }] } }), APP), None);
    }
}
