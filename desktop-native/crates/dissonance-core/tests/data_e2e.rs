//! In-call chat + file transfer over LiveKit data streams (local container):
//!
//!   cargo test -p dissonance-core --test data_e2e -- --ignored --nocapture

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use dissonance_core::room_data::{self, CHAT_TOPIC, FILE_TOPIC};
use dissonance_core::store::{CallChatBody, FileState, Store};
use hmac::{Hmac, Mac};
use livekit::prelude::*;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn mint(room: &str, identity: &str, name: &str) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let claims = serde_json::json!({
        "iss": "devkey", "sub": identity, "name": name,
        "nbf": now - 300, "exp": now + 3600,
        "video": { "room": room, "roomJoin": true, "canPublish": true,
                   "canSubscribe": true, "canPublishData": true }
    });
    let payload = URL_SAFE_NO_PAD.encode(claims.to_string());
    let mut mac = Hmac::<Sha256>::new_from_slice(b"secret").unwrap();
    mac.update(format!("{header}.{payload}").as_bytes());
    format!("{header}.{payload}.{}", URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()))
}

fn store() -> Arc<Store> {
    let (tx, _rx) = std::sync::mpsc::channel();
    std::mem::forget(_rx); // keep the UI channel open for the test's lifetime
    Arc::new(Store::new(tx, false, false))
}

/// What the voice actor does for incoming streams, minus the actor.
fn pump(room_events: tokio::sync::mpsc::UnboundedReceiver<RoomEvent>, store: Arc<Store>) {
    let mut ev = room_events;
    tokio::spawn(async move {
        while let Some(e) = ev.recv().await {
            match e {
                RoomEvent::TextStreamOpened { reader, topic, participant_identity } if topic == CHAT_TOPIC => {
                    if let Some(r) = reader.take() {
                        room_data::receive_chat(store.clone(), r, participant_identity.0.clone(), participant_identity.0);
                    }
                }
                RoomEvent::ByteStreamOpened { reader, topic, participant_identity } if topic == FILE_TOPIC => {
                    if let Some(r) = reader.take() {
                        room_data::receive_file(store.clone(), r, participant_identity.0.clone(), participant_identity.0);
                    }
                }
                _ => {}
            }
        }
    });
}

async fn wait_for(what: &str, secs: u64, mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while !f() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn chat_and_file_roundtrip() {
    let dl = std::env::temp_dir().join(format!("dissonance-dl-{}", std::process::id()));
    std::env::set_var("DISSONANCE_DOWNLOAD_DIR", &dl);

    let url = std::env::var("LIVEKIT_URL").unwrap_or_else(|_| "ws://localhost:7880".into());
    let room = format!("data-e2e-{}", std::process::id());
    let (a, ea) = Room::connect(&url, &mint(&room, "alpha", "Alpha"), RoomOptions::default()).await.unwrap();
    let (b, eb) = Room::connect(&url, &mint(&room, "bravo", "Bravo"), RoomOptions::default()).await.unwrap();
    let (sa, sb) = (store(), store());
    pump(ea, sa.clone());
    pump(eb, sb.clone());
    tokio::time::sleep(Duration::from_millis(500)).await;

    // ---- chat both ways --------------------------------------------------
    room_data::send_chat(sa.clone(), a.local_participant(), "olá from alpha 👋".into());
    room_data::send_chat(sb.clone(), b.local_participant(), "hey alpha".into());
    room_data::send_chat(sa.clone(), a.local_participant(), "   ".into()); // ignored
    wait_for("chat on both sides", 10, || sa.call_chat().len() == 2 && sb.call_chat().len() == 2).await;
    let got_b: Vec<_> = sb.call_chat().into_iter().filter(|i| !i.mine).collect();
    assert_eq!(got_b[0].body, CallChatBody::Text("olá from alpha 👋".into()));
    assert_eq!(got_b[0].user_id, "alpha");
    assert_eq!(sb.call_chat_unread(), 1);
    println!("chat ok: {:?}", sb.call_chat().iter().map(|i| &i.body).collect::<Vec<_>>());

    // ---- 3 MB file alpha → bravo ----------------------------------------
    let src = std::env::temp_dir().join(format!("dissonance-src-{}.bin", std::process::id()));
    let mut seed = 0x9e37_79b9u32;
    let data: Vec<u8> = (0..3 * 1024 * 1024)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as u8
        })
        .collect();
    std::fs::write(&src, &data).unwrap();
    let started = Instant::now();
    room_data::send_file(sa.clone(), a.local_participant(), src.clone());

    let is_done = |s: &Arc<Store>, want_sent: bool| {
        s.call_chat().iter().any(|i| match &i.body {
            CallChatBody::File { state, .. } => {
                if want_sent { matches!(state, FileState::Sent) } else { matches!(state, FileState::Received(_)) }
            }
            _ => false,
        })
    };
    wait_for("file received", 60, || is_done(&sb, false)).await;
    wait_for("file sent", 10, || is_done(&sa, true)).await;
    let elapsed = started.elapsed();
    let saved = sb
        .call_chat()
        .into_iter()
        .find_map(|i| match i.body {
            CallChatBody::File { state: FileState::Received(p), progress, .. } => Some((p, progress)),
            _ => None,
        })
        .unwrap();
    let got = std::fs::read(&saved.0).unwrap();
    println!(
        "file: {} bytes in {:.2}s → {} (progress {:.2})",
        got.len(),
        elapsed.as_secs_f32(),
        saved.0.display(),
        saved.1
    );
    assert_eq!(Sha256::digest(&got), Sha256::digest(&data), "file corrupted in transit");
    assert!(saved.0.starts_with(&dl), "saved outside the download dir");

    // Same name again → no overwrite.
    room_data::send_file(sa.clone(), a.local_participant(), src.clone());
    wait_for("second file", 60, || {
        sb.call_chat().iter().filter(|i| matches!(&i.body, CallChatBody::File { state: FileState::Received(_), .. })).count() == 2
    })
    .await;
    let names: Vec<String> = sb
        .call_chat()
        .into_iter()
        .filter_map(|i| match i.body { CallChatBody::File { name, .. } => Some(name), _ => None })
        .collect();
    println!("received names: {names:?}");
    assert_ne!(names[0], names[1]);

    std::fs::remove_file(&src).ok();
    std::fs::remove_dir_all(&dl).ok();
    a.close().await.ok();
    b.close().await.ok();
}
