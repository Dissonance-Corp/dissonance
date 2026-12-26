//! The app's sounds — the same as the web client's (`frontend/src/lib/soundEffects.ts`,
//! `frontend/src/lib/sounds`).
//!
//! Every moment that makes a sound is a [`SoundEvent`]. What it plays comes from the person's
//! settings, kept in their account (`GET /api/me/sounds`, [`SoundsView`]): a pack's sound or
//! one they picked, at its volume. The files are the shared library
//! (`frontend/src/assets/sounds/library`, baked in by `build.rs`), or their own uploads,
//! downloaded once and brought to the same loudness here ([`put_own`]).
//!
//! A small player thread opens the configured speaker only while a sound plays (released
//! after a couple of quiet seconds), apart from the call's mixer: sounds still play when
//! deafened, like Discord's.

use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

mod library {
    include!(concat!(env!("OUT_DIR"), "/sound_library.rs"));
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

macro_rules! events {
    ($($variant:ident => $key:literal),* $(,)?) => {
        /// A moment that makes a sound. The keys are the web's and the server's.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum SoundEvent {
            $($variant),*
        }

        impl SoundEvent {
            pub const ALL: &'static [SoundEvent] = &[$(SoundEvent::$variant),*];

            /// The key in the account's settings, the catalog and the translations
            /// (`settings.sounds.events.<key>`).
            pub fn key(self) -> &'static str {
                match self {
                    $(SoundEvent::$variant => $key),*
                }
            }
        }
    };
}

events! {
    VoiceJoin => "voiceJoin",
    VoiceLeave => "voiceLeave",
    PersonJoin => "personJoin",
    PersonLeave => "personLeave",
    Moved => "moved",
    Disconnected => "disconnected",
    Reconnected => "reconnected",
    CallEnded => "callEnded",
    LiveStart => "liveStart",
    LiveStop => "liveStop",
    WatchStart => "watchStart",
    WatchStop => "watchStop",
    CameraOn => "cameraOn",
    CameraOff => "cameraOff",
    Mute => "mute",
    Unmute => "unmute",
    Deafen => "deafen",
    Undeafen => "undeafen",
    PttOn => "pttOn",
    PttOff => "pttOff",
    Message => "message",
    Dm => "dm",
    Mention => "mention",
    Reply => "reply",
    Sent => "sent",
    FriendOnline => "friendOnline",
    Nudge => "nudge",
    Ring => "ring",
    Calling => "calling",
}

impl SoundEvent {
    pub fn from_key(key: &str) -> Option<SoundEvent> {
        SoundEvent::ALL.iter().copied().find(|e| e.key() == key)
    }

    /// Quiet until turned on: a sound for every message sent gets old fast.
    pub fn off_by_default(self) -> bool {
        self == SoundEvent::Sent
    }
}

/// The groups Settings › Sounds shows, in order (`settings.sounds.groups.<key>`).
pub const GROUPS: &[(&str, &[SoundEvent])] = {
    use SoundEvent::*;
    &[
        ("voice", &[VoiceJoin, VoiceLeave, PersonJoin, PersonLeave, Moved, Disconnected, Reconnected, CallEnded]),
        ("live", &[LiveStart, LiveStop, WatchStart, WatchStop, CameraOn, CameraOff]),
        ("controls", &[Mute, Unmute, Deafen, Undeafen, PttOn, PttOff]),
        ("messages", &[Message, Dm, Mention, Reply, Sent, FriendOnline, Nudge]),
        ("calls", &[Ring, Calling]),
    ]
};

// ---------------------------------------------------------------------------
// The library and the packs (`frontend/src/lib/sounds/catalog.json`)
// ---------------------------------------------------------------------------

pub const PACKS: [&str; 5] = ["dissonance", "ocean", "material", "minimal", "classic"];
pub const DEFAULT_PACK: &str = "dissonance";
/// Where a built-in sound comes from (`settings.sounds.sources.<key>`), in the picker's order.
pub const SOURCES: [&str; 7] = ["dissonance", "celesta", "ocean", "android", "akx", "kenney", "elementary"];

