//! Audio attachments played in the chat (web `MediaPlayers.tsx`).
//!
//! One file plays at a time, like the web where starting a player pauses the
//! other. The file is downloaded once (by the session, see
//! `Cmd::PlayAudio`) and decoded as it plays: packets are turned into stereo
//! at the speaker's rate a few hundred milliseconds ahead, so an hour-long
//! file costs no more memory than a short one. The position is counted from
//! the frames the speaker actually took, so the clock follows what is heard.
//!
//! Like the cue player (`crate::cues`), it opens the speaker only while
//! something plays and keeps the stream on its own thread (cpal streams stay
//! on the thread that made them). It is apart from the call's mixer: what
//! you play here is heard by you alone.
//!
//! A video attachment plays through the same player: its sound
//! comes from the video helper (`crate::video`) instead of a decoded file,
//! and a second thread shows each frame when this clock reaches it.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use parking_lot::Mutex;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::{Time, TimeBase};

use crate::audio::{AtomicF32, Resampler};

/// Largest file downloaded to play (the server's audio limit is below it).
pub const MAX_BYTES: usize = 100 * 1024 * 1024;
/// How far ahead of the speaker the decoder keeps.
const AHEAD: Duration = Duration::from_millis(300);
/// A paused player gives the speaker back after this long.
const RELEASE_AFTER: Duration = Duration::from_secs(5);

/// What the chat shows for the file being played (or loaded).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlayerState {
    /// The file's address, as the UI asked for it.
    pub url: String,
    /// The chat it was started from: leaving that chat stops it.
    pub chat: String,
    pub playing: bool,
    /// Seconds from the start of what has been heard.
    pub position: f64,
    /// Seconds, once the file is open (some files don't say).
    pub duration: Option<f64>,
    /// Being downloaded.
    pub loading: bool,
    /// Couldn't be downloaded or decoded.
    pub failed: bool,
    /// A video: its frames are in [`MediaPlayer::picture`].
    pub video: bool,
}

/// The frame of the playing video to show now.
#[derive(Clone)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Tightly packed RGBA8 (`width * height * 4`).
    pub rgba: Arc<Vec<u8>>,
    /// Changes with every frame; the UI uploads the texture again only then.
    pub seq: u64,
}

/// What `Req::Open` plays.
enum Media {
    /// A downloaded audio file.
    Bytes(Vec<u8>),
    /// The sound of a video (`crate::video`).
    Video(crate::video::Sound),
}

enum Req {
    Open { url: String, media: Media, device: Option<String> },
    Play,
    Pause,
    Seek(f64),
    Stop,
}

#[derive(Default)]
struct Shared {
    state: Mutex<Option<PlayerState>>,
    /// Applied by the speaker callback (the volume slider moves it live).
    gain: AtomicF32Default,
    /// Counts what was asked to play: a video's frame reader leaves when it moves on.
    run: AtomicU64,
    /// Counts jumps (and starts): the frame reader starts again at the new place.
    jumps: AtomicU64,
    picture: Mutex<Option<Picture>>,
}

/// `AtomicF32` starting at 1.0.
struct AtomicF32Default(AtomicF32);

impl Default for AtomicF32Default {
    fn default() -> Self {
        Self(AtomicF32::new(1.0))
    }
}

/// The chat's audio player (see the module docs).
#[derive(Default)]
pub struct MediaPlayer {
    tx: Mutex<Option<Sender<Req>>>,
    shared: Arc<Shared>,
    /// The video being downloaded to open in the system's player.
    opening_video: Mutex<Option<String>>,
}

impl MediaPlayer {
    /// What is playing (or loading), if anything.
    pub fn state(&self) -> Option<PlayerState> {
        self.shared.state.lock().clone()
    }

    /// `url` is being downloaded to play from `chat`; whatever played stops.
    pub fn loading(&self, url: &str, chat: &str) {
        self.send(Req::Stop);
        self.forget_picture();
        *self.shared.state.lock() = Some(PlayerState { url: url.into(), chat: chat.into(), loading: true, ..Default::default() });
    }

    /// `url` couldn't be fetched.
    pub fn failed(&self, url: &str) {
        let mut st = self.shared.state.lock();
        if let Some(s) = st.as_mut().filter(|s| s.url == url) {
            s.loading = false;
            s.failed = true;
        }
    }

    /// Starts playing the downloaded `bytes` of `url` on `device` (`None`: the system's).
    pub fn open(&self, url: &str, bytes: Vec<u8>, device: Option<String>) {
        // Only what was asked last: a slower download of an older click is dropped.
        if self.shared.state.lock().as_ref().is_some_and(|s| s.url == url) {
            self.send(Req::Open { url: url.into(), media: Media::Bytes(bytes), device });
        }
    }

