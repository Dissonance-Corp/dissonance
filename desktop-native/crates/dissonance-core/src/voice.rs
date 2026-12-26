//! LiveKit voice: room connection, mic/screen publication, remote video
//! subscription and event → store mapping.
//!
//! LiveKit participant `identity` is the Dissonance user id and `name` is the
//! display name, so room participants map 1:1 onto users (see
//! `backend/lib/dissonance/voice.ex`). Audio runs through our own
//! [`AudioEngine`] (devices, echo cancel, per-user volume); remote video is
//! decoded into the store's [`VideoBoard`](crate::media::VideoBoard).
//!
//! One actor for the whole app lifetime (`spawn`): the ADM stays warm across
//! WS reconnects. Commands come in through `VoiceHandle`; the loop handles
//! commands while disconnected and multiplexes commands + room events while
//! a room is joined. Slow work that waits on the user (the OS screen picker)
//! runs in a side task and reports back through the same command channel.

use crate::cmd::CoreEvent;
use crate::media::{self, CameraDevice, Capture, ShareSource, TileKind, TileMeta};
use crate::config::VoiceQuality;
use crate::models::VoiceToken;
use crate::store::{LiveShare, ShareAudio, Quality, SeatCrypto, ShareState, Store, VoiceLink, VoiceSeat, VoiceSession};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use livekit::options::{AudioEncoding, DegradationPreference, TrackPublishOptions, VideoCodec, VideoEncoding, VideoPreset};
use livekit::prelude::{
    LocalAudioTrack, LocalParticipant, LocalTrack, LocalVideoTrack, RemoteParticipant,
    RemoteTrack, Room, RoomEvent, RoomOptions, TrackKind, TrackSid, TrackSource,
};
use livekit::webrtc::video_source::RtcVideoSource;
use livekit::e2ee::key_provider::{KeyProvider, KeyProviderOptions};
use livekit::e2ee::{E2eeOptions, EncryptionType};
use livekit::DisconnectReason;
use crate::audio::{self, AudioEngine};
use livekit::webrtc::audio_source::RtcAudioSource;

/// Handle from the session actor (or anywhere) into the voice actor.
#[derive(Clone)]
pub struct VoiceHandle {
    tx: UnboundedSender<VoiceMsg>,
}

/// "Someone started / stopped watching your live" (web `lib/liveWatch.ts`):
/// `{"watching": bool}`, sent only to the streamer, who hears a cue.
pub const LIVE_WATCH_TOPIC: &str = "dissonance-live-watch";

/// The key a call is encrypted with, and its slot in LiveKit's key ring: a channel's
/// passphrase (slot 0), or an encrypted conversation's call key (docs/e2ee.md §16), whose
/// slot is its group's epoch, so a new key does not cut off who still has the old one.
#[derive(Clone)]
pub struct RoomKey {
    pub text: String,
    pub index: i32,
}

impl std::fmt::Debug for RoomKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "RoomKey {{ index: {}, .. }}", self.index)
    }
}

impl RoomKey {
    pub fn passphrase(text: String) -> Self {
        Self { text, index: 0 }
    }
}

enum VoiceMsg {
    Join { channel_id: String, token: VoiceToken, e2ee_key: Option<RoomKey> },
    Leave,
    SetMuted { muted: bool },
    SetDeafened { deafened: bool },
    /// Re-read `store.audio_config()` (devices, gains, processing).
    ApplyAudio,
    SendChat { text: String },
    /// Raw reliable data packet (drawing over screen shares).
    SendData { payload: Vec<u8> },
    /// Tell `user_id` I started (or stopped) watching their live.
    LiveWatch { user_id: String, watching: bool },
    /// A controle remoto message to one person (`remote_control`).
    Control { to: String, msg: crate::remote_control::Msg },
    /// Say (or stop saying) in my attributes that this app can be controlled.
    AnnounceControl,
    /// Internal: has `user_id`'s media decrypted yet? (see `CRYPTO_GRACE`)
    CryptoCheck { user_id: String },
    SendFile { path: std::path::PathBuf },
    /// Re-publish the mic with the store's current quality profile.
    RefreshMic,
    /// Start/stop the standalone mic test (level meter without a call).
    MicTest { on: bool },
    /// My soundboard play (already allowed and counted by the backend):
    /// tell the call, then play it here too.
    BroadcastSound { event: crate::soundboard::SoundEvent, me: String },
    /// Decoded samples only I hear (the add-sound trimmer).
    PreviewSamples { samples: Arc<Vec<i16>>, volume: f32 },
    StartVideo(StartReq),
    StopVideo(Outgoing),
    /// A remote video's on-screen size (physical px) changed bucket.
    VideoShown { sid: String, height: u32 },
    /// The watched lives changed: ask for (or drop) their tracks.
    ApplySubscriptions,
    /// New live settings: sound on/off applies in place; quality or frame
    /// rate restart the share with the same source.
    LiveSettings(crate::config::LiveSettings),
    /// Internal: a capture side task finished starting (or failed).
    VideoReady { kind: Outgoing, gen: u64, result: anyhow::Result<Capture> },
}

/// Our two outgoing video feeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outgoing {
    Screen,
    Camera,
}

enum StartReq {
    Screen(ShareSource),
    /// `None` = first/default camera.
    Camera(Option<CameraDevice>),
}

impl StartReq {
    fn kind(&self) -> Outgoing {
        match self {
            StartReq::Screen(_) => Outgoing::Screen,
            StartReq::Camera(_) => Outgoing::Camera,
        }
    }
}

impl VoiceHandle {
    /// `e2ee_key`: the channel passphrase; `Some` makes the call end-to-end
    /// encrypted (media + data). Everyone in the call needs the same one.
    pub fn join(&self, channel_id: String, token: VoiceToken, e2ee_key: Option<RoomKey>) {
        let _ = self.tx.send(VoiceMsg::Join { channel_id, token, e2ee_key });
    }

    pub fn leave(&self) {
        let _ = self.tx.send(VoiceMsg::Leave);
    }

    /// Mute/unmute our mic in the current room.
    pub fn set_muted(&self, muted: bool) {
        let _ = self.tx.send(VoiceMsg::SetMuted { muted });
    }

    /// Deafen (silences playback and mutes the mic, Discord-style).
    pub fn set_deafened(&self, deafened: bool) {
        let _ = self.tx.send(VoiceMsg::SetDeafened { deafened });
    }

    /// Send a line to the in-call chat.
    pub fn send_chat(&self, text: String) {
        let _ = self.tx.send(VoiceMsg::SendChat { text });
    }

    pub fn send_data(&self, payload: Vec<u8>) {
        let _ = self.tx.send(VoiceMsg::SendData { payload });
    }

    /// Tell the streamer `user_id` that I started or stopped watching their live.
    pub fn announce_watch(&self, user_id: String, watching: bool) {
        let _ = self.tx.send(VoiceMsg::LiveWatch { user_id, watching });
    }

    /// A controle remoto message to `to` (reliable, to that person only).
    pub fn send_control(&self, to: &str, msg: crate::remote_control::Msg) {
        let _ = self.tx.send(VoiceMsg::Control { to: to.to_string(), msg });
    }

    /// Re-says whether this app can be controlled (the option changed, a live started or ended).
    pub fn announce_control(&self) {
        let _ = self.tx.send(VoiceMsg::AnnounceControl);
    }

    /// Stream a file to everyone in the room.
    pub fn send_file(&self, path: std::path::PathBuf) {
        let _ = self.tx.send(VoiceMsg::SendFile { path });
    }

    /// Apply changed audio settings to the live pipeline.
    pub fn apply_audio(&self) {
        let _ = self.tx.send(VoiceMsg::ApplyAudio);
    }

    /// Apply a changed voice quality profile to the live mic.
    pub fn refresh_mic(&self) {
        let _ = self.tx.send(VoiceMsg::RefreshMic);
    }

    pub fn broadcast_sound(&self, event: crate::soundboard::SoundEvent, me: String) {
        let _ = self.tx.send(VoiceMsg::BroadcastSound { event, me });
    }

    pub fn preview_samples(&self, samples: Arc<Vec<i16>>, volume: f32) {
        let _ = self.tx.send(VoiceMsg::PreviewSamples { samples, volume });
    }

    /// Start/stop a standalone mic test: opens the input device and feeds the
    /// store's level meter without joining a call. Ignored while in one (the
    /// meter is already live there).
    pub fn set_mic_test(&self, on: bool) {
        let _ = self.tx.send(VoiceMsg::MicTest { on });
    }

    pub fn set_live_settings(&self, settings: crate::config::LiveSettings) {
        let _ = self.tx.send(VoiceMsg::LiveSettings(settings));
    }

    /// Start sharing `source` (`None` stops the current share). While
    /// sharing, a new source switches the live (its clock keeps running).
    pub fn set_screen_share(&self, source: Option<ShareSource>) {
        let _ = self.tx.send(match source {
            Some(source) => VoiceMsg::StartVideo(StartReq::Screen(source)),
            None => VoiceMsg::StopVideo(Outgoing::Screen),
        });
    }

    /// Turn the camera on (`device` None = default) or off.
    /// Re-reads `store.watching` and subscribes accordingly.
    pub fn apply_subscriptions(&self) {
        let _ = self.tx.send(VoiceMsg::ApplySubscriptions);
    }

    pub fn video_shown(&self, sid: String, height: u32) {
        let _ = self.tx.send(VoiceMsg::VideoShown { sid, height });
    }

    pub fn set_camera(&self, enabled: bool, device: Option<CameraDevice>) {
        let _ = self.tx.send(if enabled {
            VoiceMsg::StartVideo(StartReq::Camera(device))
        } else {
            VoiceMsg::StopVideo(Outgoing::Camera)
        });
    }
}

/// Spawns the voice actor on `rt`.
/// `core_tx` lets the actor ask the session for a fresh voice token when it
/// has to rejoin on its own (the actor has no API client).
pub fn spawn(
    rt: tokio::runtime::Handle,
    store: Arc<Store>,
    core_tx: UnboundedSender<crate::cmd::Cmd>,
) -> VoiceHandle {
    let (tx, rx) = unbounded_channel::<VoiceMsg>();
    rt.spawn(voice_loop(store, tx.clone(), rx, core_tx));
    VoiceHandle { tx }
}

/// Automatic rejoin after the SDK gave up on a dropped room.
struct Rejoin {
    channel_id: String,
    attempt: u32,
    at: tokio::time::Instant,
    muted: bool,
    deafened: bool,
    joined_at: i64,
}

/// Backoff before rejoin attempt `n` (1-based): 1, 2, 4, 8, 15, 15… s.
fn rejoin_delay(attempt: u32) -> std::time::Duration {
    std::time::Duration::from_secs((1u64 << attempt.saturating_sub(1).min(4)).min(15))
}

/// Attempts before we give up (~1 min of trying).
const REJOIN_ATTEMPTS: u32 = 8;

/// A running outgoing feed: the capture thread and its publication.
struct Published {
    capture: Capture,
    sid: TrackSid,
}

/// One outgoing feed's state: what's live plus the generation of the start
/// in flight (results from superseded starts are dropped).
#[derive(Default)]
struct FeedSlot {
    live: Option<Published>,
    gen: u64,
    /// Screen only: what was asked for, and when the live started (kept
    /// while the share restarts for a quality change or a new source).
    source: Option<ShareSource>,
    since_ms: Option<i64>,
}

