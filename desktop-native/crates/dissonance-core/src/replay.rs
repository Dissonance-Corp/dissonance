//! "Clipar": the last 30 s of the live on the stage, ready to be saved or sent
//! (the web's `frontend/src/lib/liveReplay.ts`).
//!
//! While a live is on the stage its frames (already decoded for the screen)
//! and its sound are fed, at a steady 30 frames per second, to two runs of the
//! video helper (`crate::video`): one encodes the picture to VP9, the other the
//! sound to Opus, each cut in 2 s WebM pieces in a temporary folder. Only the
//! last pieces are kept. A clip joins the last 15 of each without encoding
//! again, so it is ready at once. Everything stays on this computer until the
//! person chooses to send it.

use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use livekit::webrtc::prelude::{I420Buffer, VideoBuffer};
use parking_lot::Mutex;

use crate::audio::RATE;

/// What a clip holds.
pub const CLIP_SECONDS: u32 = 30;
/// Length of each piece (and the key frame interval).
const PIECE_SECONDS: u32 = 2;
/// Pieces in a clip, and pieces kept (one more, plus the one being written).
const CLIP_PIECES: usize = (CLIP_SECONDS / PIECE_SECONDS) as usize;
const KEEP_PIECES: usize = CLIP_PIECES + 2;
pub const FPS: u32 = 30;
pub const MAX_WIDTH: u32 = 1280;
pub const MAX_HEIGHT: u32 = 720;
/// Sound more than this far behind the clock is filled with silence; more than
/// this far ahead is dropped (in samples).
const AUDIO_SLACK: u64 = RATE as u64 / 10;

/// The size the picture is kept at: the live's shape, scaled down to fit 1280×720, even sides.
pub fn kept_size(width: u32, height: u32) -> (u32, u32) {
    let scale = (MAX_WIDTH as f64 / width.max(1) as f64).min(MAX_HEIGHT as f64 / height.max(1) as f64).min(1.0);
    let even = |n: u32| (((n as f64 * scale) / 2.0).round() as u32 * 2).max(2);
    (even(width), even(height))
}

/// The helper has the VP9 encoder (under half VP8's size for the same look: measured on a
/// game-like picture, 4.0–4.6 MB against 9.4 MB for 30 s at 720p, a little sharper).
static VP9: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The picture's encoder settings: VP9 at 1.2 Mbit/s, or VP8 at 2.5 with an older helper.
fn video_codec_args() -> Vec<&'static str> {
    if VP9.load(Ordering::Relaxed) {
        vec!["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-row-mt", "1", "-b:v", "1200k"]
    } else {
        vec!["-c:v", "libvpx", "-deadline", "realtime", "-cpu-used", "8", "-b:v", "2500k", "-auto-alt-ref", "0"]
    }
}

/// Whether `helper` can make clips (an older helper only decodes).
pub fn helper_can_clip(helper: &Path) -> bool {
    static CHECKED: LazyLock<Mutex<Option<(PathBuf, bool)>>> = LazyLock::new(Default::default);
    if let Some((p, ok)) = CHECKED.lock().as_ref() {
        if p == helper {
            return *ok;
        }
    }
    let listed = |what: &str| {
        crate::video::command(helper)
            .args(["-hide_banner", what])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    };
    let encoders = listed("-encoders");
    let muxers = listed("-muxers");
    let ok = encoders.contains("libvpx") && encoders.contains("libopus") && muxers.contains(" segment") && muxers.contains(" webm");
    VP9.store(encoders.contains("libvpx-vp9"), Ordering::Relaxed);
    tracing::info!("replay: the video helper {} make clips", if ok { "can" } else { "can't" });
    *CHECKED.lock() = Some((helper.to_path_buf(), ok));
    ok
}

/// The latest picture, already at the kept size (planar YUV 4:2:0, packed).
struct Latest {
    yuv: Vec<u8>,
    fresh: bool,
}

