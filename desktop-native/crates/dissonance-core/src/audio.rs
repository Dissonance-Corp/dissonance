//! Our own voice audio pipeline (replaces LiveKit's `PlatformAudio`), so
//! processing, levels and devices are ours to control.
//!
//! ```text
//!  mic ─cpal─▶ capture ring ─┐            ┌─▶ NativeAudioSource ─▶ LiveKit
//!                            ▼            │
//!                   DSP thread (10 ms clock, owns the WebRTC APM):
//!                   gain → APM process_stream (AEC/NS/AGC/HPF) → meter
//!                            ▲
//!  remote tracks ─▶ Mixer ───┴─ per-user volume, mix ─▶ APM reverse (echo
//!                                reference) ─▶ render ring ─cpal─▶ speaker
//! ```
//!
//! Internal format: 48 kHz mono i16 in 10 ms chunks (what both the APM and
//! LiveKit want). cpal callbacks only convert formats/rates and move samples
//! through the rings; the APM is not `Send`, so exactly one thread owns it.
//! cpal streams aren't `Send` on every OS either, so they live on an IO
//! thread that is restarted when devices change.

use crate::config::AudioConfig;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_source::AudioSourceOptions;
use livekit::webrtc::audio_stream::native::NativeAudioStream;
use livekit::webrtc::native::apm::AudioProcessingModule;
use livekit::webrtc::prelude::RtcAudioTrack;
use parking_lot::Mutex;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const RATE: u32 = 48_000;
/// Samples per 10 ms chunk at `RATE` mono.
pub const CHUNK: usize = (RATE / 100) as usize;

/// Device-side buffer we ask cpal for (frames ≈ 10 ms); small buffers keep
/// both latency and the echo path short.
const DEVICE_BUFFER_MS: u32 = 10;
/// Remote voices start playing once this much is buffered (jitter cushion).
const PRIME_SAMPLES: usize = CHUNK * 2;
/// Per-voice cap; beyond it (clock drift, stalls) we drop down to the floor.
const VOICE_MAX: usize = CHUNK * 20;
const VOICE_FLOOR: usize = CHUNK * 4;
/// Capture/render ring caps.
const RING_MAX: usize = CHUNK * 10;

// ---------------------------------------------------------------------------
// f32 in atomics (levels, gains)
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub fn new(v: f32) -> Self {
        Self(AtomicU32::new(v.to_bits()))
    }
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Ordering::Relaxed)
    }
}

// ---------------------------------------------------------------------------
// Devices
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    /// Persistable cpal id (`host:id`).
    pub id: String,
    pub name: String,
}

/// (inputs, outputs). Blocking; call from the UI when a picker opens.
pub fn list_devices() -> (Vec<AudioDevice>, Vec<AudioDevice>) {
    let host = cpal::default_host();
    let collect = |devs: Result<_, cpal::Error>| -> Vec<AudioDevice> {
        let devs: Box<dyn Iterator<Item = cpal::Device>> = match devs {
            Ok(d) => d,
            Err(e) => {
                tracing::warn!("audio device enumeration failed: {e}");
                return Vec::new();
            }
        };
        devs.filter_map(|d| {
            let id = d.id().ok()?.to_string();
            let name = d.description().map(|x| x.name().to_string()).unwrap_or_else(|_| id.clone());
            Some(AudioDevice { id, name })
        })
        .collect()
    };
    let mut inputs = collect(host.input_devices().map(|d| Box::new(d) as Box<dyn Iterator<Item = _>>));
    // Pulse/PipeWire expose every output's loopback as a source; not mics.
    inputs.retain(|d| !d.id.ends_with(".monitor"));
    let outputs = collect(host.output_devices().map(|d| Box::new(d) as Box<dyn Iterator<Item = _>>));
    (inputs, outputs)
}

pub(crate) fn find_device(host: &cpal::Host, id: Option<&str>, input: bool) -> Option<cpal::Device> {
    if let Some(id) = id {
        match id.parse::<cpal::DeviceId>() {
            Ok(did) => match host.device_by_id(&did) {
                Some(d) => return Some(d),
                None => tracing::warn!("audio device {id} is gone; using the default"),
            },
            Err(e) => tracing::warn!("bad audio device id {id}: {e:?}"),
        }
    }
    if input {
        host.default_input_device()
    } else {
        host.default_output_device()
    }
}

/// Default format of the device, at 48 kHz when it supports it, with a
/// ~10 ms buffer when the device allows one.
pub(crate) fn pick_config(dev: &cpal::Device, input: bool) -> anyhow::Result<(cpal::StreamConfig, SampleFormat)> {
    let def = if input { dev.default_input_config()? } else { dev.default_output_config()? };
    let ranges: Vec<cpal::SupportedStreamConfigRange> = if input {
        dev.supported_input_configs()?.collect()
    } else {
        dev.supported_output_configs()?.collect()
    };
    let chosen = ranges
        .into_iter()
        .filter(|r| r.channels() == def.channels() && r.sample_format() == def.sample_format())
        .find_map(|r| r.try_with_sample_rate(RATE))
        .unwrap_or(def);
    let mut cfg = chosen.config();
    let want = chosen.sample_rate() * DEVICE_BUFFER_MS / 1000;
    if let cpal::SupportedBufferSize::Range { min, max } = chosen.buffer_size() {
        if (*min..=*max).contains(&want) {
            cfg.buffer_size = cpal::BufferSize::Fixed(want);
        }
    }
    Ok((cfg, chosen.sample_format()))
}

// ---------------------------------------------------------------------------
// Resampling (mono f32, linear; only used when a device can't do 48 kHz)
// ---------------------------------------------------------------------------

pub struct Resampler {
    /// Input samples advanced per output sample.
    step: f64,
    pos: f64,
    prev: f32,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        Self { step: from as f64 / to as f64, pos: 1.0, prev: 0.0 }
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if input.is_empty() {
            return;
        }
        if self.step == 1.0 {
            out.extend_from_slice(input);
            return;
        }
        // Virtual sequence: s[0] = prev, s[k] = input[k-1].
        let n = input.len() as f64;
        while self.pos < n {
            let i = self.pos.floor() as usize;
            let frac = (self.pos - i as f64) as f32;
            let a = if i == 0 { self.prev } else { input[i - 1] };
            let b = input[i];
            out.push(a + (b - a) * frac);
            self.pos += self.step;
        }
        self.pos -= n;
        self.prev = input[input.len() - 1];
    }
}