/// The screen's sound, published next to the share.
struct ScreenAudioPub {
    capture: crate::screen_audio::ScreenAudio,
    sid: TrackSid,
}

/// Everything bound to the current room. `room` and `events` are separate
/// locals-in-a-struct so the `select!` arms borrow different variables; they
/// are always Some/None together, with `None` only inside `join_room`.
struct Live {
    channel_id: String,
    room: Option<Room>,
    /// Drawing packets, sent one after the other by one task: a stroke goes out in many
    /// pieces, and tasks of their own could send them out of order.
    data_out: Option<UnboundedSender<Vec<u8>>>,
    events: Option<UnboundedReceiver<RoomEvent>>,
    /// Our audio pipeline; lives exactly as long as the room.
    audio: Option<AudioEngine>,
    /// Mixer feeds per subscribed remote audio track.
    remote_audio: HashMap<TrackSid, tokio::task::JoinHandle<()>>,
    /// Mic mute state to restore when undeafening.
    muted_before_deafen: bool,
    /// Connection quality by participant identity.
    quality: HashMap<String, Quality>,
    /// Track owning our mic publication (drives mute/unmute).
    mic_sid: Option<TrackSid>,
    /// `check_mic` already logged that the mic disagrees with the UI: once per episode.
    mic_warned: bool,
    can_video: bool,
    screen: FeedSlot,
    camera: FeedSlot,
    screen_audio: Option<ScreenAudioPub>,
    /// Settings the running share was published with.
    live_settings: crate::config::LiveSettings,
    /// Decode tasks per subscribed remote video track.
    remote_video: HashMap<TrackSid, tokio::task::JoinHandle<()>>,
    /// Simulcast quality already requested per track sid (skip no-ops).
    wanted_quality: HashMap<String, livekit::track::VideoQuality>,
    /// An encrypted conversation's call: the key it is on now (docs/e2ee.md §16).
    call_key: Option<RoomKey>,
}

impl Live {
    fn gen(&self, kind: Outgoing) -> u64 {
        match kind {
            Outgoing::Screen => self.screen.gen,
            Outgoing::Camera => self.camera.gen,
        }
    }

    fn slot(&mut self, kind: Outgoing) -> &mut FeedSlot {
        match kind {
            Outgoing::Screen => &mut self.screen,
            Outgoing::Camera => &mut self.camera,
        }
    }

    fn apply_mute(&self, muted: bool) {
        tracing::info!("mic {}", if muted { "closed" } else { "open" });
        // The engine first: silence leaves at once, even before LiveKit's mute lands (or if
        // it doesn't).
        if let Some(audio) = &self.audio {
            audio.set_mic_closed(muted);
        }
        let Some(room) = &self.room else { return };
        let local = room.local_participant();
        let mut touched = false;
        for (sid, pub_) in local.track_publications() {
            if pub_.kind() == TrackKind::Audio && Some(&sid) == self.mic_sid.as_ref() {
                touched = true;
                if muted && !pub_.is_muted() {
                    pub_.mute();
                } else if !muted && pub_.is_muted() {
                    pub_.unmute();
                }
            }
        }
        if !touched {
            tracing::debug!("no mic publication to mute");
        }
    }
}

async fn voice_loop(
    store: Arc<Store>,
    tx: UnboundedSender<VoiceMsg>,
    mut rx: UnboundedReceiver<VoiceMsg>,
    core_tx: UnboundedSender<crate::cmd::Cmd>,
) {
    let mut live: Option<Live> = None;
    let mut rejoin: Option<Rejoin> = None;
    // Standalone mic test (settings, out of a call): only the level meter runs.
    let mut test: Option<AudioEngine> = None;

    loop {
        // ---- while disconnected: commands (+ the rejoin timer) -------------
        if live.is_none() {
            let msg = match rejoin.as_mut() {
                Some(r) => tokio::select! {
                    m = rx.recv() => m,
                    _ = tokio::time::sleep_until(r.at) => {
                        if r.attempt > REJOIN_ATTEMPTS {
                            tracing::warn!("voice rejoin: giving up");
                            rejoin = None;
                            store.set_voice_session(None);
                            store.emit(CoreEvent::Toast {
                                message: crate::text::tr("core.voiceRejoinFailed", "couldn't get back into voice — rejoin when you're online", &[]),
                            });
                        } else {
                            tracing::info!("voice rejoin attempt {}", r.attempt);
                            let attempt = r.attempt;
                            store.update_voice_session(|s| s.link = VoiceLink::Rejoining { attempt });
                            // The session fetches a fresh token and sends Join back.
                            let _ = core_tx.send(crate::cmd::Cmd::VoiceJoin { channel_id: r.channel_id.clone() });
                            r.attempt += 1;
                            r.at = tokio::time::Instant::now() + rejoin_delay(r.attempt);
                        }
                        continue;
                    }
                },
                None => rx.recv().await,
            };
            let Some(msg) = msg else { return };
            match msg {
                VoiceMsg::Join { channel_id, token, e2ee_key } => {
                    // The call owns the devices; the test pipeline goes first.
                    test = None;
                    let restore = rejoin.take().filter(|r| r.channel_id == channel_id);
                    join_room(&store, &mut live, channel_id, token, e2ee_key, restore.is_some()).await;
                    match (live.as_mut(), restore) {
                        (Some(state), Some(r)) => {
                            tracing::info!("voice rejoined");
                            if r.deafened {
                                set_deafened(&store, state, true);
                            } else if r.muted {
                                state.apply_mute(true);
                                store.update_voice_session(|s| s.muted = true);
                            }
                            store.cue(crate::cues::SoundEvent::Reconnected);
                            store.emit(CoreEvent::Toast { message: crate::text::tr("core.voiceReconnected", "voice reconnected", &[]) });
                        }
                        // Attempt failed: keep the schedule going.
                        (None, Some(r)) => {
                            store.set_voice_session(Some(rejoining_session(&r)));
                            rejoin = Some(r);
                        }
                        _ => {}
                    }
                }
                VoiceMsg::Leave => {
                    if rejoin.take().is_some() {
                        store.set_voice_session(None);
                    }
                }
                VoiceMsg::MicTest { on } => {
                    if on && test.is_none() {
                        match AudioEngine::start(&store.audio_config(), true, store.audio_level.clone()) {
                            Ok(engine) => test = Some(engine),
                            Err(e) => store.emit(CoreEvent::Toast { message: crate::text::tr("core.micTestFailed", "mic test failed: {error}", &[("error", &e.to_string())]) }),
                        }
                    } else if !on {
                        test = None; // drop stops the pipeline and zeroes the meter
                    }
                }
                VoiceMsg::ApplyAudio => {
                    if let Some(engine) = test.as_mut() {
                        engine.apply(&store.audio_config());
                    }
                }
                // A capture that finished starting after we left: drop it.
                VoiceMsg::VideoReady { result: Ok(mut cap), .. } => cap.stop(),
                // Leave/SetMuted/share while disconnected: nothing to do.
                _ => {}
            }
            continue;
        }

        // ---- connected: multiplex commands and room events ------------------
        // Ping refresh, like the web's VoicePing (every 2 s).
        let mut ping = tokio::time::interval(std::time::Duration::from_secs(2));
        ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                biased;

                msg = rx.recv() => {
                    let Some(msg) = msg else { return };
                    match msg {
                        VoiceMsg::Join { channel_id, token, e2ee_key } => {
                            join_room(&store, &mut live, channel_id, token, e2ee_key, false).await;
                            if live.is_some() {
                                break; // reconnect the event select with the new room
                            }
                        }
                        VoiceMsg::Leave => {
                            store.cue(crate::cues::SoundEvent::VoiceLeave);
                            disconnect(&store, &mut live).await;
                            break;
                        }
                        VoiceMsg::SetMuted { muted } => {
                            // Opening the mic while deafened undeafens too (like the web and
                            // Discord): "deafened with the mic open" would send my voice while
                            // the panel shows me silenced.
                            if let Some(state) = live.as_mut() {
                                if unmute_undeafens(store.voice_session().as_ref(), muted) {
                                    set_deafened(&store, state, false);
                                }
                            }
                            if store.voice_session().is_some_and(|s| s.muted != muted) {
                                store.cue(if muted { crate::cues::SoundEvent::Mute } else { crate::cues::SoundEvent::Unmute });
                            }
                            store.update_voice_session(|s| s.muted = muted);
                            crate::replay::set_mic_open(!store.voice_session().is_some_and(|s| s.muted || s.deafened));
                            if let Some(state) = live.as_ref() {
                                state.apply_mute(muted);
                            }
                        }
                        VoiceMsg::SetDeafened { deafened } => {
                            if let Some(state) = live.as_mut() {
                                set_deafened(&store, state, deafened);
                            }
                            crate::replay::set_mic_open(!store.voice_session().is_some_and(|s| s.muted || s.deafened));
                        }
                        VoiceMsg::SendChat { text } => {
                            if let Some(room) = live.as_ref().and_then(|s| s.room.as_ref()) {
                                crate::room_data::send_chat(store.clone(), room.local_participant(), text);
                            }
                        }
                        VoiceMsg::SendFile { path } => {
                            if let Some(room) = live.as_ref().and_then(|s| s.room.as_ref()) {
                                crate::room_data::send_file(store.clone(), room.local_participant(), path);
                            }
                        }
                        VoiceMsg::SendData { payload } => {
                            if let Some(state) = live.as_mut() {
                                if let Some(room) = state.room.as_ref() {
                                    let out = state.data_out.get_or_insert_with(|| {
                                        let local = room.local_participant();
                                        let (tx, mut rx) = unbounded_channel::<Vec<u8>>();
                                        tokio::spawn(async move {
                                            while let Some(payload) = rx.recv().await {
                                                let packet = livekit::DataPacket { payload, reliable: true, ..Default::default() };
                                                if let Err(e) = local.publish_data(packet).await {
                                                    tracing::debug!("draw packet: {e}");
                                                }
                                            }
                                        });
                                        tx
                                    });
                                    let _ = out.send(payload);
                                }
                            }
                        }
                        VoiceMsg::LiveWatch { user_id, watching } => {
                            if let Some(room) = live.as_ref().and_then(|s| s.room.as_ref()) {
                                let identity = livekit::prelude::ParticipantIdentity(user_id);
                                // Their live already ended or they left: nobody to tell.
                                if room.remote_participants().contains_key(&identity) {
                                    let local = room.local_participant();
                                    tokio::spawn(async move {
                                        let packet = livekit::DataPacket {
                                            payload: serde_json::json!({ "watching": watching }).to_string().into_bytes(),
                                            topic: Some(LIVE_WATCH_TOPIC.into()),
                                            reliable: true,
                                            destination_identities: vec![identity],
                                            ..Default::default()
                                        };
                                        if let Err(e) = local.publish_data(packet).await {
                                            tracing::debug!("live watch: couldn't tell the streamer: {e}");
                                        }
                                    });
                                }
                            }
                        }
                        VoiceMsg::Control { to, msg } => {
                            if let Some(room) = live.as_ref().and_then(|s| s.room.as_ref()) {
                                publish_control(room, to, msg);
                            }
                        }
                        VoiceMsg::AnnounceControl => {
                            if let Some(room) = live.as_ref().and_then(|s| s.room.as_ref()) {
                                announce_control(&store, room);
                            }
                        }
                        VoiceMsg::CryptoCheck { user_id } => {
                            let crypto = store
                                .voice_members()
                                .into_iter()
                                .find(|s| s.user_id == user_id)
                                .map(|s| s.crypto);
                            // Unknown after the grace period: they encrypt (or we'd
                            // have seen Unencrypted) but nothing decrypted.
                            if crypto == Some(SeatCrypto::Unknown) {
                                tracing::warn!("e2ee: {user_id}'s media doesn't decrypt — different passphrase?");
                                store.set_voice_crypto(&user_id, SeatCrypto::KeyMismatch);
                            }
                        }
                        VoiceMsg::ApplyAudio => {
                            if let Some(engine) = live.as_mut().and_then(|s| s.audio.as_mut()) {
                                engine.apply(&store.audio_config());
                            }
                        }
                        VoiceMsg::RefreshMic => {
                            if let Some(state) = live.as_mut() {
                                republish_mic(&store, state).await;
                            }
                        }
                        // In a call the meter is already live; nothing to test.
                        VoiceMsg::MicTest { .. } => {}
                        VoiceMsg::BroadcastSound { event, me } => {
                            if let Some(state) = live.as_ref() {
                                if let (Some(room), Ok(payload)) = (state.room.as_ref(), serde_json::to_vec(&event)) {
                                    let local = room.local_participant();
                                    tokio::spawn(async move {
                                        let packet = livekit::DataPacket {
                                            payload,
                                            topic: Some(crate::soundboard::TOPIC.into()),
                                            reliable: true,
                                            ..Default::default()
                                        };
                                        if let Err(e) = local.publish_data(packet).await {
                                            tracing::warn!("soundboard: couldn't send the play: {e}");
                                        }
                                    });
                                }
                                play_sound(&store, state, event, Some(me), false);
                            }
                        }
                        VoiceMsg::PreviewSamples { samples, volume } => {
                            if let Some(engine) = live.as_ref().and_then(|s| s.audio.as_ref()) {
                                engine.shared.mixer.play_clip(samples, volume);
                            }
                        }
                        VoiceMsg::StartVideo(req) => {
                            if let Some(state) = live.as_mut() {
                                begin_video(&store, &tx, state, req).await;
                            }
                        }
                        VoiceMsg::VideoShown { sid, height } => {
                            if let Some(state) = live.as_mut() {
                                video_shown(state, &sid, height);
                            }
                        }
                        VoiceMsg::ApplySubscriptions => {
                            if let Some(room) = live.as_ref().and_then(|s| s.room.as_ref()) {
                                apply_subscriptions(&store, room);
                            }
                        }
                        VoiceMsg::StopVideo(kind) => {
                            if let Some(state) = live.as_mut() {
                                stop_video(&store, state, kind, false).await;
                            }
                        }
                        VoiceMsg::LiveSettings(settings) => {
                            if let Some(state) = live.as_mut() {
                                apply_live_settings(&store, &tx, state, settings).await;
                            }
                        }
                        VoiceMsg::VideoReady { kind, gen, result } => {
                            match live.as_mut() {
                                Some(state) if state.gen(kind) == gen => {
                                    finish_video(&store, state, kind, result).await;
                                }
                                // Superseded (stopped/restarted meanwhile).
                                _ => {
                                    if let Ok(mut cap) = result {
                                        cap.stop();
                                    }
                                }
                            }
                        }
                    }
                }

                _ = ping.tick() => {
                    if let Some(state) = live.as_mut() {
                        follow_call_key(&store, state).await;
                    }
                    let room = live.as_ref().and_then(|s| s.room.as_ref());
                    let stats = match room {
                        Some(room) => room.get_stats().await.ok(),
                        None => None,
                    };
                    if let Some(stats) = &stats {
                        let rtt = rtt_ms(stats.publisher_stats.iter().chain(&stats.subscriber_stats));
                        if store.voice_session().is_some_and(|s| s.rtt_ms != rtt) {
                            store.update_voice_session(|s| s.rtt_ms = rtt);
                        }
                    }
                    if let (Some(state), Some(session)) = (live.as_mut(), store.voice_session()) {
                        check_mic(state, &session, stats.as_ref().map(|s| s.publisher_stats.as_slice()));
                    }
                }
                event = async {
                    // This arm's future only exists while `live` holds a room.
                    let Some(events) = live.as_mut().and_then(|s| s.events.as_mut()) else {
                        unreachable!("room and events are always in lockstep here");
                    };
                    events.recv().await
                } => {
                    let Some(event) = event else {
                        // Room dropped without a Disconnected event.
                        disconnect(&store, &mut live).await;
                        break;
                    };
                    let Some(state) = live.as_mut() else { break };
                    match handle_room_event(&store, &tx, state, event) {
                        EventOutcome::Continue => {}
                        EventOutcome::Ended { reason, retry } => {
                            tracing::info!("voice dropped: {reason} (retry: {retry})");
                            let prev = store.voice_session();
                            // Coming back on its own: one "disconnected" per drop.
                            if retry && prev.as_ref().is_some_and(|s| s.link != VoiceLink::Reconnecting) {
                                store.cue(crate::cues::SoundEvent::Disconnected);
                            }
                            disconnect(&store, &mut live).await;
                            match prev.filter(|_| retry) {
                                Some(s) => {
                                    let r = Rejoin {
                                        channel_id: s.channel_id,
                                        attempt: 1,
                                        at: tokio::time::Instant::now() + rejoin_delay(1),
                                        muted: s.muted,
                                        deafened: s.deafened,
                                        joined_at: s.joined_at,
                                    };
                                    store.set_voice_session(Some(rejoining_session(&r)));
                                    rejoin = Some(r);
                                }
                                None => store.emit(CoreEvent::Toast {
                                    message: crate::text::tr("core.voiceDisconnected", "voice disconnected: {reason}", &[("reason", &reason.to_string())]),
                                }),
                            }
                            break;
                        }
                    }
                }
            }
        }
    }
}

