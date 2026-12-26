//! Video plumbing for voice rooms: native screen capture → LiveKit source,
//! remote video tracks → RGBA frames the UI uploads as textures.
//!
//! Frames never go through the main store mutex or version counter: they
//! live on a separate [`VideoBoard`] the UI polls at its own frame rate.
//! Capture runs on a dedicated OS thread (the libwebrtc desktop capturer is
//! callback-driven and not `Send`); decode runs as one tokio task per
//! subscribed remote track.

use futures_util::StreamExt;
use livekit::webrtc::desktop_capturer::{
    CaptureError, CaptureSource, DesktopCaptureSourceType, DesktopCapturer, DesktopCapturerOptions,
    DesktopFrame,
};
use livekit::webrtc::native::yuv_helper;
use livekit::webrtc::prelude::{I420Buffer, VideoBuffer, VideoFrame, VideoRotation};
use livekit::webrtc::video_source::native::NativeVideoSource;
use livekit::webrtc::video_stream::native::NativeVideoStream;
use livekit::webrtc::video_track::RtcVideoTrack;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Frame board (core → UI)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TileKind {
    Camera,
    Screen,
}

/// One live video surface: a remote track or our own capture preview.
#[derive(Debug, Clone)]
pub struct VideoTile {
    /// Stable key (track sid, or `local:screen` / `local:camera`).
    pub id: String,
    pub user_id: String,
    pub display_name: String,
    pub kind: TileKind,
    pub local: bool,
    pub width: u32,
    pub height: u32,
    /// Tightly packed RGBA8 (`width * height * 4`).
    pub rgba: Arc<Vec<u8>>,
    /// Bumped on every frame; the UI re-uploads only when it moved.
    pub seq: u64,
}

/// Latest frame per tile. Cheap to read: values are `Arc`ed pixel buffers.
#[derive(Default)]
pub struct VideoBoard {
    tiles: Mutex<HashMap<String, VideoTile>>,
    seq: AtomicU64,
}

impl VideoBoard {
    pub fn tiles(&self) -> Vec<VideoTile> {
        let mut v: Vec<VideoTile> = self.tiles.lock().values().cloned().collect();
        // Screens first (they're what people watch), then by name.
        v.sort_by(|a, b| {
            (a.kind != TileKind::Screen, &a.display_name, &a.id)
                .cmp(&(b.kind != TileKind::Screen, &b.display_name, &b.id))
        });
        v
    }

    pub fn is_empty(&self) -> bool {
        self.tiles.lock().is_empty()
    }

    fn put(&self, meta: &TileMeta, width: u32, height: u32, rgba: Vec<u8>) {
        let seq = self.seq.fetch_add(1, Ordering::Relaxed) + 1;
        self.tiles.lock().insert(
            meta.id.clone(),
            VideoTile {
                id: meta.id.clone(),
                user_id: meta.user_id.clone(),
                display_name: meta.display_name.clone(),
                kind: meta.kind,
                local: meta.local,
                width,
                height,
                rgba: Arc::new(rgba),
                seq,
            },
        );
    }

    pub fn remove(&self, id: &str) {
        self.tiles.lock().remove(id);
    }

    pub fn clear(&self) {
        self.tiles.lock().clear();
    }
}

/// Identity of a tile, kept by whoever produces its frames.
#[derive(Debug, Clone)]
pub struct TileMeta {
    pub id: String,
    pub user_id: String,
    pub display_name: String,
    pub kind: TileKind,
    pub local: bool,
}

/// Previews and remote frames are downscaled to this width before the RGBA
/// conversion: the UI never shows them larger, and it bounds texture uploads.
const MAX_TILE_WIDTH: u32 = 1280;

/// I420 → tightly packed RGBA, downscaling to `MAX_TILE_WIDTH` when needed.
fn i420_to_rgba(buf: &mut I420Buffer) -> (u32, u32, Vec<u8>) {
    let (w, h) = (buf.width(), buf.height());
    let scaled;
    let buf: &I420Buffer = if w > MAX_TILE_WIDTH {
        let nh = ((h as u64 * MAX_TILE_WIDTH as u64 / w as u64) as u32).max(2) & !1;
        scaled = buf.scale(MAX_TILE_WIDTH as i32, nh as i32);
        &scaled
    } else {
        buf
    };
    let (w, h) = (buf.width(), buf.height());
    let (sy, su, sv) = buf.strides();
    let (y, u, v) = buf.data();
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    // libyuv's "ABGR" is R,G,B,A in memory order — what egui wants.
    yuv_helper::i420_to_abgr(y, sy, u, su, v, sv, &mut rgba, w * 4, w as i32, h as i32);
    (w, h, rgba)
}

// ---------------------------------------------------------------------------
// Remote video: one decode task per subscribed track
// ---------------------------------------------------------------------------