pub(crate) fn to_i16(x: f32) -> i16 {
    (x.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
}

// ---------------------------------------------------------------------------
// Mixer (remote voices → one 48 kHz mono stream)
// ---------------------------------------------------------------------------

struct VoiceBuf {
    user_id: String,
    buf: VecDeque<i16>,
    primed: bool,
}

/// A whole sound played once (soundboard), mixed on top of the voices.
struct Clip {
    samples: Arc<Vec<i16>>,
    pos: usize,
    gain: f32,
}

/// Sounds playing at once; more are dropped so a spam can't stack into noise.
const MAX_CLIPS: usize = 4;

/// Whose live is on the stage (the big picture): with two or more lives playing, only its
/// sound is heard. Set by the call screen every frame (`focus_live`).
static LIVE_FOCUS: std::sync::LazyLock<Mutex<Option<String>>> = std::sync::LazyLock::new(Default::default);

/// The live in focus (a user id), or `None` to keep the one heard last.
pub fn focus_live(user_id: Option<&str>) {
    let Some(user_id) = user_id else { return };
    let key = crate::config::stream_key(user_id);
    let mut focus = LIVE_FOCUS.lock();
    if focus.as_deref() != Some(key.as_str()) {
        *focus = Some(key);
    }
}

/// The one live heard among the mixer's `keys`: with two or more lives playing and `focus`
/// among them, `focus` (every other live goes quiet). One live, or a focus that isn't
/// playing: `None`, and every live plays.
fn only_live(keys: &[&str], focus: Option<&str>) -> Option<String> {
    let prefix = crate::config::stream_key("");
    let lives = keys.iter().filter(|k| k.starts_with(&prefix)).count();
    focus.filter(|f| lives >= 2 && f.starts_with(&prefix) && keys.contains(f)).map(str::to_string)
}

#[derive(Default)]
pub struct Mixer {
    voices: Mutex<HashMap<String, VoiceBuf>>,
    volumes: Mutex<HashMap<String, f32>>,
    clips: Mutex<Vec<Clip>>,
}

impl Mixer {
    pub fn push(&self, key: &str, user_id: &str, samples: &[i16]) {
        let mut voices = self.voices.lock();
        let v = voices.entry(key.to_string()).or_insert_with(|| VoiceBuf {
            user_id: user_id.to_string(),
            buf: VecDeque::with_capacity(VOICE_MAX),
            primed: false,
        });
        v.buf.extend(samples);
        if v.buf.len() > VOICE_MAX {
            let excess = v.buf.len() - VOICE_FLOOR;
            v.buf.drain(..excess);
        }
    }

    pub fn remove(&self, key: &str) {
        self.voices.lock().remove(key);
    }

    pub fn clear(&self) {
        self.voices.lock().clear();
        self.clips.lock().clear();
    }

    /// Plays a decoded sound once at `gain`. False when too many already play.
    pub fn play_clip(&self, samples: Arc<Vec<i16>>, gain: f32) -> bool {
        let mut clips = self.clips.lock();
        if clips.len() >= MAX_CLIPS {
            return false;
        }
        clips.push(Clip { samples, pos: 0, gain });
        true
    }

    /// Silences every sound that is playing (deafen, leaving the call).
    pub fn stop_clips(&self) {
        self.clips.lock().clear();
    }

    pub fn set_volumes(&self, v: HashMap<String, f32>) {
        *self.volumes.lock() = v;
    }

    /// Mixes `out.len()` samples (silence where nobody talks).
    pub fn pull(&self, out: &mut [i16]) {
        let mut acc = vec![0f32; out.len()];
        let volumes = self.volumes.lock().clone();
        let mut voices = self.voices.lock();
        let only = {
            let focus = LIVE_FOCUS.lock().clone();
            let keys: Vec<&str> = voices.values().map(|v| v.user_id.as_str()).collect();
            only_live(&keys, focus.as_deref())
        };
        let live_prefix = crate::config::stream_key("");
        for v in voices.values_mut() {
            if !v.primed {
                if v.buf.len() < PRIME_SAMPLES {
                    continue;
                }
                v.primed = true;
            }
            let quiet = only.as_deref().is_some_and(|k| v.user_id.starts_with(&live_prefix) && v.user_id != k);
            let gain = if quiet { 0.0 } else { volumes.get(&v.user_id).copied().unwrap_or(1.0) };
            let n = out.len().min(v.buf.len());
            for (a, s) in acc.iter_mut().zip(v.buf.drain(..n)) {
                *a += s as f32 * gain;
            }
            if v.buf.is_empty() {
                v.primed = false; // underrun: re-cushion before resuming
            }
        }
        drop(voices);
        let mut clips = self.clips.lock();
        for c in clips.iter_mut() {
            let n = out.len().min(c.samples.len() - c.pos);
            for (a, &s) in acc.iter_mut().zip(&c.samples[c.pos..c.pos + n]) {
                *a += s as f32 * c.gain;
            }
            c.pos += n;
        }
        clips.retain(|c| c.pos < c.samples.len());
        drop(clips);
        for (o, a) in out.iter_mut().zip(acc) {
            *o = a.clamp(i16::MIN as f32, i16::MAX as f32) as i16;
        }
    }
}

// ---------------------------------------------------------------------------
// Shared state between UI/actor, DSP thread and device callbacks
// ---------------------------------------------------------------------------

/// Live-tunable knobs; the DSP thread reads them every 10 ms.
struct Knobs {
    input_gain: AtomicF32,
    output_volume: AtomicF32,
    deafened: AtomicBool,
    /// (aec, ns, agc) packed as bits; a change rebuilds the APM.
    processing: AtomicU32,
    /// AI noise suppression (RNNoise) after the APM.
    ai_denoise: AtomicBool,
    /// Noise gate: automatic threshold?
    gate_auto: AtomicBool,
    /// Manual gate threshold in dBFS (-100 = never cut).
    gate_threshold: AtomicF32,
    /// The mic sends sound only while the push-to-talk key is held.
    push_to_talk: AtomicBool,
    /// Muted or deafened: what goes out is silence, whatever LiveKit's own mute does (the
    /// web disables its outgoing track the same way). The meter still moves.
    mic_closed: AtomicBool,
}

fn pack_processing(c: &AudioConfig) -> u32 {
    // WebRTC's suppressor only in Standard mode: AI mode replaces it.
    let ns = c.noise_mode() == crate::config::NoiseMode::Standard;
    (c.echo_cancellation as u32) | (ns as u32) << 1 | (c.auto_gain_control as u32) << 2
}

pub struct Shared {
    pub mixer: Mixer,
    knobs: Knobs,
    capture: Mutex<VecDeque<i16>>,
    render: Mutex<VecDeque<i16>>,
    /// Post-processing mic level, 0..1 (≈ dBFS mapped from -60..0).
    level: Arc<AtomicF32>,
    /// Level of what we play (post volume/deafen), same scale.
    pub output_level: AtomicF32,
    /// Counters for tests/diagnostics.
    pub captured_chunks: AtomicU64,
    pub rendered_chunks: AtomicU64,
}

/// RMS → 0..1 on a -60..0 dBFS scale.
fn meter(chunk: &[i16]) -> f32 {
    let sum: f64 = chunk.iter().map(|&s| (s as f64) * (s as f64)).sum();
    let rms = (sum / chunk.len().max(1) as f64).sqrt() / i16::MAX as f64;
    if rms <= 1e-6 {
        return 0.0;
    }
    let db = 20.0 * rms.log10();
    ((db + 60.0) / 60.0).clamp(0.0, 1.0) as f32
}

// ---------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------

/// The running pipeline; drop (or `stop`) to tear it down.
pub struct AudioEngine {
    pub shared: Arc<Shared>,
    /// What we publish to LiveKit as the mic.
    pub source: NativeAudioSource,
    cfg: AudioConfig,
    mic: bool,
    stop: Arc<AtomicBool>,
    dsp: Option<std::thread::JoinHandle<()>>,
    io: Option<IoThread>,
    feeder: tokio::task::JoinHandle<()>,
}

struct IoThread {
    stop: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<()>,
}

impl IoThread {
    fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.thread.join();
    }
}