#[derive(Debug, Clone, Deserialize)]
pub struct BuiltinSound {
    #[serde(skip)]
    pub id: String,
    pub source: String,
    pub seconds: f32,
    /// The source's own name ("Wireless charging started"); ours are named in the
    /// translations (`settings.sounds.names.<id>`).
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Deserialize)]
struct Catalog {
    sounds: BTreeMap<String, BuiltinSound>,
    packs: HashMap<String, HashMap<String, (String, f32)>>,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let mut c: Catalog = serde_json::from_str(library::CATALOG).expect("catalog.json");
    for (id, s) in c.sounds.iter_mut() {
        s.id = id.clone();
    }
    c
});

/// Every built-in sound, by id.
pub fn builtin_sounds() -> impl Iterator<Item = &'static BuiltinSound> {
    CATALOG.sounds.values()
}

pub fn builtin(id: &str) -> Option<&'static BuiltinSound> {
    CATALOG.sounds.get(id)
}

/// A built-in sound's file (MP3), baked in.
pub fn builtin_file(id: &str) -> Option<&'static [u8]> {
    library::FILES.binary_search_by(|(k, _)| (*k).cmp(id)).ok().map(|i| library::FILES[i].1)
}

pub fn is_pack(id: &str) -> bool {
    PACKS.contains(&id)
}

/// A pack's sound for an event, and the event's gain in that pack (dB).
pub fn pack_sound(pack: &str, event: SoundEvent) -> (&'static str, f32) {
    let pack = if is_pack(pack) { pack } else { DEFAULT_PACK };
    let (id, gain) = &CATALOG.packs[pack][event.key()];
    (id.as_str(), *gain)
}

// ---------------------------------------------------------------------------
// The settings, as the account keeps them (`Dissonance.AppSounds`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EventSetting {
    /// `builtin:<id>` or `custom:<id of one of their sounds>`; none = the pack's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    /// 0..1; none = 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<f32>,
    /// None = the event's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

impl EventSetting {
    fn is_empty(&self) -> bool {
        self.sound.is_none() && self.volume.is_none() && self.enabled.is_none()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SoundSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<String>,
    /// Every sound, 0..1; none = 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<f32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub events: BTreeMap<String, EventSetting>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OwnSound {
    pub id: String,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default, rename = "contentType")]
    pub content_type: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    #[serde(rename = "maxSounds")]
    pub max_sounds: usize,
    #[serde(rename = "maxBytes")]
    pub max_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self { max_sounds: 32, max_bytes: OWN_MAX_BYTES }
    }
}

/// `GET /api/me/sounds`, and `sounds_updated` on `user:<id>`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SoundsView {
    #[serde(default)]
    pub settings: SoundSettings,
    #[serde(default)]
    pub sounds: Vec<OwnSound>,
    #[serde(default)]
    pub limits: Limits,
}

fn clamp01(v: Option<f32>) -> f32 {
    v.filter(|v| v.is_finite()).map_or(1.0, |v| v.clamp(0.0, 1.0))
}

impl SoundSettings {
    pub fn pack(&self) -> &str {
        self.pack.as_deref().filter(|p| is_pack(p)).unwrap_or(DEFAULT_PACK)
    }

    pub fn volume(&self) -> f32 {
        clamp01(self.volume)
    }

    pub fn event(&self, event: SoundEvent) -> Option<&EventSetting> {
        self.events.get(event.key())
    }

    pub fn event_volume(&self, event: SoundEvent) -> f32 {
        clamp01(self.event(event).and_then(|e| e.volume))
    }

    pub fn enabled(&self, event: SoundEvent) -> bool {
        self.event(event).and_then(|e| e.enabled).unwrap_or(!event.off_by_default())
    }

    /// The sound reference in force for an event: its own pick when it still exists, else the pack's.
    pub fn sound_ref(&self, sounds: &[OwnSound], event: SoundEvent) -> String {
        if let Some(picked) = self.event(event).and_then(|e| e.sound.as_deref()) {
            if source_of(picked, sounds).is_some() {
                return picked.to_string();
            }
        }
        format!("builtin:{}", pack_sound(self.pack(), event).0)
    }

