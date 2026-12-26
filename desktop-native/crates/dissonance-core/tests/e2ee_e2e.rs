//! End-to-end encryption against the local LiveKit container:
//!
//!   cargo test -p dissonance-core --test e2ee_e2e -- --ignored --nocapture --test-threads=1
//!
//! `media_and_chat_only_readable_with_the_passphrase`: alpha publishes a
//! 440 Hz tone and a chat line with passphrase K. bravo (K) must hear the
//! tone and read the line; charlie (wrong passphrase) and dave (no E2EE —
//! what the SFU operator effectively sees) must get neither.
//!
//! `actor_flags_key_mismatch`: the real voice actor joins with K; a peer
//! with the wrong passphrase shows up as KeyMismatch in the roster, a peer
//! with K as Ok.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use dissonance_core::room_data::CHAT_TOPIC;
use dissonance_core::store::{SeatCrypto, Store};
use dissonance_core::voice::e2ee_options;
use futures_util::StreamExt;
use hmac::{Hmac, Mac};
use livekit::data_stream::api::{SendTextOptions, StreamReader};
use livekit::options::TrackPublishOptions;
use livekit::prelude::*;
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_source::{AudioSourceOptions, RtcAudioSource};
use livekit::webrtc::audio_stream::native::NativeAudioStream;
use sha2::Sha256;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const K: &str = "correct horse battery staple";

fn jwt(room: &str, identity: &str) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let claims = serde_json::json!({
        "iss": "devkey", "sub": identity, "name": identity,
        "nbf": now - 300, "exp": now + 3600,
        "video": { "room": room, "roomJoin": true, "canPublish": true, "canSubscribe": true, "canPublishData": true }
    });
    let payload = URL_SAFE_NO_PAD.encode(claims.to_string());
    let mut mac = Hmac::<Sha256>::new_from_slice(b"secret").unwrap();
    mac.update(format!("{header}.{payload}").as_bytes());
    format!("{header}.{payload}.{}", URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()))
}

fn url() -> String {
    std::env::var("LIVEKIT_URL").unwrap_or_else(|_| "ws://localhost:7880".into())
}

async fn join(room: &str, who: &str, key: Option<&str>) -> (Room, tokio::sync::mpsc::UnboundedReceiver<RoomEvent>) {
    let mut opts = RoomOptions::default();
    opts.encryption = key.map(|k| e2ee_options(&dissonance_core::voice::RoomKey::passphrase(k.to_string())));
    Room::connect(&url(), &jwt(room, who), opts).await.expect("connect")
}

async fn publish_tone(room: &Room) -> tokio::task::JoinHandle<()> {
    let opts = AudioSourceOptions { echo_cancellation: false, noise_suppression: false, auto_gain_control: false };
    let src = NativeAudioSource::new(opts, 48_000, 1, 100);
    let track = LocalAudioTrack::create_audio_track("tone", RtcAudioSource::Native(src.clone()));
    room.local_participant()
        .publish_track(LocalTrack::Audio(track), TrackPublishOptions { source: TrackSource::Microphone, ..Default::default() })
        .await
        .expect("publish");
    tokio::spawn(async move {
        let mut t = 0u64;
        loop {
            let data: Vec<i16> = (0..480)
                .map(|i| ((2.0 * std::f32::consts::PI * 440.0 * ((t + i) as f32 / 48_000.0)).sin() * 8_000.0) as i16)
                .collect();
            t += 480;
            let f = AudioFrame { data: data.into(), sample_rate: 48_000, num_channels: 1, samples_per_channel: 480 };
            if src.capture_frame(&f).await.is_err() {
                break;
            }
        }
    })
}

/// Fraction of signal energy at 440 Hz (Goertzel) over ~2 s of the first
/// subscribed audio track. ≈1 for the clean tone, ≈0 for silence/noise.
async fn tone_purity(events: &mut tokio::sync::mpsc::UnboundedReceiver<RoomEvent>) -> (f64, f64) {
    let deadline = Instant::now() + Duration::from_secs(15);
    let track = loop {
        assert!(Instant::now() < deadline, "no audio track subscribed");
        if let Ok(Some(RoomEvent::TrackSubscribed { track: RemoteTrack::Audio(t), .. })) =
            tokio::time::timeout(Duration::from_secs(1), events.recv()).await
        {
            break t;
        }
    };
    let mut stream = NativeAudioStream::new(track.rtc_track(), 48_000, 1);
    // Skip the first second (jitter buffer fill, key setup).
    let mut samples: Vec<f64> = Vec::new();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if let Ok(Some(f)) = tokio::time::timeout(Duration::from_millis(200), stream.next()).await {
            if start.elapsed() > Duration::from_secs(1) {
                samples.extend(f.data.iter().map(|&s| s as f64));
            }
        }
    }
    let n = samples.len().max(1) as f64;
    let energy: f64 = samples.iter().map(|s| s * s).sum::<f64>() / n;
    let w = 2.0 * std::f64::consts::PI * 440.0 / 48_000.0;
    let (mut s1, mut s2) = (0.0, 0.0);
    for &x in &samples {
        let s0 = x + 2.0 * w.cos() * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let power = (s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2) / n;
    let purity = if energy > 1.0 { (2.0 * power / n / energy).min(1.0) } else { 0.0 };
    (purity, energy.sqrt())
}