impl AudioEngine {
    /// Starts devices + DSP. `mic` false = listen-only (no input device).
    /// Must be called within a tokio runtime (spawns the LiveKit feeder).
    pub fn start(cfg: &AudioConfig, mic: bool, level: Arc<AtomicF32>) -> anyhow::Result<Self> {
        let shared = Arc::new(Shared {
            mixer: Mixer::default(),
            knobs: Knobs {
                input_gain: AtomicF32::new(cfg.input_gain),
                output_volume: AtomicF32::new(cfg.output_volume),
                deafened: AtomicBool::new(false),
                processing: AtomicU32::new(pack_processing(cfg)),
                ai_denoise: AtomicBool::new(cfg.noise_mode() == crate::config::NoiseMode::Ai),
                gate_auto: AtomicBool::new(cfg.auto_sensitivity),
                gate_threshold: AtomicF32::new(cfg.sensitivity_db),
                push_to_talk: AtomicBool::new(cfg.push_to_talk()),
                mic_closed: AtomicBool::new(false),
            },
            capture: Mutex::new(VecDeque::with_capacity(RING_MAX)),
            render: Mutex::new(VecDeque::with_capacity(RING_MAX)),
            level,
            output_level: AtomicF32::new(0.0),
            captured_chunks: AtomicU64::new(0),
            rendered_chunks: AtomicU64::new(0),
        });
        shared.mixer.set_volumes(cfg.mixer_volumes());

        // We process ourselves: WebRTC's own source-side processing off.
        let opts = AudioSourceOptions {
            echo_cancellation: false,
            noise_suppression: false,
            auto_gain_control: false,
        };
        let source = NativeAudioSource::new(opts, RATE, 1, 50);

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Vec<i16>>();
        let feeder = {
            let source = source.clone();
            tokio::spawn(async move {
                while let Some(chunk) = rx.recv().await {
                    let frame = AudioFrame {
                        data: chunk.into(),
                        sample_rate: RATE,
                        num_channels: 1,
                        samples_per_channel: CHUNK as u32,
                    };
                    if let Err(e) = source.capture_frame(&frame).await {
                        tracing::debug!("mic frame rejected: {e:?}");
                    }
                }
            })
        };

        let io = start_io(shared.clone(), cfg, mic)?;
        let stop = Arc::new(AtomicBool::new(false));
        let dsp = {
            let (shared, stop) = (shared.clone(), stop.clone());
            std::thread::Builder::new()
                .name("voice-dsp".into())
                .spawn(move || dsp_loop(shared, stop, tx, mic))?
        };

        Ok(Self { shared, source, cfg: cfg.clone(), mic, stop, dsp: Some(dsp), io: Some(io), feeder })
    }

    /// Applies changed settings; devices restart only if they changed.
    pub fn apply(&mut self, cfg: &AudioConfig) {
        let k = &self.shared.knobs;
        k.input_gain.set(cfg.input_gain);
        k.output_volume.set(cfg.output_volume);
        k.processing.store(pack_processing(cfg), Ordering::Relaxed);
        k.ai_denoise.store(cfg.noise_mode() == crate::config::NoiseMode::Ai, Ordering::Relaxed);
        k.gate_auto.store(cfg.auto_sensitivity, Ordering::Relaxed);
        k.gate_threshold.set(cfg.sensitivity_db);
        k.push_to_talk.store(cfg.push_to_talk(), Ordering::Relaxed);
        self.shared.mixer.set_volumes(cfg.mixer_volumes());
        let devices_changed = cfg.input_device != self.cfg.input_device
            || cfg.output_device != self.cfg.output_device;
        self.cfg = cfg.clone();
        if devices_changed {
            if let Some(io) = self.io.take() {
                io.stop();
            }
            match start_io(self.shared.clone(), cfg, self.mic) {
                Ok(io) => self.io = Some(io),
                Err(e) => tracing::warn!("audio device switch failed: {e}"),
            }
        }
    }

    /// Current mic level 0..1 (post-processing).
    pub fn input_level(&self) -> f32 {
        self.shared.level.get()
    }

    pub fn set_deafened(&self, deafened: bool) {
        self.shared.knobs.deafened.store(deafened, Ordering::Relaxed);
    }

    /// Muted (or deafened): the mic sends silence from the next 10 ms on.
    pub fn set_mic_closed(&self, closed: bool) {
        self.shared.knobs.mic_closed.store(closed, Ordering::Relaxed);
    }

