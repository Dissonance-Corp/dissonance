//! What viewers draw on your shared screen, shown on your real screen (the
//! retired Electron app's annotation overlay): a transparent window over the
//! shared screen or window that ignores the mouse, never takes focus, stays
//! on top, and is excluded from screen capture — otherwise the drawings
//! would be captured and sent back to the viewers. Windows only; on macOS
//! only the pointer below is drawn (`overlay_mac.rs`).
//!
//! Runs on its own thread straight from the store, so it keeps working
//! while the app is minimized or hidden in the tray (when egui doesn't
//! paint). Shown only while you share a screen or window and there is ink.
//!
//! The same kind of window, a small one, is the pointer of whoever controls
//! this computer (controle remoto): an arrow with their name that follows
//! where their mouse is over the live, while the real pointer stays with the
//! person here (`dissonance_core::remote_input::ghost`). Only moved, never
//! redrawn, as it goes.

use dissonance_core::models::Stroke;
#[cfg(any(windows, target_os = "macos"))]
use dissonance_core::store::Store;
#[cfg(windows)]
use std::sync::Arc;

#[cfg(windows)]
pub use win::spawn;

#[cfg(target_os = "macos")]
pub use crate::overlay_mac::spawn;

#[cfg(not(any(windows, target_os = "macos")))]
pub fn spawn(_store: std::sync::Arc<dissonance_core::store::Store>) {}

/// Whose pointer to draw and where its tip goes (physical px; points on a Mac). None hides it.
/// Screenshots: `DISSONANCE_CONTROL_DEMO=ghost` shows one while sharing, with nobody controlling.
#[cfg(any(windows, target_os = "macos"))]
pub fn ghost_target(store: &Store) -> Option<(String, (i32, i32))> {
    let share = store.voice_session()?.share?;
    let demo = crate::shot::Shot::active() && std::env::var("DISSONANCE_CONTROL_DEMO").is_ok_and(|v| v == "ghost");
    let (name, at) = match store.control_view(|c| c.controller.as_ref().map(|c| c.name.clone())) {
        Some(name) => (name, dissonance_core::remote_input::ghost()?),
        None if demo => ("Bruno".to_string(), (0.5, 0.4)),
        None => return None,
    };
    // The same place the clicks go (`remote_input::inject`).
    let bounds = dissonance_core::remote_input::shared_bounds(share.source.kind == dissonance_core::media::ShareKind::Screen, share.source.id)?;
    Some((name, dissonance_core::remote_control::to_pixel(bounds, at.0, at.1)))
}

/// Renders `strokes` over a `w`×`h` area as premultiplied BGRA (what
/// `UpdateLayeredWindow` takes). Points are normalized (0..1) over the
/// shared area; widths are sized for a ~960 px wide tile and scaled by
/// `scale` (physical px per tile px). Laser ink fades over its life and
/// gets a soft glow, like the in-app laser; pen ink fades over its last
/// second when the live has a time for it (`fade`, seconds; 0 = it stays).
#[cfg_attr(not(windows), allow(dead_code))] // only the Windows overlay (and the tests) draw
pub fn render(strokes: &[Stroke], fade_secs: u32, w: usize, h: usize, scale: f32, now_ms: u64, out: &mut Vec<u8>) {
    out.clear();
    out.resize(w * h * 4, 0);
    for s in strokes {
        if s.points.len() < 2 {
            continue;
        }
        let fade = s.opacity(fade_secs, now_ms);
        if fade <= 0.0 {
            continue;
        }
        let rgb = parse_hex(&s.color).unwrap_or([0xF2, 0x3F, 0x43]);
        let pts: Vec<(f32, f32)> = s.points.iter().map(|p| (p.x.clamp(0.0, 1.0) * w as f32, p.y.clamp(0.0, 1.0) * h as f32)).collect();
        let radius = (s.width.clamp(1.0, 24.0) * scale / 2.0).max(0.75);
        if s.is_laser {
            // `shadowBlur: 8 * scale`, roughly: a wider, faint pass first.
            stroke(out, w, h, &pts, radius + 4.0 * scale, rgb, 0.35 * fade);
        }
        stroke(out, w, h, &pts, radius, rgb, fade);
    }
}