    /// Starts playing the downloaded video `file` of `url`, decoded by `helper`.
    pub fn open_video(&self, url: &str, helper: &Path, file: &Path, info: &crate::video::Info, device: Option<String>) {
        match self.shared.state.lock().as_mut().filter(|s| s.url == url) {
            Some(s) => s.video = true,
            None => return, // something else was asked meanwhile
        }
        let over = Arc::new(AtomicBool::new(false));
        let sound = crate::video::Sound::new(helper, file, info, over.clone());
        self.send(Req::Open { url: url.into(), media: Media::Video(sound), device });
        let Some(tx) = self.tx.lock().clone() else { return };
        let reader = FrameReader {
            shared: self.shared.clone(),
            run: self.shared.run.load(Ordering::Relaxed),
            url: url.into(),
            helper: helper.into(),
            file: file.into(),
            fps: info.fps,
            over,
            tx,
        };
        let _ = std::thread::Builder::new().name("chat-video".into()).spawn(move || reader.follow());
    }

    /// The frame to show for the video being played.
    pub fn picture(&self) -> Option<Picture> {
        self.shared.picture.lock().clone()
    }

    /// Drops the frame and sends the frame reader of the last video away.
    fn forget_picture(&self) {
        self.shared.run.fetch_add(1, Ordering::Relaxed);
        *self.shared.picture.lock() = None;
    }

    pub fn play(&self) {
        self.send(Req::Play);
    }

    pub fn pause(&self) {
        self.send(Req::Pause);
    }

    /// Jumps to `seconds` from the start.
    pub fn seek(&self, seconds: f64) {
        if let Some(s) = self.shared.state.lock().as_mut() {
            s.position = seconds.max(0.0);
        }
        self.send(Req::Seek(seconds));
    }

    /// Linear gain (the chat's volume times the app's output volume).
    pub fn set_gain(&self, gain: f32) {
        self.shared.gain.0.set(gain.clamp(0.0, 2.0));
    }

    /// Marks the video at `url` as being fetched (`None`: done).
    pub fn set_opening_video(&self, url: Option<String>) {
        *self.opening_video.lock() = url;
    }

    /// The video being fetched to open, if any.
    pub fn opening_video(&self) -> Option<String> {
        self.opening_video.lock().clone()
    }

    /// Stops and forgets the file.
    pub fn stop(&self) {
        *self.shared.state.lock() = None;
        self.forget_picture();
        self.send(Req::Stop);
    }

    fn send(&self, req: Req) {
        let mut tx = self.tx.lock();
        let tx = tx.get_or_insert_with(|| {
            let (tx, rx) = std::sync::mpsc::channel();
            let shared = self.shared.clone();
            let _ = std::thread::Builder::new().name("chat-audio".into()).spawn(move || run(rx, shared));
            tx
        });
        let _ = tx.send(req);
    }
}

/// What the player thread reads sound from.
enum Input {
    File(Source),
    Video(crate::video::Sound),
}

impl Input {
    fn duration(&self) -> Option<f64> {
        match self {
            Input::File(s) => s.duration,
            Input::Video(s) => s.duration,
        }
    }

    fn ended(&self) -> bool {
        match self {
            Input::File(s) => s.ended,
            Input::Video(s) => s.ended,
        }
    }

    fn set_ended(&mut self) {
        match self {
            Input::File(s) => s.ended = true,
            Input::Video(s) => s.ended = true,
        }
    }

    fn decode_into(&mut self, out_rate: u32, out: &mut Vec<f32>) -> anyhow::Result<bool> {
        match self {
            Input::File(s) => s.decode_into(out_rate, out),
            Input::Video(s) => s.decode_into(out_rate, out),
        }
    }

    /// Moves to about `secs` and tells the frame reader (through `jumps`).
    fn seek(&mut self, secs: f64, shared: &Shared) -> f64 {
        let at = match self {
            Input::File(s) => s.seek(secs),
            Input::Video(s) => s.seek(secs),
        };
        shared.jumps.fetch_add(1, Ordering::Relaxed);
        at
    }
}

/// Reads the frames of the playing video and shows each when the player's
/// clock reaches it (its own thread, "chat-video").
struct FrameReader {
    shared: Arc<Shared>,
    run: u64,
    url: String,
    helper: PathBuf,
    file: PathBuf,
    fps: f64,
    /// Tells the sound that the picture has no more frames.
    over: Arc<AtomicBool>,
    tx: Sender<Req>,
}