    /// Changes an event (`None` puts it back as the pack has it).
    pub fn set_event(&mut self, event: SoundEvent, patch: Option<EventSetting>) {
        match patch {
            None => {
                self.events.remove(event.key());
            }
            Some(p) => {
                let e = self.events.entry(event.key().to_string()).or_default();
                if p.sound.is_some() {
                    e.sound = p.sound;
                }
                if p.volume.is_some() {
                    e.volume = p.volume;
                }
                if p.enabled.is_some() {
                    e.enabled = p.enabled;
                }
            }
        }
        self.events.retain(|_, e| !e.is_empty());
    }

    /// The event's own pick goes (back to the pack's sound), volume and on/off stay.
    pub fn clear_event_sound(&mut self, event: SoundEvent) {
        if let Some(e) = self.events.get_mut(event.key()) {
            e.sound = None;
        }
        self.events.retain(|_, e| !e.is_empty());
    }
}

/// Where a sound reference plays from.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Builtin(String),
    /// One of the person's files, by its address (`/uploads/...`).
    Own(String),
}

pub fn source_of(reference: &str, sounds: &[OwnSound]) -> Option<Source> {
    if let Some(id) = reference.strip_prefix("builtin:") {
        return builtin_file(id).map(|_| Source::Builtin(id.to_string()));
    }
    let id = reference.strip_prefix("custom:")?;
    sounds.iter().find(|s| s.id == id).map(|s| Source::Own(s.url.clone()))
}

/// What an event plays, from the settings: its source and linear gain (the overall volume ×
/// the event's × the event's gain in the pack). `None` when the event is off (`ignore_off`
/// for the settings' play key).
pub fn resolve(settings: &SoundSettings, sounds: &[OwnSound], event: SoundEvent, ignore_off: bool) -> Option<(Source, f32)> {
    if !ignore_off && !settings.enabled(event) {
        return None;
    }
    let source = source_of(&settings.sound_ref(sounds, event), sounds)?;
    let (_, gain_db) = pack_sound(settings.pack(), event);
    let volume = settings.volume() * settings.event_volume(event) * 10f32.powf(gain_db / 20.0);
    Some((source, volume))
}

// ---------------------------------------------------------------------------
// Decoding: built-in sounds once, own sounds once downloaded
// ---------------------------------------------------------------------------

/// The longest built-in sound decoded (ringtones are 6 s).
const BUILTIN_MAX_SAMPLES: usize = crate::audio::RATE as usize * 8;

static DECODED: LazyLock<Mutex<HashMap<String, Arc<Vec<i16>>>>> = LazyLock::new(Default::default);

/// A built-in sound as played (48 kHz mono), decoded once.
pub fn builtin_samples(id: &str) -> Option<Arc<Vec<i16>>> {
    if let Some(hit) = DECODED.lock().get(id) {
        return Some(hit.clone());
    }
    let bytes = builtin_file(id)?.to_vec();
    let samples = Arc::new(crate::soundboard::decode_up_to(bytes, BUILTIN_MAX_SAMPLES).ok()?);
    DECODED.lock().insert(id.to_string(), samples.clone());
    Some(samples)
}

/// The longest sound of one's own, and the largest file taken (the server's limit too).
pub const OWN_MAX_SECS: usize = 5;
pub const OWN_MAX_BYTES: u64 = 1024 * 1024;

/// Why a file can't be a sound of one's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomError {
    TooBig,
    TooLong,
    /// Not MP3, OGG or WAV, damaged, or silent.
    Unreadable,
}

/// Own sounds by address: the file as downloaded (a profile file carries it) and its sound,
/// decoded and at the app's loudness.
static OWN: LazyLock<Mutex<HashMap<String, (Arc<Vec<u8>>, Arc<Vec<i16>>)>>> = LazyLock::new(Default::default);

pub fn own_samples(url: &str) -> Option<Arc<Vec<i16>>> {
    OWN.lock().get(url).map(|(_, s)| s.clone())
}

/// One of my sounds' files, as the account keeps it (once downloaded).
pub fn own_file(url: &str) -> Option<Arc<Vec<u8>>> {
    OWN.lock().get(url).map(|(f, _)| f.clone())
}

pub fn has_own(url: &str) -> bool {
    OWN.lock().contains_key(url)
}

