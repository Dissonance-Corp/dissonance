//! What the app's taskbar button shows besides its icon (Windows 7 and later).
//!
//! - **Top corner, the overlay** (`ITaskbarList3::SetOverlayIcon`): the unread count
//!   (red disc with the number), like the web's favicon badge. Windows draws one overlay
//!   per button, in a corner it picks, so the call can't have its own there.
//! - **Bottom corner, in the icon itself** (`WM_SETICON`): in a voice channel, the
//!   call's state, so a call left open or a live microphone shows from the taskbar:
//!
//! | State | Icon |
//! | --- | --- |
//! | Sound off | red disc, headphones crossed out |
//! | Microphone muted (or no permission to speak) | red disc, microphone crossed out |
//! | Connecting / reconnecting | yellow disc, microphone |
//! | Microphone sending your voice right now | green disc, microphone |
//! | Connected, silent | dark disc with a green ring and microphone |
//!
//! The same words go to screen readers and to the tray tooltip. Windows may keep the
//! pinned shortcut's icon on the taskbar instead of the window's; the overlay (unread)
//! shows either way.

use dissonance_core::store::{Store, VoiceLink, VoiceSession};

/// What the overlay shows. Only Windows has the taskbar overlay and the tray tooltip;
/// elsewhere the tests use it.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Clear,
    Unread(u64),
    Voice(Voice),
}

/// The voice call's state, most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    Deafened,
    Muted,
    Connecting,
    Speaking,
    Connected,
}

/// Both corners: the unread count (overlay, top) and the call (in the icon, bottom).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Badges {
    pub unread: u64,
    pub voice: Option<Voice>,
}

impl Badges {
    /// The overlay: the unread count, or nothing.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn overlay(self) -> Badge {
        match self.unread {
            0 => Badge::Clear,
            n => Badge::Unread(n),
        }
    }
}

/// What the taskbar button shows for the store's current state.
pub fn state(store: &Store) -> Badges {
    let voice = store.voice_session().map(|session| {
        let speaking = store.me().is_some_and(|me| store.voice_speaking().contains(&me.id));
        voice(&session, speaking)
    });
    Badges { unread: store.unread_total(), voice }
}

/// `speaking`: LiveKit hears our own microphone right now.
pub fn voice(session: &VoiceSession, speaking: bool) -> Voice {
    if session.deafened {
        Voice::Deafened
    } else if session.muted || !session.can_speak {
        Voice::Muted
    } else if session.connecting || !matches!(session.link, VoiceLink::Connected) {
        Voice::Connecting
    } else if speaking {
        Voice::Speaking
    } else {
        Voice::Connected
    }
}

/// Both corners in words (tray tooltip): the call first, then the unread count.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn describe(badges: Badges) -> String {
    let parts = [badges.voice.map(|v| label(Badge::Voice(v))), Some(label(badges.overlay()))];
    parts.into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// What one badge means, in words (screen readers, tray tooltip). Empty when clear.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn label(badge: Badge) -> String {
    use crate::i18n::{t, tf};
    match badge {
        Badge::Clear => String::new(),
        Badge::Unread(n) => tf("taskbar.unread", &[("count", &n.to_string())]),
        Badge::Voice(Voice::Deafened) => t("taskbar.voiceDeafened").to_string(),
        Badge::Voice(Voice::Muted) => t("taskbar.voiceMuted").to_string(),
        Badge::Voice(Voice::Connecting) => t("taskbar.voiceConnecting").to_string(),
        Badge::Voice(Voice::Speaking) => t("taskbar.voiceSpeaking").to_string(),
        Badge::Voice(Voice::Connected) => t("taskbar.voiceConnected").to_string(),
    }
}