impl FrameReader {
    fn follow(self) {
        let mut frames: Option<crate::video::Frames> = None;
        let mut jumps = None;
        // The time of the frame read and not shown yet.
        let mut waiting: Option<f64> = None;
        // Right after a start or a jump the first frame shows at once (also while paused).
        let mut first = false;
        let mut shown = false;
        loop {
            if self.shared.run.load(Ordering::Relaxed) != self.run {
                return;
            }
            let Some((position, open)) = self.shared.state.lock().as_ref().filter(|s| s.url == self.url).map(|s| (s.position, !s.loading)) else {
                return;
            };
            if !open {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            let now = self.shared.jumps.load(Ordering::Relaxed);
            if jumps != Some(now) {
                jumps = Some(now);
                self.over.store(false, Ordering::Relaxed);
                waiting = None;
                first = true;
                frames = match crate::video::Frames::open(&self.helper, &self.file, position, self.fps) {
                    Ok(f) => Some(f),
                    Err(e) => {
                        tracing::warn!("chat video: no frames from {}: {e}", self.url);
                        None
                    }
                };
            }
            let Some(f) = frames.as_mut() else {
                if !shown {
                    return self.give_up();
                }
                self.over.store(true, Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(20));
                continue;
            };
            if waiting.is_none() {
                waiting = f.next();
                if waiting.is_none() {
                    frames = None; // the end: the last frame stays
                    continue;
                }
            }
            let at = waiting.expect("read above");
            if first || at <= position + 0.005 {
                // Far behind the clock (a slow start): catch up without drawing.
                if first || at >= position - 0.15 {
                    let seq = (now << 32) | ((at * 1000.0) as u64 & 0xFFFF_FFFF);
                    *self.shared.picture.lock() = Some(Picture { width: f.width, height: f.height, rgba: Arc::new(f.rgba()), seq });
                    shown = true;
                }
                first = false;
                waiting = None;
            } else {
                std::thread::sleep(Duration::from_secs_f64((at - position).clamp(0.001, 0.010)));
            }
        }
    }

    /// The helper gave no picture at all: the system's player takes the file.
    fn give_up(self) {
        if self.shared.state.lock().take_if(|s| s.url == self.url).is_none() {
            return;
        }
        tracing::warn!("chat video: handing {} to the system's player", self.url);
        let _ = self.tx.send(Req::Stop);
        if let Err(e) = open_video_file(&self.file) {
            tracing::warn!("chat video: the system's player didn't open: {e}");
        }
    }
}

/// An open file, decoded on demand.
struct Source {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track: u32,
    time_base: Option<TimeBase>,
    duration: Option<f64>,
    /// Left and right, to the speaker's rate.
    resample: Option<(u32, Resampler, Resampler)>,
    ended: bool,
}

impl Source {
    fn open(bytes: Vec<u8>) -> anyhow::Result<Self> {
        let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
        let probed = symphonia::default::get_probe().format(&Hint::new(), mss, &FormatOptions::default(), &MetadataOptions::default())?;
        let format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or_else(|| anyhow::anyhow!("no audio track"))?;
        let params = track.codec_params.clone();
        let track_id = track.id;
        let decoder = symphonia::default::get_codecs().make(&params, &DecoderOptions::default())?;
        let rate = params.sample_rate.unwrap_or(crate::audio::RATE);
        let time_base = params.time_base.or_else(|| params.sample_rate.map(|r| TimeBase::new(1, r)));
        let duration = match (params.n_frames, time_base) {
            (Some(n), Some(tb)) => Some(seconds(tb.calc_time(n))),
            (Some(n), None) => Some(n as f64 / rate as f64),
            _ => None,
        };
        Ok(Self { format, decoder, track: track_id, time_base, duration, resample: None, ended: false })
    }

    /// Decodes the next packet into interleaved stereo at `out_rate`.
    /// `false` at the end of the file.
    fn decode_into(&mut self, out_rate: u32, out: &mut Vec<f32>) -> anyhow::Result<bool> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(false),
                Err(SymError::ResetRequired) => return Ok(false),
                Err(e) => return Err(e.into()),
            };
            if packet.track_id() != self.track {
                continue;
            }
            let buf = match self.decoder.decode(&packet) {
                Ok(b) => b,
                Err(SymError::DecodeError(_)) => continue, // a damaged frame
                Err(e) => return Err(e.into()),
            };
            let spec = *buf.spec();
            let channels = spec.channels.count().max(1);
            let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
            sb.copy_interleaved_ref(buf);
            let (left, right): (Vec<f32>, Vec<f32>) =
                sb.samples().chunks(channels).map(|f| if channels == 1 { (f[0], f[0]) } else { (f[0], f[1]) }).unzip();
            if self.resample.as_ref().is_none_or(|(r, _, _)| *r != out_rate) {
                self.resample = Some((out_rate, Resampler::new(spec.rate, out_rate), Resampler::new(spec.rate, out_rate)));
            }
            let (_, rl, rr) = self.resample.as_mut().expect("set above");
            let (mut l, mut r) = (Vec::new(), Vec::new());
            rl.process(&left, &mut l);
            rr.process(&right, &mut r);
            out.extend(l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]));
            return Ok(true);
        }
    }

    /// Moves to about `secs` (the packet boundary at or before it); returns
    /// where it really landed.
    fn seek(&mut self, secs: f64) -> f64 {
        let to = SeekTo::Time { time: Time::from(secs.max(0.0)), track_id: Some(self.track) };
        self.ended = false;
        self.resample = None;
        match self.format.seek(SeekMode::Coarse, to) {
            Ok(seeked) => {
                self.decoder.reset();
                self.time_base.map_or(secs, |tb| seconds(tb.calc_time(seeked.actual_ts)))
            }
            Err(e) => {
                tracing::debug!("chat audio: seek failed: {e}");
                secs
            }
        }
    }
}