    pub fn mic_closed(&self) -> bool {
        self.shared.knobs.mic_closed.load(Ordering::Relaxed)
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.dsp.take() {
            let _ = t.join();
        }
        if let Some(io) = self.io.take() {
            io.stop();
        }
        self.feeder.abort();
        self.shared.mixer.clear();
        self.shared.level.set(0.0);
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Pumps one remote audio track into the mixer until aborted / ended.
/// `user_id` picks its volume: the user id for a voice, `config::stream_key`
/// for a live's sound.
pub fn spawn_remote_audio(
    shared: Arc<Shared>,
    track: RtcAudioTrack,
    key: String,
    user_id: String,
) -> tokio::task::JoinHandle<()> {
    use futures_util::StreamExt;
    tokio::spawn(async move {
        let mut stream = NativeAudioStream::new(track, RATE as i32, 1);
        while let Some(frame) = stream.next().await {
            shared.mixer.push(&key, &user_id, &frame.data);
        }
        shared.mixer.remove(&key);
    })
}

// ---------------------------------------------------------------------------
// Noise gate ("input sensitivity")
// ---------------------------------------------------------------------------

/// Port of the web client's gate (`frontend/src/lib/noiseGate.ts`,
/// `processGateBlock`): below the threshold the mic sends silence, so
/// keyboard, fan and room noise between sentences never reach the call.
/// Opening needs ~40 ms of sound — a voice lasts that long, a key click
/// (10–20 ms) does not — and the audio leaves delayed by those 40 ms so the
/// first syllable is not lost. In automatic mode the threshold rides ~15 dB
/// above the estimated background noise.
pub struct NoiseGate {
    /// Level envelope in dBFS: rises at once, falls smoothly.
    env: f32,
    /// Estimated background noise in dBFS (automatic mode).
    floor: f32,
    open: bool,
    /// Clock time (s) until which the gate stays open after the last loud block.
    hold_until: f64,
    /// Current gain, ramped toward 0 or 1 sample by sample.
    gain: f32,
    /// Seconds of roughly continuous sound above the threshold.
    loud_for: f32,
    /// Ring buffer delaying the audio by the time needed to decide to open.
    delay: Vec<i16>,
    delay_pos: usize,
    /// Running clock in seconds, advanced by each processed chunk.
    now: f64,
}

/// Sound must last this long to open the gate (and the audio is delayed by it).
const GATE_OPEN_AFTER: f32 = 0.04;

impl Default for NoiseGate {
    fn default() -> Self {
        Self {
            env: -100.0,
            floor: -60.0,
            open: false,
            hold_until: 0.0,
            gain: 0.0,
            loud_for: 0.0,
            delay: vec![0; (GATE_OPEN_AFTER * RATE as f32) as usize],
            delay_pos: 0,
            now: 0.0,
        }
    }
}

impl NoiseGate {
    /// Gates one mono chunk in place; returns the threshold used (dBFS).
    pub fn process(&mut self, chunk: &mut [i16], auto: bool, threshold_db: f32) -> f32 {
        let sum: f64 = chunk.iter().map(|&s| (s as f64 / i16::MAX as f64).powi(2)).sum();
        let db = if chunk.is_empty() {
            -100.0
        } else {
            (20.0 * ((sum / chunk.len() as f64).sqrt() + 1e-10).log10()) as f32
        };

        self.env = if db > self.env { db } else { self.env + (db - self.env) * 0.2 };
        if auto {
            // Follows quiet moments quickly and rises very slowly while someone talks.
            self.floor += (self.env - self.floor) * if self.env < self.floor { 0.1 } else { 0.0005 };
        }
        let threshold = if auto { (self.floor + 15.0).clamp(-70.0, -30.0) } else { threshold_db };

        let block_seconds = chunk.len() as f32 / RATE as f32;
        self.loud_for = if db >= threshold {
            self.loud_for + block_seconds
        } else {
            (self.loud_for - 2.0 * block_seconds).max(0.0)
        };

        // -100 dB means "never cut".
        if threshold <= -100.0 || self.loud_for >= GATE_OPEN_AFTER || (self.open && self.env >= threshold) {
            self.open = true;
            self.hold_until = self.now + 0.3;
        } else if self.now >= self.hold_until {
            self.open = false;
        }

        // ~5 ms to open, ~80 ms to close (no click).
        let target: f32 = if self.open { 1.0 } else { 0.0 };
        let step = if self.open { 1.0 / (0.005 * RATE as f32) } else { 1.0 / (0.08 * RATE as f32) };
        for s in chunk.iter_mut() {
            self.gain = if self.gain < target { (self.gain + step).min(target) } else { (self.gain - step).max(target) };
            let delayed = self.delay[self.delay_pos];
            self.delay[self.delay_pos] = *s;
            self.delay_pos = (self.delay_pos + 1) % self.delay.len();
            *s = (delayed as f32 * self.gain) as i16;
        }
        self.now += block_seconds as f64;
        threshold
    }
}

// ---------------------------------------------------------------------------
// AI noise suppression
// ---------------------------------------------------------------------------

/// AI noise suppression: GTCRN (`gtcrn.rs`, the web's model), then RNNoise.
/// GTCRN removes keyboard and mouse clicks, even while you talk, which
/// RNNoise only softens; RNNoise after it keeps steady noise (fans, hum) as
/// low as RNNoise alone did, where GTCRN alone is much weaker. Measured on
/// synthetic signals: clicks −54 dB, pink noise −52 dB, brown −37 dB, voice
/// kept 98%. GTCRN adds ~35 ms of delay and ~2.5% of a core; RNNoise adds
/// no delay. If GTCRN can't start, RNNoise runs alone (as the web falls
/// back). Built on first use and dropped when switched off, so a later
/// switch-on starts without stale state.
#[derive(Default)]
pub struct AiDenoise {
    gtcrn: Option<crate::gtcrn::GtcrnStream>,
    /// GTCRN failed to start once: use RNNoise from then on.
    gtcrn_failed: bool,
    rnnoise: Option<Box<nnnoiseless::DenoiseState<'static>>>,
    input: Vec<f32>,
    output: Vec<f32>,
}

impl AiDenoise {
    pub fn process(&mut self, chunk: &mut [i16], on: bool) {
        if !on {
            self.gtcrn = None;
            self.rnnoise = None;
            return;
        }
        if self.gtcrn.is_none() && !self.gtcrn_failed {
            self.gtcrn = crate::gtcrn::GtcrnStream::new();
            match &self.gtcrn {
                Some(_) => tracing::info!("AI noise suppression: GTCRN"),
                None => {
                    self.gtcrn_failed = true;
                    tracing::warn!("AI noise suppression: GTCRN unavailable, falling back to RNNoise");
                }
            }
        }
        if let Some(g) = self.gtcrn.as_mut() {
            g.process(chunk);
        }
        self.rnnoise(chunk);
    }

    fn rnnoise(&mut self, chunk: &mut [i16]) {
        if chunk.len() != nnnoiseless::DenoiseState::FRAME_SIZE {
            return; // never happens at 48 kHz / 10 ms; don't garble if it does
        }
        let fresh = self.rnnoise.is_none();
        let st = self.rnnoise.get_or_insert_with(nnnoiseless::DenoiseState::new);
        // RNNoise wants floats on the 16-bit scale.
        self.input.clear();
        self.input.extend(chunk.iter().map(|&s| s as f32));
        self.output.resize(chunk.len(), 0.0);
        st.process_frame(&mut self.output, &self.input);
        if fresh {
            // The very first frame carries fade-in artifacts.
            chunk.fill(0);
            return;
        }
        for (s, &o) in chunk.iter_mut().zip(&self.output) {
            *s = o.clamp(i16::MIN as f32, i16::MAX as f32) as i16;
        }
    }
}

// ---------------------------------------------------------------------------
// DSP thread
// ---------------------------------------------------------------------------

fn build_apm(bits: u32) -> AudioProcessingModule {
    let (aec, ns, agc) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
    tracing::info!("voice processing: echo_cancel={aec} noise_suppress={ns} auto_gain={agc}");
    // High-pass is always on: it only removes rumble/DC below ~80 Hz.
    AudioProcessingModule::new(aec, agc, true, ns)
}

fn dsp_loop(
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    out: tokio::sync::mpsc::UnboundedSender<Vec<i16>>,
    mic: bool,
) {
    let mut bits = shared.knobs.processing.load(Ordering::Relaxed);
    let mut apm = build_apm(bits);
    let mut gate = NoiseGate::default();
    let mut gate_was_on = false;
    // Push-to-talk: how open the mic was at the end of the last chunk (0..1).
    let mut talk_gain = 0.0f32;
    let mut denoise = AiDenoise::default();
    let tick = Duration::from_millis(10);
    let mut next = Instant::now();
    let mut render = vec![0i16; CHUNK];
    let mut reverse = vec![0i16; CHUNK];

    while !stop.load(Ordering::Relaxed) {
        let now_bits = shared.knobs.processing.load(Ordering::Relaxed);
        if now_bits != bits {
            bits = now_bits;
            apm = build_apm(bits);
        }
        let deafened = shared.knobs.deafened.load(Ordering::Relaxed);

        // ---- render: mix → echo reference → speaker ring -------------------
        shared.mixer.pull(&mut render);
        // A clip of the live on the stage keeps the call as it sounds (before my volume or deafen).
        crate::replay::feed_call(&render);
        if deafened {
            render.fill(0);
        } else {
            let vol = shared.knobs.output_volume.get();
            if (vol - 1.0).abs() > f32::EPSILON {
                for s in render.iter_mut() {
                    *s = (*s as f32 * vol).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
                }
            }
        }
        shared.output_level.set(meter(&render));
        reverse.copy_from_slice(&render);
        let _ = apm.process_reverse_stream(&mut reverse, RATE as i32, 1);
        let render_backlog = {
            let mut ring = shared.render.lock();
            ring.extend(render.iter().copied());
            if ring.len() > RING_MAX {
                let excess = ring.len() - RING_MAX / 2;
                ring.drain(..excess);
            }
            ring.len()
        };
        shared.rendered_chunks.fetch_add(1, Ordering::Relaxed);

        // ---- capture: ring → gain → APM → LiveKit --------------------------
        if mic {
            loop {
                let (chunk, capture_backlog) = {
                    let mut ring = shared.capture.lock();
                    if ring.len() > RING_MAX {
                        let excess = ring.len() - CHUNK * 2;
                        ring.drain(..excess); // stalled: catch up, don't lag
                    }
                    if ring.len() < CHUNK {
                        break;
                    }
                    let c: Vec<i16> = ring.drain(..CHUNK).collect();
                    (c, ring.len())
                };
                let mut chunk = chunk;
                let gain = shared.knobs.input_gain.get();
                if (gain - 1.0).abs() > f32::EPSILON {
                    for s in chunk.iter_mut() {
                        *s = (*s as f32 * gain).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
                    }
                }
                // Echo path ≈ queued render + device buffers + queued capture.
                let delay_ms = (render_backlog + capture_backlog) as i32 * 1000 / RATE as i32
                    + 2 * DEVICE_BUFFER_MS as i32;
                let _ = apm.set_stream_delay_ms(delay_ms);
                if let Err(e) = apm.process_stream(&mut chunk, RATE as i32, 1) {
                    tracing::debug!("apm: {e:?}");
                }
                denoise.process(&mut chunk, shared.knobs.ai_denoise.load(Ordering::Relaxed));
                // The meter reads the cleaned voice *before* the gate, so it
                // keeps moving (and the threshold can be tuned) while closed.
                shared.level.set(meter(&chunk));
                let gate_auto = shared.knobs.gate_auto.load(Ordering::Relaxed);
                let gate_threshold = shared.knobs.gate_threshold.get();
                if shared.knobs.push_to_talk.load(Ordering::Relaxed) {
                    // The key is the gate: silence unless it is held
                    // (`crate::keys`), whatever the sensitivity says.
                    let open = if crate::keys::talking() { 1.0 } else { 0.0 };
                    fade(&mut chunk, talk_gain, open);
                    talk_gain = open;
                    if gate_was_on {
                        gate = NoiseGate::default();
                        gate_was_on = false;
                    }
                } else if gate_auto || gate_threshold > -100.0 {
                    talk_gain = 0.0;
                    gate.process(&mut chunk, gate_auto, gate_threshold);
                    gate_was_on = true;
                } else if gate_was_on {
                    // Off: bypass entirely so the 40 ms decision delay isn't
                    // paid, and start clean if it comes back.
                    gate = NoiseGate::default();
                    gate_was_on = false;
                }
                silence_if_closed(&mut chunk, shared.knobs.mic_closed.load(Ordering::Relaxed));
                shared.captured_chunks.fetch_add(1, Ordering::Relaxed);
                crate::replay::feed_mic(&chunk);
                if out.send(chunk).is_err() {
                    return;
                }
            }
        }

        next += tick;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else if now - next > tick * 5 {
            next = now; // badly behind (suspend?): resync instead of bursting
        }
    }
}

/// A closed mic (muted, deafened) sends silence: nothing of the voice leaves the computer.
fn silence_if_closed(chunk: &mut [i16], closed: bool) {
    if closed {
        chunk.fill(0);
    }
}

/// Scales `chunk` by a gain going evenly from `from` to `to` (0..1) across
/// it: opening and closing the mic over one chunk (10 ms) makes no click.
fn fade(chunk: &mut [i16], from: f32, to: f32) {
    if from == 1.0 && to == 1.0 {
        return;
    }
    if from == 0.0 && to == 0.0 {
        chunk.fill(0);
        return;
    }
    let n = chunk.len().max(1) as f32;
    for (i, s) in chunk.iter_mut().enumerate() {
        let gain = from + (to - from) * (i as f32 + 1.0) / n;
        *s = (*s as f32 * gain) as i16;
    }
}

// ---------------------------------------------------------------------------
// Device IO thread
// ---------------------------------------------------------------------------

fn start_io(shared: Arc<Shared>, cfg: &AudioConfig, mic: bool) -> anyhow::Result<IoThread> {
    let stop = Arc::new(AtomicBool::new(false));
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<anyhow::Result<()>>();
    let thread = {
        let stop = stop.clone();
        let input_id = cfg.input_device.clone();
        let output_id = cfg.output_device.clone();
        std::thread::Builder::new().name("voice-io".into()).spawn(move || {
            let host = cpal::default_host();
            let mut streams = Vec::new();

            match find_device(&host, output_id.as_deref(), false)
                .ok_or_else(|| anyhow::anyhow!("no audio output device"))
                .and_then(|d| build_output(&d, shared.clone()))
            {
                Ok(s) => streams.push(s),
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            }
            if mic {
                match find_device(&host, input_id.as_deref(), true)
                    .ok_or_else(|| anyhow::anyhow!("no microphone found"))
                    .and_then(|d| build_input(&d, shared.clone()))
                {
                    Ok(s) => streams.push(s),
                    // Speakers still work: join listen-only, tell the user.
                    Err(e) => tracing::warn!("microphone unavailable: {e}"),
                }
            }
            for s in &streams {
                if let Err(e) = s.play() {
                    tracing::warn!("audio stream failed to start: {e}");
                }
            }
            let _ = ready_tx.send(Ok(()));
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
            }
            drop(streams);
        })?
    };
    match ready_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(IoThread { stop, thread }),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            stop.store(true, Ordering::Relaxed);
            Err(anyhow::anyhow!("audio devices did not open in time"))
        }
    }
}