/// Leave (if any), claim the seat in the store, connect, publish the mic.
async fn join_room(
    store: &Arc<Store>,
    live: &mut Option<Live>,
    channel_id: String,
    token: VoiceToken,
    e2ee_key: Option<RoomKey>,
    // Rejoin attempts fail quietly; the schedule reports progress instead.
    quiet: bool,
) {
    // A rejoin attempt keeps showing "rejoining" until it actually connects.
    let link = if quiet {
        store.voice_session().map(|s| s.link).unwrap_or_default()
    } else {
        VoiceLink::Connected
    };
    // Back in the same room (a rejoin): still the time we first came in.
    let joined_at = store
        .voice_session()
        .filter(|s| s.channel_id == channel_id)
        .map_or_else(|| (crate::store::unix_ms() / 1000) as i64, |s| s.joined_at);
    // Going to another room (or moved there) keeps my mute and deafen, like the web: someone
    // who silenced everything must not start talking because the room changed.
    let (muted, deafened) = kept_on_join(store.voice_session().as_ref());
    let muted_before_deafen = live.as_ref().map_or(false, |l| l.muted_before_deafen);
    disconnect(store, live).await;
    crate::replay::set_mic_open(!muted);
    store.set_voice_session(Some(VoiceSession {
        channel_id: channel_id.clone(),
        connecting: true,
        muted,
        can_speak: token.can_speak,
        can_video: token.can_video,
        deafened,
        link,
        encrypted: e2ee_key.is_some(),
        screen_share: ShareState::Off,
        camera: ShareState::Off,
        share: None,
        rtt_ms: None,
        joined_at,
    }));
    match connect(store, &channel_id, token, e2ee_key).await {
        Ok(mut state) => {
            // The mic was published already closed (`connect`); its publication too.
            if muted {
                state.apply_mute(true);
            }
            if deafened {
                state.muted_before_deafen = muted_before_deafen;
            }
            *live = Some(state);
        }
        Err(e) => {
            store.set_voice_session(None);
            if quiet {
                tracing::info!("voice rejoin attempt failed: {e}");
            } else {
                store.emit(CoreEvent::Error { message: crate::text::tr("core.voiceJoinFailed", "voice join failed: {error}", &[("error", &e.to_string())]) });
            }
        }
    }
}

/// Placeholder session shown while rejoining (keeps the panel up).
/// The round-trip time of the nominated ICE candidate pair (the media
/// path), in ms; `None` until WebRTC has measured one. WebRTC reports whole
/// milliseconds, so a sub-millisecond link (a local server) reads `0`: then
/// the average over all replies is used, and `Some(0)` means "under 1 ms".
fn rtt_ms<'a>(stats: impl Iterator<Item = &'a livekit::webrtc::stats::RtcStats>) -> Option<u32> {
    stats
        .filter_map(|s| match s {
            livekit::webrtc::stats::RtcStats::CandidatePair(c) => Some(&c.candidate_pair),
            _ => None,
        })
        .filter(|c| c.nominated && c.responses_received > 0)
        .map(|c| {
            let secs = if c.current_round_trip_time > 0.0 {
                c.current_round_trip_time
            } else {
                c.total_round_trip_time / c.responses_received as f64
            };
            (secs * 1000.0).round() as u32
        })
        .min()
}

/// The mic as the last check in a call saw it, for the problem report.
static MIC_STATE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// The mic line of the problem report: what `check_mic` saw last (every 2 s in a call).
pub fn mic_report() -> String {
    MIC_STATE.lock().map(|s| s.clone()).unwrap_or_default()
}

/// Below this level (linear, about -60 dBFS) what WebRTC sends counts as silence.
const SENT_SILENCE: f64 = 0.001;

/// The loudest audio WebRTC measured on what it sends (0..1, linear), from the
/// publisher's media-source stats: a measure outside our own pipeline.
fn sent_level<'a>(stats: impl Iterator<Item = &'a livekit::webrtc::stats::RtcStats>) -> Option<f64> {
    stats
        .filter_map(|s| match s {
            livekit::webrtc::stats::RtcStats::MediaSource(m) if m.source.kind == "audio" => Some(m.audio.audio_level),
            _ => None,
        })
        .reduce(f64::max)
}

/// What disagrees with a mic the UI shows closed (muted or deafened); empty when all agree,
/// or when the mic is open. `None` is "not known" (no engine, no publication, no stats).
fn mic_disagreements(ui_closed: bool, engine_closed: Option<bool>, published_muted: Option<bool>, sent: Option<f64>) -> Vec<&'static str> {
    if !ui_closed {
        return Vec::new();
    }
    let mut wrong = Vec::new();
    if engine_closed == Some(false) {
        wrong.push("the audio engine has it open");
    }
    if published_muted == Some(false) {
        wrong.push("its LiveKit publication is not muted");
    }
    if sent.is_some_and(|l| l > SENT_SILENCE) {
        wrong.push("WebRTC is sending sound");
    }
    wrong
}