/// Pumps `track` into the board until the stream ends or the task is aborted.
pub fn spawn_remote_video(
    board: Arc<VideoBoard>,
    track: RtcVideoTrack,
    meta: TileMeta,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut stream = NativeVideoStream::new(track);
        let mut last = (0u32, 0u32);
        while let Some(frame) = stream.next().await {
            let mut i420 = frame.buffer.to_i420();
            let dims = (i420.width(), i420.height());
            if dims != last {
                tracing::info!("remote video {}: receiving {}x{}", meta.id, dims.0, dims.1);
                last = dims;
            }
            // The live on the stage keeps its last seconds for "Clipar" (`replay`).
            if meta.kind == TileKind::Screen {
                crate::replay::feed_frame(&meta.user_id, &mut i420);
            }
            // libyuv conversion is CPU-bound but short; keep it off the
            // async workers anyway so audio-adjacent tasks never stall.
            let res = tokio::task::spawn_blocking(move || i420_to_rgba(&mut i420)).await;
            if let Ok((w, h, rgba)) = res {
                board.put(&meta, w, h, rgba);
            }
        }
        board.remove(&meta.id);
    })
}

// ---------------------------------------------------------------------------
// Screen capture
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareKind {
    Screen,
    Window,
    /// Let the OS pick (xdg-desktop-portal on Wayland, SCK picker on macOS).
    SystemPicker,
}

/// Something the user can share, as listed by [`list_share_sources`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareSource {
    pub kind: ShareKind,
    pub id: u64,
    pub title: String,
}

/// True when the only way to capture is through the OS picker (Wayland,
/// macOS): there is nothing to list, the OS dialog is the picker.
pub fn picker_only() -> bool {
    if cfg!(target_os = "linux") {
        std::env::var_os("WAYLAND_DISPLAY").is_some()
    } else {
        cfg!(target_os = "macos")
    }
}

/// Enumerates screens and windows. Blocking but fast (no capture started).
pub fn list_share_sources() -> Vec<ShareSource> {
    if picker_only() {
        return vec![ShareSource {
            kind: ShareKind::SystemPicker,
            id: 0,
            title: "Choose with system picker…".into(),
        }];
    }
    let mut out = Vec::new();
    for (ty, kind) in [
        (DesktopCaptureSourceType::Screen, ShareKind::Screen),
        (DesktopCaptureSourceType::Window, ShareKind::Window),
    ] {
        let Some(cap) = DesktopCapturer::new(DesktopCapturerOptions::new(ty)) else {
            continue;
        };
        for (i, s) in cap.get_source_list().into_iter().enumerate() {
            let title = s.title();
            let title = if title.trim().is_empty() {
                match kind {
                    ShareKind::Screen => format!("Screen {}", i + 1),
                    _ => format!("Window {}", s.id()),
                }
            } else {
                title
            };
            out.push(ShareSource { kind, id: s.id(), title });
        }
    }
    out
}

/// A small still of a screen or window for the share picker.
#[derive(Clone)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    /// Tightly packed RGBA8.
    pub rgba: Vec<u8>,
}

