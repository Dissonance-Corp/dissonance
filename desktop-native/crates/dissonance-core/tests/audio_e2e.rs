//! Mic encoding profiles on the wire, against the local LiveKit container:
//! publishes broadband noise with each `VoiceQuality` and reads WebRTC
//! sender stats (negotiated codec, measured bitrate).
//!
//!   cargo test -p dissonance-core --test audio_e2e -- --ignored --nocapture

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use dissonance_core::config::VoiceQuality;
use dissonance_core::voice::mic_options;
use hmac::{Hmac, Mac};
use livekit::prelude::*;
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_source::{AudioSourceOptions, RtcAudioSource};
use livekit::webrtc::stats::RtcStats;
use sha2::Sha256;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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

/// (codec mime, bytes_sent) of the audio sender.
fn sender(stats: &[RtcStats]) -> (String, u64) {
    let mut bytes = 0;
    let mut codec_id = String::new();
    for s in stats {
        if let RtcStats::OutboundRtp(o) = s {
            bytes += o.sent.bytes_sent;
            codec_id = o.stream.codec_id.clone();
        }
    }
    let mime = stats
        .iter()
        .find_map(|s| match s {
            RtcStats::Codec(c) if c.rtc.id == codec_id => Some(c.codec.mime_type.clone()),
            _ => None,
        })
        .unwrap_or_default();
    (mime, bytes)
}

async fn measure(q: VoiceQuality) -> (String, f64) {
    let url = std::env::var("LIVEKIT_URL").unwrap_or_else(|_| "ws://localhost:7880".into());
    let room_name = format!("audio-e2e-{:?}-{}", q, std::process::id());
    let (room, _ev) = Room::connect(&url, &mint(&room_name, "alpha"), RoomOptions::default())
        .await
        .expect("connect");
    // A listener, so the SFU forwards (and RED gets exercised end to end).
    let (peer, _pev) = Room::connect(&url, &mint(&room_name, "bravo"), RoomOptions::default())
        .await
        .expect("peer connect");

    let opts = AudioSourceOptions { echo_cancellation: false, noise_suppression: false, auto_gain_control: false };
    let source = NativeAudioSource::new(opts, 48_000, 1, 100);
    let track = LocalAudioTrack::create_audio_track("mic", RtcAudioSource::Native(source.clone()));
    room.local_participant()
        .publish_track(LocalTrack::Audio(track.clone()), mic_options(q))
        .await
        .expect("publish");

    // Broadband noise: worst case for Opus, pushes it to its bitrate cap.
    let feeder = tokio::spawn(async move {
        let mut seed: u32 = 0x1234_5678;
        loop {
            let data: Vec<i16> = (0..480)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    (seed as i16) / 4
                })
                .collect();
            let frame = AudioFrame { data: data.into(), sample_rate: 48_000, num_channels: 1, samples_per_channel: 480 };
            if source.capture_frame(&frame).await.is_err() {
                break;
            }
        }
    });

    tokio::time::sleep(Duration::from_secs(3)).await; // let BWE settle
    let (_, b0) = sender(&track.get_stats().await.expect("stats"));
    tokio::time::sleep(Duration::from_secs(4)).await;
    let (mime, b1) = sender(&track.get_stats().await.expect("stats"));
    let kbps = (b1 - b0) as f64 * 8.0 / 4.0 / 1000.0;

    feeder.abort();
    room.close().await.ok();
    peer.close().await.ok();
    (mime, kbps)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn quality_profiles_reach_the_wire() {
    let mut results = Vec::new();
    for q in VoiceQuality::ALL {
        let (mime, kbps) = measure(q).await;
        println!("{q:?}: codec={mime} ≈ {kbps:.0} kbps on the wire (cap {} kbps payload)", q.bitrate() / 1000);
        results.push((q, mime, kbps));
    }
    // RED carries the previous frame in every packet: ~2x the payload cap
    // on the wire (plus headers). Without it we'd see ~1.1-1.25x.
    for (q, mime, kbps) in &results {
        assert!(mime.eq_ignore_ascii_case("audio/opus"), "{q:?}: unexpected codec {mime}");
        let cap = q.bitrate() as f64 / 1000.0;
        assert!(*kbps > cap * 1.7, "{q:?}: {kbps:.0} kbps — RED redundancy missing?");
        assert!(*kbps < cap * 2.6, "{q:?}: {kbps:.0} kbps — bitrate cap not applied?");
    }
    let rate = |q| results.iter().find(|r| r.0 == q).unwrap().2;
    assert!(rate(VoiceQuality::High) > rate(VoiceQuality::Standard) * 1.2, "High not above Standard");
    assert!(rate(VoiceQuality::Music) > rate(VoiceQuality::High) * 1.2, "Music not above High");
}