struct Shared {
    latest: Option<Latest>,
    /// The call as heard (everyone's voice, the live's sound, the soundboard)…
    sound: VecDeque<i16>,
    /// …and my own mic, added on top as it is fed.
    mic: VecDeque<i16>,
    /// When the last picture was scaled in (pictures faster than 30/s are skipped).
    last_frame: Option<Instant>,
}

pub struct Recorder {
    /// Whose live (LiveKit identity).
    pub user_id: String,
    width: u32,
    height: u32,
    dir: PathBuf,
    helper: PathBuf,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    children: Mutex<Vec<Child>>,
    ticker: Mutex<Option<std::thread::JoinHandle<()>>>,
}

static NEXT_DIR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Recorder {
    /// Starts keeping `user_id`'s live, whose picture is `width`×`height`.
    pub fn start(helper: &Path, user_id: &str, width: u32, height: u32) -> anyhow::Result<Arc<Recorder>> {
        let (w, h) = kept_size(width, height);
        let dir = std::env::temp_dir().join(format!("dissonance-replay-{}-{}", std::process::id(), NEXT_DIR.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir)?;
        let piece = PIECE_SECONDS.to_string();
        let mut video = crate::video::command(helper)
            .args(["-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "yuv420p"])
            .args(["-s", &format!("{w}x{h}"), "-r", &FPS.to_string(), "-i", "pipe:0"])
            // Real-time VP9 (VP8 with an older helper), a key frame exactly every piece.
            .args(video_codec_args())
            .args(["-g", &(FPS * PIECE_SECONDS).to_string(), "-keyint_min", &(FPS * PIECE_SECONDS).to_string(), "-lag-in-frames", "0"])
            .args(["-f", "segment", "-segment_time", &piece, "-segment_format", "webm", "-reset_timestamps", "1"])
            .arg(dir.join("v%06d.webm"))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let sound = crate::video::command(helper)
            .args(["-hide_banner", "-loglevel", "error", "-f", "s16le", "-ar", &RATE.to_string(), "-ac", "1", "-i", "pipe:0"])
            .args(["-c:a", "libopus", "-b:a", "96k", "-application", "audio", "-frame_duration", "20"])
            .args(["-f", "segment", "-segment_time", &piece, "-segment_format", "webm", "-reset_timestamps", "1"])
            .arg(dir.join("a%06d.webm"))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let mut sound = match sound {
            Ok(s) => s,
            Err(e) => {
                let _ = video.kill();
                return Err(e.into());
            }
        };
        let video_in = video.stdin.take().expect("piped");
        let sound_in = sound.stdin.take().expect("piped");
        let shared = Arc::new(Mutex::new(Shared { latest: None, sound: VecDeque::new(), mic: VecDeque::new(), last_frame: None }));
        let stop = Arc::new(AtomicBool::new(false));
        let ticker = {
            let (shared, stop, dir) = (shared.clone(), stop.clone(), dir.clone());
            std::thread::Builder::new().name("replay".into()).spawn(move || feed(shared, stop, dir, video_in, sound_in, w, h))?
        };
        tracing::info!("replay: keeping {user_id}'s live at {w}x{h} in {}", dir.display());
        Ok(Arc::new(Recorder {
            user_id: user_id.to_string(),
            width: w,
            height: h,
            dir,
            helper: helper.to_path_buf(),
            shared,
            stop,
            children: Mutex::new(vec![video, sound]),
            ticker: Mutex::new(Some(ticker)),
        }))
    }

    /// A decoded picture of the live (any size; fitted and centred in the kept size).
    pub fn push_frame(&self, frame: &mut I420Buffer) {
        {
            let mut s = self.shared.lock();
            let now = Instant::now();
            if s.last_frame.is_some_and(|t| now - t < Duration::from_millis(30)) {
                return;
            }
            s.last_frame = Some(now);
        }
        let yuv = fit(frame, self.width, self.height);
        self.shared.lock().latest = Some(Latest { yuv, fresh: true });
    }

    /// My mic (what the others hear), mono at [`RATE`]: mixed into the call's sound.
    pub fn push_mic(&self, samples: &[i16]) {
        let mut s = self.shared.lock();
        s.mic.extend(samples.iter().copied());
        let cap = RATE as usize / 2;
        if s.mic.len() > cap {
            let extra = s.mic.len() - cap;
            s.mic.drain(..extra);
        }
    }

    /// The call's sound as mixed for the speaker, mono at [`RATE`].
    pub fn push_sound(&self, samples: &[i16]) {
        let mut s = self.shared.lock();
        s.sound.extend(samples.iter().copied());
        // Nobody reading (the helper stopped): don't grow forever.
        let cap = (RATE * 2) as usize;
        if s.sound.len() > cap {
            let extra = s.sound.len() - cap;
            s.sound.drain(..extra);
        }
    }

    /// Seconds a clip would hold now.
    pub fn seconds(&self) -> u32 {
        let (pieces, _) = finished_pieces(&self.dir, 'v');
        (pieces.len().min(CLIP_PIECES) as u32) * PIECE_SECONDS
    }

    /// Writes the last 30 s (what is kept of them) to `out` as a WebM file; returns its seconds.
    pub fn clip(&self, out: &Path) -> anyhow::Result<u32> {
        let (video, _) = finished_pieces(&self.dir, 'v');
        let video: Vec<u64> = video.into_iter().rev().take(CLIP_PIECES).rev().collect();
        if video.is_empty() {
            anyhow::bail!("nothing to clip yet");
        }
        let (sound, _) = finished_pieces(&self.dir, 'a');
        let sound: Vec<u64> = video.iter().copied().filter(|i| sound.contains(i)).collect();
        let list = |kind: char, pieces: &[u64]| -> anyhow::Result<PathBuf> {
            let path = self.dir.join(format!("{kind}-clip.txt"));
            let text: String = pieces.iter().map(|i| format!("file '{}'\n", piece_path(&self.dir, kind, *i).display())).collect();
            std::fs::write(&path, text)?;
            Ok(path)
        };
        let mut cmd = crate::video::command(&self.helper);
        cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-f", "concat", "-safe", "0", "-i"]).arg(list('v', &video)?);
        // Sound only when every piece of the picture has its own: otherwise they'd slide apart.
        let with_sound = sound.len() == video.len();
        if with_sound {
            cmd.args(["-f", "concat", "-safe", "0", "-i"]).arg(list('a', &sound)?);
            cmd.args(["-map", "0:v", "-map", "1:a"]);
        }
        let status = cmd.args(["-c", "copy"]).arg(out).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status()?;
        if !status.success() {
            anyhow::bail!("the helper couldn't join the pieces ({status})");
        }
        Ok(video.len() as u32 * PIECE_SECONDS)
    }

    pub fn stop(&self) {
        if self.stop.swap(true, Ordering::Relaxed) {
            return;
        }
        if let Some(t) = self.ticker.lock().take() {
            let _ = t.join();
        }
        for mut child in self.children.lock().drain(..) {
            // Its input is closed: it finishes the piece and leaves; then it's made to.
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop();
    }
}

fn piece_path(dir: &Path, kind: char, i: u64) -> PathBuf {
    dir.join(format!("{kind}{i:06}.webm"))
}

/// The finished pieces of one kind (all but the newest, still being written), in order, and the newest.
fn finished_pieces(dir: &Path, kind: char) -> (Vec<u64>, Option<u64>) {
    let mut all: Vec<u64> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            name.strip_prefix(kind)?.strip_suffix(".webm")?.parse().ok()
        })
        .collect();
    all.sort_unstable();
    let newest = all.pop();
    (all, newest)
}

/// Feeds both helpers on the clock until stopped: a picture every 1/30 s (the latest, again if
/// nothing new came), and the sound, filled with silence when the live is quiet or has none.
fn feed(shared: Arc<Mutex<Shared>>, stop: Arc<AtomicBool>, dir: PathBuf, mut video: ChildStdin, mut sound: ChildStdin, w: u32, h: u32) {
    let start = Instant::now();
    let frame_len = (w * h * 3 / 2) as usize;
    let black = black_frame(w, h);
    let mut frames: u64 = 0;
    let mut samples: u64 = 0;
    let mut last_cleanup = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        let elapsed = start.elapsed();
        let due_frames = (elapsed.as_secs_f64() * FPS as f64) as u64 + 1;
        let due_samples = (elapsed.as_secs_f64() * RATE as f64) as u64;

        // Picture: catch up to the clock (a slow moment repeats the last picture).
        if due_frames > frames {
            let (yuv, _) = {
                let mut s = shared.lock();
                match s.latest.as_mut() {
                    Some(l) if l.yuv.len() == frame_len => {
                        let fresh = std::mem::replace(&mut l.fresh, false);
                        (l.yuv.clone(), fresh)
                    }
                    _ => (black.clone(), false),
                }
            };
            let behind = (due_frames - frames).min(FPS as u64);
            for _ in 0..behind {
                if video.write_all(&yuv).is_err() {
                    return;
                }
            }
            frames = due_frames;
        }

        // Sound: what came, kept on the clock.
        let mut out: Vec<i16> = {
            let mut s = shared.lock();
            let ahead = (samples + s.sound.len() as u64).saturating_sub(due_samples + AUDIO_SLACK);
            if ahead > 0 {
                s.sound.drain(..ahead as usize);
            }
            let mut out: Vec<i16> = s.sound.drain(..).collect();
            // My voice on top of the call, sample for sample.
            let n = out.len().min(s.mic.len());
            for (o, m) in out.iter_mut().zip(s.mic.drain(..n)) {
                *o = o.saturating_add(m);
            }
            out
        };
        let have = samples + out.len() as u64;
        if have + AUDIO_SLACK < due_samples {
            out.resize(out.len() + (due_samples - have) as usize, 0);
        }
        if !out.is_empty() {
            let bytes: Vec<u8> = out.iter().flat_map(|s| s.to_le_bytes()).collect();
            if sound.write_all(&bytes).is_err() {
                return;
            }
            samples += out.len() as u64;
        }

        if last_cleanup.elapsed() > Duration::from_secs(1) {
            last_cleanup = Instant::now();
            for kind in ['v', 'a'] {
                let (done, _) = finished_pieces(&dir, kind);
                if done.len() > KEEP_PIECES {
                    for i in &done[..done.len() - KEEP_PIECES] {
                        let _ = std::fs::remove_file(piece_path(&dir, kind, *i));
                    }
                }
            }
        }
        // Next picture's moment.
        let next = Duration::from_secs_f64(frames as f64 / FPS as f64);
        if let Some(wait) = next.checked_sub(start.elapsed()) {
            std::thread::sleep(wait.min(Duration::from_millis(40)));
        }
    }
}

fn black_frame(w: u32, h: u32) -> Vec<u8> {
    let y = (w * h) as usize;
    let mut v = vec![16u8; y];
    v.resize(y + y / 2, 128);
    v
}

/// `frame` scaled to fit `w`×`h`, centred on black, as packed planar YUV 4:2:0.
fn fit(frame: &mut I420Buffer, w: u32, h: u32) -> Vec<u8> {
    let (fw, fh) = (frame.width().max(1), frame.height().max(1));
    let scale = (w as f64 / fw as f64).min(h as f64 / fh as f64);
    let sw = (((fw as f64 * scale) / 2.0).round() as u32 * 2).clamp(2, w);
    let sh = (((fh as f64 * scale) / 2.0).round() as u32 * 2).clamp(2, h);
    let scaled = frame.scale(sw as i32, sh as i32);
    let (sy, su, sv) = scaled.strides();
    let (py, pu, pv) = scaled.data();
    let mut out = black_frame(w, h);
    let (ox, oy) = (((w - sw) / 2) & !1, ((h - sh) / 2) & !1);
    let (y_len, c_w) = ((w * h) as usize, (w / 2) as usize);
    for row in 0..sh as usize {
        let dst = (oy as usize + row) * w as usize + ox as usize;
        out[dst..dst + sw as usize].copy_from_slice(&py[row * sy as usize..row * sy as usize + sw as usize]);
    }
    for row in 0..(sh / 2) as usize {
        let base = (oy as usize / 2 + row) * c_w + ox as usize / 2;
        let half = (sw / 2) as usize;
        out[y_len + base..y_len + base + half].copy_from_slice(&pu[row * su as usize..row * su as usize + half]);
        let v0 = y_len + y_len / 4;
        out[v0 + base..v0 + base + half].copy_from_slice(&pv[row * sv as usize..row * sv as usize + half]);
    }
    out
}

// ---------------------------------------------------------------------------
// The one recorder of the app: the live on the stage
// ---------------------------------------------------------------------------

static ACTIVE: LazyLock<Mutex<Option<Arc<Recorder>>>> = LazyLock::new(Default::default);
/// Whose live the stage shows now (set by the UI), and whether the person turned clips on.
static WANTED: LazyLock<Mutex<Option<String>>> = LazyLock::new(Default::default);

/// The UI says whose live is on the stage (`None`: none). Cheap when nothing changed.
pub fn show(user_id: Option<&str>) {
    let mut wanted = WANTED.lock();
    if wanted.as_deref() == user_id {
        return;
    }
    *wanted = user_id.map(str::to_string);
    drop(wanted);
    // A different live (or none): the old recording ends. The new one starts with its first picture.
    if let Some(old) = ACTIVE.lock().take() {
        std::thread::spawn(move || old.stop());
    }
}

/// The recorder of `user_id`'s live, if it is the one on the stage and is being kept.
pub fn active_for(user_id: &str) -> Option<Arc<Recorder>> {
    ACTIVE.lock().as_ref().filter(|r| r.user_id == user_id).cloned()
}

/// A decoded picture of `user_id`'s live (from the receive loop). Starts the recording on the
/// first picture of the live on the stage.
pub fn feed_frame(user_id: &str, frame: &mut I420Buffer) {
    if WANTED.lock().as_deref() != Some(user_id) {
        return;
    }
    let rec = {
        let mut active = ACTIVE.lock();
        match active.as_ref() {
            Some(r) if r.user_id == user_id => r.clone(),
            _ => {
                let Some(helper) = crate::video::find_helper().filter(|h| helper_can_clip(h)) else { return };
                match Recorder::start(&helper, user_id, frame.width(), frame.height()) {
                    Ok(r) => {
                        *active = Some(r.clone());
                        r
                    }
                    Err(e) => {
                        tracing::warn!("replay: couldn't start: {e}");
                        // Not again for this live.
                        *WANTED.lock() = None;
                        return;
                    }
                }
            }
        }
    };
    rec.push_frame(frame);
}

/// Whether my mic is heard by the call now (not muted, not deafened): only then is it in clips.
static MIC_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn set_mic_open(open: bool) {
    MIC_OPEN.store(open, Ordering::Relaxed);
}

/// The call as mixed for the speaker, before my volume or deafen: everyone's voice, the
/// live's sound and the soundboard (`audio::Mixer::pull`, every 10 ms).
pub fn feed_call(samples: &[i16]) {
    if let Some(r) = ACTIVE.lock().as_ref() {
        r.push_sound(samples);
    }
}

/// My processed mic, as sent to the call (`audio`'s DSP loop).
pub fn feed_mic(samples: &[i16]) {
    if !MIC_OPEN.load(Ordering::Relaxed) {
        return;
    }
    if let Some(r) = ACTIVE.lock().as_ref() {
        r.push_mic(samples);
    }
}

/// Whether clips can be made of what the stage shows (a helper that encodes is here).
pub fn available() -> bool {
    crate::video::find_helper().is_some_and(|h| helper_can_clip(&h))
}

/// Leaving the call: nothing is kept.
pub fn stop_all() {
    *WANTED.lock() = None;
    if let Some(old) = ACTIVE.lock().take() {
        std::thread::spawn(move || old.stop());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_size_fits_1280_by_720_with_even_sides() {
        assert_eq!(kept_size(1920, 1080), (1280, 720));
        assert_eq!(kept_size(3440, 1440), (1280, 536));
        assert_eq!(kept_size(1080, 1920), (406, 720));
        assert_eq!(kept_size(853, 479), (854, 480));
    }

    #[test]
    fn finished_pieces_leave_out_the_one_being_written() {
        let dir = std::env::temp_dir().join(format!("replay-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for i in [3u64, 1, 2] {
            std::fs::write(piece_path(&dir, 'v', i), b"x").unwrap();
        }
        std::fs::write(dir.join("a000001.webm"), b"x").unwrap();
        std::fs::write(dir.join("v-clip.txt"), b"x").unwrap();
        assert_eq!(finished_pieces(&dir, 'v'), (vec![1, 2], Some(3)));
        assert_eq!(finished_pieces(&dir, 'a'), (vec![], Some(1)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// With a real helper: `DISSONANCE_FFMPEG=/path/to/helper cargo test -p dissonance-core replay -- --ignored`.
    #[test]
    #[ignore]
    fn records_and_clips_with_the_helper() {
        let helper = PathBuf::from(std::env::var("DISSONANCE_FFMPEG").expect("set DISSONANCE_FFMPEG"));
        assert!(helper_can_clip(&helper), "this helper has no VP8/VP9 or Opus encoder");
        let rec = Recorder::start(&helper, "ana", 640, 360).unwrap();
        let started = Instant::now();
        let mut n = 0u32;
        // 7 s of a picture changing every frame, and a tone.
        while started.elapsed() < Duration::from_secs(7) {
            let mut frame = I420Buffer::new(640, 360);
            let (y, _, _) = frame.data_mut();
            y.fill((n * 7 % 220) as u8 + 16);
            rec.push_frame(&mut frame);
            let tone: Vec<i16> = (0..RATE / 30).map(|i| ((i as f32 * 0.05).sin() * 8000.0) as i16).collect();
            rec.push_sound(&tone);
            // My mic, mixed on top of the call.
            rec.push_mic(&vec![1500i16; (RATE / 30) as usize]);
            n += 1;
            std::thread::sleep(Duration::from_millis(33));
        }
        assert!(rec.seconds() >= 4, "pieces kept: {} s", rec.seconds());
        let out = rec.dir.join("clip-out.webm");
        let seconds = rec.clip(&out).unwrap();
        let size = std::fs::metadata(&out).unwrap().len();
        let info = crate::video::probe(&helper, &out).unwrap();
        eprintln!("clip: {seconds} s, {size} bytes, {info:?}");
        assert!(seconds >= 4 && size > 10_000 && info.has_sound);
        assert!(info.duration.is_some_and(|d| (d - seconds as f64).abs() < 1.5), "{info:?}");
        // VP9 when the helper has it (under half VP8's size).
        let described = crate::video::command(&helper).args(["-hide_banner", "-i"]).arg(&out).stderr(Stdio::piped()).output().unwrap();
        let described = String::from_utf8_lossy(&described.stderr);
        let vp9 = VP9.load(Ordering::Relaxed);
        eprintln!("VP9 in this helper: {vp9}");
        assert!(described.contains(if vp9 { "Video: vp9" } else { "Video: vp8" }), "{described}");
        let dir = rec.dir.clone();
        rec.stop();
        assert!(!dir.exists(), "the pieces are deleted");
    }

    #[test]
    fn black_is_black() {
        let f = black_frame(4, 2);
        assert_eq!(f.len(), 12);
        assert_eq!(&f[..8], &[16; 8]);
        assert_eq!(&f[8..], &[128; 4]);
    }
}