/// Grabs one frame of `source`, at most `max_w` wide (like Electron's
/// `desktopCapturer` thumbnails). None when it can't be captured (a
/// minimized window, the system picker) or no frame came within ~0.5 s.
pub fn share_thumbnail(source: &ShareSource, max_w: u32) -> Option<Thumbnail> {
    let ty = match source.kind {
        ShareKind::Screen => DesktopCaptureSourceType::Screen,
        ShareKind::Window => DesktopCaptureSourceType::Window,
        ShareKind::SystemPicker => return None,
    };
    let mut capturer = DesktopCapturer::new(DesktopCapturerOptions::new(ty))?;
    let selected = capturer.get_source_list().into_iter().find(|s| s.id() == source.id)?;
    let out: Arc<Mutex<Option<Thumbnail>>> = Arc::new(Mutex::new(None));
    let slot = out.clone();
    capturer.start_capture(Some(selected), move |res: Result<DesktopFrame, CaptureError>| {
        if let Ok(frame) = res {
            if frame.width() > 1 && frame.height() > 1 {
                let (w, h, stride) = (frame.width() as u32, frame.height() as u32, frame.stride());
                *slot.lock() = Some(shrink_bgra(frame.data(), w, h, stride, max_w));
            }
        }
    });
    // The first calls can come back "temporary" while the capturer warms up.
    for _ in 0..20 {
        capturer.capture_frame();
        if out.lock().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let thumb = out.lock().take();
    thumb
}

/// Box-filters a BGRA frame down to at most `max_w` wide, as RGBA.
fn shrink_bgra(data: &[u8], w: u32, h: u32, stride: u32, max_w: u32) -> Thumbnail {
    let tw = w.min(max_w.max(1));
    let th = ((h as u64 * tw as u64) / w as u64).max(1) as u32;
    let mut rgba = Vec::with_capacity((tw * th * 4) as usize);
    for ty in 0..th {
        let (y0, y1) = (ty * h / th, ((ty + 1) * h / th).max(ty * h / th + 1));
        for tx in 0..tw {
            let (x0, x1) = (tx * w / tw, ((tx + 1) * w / tw).max(tx * w / tw + 1));
            let (mut b, mut g, mut r, mut n) = (0u32, 0u32, 0u32, 0u32);
            for y in y0..y1.min(h) {
                let row = (y * stride) as usize;
                for x in x0..x1.min(w) {
                    let i = row + (x * 4) as usize;
                    if let Some(px) = data.get(i..i + 3) {
                        b += px[0] as u32;
                        g += px[1] as u32;
                        r += px[2] as u32;
                        n += 1;
                    }
                }
            }
            let n = n.max(1);
            rgba.extend_from_slice(&[(r / n) as u8, (g / n) as u8, (b / n) as u8, 255]);
        }
    }
    Thumbnail { width: tw, height: th, rgba }
}

// ---------------------------------------------------------------------------
// Shared capture plumbing (screen + camera)
// ---------------------------------------------------------------------------

type FirstFrameTx = tokio::sync::oneshot::Sender<anyhow::Result<(u32, u32)>>;

/// Where a capture thread delivers I420 frames: first-frame handshake, the
/// LiveKit source (once the publisher created it), and the local preview.
struct FrameSink {
    slot: Arc<Mutex<Option<NativeVideoSource>>>,
    board: Arc<VideoBoard>,
    preview: TileMeta,
    preview_every: u64,
    frames: u64,
    first_tx: Option<FirstFrameTx>,
}

impl FrameSink {
    /// Reports a startup failure (no-op once the first frame went out).
    fn fail(&mut self, e: anyhow::Error) {
        if let Some(tx) = self.first_tx.take() {
            let _ = tx.send(Err(e));
        }
    }

    fn push(&mut self, mut i420: I420Buffer) {
        let (w, h) = (i420.width(), i420.height());
        if let Some(tx) = self.first_tx.take() {
            let _ = tx.send(Ok((w, h)));
        }
        let Some(src) = self.slot.lock().clone() else { return };
        self.frames += 1;
        if self.frames % self.preview_every == 1 {
            let (pw, ph, rgba) = i420_to_rgba(&mut i420);
            self.board.put(&self.preview, pw, ph, rgba);
        }
        src.capture_frame(&VideoFrame {
            rotation: VideoRotation::VideoRotation0,
            timestamp_us: 0,
            frame_metadata: None,
            buffer: i420,
        });
    }
}

/// A running capture thread feeding a LiveKit source.
pub struct Capture {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    pub source: NativeVideoSource,
    pub width: u32,
    pub height: u32,
}

impl Capture {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            // The loops wake at least once per frame interval.
            let _ = t.join();
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Spawns `body` on a named thread and waits (async, up to `timeout`) for
/// its first frame, whose size sizes the LiveKit source.
async fn run_capture(
    name: &str,
    is_screencast: bool,
    board: Arc<VideoBoard>,
    preview: TileMeta,
    preview_every: u64,
    timeout: Duration,
    body: impl FnOnce(Arc<AtomicBool>, FrameSink) + Send + 'static,
) -> anyhow::Result<Capture> {
    let stop = Arc::new(AtomicBool::new(false));
    let slot: Arc<Mutex<Option<NativeVideoSource>>> = Arc::new(Mutex::new(None));
    let (first_tx, first_rx) = tokio::sync::oneshot::channel();

    let sink = FrameSink {
        slot: slot.clone(),
        board: board.clone(),
        preview: preview.clone(),
        preview_every,
        frames: 0,
        first_tx: Some(first_tx),
    };
    let thread = {
        let stop = stop.clone();
        std::thread::Builder::new().name(name.into()).spawn(move || {
            body(stop, sink);
            board.remove(&preview.id);
        })?
    };

    let dims = match tokio::time::timeout(timeout, first_rx).await {
        Ok(Ok(Ok(dims))) => Ok(dims),
        Ok(Ok(Err(e))) => Err(e),
        Ok(Err(_)) => Err(anyhow::anyhow!("capture ended before the first frame")),
        Err(_) => Err(anyhow::anyhow!("no frame arrived (cancelled?)")),
    };
    let (width, height) = match dims {
        Ok(d) => d,
        Err(e) => {
            stop.store(true, Ordering::Relaxed);
            let _ = thread.join();
            return Err(e);
        }
    };

    let video_source = NativeVideoSource::new(
        livekit::webrtc::video_source::VideoResolution { width, height },
        is_screencast,
    );
    *slot.lock() = Some(video_source.clone());
    Ok(Capture { stop, thread: Some(thread), source: video_source, width, height })
}

// ---------------------------------------------------------------------------
// Screen capture
// ---------------------------------------------------------------------------

/// OS pickers wait on the user.
const PICKER_TIMEOUT: Duration = Duration::from_secs(90);

/// The size a `w`x`h` picture is sent at: itself when it fits the camera's
/// 720p limit (in either orientation), else scaled down keeping its shape.
pub fn video_limit_size(w: u32, h: u32) -> (u32, u32) {
    use crate::config::{VIDEO_LONG_SIDE, VIDEO_SHORT_SIDE};
    fit_within(w, h, (VIDEO_LONG_SIDE, VIDEO_SHORT_SIDE))
}

/// `w`x`h` scaled down (shape kept, even sides) to fit `(long, short)` in
/// either orientation; untouched when it already fits.
pub fn fit_within(w: u32, h: u32, (max_long, max_short): (u32, u32)) -> (u32, u32) {
    let (long, short) = (w.max(h), w.min(h));
    if long <= max_long && short <= max_short {
        return (w, h);
    }
    // Shrink by the tighter of the two limits.
    let (num, den) = if long as u64 * max_short as u64 > short as u64 * max_long as u64 {
        (max_long as u64, long as u64)
    } else {
        (max_short as u64, short as u64)
    };
    let side = |v: u32| (((v as u64 * num / den) as u32) / 2 * 2).max(2);
    (side(w), side(h))
}

/// Scales a frame down to `limit` (`None`: sent as it is); frames that fit
/// pass untouched.
fn limit_video(mut frame: I420Buffer, limit: Option<(u32, u32)>) -> I420Buffer {
    let Some(limit) = limit else { return frame };
    let (w, h) = (frame.width(), frame.height());
    let (lw, lh) = fit_within(w, h, limit);
    if (lw, lh) == (w, h) {
        frame
    } else {
        frame.scale(lw as i32, lh as i32)
    }
}

/// Starts capturing `source` at `fps`, scaled down to `limit` (the live's
/// quality, `LiveQuality::limit`) when bigger; frames also preview into `board`.
pub async fn start_screen_capture(
    source: ShareSource,
    board: Arc<VideoBoard>,
    preview: TileMeta,
    fps: u32,
    limit: Option<(u32, u32)>,
) -> anyhow::Result<Capture> {
    run_capture("screen-capture", true, board, preview, 6, PICKER_TIMEOUT, move |stop, sink| {
        screen_thread(source, fps, limit, stop, sink)
    })
    .await
}

fn screen_thread(source: ShareSource, fps: u32, limit: Option<(u32, u32)>, stop: Arc<AtomicBool>, mut sink: FrameSink) {
    yield_to_games();
    let ty = match source.kind {
        ShareKind::Screen => DesktopCaptureSourceType::Screen,
        ShareKind::Window => DesktopCaptureSourceType::Window,
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        ShareKind::SystemPicker => DesktopCaptureSourceType::Generic,
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        ShareKind::SystemPicker => DesktopCaptureSourceType::Screen,
    };
    // The picker opens with the capture; the sound needs to hear what is chosen in it.
    #[cfg(target_os = "macos")]
    crate::screen_audio::watch_picker();
    let mut opts = DesktopCapturerOptions::new(ty);
    opts.set_include_cursor(true);
    let Some(mut capturer) = DesktopCapturer::new(opts) else {
        sink.fail(anyhow::anyhow!("screen capture is not available here"));
        return;
    };

    let selected: Option<CaptureSource> = match source.kind {
        ShareKind::SystemPicker => None,
        _ => match capturer.get_source_list().into_iter().find(|s| s.id() == source.id) {
            Some(s) => Some(s),
            None => {
                sink.fail(anyhow::anyhow!("“{}” is gone", source.title));
                return;
            }
        },
    };

    let cb_stop = stop.clone();
    capturer.start_capture(selected, move |res: Result<DesktopFrame, CaptureError>| {
        let frame = match res {
            Ok(f) => f,
            Err(CaptureError::Temporary) => return,
            Err(CaptureError::Permanent) => {
                tracing::warn!("screen capture failed permanently");
                sink.fail(anyhow::anyhow!("screen capture was denied or failed"));
                cb_stop.store(true, Ordering::Relaxed);
                return;
            }
        };
        let (w, h) = (frame.width(), frame.height());
        if w < 2 || h < 2 {
            return;
        }
        // Desktop frames are BGRA in memory, i.e. libyuv "ARGB".
        let mut i420 = I420Buffer::new(w as u32, h as u32);
        {
            let (sy, su, sv) = i420.strides();
            let (y, u, v) = i420.data_mut();
            yuv_helper::argb_to_i420(frame.data(), frame.stride(), y, sy, u, su, v, sv, w, h);
        }
        sink.push(limit_video(i420, limit));
    });

    let interval = Duration::from_micros(1_000_000 / fps.clamp(1, 120) as u64);
    let mut next = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        capturer.capture_frame();
        next += interval;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now; // fell behind: don't burst
        }
    }
    tracing::info!("screen capture thread stopped");
}

