//! Reconnect UX against the real voice actor: restarts the local LiveKit
//! container mid-call and expects an automatic rejoin with state restored.
//! Disruptive (restarts `dissonance-livekit`), hence opt-in:
//!
//!   cargo test -p dissonance-core --test reconnect_e2e -- --ignored --nocapture

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use dissonance_core::cmd::{Cmd, CoreEvent};
use dissonance_core::models::VoiceToken;
use dissonance_core::store::{Store, VoiceLink};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn token(room: &str) -> VoiceToken {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let claims = serde_json::json!({
        "iss": "devkey", "sub": "alpha", "name": "Alpha",
        "nbf": now - 300, "exp": now + 3600,
        "video": { "room": room, "roomJoin": true, "canPublish": true, "canSubscribe": true, "canPublishData": true }
    });
    let payload = URL_SAFE_NO_PAD.encode(claims.to_string());
    let mut mac = Hmac::<Sha256>::new_from_slice(b"secret").unwrap();
    mac.update(format!("{header}.{payload}").as_bytes());
    serde_json::from_value(serde_json::json!({
        "token": format!("{header}.{payload}.{}", URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())),
        "url": std::env::var("LIVEKIT_URL").unwrap_or_else(|_| "ws://localhost:7880".into()),
        "room": room, "canSpeak": true, "canVideo": false
    }))
    .unwrap()
}