fn build_input(dev: &cpal::Device, shared: Arc<Shared>) -> anyhow::Result<cpal::Stream> {
    let (cfg, fmt) = pick_config(dev, true)?;
    tracing::info!(
        "mic: {} @ {} Hz × {} ch {:?} {:?}",
        dev.description().map(|d| d.name().to_string()).unwrap_or_default(),
        cfg.sample_rate,
        cfg.channels,
        fmt,
        cfg.buffer_size
    );
    match fmt {
        SampleFormat::F32 => input_stream::<f32>(dev, cfg, shared),
        SampleFormat::I16 => input_stream::<i16>(dev, cfg, shared),
        SampleFormat::I32 => input_stream::<i32>(dev, cfg, shared),
        SampleFormat::U16 => input_stream::<u16>(dev, cfg, shared),
        other => anyhow::bail!("unsupported mic sample format {other:?}"),
    }
}

fn input_stream<T>(dev: &cpal::Device, cfg: cpal::StreamConfig, shared: Arc<Shared>) -> anyhow::Result<cpal::Stream>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let ch = cfg.channels.max(1) as usize;
    let mut rs = Resampler::new(cfg.sample_rate, RATE);
    let mut mono: Vec<f32> = Vec::with_capacity(4096);
    let mut resampled: Vec<f32> = Vec::with_capacity(4096);
    let stream = dev.build_input_stream::<T, _, _>(
        cfg,
        move |data: &[T], _| {
            mono.clear();
            for frame in data.chunks(ch) {
                let sum: f32 = frame.iter().map(|&s| f32::from_sample_(s)).sum();
                mono.push(sum / ch as f32);
            }
            resampled.clear();
            rs.process(&mono, &mut resampled);
            let mut ring = shared.capture.lock();
            ring.extend(resampled.iter().map(|&x| to_i16(x)));
        },
        |e| tracing::warn!("mic stream error: {e}"),
        None,
    )?;
    Ok(stream)
}