/// Copying and converting each frame of the screen runs a notch below normal priority:
/// with a game on the shared screen and the processor busy, the game goes first (a live
/// may skip a frame; the game must not stutter). The call's sound is not here: its
/// threads run at the system's audio priority.
fn yield_to_games() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        // SAFETY: the pseudo-handle of the calling thread, always valid.
        if unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) } == 0 {
            tracing::debug!("screen capture: could not lower the thread's priority");
        }
    }
}

// ---------------------------------------------------------------------------
// Camera (nokhwa: V4L2 / Media Foundation / AVFoundation)
// ---------------------------------------------------------------------------

/// A webcam as listed by [`list_cameras`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraDevice {
    /// nokhwa index, stringified (`"0"` or a platform path/id).
    pub index: String,
    pub name: String,
}

impl CameraDevice {
    fn nokhwa_index(&self) -> nokhwa::utils::CameraIndex {
        match self.index.parse::<u32>() {
            Ok(i) => nokhwa::utils::CameraIndex::Index(i),
            Err(_) => nokhwa::utils::CameraIndex::String(self.index.clone()),
        }
    }
}

/// Enumerates webcams. Blocking but quick.
pub fn list_cameras() -> Vec<CameraDevice> {
    ensure_camera_permission();
    match nokhwa::query(nokhwa::utils::ApiBackend::Auto) {
        Ok(list) => {
            let mut cams: Vec<CameraDevice> = list
                .into_iter()
                .map(|c| CameraDevice { index: c.index().as_string(), name: c.human_name() })
                .filter(is_capture_node)
                .collect();
            cams.sort_by_key(|c| c.index.parse::<u32>().unwrap_or(u32::MAX));
            cams
        }
        Err(e) => {
            tracing::warn!("camera query failed: {e}");
            Vec::new()
        }
    }
}