/// Compares, every 2 s, the mic the UI shows with the engine's switch, LiveKit's mute of the
/// publication and the level WebRTC sends; keeps it for the report and logs a disagreement once.
fn check_mic(state: &mut Live, session: &VoiceSession, publisher_stats: Option<&[livekit::webrtc::stats::RtcStats]>) {
    let ui_closed = session.muted || session.deafened;
    let engine_closed = state.audio.as_ref().map(|a| a.mic_closed());
    let published_muted = state
        .room
        .as_ref()
        .zip(state.mic_sid.as_ref())
        .and_then(|(room, sid)| room.local_participant().track_publications().get(sid).map(|p| p.is_muted()));
    // A shared screen's sound is an audio source too: without one, the level is the mic's.
    let sent = publisher_stats.filter(|_| state.screen_audio.is_none()).and_then(|s| sent_level(s.iter()));
    let line = format!(
        "muted {}, deafened {}, engine closed {:?}, publication muted {:?}, sent level {}",
        session.muted,
        session.deafened,
        engine_closed,
        published_muted,
        sent.map_or_else(|| "unknown".into(), |l| format!("{l:.4}"))
    );
    let wrong = mic_disagreements(ui_closed, engine_closed, published_muted, sent);
    if wrong.is_empty() {
        state.mic_warned = false;
    } else if !state.mic_warned {
        state.mic_warned = true;
        tracing::warn!("mic shown closed, but {}: {line}", wrong.join(", "));
    }
    if let Ok(mut s) = MIC_STATE.lock() {
        *s = line;
    }
}

fn rejoining_session(r: &Rejoin) -> VoiceSession {
    VoiceSession {
        channel_id: r.channel_id.clone(),
        connecting: true,
        muted: r.muted,
        can_speak: true,
        can_video: false,
        deafened: r.deafened,
        link: VoiceLink::Rejoining { attempt: r.attempt },
        encrypted: false,
        screen_share: ShareState::Off,
        camera: ShareState::Off,
        share: None,
        rtt_ms: None,
        joined_at: r.joined_at,
    }
}

/// Post-join: audio pipeline, mic publish (when allowed), roster snapshot.
async fn connect(
    store: &Arc<Store>,
    channel_id: &str,
    token: VoiceToken,
    e2ee_key: Option<RoomKey>,
) -> anyhow::Result<Live> {
    let audio = AudioEngine::start(&store.audio_config(), token.can_speak, store.audio_level.clone())
        .map_err(|e| anyhow::anyhow!("audio devices unavailable: {e}"))?;
    // Muted or deafened coming in (another room, a rejoin): silent from the first frame, before
    // the mic is published.
    let (muted, deafened) = store.voice_session().map_or((false, false), |s| (s.muted || s.deafened, s.deafened));
    audio.set_mic_closed(muted);
    audio.set_deafened(deafened);

    let mut options = RoomOptions::default();
    // Only pull the simulcast layer the UI actually shows, and let
    // publishers pause layers nobody watches: big savings on a home uplink.
    options.adaptive_stream = true;
    options.dynacast = true;
    // Each track is asked for by `apply_subscriptions` (web: autoSubscribe
    // off): voices and cameras always, a live only while it's watched.
    options.auto_subscribe = false;
    if let Some(key) = &e2ee_key {
        // AES-GCM frame encryption (audio, video) plus data-channel
        // encryption (call chat, files). The passphrase is stretched with
        // PBKDF2 / salt "LKFrameEncryptionKey" — the same derivation as
        // livekit-client's ExternalE2EEKeyProvider.setKey(passphrase), so
        // the web client can join encrypted calls with the same passphrase.
        options.encryption = Some(e2ee_options(key));
        tracing::info!("voice: end-to-end encryption on");
    }

    let (room, events) = Room::connect(&token.url, &token.token, options)
        .await
        .map_err(|e| anyhow::anyhow!("livekit connect failed: {e}"))?;
    tracing::info!("voice room connected (channel {channel_id})");
    // Who was already there: their voices and cameras (lives on request).
    apply_subscriptions(store, &room);
    // A rejoin after a drop is not a new arrival: no chime.
    let rejoining = store.voice_session().is_some_and(|s| matches!(s.link, VoiceLink::Rejoining { .. }));
    if !rejoining {
        store.cue(crate::cues::SoundEvent::VoiceJoin);
    }

    store.update_voice_session(|s| {
        s.connecting = false;
        s.link = VoiceLink::Connected;
    });

    let mic_sid = if token.can_speak {
        publish_mic(store, &room, &audio).await
    } else {
        tracing::info!("no speak permission; join is listen-only");
        None
    };

    // Initial roster; roster-delta events refresh it.
    push_members(store, &room);

    Ok(Live {
        channel_id: channel_id.to_string(),
        data_out: None,
        room: Some(room),
        events: Some(events),
        audio: Some(audio),
        remote_audio: HashMap::new(),
        muted_before_deafen: false,
        quality: HashMap::new(),
        mic_sid,
        mic_warned: false,
        can_video: token.can_video,
        screen: FeedSlot::default(),
        camera: FeedSlot::default(),
        remote_video: HashMap::new(),
        wanted_quality: HashMap::new(),
        screen_audio: None,
        live_settings: store.live_settings(),
        call_key: e2ee_key.filter(|_| crate::dm_call::conversation_of(channel_id).is_some()),
    })
}

/// Room encryption with a key (see `connect`): a channel passphrase, or an encrypted
/// conversation's call key, at its slot.
pub fn e2ee_options(key: &RoomKey) -> E2eeOptions {
    let key_provider = KeyProvider::with_shared_key(KeyProviderOptions::default(), key.text.as_bytes().to_vec());
    if key.index != 0 {
        key_provider.set_shared_key(key.text.as_bytes().to_vec(), key.index);
    }
    E2eeOptions { encryption_type: EncryptionType::Gcm, key_provider }
}

/// An encrypted conversation's call follows its group (docs/e2ee.md §16): when the group
/// moved to another epoch (a device joined or left), the call takes that epoch's key, at its
/// slot, and this app sends with it. Others still on the old key stay readable meanwhile:
/// both keys are in the ring. Skipped while the engine is busy (the next tick tries again).
async fn follow_call_key(store: &Arc<Store>, state: &mut Live) {
    let Some(current) = state.call_key.as_ref() else { return };
    let Some(conversation_id) = crate::dm_call::conversation_of(&state.channel_id).map(str::to_string) else { return };
    let Ok(mut guard) = store.e2ee().try_lock() else { return };
    let Some(engine) = guard.as_mut() else { return };
    let Ok(key) = engine.call_key(&conversation_id).await else { return };
    drop(guard);
    let next = RoomKey { text: key.as_text(), index: key.index() as i32 };
    if next.text == current.text {
        return;
    }
    if let Some(room) = state.room.as_ref() {
        if let Some(provider) = room.e2ee_manager().key_provider() {
            provider.set_shared_key(next.text.as_bytes().to_vec(), next.index);
            send_with_latest_key(room);
            tracing::info!("voice: the conversation's group changed: the call's key too (slot {})", next.index);
        }
    }
    state.call_key = Some(next);
}

/// This app's tracks send with the latest key's slot. LiveKit makes each sending track's
/// cryptor at slot 0: an encrypted conversation's call key is somewhere else (§16).
fn send_with_latest_key(room: &Room) {
    let manager = room.e2ee_manager();
    let Some(provider) = manager.key_provider() else { return };
    let index = provider.get_latest_key_index();
    let me = room.local_participant().identity();
    for ((identity, _), cryptor) in manager.frame_cryptors() {
        if identity == me && cryptor.key_index() != index {
            cryptor.set_key_index(index);
        }
    }
}

/// Mic publish options for the user's quality profile.
pub fn mic_options(q: VoiceQuality) -> TrackPublishOptions {
    TrackPublishOptions {
        source: TrackSource::Microphone,
        audio_encoding: Some(AudioEncoding { max_bitrate: q.bitrate() }),
        dtx: q.dtx(),
        red: q.red(),
        ..TrackPublishOptions::default()
    }
}

/// Publishes the ADM mic; `None` (with a toast) when that fails.
async fn publish_mic(store: &Arc<Store>, room: &Room, audio: &AudioEngine) -> Option<TrackSid> {
    let q = store.voice_quality();
    let track = LocalAudioTrack::create_audio_track(
        "microphone",
        RtcAudioSource::Native(audio.source.clone()),
    );
    match room.local_participant().publish_track(LocalTrack::Audio(track), mic_options(q)).await {
        Ok(pub_) => {
            tracing::info!(
                "microphone published ({}, {:?}: {} bps, dtx={}, red={})",
                pub_.sid(),
                q,
                q.bitrate(),
                q.dtx(),
                q.red()
            );
            send_with_latest_key(room);
            Some(pub_.sid())
        }
        Err(e) => {
            tracing::warn!("mic publish failed (listen only): {e}");
            store.emit(CoreEvent::Toast {
                message: crate::text::tr("core.micNotPublished", "microphone could not be published (listen only)", &[]),
            });
            None
        }
    }
}

/// Encoding params are fixed per publication, so a profile change swaps
/// the mic track (a ~100 ms gap) and restores the mute state.
async fn republish_mic(store: &Arc<Store>, state: &mut Live) {
    let (Some(room), Some(audio)) = (&state.room, &state.audio) else { return };
    let Some(old) = state.mic_sid.take() else { return };
    if let Err(e) = room.local_participant().unpublish_track(&old).await {
        tracing::warn!("mic unpublish failed: {e}");
    }
    state.mic_sid = publish_mic(store, room, audio).await;
    if store.voice_session().is_some_and(|s| s.muted) {
        state.apply_mute(true);
    }
    push_members(store, room);
}

/// The mute and deafen a call starts with: the ones of the call I'm in (switching rooms, being
/// moved, a rejoin), none for a first join.
fn kept_on_join(now: Option<&VoiceSession>) -> (bool, bool) {
    now.map_or((false, false), |s| (s.muted || s.deafened, s.deafened))
}

/// Opening the mic (`muted == false`) while deafened has to undeafen too.
fn unmute_undeafens(now: Option<&VoiceSession>, muted: bool) -> bool {
    !muted && now.is_some_and(|s| s.deafened)
}

/// Deafen silences playback and mutes the mic; undeafen restores the mic
/// to whatever it was before.
fn set_deafened(store: &Arc<Store>, state: &mut Live, deafened: bool) {
    let was = store.voice_session().map(|s| (s.deafened, s.muted)).unwrap_or((false, false));
    if was.0 == deafened {
        return;
    }
    store.cue(if deafened { crate::cues::SoundEvent::Deafen } else { crate::cues::SoundEvent::Undeafen });
    if let Some(engine) = &state.audio {
        engine.set_deafened(deafened);
        if deafened {
            // Like the web: deafening also silences sounds already playing.
            engine.shared.mixer.stop_clips();
            store.clear_sound_plays();
        }
    }
    let muted = if deafened {
        state.muted_before_deafen = was.1;
        true
    } else {
        state.muted_before_deafen
    };
    state.apply_mute(muted);
    store.update_voice_session(|s| {
        s.deafened = deafened;
        s.muted = muted;
    });
    if let Some(room) = &state.room {
        push_members(store, room);
    }
}