/// One polyline with round caps and joins: per pixel, the coverage of the
/// nearest segment (anti-aliased over 1 px), composited once per stroke so
/// overlapping segments don't darken.
#[cfg_attr(not(windows), allow(dead_code))] // only the Windows overlay (and the tests) draw
fn stroke(out: &mut [u8], w: usize, h: usize, pts: &[(f32, f32)], r: f32, rgb: [u8; 3], alpha: f32) {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in pts {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    let pad = r + 1.0;
    let bx0 = ((x0 - pad).floor().max(0.0)) as usize;
    let by0 = ((y0 - pad).floor().max(0.0)) as usize;
    let bx1 = ((x1 + pad).ceil().min(w as f32)) as usize;
    let by1 = ((y1 + pad).ceil().min(h as f32)) as usize;
    if bx0 >= bx1 || by0 >= by1 {
        return;
    }
    let bw = bx1 - bx0;
    let mut cover = vec![0f32; bw * (by1 - by0)];
    for seg in pts.windows(2) {
        let ((ax, ay), (cx, cy)) = (seg[0], seg[1]);
        let sx0 = ((ax.min(cx) - pad).floor().max(bx0 as f32)) as usize;
        let sy0 = ((ay.min(cy) - pad).floor().max(by0 as f32)) as usize;
        let sx1 = ((ax.max(cx) + pad).ceil().min(bx1 as f32)) as usize;
        let sy1 = ((ay.max(cy) + pad).ceil().min(by1 as f32)) as usize;
        let (dx, dy) = (cx - ax, cy - ay);
        let len2 = dx * dx + dy * dy;
        for py in sy0..sy1 {
            for px in sx0..sx1 {
                let (qx, qy) = (px as f32 + 0.5, py as f32 + 0.5);
                let t = if len2 > 0.0 { (((qx - ax) * dx + (qy - ay) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
                let (ex, ey) = (qx - (ax + t * dx), qy - (ay + t * dy));
                let c = (r + 0.5 - (ex * ex + ey * ey).sqrt()).clamp(0.0, 1.0);
                let cell = &mut cover[(py - by0) * bw + (px - bx0)];
                if c > *cell {
                    *cell = c;
                }
            }
        }
    }
    for py in by0..by1 {
        for px in bx0..bx1 {
            let a = cover[(py - by0) * bw + (px - bx0)] * alpha;
            if a <= 0.0 {
                continue;
            }
            // "Over", premultiplied BGRA.
            let i = (py * w + px) * 4;
            let inv = 1.0 - a;
            out[i] = (rgb[2] as f32 * a + out[i] as f32 * inv) as u8;
            out[i + 1] = (rgb[1] as f32 * a + out[i + 1] as f32 * inv) as u8;
            out[i + 2] = (rgb[0] as f32 * a + out[i + 2] as f32 * inv) as u8;
            out[i + 3] = (255.0 * a + out[i + 3] as f32 * inv) as u8;
        }
    }
}

/// The controller's pointer as a picture: how big it is, where the arrow's tip is in it,
/// and where the name is written (its top left).
#[cfg_attr(not(windows), allow(dead_code))] // only the Windows overlay (and the tests) draw
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GhostShape {
    pub w: usize,
    pub h: usize,
    pub tip: (i32, i32),
    pub text: (i32, i32),
}

/// The usual arrow, its tip at 0,0, in pixels at 100%.
#[cfg_attr(not(windows), allow(dead_code))]
const ARROW: [(f32, f32); 7] = [(0.0, 0.0), (0.0, 17.0), (4.6, 13.1), (7.6, 19.6), (10.2, 18.4), (7.3, 12.1), (12.8, 12.1)];

/// Draws the controller's pointer as premultiplied BGRA: an arrow in `rgb` with a white
/// edge and, below and beside it, a pill in the same color with room for a name of
/// `text_w`×`text_h` pixels (written afterwards by the system, which knows every script).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn render_ghost(rgb: [u8; 3], scale: f32, text_w: usize, text_h: usize, out: &mut Vec<u8>) -> GhostShape {
    let margin = (2.0 * scale).ceil();
    let pill_h = text_h as f32 + (6.0 * scale).round();
    let pill_w = text_w as f32 + pill_h;
    let r = pill_h / 2.0;
    let (pill_x, pill_y) = (margin + 11.0 * scale, margin + 17.0 * scale);
    let w = (pill_x + pill_w + margin).ceil() as usize;
    let h = ((pill_y + pill_h).max(margin + 21.0 * scale) + margin).ceil() as usize;
    out.clear();
    out.resize(w * h * 4, 0);
    // The pill: a fat line with round ends.
    stroke(out, w, h, &[(pill_x + r, pill_y + r), (pill_x + pill_w - r, pill_y + r)], r, rgb, 1.0);
    let arrow: Vec<(f32, f32)> = ARROW.iter().map(|(x, y)| (margin + x * scale, margin + y * scale)).collect();
    fill_polygon(out, w, h, &arrow, rgb);
    let mut edge = arrow.clone();
    edge.push(arrow[0]);
    stroke(out, w, h, &edge, (0.8 * scale).max(0.75), [255, 255, 255], 1.0);
    GhostShape {
        w,
        h,
        tip: (margin as i32, margin as i32),
        text: ((pill_x + r).round() as i32, (pill_y + (pill_h - text_h as f32) / 2.0).round() as i32),
    }
}

/// Fills a polygon (even-odd), anti-aliased by 3×3 samples a pixel.
#[cfg_attr(not(windows), allow(dead_code))]
fn fill_polygon(out: &mut [u8], w: usize, h: usize, pts: &[(f32, f32)], rgb: [u8; 3]) {
    let inside = |x: f32, y: f32| {
        let mut odd = false;
        for i in 0..pts.len() {
            let ((ax, ay), (bx, by)) = (pts[i], pts[(i + 1) % pts.len()]);
            if (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax) {
                odd = !odd;
            }
        }
        odd
    };
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in pts {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    let (bx0, by0) = (x0.floor().max(0.0) as usize, y0.floor().max(0.0) as usize);
    let (bx1, by1) = ((x1.ceil() as usize + 1).min(w), (y1.ceil() as usize + 1).min(h));
    for py in by0..by1 {
        for px in bx0..bx1 {
            let hits = (0..9).filter(|n| inside(px as f32 + (0.5 + (n % 3) as f32) / 3.0, py as f32 + (0.5 + (n / 3) as f32) / 3.0)).count();
            if hits == 0 {
                continue;
            }
            // "Over", premultiplied BGRA.
            let a = hits as f32 / 9.0;
            let i = (py * w + px) * 4;
            let inv = 1.0 - a;
            out[i] = (rgb[2] as f32 * a + out[i] as f32 * inv) as u8;
            out[i + 1] = (rgb[1] as f32 * a + out[i + 1] as f32 * inv) as u8;
            out[i + 2] = (rgb[0] as f32 * a + out[i + 2] as f32 * inv) as u8;
            out[i + 3] = (255.0 * a + out[i + 3] as f32 * inv) as u8;
        }
    }
}

#[cfg_attr(not(windows), allow(dead_code))] // only the Windows overlay (and the tests) draw
fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#')?;
    let v = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    match h.len() {
        6 | 8 => Some([v(0)?, v(2)?, v(4)?]),
        3 => {
            let d = |i: usize| u8::from_str_radix(h.get(i..i + 1)?, 16).ok().map(|n| n * 17);
            Some([d(0)?, d(1)?, d(2)?])
        }
        _ => None,
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use dissonance_core::media::ShareKind;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, EnumDisplayDevicesW, EnumDisplayMonitors, GdiFlush,
        GetMonitorInfoW, GetTextExtentPoint32W, MonitorFromPoint, SelectObject, SetBkMode, SetTextColor, TextOutW, AC_SRC_ALPHA,
        AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, DISPLAY_DEVICEW, HBITMAP, HDC, HMONITOR,
        MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTOPRIMARY,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, IsIconic, IsWindow, PeekMessageW, RegisterClassW,
        SetWindowDisplayAffinity, SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow, HWND_TOPMOST, MSG, PM_REMOVE,
        SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WDA_EXCLUDEFROMCAPTURE, WNDCLASSW,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    /// Starts the overlay threads (they live as long as the app): the ink, and the
    /// pointer of whoever controls this computer.
    pub fn spawn(store: Arc<Store>) {
        let ink = store.clone();
        let spawned = std::thread::Builder::new().name("share-overlay".into()).spawn(move || run(&ink));
        if let Err(e) = spawned {
            tracing::warn!("share overlay thread failed to start: {e}");
        }
        let spawned = std::thread::Builder::new().name("ghost-pointer".into()).spawn(move || run_ghost(&store));
        if let Err(e) = spawned {
            tracing::warn!("ghost pointer thread failed to start: {e}");
        }
    }

    /// Screenshot runs can keep the overlays capturable (`DISSONANCE_OVERLAY_CAPTURABLE=1`)
    /// to see them in a desktop capture.
    fn capturable() -> bool {
        crate::shot::Shot::active() && std::env::var_os("DISSONANCE_OVERLAY_CAPTURABLE").is_some()
    }

    /// The pointer of whoever controls this computer, over the shared screen or window.
    fn run_ghost(store: &Store) {
        let Some(hwnd) = create_window("DissonanceGhostPointer", "Dissonance controller pointer") else {
            tracing::warn!("ghost pointer: window not created");
            return;
        };
        // Kept out of the live where Windows can: the person controlling already has their
        // own pointer over the picture. Where it can't, it shows there too, and that is all.
        if !capturable() {
            // SAFETY: our own window, created above.
            unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };
        }
        // What is drawn now (name, dpi, color), its picture and where the window is.
        let mut drawn: Option<(String, u32, [u8; 3])> = None;
        let mut picture: Option<(Surface, GhostShape)> = None;
        let mut at: Option<(i32, i32)> = None;
        loop {
            pump();
            let Some((name, (x, y))) = ghost_target(store) else {
                if at.take().is_some() {
                    // SAFETY: our window.
                    unsafe { ShowWindow(hwnd, SW_HIDE) };
                }
                std::thread::sleep(Duration::from_millis(150));
                continue;
            };
            // SAFETY: our window.
            let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
            let accent = crate::theme::pal().accent;
            let key = (name, dpi, [accent.r(), accent.g(), accent.b()]);
            if drawn.as_ref() != Some(&key) {
                picture = draw_ghost(hwnd, &key.0, dpi as f32 / 96.0, key.2);
                drawn = picture.is_some().then_some(key);
                at = None;
            }
            let Some((_, shape)) = &picture else {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            };
            let pos = (x - shape.tip.0, y - shape.tip.1);
            if at != Some(pos) {
                // SAFETY: our window; moved (and shown) without taking the focus.
                unsafe { SetWindowPos(hwnd, HWND_TOPMOST, pos.0, pos.1, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW) };
                at = Some(pos);
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    /// Draws the pointer with `name` into the window: the arrow and the pill by
    /// `render_ghost`, the name by the system's own text drawing (any script).
    fn draw_ghost(hwnd: HWND, name: &str, scale: f32, rgb: [u8; 3]) -> Option<(Surface, GhostShape)> {
        let text: Vec<u16> = name.chars().take(32).collect::<String>().encode_utf16().collect();
        let face = wide("Segoe UI");
        // SAFETY: plain GDI calls on objects made and freed here; `bits` holds w*h*4 bytes.
        unsafe {
            // 13 px semibold, smoothed in gray (colored smoothing would fringe on the pill).
            let font = CreateFontW(-((13.0 * scale).round() as i32), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr());
            if font.is_null() {
                return None;
            }
            let probe = CreateCompatibleDC(std::ptr::null_mut());
            let mut size = SIZE { cx: 0, cy: 0 };
            if !probe.is_null() {
                let old = SelectObject(probe, font);
                GetTextExtentPoint32W(probe, text.as_ptr(), text.len() as i32, &mut size);
                SelectObject(probe, old);
                DeleteDC(probe);
            }
            let (tw, th) = (size.cx.clamp(0, 600) as usize, size.cy.clamp(0, 100) as usize);
            let mut buf = Vec::new();
            let shape = super::render_ghost(rgb, scale, tw, th, &mut buf);
            let Some(surface) = Surface::new(shape.w, shape.h) else {
                DeleteObject(font);
                return None;
            };
            std::ptr::copy_nonoverlapping(buf.as_ptr(), surface.bits, buf.len().min(shape.w * shape.h * 4));
            let old = SelectObject(surface.dc, font);
            SetBkMode(surface.dc, 1); // transparent: only the letters are painted
            SetTextColor(surface.dc, 0x00FF_FFFF);
            TextOutW(surface.dc, shape.text.0, shape.text.1, text.as_ptr(), text.len() as i32);
            SelectObject(surface.dc, old);
            DeleteObject(font);
            GdiFlush();
            // The system's text leaves its pixels with no alpha; the name's room is all
            // inside the pill, which is opaque.
            for y in shape.text.1.max(0) as usize..(shape.text.1.max(0) as usize + th).min(shape.h) {
                for x in shape.text.0.max(0) as usize..(shape.text.0.max(0) as usize + tw).min(shape.w) {
                    *surface.bits.add((y * shape.w + x) * 4 + 3) = 255;
                }
            }
            surface.show(hwnd, None);
            Some((surface, shape))
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn run(store: &Store) {
        let Some(hwnd) = create_window("DissonanceShareOverlay", "Dissonance drawing overlay") else {
            tracing::warn!("share overlay: window not created");
            return;
        };
        // Without capture exclusion the ink would loop back to the viewers
        // (Windows 10 2004+): then don't show it at all. Screenshot runs can
        // keep it capturable (`DISSONANCE_OVERLAY_CAPTURABLE=1`) to see it
        // in a desktop capture.
        // SAFETY: our own window, created above.
        if !capturable() && unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) } == 0 {
            tracing::warn!("share overlay off: this Windows can't exclude a window from capture");
            return;
        }
        let mut surface: Option<Surface> = None;
        let mut buf = Vec::new();
        let mut shown = false;
        let mut last_key = 0u64;
        let mut ink = 0u64;
        let mut drawn_at = std::time::Instant::now();
        loop {
            pump();
            let Some((rect, strokes, fade, scale)) = target(store, hwnd) else {
                if shown {
                    // SAFETY: our window.
                    unsafe { ShowWindow(hwnd, SW_HIDE) };
                    shown = false;
                    last_key = 0;
                }
                std::thread::sleep(Duration::from_millis(150));
                continue;
            };
            let now = unix_ms();
            // Laser ink, or pen ink in its last second: redrawn every frame while it fades.
            let fading = strokes.iter().any(|s| s.is_laser || s.opacity(fade, now) < 1.0);
            let key = key_of(&rect, &strokes);
            if fading || key != last_key || !shown {
                let (w, h) = ((rect.right - rect.left) as usize, (rect.bottom - rect.top) as usize);
                super::render(&strokes, fade, w, h, scale, now, &mut buf);
                let s = match surface.take() {
                    Some(s) if s.w == w && s.h == h => s,
                    old => {
                        drop(old);
                        match Surface::new(w, h) {
                            Some(s) => s,
                            None => {
                                std::thread::sleep(Duration::from_millis(500));
                                continue;
                            }
                        }
                    }
                };
                s.present(hwnd, &rect, &buf);
                surface = Some(s);
                if !shown {
                    // SAFETY: our window; shown without activating it.
                    unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
                    shown = true;
                }
                last_key = key;
            }
            // Smooth while ink fades; otherwise wait for new ink (at once) or follow the window.
            // A frame at most every 16 ms: a stroke being drawn changes all the time.
            let since = drawn_at.elapsed();
            if since < Duration::from_millis(16) {
                std::thread::sleep(Duration::from_millis(16) - since);
            }
            drawn_at = std::time::Instant::now();
            if fading {
                std::thread::sleep(Duration::from_millis(16));
            } else {
                ink = store.wait_ink(ink, Duration::from_millis(100));
            }
        }
    }

    fn unix_ms() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
    }

    fn key_of(rect: &RECT, strokes: &[Stroke]) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (rect.left, rect.top, rect.right, rect.bottom).hash(&mut h);
        for s in strokes {
            s.id.hash(&mut h);
            s.points.len().hash(&mut h);
        }
        h.finish()
    }

    /// Where to draw and what: the shared screen's monitor or the shared
    /// window's visible frame (physical px), the ink on my share, and the
    /// stroke scale. None hides the overlay.
    fn target(store: &Store, overlay: HWND) -> Option<(RECT, Vec<Stroke>, u32, f32)> {
        let session = store.voice_session()?;
        let share = session.share?;
        // Settings › Voice & video: drawings over my screen turned off.
        if !store.live_settings().draw_overlay {
            return None;
        }
        let me = store.me()?.id;
        let strokes = store.drawings(&me);
        if strokes.is_empty() {
            return None;
        }
        let rect = match share.source.kind {
            ShareKind::Screen => monitor_rect(share.source.id),
            ShareKind::Window => window_rect(share.source.id as usize as HWND)?,
            ShareKind::SystemPicker => return None,
        };
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if w < 2 || h < 2 || w > 16384 || h > 16384 {
            return None;
        }
        // Tile px → physical px: `max(1, css width / 960) * devicePixelRatio`.
        // SAFETY: our window.
        let dpr = (unsafe { GetDpiForWindow(overlay) } as f32 / 96.0).max(1.0);
        let scale = dpr.max(w as f32 / 960.0);
        Some((rect, strokes, store.draw_fade(&me), scale))
    }

    /// The monitor a screen share captures. libwebrtc's screen id is the
    /// display device index (`EnumDisplayDevices`); match its device name to
    /// a monitor, else the primary one.
    fn monitor_rect(id: u64) -> RECT {
        let mut dev: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
        dev.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
        // SAFETY: `dev` is sized and zeroed; a null device name lists adapters.
        let found = u32::try_from(id).ok().is_some_and(|i| unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut dev, 0) } != 0);
        if found {
            let name = dev.DeviceName;
            let mut hit: (Option<RECT>, [u16; 32]) = (None, name);
            unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: isize) -> i32 {
                // SAFETY: `data` is the `hit` tuple below, alive for the call.
                let hit = unsafe { &mut *(data as *mut (Option<RECT>, [u16; 32])) };
                let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
                info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
                if unsafe { GetMonitorInfoW(m, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO) } != 0 && info.szDevice == hit.1 {
                    hit.0 = Some(info.monitorInfo.rcMonitor);
                    return 0;
                }
                1
            }
            // SAFETY: the callback only touches `hit` through `data`.
            unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(each), &mut hit as *mut _ as isize) };
            if let Some(r) = hit.0 {
                return r;
            }
        }
        // SAFETY: plain query.
        let m = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
        let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        // SAFETY: sized struct.
        unsafe { GetMonitorInfoW(m, &mut info) };
        info.rcMonitor
    }

    /// The shared window's visible frame (no drop shadow); None when it's
    /// gone or minimized.
    fn window_rect(hwnd: HWND) -> Option<RECT> {
        // SAFETY: plain queries on a window handle that may be stale.
        unsafe {
            if IsWindow(hwnd) == 0 || IsIconic(hwnd) != 0 {
                return None;
            }
            let mut r: RECT = std::mem::zeroed();
            let ok = DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut r as *mut RECT as *mut _, std::mem::size_of::<RECT>() as u32);
            (ok == 0).then_some(r)
        }
    }

    fn create_window(class: &str, title: &str) -> Option<HWND> {
        let class = wide(class);
        let title = wide(title);
        // SAFETY: standard class registration and window creation.
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(DefWindowProcW),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class.as_ptr(),
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            (!hwnd.is_null()).then_some(hwnd)
        }
    }

    fn pump() {
        // SAFETY: standard message pump for this thread's window.
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    /// A top-down 32-bit DIB in a memory DC, the source of
    /// `UpdateLayeredWindow`.
    struct Surface {
        w: usize,
        h: usize,
        dc: HDC,
        bitmap: HBITMAP,
        bits: *mut u8,
    }

    impl Surface {
        fn new(w: usize, h: usize) -> Option<Self> {
            // SAFETY: DC + DIB creation; freed in Drop.
            unsafe {
                let dc = CreateCompatibleDC(std::ptr::null_mut());
                if dc.is_null() {
                    return None;
                }
                let mut info: BITMAPINFO = std::mem::zeroed();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..std::mem::zeroed()
                };
                let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
                let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
                if bitmap.is_null() || bits.is_null() {
                    DeleteDC(dc);
                    return None;
                }
                SelectObject(dc, bitmap);
                Some(Self { w, h, dc, bitmap, bits: bits as *mut u8 })
            }
        }

        fn present(&self, hwnd: HWND, rect: &RECT, pixels: &[u8]) {
            let n = (self.w * self.h * 4).min(pixels.len());
            // SAFETY: `bits` holds w*h*4 bytes (the DIB).
            unsafe { std::ptr::copy_nonoverlapping(pixels.as_ptr(), self.bits, n) };
            self.show(hwnd, Some((rect.left, rect.top)));
        }

        /// Puts what is in the DIB on the window, at `at` (or where the window is).
        fn show(&self, hwnd: HWND, at: Option<(i32, i32)>) {
            let pos = at.map(|(x, y)| POINT { x, y });
            let size = SIZE { cx: self.w as i32, cy: self.h as i32 };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            // SAFETY: the window is ours; the DC holds the DIB.
            unsafe {
                let pos = pos.as_ref().map_or(std::ptr::null(), |p| p as *const POINT);
                UpdateLayeredWindow(hwnd, std::ptr::null_mut(), pos, &size, self.dc, &src, 0, &blend, ULW_ALPHA);
            }
        }
    }

    impl Drop for Surface {
        fn drop(&mut self) {
            // SAFETY: created in `new`.
            unsafe {
                DeleteObject(self.bitmap);
                DeleteDC(self.dc);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dissonance_core::models::{DrawPoint, LASER_LIFE_MS};

    fn line(laser: bool, created_at: u64) -> Stroke {
        Stroke {
            id: "s".into(),
            points: vec![DrawPoint { x: 0.1, y: 0.5 }, DrawPoint { x: 0.9, y: 0.5 }],
            color: "#ff0000".into(),
            width: 4.0,
            is_laser: laser,
            created_at,
            author: String::new(),
            live: false,
        }
    }

    fn px(buf: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
        let i = (y * w + x) * 4;
        [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
    }

    #[test]
    fn pen_ink_is_opaque_on_the_line_and_clear_elsewhere() {
        let mut buf = Vec::new();
        render(&[line(false, 0)], 0, 100, 40, 1.0, 10_000, &mut buf);
        // BGRA premultiplied: red, full alpha on the line.
        assert_eq!(px(&buf, 100, 50, 20), [0, 0, 255, 255]);
        assert_eq!(px(&buf, 100, 50, 2), [0, 0, 0, 0]);
    }

    #[test]
    fn laser_ink_fades_and_disappears() {
        let mut buf = Vec::new();
        render(&[line(true, 1_000)], 0, 100, 40, 1.0, 2_000, &mut buf);
        let half = px(&buf, 100, 50, 20)[3];
        assert!(half > 60 && half < 230, "half-faded alpha was {half}");
        render(&[line(true, 1_000)], 0, 100, 40, 1.0, 1_000 + LASER_LIFE_MS, &mut buf);
        assert!(buf.iter().all(|b| *b == 0));
    }

    #[test]
    fn pen_ink_with_a_time_fades_over_its_last_second() {
        let mut buf = Vec::new();
        render(&[line(false, 0)], 10, 100, 40, 1.0, 9_500, &mut buf);
        let half = px(&buf, 100, 50, 20)[3];
        assert!(half > 60 && half < 230, "half-faded alpha was {half}");
        render(&[line(false, 0)], 10, 100, 40, 1.0, 10_000, &mut buf);
        assert!(buf.iter().all(|b| *b == 0));
    }

    #[test]
    fn the_controllers_pointer_is_an_arrow_with_room_for_a_name() {
        let mut buf = Vec::new();
        let violet = [0x8B, 0x5C, 0xF6];
        let shape = render_ghost(violet, 1.0, 40, 14, &mut buf);
        assert_eq!(buf.len(), shape.w * shape.h * 4);
        assert_eq!(shape.tip, (2, 2));
        // Inside the arrow, just under its tip: the color, opaque (BGRA).
        assert_eq!(px(&buf, shape.w, 4, 8), [0xF6, 0x5C, 0x8B, 255]);
        // The edge of the arrow is white.
        let [b, g, r, a] = px(&buf, shape.w, 2, 10);
        assert!(b > 200 && g > 200 && r > 200 && a > 200, "{b} {g} {r} {a}");
        // The name's room is all inside the opaque pill.
        let (tx, ty) = (shape.text.0 as usize, shape.text.1 as usize);
        for (x, y) in [(tx, ty), (tx + 39, ty), (tx, ty + 13), (tx + 39, ty + 13), (tx + 20, ty + 7)] {
            assert_eq!(px(&buf, shape.w, x, y), [0xF6, 0x5C, 0x8B, 255], "{x},{y}");
        }
        // Nothing in the corners.
        assert_eq!(px(&buf, shape.w, shape.w - 1, 0)[3], 0);
        assert_eq!(px(&buf, shape.w, 0, shape.h - 1)[3], 0);
        // At 200% it is twice the size, the tip twice as far in.
        let big = render_ghost(violet, 2.0, 80, 28, &mut buf);
        assert_eq!(big.tip, (4, 4));
        assert!(big.w >= shape.w * 2 - 4 && big.h >= shape.h * 2 - 4);
    }

    #[test]
    fn colors_parse() {
        assert_eq!(parse_hex("#7667f5"), Some([0x76, 0x67, 0xF5]));
        assert_eq!(parse_hex("#fff"), Some([255, 255, 255]));
        assert_eq!(parse_hex("red"), None);
    }
}