/// Puts `badges` on the window's taskbar button. Safe to call from any thread
/// and as often as wanted: the taskbar is only touched when a corner changes.
pub fn sync(hwnd: isize, badges: Badges) {
    static SHOWN: std::sync::Mutex<Option<(isize, Badges)>> = std::sync::Mutex::new(None);
    let before = {
        let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
        if *shown == Some((hwnd, badges)) {
            return;
        }
        shown.replace((hwnd, badges)).filter(|(h, _)| *h == hwnd).map(|(_, b)| b)
    };
    #[cfg(windows)]
    {
        if before.map(Badges::overlay) != Some(badges.overlay()) {
            if let Err(e) = win::set(hwnd, badges.overlay()) {
                tracing::debug!("taskbar badge: {e}");
            }
        }
        if before.map(|b| b.voice) != Some(badges.voice) {
            if let Err(e) = win::set_window_icon(hwnd, badges.voice) {
                tracing::debug!("taskbar icon: {e}");
            }
        }
    }
    #[cfg(not(windows))]
    let _ = before;
}

// -- drawing (plain RGBA, so it is tested on every system) --------------------

/// The icons as RGBA pixels. Only Windows shows them; elsewhere the tests draw them.
#[cfg_attr(not(windows), allow(dead_code))]
mod draw {
    use super::{Badge, Voice};

    /// Theme colours (dark theme tokens: `danger`, `warning`, `success`, `bg-primary`).
    const RED: [u8; 3] = [0xF0, 0x47, 0x47];
    const YELLOW: [u8; 3] = [0xF4, 0xB9, 0x42];
    const GREEN: [u8; 3] = [0x35, 0xC9, 0x8A];
    const DARK: [u8; 3] = [0x1B, 0x1C, 0x20];
    const WHITE: [u8; 3] = [0xFF, 0xFF, 0xFF];

    const LUCIDE: &[u8] = include_bytes!("../../../assets/fonts/lucide.ttf");

    /// The icon as `size`×`size` RGBA pixels (straight alpha), or `None` when clear.
    pub fn pixels(badge: Badge, size: usize) -> Option<Vec<u8>> {
        let mut px = vec![0u8; size * size * 4];
        match badge {
            Badge::Clear => return None,
            Badge::Unread(count) => {
                disc(&mut px, size, RED, None);
                digits(&mut px, size, count);
            }
            Badge::Voice(state) => {
                let (fill, ring, glyph, ink) = match state {
                    Voice::Deafened => (RED, None, crate::icons::HEADPHONE_OFF, WHITE),
                    Voice::Muted => (RED, None, crate::icons::MIC_OFF, WHITE),
                    Voice::Connecting => (YELLOW, None, crate::icons::MIC, DARK),
                    Voice::Speaking => (GREEN, None, crate::icons::MIC, DARK),
                    Voice::Connected => (DARK, Some(GREEN), crate::icons::MIC, GREEN),
                };
                disc(&mut px, size, fill, ring);
                if size < 24 {
                    // Lucide's drawing turns to mush under 24 px: hand-drawn pixels there.
                    let (shape, slash) = match state {
                        Voice::Deafened => (&HEADPHONES_PX, true),
                        Voice::Muted => (&MIC_PX, true),
                        _ => (&MIC_PX, false),
                    };
                    pixel_icon(&mut px, size, shape, slash, fill, ink);
                } else {
                    icon(&mut px, size, glyph, ink);
                }
            }
        }
        Some(px)
    }

    /// The app's icon (`assets/icon-256.png`) at `size`×`size`, RGBA.
    pub fn app_icon(size: usize) -> Vec<u8> {
        static BASE: std::sync::OnceLock<Option<image::RgbaImage>> = std::sync::OnceLock::new();
        let base = BASE.get_or_init(|| {
            image::load_from_memory(include_bytes!("../../../assets/icon-256.png")).ok().map(|i| i.to_rgba8())
        });
        match base {
            Some(img) => image::imageops::resize(img, size as u32, size as u32, image::imageops::FilterType::Lanczos3).into_raw(),
            None => vec![0u8; size * size * 4],
        }
    }