/// Someone in the call played a soundboard sound: fetch it (cached) and play
/// it here, at its own volume times ours. Nothing while deafened.
fn play_sound(store: &Arc<Store>, state: &Live, ev: crate::soundboard::SoundEvent, from: Option<String>, preview: bool) {
    let deafened = || store.voice_session().is_some_and(|s| s.deafened);
    if !preview && deafened() {
        return;
    }
    let (Some(engine), Some(base)) = (state.audio.as_ref(), store.base_url()) else { return };
    let shared = engine.shared.clone();
    let gain = ev.volume * store.audio_config().soundboard_volume.clamp(0.0, 1.0);
    let store = store.clone();
    tokio::spawn(async move {
        match crate::soundboard::load(&base, &ev.url).await {
            Ok(samples) => {
                // Deafened while it downloaded: stay silent.
                if !preview && store.voice_session().is_some_and(|s| s.deafened) {
                    return;
                }
                let len = std::time::Duration::from_secs_f64(samples.len() as f64 / crate::audio::RATE as f64);
                if !shared.mixer.play_clip(samples, gain) {
                    tracing::debug!("soundboard: too many sounds at once, dropped {:?}", ev.name);
                    return;
                }
                tracing::debug!("soundboard: playing {:?} ({len:?}) from {from:?}", ev.name);
                if let Some(user) = from {
                    store.start_sound_play(&user, ev.sound_id.clone(), len);
                }
            }
            Err(e) => tracing::warn!("soundboard: couldn't play {}: {e}", ev.url),
        }
    });
}

/// Closes the room, stops captures/decoders, clears the session state,
/// stops the audio pipeline.
async fn disconnect(store: &Arc<Store>, live: &mut Option<Live>) {
    let Some(mut state) = live.take() else { return };
    for slot in [&mut state.screen, &mut state.camera] {
        if let Some(mut p) = slot.live.take() {
            p.capture.stop();
        }
    }
    for (_, task) in state.remote_video.drain().chain(state.remote_audio.drain()) {
        task.abort();
    }
    if let Some(mut engine) = state.audio.take() {
        engine.stop();
    }
    if let Some(room) = &state.room {
        if let Err(e) = room.close().await {
            tracing::warn!("voice close failed: {e}");
        }
    }
    store.video.clear();
    store.clear_call_chat();
    // Annotations over screen shares belong to this call only.
    store.clear_all_drawings();
    // Controle remoto belongs to this call only.
    crate::remote_input::release_all();
    store.control(|c| *c = Default::default());
    crate::replay::stop_all();
    store.clear_sound_plays();
    store.set_voice_speaking(Vec::new());
    store.set_voice_members(Vec::new());
    store.set_voice_session(None);
    tracing::info!("voice disconnected (channel {})", state.channel_id);
}

// ---------------------------------------------------------------------------
// Outgoing video (screen share + camera)
// ---------------------------------------------------------------------------

fn preview_id(kind: Outgoing) -> &'static str {
    match kind {
        Outgoing::Screen => "local:screen",
        Outgoing::Camera => "local:camera",
    }
}

fn set_feed_state(store: &Store, kind: Outgoing, st: ShareState) {
    store.update_voice_session(|s| match kind {
        Outgoing::Screen => s.screen_share = st,
        Outgoing::Camera => s.camera = st,
    });
}

/// Kicks off capture in a side task (the OS picker / camera open may take
/// a while); `finish_video` publishes once the first frame arrived.
async fn begin_video(
    store: &Arc<Store>,
    tx: &UnboundedSender<VoiceMsg>,
    state: &mut Live,
    req: StartReq,
) {
    let kind = req.kind();
    if !state.can_video {
        store.emit(CoreEvent::Toast {
            message: crate::text::tr("core.noVideoPermission", "you don't have video permission in this channel", &[]),
        });
        return;
    }
    // Switching sources: tear the old feed down first (the live's clock and
    // what it shows survive the restart).
    stop_video(store, state, kind, true).await;

    let live = store.live_settings();
    let slot = state.slot(kind);
    slot.gen += 1;
    let gen = slot.gen;
    if let StartReq::Screen(source) = &req {
        slot.source = Some(source.clone());
    }
    set_feed_state(store, kind, ShareState::Starting);

    let Some(room) = &state.room else { return };
    let local = room.local_participant();
    let preview = TileMeta {
        id: preview_id(kind).into(),
        user_id: local.identity().0.clone(),
        display_name: local.name(),
        kind: match kind {
            Outgoing::Screen => TileKind::Screen,
            Outgoing::Camera => TileKind::Camera,
        },
        local: true,
    };
    let board = store.video.clone();
    // The capture thread watches this flag; seed it with the saved choice.
    store.camera_blur.store(store.audio_config().camera_blur, std::sync::atomic::Ordering::Relaxed);
    let blur = store.camera_blur.clone();
    let tx = tx.clone();
    tokio::spawn(async move {
        let result = match req {
            StartReq::Screen(source) => media::start_screen_capture(source, board, preview, live.fps(), live.quality.limit()).await,
            StartReq::Camera(device) => media::start_camera_capture(device, board, preview, blur).await,
        };
        let _ = tx.send(VoiceMsg::VideoReady { kind, gen, result });
    });
}

async fn finish_video(
    store: &Arc<Store>,
    state: &mut Live,
    kind: Outgoing,
    result: anyhow::Result<Capture>,
) {
    let label = match kind {
        Outgoing::Screen => "screen share",
        Outgoing::Camera => "camera",
    };
    let mut capture = match result {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("{label} failed to start: {e}");
            set_feed_state(store, kind, ShareState::Off);
            if kind == Outgoing::Screen {
                clear_share(store, state);
            }
            store.emit(CoreEvent::Toast {
                message: match kind {
                    Outgoing::Screen => crate::text::tr("core.screenStartFailed", "screen share: {error}", &[("error", &e.to_string())]),
                    Outgoing::Camera => crate::text::tr("core.cameraStartFailed", "camera: {error}", &[("error", &e.to_string())]),
                },
            });
            return;
        }
    };
    let Some(room) = &state.room else {
        capture.stop();
        return;
    };

    let live = store.live_settings();
    let (name, source, encoding) = match kind {
        Outgoing::Screen => ("screen", TrackSource::Screenshare, screen_encoding(&live)),
        Outgoing::Camera => ("camera", TrackSource::Camera, camera_preset(capture.width, capture.height).encoding.clone()),
    };
    let track =
        LocalVideoTrack::create_video_track(name, RtcVideoSource::Native(capture.source.clone()));
    let screen = kind == Outgoing::Screen;
    let options = TrackPublishOptions {
        source,
        // VP8 interops with every browser the web client runs in.
        video_codec: VideoCodec::VP8,
        video_encoding: Some(encoding),
        // Simulcast: viewers on weak links (or a small tile) get a lower
        // layer; adaptive_stream on their side picks it automatically.
        simulcast: true,
        // A live's lower layer: the SDK's default is 540p at 150 kbps, which
        // turns a game into mush the moment a viewer's link wobbles.
        simulcast_layers: screen.then(|| vec![screen_low_layer(&live)]),
        // What the encoder gives up when it can't keep up (web
        // `liveDegradationPreference`). The SDK's default for a screen keeps
        // the resolution and drops frames: a game in motion stutters.
        degradation_preference: screen.then(|| screen_degradation(&live)),
        ..TrackPublishOptions::default()
    };
    match room.local_participant().publish_track(LocalTrack::Video(track), options).await {
        Ok(publication) => {
            tracing::info!(
                "{label} published ({}, {}x{})",
                publication.sid(),
                capture.width,
                capture.height
            );
            send_with_latest_key(room);
            state.slot(kind).live = Some(Published { capture, sid: publication.sid() });
            set_feed_state(store, kind, ShareState::On);
            if kind == Outgoing::Screen {
                state.live_settings = live;
                // The live starts with the saved choices of who may draw on it
                // and how long pen strokes stay.
                store.set_my_live_policy(live.draw_policy);
                store.set_my_live_fade(crate::models::draw_fade(Some(live.draw_fade)));
                if let Some(room) = state.room.as_ref() {
                    announce_draw_policy(store, room);
                }
                let since = *state.screen.since_ms.get_or_insert_with(|| crate::store::unix_ms() as i64);
                let source = state.screen.source.clone();
                store.update_voice_session(|s| {
                    s.share = source.map(|source| LiveShare { source, since_ms: since, audio: ShareAudio::Off });
                });
                // With the option on, the live says it can be controlled.
                if let Some(room) = state.room.as_ref() {
                    announce_control(store, room);
                }
                if live.audio {
                    start_screen_audio(store, state).await;
                }
            }
            if let Some(room) = &state.room {
                push_members(store, room);
            }
        }
        Err(e) => {
            tracing::warn!("{label} publish failed: {e}");
            capture.stop();
            set_feed_state(store, kind, ShareState::Off);
            if kind == Outgoing::Screen {
                clear_share(store, state);
            }
            store.emit(CoreEvent::Toast {
                message: match kind {
                    Outgoing::Screen => crate::text::tr("core.screenNotPublished", "screen share could not be published", &[]),
                    Outgoing::Camera => crate::text::tr("core.cameraNotPublished", "camera could not be published", &[]),
                },
            });
        }
    }
}

/// `restarting`: the share comes right back (new source or quality), so
/// what it shows and its clock stay.
async fn stop_video(store: &Arc<Store>, state: &mut Live, kind: Outgoing, restarting: bool) {
    // Invalidate any start still in flight.
    let slot = state.slot(kind);
    slot.gen += 1;
    if let Some(mut p) = slot.live.take() {
        if let Some(room) = &state.room {
            if let Err(e) = room.local_participant().unpublish_track(&p.sid).await {
                tracing::warn!("{kind:?} unpublish failed: {e}");
            }
        }
        p.capture.stop();
        tracing::info!("{kind:?} stopped");
    }
    if kind == Outgoing::Screen {
        stop_screen_audio(store, state).await;
        if !restarting {
            clear_share(store, state);
        }
    }
    store.video.remove(preview_id(kind));
    set_feed_state(store, kind, ShareState::Off);
    if let Some(room) = &state.room {
        push_members(store, room);
    }
}

fn clear_share(store: &Arc<Store>, state: &mut Live) {
    state.screen.source = None;
    state.screen.since_ms = None;
    store.update_voice_session(|s| s.share = None);
    // The live ended: nobody controls this computer any more, nobody waits.
    crate::remote_input::release_all();
    let (had, waiting) = store.control(|c| c.stop_sharing(crate::store::unix_ms()));
    if let Some(room) = state.room.as_ref() {
        if let Some(who) = had {
            publish_control(room, who, crate::remote_control::Msg::Revoke);
        }
        for who in waiting {
            publish_control(room, who, crate::remote_control::Msg::Deny);
        }
        announce_control(store, room);
    }
}