async fn first_chat(events: &mut tokio::sync::mpsc::UnboundedReceiver<RoomEvent>, secs: u64) -> Option<String> {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        if let Ok(Some(RoomEvent::TextStreamOpened { reader, topic, .. })) =
            tokio::time::timeout(Duration::from_millis(300), events.recv()).await
        {
            if topic == CHAT_TOPIC {
                if let Some(r) = reader.take() {
                    return r.read_all().await.ok();
                }
            }
        }
    }
    None
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn media_and_chat_only_readable_with_the_passphrase() {
    let room = format!("e2ee-{}", std::process::id());
    let (alpha, _ea) = join(&room, "alpha", Some(K)).await;
    let (_bravo, mut eb) = join(&room, "bravo", Some(K)).await;
    let (_charlie, mut ec) = join(&room, "charlie", Some("wrong passphrase")).await;
    let (_dave, mut ed) = join(&room, "dave", None).await;
    assert!(alpha.local_participant().is_encrypted() || alpha.e2ee_manager().enabled());

    let tone = publish_tone(&alpha).await;
    let (b, c, d) = tokio::join!(tone_purity(&mut eb), tone_purity(&mut ec), tone_purity(&mut ed));
    println!("440 Hz purity / rms — bravo (right key): {:.2}/{:.0}, charlie (wrong key): {:.2}/{:.0}, dave (no e2ee): {:.2}/{:.0}", b.0, b.1, c.0, c.1, d.0, d.1);
    assert!(b.0 > 0.8, "bravo should hear the clean tone");
    assert!(c.0 < 0.2, "charlie must not hear it");
    assert!(d.0 < 0.2, "dave (≈ the SFU's view) must not hear it");

    alpha
        .local_participant()
        .send_text("secret plans 🤫", SendTextOptions::new_with_topic(CHAT_TOPIC))
        .await
        .expect("send chat");
    let (cb, cc, cd) = tokio::join!(first_chat(&mut eb, 5), first_chat(&mut ec, 5), first_chat(&mut ed, 5));
    println!("chat — bravo: {cb:?}, charlie: {cc:?}, dave: {cd:?}");
    assert_eq!(cb.as_deref(), Some("secret plans 🤫"));
    assert_ne!(cc.as_deref(), Some("secret plans 🤫"));
    assert_ne!(cd.as_deref(), Some("secret plans 🤫"));
    tone.abort();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn actor_flags_key_mismatch() {
    let room = format!("e2ee-actor-{}", std::process::id());
    let (evt_tx, _evt_rx) = std::sync::mpsc::channel();
    let store = Arc::new(Store::new(evt_tx, false, false));
    let (core_tx, _core_rx) = tokio::sync::mpsc::unbounded_channel();
    let voice = dissonance_core::voice::spawn(tokio::runtime::Handle::current(), store.clone(), core_tx);
    let tok: dissonance_core::models::VoiceToken = serde_json::from_value(serde_json::json!({
        "token": jwt(&room, "me"), "url": url(), "room": room, "canSpeak": false, "canVideo": false
    }))
    .unwrap();
    voice.join("chan-e2ee".into(), tok, Some(dissonance_core::voice::RoomKey::passphrase(K.into())));

    let (wrong, _ew) = join(&room, "wrong", Some("nope")).await;
    let (right, _er) = join(&room, "right", Some(K)).await;
    let t1 = publish_tone(&wrong).await;
    let t2 = publish_tone(&right).await;

    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let seats = store.voice_members();
        let get = |id: &str| seats.iter().find(|s| s.user_id == id).map(|s| s.crypto);
        if get("wrong") == Some(SeatCrypto::KeyMismatch) && get("right") == Some(SeatCrypto::Ok) {
            println!("roster crypto: {:?}", seats.iter().map(|s| (&s.user_id, s.crypto)).collect::<Vec<_>>());
            break;
        }
        assert!(Instant::now() < deadline, "roster never flagged: {:?}", seats.iter().map(|s| (&s.user_id, s.crypto)).collect::<Vec<_>>());
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(store.voice_session().unwrap().encrypted);
    t1.abort();
    t2.abort();
    voice.leave();
    tokio::time::sleep(Duration::from_millis(300)).await;
}