    /// The app's icon at `size`, with the call's state in a disc on its bottom corner
    /// (a little over half the icon, with a dark edge so it reads over the icon).
    pub fn icon_with_voice(size: usize, voice: Option<Voice>) -> Vec<u8> {
        let mut px = app_icon(size);
        let Some(voice) = voice else { return px };
        let disc_size = ((size as f32 * 0.58).round() as usize).max(10);
        let edge = (size / 16).max(1);
        let outer = disc_size + edge * 2;
        let at = size.saturating_sub(outer);
        let mut ring = vec![0u8; outer * outer * 4];
        disc(&mut ring, outer, DARK, None);
        over(&mut px, size, &ring, outer, at, at);
        if let Some(badge) = pixels(Badge::Voice(voice), disc_size) {
            over(&mut px, size, &badge, disc_size, at + edge, at + edge);
        }
        px
    }

    /// Lays the `n`×`n` RGBA `top` over `px` (`size` wide) at (`x0`, `y0`).
    fn over(px: &mut [u8], size: usize, top: &[u8], n: usize, x0: usize, y0: usize) {
        for y in 0..n {
            for x in 0..n {
                let (tx, ty) = (x0 + x, y0 + y);
                if tx >= size || ty >= size {
                    continue;
                }
                let t = &top[(y * n + x) * 4..(y * n + x) * 4 + 4];
                blend(px, ty * size + tx, [t[0], t[1], t[2]], t[3] as f32 / 255.0);
            }
        }
    }

    /// Lays `color` over the pixel at `i` with `cover` (0..1) opacity.
    fn blend(px: &mut [u8], i: usize, color: [u8; 3], cover: f32) {
        if cover <= 0.0 {
            return;
        }
        let cover = cover.min(1.0);
        let p = &mut px[i * 4..i * 4 + 4];
        let under = p[3] as f32 / 255.0;
        let alpha = cover + under * (1.0 - cover);
        for c in 0..3 {
            let mixed = color[c] as f32 * cover + p[c] as f32 * under * (1.0 - cover);
            p[c] = (mixed / alpha).round() as u8;
        }
        p[3] = (alpha * 255.0).round() as u8;
    }

    /// A filled, anti-aliased disc over the whole icon, with an optional ring.
    fn disc(px: &mut [u8], n: usize, fill: [u8; 3], ring: Option<[u8; 3]>) {
        let c = n as f32 / 2.0;
        let r = c;
        let ring_width = (n as f32 / 12.0).max(1.0);
        for y in 0..n {
            for x in 0..n {
                let d = ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt();
                let i = y * n + x;
                blend(px, i, fill, r - d + 0.5);
                if let Some(ring) = ring {
                    let inside = (r - d + 0.5).clamp(0.0, 1.0);
                    let outer_ring = (d - (r - ring_width) + 0.5).clamp(0.0, 1.0);
                    blend(px, i, ring, inside.min(outer_ring));
                }
            }
        }
    }

    /// A Lucide glyph, centred (24 px and up).
    fn icon(px: &mut [u8], n: usize, glyph: &str, ink: [u8; 3]) {
        use ab_glyph::{point, Font as _, FontRef, PxScale};
        let Ok(font) = FontRef::try_from_slice(LUCIDE) else { return };
        let Some(ch) = glyph.chars().next() else { return };
        // The drawing (crossed-out ones run corner to corner) stays inside the disc.
        let scale = PxScale::from(n as f32 * 0.66);
        let g = font.glyph_id(ch).with_scale_and_position(scale, point(0.0, 0.0));
        let Some(outline) = font.outline_glyph(g) else { return };
        let b = outline.px_bounds();
        let ox = ((n as f32 - b.width()) / 2.0).round() as i32;
        let oy = ((n as f32 - b.height()) / 2.0).round() as i32;
        outline.draw(|x, y, cover| {
            let (x, y) = (ox + x as i32, oy + y as i32);
            if (0..n as i32).contains(&x) && (0..n as i32).contains(&y) {
                blend(px, y as usize * n + x as usize, ink, cover);
            }
        });
    }