fn seconds(t: Time) -> f64 {
    t.seconds as f64 + t.frac
}

/// The speaker while something plays.
struct Speaker {
    _stream: cpal::Stream,
    device: Option<String>,
    rate: u32,
}

/// What the speaker callback reads: interleaved stereo, and how many frames it took.
#[derive(Default)]
struct Feed {
    queue: Mutex<VecDeque<f32>>,
    taken: AtomicU64,
    paused: AtomicBool,
}

fn run(rx: Receiver<Req>, shared: Arc<Shared>) {
    let feed = Arc::new(Feed::default());
    feed.paused.store(true, Ordering::Relaxed);
    let mut source: Option<Input> = None;
    let mut speaker: Option<Speaker> = None;
    let mut device: Option<String> = None;
    // Position of the first frame in `feed` (after the last seek).
    let mut base = 0.0f64;
    let mut paused_at: Option<Instant> = None;
    let mut pending = Vec::new();

    loop {
        let req = match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(r) => Some(r),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let rate = speaker.as_ref().map_or(48_000, |s| s.rate);
        let heard = |base: f64| base + feed.taken.load(Ordering::Relaxed) as f64 / rate as f64;
        match req {
            Some(Req::Open { url, media, device: dev }) => {
                feed.paused.store(true, Ordering::Relaxed);
                restart(&feed);
                base = 0.0;
                let opened = match media {
                    Media::Bytes(bytes) => Source::open(bytes).map(Input::File),
                    Media::Video(sound) => Ok(Input::Video(sound)),
                };
                match opened {
                    Ok(s) => {
                        shared.jumps.fetch_add(1, Ordering::Relaxed);
                        if let Some(st) = shared.state.lock().as_mut().filter(|st| st.url == url) {
                            st.loading = false;
                            st.duration = s.duration();
                            st.position = 0.0;
                            st.playing = true;
                        }
                        source = Some(s);
                        device = dev;
                        paused_at = None;
                        feed.paused.store(false, Ordering::Relaxed);
                    }
                    Err(e) => {
                        tracing::warn!("chat audio: can't open {url}: {e}");
                        source = None;
                        if let Some(st) = shared.state.lock().as_mut().filter(|st| st.url == url) {
                            st.loading = false;
                            st.failed = true;
                        }
                    }
                }
            }
            Some(Req::Play) => {
                if let Some(src) = source.as_mut() {
                    // Played to the end: from the start again (like the browser).
                    // (A released speaker is reopened below, at the same place.)
                    if src.ended() && feed.queue.lock().is_empty() {
                        restart(&feed);
                        base = src.seek(0.0, &shared);
                    }
                    paused_at = None;
                    feed.paused.store(false, Ordering::Relaxed);
                    if let Some(st) = shared.state.lock().as_mut() {
                        st.playing = true;
                    }
                }
            }
            Some(Req::Pause) => {
                feed.paused.store(true, Ordering::Relaxed);
                paused_at = Some(Instant::now());
                if let Some(st) = shared.state.lock().as_mut() {
                    st.playing = false;
                    st.position = heard(base);
                }
            }
            Some(Req::Seek(secs)) => {
                if let Some(src) = source.as_mut() {
                    let secs = src.duration().map_or(secs, |d| secs.min(d));
                    restart(&feed);
                    base = src.seek(secs, &shared);
                }
            }
            Some(Req::Stop) => {
                source = None;
                speaker = None;
                restart(&feed);
                feed.paused.store(true, Ordering::Relaxed);
                base = 0.0;
                continue;
            }
            None => {}
        }

        let Some(src) = source.as_mut() else { continue };
        let playing = !feed.paused.load(Ordering::Relaxed);

        // A paused player gives the speaker back; playing reopens it where it was.
        if !playing && paused_at.is_some_and(|t| t.elapsed() > RELEASE_AFTER) && speaker.is_some() {
            base = heard(base);
            restart(&feed);
            speaker = None;
        }
        if playing && speaker.as_ref().is_none_or(|s| s.device != device) {
            let at = heard(base);
            match open_speaker(device.as_deref(), feed.clone(), shared.clone()) {
                Ok((stream, rate)) => {
                    speaker = Some(Speaker { _stream: stream, device: device.clone(), rate });
                    restart(&feed);
                    base = src.seek(at, &shared);
                }
                Err(e) => {
                    tracing::warn!("chat audio: no speaker: {e}");
                    feed.paused.store(true, Ordering::Relaxed);
                    if let Some(st) = shared.state.lock().as_mut() {
                        st.playing = false;
                        st.failed = true;
                    }
                    continue;
                }
            }
        }
        let rate = speaker.as_ref().map_or(48_000, |s| s.rate);

        // Keep the queue a little ahead of the speaker.
        if playing && !src.ended() {
            let want = (rate as f64 * AHEAD.as_secs_f64()) as usize * 2;
            while feed.queue.lock().len() < want {
                pending.clear();
                match src.decode_into(rate, &mut pending) {
                    Ok(true) => feed.queue.lock().extend(pending.iter().copied()),
                    Ok(false) => {
                        src.set_ended();
                        break;
                    }
                    Err(e) => {
                        tracing::warn!("chat audio: decode failed: {e}");
                        src.set_ended();
                        break;
                    }
                }
            }
        }

        let position = base + feed.taken.load(Ordering::Relaxed) as f64 / rate as f64;
        let mut st = shared.state.lock();
        if let Some(st) = st.as_mut() {
            st.position = src.duration().map_or(position, |d| position.min(d));
            // The end was heard: stop there, at the end, like the browser.
            if playing && src.ended() && feed.queue.lock().is_empty() {
                feed.paused.store(true, Ordering::Relaxed);
                paused_at = Some(Instant::now());
                st.playing = false;
                if let Some(d) = src.duration() {
                    st.position = d;
                }
            }
        }
    }
}

