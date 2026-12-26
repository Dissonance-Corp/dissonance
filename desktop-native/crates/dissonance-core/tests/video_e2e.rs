//! Live video E2E against the local LiveKit container only (no Phoenix):
//! tokens are minted here with the dev key from `infra/livekit/livekit.yaml`.
//!
//!   cargo test -p dissonance-core --test video_e2e -- --ignored --nocapture
//!
//! Env overrides: LIVEKIT_URL (ws://localhost:7880), LIVEKIT_API_KEY
//! (devkey), LIVEKIT_API_SECRET (secret).
//!
//! `screen_capture_pipeline` needs an X11 display (XWayland is fine) and is
//! run with Wayland hidden so libwebrtc picks its X11 capturer instead of
//! the interactive portal:
//!
//!   env -u WAYLAND_DISPLAY XDG_SESSION_TYPE=x11 \
//!     cargo test -p dissonance-core --test video_e2e screen -- --ignored --nocapture

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use dissonance_core::media::{self, ShareKind, ShareSource, TileKind, TileMeta, VideoBoard};
use hmac::{Hmac, Mac};
use livekit::options::{TrackPublishOptions, VideoCodec};
use livekit::prelude::*;
use livekit::webrtc::prelude::{I420Buffer, VideoFrame, VideoRotation};
use livekit::webrtc::video_source::native::NativeVideoSource;
use livekit::webrtc::video_source::{RtcVideoSource, VideoResolution};
use sha2::Sha256;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn env_or(k: &str, d: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| d.to_string())
}

/// HS256 LiveKit access token (same grants the backend issues).
fn mint(room: &str, identity: &str, name: &str) -> String {
    let key = env_or("LIVEKIT_API_KEY", "devkey");
    let secret = env_or("LIVEKIT_API_SECRET", "secret");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let claims = serde_json::json!({
        "iss": key, "sub": identity, "name": name,
        "nbf": now - 300, "exp": now + 3600,
        "video": { "room": room, "roomJoin": true, "canPublish": true,
                   "canSubscribe": true, "canPublishData": true }
    });
    let payload = URL_SAFE_NO_PAD.encode(claims.to_string());
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(format!("{header}.{payload}").as_bytes());
    let sig = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    format!("{header}.{payload}.{sig}")
}

