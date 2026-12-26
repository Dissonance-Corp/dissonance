//! Our audio pipeline against the local LiveKit container and the real
//! default audio devices (no PlatformAudio anywhere):
//!
//!   cargo test -p dissonance-core --test voice_audio_e2e -- --ignored --nocapture --test-threads=1
//!
//! `echo_cancellation_report` plays a tone out of the speakers and reports
//! what the mic path publishes with AEC on vs off. It only asserts when the
//! speakers are audibly reaching the mic (headphones → nothing to cancel).

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use dissonance_core::audio::{self, AtomicF32, AudioEngine};
use dissonance_core::config::AudioConfig;
use futures_util::StreamExt;
use hmac::{Hmac, Mac};
use livekit::options::TrackPublishOptions;
use livekit::prelude::*;
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_source::{AudioSourceOptions, RtcAudioSource};
use livekit::webrtc::audio_stream::native::NativeAudioStream;
use sha2::Sha256;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn mint(room: &str, identity: &str) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let claims = serde_json::json!({
        "iss": "devkey", "sub": identity, "name": identity,
        "nbf": now - 300, "exp": now + 3600,
        "video": { "room": room, "roomJoin": true, "canPublish": true, "canSubscribe": true }
    });
    let payload = URL_SAFE_NO_PAD.encode(claims.to_string());
    let mut mac = Hmac::<Sha256>::new_from_slice(b"secret").unwrap();
    mac.update(format!("{header}.{payload}").as_bytes());
    format!("{header}.{payload}.{}", URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()))
}

async fn connect(room: &str, who: &str) -> (Room, tokio::sync::mpsc::UnboundedReceiver<RoomEvent>) {
    let url = std::env::var("LIVEKIT_URL").unwrap_or_else(|_| "ws://localhost:7880".into());
    Room::connect(&url, &mint(room, who), RoomOptions::default()).await.expect("connect")
}

/// Publishes a 440 Hz tone (-12 dBFS) from `room`; returns the feeder.
async fn publish_tone(room: &Room) -> tokio::task::JoinHandle<()> {
    let opts = AudioSourceOptions { echo_cancellation: false, noise_suppression: false, auto_gain_control: false };
    let src = NativeAudioSource::new(opts, 48_000, 1, 100);
    let track = LocalAudioTrack::create_audio_track("tone", RtcAudioSource::Native(src.clone()));
    room.local_participant()
        .publish_track(LocalTrack::Audio(track), TrackPublishOptions { source: TrackSource::Microphone, ..Default::default() })
        .await
        .expect("publish tone");
    tokio::spawn(async move {
        let mut t = 0u64;
        loop {
            let data: Vec<i16> = (0..480)
                .map(|i| {
                    let x = (t + i) as f32 / 48_000.0;
                    ((2.0 * std::f32::consts::PI * 440.0 * x).sin() * 8_000.0) as i16
                })
                .collect();
            t += 480;
            let frame = AudioFrame { data: data.into(), sample_rate: 48_000, num_channels: 1, samples_per_channel: 480 };
            if src.capture_frame(&frame).await.is_err() {
                break;
            }
        }
    })
}