fn build_output(dev: &cpal::Device, shared: Arc<Shared>) -> anyhow::Result<cpal::Stream> {
    let (cfg, fmt) = pick_config(dev, false)?;
    tracing::info!(
        "speaker: {} @ {} Hz × {} ch {:?} {:?}",
        dev.description().map(|d| d.name().to_string()).unwrap_or_default(),
        cfg.sample_rate,
        cfg.channels,
        fmt,
        cfg.buffer_size
    );
    match fmt {
        SampleFormat::F32 => output_stream::<f32>(dev, cfg, shared),
        SampleFormat::I16 => output_stream::<i16>(dev, cfg, shared),
        SampleFormat::I32 => output_stream::<i32>(dev, cfg, shared),
        SampleFormat::U16 => output_stream::<u16>(dev, cfg, shared),
        other => anyhow::bail!("unsupported speaker sample format {other:?}"),
    }
}

fn output_stream<T>(dev: &cpal::Device, cfg: cpal::StreamConfig, shared: Arc<Shared>) -> anyhow::Result<cpal::Stream>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let ch = cfg.channels.max(1) as usize;
    let mut rs = Resampler::new(RATE, cfg.sample_rate);
    // Device-rate mono samples ready to play.
    let mut pending: VecDeque<f32> = VecDeque::with_capacity(8192);
    let mut chunk: Vec<f32> = Vec::with_capacity(CHUNK);
    let mut converted: Vec<f32> = Vec::with_capacity(CHUNK * 2);
    let stream = dev.build_output_stream::<T, _, _>(
        cfg,
        move |data: &mut [T], _| {
            let frames = data.len() / ch;
            while pending.len() < frames {
                chunk.clear();
                {
                    let mut ring = shared.render.lock();
                    let n = ring.len().min(CHUNK);
                    chunk.extend(ring.drain(..n).map(|s| s as f32 / i16::MAX as f32));
                }
                if chunk.is_empty() {
                    break; // underrun: rest is silence
                }
                converted.clear();
                rs.process(&chunk, &mut converted);
                pending.extend(converted.iter().copied());
            }
            for frame in data.chunks_mut(ch) {
                let v = T::from_sample_(pending.pop_front().unwrap_or(0.0));
                frame.fill(v);
            }
        },
        |e| tracing::warn!("speaker stream error: {e}"),
        None,
    )?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampler_ratio_and_continuity() {
        let mut rs = Resampler::new(44_100, 48_000);
        let mut out = Vec::new();
        // 1 s of a ramp in 10 ms blocks.
        let input: Vec<f32> = (0..44_100).map(|i| i as f32 / 44_100.0).collect();
        for block in input.chunks(441) {
            rs.process(block, &mut out);
        }
        assert!((out.len() as i64 - 48_000).abs() <= 2, "{}", out.len());
        // Monotonic ramp stays monotonic across block boundaries.
        assert!(out.windows(2).all(|w| w[1] >= w[0] - 1e-6));
    }

    #[test]
    fn identity_resampler_passes_through() {
        let mut rs = Resampler::new(48_000, 48_000);
        let mut out = Vec::new();
        rs.process(&[0.1, 0.2], &mut out);
        assert_eq!(out, vec![0.1, 0.2]);
    }

    #[test]
    fn mixer_primes_applies_volume_and_mixes() {
        let m = Mixer::default();
        m.set_volumes(HashMap::from([("bob".to_string(), 0.5)]));
        let mut out = vec![0i16; CHUNK];
        m.push("a", "alice", &vec![1000; CHUNK]);
        m.pull(&mut out);
        assert!(out.iter().all(|&s| s == 0), "not primed yet → silence");
        m.push("a", "alice", &vec![1000; CHUNK]);
        m.push("b", "bob", &vec![1000; CHUNK * 2]);
        m.pull(&mut out);
        assert!(out.iter().all(|&s| s == 1500), "alice 1000 + bob 1000×0.5");
    }

    #[test]
    fn only_the_focused_live_is_heard_when_several_play() {
        let (ana, bia) = (crate::config::stream_key("ana"), crate::config::stream_key("bia"));
        let keys = ["carla", ana.as_str(), bia.as_str()];
        assert_eq!(only_live(&keys, Some(ana.as_str())).as_deref(), Some(ana.as_str()), "the live in focus alone");
        // No focus, or a focus that isn't playing: every live plays.
        assert_eq!(only_live(&keys, None), None);
        assert_eq!(only_live(&keys, Some(crate::config::stream_key("dani").as_str())), None);
        assert_eq!(only_live(&keys, Some("carla")), None, "a voice is never the focus");
        // A single live plays even when another one has the focus.
        assert_eq!(only_live(&["carla", bia.as_str()], Some(ana.as_str())), None);

        // In the mixer: the other live is silent, voices untouched.
        let m = Mixer::default();
        let mut out = vec![0i16; CHUNK];
        for _ in 0..2 {
            m.push("v", "carla", &vec![100; CHUNK]);
            m.push("a", &ana, &vec![1000; CHUNK]);
            m.push("b", &bia, &vec![10; CHUNK]);
        }
        *LIVE_FOCUS.lock() = Some(ana.clone());
        m.pull(&mut out);
        *LIVE_FOCUS.lock() = None;
        assert!(out.iter().all(|&s| s == 1100), "carla 100 + ana 1000, bia silent: {}", out[0]);
    }

    #[test]
    fn mixer_plays_clips_once_over_voices_and_caps_them() {
        let m = Mixer::default();
        let clip = Arc::new(vec![1000i16; CHUNK + CHUNK / 2]);
        assert!(m.play_clip(clip.clone(), 0.5));
        let mut out = vec![0i16; CHUNK];
        m.pull(&mut out);
        assert!(out.iter().all(|&s| s == 500), "clip at half gain, no priming delay");
        m.pull(&mut out);
        assert!(out[..CHUNK / 2].iter().all(|&s| s == 500) && out[CHUNK / 2..].iter().all(|&s| s == 0), "tail then silence");
        m.pull(&mut out);
        assert!(out.iter().all(|&s| s == 0), "finished clips are dropped");

        for _ in 0..MAX_CLIPS {
            assert!(m.play_clip(clip.clone(), 1.0));
        }
        assert!(!m.play_clip(clip.clone(), 1.0), "a fifth sound at once is refused");
        m.stop_clips();
        m.pull(&mut out);
        assert!(out.iter().all(|&s| s == 0));
    }

    /// Deterministic white noise (xorshift), roughly ±amp.
    fn noise_chunk(seed: &mut u32, amp: f32) -> Vec<i16> {
        (0..CHUNK)
            .map(|_| {
                *seed ^= *seed << 13;
                *seed ^= *seed >> 17;
                *seed ^= *seed << 5;
                ((*seed as f32 / u32::MAX as f32) * 2.0 - 1.0) as f32 * amp
            })
            .map(|x| x as i16)
            .collect()
    }

    /// Brown noise: white noise integrated with a slow leak.
    fn brown_chunk(seed: &mut u32, level: &mut f32) -> Vec<i16> {
        noise_chunk(seed, 60.0)
            .into_iter()
            .map(|w| {
                *level = (*level * 0.995 + w as f32).clamp(-30_000.0, 30_000.0);
                *level as i16
            })
            .collect()
    }

    fn energy(chunks: &[Vec<i16>]) -> f64 {
        chunks.iter().flatten().map(|&s| (s as f64).powi(2)).sum()
    }

    #[test]
    fn ai_denoise_removes_keyboard_clicks() {
        // GTCRN's job: RNNoise alone only takes ~3 dB off these.
        let input = crate::gtcrn::tests::clicks(4.0);
        let mut d = AiDenoise::default();
        let out: Vec<i16> = input.chunks_exact(CHUNK).flat_map(|c| {
            let mut c = c.to_vec();
            d.process(&mut c, true);
            c
        }).collect();
        let e = |x: &[i16]| x.iter().map(|&s| (s as f64).powi(2)).sum::<f64>();
        let db = 10.0 * (e(&out[24_000..]) / e(&input[24_000..out.len()])).log10();
        assert!(db < -30.0, "clicks only dropped {db:.1} dB");
    }

    #[test]
    fn ai_denoise_removes_steady_noise() {
        // Brown noise (integrated white noise: rumble, hum, AC). RNNoise was
        // trained on recorded noise and mistakes flat digital white noise for
        // speech, so that is not a fair test signal.
        let mut d = AiDenoise::default();
        let mut seed = 0x1234_5678;
        let mut level = 0.0f32;
        let (mut before, mut after) = (Vec::new(), Vec::new());
        for i in 0..200 {
            let input = brown_chunk(&mut seed, &mut level);
            let mut out = input.clone();
            d.process(&mut out, true);
            if i >= 100 {
                // Judge after it has settled.
                before.push(input);
                after.push(out);
            }
        }
        let db = 10.0 * (energy(&after) / energy(&before)).log10();
        assert!(db < -20.0, "brown noise only dropped {db:.1} dB");
    }

    #[test]
    fn ai_denoise_off_is_untouched_and_first_frame_is_muted() {
        let mut d = AiDenoise::default();
        let mut seed = 42;
        let input = noise_chunk(&mut seed, 3000.0);
        let mut out = input.clone();
        d.process(&mut out, false);
        assert_eq!(out, input, "off: bit-exact passthrough");
        d.process(&mut out, true);
        assert!(out.iter().all(|&s| s == 0), "first frame after switching on carries fade-in artifacts");
    }

    #[test]
    fn mixer_clamps() {
        let m = Mixer::default();
        let mut out = vec![0i16; CHUNK];
        m.push("a", "a", &vec![30_000; CHUNK * 2]);
        m.push("b", "b", &vec![30_000; CHUNK * 2]);
        m.pull(&mut out);
        assert!(out.iter().all(|&s| s == i16::MAX));
    }

    #[test]
    fn meter_scale() {
        assert_eq!(meter(&[0; CHUNK]), 0.0);
        assert!(meter(&vec![i16::MAX; CHUNK]) > 0.99);
        let quiet = meter(&vec![33; CHUNK]); // ≈ -60 dBFS
        assert!(quiet < 0.05, "{quiet}");
    }

    /// One 10 ms chunk of a loud 440 Hz tone (≈ -9 dBFS).
    fn loud_chunk() -> Vec<i16> {
        (0..CHUNK).map(|i| ((i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * 12_000.0) as i16).collect()
    }

    #[test]
    fn gate_opens_for_voice_and_closes_in_silence() {
        let mut g = NoiseGate::default();
        // 100 ms of sustained sound: well past the 40 ms opening delay.
        let mut heard = 0i64;
        for _ in 0..10 {
            let mut c = loud_chunk();
            g.process(&mut c, false, -50.0);
            heard += c.iter().map(|&s| s.unsigned_abs() as i64).sum::<i64>();
        }
        assert!(g.open && heard > 0, "sustained sound must pass");
        // 500 ms of silence: past the 300 ms hold + 80 ms close ramp.
        let mut c = vec![0i16; CHUNK];
        for _ in 0..50 {
            c.fill(0);
            g.process(&mut c, false, -50.0);
        }
        assert!(!g.open && c.iter().all(|&s| s == 0), "silence must close the gate");
    }

    #[test]
    fn push_to_talk_opens_and_closes_the_mic_without_a_click() {
        // Closed: silence. Open: untouched.
        let mut c = vec![10_000i16; CHUNK];
        fade(&mut c, 0.0, 0.0);
        assert!(c.iter().all(|s| *s == 0));
        let mut c = vec![10_000i16; CHUNK];
        fade(&mut c, 1.0, 1.0);
        assert!(c.iter().all(|s| *s == 10_000));
        // Opening: rises across the chunk and ends fully open.
        let mut c = vec![10_000i16; CHUNK];
        fade(&mut c, 0.0, 1.0);
        assert!(c[0] < 100 && c[CHUNK / 2] > 4_000 && c[CHUNK / 2] < 6_000);
        assert_eq!(c[CHUNK - 1], 10_000);
        assert!(c.windows(2).all(|w| w[1] >= w[0]));
        // Closing: falls to silence by the end.
        let mut c = vec![10_000i16; CHUNK];
        fade(&mut c, 1.0, 0.0);
        assert!(c[0] > 9_900 && c[CHUNK - 1] == 0);
    }

    #[test]
    fn a_closed_mic_sends_silence() {
        let mut chunk = vec![1200i16, -3000, 32000, -32768];
        silence_if_closed(&mut chunk, false);
        assert_eq!(chunk, vec![1200, -3000, 32000, -32768]);
        silence_if_closed(&mut chunk, true);
        assert!(chunk.iter().all(|&s| s == 0));
    }

    #[test]
    fn gate_swallows_short_clicks() {
        let mut g = NoiseGate::default();
        // A 10 ms click (shorter than the 40 ms opening delay), then silence.
        let mut c = loud_chunk();
        g.process(&mut c, false, -50.0);
        let mut heard = c.iter().map(|&s| s.unsigned_abs() as i64).sum::<i64>();
        for _ in 0..20 {
            let mut c = vec![0i16; CHUNK];
            g.process(&mut c, false, -50.0);
            heard += c.iter().map(|&s| s.unsigned_abs() as i64).sum::<i64>();
        }
        assert_eq!(heard, 0, "a key click must never open the gate");
    }

    #[test]
    fn gate_threshold_floor_means_never_cut() {
        let mut g = NoiseGate::default();
        let mut c = vec![0i16; CHUNK];
        g.process(&mut c, false, -100.0);
        assert!(g.open, "-100 dB keeps the gate open even in silence");
    }

    #[test]
    fn gate_auto_threshold_rides_above_the_floor() {
        let mut g = NoiseGate::default();
        // A minute of quiet hiss (~ -48 dBFS): the floor converges onto it and
        // the threshold lands ~15 dB above, clamped to [-70, -30].
        let mut t = 0.0;
        for _ in 0..6000 {
            let mut c: Vec<i16> = (0..CHUNK).map(|i| if i % 2 == 0 { 130 } else { -130 }).collect();
            t = g.process(&mut c, true, -50.0);
        }
        assert!((-70.0..=-30.0).contains(&t), "{t}");
        assert!(t > g.floor, "threshold sits above the noise floor ({t} vs {})", g.floor);
    }
}