/// Empties the queue and restarts the count of frames heard.
fn restart(feed: &Feed) {
    feed.queue.lock().clear();
    feed.taken.store(0, Ordering::Relaxed);
}

fn open_speaker(device: Option<&str>, feed: Arc<Feed>, shared: Arc<Shared>) -> anyhow::Result<(cpal::Stream, u32)> {
    let host = cpal::default_host();
    let dev = crate::audio::find_device(&host, device, false).ok_or_else(|| anyhow::anyhow!("no output device"))?;
    let (cfg, fmt) = crate::audio::pick_config(&dev, false)?;
    let rate = cfg.sample_rate;
    let stream = match fmt {
        SampleFormat::F32 => build::<f32>(&dev, cfg, feed, shared)?,
        SampleFormat::I16 => build::<i16>(&dev, cfg, feed, shared)?,
        SampleFormat::I32 => build::<i32>(&dev, cfg, feed, shared)?,
        SampleFormat::U16 => build::<u16>(&dev, cfg, feed, shared)?,
        other => anyhow::bail!("unsupported speaker format {other:?}"),
    };
    stream.play()?;
    Ok((stream, rate))
}

fn build<T>(dev: &cpal::Device, cfg: cpal::StreamConfig, feed: Arc<Feed>, shared: Arc<Shared>) -> anyhow::Result<cpal::Stream>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let ch = cfg.channels.max(1) as usize;
    Ok(dev.build_output_stream::<T, _, _>(
        cfg,
        move |data: &mut [T], _| {
            let gain = shared.gain.0.get();
            let paused = feed.paused.load(Ordering::Relaxed);
            let mut q = feed.queue.lock();
            let mut taken = 0u64;
            for frame in data.chunks_mut(ch) {
                let (l, r) = if paused || q.len() < 2 {
                    (0.0, 0.0)
                } else {
                    taken += 1;
                    (q.pop_front().unwrap_or(0.0) * gain, q.pop_front().unwrap_or(0.0) * gain)
                };
                fill_frame(frame, l, r);
            }
            feed.taken.fetch_add(taken, Ordering::Relaxed);
        },
        |e| tracing::debug!("chat audio stream error: {e}"),
        None,
    )?)
}

/// One speaker frame from a stereo pair: mono gets the mix, extra channels stay silent.
fn fill_frame<T: SizedSample + FromSample<f32>>(frame: &mut [T], l: f32, r: f32) {
    match frame.len() {
        1 => frame[0] = T::from_sample_(((l + r) * 0.5).clamp(-1.0, 1.0)),
        _ => {
            for (i, s) in frame.iter_mut().enumerate() {
                *s = T::from_sample_(match i {
                    0 => l.clamp(-1.0, 1.0),
                    1 => r.clamp(-1.0, 1.0),
                    _ => 0.0,
                });
            }
        }
    }
}