/// Waits for the first remote audio track in `events`.
async fn next_audio(events: &mut tokio::sync::mpsc::UnboundedReceiver<RoomEvent>) -> (RemoteAudioTrack, String, String) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if let Ok(Some(RoomEvent::TrackSubscribed { track: RemoteTrack::Audio(t), publication, participant })) =
            tokio::time::timeout(Duration::from_secs(1), events.recv()).await
        {
            return (t, publication.sid().to_string(), participant.identity().0.clone());
        }
    }
    panic!("no remote audio track subscribed");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn remote_audio_plays_through_engine() {
    let room_name = format!("engine-play-{}", std::process::id());
    let (alpha, _ea) = connect(&room_name, "alpha").await;
    let (bravo, mut eb) = connect(&room_name, "bravo").await;
    let tone = publish_tone(&alpha).await;

    let level = Arc::new(AtomicF32::new(0.0));
    // Listen-only: just the speaker path.
    let mut engine = AudioEngine::start(&AudioConfig::default(), false, level).expect("engine");
    let (track, sid, user) = next_audio(&mut eb).await;
    let feed = audio::spawn_remote_audio(engine.shared.clone(), track.rtc_track(), sid, user.clone());

    let mut peak = 0f32;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(4) {
        peak = peak.max(engine.shared.output_level.get());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let rendered = engine.shared.rendered_chunks.load(Ordering::Relaxed);
    println!("output level peak {peak:.2}, rendered {rendered} chunks in ~4 s");
    assert!(peak > 0.6, "tone (~-12 dBFS ≈ 0.8) should reach the speaker path, got {peak}");
    assert!((350..=450).contains(&rendered), "DSP clock should run at 100 Hz, got {rendered}/4s");

    // Per-user volume at 0 → silence.
    let mut cfg = AudioConfig::default();
    cfg.user_volumes.insert(user, 0.0);
    engine.apply(&cfg);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut after = 0f32;
    for _ in 0..20 {
        after = after.max(engine.shared.output_level.get());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    println!("output level with user volume 0: {after:.2}");
    assert!(after < 0.05, "per-user volume 0 should silence them");

    // Deafen also silences.
    engine.apply(&AudioConfig::default());
    engine.set_deafened(true);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(engine.shared.output_level.get() < 0.05, "deafen should silence playback");

    feed.abort();
    tone.abort();
    engine.stop();
    alpha.close().await.ok();
    bravo.close().await.ok();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn mic_publishes_through_engine() {
    let room_name = format!("engine-mic-{}", std::process::id());
    let (alpha, _ea) = connect(&room_name, "alpha").await;
    let (bravo, mut eb) = connect(&room_name, "bravo").await;

    let level = Arc::new(AtomicF32::new(0.0));
    let engine = AudioEngine::start(&AudioConfig::default(), true, level).expect("engine with mic");
    let track = LocalAudioTrack::create_audio_track("microphone", RtcAudioSource::Native(engine.source.clone()));
    alpha
        .local_participant()
        .publish_track(LocalTrack::Audio(track), TrackPublishOptions { source: TrackSource::Microphone, ..Default::default() })
        .await
        .expect("publish mic");

    let (remote, _, _) = next_audio(&mut eb).await;
    let mut stream = NativeAudioStream::new(remote.rtc_track(), 48_000, 1);
    let mut frames = 0;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if let Ok(Some(_)) = tokio::time::timeout(Duration::from_millis(200), stream.next()).await {
            frames += 1;
        }
    }
    let captured = engine.shared.captured_chunks.load(Ordering::Relaxed);
    println!("mic: captured {captured} chunks; bravo received {frames} frames in 3 s; level now {:.2}", engine.input_level());
    assert!(captured > 250, "mic capture should run ~100 chunks/s, got {captured}");
    assert!(frames > 200, "bravo should receive our mic stream, got {frames}");

    drop(engine);
    alpha.close().await.ok();
    bravo.close().await.ok();
}

/// Speaker → room → mic: what leaks into what we publish, AEC on vs off.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn echo_cancellation_report() {
    async fn run(aec: bool) -> f32 {
        let room_name = format!("engine-aec-{aec}-{}", std::process::id());
        let (alpha, _ea) = connect(&room_name, "alpha").await;
        let (bravo, mut eb) = connect(&room_name, "bravo").await;
        let tone = publish_tone(&alpha).await;

        let cfg = AudioConfig { echo_cancellation: aec, noise_suppression: false, auto_gain_control: false, ..Default::default() };
        let level = Arc::new(AtomicF32::new(0.0));
        let engine = AudioEngine::start(&cfg, true, level).expect("engine");
        let (track, sid, user) = next_audio(&mut eb).await;
        let feed = audio::spawn_remote_audio(engine.shared.clone(), track.rtc_track(), sid, user);

        tokio::time::sleep(Duration::from_secs(3)).await; // AEC converges
        let mut sum = 0f32;
        for _ in 0..100 {
            sum += engine.input_level();
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        feed.abort();
        tone.abort();
        drop(engine);
        alpha.close().await.ok();
        bravo.close().await.ok();
        sum / 100.0
    }
    let off = run(false).await;
    let on = run(true).await;
    println!("published mic level while the speakers play a tone: AEC off {off:.2}, AEC on {on:.2}");
    if off > 0.45 {
        assert!(on < off - 0.15, "AEC should cut the echo noticeably (off {off:.2}, on {on:.2})");
    } else {
        println!("speakers barely reach the mic (headphones?) — nothing to cancel, not asserting");
    }
}
