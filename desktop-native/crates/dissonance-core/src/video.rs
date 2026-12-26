//! Video attachments played inside the chat.
//!
//! The decoding is done by a helper program that ships next to the app: a
//! small ffmpeg (`desktop-native/packaging/ffmpeg`). It reads the downloaded
//! file and writes raw frames, or raw sound, to its output; this module
//! starts it and reads that. A damaged file can only take the helper down.
//!
//! Two helpers run per video: one for the picture ([`Frames`]) and one for
//! the sound ([`Sound`]). The sound goes through the chat's audio player
//! (`crate::player`), whose clock leads: frames are shown when the speaker
//! reaches their time. Jumping to another position starts both again there.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use livekit::webrtc::native::yuv_helper;

/// Frames wider than this are scaled down by the helper (as call video is).
pub const MAX_WIDTH: u32 = 1280;
/// Videos faster than this are played at this rate.
const MAX_FPS: f64 = 60.0;

#[cfg(windows)]
const HELPER: &str = "dissonance-ffmpeg.exe";
#[cfg(not(windows))]
const HELPER: &str = "dissonance-ffmpeg";

/// Where the helper is, if this install has one: next to the app (or in
/// `../lib/dissonance`, where the `.deb` puts it), then `DISSONANCE_FFMPEG`,
/// then, outside Windows, the system's `ffmpeg`.
pub fn find_helper() -> Option<PathBuf> {
    if let Some(p) = bundled_helper() {
        return Some(p);
    }
    if let Some(p) = std::env::var_os("DISSONANCE_FFMPEG").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    #[cfg(not(windows))]
    if let Some(p) = std::env::var_os("PATH").and_then(|path| std::env::split_paths(&path).map(|d| d.join("ffmpeg")).find(|p| p.is_file())) {
        return Some(p);
    }
    None
}

/// The helper that came with this install, if one did.
pub fn bundled_helper() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    [dir.join(HELPER), dir.join("../lib/dissonance").join(HELPER)].into_iter().find(|p| p.is_file())
}

/// What the helper says about a file before playing it.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    /// Seconds; some files don't say (a browser's recording, for one).
    pub duration: Option<f64>,
    /// Frames per second the picture is played at.
    pub fps: f64,
    pub has_sound: bool,
}

/// Asks the helper what `file` is. An error when it has no picture it can decode.
pub fn probe(helper: &Path, file: &Path) -> anyhow::Result<Info> {
    // With no output named the helper prints what it found and leaves.
    let out = command(helper).args(["-hide_banner", "-nostdin", "-i"]).arg(file).stdout(Stdio::null()).stderr(Stdio::piped()).output()?;
    parse_probe(&String::from_utf8_lossy(&out.stderr)).ok_or_else(|| anyhow::anyhow!("not a video the helper can read"))
}

/// Reads ffmpeg's description of an input (`Duration: …`, `Stream #…`).
/// `None` when there is no picture.
fn parse_probe(text: &str) -> Option<Info> {
    let mut duration = None;
    let mut fps = None;
    let mut has_sound = false;
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("Duration:") {
            duration = parse_clock(rest.split(',').next().unwrap_or("").trim());
        } else if line.starts_with("Stream #") {
            if line.contains(": Audio:") {
                has_sound = true;
            } else if line.contains(": Video:") && !line.contains("(attached pic)") && fps.is_none() {
                // "…, 30 fps, 30 tbr, …": the average rate, else the base one.
                let rate = |unit: &str| line.split(", ").find_map(|part| part.trim().strip_suffix(unit)?.trim().parse::<f64>().ok());
                let found = rate(" fps").or_else(|| rate(" tbr")).filter(|f| f.is_finite() && *f >= 1.0);
                fps = Some(found.unwrap_or(30.0).min(MAX_FPS));
            }
        }
    }
    Some(Info { duration, fps: fps?, has_sound })
}