/// The file name of a stored upload (`/uploads/<id>.<ext>`, or
/// `/uploads/a/<id>.<ext>` once it is a message's attachment, also behind a
/// full address and with a signature), checked to be safe as a local file
/// name; `None` otherwise.
pub fn upload_file_name(url: &str) -> Option<&str> {
    let path = url.split(['?', '#']).next()?;
    let (_, file) = path.rsplit_once("/uploads/")?;
    // Attachments live in their own folder (`attachment_links`).
    let file = file.strip_prefix("a/").unwrap_or(file);
    let safe = !file.is_empty() && !file.starts_with('.') && file.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    safe.then_some(file)
}

/// How a stored video's name ends (backend `Dissonance.Storage`). Nothing else is saved to
/// play, or handed to the system's player.
const VIDEO_EXTENSIONS: &[&str] = &["mp4", "webm"];

/// Whether `path` is named as a video is.
pub fn is_video_name(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| VIDEO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// [`upload_file_name`] of a video: the name must end as a stored video does.
///
/// That a message calls an attachment a video is the sender's word (its `contentType`),
/// and the address is the server's. The file is saved under this name, and the system
/// chooses what to do with a file by how its name ends: `x.bat`, `x.lnk` or `x.desktop`
/// would be run, not played.
pub fn video_file_name(url: &str) -> Option<&str> {
    upload_file_name(url).filter(|name| is_video_name(Path::new(name)))
}

/// Downloads `url` (at most [`MAX_BYTES`]).
pub async fn fetch(url: &str) -> anyhow::Result<Vec<u8>> {
    let mut resp = reqwest::get(url).await?.error_for_status()?;
    if resp.content_length().is_some_and(|n| n as usize > MAX_BYTES) {
        anyhow::bail!("file too big");
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_BYTES {
            anyhow::bail!("file too big");
        }
    }
    Ok(bytes)
}

/// Saves a video attachment to the temp folder (once) and opens it in the
/// system's player: egui can't decode video.
pub async fn open_video(url: &str) -> anyhow::Result<()> {
    open_video_file(&download_video(url).await?)
}

/// Saves a video attachment to the temp folder (once); returns the file. Only a file named
/// as a video ([`video_file_name`]): anything else is not fetched at all.
pub async fn download_video(url: &str) -> anyhow::Result<PathBuf> {
    let name = video_file_name(url).ok_or_else(|| anyhow::anyhow!("not a video upload: {url}"))?;
    let dir = std::env::temp_dir().join("dissonance-media");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(name);
    if !path.exists() {
        let bytes = fetch(url).await?;
        let part = dir.join(format!("{name}.part"));
        std::fs::write(&part, bytes)?;
        std::fs::rename(&part, &path)?;
    }
    Ok(path)
}

/// Opens a video in the system's player. Only a file named as a video: the system picks
/// the program by how the name ends, so anything else here could be run instead of played.
pub fn open_video_file(file: &Path) -> anyhow::Result<()> {
    anyhow::ensure!(is_video_name(file), "not named as a video: {}", file.display());
    anyhow::ensure!(file.is_file(), "no such file: {}", file.display());
    hand_to_system(file)
}

/// Shows a folder in the system's file manager. Only a folder: a file is never opened here.
pub fn open_folder(dir: &Path) -> anyhow::Result<()> {
    anyhow::ensure!(dir.is_dir(), "not a folder: {}", dir.display());
    hand_to_system(dir)
}

/// Opens `path` with the system's default app for it. Private: what reaches it is a folder
/// or a video ([`open_folder`], [`open_video_file`]), never a name someone else chose freely.
fn hand_to_system(path: &std::path::Path) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        // `explorer <file>` opens it with the default app, without a console window.
        let mut c = std::process::Command::new("explorer");
        c.arg(path);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path);
        c
    };
    cmd.spawn()?;
    Ok(())
}