    /// A microphone, 10×10 pixels, for the small sizes.
    const MIC_PX: [&str; 10] = [
        "....##....",
        "...####...",
        "...####...",
        ".#.####.#.",
        ".#.####.#.",
        ".#..##..#.",
        "..#....#..",
        "...####...",
        "....##....",
        "....##....",
    ];

    /// Headphones, 10×10 pixels, for the small sizes.
    const HEADPHONES_PX: [&str; 10] = [
        "...####...",
        ".##....##.",
        ".#......#.",
        "#........#",
        "#........#",
        "###....###",
        "###....###",
        "###....###",
        "###....###",
        ".##....##.",
    ];

    /// A 10×10 pixel drawing, centred; `slash` crosses it out top-left to
    /// bottom-right, with a gap in the disc's colour so the line reads.
    fn pixel_icon(px: &mut [u8], n: usize, shape: &[&str; 10], slash: bool, fill: [u8; 3], ink: [u8; 3]) {
        let off = n.saturating_sub(10) / 2;
        for (y, row) in shape.iter().enumerate() {
            for (x, c) in row.bytes().enumerate() {
                if c == b'#' {
                    blend(px, (off + y) * n + off + x, ink, 1.0);
                }
            }
        }
        if slash {
            for i in 0..10 {
                if i + 1 < 10 {
                    blend(px, (off + i) * n + off + i + 1, fill, 1.0);
                }
                blend(px, (off + i) * n + off + i, ink, 1.0);
            }
        }
    }

    /// 3×5 glyphs, one byte per row, bit 2 = leftmost pixel.
    const DIGITS: [(char, [u8; 5]); 11] = [
        ('0', [0b111, 0b101, 0b101, 0b101, 0b111]),
        ('1', [0b010, 0b110, 0b010, 0b010, 0b111]),
        ('2', [0b111, 0b001, 0b111, 0b100, 0b111]),
        ('3', [0b111, 0b001, 0b111, 0b001, 0b111]),
        ('4', [0b101, 0b101, 0b111, 0b001, 0b001]),
        ('5', [0b111, 0b100, 0b111, 0b001, 0b111]),
        ('6', [0b111, 0b100, 0b111, 0b101, 0b111]),
        ('7', [0b111, 0b001, 0b001, 0b001, 0b001]),
        ('8', [0b111, 0b101, 0b111, 0b101, 0b111]),
        ('9', [0b111, 0b101, 0b111, 0b001, 0b111]),
        ('+', [0b000, 0b010, 0b111, 0b010, 0b000]),
    ];