/// Restarts the container even if the test panics midway.
struct Restart;
impl Drop for Restart {
    fn drop(&mut self) {
        let _ = std::process::Command::new("docker").args(["start", "dissonance-livekit"]).status();
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn server_restart_rejoins_automatically() {
    let room = format!("reconnect-e2e-{}", std::process::id());
    let (evt_tx, evt_rx) = std::sync::mpsc::channel::<CoreEvent>();
    let store = Arc::new(Store::new(evt_tx, false, false));
    let (core_tx, mut core_rx) = tokio::sync::mpsc::unbounded_channel::<Cmd>();
    let voice = dissonance_core::voice::spawn(tokio::runtime::Handle::current(), store.clone(), core_tx);

    // Stand-in for the session: answer token requests.
    let requests = Arc::new(std::sync::atomic::AtomicU32::new(0));
    {
        let (voice, room, requests) = (voice.clone(), room.clone(), requests.clone());
        tokio::spawn(async move {
            while let Some(cmd) = core_rx.recv().await {
                if let Cmd::VoiceJoin { channel_id } = cmd {
                    requests.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    voice.join(channel_id, token(&room), None);
                }
            }
        });
    }

    voice.join("chan-1".into(), token(&room), None);
    let wait = |what: &'static str, secs: u64, f: Box<dyn Fn() -> bool + Send>| async move {
        let deadline = Instant::now() + Duration::from_secs(secs);
        while !f() {
            assert!(Instant::now() < deadline, "timed out: {what}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    let s = store.clone();
    wait("initial join", 20, Box::new(move || s.voice_session().is_some_and(|v| !v.connecting))).await;
    voice.set_muted(true);
    tokio::time::sleep(Duration::from_millis(500)).await;
    println!("joined + muted: {:?}", store.voice_session().map(|s| (s.link, s.muted)));

    let _guard = Restart;
    let t0 = Instant::now();
    assert!(std::process::Command::new("docker").args(["restart", "-t", "2", "dissonance-livekit"]).status().unwrap().success());
    println!("livekit restarted after {:.1}s", t0.elapsed().as_secs_f32());

    // Expect to see a degraded link state, then a full recovery.
    let mut saw = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        let sess = store.voice_session();
        let link = sess.as_ref().map(|s| s.link);
        if saw.last() != Some(&link) {
            println!("  {:>5.1}s link={link:?}", t0.elapsed().as_secs_f32());
            saw.push(link);
        }
        let recovered = sess.as_ref().is_some_and(|s| !s.connecting && s.link == VoiceLink::Connected)
            && saw.len() > 1;
        if recovered {
            break;
        }
        assert!(Instant::now() < deadline, "never recovered; states seen: {saw:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let sess = store.voice_session().unwrap();
    println!(
        "recovered after {:.1}s, token requests: {}, muted kept: {}",
        t0.elapsed().as_secs_f32(),
        requests.load(std::sync::atomic::Ordering::Relaxed),
        sess.muted
    );
    assert_eq!(sess.channel_id, "chan-1");
    assert!(sess.muted, "mute state should survive the rejoin");
    let toasts: Vec<String> = evt_rx
        .try_iter()
        .filter_map(|e| match e { CoreEvent::Toast { message } => Some(message), _ => None })
        .collect();
    println!("toasts: {toasts:?}");

    voice.leave();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(store.voice_session().is_none());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn long_outage_rejoins_with_fresh_token() {
    let room = format!("rejoin-e2e-{}", std::process::id());
    let (evt_tx, evt_rx) = std::sync::mpsc::channel::<CoreEvent>();
    let store = Arc::new(Store::new(evt_tx, false, false));
    let (core_tx, mut core_rx) = tokio::sync::mpsc::unbounded_channel::<Cmd>();
    let voice = dissonance_core::voice::spawn(tokio::runtime::Handle::current(), store.clone(), core_tx);
    let requests = Arc::new(std::sync::atomic::AtomicU32::new(0));
    {
        let (voice, room, requests) = (voice.clone(), room.clone(), requests.clone());
        tokio::spawn(async move {
            while let Some(cmd) = core_rx.recv().await {
                if let Cmd::VoiceJoin { channel_id } = cmd {
                    requests.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    voice.join(channel_id, token(&room), None);
                }
            }
        });
    }
    voice.join("chan-2".into(), token(&room), None);
    let deadline = Instant::now() + Duration::from_secs(20);
    while !store.voice_session().is_some_and(|v| !v.connecting) {
        assert!(Instant::now() < deadline, "initial join");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    voice.set_deafened(true);
    tokio::time::sleep(Duration::from_millis(300)).await;

    let _guard = Restart;
    let t0 = Instant::now();
    assert!(std::process::Command::new("docker").args(["stop", "-t", "1", "dissonance-livekit"]).status().unwrap().success());
    println!("livekit stopped");

    // Wait for the SDK to give up and our rejoin loop to take over.
    let mut last = None;
    loop {
        let link = store.voice_session().map(|s| s.link);
        if link != last {
            println!("  {:>5.1}s link={link:?}", t0.elapsed().as_secs_f32());
            last = link;
        }
        if matches!(link, Some(VoiceLink::Rejoining { attempt }) if attempt >= 2) {
            break;
        }
        assert!(t0.elapsed() < Duration::from_secs(120), "never switched to rejoining");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(std::process::Command::new("docker").args(["start", "dissonance-livekit"]).status().unwrap().success());
    println!("  {:>5.1}s livekit started again", t0.elapsed().as_secs_f32());

    loop {
        let sess = store.voice_session();
        let link = sess.as_ref().map(|s| s.link);
        if link != last {
            println!("  {:>5.1}s link={link:?}", t0.elapsed().as_secs_f32());
            last = link;
        }
        if sess.as_ref().is_some_and(|s| !s.connecting && s.link == VoiceLink::Connected) {
            break;
        }
        assert!(t0.elapsed() < Duration::from_secs(240), "never rejoined");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let sess = store.voice_session().unwrap();
    let toasts: Vec<String> = evt_rx
        .try_iter()
        .filter_map(|e| match e { CoreEvent::Toast { message } | CoreEvent::Error { message } => Some(message), _ => None })
        .collect();
    println!(
        "rejoined after {:.1}s; fresh token requests: {}; deafened kept: {}, muted: {}; toasts/errors: {toasts:?}",
        t0.elapsed().as_secs_f32(),
        requests.load(std::sync::atomic::Ordering::Relaxed),
        sess.deafened,
        sess.muted
    );
    assert!(requests.load(std::sync::atomic::Ordering::Relaxed) >= 1, "should have fetched a fresh token");
    assert!(sess.deafened && sess.muted, "deafen (and its mute) should survive the rejoin");
    assert!(toasts.iter().any(|t| t == "voice reconnected"));
    assert!(!toasts.iter().any(|t| t.starts_with("voice join failed")), "rejoin attempts should be quiet");

    voice.leave();
    tokio::time::sleep(Duration::from_millis(500)).await;
}