/// Player clock: `m:ss`, or `h:mm:ss` from an hour on (web `formatMediaTime`).
pub fn format_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "0:00".into();
    }
    let total = seconds.floor() as u64;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 16-bit PCM WAV with `channels` interleaved.
    fn wav(rate: u32, channels: u16, frames: &[i16]) -> Vec<u8> {
        let data = frames.len() * 2;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + data as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&channels.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
        v.extend_from_slice(&(channels * 2).to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data as u32).to_le_bytes());
        for s in frames {
            v.extend_from_slice(&s.to_le_bytes());
        }
        v
    }

    #[test]
    fn the_clock_matches_the_web() {
        assert_eq!(format_time(0.0), "0:00");
        assert_eq!(format_time(7.9), "0:07");
        assert_eq!(format_time(83.0), "1:23");
        assert_eq!(format_time(3725.0), "1:02:05");
        assert_eq!(format_time(f64::INFINITY), "0:00");
        assert_eq!(format_time(f64::NAN), "0:00");
    }

    #[test]
    fn decodes_stereo_at_the_speaker_rate_and_knows_the_length() {
        // 2 s of 44.1 kHz stereo, left loud and right quiet.
        let frames: Vec<i16> = (0..88_200).flat_map(|_| [16384i16, 4096]).collect();
        let mut src = Source::open(wav(44_100, 2, &frames)).unwrap();
        assert!((src.duration.unwrap() - 2.0).abs() < 0.01);
        let mut out = Vec::new();
        let mut buf = Vec::new();
        while src.decode_into(48_000, &mut buf).unwrap() {
            out.append(&mut buf);
        }
        // 2 s at 48 kHz, two channels kept apart.
        assert!((out.len() as i64 - 192_000).abs() < 200, "{}", out.len());
        assert!((out[1000] - 0.5).abs() < 0.01 && (out[1001] - 0.125).abs() < 0.01);
    }

    #[test]
    fn mono_files_play_on_both_sides_and_seek_lands_near() {
        let frames = vec![8192i16; 48_000 * 4];
        let mut src = Source::open(wav(48_000, 1, &frames)).unwrap();
        let at = src.seek(3.0);
        assert!((at - 3.0).abs() < 0.1, "{at}");
        let mut out = Vec::new();
        let mut buf = Vec::new();
        while src.decode_into(48_000, &mut buf).unwrap() {
            out.append(&mut buf);
        }
        // About the last second is left, as left/right pairs.
        assert!((out.len() as i64 - 96_000).abs() < 4_000, "{}", out.len());
        assert_eq!(out[0], out[1]);
    }

    #[test]
    fn only_upload_names_become_local_files() {
        assert_eq!(upload_file_name("/uploads/96a4-98.mp4"), Some("96a4-98.mp4"));
        assert_eq!(upload_file_name("https://x.com.br/uploads/a_b.webm?x=1"), Some("a_b.webm"));
        // A message's attachment (a clip, for one): its own folder and a signed link.
        assert_eq!(upload_file_name("https://x.com.br/uploads/a/clipe-1f.webm?e=1794000000&s=ab12"), Some("clipe-1f.webm"));
        assert_eq!(upload_file_name("/uploads/a/96a4-98.mp4"), Some("96a4-98.mp4"));
        assert_eq!(upload_file_name("/uploads/a/"), None);
        assert_eq!(upload_file_name("/uploads/a/../secret.mp4"), None);
        assert_eq!(upload_file_name("/uploads/a/b/c.mp4"), None);
        assert_eq!(upload_file_name("/uploads/../etc/passwd"), None);
        assert_eq!(upload_file_name("/uploads/.hidden"), None);
        assert_eq!(upload_file_name("/uploads/a\\b.mp4"), None);
        assert_eq!(upload_file_name("https://evil.example/video.mp4"), None);
        assert_eq!(upload_file_name("/uploads/"), None);
    }

    #[test]
    fn only_a_file_named_as_a_video_is_saved_to_play() {
        assert_eq!(video_file_name("/uploads/a/96a4-98.mp4"), Some("96a4-98.mp4"));
        assert_eq!(video_file_name("https://x.com.br/uploads/a/clipe-1f.webm?e=1794000000&s=ab12"), Some("clipe-1f.webm"));
        assert_eq!(video_file_name("/uploads/CLIPE.MP4"), Some("CLIPE.MP4"));
        // What the system would run, or open in something that is not a player: the
        // sender calls any attachment a video, and the server chooses the address.
        for name in [
            "x.bat", "x.cmd", "x.exe", "x.com", "x.scr", "x.msi", "x.lnk", "x.hta", "x.js", "x.vbs", "x.ps1", "x.jar", "x.sh",
            "x.desktop", "x.AppImage", "x.html", "x.svg", "x.pdf", "x.zip", "x.txt", "x.bin", "x", "mp4", "x.mp4.bat", "x.mp4.",
        ] {
            assert_eq!(video_file_name(&format!("/uploads/{name}")), None, "{name}");
            assert_eq!(video_file_name(&format!("https://evil.example/uploads/a/{name}?e=1&s=2")), None, "{name}");
        }
        // A video's ending last is what counts.
        assert_eq!(video_file_name("/uploads/x.bat.mp4"), Some("x.bat.mp4"));
    }

    #[tokio::test]
    async fn what_is_not_named_as_a_video_is_not_fetched_nor_kept() {
        // No request is made: the address is refused before it (nothing listens there).
        let url = "http://127.0.0.1:9/uploads/a/nao-e-video-7f3a.bat";
        assert!(download_video(url).await.is_err());
        assert!(open_video(url).await.is_err());
        assert!(!std::env::temp_dir().join("dissonance-media").join("nao-e-video-7f3a.bat").exists());
    }

    #[test]
    fn the_system_gets_only_a_video_or_a_folder() {
        let dir = std::env::temp_dir().join(format!("dissonance-open-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["run.bat", "run.lnk", "run.desktop", "page.html", "doc.pdf", "noext"] {
            let file = dir.join(name);
            std::fs::write(&file, b"x").unwrap();
            assert!(open_video_file(&file).is_err(), "{name}");
            // A file is never opened as if it were a folder either.
            assert!(open_folder(&file).is_err(), "{name}");
        }
        // Named as a video, but not there (a folder with that name is not a file).
        assert!(open_video_file(&dir.join("missing.mp4")).is_err());
        std::fs::create_dir_all(dir.join("folder.mp4")).unwrap();
        assert!(open_video_file(&dir.join("folder.mp4")).is_err());
        assert!(open_folder(&dir.join("missing")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn garbage_is_refused() {
        assert!(Source::open(b"not audio at all".to_vec()).is_err());
    }

    #[test]
    fn speaker_frames_from_a_stereo_pair() {
        let mut mono = [0.0f32; 1];
        fill_frame(&mut mono, 0.5, 0.1);
        assert!((mono[0] - 0.3).abs() < 1e-6);
        let mut surround = [1.0f32; 6];
        fill_frame(&mut surround, 0.5, -0.5);
        assert_eq!(surround, [0.5, -0.5, 0.0, 0.0, 0.0, 0.0]);
    }

    /// Plays a tone on the default speaker, pauses, seeks (run by hand: `--ignored`).
    #[test]
    #[ignore]
    fn plays_on_the_speaker() {
        let tone: Vec<i16> = (0..48_000 * 3).map(|i| ((i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 1500.0) as i16).collect();
        let p = MediaPlayer::default();
        p.loading("t", "c");
        p.open("t", wav(48_000, 1, &tone), None);
        std::thread::sleep(Duration::from_millis(1000));
        let s = p.state().unwrap();
        assert!(s.playing && s.position > 0.5, "{s:?}");
        p.pause();
        std::thread::sleep(Duration::from_millis(300));
        p.seek(2.5);
        p.play();
        std::thread::sleep(Duration::from_millis(1000));
        assert!(!p.state().unwrap().playing, "played to the end");
    }

    /// Plays the test video on the default speaker, muted: the picture
    /// follows the clock, a jump lands on the right frame, the end stops it
    /// (run by hand, with a video helper: `--ignored`).
    #[test]
    #[ignore]
    fn plays_a_video_following_the_speaker() {
        use crate::video::tests::{fixture, helper};
        let helper = helper().expect("a video helper (DISSONANCE_FFMPEG)");
        let file = fixture("red-blue.mp4");
        let info = crate::video::probe(&helper, &file).unwrap();
        let middle = |p: &Picture| {
            let i = ((p.height / 2 * p.width + p.width / 2) * 4) as usize;
            (p.rgba[i], p.rgba[i + 2])
        };
        let p = MediaPlayer::default();
        p.set_gain(0.0);
        p.loading("v", "c");
        p.open_video("v", &helper, &file, &info, None);
        std::thread::sleep(Duration::from_millis(600));
        let s = p.state().unwrap();
        assert!(s.video && s.playing && s.position > 0.2 && s.position < 0.9, "{s:?}");
        assert_eq!(s.duration.map(|d| d.round()), Some(2.0));
        let pic = p.picture().expect("a frame by now");
        assert_eq!((pic.width, pic.height), (160, 90));
        let (r, b) = middle(&pic);
        assert!(r > 200 && b < 60, "red in the first second: {r} {b}");

        // Paused: a jump still shows the frame of the new place.
        p.pause();
        p.seek(1.5);
        std::thread::sleep(Duration::from_millis(500));
        let after = p.picture().unwrap();
        assert_ne!(after.seq, pic.seq);
        let (r, b) = middle(&after);
        assert!(b > 200 && r < 60, "blue after the jump: {r} {b}");
        assert!(!p.state().unwrap().playing);

        p.play();
        std::thread::sleep(Duration::from_millis(1200));
        let s = p.state().unwrap();
        assert!(!s.playing && (s.position - 2.0).abs() < 0.1, "played to the end: {s:?}");

        p.stop();
        assert!(p.picture().is_none() && p.state().is_none());
    }
}