/// Keeps a downloaded own sound ready to play.
pub fn put_own(url: &str, bytes: Vec<u8>) -> Result<(), CustomError> {
    let samples = prepare_own(bytes.clone())?;
    OWN.lock().insert(url.to_string(), (Arc::new(bytes), Arc::new(samples)));
    Ok(())
}

/// The app's loudness: the loudest 50 ms at −16 dBFS, peaks at most −1 dBFS (what
/// `make_library.py` gives the built-in sounds). Quiet files are raised at most 8×.
fn level(samples: &mut [i16]) {
    let win = (crate::audio::RATE as usize / 20).max(1);
    let f = |s: i16| s as f32 / 32768.0;
    let peak = samples.iter().map(|s| f(*s).abs()).fold(0.0f32, f32::max);
    let mut loudest = 0.0f32;
    let mut start = 0;
    while start < samples.len() {
        let end = (start + win).min(samples.len());
        let sum: f32 = samples[start..end].iter().map(|s| f(*s) * f(*s)).sum();
        loudest = loudest.max((sum / (end - start) as f32).sqrt());
        if end == samples.len() {
            break;
        }
        start += win / 2;
    }
    if loudest <= 0.0 || peak <= 0.0 {
        return;
    }
    let gain = (10f32.powf(-16.0 / 20.0) / loudest).min(10f32.powf(-1.0 / 20.0) / peak).min(8.0);
    for s in samples.iter_mut() {
        *s = (*s as f32 * gain).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
    }
}

/// A file's sound, ready to play: 48 kHz mono, short enough, at the app's loudness, with a
/// short fade at the end (no click when the file stops abruptly).
pub fn prepare_own(bytes: Vec<u8>) -> Result<Vec<i16>, CustomError> {
    if bytes.len() as u64 > OWN_MAX_BYTES {
        return Err(CustomError::TooBig);
    }
    let max = OWN_MAX_SECS * crate::audio::RATE as usize;
    let mut samples = crate::soundboard::decode_up_to(bytes, max + crate::audio::RATE as usize / 20).map_err(|_| CustomError::Unreadable)?;
    if samples.len() > max + crate::audio::RATE as usize / 20 - 1 {
        return Err(CustomError::TooLong);
    }
    if samples.iter().all(|s| s.unsigned_abs() < 4) {
        return Err(CustomError::Unreadable); // silence
    }
    level(&mut samples);
    let fade = (crate::audio::RATE as usize / 100).min(samples.len());
    let n = samples.len();
    for (i, s) in samples[n - fade..].iter_mut().enumerate() {
        *s = (*s as f32 * (1.0 - (i + 1) as f32 / fade as f32)) as i16;
    }
    Ok(samples)
}

/// The samples a resolved sound plays: an own sound not downloaded yet plays the pack's.
pub fn samples_for(source: &Source, settings: &SoundSettings, event: SoundEvent) -> Option<Arc<Vec<i16>>> {
    match source {
        Source::Builtin(id) => builtin_samples(id),
        Source::Own(url) => own_samples(url).or_else(|| builtin_samples(pack_sound(settings.pack(), event).0)),
    }
}

/// How long samples play.
pub fn length(samples: &[i16]) -> Duration {
    Duration::from_secs_f32(samples.len() as f32 / crate::audio::RATE as f32)
}

/// The last copy of my sounds, so the right ones play from the first second (before the
/// account answers): `<data dir>/app-sounds.json`.
fn cache_path() -> Option<std::path::PathBuf> {
    crate::config::data_dir().ok().map(|d| d.join("app-sounds.json"))
}