/// Publishes the screen's sound next to the share (`ScreenshareAudio`).
/// Failure marks it unavailable in the UI instead of failing the share.
async fn start_screen_audio(store: &Arc<Store>, state: &mut Live) {
    if state.screen_audio.is_some() {
        return;
    }
    let Some(room) = &state.room else { return };
    // Only what is being shared: a window's own process tree, or a screen minus ourselves.
    // No safe scope (e.g. our own window) means a silent share, never the call's voices.
    let scope = state.screen.source.as_ref().and_then(crate::screen_audio::Scope::for_share);
    let Some(scope) = scope else {
        tracing::warn!("screen audio unavailable: no safe audio scope for this source");
        store.update_voice_session(|s| {
            if let Some(share) = s.share.as_mut() {
                share.audio = ShareAudio::Unavailable;
            }
        });
        return;
    };
    let capture = match crate::screen_audio::ScreenAudio::start(scope) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("screen audio unavailable: {e}");
            store.update_voice_session(|s| {
                if let Some(share) = s.share.as_mut() {
                    share.audio = ShareAudio::Unavailable;
                }
            });
            store.emit(CoreEvent::Toast { message: crate::text::tr("core.screenSoundError", "screen sound: {error}", &[("error", &e.to_string())]) });
            return;
        }
    };
    let track = LocalAudioTrack::create_audio_track("screen-audio", RtcAudioSource::Native(capture.source.clone()));
    let options = TrackPublishOptions {
        source: TrackSource::ScreenshareAudio,
        audio_encoding: Some(AudioEncoding { max_bitrate: 128_000 }),
        dtx: false,
        red: false,
        ..TrackPublishOptions::default()
    };
    match room.local_participant().publish_track(LocalTrack::Audio(track), options).await {
        Ok(publication) => {
            tracing::info!("screen audio published ({})", publication.sid());
            send_with_latest_key(room);
            state.screen_audio = Some(ScreenAudioPub { capture, sid: publication.sid() });
            store.update_voice_session(|s| {
                if let Some(share) = s.share.as_mut() {
                    share.audio = ShareAudio::On;
                }
            });
        }
        Err(e) => {
            tracing::warn!("screen audio publish failed: {e}");
            store.update_voice_session(|s| {
                if let Some(share) = s.share.as_mut() {
                    share.audio = ShareAudio::Unavailable;
                }
            });
        }
    }
}

async fn stop_screen_audio(store: &Arc<Store>, state: &mut Live) {
    let Some(mut sa) = state.screen_audio.take() else { return };
    if let Some(room) = &state.room {
        if let Err(e) = room.local_participant().unpublish_track(&sa.sid).await {
            tracing::warn!("screen audio unpublish failed: {e}");
        }
    }
    sa.capture.stop();
    store.update_voice_session(|s| {
        if let Some(share) = s.share.as_mut() {
            share.audio = ShareAudio::Off;
        }
    });
}

/// Sound on/off applies in place; a new quality or frame rate restarts the
/// share with the same source (the clock keeps running).
async fn apply_live_settings(
    store: &Arc<Store>,
    tx: &UnboundedSender<VoiceMsg>,
    state: &mut Live,
    settings: crate::config::LiveSettings,
) {
    if state.screen.live.is_none() {
        return;
    }
    let running = state.live_settings;
    // The encoder's settings are fixed when the track is published.
    let restart = settings.quality != running.quality
        || settings.fps() != running.fps()
        || settings.max_bitrate() != running.max_bitrate()
        || settings.hint != running.hint;
    if restart {
        if let Some(source) = state.screen.source.clone() {
            begin_video(store, tx, state, StartReq::Screen(source)).await;
        }
        return;
    }
    state.live_settings = settings;
    match (settings.audio, state.screen_audio.is_some()) {
        (true, false) => start_screen_audio(store, state).await,
        (false, true) => stop_screen_audio(store, state).await,
        _ => {}
    }
}

/// Top encoding layer for the live's settings.
fn screen_encoding(live: &crate::config::LiveSettings) -> VideoEncoding {
    VideoEncoding { max_bitrate: live.max_bitrate(), max_framerate: live.fps() as f64 }
}

/// The live's lower simulcast layer: 360p at the same frame rate, with
/// enough bits to stay readable.
fn screen_low_layer(live: &crate::config::LiveSettings) -> VideoPreset {
    let bitrate = match live.fps() {
        15 => 500_000,
        60 => 1_200_000,
        _ => 800_000,
    };
    VideoPreset::new(640, 360, bitrate, live.fps() as f64)
}

/// "Movimento" keeps the frames (lowering the sharpness when it must);
/// "Detalhe" keeps it sharp (dropping frames when it must). Note: the SDK's
/// doc comments have these two backwards; the names follow WebRTC's.
fn screen_degradation(live: &crate::config::LiveSettings) -> DegradationPreference {
    match live.hint {
        crate::config::LiveHint::Motion => DegradationPreference::MaintainFramerate,
        crate::config::LiveHint::Detail => DegradationPreference::MaintainResolution,
    }
}

/// Requests the simulcast layer that fits how big the video is on screen.
/// Without this the server never learns the tile's size (`adaptive_stream`
/// with no reported dimensions) and settles on the lowest layer — the
/// "camera looks blurry to everyone" bug.
fn video_shown(state: &mut Live, sid: &str, height: u32) {
    use livekit::track::VideoQuality;
    let Some(room) = &state.room else { return };
    let want = match height {
        h if h >= 340 => VideoQuality::High,
        h if h >= 170 => VideoQuality::Medium,
        _ => VideoQuality::Low,
    };
    if state.wanted_quality.get(sid) == Some(&want) {
        return;
    }
    for participant in room.remote_participants().values() {
        for (track_sid, publication) in participant.track_publications() {
            if track_sid.as_str() == sid && publication.simulcasted() {
                tracing::info!("video {sid}: {height}px on screen, asking for {want:?}");
                publication.set_video_quality(want);
                state.wanted_quality.insert(sid.to_string(), want);
                return;
            }
        }
    }
}

/// The cue a room event makes: people arriving and leaving, lives and
/// cameras starting and stopping (theirs and mine).
fn room_cue(store: &Arc<Store>, event: &RoomEvent) {
    use crate::cues::SoundEvent as Cue;
    let started = |source: TrackSource| match source {
        TrackSource::Screenshare => Some(Cue::LiveStart),
        TrackSource::Camera => Some(Cue::CameraOn),
        _ => None,
    };
    let stopped = |source: TrackSource| match source {
        TrackSource::Screenshare => Some(Cue::LiveStop),
        TrackSource::Camera => Some(Cue::CameraOff),
        _ => None,
    };
    // Deafened: nothing from the call is heard, these cues included (my
    // own live and camera still answer, like the web).
    let deafened = store.voice_session().is_some_and(|s| s.deafened);
    let theirs = |cue: Option<Cue>| if deafened { None } else { cue };
    match event {
        RoomEvent::ParticipantConnected(p) => store.note_arrival(p.identity().as_str(), &p.name()),
        RoomEvent::ParticipantDisconnected(p) => store.note_departure(p.identity().as_str()),
        _ => {}
    }
    let cue = match event {
        RoomEvent::ParticipantConnected(_) => theirs(Some(Cue::PersonJoin)),
        RoomEvent::ParticipantDisconnected(_) => theirs(Some(Cue::PersonLeave)),
        RoomEvent::TrackPublished { publication, .. } => theirs(started(publication.source())),
        RoomEvent::TrackUnpublished { publication, .. } => theirs(stopped(publication.source())),
        RoomEvent::LocalTrackPublished { publication, .. } => started(publication.source()),
        RoomEvent::LocalTrackUnpublished { publication, .. } => stopped(publication.source()),
        _ => None,
    };
    if let Some(cue) = cue {
        store.cue(cue);
    }
}

/// Camera top layer by the mode the device delivers (frames are already held to 720p).
fn camera_preset(w: u32, h: u32) -> VideoPreset {
    use livekit::options::video;
    match w.min(h) {
        x if x >= 720 => video::H720,
        x if x >= 540 => video::H540,
        _ => video::H360,
    }
}

// ---------------------------------------------------------------------------
// Room events
// ---------------------------------------------------------------------------

enum EventOutcome {
    Continue,
    /// `retry`: the drop wasn't deliberate (network / server), rejoin.
    Ended { reason: String, retry: bool },
}

/// How long a subscribed track may go without a successful decryption
/// before we call it a passphrase mismatch. The SDK only reports success
/// (`E2eeStateChanged::Ok`), never failure, so absence is the signal.
const CRYPTO_GRACE: std::time::Duration = std::time::Duration::from_secs(5);