/// `HH:MM:SS.cc` in seconds.
fn parse_clock(s: &str) -> Option<f64> {
    let mut parts = s.split(':');
    let (h, m, sec) = (parts.next()?.parse::<f64>().ok()?, parts.next()?.parse::<f64>().ok()?, parts.next()?.parse::<f64>().ok()?);
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// The helper, with no console window and nothing to read from us.
pub(crate) fn command(helper: &Path) -> Command {
    let mut c = Command::new(helper);
    c.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// A running helper and its output; ended when dropped.
struct Proc {
    child: Child,
    out: BufReader<ChildStdout>,
}

impl Proc {
    fn start(mut cmd: Command) -> anyhow::Result<Self> {
        let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let out = child.stdout.take().ok_or_else(|| anyhow::anyhow!("no output pipe"))?;
        Ok(Self { child, out: BufReader::with_capacity(1 << 16, out) })
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The picture of a file from `start` on, one frame at a time.
pub struct Frames {
    proc: Proc,
    pub width: u32,
    pub height: u32,
    fps: f64,
    start: f64,
    /// Frames read so far.
    count: u64,
    /// The last frame read: the Y plane, then U and V at half size.
    yuv: Vec<u8>,
}

impl Frames {
    /// Starts the helper on `file` at `start` seconds.
    pub fn open(helper: &Path, file: &Path, start: f64, fps: f64) -> anyhow::Result<Self> {
        let start = start.max(0.0);
        // Even sizes (4:2:0), never wider than MAX_WIDTH, and BT.601 limited
        // range whatever the file uses: what the conversion in `rgba` expects.
        let filter = format!("scale=w='trunc(min({MAX_WIDTH},iw)/2)*2':h=-2:out_color_matrix=bt601:out_range=tv,format=yuv420p");
        let mut cmd = command(helper);
        cmd.args(["-v", "error", "-nostdin", "-ss", &format!("{start:.3}"), "-i"])
            .arg(file)
            .args(["-an", "-sn", "-vf", &filter, "-r", &format!("{fps:.3}"), "-f", "yuv4mpegpipe", "-"]);
        let mut proc = Proc::start(cmd)?;
        // "YUV4MPEG2 W640 H360 F30:1 Ip A1:1 C420jpeg …"
        let mut header = String::new();
        proc.out.read_line(&mut header)?;
        let size = |key: char| header.split_whitespace().skip(1).find_map(|t| t.strip_prefix(key)?.parse::<u32>().ok());
        let (width, height) = match (header.starts_with("YUV4MPEG2 "), size('W'), size('H')) {
            (true, Some(w), Some(h)) if w >= 2 && h >= 2 && w <= MAX_WIDTH && h <= 8 * MAX_WIDTH => (w, h),
            _ => anyhow::bail!("no picture from the helper"),
        };
        Ok(Self { proc, width, height, fps, start, count: 0, yuv: vec![0; (width * height * 3 / 2) as usize] })
    }

    /// Reads the next frame and returns its time in the file, in seconds.
    /// `None` at the end (or when the helper stopped).
    pub fn next(&mut self) -> Option<f64> {
        // "FRAME\n", then the three planes.
        let mut line = Vec::with_capacity(8);
        let n = self.proc.out.read_until(b'\n', &mut line).ok()?;
        if n == 0 || !line.starts_with(b"FRAME") {
            return None;
        }
        self.proc.out.read_exact(&mut self.yuv).ok()?;
        let at = self.start + self.count as f64 / self.fps;
        self.count += 1;
        Some(at)
    }

    /// The last frame read as tightly packed RGBA.
    pub fn rgba(&self) -> Vec<u8> {
        let (w, h) = (self.width, self.height);
        let (y, uv) = self.yuv.split_at((w * h) as usize);
        let (u, v) = uv.split_at((w * h / 4) as usize);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        // libyuv's "ABGR" is R,G,B,A in memory order: what egui wants.
        yuv_helper::i420_to_abgr(y, w, u, w / 2, v, w / 2, &mut rgba, w * 4, w as i32, h as i32);
        rgba
    }
}

/// The sound of a video, for the chat's audio player: interleaved stereo
/// from the helper, or silence for as long as the picture lasts when the
/// file has no sound (the speaker's clock is what the picture follows).
pub struct Sound {
    helper: PathBuf,
    file: PathBuf,
    /// The file has a sound track.
    with_sound: bool,
    /// Still reading it (false once it ended: the rest is silence).
    has_sound: bool,
    pub duration: Option<f64>,
    /// Where the current run started, in seconds.
    at: f64,
    /// Stereo frames handed out since `at`.
    produced: u64,
    proc: Option<Proc>,
    /// Bytes of a sample cut by the end of a read.
    rest: Vec<u8>,
    /// Set by whoever reads the picture when it has no more frames.
    picture_over: Arc<AtomicBool>,
    pub ended: bool,
}

impl Sound {
    pub fn new(helper: &Path, file: &Path, info: &Info, picture_over: Arc<AtomicBool>) -> Self {
        Self {
            helper: helper.into(),
            file: file.into(),
            with_sound: info.has_sound,
            has_sound: info.has_sound,
            duration: info.duration,
            at: 0.0,
            produced: 0,
            proc: None,
            rest: Vec::new(),
            picture_over,
            ended: false,
        }
    }

    /// Adds the next piece of interleaved stereo at `rate` to `out`.
    /// `false` at the end.
    pub fn decode_into(&mut self, rate: u32, out: &mut Vec<f32>) -> anyhow::Result<bool> {
        if self.has_sound {
            if self.proc.is_none() {
                let mut cmd = command(&self.helper);
                cmd.args(["-v", "error", "-nostdin", "-ss", &format!("{:.3}", self.at), "-i"])
                    .arg(&self.file)
                    .args(["-vn", "-sn", "-ac", "2", "-ar", &rate.to_string(), "-f", "f32le", "-"]);
                self.proc = Some(Proc::start(cmd)?);
            }
            let proc = self.proc.as_mut().expect("started above");
            let mut buf = std::mem::take(&mut self.rest);
            let had = buf.len();
            buf.resize(had + 16 * 1024, 0);
            let n = proc.out.read(&mut buf[had..])?;
            if n > 0 {
                buf.truncate(had + n);
                // Whole stereo frames only; the cut one waits for the next read.
                let whole = buf.len() / 8 * 8;
                out.extend(buf[..whole].chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])));
                self.produced += (whole / 8) as u64;
                self.rest = buf.split_off(whole);
                return Ok(true);
            }
            // The sound ended; the picture may go on, in silence.
            self.has_sound = false;
            self.proc = None;
        }
        let now = self.at + self.produced as f64 / rate as f64;
        // A file that doesn't say how long it is lasts as long as its picture.
        let over = self.duration.is_some_and(|d| now >= d);
        if over || self.picture_over.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let frames = (rate / 50).max(1) as usize;
        out.extend(std::iter::repeat_n(0.0, frames * 2));
        self.produced += frames as u64;
        Ok(true)
    }

    /// Starts again at `secs`; returns where it landed.
    pub fn seek(&mut self, secs: f64) -> f64 {
        self.proc = None;
        self.rest.clear();
        self.at = secs.max(0.0);
        self.produced = 0;
        self.has_sound = self.with_sound;
        self.ended = false;
        self.at
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The helper to test with; `None` (the test is skipped) on a machine without one.
    pub(crate) fn helper() -> Option<PathBuf> {
        let found = find_helper();
        if found.is_none() {
            eprintln!("skipped: no video helper here (set DISSONANCE_FFMPEG to one)");
        }
        found
    }

    /// `red-blue.mp4`: 160×90, 30 fps, one second red then one second blue,
    /// with a 440 Hz tone (H.264 + AAC). `silent.webm`: one second of red, no sound (VP8).
    pub(crate) fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
    }

    /// The pixel in the middle of the last frame read.
    fn middle(f: &Frames) -> [u8; 3] {
        let rgba = f.rgba();
        assert_eq!(rgba.len(), (f.width * f.height * 4) as usize);
        let i = ((f.height / 2 * f.width + f.width / 2) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    }

    #[test]
    fn reads_ffmpegs_description_of_a_file() {
        let mp4 = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'a.mp4':\n  Duration: 00:01:04.50, start: 0.000000, bitrate: 891 kb/s\n  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(progressive), 640x360 [SAR 1:1 DAR 16:9], 809 kb/s, 29.97 fps, 30 tbr, 15360 tbn (default)\n  Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 48000 Hz, mono, fltp, 70 kb/s (default)\n";
        assert_eq!(parse_probe(mp4), Some(Info { duration: Some(64.5), fps: 29.97, has_sound: true }));

        // A browser's recording: no length, no average rate, no sound.
        let webm = "Input #0, matroska,webm, from 'a.webm':\n  Duration: N/A, start: 0.000000, bitrate: N/A\n  Stream #0:0(eng): Video: vp8, yuv420p(progressive), 640x360, SAR 1:1 DAR 16:9, 1k tbr, 1k tbn (default)\n";
        assert_eq!(parse_probe(webm), Some(Info { duration: None, fps: 30.0, has_sound: false }));

        // Faster than we play: capped.
        let fast = "  Duration: 00:00:02.00, start: 0.000000\n  Stream #0:0: Video: h264, yuv420p, 1920x1080, 120 fps, 120 tbr, 90k tbn\n";
        assert_eq!(parse_probe(fast).unwrap().fps, 60.0);

        // No picture: a song, or a song with its cover.
        let song = "  Duration: 00:03:00.00, start: 0.000000\n  Stream #0:0: Audio: aac (LC), 44100 Hz, stereo, fltp\n  Stream #0:1: Video: mjpeg, yuvj420p, 600x600, 90k tbr, 90k tbn (attached pic)\n";
        assert_eq!(parse_probe(song), None);
        assert_eq!(parse_probe("a.txt: Invalid data found when processing input\n"), None);
    }

    #[test]
    fn says_what_a_video_is() {
        let Some(helper) = helper() else { return };
        let info = probe(&helper, &fixture("red-blue.mp4")).unwrap();
        assert!((info.duration.unwrap() - 2.0).abs() < 0.1, "{info:?}");
        assert_eq!(info.fps, 30.0);
        assert!(info.has_sound);
        assert!(!probe(&helper, &fixture("silent.webm")).unwrap().has_sound);
    }

    #[test]
    fn frames_come_in_order_with_their_times_and_colors() {
        let Some(helper) = helper() else { return };
        let mut f = Frames::open(&helper, &fixture("red-blue.mp4"), 0.0, 30.0).unwrap();
        assert_eq!((f.width, f.height), (160, 90));
        assert_eq!(f.next(), Some(0.0));
        let [r, g, b] = middle(&f);
        assert!(r > 200 && g < 60 && b < 60, "the first second is red: {r} {g} {b}");
        let mut count = 1;
        let mut last = 0.0;
        while let Some(at) = f.next() {
            assert!(at > last);
            last = at;
            count += 1;
        }
        assert!((58..=62).contains(&count), "two seconds at 30 fps: {count}");
        assert!((last - 59.0 / 30.0).abs() < 0.1, "{last}");
        let [r, g, b] = middle(&f);
        assert!(b > 200 && r < 60 && g < 60, "the second one is blue: {r} {g} {b}");
    }

    #[test]
    fn starting_in_the_middle_gives_the_frame_of_that_moment() {
        let Some(helper) = helper() else { return };
        let mut f = Frames::open(&helper, &fixture("red-blue.mp4"), 1.2, 30.0).unwrap();
        assert_eq!(f.next(), Some(1.2));
        let [r, _, b] = middle(&f);
        assert!(b > 200 && r < 60, "blue from one second on: {r} {b}");
        let mut count = 1;
        while f.next().is_some() {
            count += 1;
        }
        assert!((22..=26).contains(&count), "0.8 s left: {count}");
    }

    #[test]
    fn the_sound_comes_as_stereo_at_the_rate_asked() {
        let Some(helper) = helper() else { return };
        let file = fixture("red-blue.mp4");
        let info = probe(&helper, &file).unwrap();
        let mut s = Sound::new(&helper, &file, &info, Arc::new(AtomicBool::new(false)));
        let mut out = Vec::new();
        while s.decode_into(44_100, &mut out).unwrap() {}
        assert!((out.len() as i64 - 2 * 2 * 44_100).abs() < 9_000, "2 s of stereo: {}", out.len());
        assert!(out.iter().any(|v| v.abs() > 0.05), "a tone, not silence");

        // From 1.5 s: the last half second.
        assert_eq!(s.seek(1.5), 1.5);
        out.clear();
        while s.decode_into(48_000, &mut out).unwrap() {}
        assert!((out.len() as i64 - 48_000).abs() < 5_000, "{}", out.len());
    }

    #[test]
    fn a_video_without_sound_gets_silence_for_as_long_as_it_lasts() {
        let Some(helper) = helper() else { return };
        let file = fixture("silent.webm");
        let info = probe(&helper, &file).unwrap();
        let mut s = Sound::new(&helper, &file, &info, Arc::new(AtomicBool::new(false)));
        let mut out = Vec::new();
        while s.decode_into(48_000, &mut out).unwrap() {}
        let secs = out.len() as f64 / 2.0 / 48_000.0;
        assert!((secs - info.duration.unwrap()).abs() < 0.05, "{secs} of {:?}", info.duration);
        assert!(out.iter().all(|v| *v == 0.0));

        // With no length in the file, it lasts until the picture is over.
        let over = Arc::new(AtomicBool::new(false));
        let mut s = Sound::new(&helper, &file, &Info { duration: None, ..info }, over.clone());
        out.clear();
        assert!(s.decode_into(48_000, &mut out).unwrap());
        over.store(true, Ordering::Relaxed);
        assert!(!s.decode_into(48_000, &mut out).unwrap());
    }

    #[test]
    fn a_file_that_is_not_a_video_is_refused() {
        let Some(helper) = helper() else { return };
        let file = std::env::temp_dir().join(format!("dissonance-not-a-video-{}.mp4", std::process::id()));
        std::fs::write(&file, b"this is not a video").unwrap();
        assert!(probe(&helper, &file).is_err());
        assert!(Frames::open(&helper, &file, 0.0, 30.0).is_err());
        let _ = std::fs::remove_file(&file);
    }
}