pub fn load_cache() -> SoundsView {
    cache_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_cache(view: &SoundsView) {
    if let (Some(path), Ok(json)) = (cache_path(), serde_json::to_vec(view)) {
        let _ = std::fs::write(path, json);
    }
}

// ---------------------------------------------------------------------------
// Before sounds were in the account (a volume and a WAV per group, on this computer)
// ---------------------------------------------------------------------------

/// The old groups and the events each covered (its volume applies to all of them) — the
/// same as the web's `lib/sounds/legacy.ts`.
pub const LEGACY_GROUPS: &[(&str, &[SoundEvent])] = {
    use SoundEvent::*;
    &[
        ("join", &[VoiceJoin, PersonJoin]),
        ("leave", &[VoiceLeave, PersonLeave]),
        ("liveStart", &[LiveStart, WatchStart]),
        ("liveStop", &[LiveStop, WatchStop]),
        ("camera", &[CameraOn, CameraOff]),
        ("message", &[Message, Dm, Mention, Reply]),
        ("nudge", &[Nudge]),
        ("call", &[Ring, Calling]),
        ("controls", &[Mute, Unmute, Deafen, Undeafen]),
    ]
};

/// The events that played a group's own file (the "watching" notes and the calling beep never did).
pub fn legacy_custom_events(group: &str) -> &'static [SoundEvent] {
    use SoundEvent::*;
    match group {
        "liveStart" => &[LiveStart],
        "liveStop" => &[LiveStop],
        "call" => &[Ring],
        "controls" => &[],
        g => LEGACY_GROUPS.iter().find(|(k, _)| *k == g).map_or(&[], |(_, e)| *e),
    }
}

fn legacy_dir() -> Option<std::path::PathBuf> {
    crate::config::data_dir().ok().map(|d| d.join("sounds"))
}

/// The WAV this computer kept for an old group, if any.
pub fn legacy_file(group: &str) -> Option<Vec<u8>> {
    std::fs::read(legacy_dir()?.join(format!("{group}.wav"))).ok()
}