    /// The count in white pixel digits ("99+" past 99), scaled to the icon.
    fn digits(px: &mut [u8], n: usize, count: u64) {
        let text = if count > 99 { "99+".to_string() } else { count.to_string() };
        let unit = (n / 16).max(1);
        let scale = unit * if text.len() == 1 { 2 } else { 1 };
        let width = (text.len() * 4 - 1) * scale;
        let height = 5 * scale;
        let x0 = n.saturating_sub(width) / 2;
        let y0 = n.saturating_sub(height) / 2;
        for (i, ch) in text.chars().enumerate() {
            let Some((_, rows)) = DIGITS.iter().find(|(c, _)| *c == ch) else { continue };
            for (gy, row) in rows.iter().enumerate() {
                for gx in 0..3 {
                    if row & (0b100 >> gx) == 0 {
                        continue;
                    }
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let x = x0 + i * 4 * scale + gx * scale + sx;
                            let y = y0 + gy * scale + sy;
                            if x < n && y < n {
                                blend(px, y * n + x, WHITE, 1.0);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(windows)]
mod win {
    use super::Badge;
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject, HGDIOBJ};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList};
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DestroyIcon, HICON, ICONINFO, SM_CXSMICON};

    pub fn set(hwnd: isize, badge: Badge) -> anyhow::Result<()> {
        // SAFETY: COM calls with handles we own; the icon is destroyed after
        // the taskbar copied it.
        unsafe {
            // Per thread; already-initialized is fine.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
            list.HrInit()?;
            let hwnd = HWND(hwnd as _);
            // The taskbar's small-icon size at the window's DPI (16 at 100 %).
            let dpi = GetDpiForWindow(hwnd);
            let size = if dpi == 0 { 16 } else { GetSystemMetricsForDpi(SM_CXSMICON, dpi) };
            let size = size.clamp(16, 64) as usize;
            let Some(rgba) = super::draw::pixels(badge, size) else {
                list.SetOverlayIcon(hwnd, HICON::default(), PCWSTR::null())?;
                return Ok(());
            };
            let icon = make_icon(&rgba, size)?;
            let label = HSTRING::from(super::label(badge));
            let result = list.SetOverlayIcon(hwnd, icon, &label);
            let _ = DestroyIcon(icon);
            result?;
        }
        Ok(())
    }

    /// The window's own icon (taskbar, title bar, Alt+Tab): the app's, with the call's
    /// state on its bottom corner while in a call. Posted, not sent: this runs on the
    /// event thread too, and the window's thread may be waiting on it.
    pub fn set_window_icon(hwnd: isize, voice: Option<super::Voice>) -> anyhow::Result<()> {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, ICON_BIG, ICON_SMALL, SM_CXICON, WM_SETICON};
        // Icons handed to the window stay alive until two changes later (the window
        // takes them when it reads the message), then are destroyed.
        static KEPT: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());
        // SAFETY: icons we create, posted to our own window.
        unsafe {
            let hwnd = HWND(hwnd as _);
            let dpi = GetDpiForWindow(hwnd);
            let metric = |m| if dpi == 0 { 0 } else { GetSystemMetricsForDpi(m, dpi) };
            let big = match metric(SM_CXICON) { 0 => 32, n => n }.clamp(16, 256) as usize;
            let small = match metric(SM_CXSMICON) { 0 => 16, n => n }.clamp(16, 256) as usize;
            let mut made = Vec::new();
            for (which, size) in [(ICON_BIG, big), (ICON_SMALL, small)] {
                let icon = make_icon(&super::draw::icon_with_voice(size, voice), size)?;
                made.push(icon.0 as isize);
                PostMessageW(Some(hwnd), WM_SETICON, WPARAM(which as usize), LPARAM(icon.0 as isize))?;
            }
            let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
            kept.extend(made);
            while kept.len() > 4 {
                let _ = DestroyIcon(HICON(kept.remove(0) as _));
            }
        }
        Ok(())
    }

    /// An icon from RGBA pixels (the alpha channel carries the shape).
    unsafe fn make_icon(rgba: &[u8], n: usize) -> anyhow::Result<HICON> {
        let mut bgra = rgba.to_vec();
        for p in bgra.chunks_exact_mut(4) {
            p.swap(0, 2);
        }
        let color = CreateBitmap(n as i32, n as i32, 1, 32, Some(bgra.as_ptr() as _));
        // 1 bpp mask, rows padded to 16 bits: all zero, the alpha decides.
        let mask_bits = vec![0u8; n.div_ceil(16) * 2 * n];
        let mask = CreateBitmap(n as i32, n as i32, 1, 1, Some(mask_bits.as_ptr() as _));
        let info = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info);
        let _ = DeleteObject(HGDIOBJ(color.0));
        let _ = DeleteObject(HGDIOBJ(mask.0));
        Ok(icon?)
    }
}

#[cfg(test)]
mod tests {
    use super::draw::pixels;
    use super::*;
    use dissonance_core::store::ShareState;