fn handle_room_event(
    store: &Arc<Store>,
    tx: &UnboundedSender<VoiceMsg>,
    state: &mut Live,
    event: RoomEvent,
) -> EventOutcome {
    // Encrypted room + a new remote track → verify it decrypts in time.
    if let RoomEvent::TrackSubscribed { participant, .. } = &event {
        if store.voice_session().is_some_and(|s| s.encrypted) {
            let (tx, user_id) = (tx.clone(), participant.identity().0.clone());
            tokio::spawn(async move {
                tokio::time::sleep(CRYPTO_GRACE).await;
                let _ = tx.send(VoiceMsg::CryptoCheck { user_id });
            });
        }
    }
    room_cue(store, &event);
    match event {
        // Roster deltas → rebuild the seat snapshot from live state.
        RoomEvent::Connected { .. }
        | RoomEvent::ParticipantsUpdated { .. }
        | RoomEvent::ParticipantConnected(_)
        | RoomEvent::ParticipantDisconnected(_)
        | RoomEvent::ParticipantAttributesChanged { .. }
        | RoomEvent::TrackPublished { .. }
        | RoomEvent::TrackUnpublished { .. }
        | RoomEvent::TrackMuted { .. }
        | RoomEvent::TrackUnmuted { .. }
        | RoomEvent::LocalTrackPublished { .. }
        | RoomEvent::LocalTrackUnpublished { .. } => {
            if let Some(room) = &state.room {
                push_members(store, room);
                // A new track (or person): subscribe unless it's an unwatched live.
                apply_subscriptions(store, room);
                // Whoever arrives learns who may draw on my live.
                if matches!(event, RoomEvent::ParticipantConnected(_)) && store.voice_session().is_some_and(|s| s.share.is_some()) {
                    announce_draw_policy(store, room);
                }
                // Whoever leaves ends their control (or their request), and mine to them.
                if let RoomEvent::ParticipantDisconnected(p) = &event {
                    if store.control(|c| c.forget(&p.identity().0, crate::store::unix_ms())) {
                        crate::remote_input::release_all();
                        announce_control(store, room);
                    }
                }
            }
        }
        RoomEvent::TrackSubscribed { track: RemoteTrack::Video(track), publication, participant } => {
            let sid = publication.sid();
            let meta = TileMeta {
                id: sid.to_string(),
                user_id: participant.identity().0.clone(),
                display_name: participant.name(),
                kind: if publication.source() == TrackSource::Screenshare {
                    TileKind::Screen
                } else {
                    TileKind::Camera
                },
                local: false,
            };
            tracing::info!("subscribed to {:?} video from {}", meta.kind, meta.display_name);
            let task = media::spawn_remote_video(store.video.clone(), track.rtc_track(), meta);
            if let Some(old) = state.remote_video.insert(sid, task) {
                old.abort();
            }
        }
        RoomEvent::TrackSubscribed { track: RemoteTrack::Audio(track), publication, participant } => {
            tracing::info!("subscribed to {:?} audio from {}", publication.source(), participant.name());
            if let Some(engine) = &state.audio {
                let sid = publication.sid();
                // A live's sound has its own volume, apart from the voice.
                let identity = participant.identity().0.clone();
                let volume_key = if publication.source() == TrackSource::ScreenshareAudio {
                    crate::config::stream_key(&identity)
                } else {
                    identity
                };
                let task = audio::spawn_remote_audio(engine.shared.clone(), track.rtc_track(), sid.to_string(), volume_key);
                if let Some(old) = state.remote_audio.insert(sid, task) {
                    old.abort();
                }
            }
        }
        RoomEvent::TrackUnsubscribed { track: RemoteTrack::Audio(_), publication, .. } => {
            let sid = publication.sid();
            if let Some(task) = state.remote_audio.remove(&sid) {
                task.abort();
            }
            if let Some(engine) = &state.audio {
                engine.shared.mixer.remove(&sid.to_string());
            }
        }
        RoomEvent::TrackUnsubscribed { track: RemoteTrack::Video(_), publication, .. } => {
            let sid = publication.sid();
            if let Some(task) = state.remote_video.remove(&sid) {
                task.abort();
            }
            store.video.remove(&sid.to_string());
        }
        RoomEvent::TextStreamOpened { reader, topic, participant_identity }
            if topic == crate::room_data::CHAT_TOPIC =>
        {
            if let Some(reader) = reader.take() {
                let name = display_name_of(state, &participant_identity);
                crate::room_data::receive_chat(store.clone(), reader, participant_identity.0, name);
            }
        }
        RoomEvent::ByteStreamOpened { reader, topic, participant_identity }
            if topic == crate::room_data::FILE_TOPIC =>
        {
            if let Some(reader) = reader.take() {
                let name = display_name_of(state, &participant_identity);
                crate::room_data::receive_file(store.clone(), reader, participant_identity.0, name);
            }
        }
        RoomEvent::DataReceived { payload, topic, participant, .. } if topic.as_deref() == Some(crate::soundboard::TOPIC) => {
            let permission = participant.as_ref().and_then(|p| p.permission());
            let allowed = crate::soundboard::may_speak(permission.as_ref().map(|p| (p.can_publish, p.can_publish_sources.as_slice())));
            let from = participant.map(|p| p.identity().0);
            tracing::debug!("soundboard: packet from {from:?}");
            match crate::soundboard::parse(&payload) {
                _ if !allowed => tracing::debug!("soundboard: ignored a sound from {from:?}, who may not speak"),
                Some(event) => play_sound(store, state, event, from, false),
                None => tracing::debug!("soundboard: ignored a malformed packet from {from:?}"),
            }
        }
        RoomEvent::DataReceived { payload, topic, .. } if topic.as_deref() == Some(LIVE_WATCH_TOPIC) => {
            let watching = serde_json::from_slice::<serde_json::Value>(&payload).ok().and_then(|v| v.get("watching").and_then(|w| w.as_bool()));
            // Only while I'm live (a late message after it ended says nothing), and not deafened.
            let live = store.voice_session().is_some_and(|s| s.share.is_some() && !s.deafened);
            tracing::debug!(?watching, live, "live watch message");
            if let (Some(watching), true) = (watching, live) {
                store.cue(if watching { crate::cues::SoundEvent::WatchStart } else { crate::cues::SoundEvent::WatchStop });
            }
        }
        RoomEvent::DataReceived { payload, topic, participant, .. } if topic.as_deref() == Some(crate::remote_control::TOPIC) => {
            if let (Some(msg), Some(p)) = (crate::remote_control::parse(&payload), participant) {
                receive_control(store, state, msg, &p.identity().0, &p.name());
            }
        }
        RoomEvent::DataReceived { payload, participant, .. } => {
            // Drawing packets (no topic, JSON body). Who drew is whoever sent
            // it, as LiveKit says, never a field of the packet.
            let (Some(ev), Some(sender)) = (crate::models::DrawEvent::from_packet(&payload), participant.map(|p| p.identity().0.clone())) else {
                return EventOutcome::Continue;
            };
            let target = ev.target_sharer_id;
            match (ev.kind.as_str(), ev.stroke) {
                ("stroke", Some(mut stroke)) => {
                    stroke.author = sender;
                    // When it was drawn is when it arrived: clocks differ between computers.
                    stroke.created_at = crate::store::unix_ms();
                    store.add_stroke(&target, stroke);
                }
                ("live", Some(mut stroke)) => {
                    stroke.author = sender;
                    store.add_live_stroke(&target, stroke, ev.from.unwrap_or(0));
                }
                ("erase", _) => store.erase_strokes(&target, &sender, &ev.ids),
                ("clear", _) => store.clear_from(&target, &sender),
                // Only the person sharing decides who may draw on their live.
                ("policy", _) if sender == target => {
                    if let Some(policy) = ev.policy {
                        store.set_draw_policy(&target, policy, crate::models::draw_fade(ev.fade));
                    }
                }
                _ => {}
            }
        }
        RoomEvent::ActiveSpeakersChanged { speakers } => {
            let ids: Vec<String> = speakers.iter().map(|p| p.identity().0.clone()).collect();
            store.set_voice_speaking(ids);
        }
        RoomEvent::Disconnected { reason } => {
            let retry = !matches!(
                reason,
                DisconnectReason::ClientInitiated
                    | DisconnectReason::DuplicateIdentity
                    | DisconnectReason::ParticipantRemoved
                    | DisconnectReason::RoomDeleted
                    | DisconnectReason::RoomClosed
            );
            return EventOutcome::Ended { reason: disconnect_reason(reason), retry };
        }
        // The SDK heals the session itself (ICE restart / resume, with
        // server-pushed refreshed tokens); we only surface the state.
        RoomEvent::Reconnecting => {
            tracing::info!("voice reconnecting…");
            if store.voice_session().is_some_and(|s| s.link != VoiceLink::Reconnecting) {
                store.cue(crate::cues::SoundEvent::Disconnected);
            }
            store.update_voice_session(|s| s.link = VoiceLink::Reconnecting);
        }
        RoomEvent::Reconnected => {
            tracing::info!("voice reconnected");
            store.cue(crate::cues::SoundEvent::Reconnected);
            store.update_voice_session(|s| s.link = VoiceLink::Connected);
            if let Some(room) = &state.room {
                push_members(store, room);
            }
        }
        RoomEvent::E2eeStateChanged { participant, state: crypto } => {
            use livekit::webrtc::native::frame_cryptor::EncryptionState as E;
            let seat = match crypto {
                E::Ok | E::KeyRatcheted => Some(SeatCrypto::Ok),
                E::DecryptionFailed | E::MissingKey => Some(SeatCrypto::KeyMismatch),
                E::EncryptionFailed | E::InternalError => {
                    tracing::warn!("e2ee {:?} for {}", crypto, participant.identity());
                    None
                }
                E::New => None,
            };
            if let Some(seat) = seat {
                // Kept by user id in the store: this can fire before the seat exists.
                store.set_voice_crypto(&participant.identity().0, seat);
            }
        }
        RoomEvent::ParticipantEncryptionStatusChanged { participant, is_encrypted } => {
            let encrypted_room = store.voice_session().is_some_and(|s| s.encrypted);
            if encrypted_room && !is_encrypted {
                store.set_voice_crypto(&participant.identity().0, SeatCrypto::Unencrypted);
            }
        }
        RoomEvent::ConnectionQualityChanged { quality, participant } => {
            let q = match quality {
                livekit::prelude::ConnectionQuality::Excellent => Quality::Excellent,
                livekit::prelude::ConnectionQuality::Good => Quality::Good,
                livekit::prelude::ConnectionQuality::Poor => Quality::Poor,
                livekit::prelude::ConnectionQuality::Lost => Quality::Lost,
            };
            state.quality.insert(participant.identity().0.clone(), q);
            if let Some(room) = &state.room {
                push_members_q(store, room, &state.quality);
            }
        }
        _ => {}
    }
    EventOutcome::Continue
}

fn display_name_of(state: &Live, identity: &livekit::prelude::ParticipantIdentity) -> String {
    state
        .room
        .as_ref()
        .and_then(|r| r.remote_participants().get(identity).map(|p| p.name()))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| identity.0.clone())
}

fn disconnect_reason(reason: DisconnectReason) -> String {
    match reason {
        DisconnectReason::ClientInitiated => "you left the channel".into(),
        DisconnectReason::RoomDeleted => "the voice channel was deleted".into(),
        DisconnectReason::ParticipantRemoved => "you were removed from the room".into(),
        DisconnectReason::DuplicateIdentity => "another window joined the same voice channel"
            .into(),
        _ => reason.as_str_name().to_string(),
    }
}

/// LiveKit-side roster → store seats (local participant first, then remote by
/// display name).
/// Tells the room who may draw on my live and how long pen strokes stay (and
/// keeps it for my own view of it).
/// Says in my attributes whether this app can be controlled now: only while I share, with the option on.
fn announce_control(store: &Arc<Store>, room: &Room) {
    use crate::remote_control::{ATTRIBUTE, CONTROLLER_ATTRIBUTE};
    let sharing = store.voice_session().is_some_and(|s| s.share.is_some());
    let can = sharing && crate::remote_control::allowed() && !crate::remote_input::needs_permission();
    let want = if can { "1" } else { "0" };
    // And who controls now, so the others see it taken.
    let by = store.control_view(|c| c.controller.as_ref().map(|c| c.identity.clone())).filter(|_| can).unwrap_or_default();
    let local = room.local_participant();
    let now = local.attributes();
    if now.get(ATTRIBUTE).map(String::as_str).unwrap_or("0") == want && now.get(CONTROLLER_ATTRIBUTE).map(String::as_str).unwrap_or("") == by {
        return;
    }
    let attrs = HashMap::from([(ATTRIBUTE.to_string(), want.to_string()), (CONTROLLER_ATTRIBUTE.to_string(), by)]);
    tokio::spawn(async move {
        if let Err(e) = local.set_attributes(attrs).await {
            tracing::warn!("remote control: couldn't announce: {e}");
        }
    });
}

/// A controle remoto message to one person in the room.
fn publish_control(room: &Room, to: String, msg: crate::remote_control::Msg) {
    let identity = livekit::prelude::ParticipantIdentity(to);
    if !room.remote_participants().contains_key(&identity) {
        return;
    }
    let local = room.local_participant();
    tokio::spawn(async move {
        let packet = livekit::DataPacket {
            payload: crate::remote_control::packet(&msg),
            topic: Some(crate::remote_control::TOPIC.into()),
            reliable: true,
            destination_identities: vec![identity],
            ..Default::default()
        };
        if let Err(e) = local.publish_data(packet).await {
            tracing::debug!("remote control: {e}");
        }
    });
}