/// Forgets the old files (after they moved to the account).
pub fn clear_legacy_files() {
    if let Some(dir) = legacy_dir() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Settings for an account from the old ones: each group's volume on its events, and the
/// group's own file (already uploaded, as `own_ids[group]`) on the events that played it.
pub fn legacy_settings(volumes: &HashMap<String, f32>, own_ids: &HashMap<String, String>) -> SoundSettings {
    let mut s = SoundSettings::default();
    for (group, events) in LEGACY_GROUPS {
        if let Some(v) = volumes.get(*group).filter(|v| v.is_finite() && **v < 1.0) {
            for e in *events {
                s.set_event(*e, Some(EventSetting { volume: Some(v.max(0.0)), ..Default::default() }));
            }
        }
        if let Some(id) = own_ids.get(*group) {
            for e in legacy_custom_events(group) {
                s.set_event(*e, Some(EventSetting { sound: Some(format!("custom:{id}")), ..Default::default() }));
            }
        }
    }
    s
}

// ---------------------------------------------------------------------------
// The player
// ---------------------------------------------------------------------------

/// What the player thread is asked.
enum Request {
    /// Mono samples at [`crate::audio::RATE`], on a speaker, at a volume.
    Clip { samples: Arc<Vec<i16>>, device: Option<String>, volume: f32 },
    /// Silence whatever is queued.
    Stop,
}

/// Plays sounds on a thread of its own (cpal streams stay on the thread that made them).
pub struct CuePlayer {
    tx: Mutex<Option<Sender<Request>>>,
}

impl Default for CuePlayer {
    fn default() -> Self {
        Self { tx: Mutex::new(None) }
    }
}

impl CuePlayer {
    /// Plays mono `samples` (at the audio engine's rate) on `device` (`None`: the system's)
    /// at `volume` (0..2), mixed over whatever is still playing.
    pub fn play_clip(&self, samples: Arc<Vec<i16>>, device: Option<String>, volume: f32) {
        self.send(Request::Clip { samples, device, volume });
    }

    /// Stops what's playing.
    pub fn stop(&self) {
        self.send(Request::Stop);
    }

    fn send(&self, req: Request) {
        let mut tx = self.tx.lock();
        let tx = tx.get_or_insert_with(|| {
            let (tx, rx) = std::sync::mpsc::channel();
            let _ = std::thread::Builder::new().name("ui-cues".into()).spawn(move || player(rx));
            tx
        });
        let _ = tx.send(req);
    }
}

/// `samples` (16-bit, at `from` Hz) as floats at `to` Hz, by linear interpolation.
fn resample(samples: &[i16], from: u32, to: u32) -> Vec<f32> {
    if samples.is_empty() {
        return Vec::new();
    }
    let f = |s: i16| s as f32 / 32768.0;
    if from == to {
        return samples.iter().map(|s| f(*s)).collect();
    }
    let len = (samples.len() as u64 * to as u64 / from as u64) as usize;
    let step = from as f64 / to as f64;
    (0..len)
        .map(|i| {
            let x = i as f64 * step;
            let j = x as usize;
            let k = (x - j as f64) as f32;
            let a = f(samples[j.min(samples.len() - 1)]);
            let b = f(samples[(j + 1).min(samples.len() - 1)]);
            a + (b - a) * k
        })
        .collect()
}

/// The speaker stays open while something plays, then a little longer.
const IDLE: Duration = Duration::from_secs(3);

fn player(rx: Receiver<Request>) {
    let pending: Arc<Mutex<VecDeque<f32>>> = Arc::new(Mutex::new(VecDeque::new()));
    let mut open: Option<(Option<String>, cpal::Stream, u32)> = None;
    loop {
        match rx.recv_timeout(IDLE) {
            Ok(Request::Stop) => pending.lock().clear(),
            Ok(Request::Clip { samples, device, volume }) => {
                // A different speaker than the open one: reopen.
                if open.as_ref().is_some_and(|(d, _, _)| *d != device) {
                    open = None;
                }
                if open.is_none() {
                    match open_speaker(device.as_deref(), pending.clone()) {
                        Ok((stream, rate)) => open = Some((device.clone(), stream, rate)),
                        Err(e) => {
                            tracing::debug!("ui sound: no speaker: {e}");
                            continue;
                        }
                    }
                }
                let rate = open.as_ref().map_or(48_000, |(_, _, r)| *r);
                let gain = volume.clamp(0.0, 2.0);
                let mut q = pending.lock();
                for (i, s) in resample(&samples, crate::audio::RATE, rate).into_iter().enumerate() {
                    let v = s * gain;
                    match q.get_mut(i) {
                        Some(slot) => *slot = (*slot + v).clamp(-1.0, 1.0),
                        None => q.push_back(v.clamp(-1.0, 1.0)),
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if pending.lock().is_empty() {
                    open = None; // release the speaker
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn open_speaker(device: Option<&str>, pending: Arc<Mutex<VecDeque<f32>>>) -> anyhow::Result<(cpal::Stream, u32)> {
    let host = cpal::default_host();
    let dev = crate::audio::find_device(&host, device, false).ok_or_else(|| anyhow::anyhow!("no output device"))?;
    let (cfg, fmt) = crate::audio::pick_config(&dev, false)?;
    let rate = cfg.sample_rate;
    let stream = match fmt {
        SampleFormat::F32 => build::<f32>(&dev, cfg, pending)?,
        SampleFormat::I16 => build::<i16>(&dev, cfg, pending)?,
        SampleFormat::I32 => build::<i32>(&dev, cfg, pending)?,
        SampleFormat::U16 => build::<u16>(&dev, cfg, pending)?,
        other => anyhow::bail!("unsupported speaker format {other:?}"),
    };
    stream.play()?;
    Ok((stream, rate))
}

fn build<T>(dev: &cpal::Device, cfg: cpal::StreamConfig, pending: Arc<Mutex<VecDeque<f32>>>) -> anyhow::Result<cpal::Stream>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let ch = cfg.channels.max(1) as usize;
    Ok(dev.build_output_stream::<T, _, _>(
        cfg,
        move |data: &mut [T], _| {
            let mut q = pending.lock();
            for frame in data.chunks_mut(ch) {
                frame.fill(T::from_sample_(q.pop_front().unwrap_or(0.0)));
            }
        },
        |e| tracing::debug!("ui sound stream error: {e}"),
        None,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(id: &str) -> OwnSound {
        OwnSound { id: id.into(), name: id.into(), url: format!("/uploads/{id}.mp3"), ..Default::default() }
    }

    #[test]
    fn every_pack_gives_every_event_a_baked_sound() {
        assert_eq!(SoundEvent::ALL.len(), 29);
        assert_eq!(GROUPS.iter().map(|(_, e)| e.len()).sum::<usize>(), 29);
        for pack in PACKS {
            for e in SoundEvent::ALL {
                let (id, gain) = pack_sound(pack, *e);
                assert!(builtin_file(id).is_some(), "{pack}/{}: {id}", e.key());
                assert!((-12.0..=6.0).contains(&gain));
            }
        }
        assert_eq!(builtin_sounds().count(), library::FILES.len());
        for s in builtin_sounds() {
            assert!(SOURCES.contains(&s.source.as_str()), "{}", s.id);
        }
    }

    #[test]
    fn baked_sounds_decode() {
        for id in ["an-ceres", "oc-completion-success", "syn-message", "cel-entrada", "ke-glass_001"] {
            let s = builtin_samples(id).unwrap_or_else(|| panic!("{id}"));
            assert!(s.len() > crate::audio::RATE as usize / 10, "{id}: {}", s.len());
        }
        // Ringtones are cut to 6 s.
        let ring = builtin_samples(pack_sound("dissonance", SoundEvent::Ring).0).unwrap();
        assert!(length(&ring) <= Duration::from_millis(6100));
    }

    #[test]
    fn resolves_like_the_web() {
        let none: Vec<OwnSound> = vec![];
        let s = SoundSettings::default();
        assert_eq!(resolve(&s, &none, SoundEvent::PersonJoin, false), Some((Source::Builtin("an-ceres".into()), 1.0)));
        // Off by default, unless asked from the play key.
        assert_eq!(resolve(&s, &none, SoundEvent::Sent, false), None);
        assert!(resolve(&s, &none, SoundEvent::Sent, true).is_some());

        let mut s = SoundSettings { pack: Some("ocean".into()), volume: Some(0.5), ..Default::default() };
        s.set_event(SoundEvent::Message, Some(EventSetting { volume: Some(0.5), ..Default::default() }));
        let (src, v) = resolve(&s, &none, SoundEvent::Message, false).unwrap();
        assert_eq!(src, Source::Builtin("oc-message-new-email".into()));
        assert!((v - 0.25).abs() < 1e-6);

        // My own sound, and one gone (back to the pack's).
        let mine = vec![own("a1")];
        s.set_event(SoundEvent::Dm, Some(EventSetting { sound: Some("custom:a1".into()), ..Default::default() }));
        assert_eq!(resolve(&s, &mine, SoundEvent::Dm, false).unwrap().0, Source::Own("/uploads/a1.mp3".into()));
        assert_eq!(resolve(&s, &none, SoundEvent::Dm, false).unwrap().0, Source::Builtin(pack_sound("ocean", SoundEvent::Dm).0.into()));
        // An unknown pack is the default one.
        let odd = SoundSettings { pack: Some("nope".into()), ..Default::default() };
        assert_eq!(odd.pack(), DEFAULT_PACK);
        // Turned off.
        s.set_event(SoundEvent::Dm, Some(EventSetting { enabled: Some(false), ..Default::default() }));
        assert_eq!(resolve(&s, &mine, SoundEvent::Dm, false), None);
    }

    #[test]
    fn settings_serialize_as_the_server_keeps_them() {
        let mut s = SoundSettings { pack: Some("minimal".into()), ..Default::default() };
        s.set_event(SoundEvent::Mention, Some(EventSetting { volume: Some(0.4), ..Default::default() }));
        s.set_event(SoundEvent::Sent, Some(EventSetting { enabled: Some(true), ..Default::default() }));
        assert_eq!(
            serde_json::to_value(&s).unwrap(),
            serde_json::json!({"pack": "minimal", "events": {"mention": {"volume": 0.4f32}, "sent": {"enabled": true}}})
        );
        // Back as the pack has it: the entry goes.
        s.set_event(SoundEvent::Mention, None);
        s.set_event(SoundEvent::Sent, None);
        assert_eq!(serde_json::to_value(&s).unwrap(), serde_json::json!({"pack": "minimal"}));

        let view: SoundsView = serde_json::from_value(serde_json::json!({
            "settings": {"events": {"dm": {"sound": "custom:x"}}},
            "sounds": [{"id": "x", "name": "Sino", "url": "/uploads/x.mp3", "size": 5, "contentType": "audio/mpeg", "createdAt": "2026-11-19T00:00:00Z"}],
            "limits": {"maxSounds": 32, "maxBytes": 1048576}
        }))
        .unwrap();
        assert_eq!(view.sounds[0].name, "Sino");
        assert_eq!(view.settings.event(SoundEvent::Dm).unwrap().sound.as_deref(), Some("custom:x"));
    }

    #[test]
    fn old_local_settings_map_to_events() {
        let volumes = HashMap::from([("join".to_string(), 0.5), ("controls".to_string(), 1.0)]);
        let own = HashMap::from([("message".to_string(), "b2".to_string()), ("call".to_string(), "c3".to_string())]);
        let s = legacy_settings(&volumes, &own);
        assert_eq!(s.event(SoundEvent::VoiceJoin).unwrap().volume, Some(0.5));
        assert_eq!(s.event(SoundEvent::PersonJoin).unwrap().volume, Some(0.5));
        assert!(s.event(SoundEvent::Mute).is_none());
        for e in [SoundEvent::Message, SoundEvent::Dm, SoundEvent::Mention, SoundEvent::Reply, SoundEvent::Ring] {
            assert!(s.event(e).unwrap().sound.as_deref().unwrap().starts_with("custom:"), "{e:?}");
        }
        assert!(s.event(SoundEvent::Calling).is_none());
    }

    #[test]
    fn a_file_becomes_a_sound_at_the_app_s_loudness() {
        let wav = |samples: &[i16]| {
            let data = (samples.len() * 2) as u32;
            let mut out = Vec::new();
            out.extend_from_slice(b"RIFF");
            out.extend_from_slice(&(36 + data).to_le_bytes());
            out.extend_from_slice(b"WAVEfmt ");
            out.extend_from_slice(&16u32.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&48_000u32.to_le_bytes());
            out.extend_from_slice(&96_000u32.to_le_bytes());
            out.extend_from_slice(&2u16.to_le_bytes());
            out.extend_from_slice(&16u16.to_le_bytes());
            out.extend_from_slice(b"data");
            out.extend_from_slice(&data.to_le_bytes());
            for s in samples {
                out.extend_from_slice(&s.to_le_bytes());
            }
            out
        };
        // A quiet half second of 440 Hz.
        let quiet: Vec<i16> = (0..24_000).map(|i| ((i as f32 * 440.0 / 48_000.0 * std::f32::consts::TAU).sin() * 3000.0) as i16).collect();
        let sound = prepare_own(wav(&quiet)).expect("a sound");
        let rms = (sound[..2400].iter().map(|s| (*s as f32 / 32768.0).powi(2)).sum::<f32>() / 2400.0).sqrt();
        assert!((20.0 * rms.log10() + 16.0).abs() < 0.5, "{} dBFS", 20.0 * rms.log10());
        assert!(sound.last().unwrap().abs() < 50, "fades out");

        assert_eq!(prepare_own(wav(&vec![1000i16; 48_000 * 6])), Err(CustomError::TooLong));
        assert_eq!(prepare_own(wav(&[0i16; 4800])), Err(CustomError::Unreadable));
        assert_eq!(prepare_own(b"not audio".to_vec()), Err(CustomError::Unreadable));
        assert_eq!(prepare_own(vec![0u8; OWN_MAX_BYTES as usize + 1]), Err(CustomError::TooBig));
    }

    #[test]
    fn clips_are_resampled_to_the_speaker() {
        let clip = vec![16384i16; 4800];
        let out = resample(&clip, 48_000, 44_100);
        assert_eq!(out.len(), 4410);
        assert!(out.iter().all(|s| (s - 0.5).abs() < 1e-3));
        assert_eq!(resample(&clip, 48_000, 48_000).len(), 4800);
        assert!(resample(&[], 48_000, 44_100).is_empty());
    }

    /// Plays a few sounds on the default speaker (run by hand: `--ignored`).
    #[test]
    #[ignore]
    fn plays_on_the_speaker() {
        let player = CuePlayer::default();
        for e in [SoundEvent::PersonJoin, SoundEvent::Message, SoundEvent::Mention, SoundEvent::Mute] {
            let (id, _) = pack_sound(DEFAULT_PACK, e);
            player.play_clip(builtin_samples(id).unwrap(), None, 1.0);
            std::thread::sleep(Duration::from_millis(900));
        }
    }
}