/// Linux exposes extra `/dev/videoN` nodes per UVC camera (metadata, H.264
/// side streams). The frame-capture node is the one whose sysfs `index` is 0.
fn is_capture_node(c: &CameraDevice) -> bool {
    if !cfg!(target_os = "linux") {
        return true;
    }
    let Ok(n) = c.index.parse::<u32>() else { return true };
    match std::fs::read_to_string(format!("/sys/class/video4linux/video{n}/index")) {
        Ok(idx) => idx.trim() == "0",
        Err(_) => true,
    }
}

/// macOS gates AVFoundation behind a one-time permission prompt.
fn ensure_camera_permission() {
    #[cfg(target_os = "macos")]
    {
        if !nokhwa::nokhwa_check() {
            let (tx, rx) = std::sync::mpsc::channel();
            nokhwa::nokhwa_initialize(move |ok| {
                let _ = tx.send(ok);
            });
            let _ = rx.recv_timeout(Duration::from_secs(60));
        }
    }
}

/// Requested camera mode: 720p30 if offered, else the nearest the device has.
const CAMERA_WANT: (u32, u32, u32) = (1280, 720, 30);
/// Opening a webcam (and macOS permission) can take a moment.
const CAMERA_TIMEOUT: Duration = Duration::from_secs(20);