    fn session() -> VoiceSession {
        VoiceSession {
            channel_id: "c".into(),
            connecting: false,
            muted: false,
            can_speak: true,
            can_video: true,
            deafened: false,
            link: VoiceLink::Connected,
            encrypted: false,
            screen_share: ShareState::Off,
            camera: ShareState::Off,
            share: None,
            rtt_ms: None,
            joined_at: 0,
        }
    }

    #[test]
    fn the_most_urgent_voice_state_wins() {
        let s = session();
        assert_eq!(voice(&s, false), Voice::Connected);
        assert_eq!(voice(&s, true), Voice::Speaking);
        assert_eq!(voice(&VoiceSession { link: VoiceLink::Reconnecting, ..s.clone() }, true), Voice::Connecting);
        assert_eq!(voice(&VoiceSession { connecting: true, ..s.clone() }, false), Voice::Connecting);
        // Muted beats a flaky link: whether the mic is live is what matters most.
        assert_eq!(voice(&VoiceSession { muted: true, link: VoiceLink::Reconnecting, ..s.clone() }, true), Voice::Muted);
        assert_eq!(voice(&VoiceSession { can_speak: false, ..s.clone() }, false), Voice::Muted);
        assert_eq!(voice(&VoiceSession { muted: true, deafened: true, ..s }, false), Voice::Deafened);
    }

    #[test]
    fn every_badge_draws_a_round_icon_at_any_size() {
        let all = [
            Badge::Unread(3),
            Badge::Unread(42),
            Badge::Unread(1000),
            Badge::Voice(Voice::Deafened),
            Badge::Voice(Voice::Muted),
            Badge::Voice(Voice::Connecting),
            Badge::Voice(Voice::Speaking),
            Badge::Voice(Voice::Connected),
        ];
        for size in [16, 20, 24, 32] {
            for badge in all {
                let px = pixels(badge, size).expect("drawn");
                assert_eq!(px.len(), size * size * 4);
                // Corners transparent, centre opaque.
                assert_eq!(px[3], 0, "{badge:?} @ {size}");
                let mid = (size / 2 * size + size / 2) * 4;
                assert_eq!(px[mid + 3], 255, "{badge:?} @ {size}");
            }
        }
        assert!(pixels(Badge::Clear, 16).is_none());
    }

    #[test]
    fn the_call_goes_on_the_icons_bottom_corner_and_the_unread_count_on_top() {
        let n = 32;
        let plain = super::draw::icon_with_voice(n, None);
        assert_eq!(plain, super::draw::app_icon(n));
        let muted = super::draw::icon_with_voice(n, Some(Voice::Muted));
        // The bottom corner changed (red disc), the top corner did not.
        let at = |px: &[u8], x: usize, y: usize| px[(y * n + x) * 4..(y * n + x) * 4 + 4].to_vec();
        assert_ne!(at(&muted, n - 8, n - 8), at(&plain, n - 8, n - 8));
        assert_eq!(at(&muted, 2, 2), at(&plain, 2, 2));
        // The overlay is the unread count only; the call is not there anymore.
        let in_call = Badges { unread: 3, voice: Some(Voice::Speaking) };
        assert_eq!(in_call.overlay(), Badge::Unread(3));
        assert_eq!(Badges { unread: 0, voice: Some(Voice::Muted) }.overlay(), Badge::Clear);
    }

    #[test]
    fn the_voice_icons_carry_a_glyph() {
        // More than one colour inside the disc: the glyph was drawn.
        for state in [Voice::Deafened, Voice::Muted, Voice::Connecting, Voice::Speaking, Voice::Connected] {
            let px = pixels(Badge::Voice(state), 24).unwrap();
            let colours: std::collections::HashSet<[u8; 3]> =
                px.chunks_exact(4).filter(|p| p[3] == 255).map(|p| [p[0], p[1], p[2]]).collect();
            assert!(colours.len() > 2, "{state:?}");
        }
    }
}