/// A controle remoto message from `sender` (whoever LiveKit says sent it).
fn receive_control(store: &Arc<Store>, state: &Live, msg: crate::remote_control::Msg, sender: &str, name: &str) {
    use crate::remote_control::{Msg, Outcome};
    let session = store.voice_session();
    let share = session.as_ref().and_then(|s| s.share.as_ref()).map(|s| s.source.clone());
    let now = crate::store::unix_ms();
    // Past the time limit: control ends before anything else is pressed.
    if matches!(msg, Msg::Input(_)) {
        if let Some(who) = store.control(|c| c.expire(now)) {
            crate::remote_input::release_all();
            if let Some(room) = state.room.as_ref() {
                publish_control(room, who, Msg::Revoke);
            }
            if let Some(room) = state.room.as_ref() {
                announce_control(store, room);
            }
            store.emit(CoreEvent::Toast { message: crate::text::tr("control.expired", "Control ended after 30 minutes.", &[]) });
            return;
        }
    }
    let outcome = store.control(|c| c.receive(msg, sender, name, share.is_some(), crate::remote_control::allowed(), now));
    // The controller gave control back: nobody controls now, and the others are told.
    if outcome == Outcome::ReleaseAll {
        if let Some(room) = state.room.as_ref() {
            announce_control(store, room);
        }
    }
    match outcome {
        Outcome::Inject(events) => {
            if let Some(source) = share {
                crate::remote_input::inject(&events, source.kind == crate::media::ShareKind::Screen, source.id);
            }
        }
        Outcome::ReleaseAll => crate::remote_input::release_all(),
        Outcome::Asked => {
            store.cue(crate::cues::SoundEvent::WatchStart);
        }
        Outcome::Granted => store.emit(CoreEvent::Toast { message: crate::text::tr("control.granted", "{name} let you control their screen.", &[("name", name)]) }),
        Outcome::Denied => store.emit(CoreEvent::Toast { message: crate::text::tr("control.denied", "{name} declined.", &[("name", name)]) }),
        Outcome::Revoked => store.emit(CoreEvent::Toast { message: crate::text::tr("control.revoked", "{name} took control back.", &[("name", name)]) }),
        // One at a time: they are told why, then refused in the words an older app knows.
        Outcome::Refuse => {
            if let Some(room) = state.room.as_ref() {
                publish_control(room, sender.to_string(), Msg::Taken);
                publish_control(room, sender.to_string(), Msg::Deny);
            }
        }
        Outcome::Taken => store.emit(CoreEvent::Toast { message: crate::text::tr("control.taken", "Someone else is already controlling {name}'s screen.", &[("name", name)]) }),
        Outcome::Nothing => {}
    }
}

fn announce_draw_policy(store: &Arc<Store>, room: &Room) {
    let local = room.local_participant();
    let me = local.identity().0.clone();
    let (policy, fade) = (store.my_live_policy(), store.my_live_fade());
    store.set_draw_policy(&me, policy, fade);
    let ev = crate::models::DrawEvent { policy: Some(policy), fade: Some(fade), ..crate::models::DrawEvent::bare("policy", me) };
    tokio::spawn(async move {
        let packet = livekit::DataPacket { payload: ev.to_packet(), reliable: true, ..Default::default() };
        if let Err(e) = local.publish_data(packet).await {
            tracing::debug!("draw policy packet: {e}");
        }
    });
}

fn push_members(store: &Arc<Store>, room: &Room) {
    // Keep the last known connection qualities across roster rebuilds.
    let known: HashMap<String, Quality> =
        store.voice_members().into_iter().map(|s| (s.user_id, s.quality)).collect();
    push_members_q(store, room, &known);
}

fn push_members_q(store: &Arc<Store>, room: &Room, quality: &HashMap<String, Quality>) {
    let mut seats: Vec<VoiceSeat> = Vec::new();
    let mut me = seat_from_local(&room.local_participant());
    me.deafened = store.voice_session().is_some_and(|s| s.deafened);
    seats.push(me);

    let mut remote: Vec<VoiceSeat> = room
        .remote_participants()
        .values()
        .map(seat_from_remote)
        .collect();
    remote.sort_by(|a, b| a.display_name.cmp(&b.display_name));
    seats.extend(remote);
    for seat in &mut seats {
        seat.quality = quality.get(&seat.user_id).copied().unwrap_or_default();
    }

    store.set_voice_members(seats);
}

/// What this client receives (web `applySubscriptions`): every voice and
/// camera, and a live (its picture and its sound) only while it's watched,
/// so a live nobody here watches costs nothing.
fn apply_subscriptions(store: &Store, room: &Room) {
    for participant in room.remote_participants().values() {
        let identity = participant.identity().0.clone();
        // A live the TV is playing is not received here too (web `applySubscriptions`).
        let watched = store.watching(&identity) && !store.casting_live(&identity);
        for publication in participant.track_publications().values() {
            let live = matches!(publication.source(), TrackSource::Screenshare | TrackSource::ScreenshareAudio);
            let wanted = !live || watched;
            if publication.is_desired() != wanted {
                tracing::info!("{} {:?} from {}", if wanted { "subscribing to" } else { "dropping" }, publication.source(), participant.name());
                publication.set_subscribed(wanted);
            }
        }
    }
}

/// (muted, camera, screen) from a participant's publications.
fn media_flags<I: IntoIterator<Item = (TrackKind, TrackSource, bool)>>(pubs: I) -> (bool, bool, bool) {
    let (mut muted, mut video, mut screen) = (false, false, false);
    for (kind, source, is_muted) in pubs {
        match (kind, source) {
            (TrackKind::Audio, _) => muted = is_muted,
            (TrackKind::Video, TrackSource::Screenshare) => screen = true,
            (TrackKind::Video, _) => video = true,
        }
    }
    (muted, video, screen)
}

fn seat_from_local(local: &LocalParticipant) -> VoiceSeat {
    let (muted, video, screen_share) = media_flags(
        local
            .track_publications()
            .values()
            .map(|p| (p.kind(), p.source(), p.is_muted())),
    );
    VoiceSeat {
        user_id: local.identity().0.clone(),
        display_name: local.name(),
        muted,
        deafened: false,
        video,
        screen_share,
        quality: Quality::Unknown,
        crypto: SeatCrypto::Unknown,
        controllable: false,
        controlled_by: None,
    }
}

fn seat_from_remote(p: &RemoteParticipant) -> VoiceSeat {
    let (muted, video, screen_share) = media_flags(
        p.track_publications()
            .values()
            .map(|p| (p.kind(), p.source(), p.is_muted())),
    );
    VoiceSeat {
        user_id: p.identity().0.clone(),
        display_name: p.name(),
        muted,
        deafened: false,
        video,
        screen_share,
        quality: Quality::Unknown,
        crypto: SeatCrypto::Unknown,
        controllable: p.attributes().get(crate::remote_control::ATTRIBUTE).is_some_and(|v| v == "1"),
        controlled_by: p.attributes().get(crate::remote_control::CONTROLLER_ATTRIBUTE).filter(|v| !v.is_empty()).cloned(),
    }
}

#[cfg(test)]
mod live_tests {
    use super::{screen_degradation, screen_encoding, screen_low_layer};
    use crate::config::{LiveHint, LiveSettings};
    use livekit::options::DegradationPreference;

    #[test]
    fn a_live_in_motion_keeps_its_frames_with_the_webs_bitrate() {
        let motion = LiveSettings::default();
        assert_eq!(motion.hint, LiveHint::Motion);
        assert_eq!(screen_degradation(&motion), DegradationPreference::MaintainFramerate);
        assert_eq!(screen_encoding(&motion).max_bitrate, 5_000_000);
        assert_eq!(screen_encoding(&motion).max_framerate, 30.0);

        let detail = LiveSettings { hint: LiveHint::Detail, ..motion };
        assert_eq!(screen_degradation(&detail), DegradationPreference::MaintainResolution);
        assert_eq!(detail.max_bitrate(), 6_250_000);

        let slow = LiveSettings { fps: 15, ..motion };
        assert_eq!(slow.max_bitrate(), 3_000_000);
    }

    #[test]
    fn the_lower_layer_stays_readable() {
        let low = screen_low_layer(&LiveSettings::default());
        assert_eq!((low.width, low.height), (640, 360));
        assert_eq!(low.encoding.max_bitrate, 800_000);
        assert_eq!(low.encoding.max_framerate, 30.0);
    }
}

#[cfg(test)]
mod tests {
    use super::{mic_disagreements, rtt_ms};
    use livekit::webrtc::stats::{CandidatePairStats, RtcStats};

    fn pair(nominated: bool, responses: u64, current_s: f64, total_s: f64) -> RtcStats {
        let mut c = CandidatePairStats::default();
        c.candidate_pair.nominated = nominated;
        c.candidate_pair.responses_received = responses;
        c.candidate_pair.current_round_trip_time = current_s;
        c.candidate_pair.total_round_trip_time = total_s;
        RtcStats::CandidatePair(c)
    }

    fn in_call(muted: bool, deafened: bool) -> crate::store::VoiceSession {
        super::rejoining_session(&super::Rejoin {
            channel_id: "sala".into(),
            attempt: 1,
            at: tokio::time::Instant::now(),
            muted,
            deafened,
            joined_at: 0,
        })
    }

    #[test]
    fn mic_check_flags_a_closed_mic_that_leaks() {
        // Open mic: nothing to compare, whatever goes out.
        assert!(mic_disagreements(false, Some(false), Some(false), Some(0.5)).is_empty());
        // Closed everywhere, silence out; unknowns don't count.
        assert!(mic_disagreements(true, Some(true), Some(true), Some(0.0)).is_empty());
        assert!(mic_disagreements(true, None, None, None).is_empty());
        assert_eq!(
            mic_disagreements(true, Some(false), Some(false), Some(0.2)),
            ["the audio engine has it open", "its LiveKit publication is not muted", "WebRTC is sending sound"]
        );
        assert_eq!(mic_disagreements(true, Some(true), Some(true), Some(0.01)), ["WebRTC is sending sound"]);
    }

    #[test]
    fn switching_rooms_keeps_me_silenced() {
        use super::kept_on_join;
        assert_eq!(kept_on_join(None), (false, false));
        assert_eq!(kept_on_join(Some(&in_call(false, false))), (false, false));
        assert_eq!(kept_on_join(Some(&in_call(true, false))), (true, false));
        // Deafened is always muted too, even if the flag lagged.
        assert_eq!(kept_on_join(Some(&in_call(false, true))), (true, true));
    }

    #[test]
    fn opening_the_mic_while_deafened_undeafens() {
        use super::unmute_undeafens;
        assert!(unmute_undeafens(Some(&in_call(true, true)), false));
        assert!(!unmute_undeafens(Some(&in_call(true, true)), true));
        assert!(!unmute_undeafens(Some(&in_call(true, false)), false));
        assert!(!unmute_undeafens(None, false));
    }

    #[test]
    fn rtt_comes_from_the_nominated_pair() {
        let stats = [pair(false, 9, 0.010, 0.09), pair(true, 5, 0.0423, 0.2)];
        assert_eq!(rtt_ms(stats.iter()), Some(42));
    }

    #[test]
    fn rtt_under_a_millisecond_uses_the_average() {
        // A local server: WebRTC rounds the current RTT down to 0.
        assert_eq!(rtt_ms([pair(true, 6, 0.0, 0.001)].iter()), Some(0));
        assert_eq!(rtt_ms([pair(true, 4, 0.0, 0.2)].iter()), Some(50));
    }

    #[test]
    fn rtt_unknown_until_measured() {
        assert_eq!(rtt_ms([pair(true, 0, 0.0, 0.0), pair(false, 3, 0.05, 0.15)].iter()), None);
        assert_eq!(rtt_ms(std::iter::empty()), None);
    }
}