/// Starts the webcam (`None` = first device); frames preview into `board`.
pub async fn start_camera_capture(
    device: Option<CameraDevice>,
    board: Arc<VideoBoard>,
    preview: TileMeta,
    blur: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> anyhow::Result<Capture> {
    run_capture("camera-capture", false, board, preview, 2, CAMERA_TIMEOUT, move |stop, sink| {
        camera_thread(device, blur, stop, sink)
    })
    .await
}

fn open_camera(device: Option<CameraDevice>) -> anyhow::Result<nokhwa::Camera> {
    use nokhwa::pixel_format::RgbFormat;
    use nokhwa::utils::{CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType};

    ensure_camera_permission();
    let index = device.map(|d| d.nokhwa_index()).unwrap_or(CameraIndex::Index(0));
    let (w, h, fps) = CAMERA_WANT;
    // MJPEG is how most webcams reach 720p30 over USB 2; fall back to
    // whatever the device prefers if that mode doesn't exist.
    let attempts = [
        RequestedFormatType::Closest(CameraFormat::new_from(w, h, FrameFormat::MJPEG, fps)),
        RequestedFormatType::Closest(CameraFormat::new_from(w, h, FrameFormat::YUYV, fps)),
        RequestedFormatType::AbsoluteHighestFrameRate,
    ];
    let mut last_err = None;
    for want in attempts {
        match nokhwa::Camera::new(index.clone(), RequestedFormat::new::<RgbFormat>(want)) {
            Ok(mut cam) => {
                improve_camera_format(&mut cam, w, h, fps);
                match cam.open_stream() {
                    Ok(()) => return Ok(cam),
                    Err(e) => last_err = Some(e),
                }
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(anyhow::anyhow!(
        "camera unavailable: {}",
        last_err.map(|e| e.to_string()).unwrap_or_default()
    ))
}

/// `Closest` can land on sad modes — a 720p30 camera opening as 720p **1 fps**
/// on Media Foundation — so look at what the device really offers and pick:
/// the resolution nearest the wanted one (smaller punished harder than
/// bigger), the best frame rate up to the wanted (no more: USB bandwidth),
/// MJPEG over YUYV. Switches only when that beats the driver's pick.
fn improve_camera_format(cam: &mut nokhwa::Camera, w: u32, h: u32, fps: u32) {
    use nokhwa::utils::{FrameFormat, RequestedFormat, RequestedFormatType};
    let formats = match cam.compatible_camera_formats() {
        Ok(f) if !f.is_empty() => f,
        _ => return,
    };
    let score = |f: &nokhwa::utils::CameraFormat| {
        let (fw, fh) = (f.resolution().width_x as i64, f.resolution().height_y as i64);
        let want = w as i64 * h as i64;
        let miss = (fw * fh - want).abs() * if fw * fh < want { 4 } else { 1 };
        (
            -miss,
            f.frame_rate().min(fps),
            matches!(f.format(), FrameFormat::MJPEG),
            // Past the wanted rate more is just USB strain; prefer the lowest.
            -(f.frame_rate() as i64),
        )
    };
    let Some(best) = formats
        .iter()
        .filter(|f| matches!(f.format(), FrameFormat::MJPEG | FrameFormat::YUYV))
        .max_by_key(|f| score(f))
        .copied()
    else {
        return;
    };
    let current = cam.camera_format();
    if best != current && score(&best) > score(&current) {
        tracing::info!("camera: {current} is a poor match, switching to {best} (device has {} modes)", formats.len());
        let exact = RequestedFormat::new::<nokhwa::pixel_format::RgbFormat>(RequestedFormatType::Exact(best));
        if let Err(e) = cam.set_camera_requset(exact) {
            tracing::warn!("camera: {best} rejected after all: {e}");
        }
    }
}

fn camera_thread(device: Option<CameraDevice>, blur_on: Arc<AtomicBool>, stop: Arc<AtomicBool>, mut sink: FrameSink) {
    let mut cam = match open_camera(device) {
        Ok(c) => c,
        Err(e) => {
            sink.fail(e);
            return;
        }
    };
    let fmt = cam.camera_format();
    tracing::info!(
        "camera open: {} {}x{} {:?} @{}fps",
        cam.info().human_name(),
        fmt.width(),
        fmt.height(),
        fmt.format(),
        fmt.frame_rate()
    );

    let mut failures = 0u32;
    let (mut n, mut t0) = (0u32, std::time::Instant::now());
    let mut blur: Option<crate::camera_fx::BackgroundBlur> = None;
    // `frame()` blocks for the next frame, pacing the loop at camera rate.
    while !stop.load(Ordering::Relaxed) {
        if n == 300 {
            // The real delivered rate (nokhwa's own report can be wrong).
            tracing::debug!("camera delivering {:.1} fps", n as f32 / t0.elapsed().as_secs_f32());
            (n, t0) = (0, std::time::Instant::now());
        }
        n += 1;
        let buf = match cam.frame() {
            Ok(b) => b,
            Err(e) => {
                failures += 1;
                if failures > 30 {
                    tracing::warn!("camera keeps failing, giving up: {e}");
                    sink.fail(anyhow::anyhow!("camera stopped delivering frames: {e}"));
                    break;
                }
                std::thread::sleep(Duration::from_millis(30));
                continue;
            }
        };
        let res = buf.resolution();
        match camera_to_i420(buf.source_frame_format(), res.width(), res.height(), buf.buffer()) {
            Some(mut i420) => {
                // Background blur, while the setting is on (dropping the
                // stage frees its worker thread and the model).
                if blur_on.load(Ordering::Relaxed) {
                    let fx = blur.get_or_insert_with(crate::camera_fx::BackgroundBlur::new);
                    fx.process(&mut i420);
                } else if blur.is_some() {
                    blur = None;
                }
                failures = 0;
                sink.push(limit_video(i420, Some((crate::config::VIDEO_LONG_SIDE, crate::config::VIDEO_SHORT_SIDE))));
            }
            None => tracing::trace!("dropped undecodable camera frame"),
        }
    }
    let _ = cam.stop_stream();
    tracing::info!("camera capture thread stopped");
}

/// Converts one raw camera frame to I420. `None` for short/corrupt frames.
pub fn camera_to_i420(
    format: nokhwa::utils::FrameFormat,
    w: u32,
    h: u32,
    data: &[u8],
) -> Option<I420Buffer> {
    use nokhwa::utils::FrameFormat;
    if w < 2 || h < 2 {
        return None;
    }
    let (wi, hi) = (w as i32, h as i32);
    match format {
        FrameFormat::MJPEG => {
            use zune_jpeg::zune_core::{colorspace::ColorSpace, options::DecoderOptions};
            let opts = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
            let mut dec = zune_jpeg::JpegDecoder::new_with_options(data, opts);
            let rgba = dec.decode().ok()?;
            let (dw, dh) = dec.dimensions()?;
            let (dw, dh) = (dw as u32, dh as u32);
            if rgba.len() < (dw * dh * 4) as usize {
                return None;
            }
            let mut out = I420Buffer::new(dw, dh);
            let (sy, su, sv) = out.strides();
            let (y, u, v) = out.data_mut();
            // libyuv "ABGR" = R,G,B,A in memory.
            yuv_helper::abgr_to_i420(&rgba, dw * 4, y, sy, u, su, v, sv, dw as i32, dh as i32);
            Some(out)
        }
        FrameFormat::NV12 => {
            let ylen = (w * h) as usize;
            let uvlen = (w * h.div_ceil(2)) as usize;
            if data.len() < ylen + uvlen {
                return None;
            }
            let mut out = I420Buffer::new(w, h);
            let (sy, su, sv) = out.strides();
            let (y, u, v) = out.data_mut();
            yuv_helper::nv12_to_i420(
                &data[..ylen], w, &data[ylen..ylen + uvlen], w, y, sy, u, su, v, sv, wi, hi,
            );
            Some(out)
        }
        FrameFormat::YUYV => {
            if w % 2 != 0 || data.len() < (w * h * 2) as usize {
                return None;
            }
            let mut out = I420Buffer::new(w, h);
            let (sy, su, sv) = out.strides();
            let (y, u, v) = out.data_mut();
            yuyv_to_i420(data, w as usize, h as usize, y, sy as usize, u, su as usize, v, sv as usize);
            Some(out)
        }
        FrameFormat::GRAY => {
            if data.len() < (w * h) as usize {
                return None;
            }
            let mut out = I420Buffer::new(w, h);
            let (sy, _, _) = out.strides();
            let (y, u, v) = out.data_mut();
            for row in 0..h as usize {
                let src = &data[row * w as usize..(row + 1) * w as usize];
                y[row * sy as usize..row * sy as usize + w as usize].copy_from_slice(src);
            }
            u.fill(128);
            v.fill(128);
            Some(out)
        }
        FrameFormat::RAWRGB | FrameFormat::RAWBGR => {
            if data.len() < (w * h * 3) as usize {
                return None;
            }
            let rgb = format == FrameFormat::RAWRGB;
            // Expand to BGRA (libyuv "ARGB").
            let mut bgra = vec![255u8; (w * h * 4) as usize];
            for (px, out) in data.chunks_exact(3).zip(bgra.chunks_exact_mut(4)) {
                let (r, g, b) = if rgb { (px[0], px[1], px[2]) } else { (px[2], px[1], px[0]) };
                out[0] = b;
                out[1] = g;
                out[2] = r;
            }
            let mut out = I420Buffer::new(w, h);
            let (sy, su, sv) = out.strides();
            let (y, u, v) = out.data_mut();
            yuv_helper::argb_to_i420(&bgra, w * 4, y, sy, u, su, v, sv, wi, hi);
            Some(out)
        }
    }
}

/// Packed YUYV (Y0 U Y1 V) → planar I420; chroma averaged over row pairs.
#[allow(clippy::too_many_arguments)]
fn yuyv_to_i420(
    src: &[u8],
    w: usize,
    h: usize,
    y: &mut [u8],
    sy: usize,
    u: &mut [u8],
    su: usize,
    v: &mut [u8],
    sv: usize,
) {
    let src_stride = w * 2;
    for row in 0..h {
        let s = &src[row * src_stride..(row + 1) * src_stride];
        let d = &mut y[row * sy..row * sy + w];
        for x in 0..w {
            d[x] = s[x * 2];
        }
    }
    for crow in 0..h.div_ceil(2) {
        let r0 = crow * 2;
        let r1 = (r0 + 1).min(h - 1);
        let s0 = &src[r0 * src_stride..(r0 + 1) * src_stride];
        let s1 = &src[r1 * src_stride..(r1 + 1) * src_stride];
        for cx in 0..w / 2 {
            let i = cx * 4;
            u[crow * su + cx] = ((s0[i + 1] as u16 + s1[i + 1] as u16 + 1) / 2) as u8;
            v[crow * sv + cx] = ((s0[i + 3] as u16 + s1[i + 3] as u16 + 1) / 2) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn video_is_limited_to_720p() {
        use super::video_limit_size as fit;
        // Fits: untouched, in either orientation.
        assert_eq!(fit(1280, 720), (1280, 720));
        assert_eq!(fit(720, 1280), (720, 1280));
        assert_eq!(fit(640, 360), (640, 360));
        // Bigger: shrunk to fit 1280x720.
        assert_eq!(fit(1920, 1080), (1280, 720));
        assert_eq!(fit(1080, 1920), (720, 1280));
        assert_eq!(fit(3840, 2160), (1280, 720));
        assert_eq!(fit(2560, 1440), (1280, 720));
        // Ultrawide: the width is the tighter limit.
        let (w, h) = fit(3440, 1440);
        assert!(w <= 1280 && h <= 720 && w % 2 == 0 && h % 2 == 0, "{w}x{h}");
        // A 4:3 camera mode: the height is the tighter limit.
        assert_eq!(fit(1600, 1200), (960, 720));
    }

    #[test]
    fn screen_is_scaled_to_the_chosen_quality() {
        use super::fit_within;
        use crate::config::LiveQuality;
        let p1080 = LiveQuality::P1080.limit().unwrap();
        assert_eq!(fit_within(1920, 1080, p1080), (1920, 1080));
        assert_eq!(fit_within(2560, 1440, p1080), (1920, 1080));
        assert_eq!(fit_within(3840, 2160, p1080), (1920, 1080));
        assert_eq!(fit_within(2560, 1440, LiveQuality::P720.limit().unwrap()), (1280, 720));
        assert_eq!(LiveQuality::Original.limit(), None);
    }

    use super::*;
    use nokhwa::utils::FrameFormat;

    #[test]
    fn thumbnails_average_bgra_into_rgba() {
        // 4x2 BGRA, rows padded to 20 bytes: left half blue, right half red.
        let mut data = vec![0u8; 40];
        for y in 0..2 {
            for x in 0..4 {
                let i = y * 20 + x * 4;
                let (b, r) = if x < 2 { (200, 0) } else { (0, 100) };
                data[i..i + 4].copy_from_slice(&[b, 0, r, 255]);
            }
        }
        let t = shrink_bgra(&data, 4, 2, 20, 2);
        assert_eq!((t.width, t.height), (2, 1));
        assert_eq!(t.rgba, vec![0, 0, 200, 255, 100, 0, 0, 255]);
        // Never wider than the source.
        assert_eq!(shrink_bgra(&data, 4, 2, 20, 320).width, 4);
    }

    #[test]
    fn yuyv_converts_planes() {
        // 4x2 frame: Y ramps, U=100, V=200 everywhere.
        let (w, h) = (4u32, 2u32);
        let mut src = Vec::new();
        for row in 0..h {
            for pair in 0..w / 2 {
                let y0 = (row * 10 + pair * 2) as u8;
                src.extend_from_slice(&[y0, 100, y0 + 1, 200]);
            }
        }
        let out = camera_to_i420(FrameFormat::YUYV, w, h, &src).expect("converts");
        let (sy, su, _) = out.strides();
        let (y, u, v) = out.data();
        assert_eq!(&y[..4], &[0, 1, 2, 3]);
        assert_eq!(&y[sy as usize..sy as usize + 4], &[10, 11, 12, 13]);
        assert_eq!(&u[..2], &[100, 100]);
        assert_eq!(&v[..2], &[200, 200]);
        assert_eq!(su, 2);
    }

    #[test]
    fn short_frames_are_rejected() {
        assert!(camera_to_i420(FrameFormat::YUYV, 4, 2, &[0; 8]).is_none());
        assert!(camera_to_i420(FrameFormat::NV12, 4, 2, &[0; 8]).is_none());
        assert!(camera_to_i420(FrameFormat::MJPEG, 4, 2, b"not a jpeg").is_none());
    }

    #[test]
    fn gray_fills_neutral_chroma() {
        let out = camera_to_i420(FrameFormat::GRAY, 2, 2, &[7, 8, 9, 10]).unwrap();
        let (y, u, v) = out.data();
        assert_eq!(y[0], 7);
        assert_eq!((u[0], v[0]), (128, 128));
    }
}