/// A solid I420 frame of the given luma/chroma.
fn solid(w: u32, h: u32, y: u8, u: u8, v: u8) -> I420Buffer {
    let mut b = I420Buffer::new(w, h);
    let (py, pu, pv) = b.data_mut();
    py.fill(y);
    pu.fill(u);
    pv.fill(v);
    b
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn remote_screen_share_reaches_video_board() {
    let url = env_or("LIVEKIT_URL", "ws://localhost:7880");
    let room_name = format!("video-e2e-{}", std::process::id());

    let mut opts = RoomOptions::default();
    opts.adaptive_stream = true;
    opts.dynacast = true;
    let (pub_room, _pub_events) =
        Room::connect(&url, &mint(&room_name, "alpha", "Alpha"), opts.clone())
            .await
            .expect("alpha connect");
    let (sub_room, mut sub_events) =
        Room::connect(&url, &mint(&room_name, "bravo", "Bravo"), opts)
            .await
            .expect("bravo connect");
    println!("both connected to {room_name}");

    // Alpha publishes a "screen share" fed with a solid red-ish frame.
    let (w, h) = (1280u32, 720u32);
    let source = NativeVideoSource::new(VideoResolution { width: w, height: h }, true);
    let track = LocalVideoTrack::create_video_track("screen", RtcVideoSource::Native(source.clone()));
    pub_room
        .local_participant()
        .publish_track(
            LocalTrack::Video(track),
            TrackPublishOptions {
                source: TrackSource::Screenshare,
                video_codec: VideoCodec::VP8,
                video_encoding: Some(livekit::options::screenshare::H720_FPS15.encoding),
                simulcast: true,
                ..Default::default()
            },
        )
        .await
        .expect("publish screen");
    println!("alpha published screen share");

    let feeder = {
        let source = source.clone();
        tokio::spawn(async move {
            // Y=81,U=90,V=240 ≈ pure red in BT.601.
            loop {
                source.capture_frame(&VideoFrame {
                    rotation: VideoRotation::VideoRotation0,
                    timestamp_us: 0,
                    frame_metadata: None,
                    buffer: solid(w, h, 81, 90, 240),
                });
                tokio::time::sleep(Duration::from_millis(66)).await;
            }
        })
    };

    // Bravo: subscribe and pump into a VideoBoard exactly like the app does.
    let board = Arc::new(VideoBoard::default());
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut decode = None;
    while decode.is_none() && Instant::now() < deadline {
        let ev = tokio::time::timeout(Duration::from_secs(1), sub_events.recv()).await;
        if let Ok(Some(RoomEvent::TrackSubscribed {
            track: RemoteTrack::Video(track),
            publication,
            participant,
        })) = ev
        {
            assert_eq!(publication.source(), TrackSource::Screenshare);
            let meta = TileMeta {
                id: publication.sid().to_string(),
                user_id: participant.identity().0.clone(),
                display_name: participant.name(),
                kind: TileKind::Screen,
                local: false,
            };
            decode = Some(media::spawn_remote_video(board.clone(), track.rtc_track(), meta));
        }
    }
    assert!(decode.is_some(), "bravo never subscribed to alpha's screen");

    // Wait for a decoded frame on the board.
    let tile = loop {
        if let Some(t) = board.tiles().into_iter().next() {
            break t;
        }
        assert!(Instant::now() < deadline, "no decoded frame reached the board");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    println!(
        "board tile: {} from {} ({}x{}, {} bytes)",
        tile.id,
        tile.display_name,
        tile.width,
        tile.height,
        tile.rgba.len()
    );
    assert_eq!(tile.user_id, "alpha");
    assert_eq!(tile.kind, TileKind::Screen);
    assert_eq!(tile.rgba.len(), (tile.width * tile.height * 4) as usize);
    let mid = ((tile.height / 2 * tile.width + tile.width / 2) * 4) as usize;
    let px = &tile.rgba[mid..mid + 4];
    println!("center pixel RGBA = {px:?}");
    assert!(px[0] > 180 && px[1] < 80 && px[2] < 80, "expected red, got {px:?}");

    feeder.abort();
    decode.unwrap().abort();
    pub_room.close().await.ok();
    sub_room.close().await.ok();
    println!("video E2E ok");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn screen_capture_pipeline() {
    let sources = media::list_share_sources();
    println!("share sources: {sources:#?}");
    let screen = sources
        .iter()
        .find(|s| s.kind == ShareKind::Screen)
        .cloned()
        .unwrap_or(ShareSource { kind: ShareKind::SystemPicker, id: 0, title: "picker".into() });

    let board = Arc::new(VideoBoard::default());
    let preview = TileMeta {
        id: "local:screen".into(),
        user_id: "me".into(),
        display_name: "Me".into(),
        kind: TileKind::Screen,
        local: true,
    };
    let mut cap = media::start_screen_capture(screen, board.clone(), preview, 30, dissonance_core::config::LiveQuality::P720.limit())
        .await
        .expect("capture starts");
    println!("capture running at {}x{}", cap.width, cap.height);
    assert!(cap.width >= 2 && cap.height >= 2);

    let deadline = Instant::now() + Duration::from_secs(5);
    while board.is_empty() {
        assert!(Instant::now() < deadline, "no preview frame");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let t = board.tiles().remove(0);
    println!("preview tile {}x{} seq {}", t.width, t.height, t.seq);
    assert!(t.width <= 1280);

    cap.stop();
    assert!(board.is_empty(), "preview tile cleared on stop");
}

/// Real webcam → LiveKit → second participant's VideoBoard.
///
///   cargo test -p dissonance-core --test video_e2e camera -- --ignored --nocapture
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn camera_publish_reaches_peer() {
    let cams = media::list_cameras();
    println!("cameras: {cams:#?}");
    assert!(!cams.is_empty(), "no camera attached");

    let local_board = Arc::new(VideoBoard::default());
    let preview = TileMeta {
        id: "local:camera".into(),
        user_id: "alpha".into(),
        display_name: "Alpha".into(),
        kind: TileKind::Camera,
        local: true,
    };
    let mut cap = media::start_camera_capture(Some(cams[0].clone()), local_board.clone(), preview, Default::default())
        .await
        .expect("camera starts");
    println!("camera running at {}x{}", cap.width, cap.height);

    let url = env_or("LIVEKIT_URL", "ws://localhost:7880");
    let room_name = format!("camera-e2e-{}", std::process::id());
    let (pub_room, _e) = Room::connect(&url, &mint(&room_name, "alpha", "Alpha"), RoomOptions::default())
        .await
        .expect("alpha connect");
    let (sub_room, mut sub_events) =
        Room::connect(&url, &mint(&room_name, "bravo", "Bravo"), RoomOptions::default())
            .await
            .expect("bravo connect");

    let track = LocalVideoTrack::create_video_track("camera", RtcVideoSource::Native(cap.source.clone()));
    pub_room
        .local_participant()
        .publish_track(
            LocalTrack::Video(track),
            TrackPublishOptions {
                source: TrackSource::Camera,
                video_codec: VideoCodec::VP8,
                video_encoding: Some(livekit::options::video::H720.encoding),
                simulcast: true,
                ..Default::default()
            },
        )
        .await
        .expect("publish camera");

    let board = Arc::new(VideoBoard::default());
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut decode = None;
    while decode.is_none() && Instant::now() < deadline {
        if let Ok(Some(RoomEvent::TrackSubscribed { track: RemoteTrack::Video(t), publication, participant })) =
            tokio::time::timeout(Duration::from_secs(1), sub_events.recv()).await
        {
            assert_eq!(publication.source(), TrackSource::Camera);
            let meta = TileMeta {
                id: publication.sid().to_string(),
                user_id: participant.identity().0.clone(),
                display_name: participant.name(),
                kind: TileKind::Camera,
                local: false,
            };
            decode = Some(media::spawn_remote_video(board.clone(), t.rtc_track(), meta));
        }
    }
    assert!(decode.is_some(), "bravo never subscribed to the camera");

    // Count decoded frames for ~3s to get a rough end-to-end fps.
    let mut first_seq = None;
    let mut last = None;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) || last.is_none() {
        assert!(Instant::now() < deadline + Duration::from_secs(5), "no decoded camera frame");
        if let Some(t) = board.tiles().into_iter().next() {
            first_seq.get_or_insert(t.seq);
            last = Some(t);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let t = last.unwrap();
    // Local capture rate from the preview (one preview per 2 frames).
    let p0 = local_board.tiles()[0].seq;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let p1 = local_board.tiles()[0].seq;
    // previews/2s × 2 frames per preview ÷ 2s
    println!("local capture ≈ {} fps", p1 - p0);
    println!(
        "peer decoded {}x{} camera from {}, ~{} frames in 3s; local preview tiles: {}",
        t.width,
        t.height,
        t.display_name,
        t.seq - first_seq.unwrap(),
        local_board.tiles().len()
    );
    assert_eq!(t.kind, TileKind::Camera);
    assert!(!local_board.is_empty(), "local preview missing");

    cap.stop();
    assert!(local_board.is_empty(), "preview cleared on stop");
    decode.unwrap().abort();
    pub_room.close().await.ok();
    sub_room.close().await.ok();
}
