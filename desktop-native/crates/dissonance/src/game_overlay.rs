//! The overlay over games: the call, on top of whatever window is in front.
//!
//! It is a window of ours, not something put inside the game: transparent, always on
//! top, click-through, never focused, absent from the taskbar and, unless the person
//! wants it in their lives, from screen capture.
//! Nothing is injected into another process, which is what anti-cheat tools object to.
//! The price: a game in exclusive full screen hides every other window, this one too
//! (borderless or windowed full screen shows it).
//!
//! The window is an egui viewport, so it draws with the app's own widgets, fonts and
//! theme. Two things make that work:
//!
//! - It is a *deferred* viewport: once the main window declared it, it paints by itself,
//!   also while the main window is hidden in the tray and paints nothing.
//! - A thread (`run`) decides when it shows, where and how big, straight from the
//!   store, and talks to the window through the system (the main window may not be
//!   painting, so egui's own commands could wait forever). It also asks the window for
//!   a frame when what it shows changed, through the system too; nothing is painted
//!   otherwise.
//!
//! Windows (`game_overlay/sys_windows.rs`), Linux under X11 (`game_overlay/sys_x11.rs`)
//! and macOS (`game_overlay/sys_mac.rs`); each says what differs there. Four windows: who is in the call and who is speaking, where the
//! person put it; the notices (`overlay_toasts.rs`), a few seconds each; the sound wheel
//! (`sound_wheel.rs`) in the middle of the screen while its key is held; and the
//! interactive mode (`overlay_panel.rs`), the one that does take the mouse and the focus,
//! over the whole screen while it is open.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use dissonance_core::config::{OverlayConfig, OverlayCorner, OverlayRule, OverlaySize, OverlayWhen, OverlayWho, WheelConfig};
use dissonance_core::store::{Store, VoiceSeat};
use egui::{Align2, Context, FontId, Pos2, Rect, Ui, Vec2, ViewportBuilder, ViewportId, WindowLevel};

use crate::widgets::{self, Avatar};
use crate::overlay_arrivals;
use crate::overlay_card::{self, Card};
use crate::overlay_toasts::{self, Toast};
use crate::{icons, overlay_panel, sound_wheel, theme};

/// The window's title: how the thread finds it among the app's windows.
pub const TITLE: &str = "Dissonance overlay";
/// People listed at most; the rest are a "+N" at the end.
pub const MAX_ROWS: usize = 10;
/// Gap between the overlay and the screen's edges, in points.
pub const MARGIN: f32 = 16.0;
/// Dragged this close (in points) to an edge or to the middle, a piece goes there.
const SNAP: f32 = 14.0;
/// Room around the rows inside the window, so nothing drawn at their edge is cut.
const OUTSET: f32 = 3.0;
/// How solid a row's background is: whoever speaks, and everyone else. Over a game the
/// name has to stay readable on any picture, so even the quiet rows are mostly solid.
const ROW_SPEAKING: f32 = 0.96;
const ROW_IDLE: f32 = 0.82;

/// Whether this system has the overlay: Windows, macOS, and Linux in an X11 session.
pub fn supported() -> bool {
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    {
        sys::available()
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        false
    }
}

/// Whether the main window should ask for a visual with alpha (`main.rs`): under X11,
/// where every window of the app shares the main window's visual and the overlay needs
/// alpha to be see-through, and only if the server has such a visual to give.
pub fn wants_alpha_visual() -> bool {
    #[cfg(target_os = "linux")]
    {
        sys::available() && sys::alpha_visual()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Whether the overlay's windows can be kept out of screen capture here (the "in your
/// lives" choice). Under X11 they can't: they are always part of a shared screen.
pub fn hides_from_capture() -> bool {
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    {
        sys::hides_from_capture()
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        false
    }
}

/// Whether what the overlay doesn't draw shows what is behind it. Under X11 that takes
/// a compositor; without one the overlay's windows show on black.
pub fn see_through() -> bool {
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    {
        sys::see_through()
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        true
    }
}

/// One person of the call, as the overlay draws them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Row {
    pub user_id: String,
    pub name: String,
    /// The photo's address, already absolute.
    pub avatar: Option<String>,
    pub speaking: bool,
    pub muted: bool,
    pub deafened: bool,
}

/// What the overlay shows now.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    pub rows: Vec<Row>,
    /// People of the call left out of `rows` (over [`MAX_ROWS`]).
    pub more: usize,
}

impl Scene {
    /// The call as the overlay lists it: everyone in the room's order, or only whoever is
    /// speaking. Someone muted or deafened is not speaking, whatever the room says.
    pub fn of(seats: &[VoiceSeat], speaking: &[String], who: OverlayWho, avatar: impl Fn(&str) -> Option<String>) -> Self {
        let mut rows: Vec<Row> = seats
            .iter()
            .map(|s| Row {
                user_id: s.user_id.clone(),
                name: s.display_name.clone(),
                avatar: avatar(&s.user_id),
                speaking: speaking.contains(&s.user_id) && !s.muted && !s.deafened,
                muted: s.muted,
                deafened: s.deafened,
            })
            .filter(|r| who == OverlayWho::Everyone || r.speaking)
            .collect();
        let more = rows.len().saturating_sub(MAX_ROWS);
        rows.truncate(MAX_ROWS);
        Self { rows, more }
    }

    /// How many rows are drawn (the "+N" is one).
    fn lines(&self) -> usize {
        self.rows.len() + usize::from(self.more > 0)
    }
}

/// The sizes of one row, in points.
#[derive(Debug, Clone, Copy)]
struct Metrics {
    avatar: f32,
    font: f32,
    row: f32,
    gap: f32,
    /// The widest a row with a name gets.
    width: f32,
}

fn metrics(size: OverlaySize) -> Metrics {
    match size {
        OverlaySize::Small => Metrics { avatar: 20.0, font: 12.0, row: 28.0, gap: 3.0, width: 190.0 },
        OverlaySize::Medium => Metrics { avatar: 26.0, font: 13.0, row: 34.0, gap: 4.0, width: 230.0 },
        OverlaySize::Large => Metrics { avatar: 34.0, font: 15.0, row: 44.0, gap: 5.0, width: 280.0 },
    }
}

/// How big the window has to be for `scene`, in points.
pub fn content_size(cfg: &OverlayConfig, scene: &Scene) -> Vec2 {
    let m = metrics(cfg.size);
    let n = scene.lines() as f32;
    let w = if cfg.names { m.width } else { m.row };
    Vec2::new(w + 2.0 * OUTSET, (n * m.row + (n - 1.0).max(0.0) * m.gap).max(0.0) + 2.0 * OUTSET)
}

/// Where a window of `size` goes inside `area` (left, top, right, bottom) for `spot`
/// (`OverlayConfig::spot`: across and down, 0 to 1), `margin` away from the edges at
/// the ends. Never outside the area, even when it is too small.
#[cfg_attr(not(any(windows, target_os = "linux", target_os = "macos")), allow(dead_code))] // only the overlay's thread (and the tests) place the window
pub fn place(area: (i32, i32, i32, i32), size: (i32, i32), spot: (f32, f32), margin: i32) -> (i32, i32) {
    let (left, top, right, bottom) = area;
    let at = place_in(
        Rect::from_min_max(Pos2::new(left as f32, top as f32), Pos2::new(right as f32, bottom as f32)),
        Vec2::new(size.0 as f32, size.1 as f32),
        spot,
        margin as f32,
    );
    (at.x.round() as i32, at.y.round() as i32)
}

/// [`place`] in points: the top left corner of a piece of `size` at `spot` in `area`.
pub fn place_in(area: Rect, size: Vec2, spot: (f32, f32), margin: f32) -> Pos2 {
    let room = room(area, size, margin);
    let x = area.left() + margin + spot.0.clamp(0.0, 1.0) * room.x;
    let y = area.top() + margin + spot.1.clamp(0.0, 1.0) * room.y;
    Pos2::new(x.min(area.right() - size.x).max(area.left()), y.min(area.bottom() - size.y).max(area.top()))
}

/// How far a piece of `size` can travel across and down `area` between its margins.
fn room(area: Rect, size: Vec2, margin: f32) -> Vec2 {
    Vec2::new((area.width() - 2.0 * margin - size.x).max(0.0), (area.height() - 2.0 * margin - size.y).max(0.0))
}

/// The other way round: the spot of a piece whose top left corner is at `at`.
pub fn spot_at(area: Rect, size: Vec2, at: Pos2, margin: f32) -> (f32, f32) {
    let room = room(area, size, margin);
    let part = |pos: f32, start: f32, room: f32| if room > 0.0 { ((pos - start - margin) / room).clamp(0.0, 1.0) } else { 0.0 };
    (part(at.x, area.left(), room.x), part(at.y, area.top(), room.y))
}

/// `spot`, pulled to an edge or to the middle when it is within [`SNAP`] of one.
pub fn snap(spot: (f32, f32), area: Rect, size: Vec2, margin: f32) -> (f32, f32) {
    let room = room(area, size, margin);
    let pull = |v: f32, room: f32| [0.0, 0.5, 1.0].into_iter().find(|to| (v - to).abs() * room <= SNAP).unwrap_or(v);
    (pull(spot.0, room.x), pull(spot.1, room.y))
}

/// Draws `scene` inside `area`, from its top, against the side of the screen it is on. The
/// window calls it with its whole surface; the settings call it for their preview.
pub fn paint(ui: &mut Ui, area: Rect, cfg: &OverlayConfig, scene: &Scene) {
    let m = metrics(cfg.size);
    let p = theme::pal();
    let right = cfg.on_right();
    let inner = (m.row - m.avatar) / 2.0;
    ui.scope(|ui| {
        ui.set_opacity(cfg.opacity.clamp(OverlayConfig::MIN_OPACITY, 1.0));
        let mut y = area.top() + OUTSET;
        // A row of width `w`, against the corner's side.
        let pill = |y: f32, w: f32| {
            let x = if right { area.right() - OUTSET - w } else { area.left() + OUTSET };
            Rect::from_min_size(egui::pos2(x, y), Vec2::new(w, m.row))
        };
        for row in &scene.rows {
            let marks: Vec<(&str, egui::Color32)> = [(row.deafened, icons::HEADPHONE_OFF, p.red), (row.muted, icons::MIC_OFF, p.text_faint)]
                .into_iter()
                .filter_map(|(on, icon, color)| on.then_some((icon, color)))
                .collect();
            let mark_w = m.font + 5.0;
            let (fg, font) = if row.speaking { (p.text, theme::strong_font(m.font)) } else { (p.text_muted, FontId::proportional(m.font)) };
            let name = cfg.names.then(|| {
                let room = area.width() - 2.0 * OUTSET - inner - m.avatar - 8.0 - marks.len() as f32 * mark_w - 10.0;
                widgets::elided(ui, &row.name, font, fg, room.max(10.0))
            });
            let w = match &name {
                Some(g) => inner + m.avatar + 8.0 + g.size().x + marks.len() as f32 * mark_w + 10.0,
                None => m.row,
            };
            let r = pill(y, w);
            // Whoever speaks stands out: a more solid row, a ring on the photo, the name bright.
            ui.painter().rect_filled(r, theme::cr(8), p.rail_bg.gamma_multiply(if row.speaking { ROW_SPEAKING } else { ROW_IDLE }));
            // The photo is at the screen's edge on either side, so they line up in a column.
            let av_x = if right { r.right() - inner - m.avatar } else { r.left() + inner };
            let av = Rect::from_min_size(egui::pos2(av_x, r.center().y - m.avatar / 2.0), Vec2::splat(m.avatar));
            // The accent ring is the one of a sound being played: the same "this person is heard now".
            Avatar::new(&row.name, &row.user_id, m.avatar).url(row.avatar.clone()).sound(row.speaking).playing(row.speaking).paint_at(ui, av);
            match name {
                Some(g) => {
                    let cy = r.center().y;
                    if right {
                        let mut x = av.left() - 8.0;
                        ui.painter().galley(egui::pos2(x - g.size().x, cy - g.size().y / 2.0), g.clone(), fg);
                        x -= g.size().x;
                        for (icon, color) in &marks {
                            x -= mark_w;
                            ui.painter().text(egui::pos2(x + mark_w / 2.0 - 2.0, cy), Align2::CENTER_CENTER, *icon, FontId::proportional(m.font), *color);
                        }
                    } else {
                        let mut x = av.right() + 8.0;
                        ui.painter().galley(egui::pos2(x, cy - g.size().y / 2.0), g.clone(), fg);
                        x += g.size().x;
                        for (icon, color) in marks.iter().rev() {
                            ui.painter().text(egui::pos2(x + mark_w / 2.0 + 2.0, cy), Align2::CENTER_CENTER, *icon, FontId::proportional(m.font), *color);
                            x += mark_w;
                        }
                    }
                }
                // Photos only: the mark sits on the photo's corner.
                None => {
                    if let Some((icon, color)) = marks.first() {
                        let c = av.right_bottom() - Vec2::splat(m.avatar * 0.12);
                        let rad = (m.avatar * 0.27).max(6.0);
                        ui.painter().circle_filled(c, rad, p.rail_bg);
                        ui.painter().text(c, Align2::CENTER_CENTER, *icon, FontId::proportional(rad * 1.25), *color);
                    }
                }
            }
            y += m.row + m.gap;
        }
        if scene.more > 0 {
            let text = format!("+{}", scene.more);
            let g = ui.painter().layout_no_wrap(text, theme::strong_font(m.font), p.text_muted);
            let r = pill(y, (g.size().x + 20.0).max(m.row));
            ui.painter().rect_filled(r, theme::cr(8), p.rail_bg.gamma_multiply(ROW_IDLE));
            ui.painter().galley(r.center() - g.size() / 2.0, g, p.text_muted);
        }
    });
}

/// One of the app's cores (home, or a guest session): where the call may be, and how to
/// ask it to play a sound.
#[derive(Clone)]
pub struct Core {
    pub store: Arc<Store>,
    #[cfg_attr(not(any(windows, target_os = "linux", target_os = "macos")), allow(dead_code))] // the wheel plays through it, where there is one
    pub cmd_tx: dissonance_core::CmdTx,
}

/// The overlay's side of the app: its settings, the cores it watches and what it shows.
pub struct Host {
    cfg: Mutex<OverlayConfig>,
    wheel_cfg: Mutex<WheelConfig>,
    /// The rules for one game or program each.
    rules: Mutex<Vec<OverlayRule>>,
    /// Every core of the app: the call may be on any of them.
    cores: Mutex<Vec<Core>>,
    scene: Mutex<Scene>,
    wheel: Mutex<sound_wheel::Scene>,
    /// Notifications waiting for the thread's next look (they come from the event thread).
    toast_pending: Mutex<Vec<Toast>>,
    /// The notices showing now, each with how solid it is.
    toasts: Mutex<Vec<(Toast, f32)>>,
    /// Who came into the call, as the thread wants it painted.
    arrivals: Mutex<Vec<(Toast, f32)>>,
    /// The card in the corner (the alarm clock ringing).
    card: Mutex<Option<Card>>,
    /// A key is bound to the sound wheel, so its window should exist.
    wheel_bound: AtomicBool,
    /// A key is bound to the interactive mode, so its window should exist.
    panel_bound: AtomicBool,
    /// The interactive mode is asked for: the key, the settings' "arrange", or its own
    /// way back say so here, and the thread opens or closes the layer to match.
    panel_open: AtomicBool,
    /// What the taskbar takes of the layer's screen (left, top, right, bottom, in
    /// points): the pieces sit in the rest, as they do outside the interactive mode.
    panel_inset: Mutex<[f32; 4]>,
    /// The text channel the overlay's chat shows, by server id.
    chats: Mutex<std::collections::HashMap<String, String>>,
    ctx: OnceLock<Context>,
}

impl Host {
    /// Starts the overlay (its thread, where there is one). The windows themselves come
    /// with the main window's first frame ([`Host::declare`]).
    pub fn start(cfg: OverlayConfig, wheel: WheelConfig, rules: Vec<OverlayRule>) -> Arc<Self> {
        let host = Arc::new(Self {
            cfg: Mutex::new(cfg.checked()),
            wheel_cfg: Mutex::new(wheel.checked()),
            rules: Mutex::new(rules),
            cores: Mutex::new(Vec::new()),
            scene: Mutex::new(Scene::default()),
            wheel: Mutex::new(sound_wheel::Scene::default()),
            toast_pending: Mutex::new(Vec::new()),
            toasts: Mutex::new(Vec::new()),
            arrivals: Mutex::new(Vec::new()),
            card: Mutex::new(None),
            wheel_bound: AtomicBool::new(false),
            panel_bound: AtomicBool::new(false),
            panel_open: AtomicBool::new(demo_has("panel")),
            panel_inset: Mutex::new([0.0; 4]),
            chats: Mutex::new(dissonance_core::config::Config::load().overlay_chats),
            ctx: OnceLock::new(),
        });
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        if sys::available() {
            run::spawn(host.clone());
        }
        host
    }

    /// The settings as saved.
    pub fn config(&self) -> OverlayConfig {
        *self.cfg.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_config(&self, cfg: OverlayConfig) {
        *self.cfg.lock().unwrap_or_else(|e| e.into_inner()) = cfg.checked();
    }

    /// The rules for one game or program each, as saved.
    pub fn rules(&self) -> Vec<OverlayRule> {
        self.rules.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set_rules(&self, rules: Vec<OverlayRule>) {
        *self.rules.lock().unwrap_or_else(|e| e.into_inner()) = rules;
    }

    /// The sound wheel's settings as saved.
    pub fn wheel_config(&self) -> WheelConfig {
        self.wheel_cfg.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set_wheel_config(&self, cfg: WheelConfig) {
        *self.wheel_cfg.lock().unwrap_or_else(|e| e.into_inner()) = cfg.checked();
    }

    /// The settings in use: the saved ones, or a demo's (`DISSONANCE_OVERLAY_DEMO`).
    pub fn effective(&self) -> OverlayConfig {
        match demo() {
            Some(words) => demo_config(self.config(), &words),
            None => self.config(),
        }
    }

    /// Whether the window with the call should exist. (A demo of the wheel alone
    /// leaves it out.)
    fn wanted(&self) -> bool {
        supported() && self.effective().enabled && !demo_has("wheel")
    }

    /// Whether the sound wheel's window should exist: a key is bound to it.
    fn wheel_wanted(&self) -> bool {
        supported() && (self.wheel_bound.load(Ordering::Relaxed) || demo_has("wheel"))
    }

    /// Whether the notices' window should exist: they are turned on.
    fn toasts_wanted(&self) -> bool {
        supported() && self.effective().toasts.enabled
    }

    /// Whether who comes into the call is told (Settings > Voice): its window exists while
    /// in one, also with the notices off.
    fn arrivals_wanted(&self) -> bool {
        supported() && (demo_has("arrivals") || self.call_core().is_some_and(|c| c.store.audio_config().arrival_notice))
    }

    /// The card to show in the corner, or none.
    pub fn set_card(&self, card: Option<Card>) {
        *self.card.lock().unwrap_or_else(|e| e.into_inner()) = card;
        // The main window declares (or drops) the card's window on its next frame.
        if let Some(ctx) = self.ctx.get() {
            ctx.request_repaint();
        }
    }

    pub fn card(&self) -> Option<Card> {
        if demo_has("card") {
            return Some(Card { icon: crate::icons::ALARM_CLOCK, title: format!("17:00 · {}", crate::i18n::t("alarm.title")), text: crate::i18n::t("alarm.openToStop").to_string() });
        }
        self.card.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|_| supported())
    }

    /// Something the desktop notifications tell (a message that notifies me, a friend
    /// request, a nudge, a reminder), for the overlay to tell too if it is showing.
    /// Called from the event thread; a few wait at most.
    pub fn notify(&self, title: &str, body: &str) {
        let toasts = self.effective().toasts;
        if !supported() || !toasts.enabled || !toasts.notifications {
            return;
        }
        let mut pending = self.toast_pending.lock().unwrap_or_else(|e| e.into_inner());
        if pending.len() < 8 {
            pending.push(Toast::notice(title, body));
        }
    }

    /// The photo of `user` as `store` knows it, already absolute.
    fn photo_of(store: &Store, user: &str) -> Option<String> {
        let url = store.presence_entry(user).and_then(|e| e.avatar_url).filter(|u| !u.is_empty())?;
        Some(widgets::resolve_url(store.base_url().as_deref(), &url))
    }

    /// Whether the interactive mode's window should exist: a key is bound to it, or it
    /// was asked for (the settings' "arrange").
    fn panel_wanted(&self) -> bool {
        supported() && (self.panel_bound.load(Ordering::Relaxed) || self.panel_asked())
    }

    /// Whether the interactive mode is asked for now.
    pub fn panel_asked(&self) -> bool {
        self.panel_open.load(Ordering::Relaxed)
    }

    /// Opens the interactive mode (the thread does, on its next look).
    pub fn open_panel(&self) {
        self.panel_open.store(true, Ordering::Relaxed);
    }

    /// Closes the interactive mode and gives the focus back to what had it.
    pub fn close_panel(&self) {
        self.panel_open.store(false, Ordering::Relaxed);
    }

    /// The part of the layer's `screen` the pieces sit in: all of it over a game, or what
    /// the taskbar leaves otherwise, as the thread measured when it opened the layer.
    pub fn panel_area(&self, screen: Rect) -> Rect {
        let [left, top, right, bottom] = *self.panel_inset.lock().unwrap_or_else(|e| e.into_inner());
        Rect::from_min_max(screen.min + Vec2::new(left, top), screen.max - Vec2::new(right, bottom))
    }

    /// Called by the main window on each of its frames: tells the overlay which cores
    /// there are, and keeps its windows declared while they are wanted.
    pub fn declare(self: &Arc<Self>, ctx: &Context, cores: Vec<Core>) {
        let _ = self.ctx.set(ctx.clone());
        // The scale of the main window, which the overlay's windows share (X11).
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        if let Some(scale) = ctx.native_pixels_per_point() {
            sys::note_scale(scale);
        }
        let keys: Vec<dissonance_core::keys::KeySettings> = cores.iter().map(|c| c.store.key_settings()).collect();
        self.wheel_bound.store(keys.iter().any(|k| k.wheel.is_some()), Ordering::Relaxed);
        self.panel_bound.store(keys.iter().any(|k| k.overlay.is_some()), Ordering::Relaxed);
        {
            let mut mine = self.cores.lock().unwrap_or_else(|e| e.into_inner());
            if mine.len() != cores.len() || mine.iter().zip(&cores).any(|(a, b)| !Arc::ptr_eq(&a.store, &b.store)) {
                *mine = cores;
            }
        }
        // Where every window is drawn inside the main one, there is nothing to put over a game.
        if ctx.embed_viewports() {
            return;
        }
        // Before the first of them is made.
        #[cfg(target_os = "macos")]
        sys::make_panels(&[TITLE, sound_wheel::TITLE, overlay_toasts::TITLE, overlay_arrivals::TITLE, overlay_card::TITLE, overlay_panel::TITLE]);
        if self.wanted() {
            let host = self.clone();
            ctx.show_viewport_deferred(viewport_id(), builder(TITLE, 240.0, 40.0), move |ctx, _class| {
                let cfg = host.effective();
                let scene = host.scene.lock().unwrap_or_else(|e| e.into_inner()).clone();
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    let area = ui.max_rect();
                    paint(ui, area, &cfg, &scene);
                });
            });
        }
        if self.wheel_wanted() {
            let host = self.clone();
            let side = sound_wheel::side(OverlaySize::Medium);
            ctx.show_viewport_deferred(wheel_viewport_id(), builder(sound_wheel::TITLE, side, side), move |ctx, _class| {
                let opacity = host.effective().opacity;
                let scene = host.wheel.lock().unwrap_or_else(|e| e.into_inner()).clone();
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    let area = ui.max_rect();
                    sound_wheel::paint(ui, area, &scene, opacity);
                });
            });
        }
        if self.toasts_wanted() {
            let host = self.clone();
            ctx.show_viewport_deferred(toasts_viewport_id(), builder(overlay_toasts::TITLE, 300.0, 80.0), move |ctx, _class| {
                let cfg = host.effective();
                let toasts = host.toasts.lock().unwrap_or_else(|e| e.into_inner()).clone();
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    let area = ui.max_rect();
                    overlay_toasts::paint(ui, area, &cfg, &toasts);
                });
            });
        }
        if self.arrivals_wanted() {
            let host = self.clone();
            ctx.show_viewport_deferred(arrivals_viewport_id(), builder(overlay_arrivals::TITLE, 300.0, 40.0), move |ctx, _class| {
                let cfg = host.effective();
                let people = host.arrivals.lock().unwrap_or_else(|e| e.into_inner()).clone();
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    let area = ui.max_rect();
                    overlay_arrivals::paint(ui, area, &cfg, &people);
                });
            });
        }
        if self.card().is_some() {
            let host = self.clone();
            let size = overlay_card::size();
            ctx.show_viewport_deferred(card_viewport_id(), builder(overlay_card::TITLE, size.x, size.y), move |ctx, _class| {
                let cfg = host.effective();
                let card = host.card();
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    if let Some(card) = card {
                        overlay_card::paint(ui, ui.max_rect(), &cfg, &card);
                    }
                });
            });
        }
        if self.panel_wanted() {
            let host = self.clone();
            ctx.show_viewport_deferred(panel_viewport_id(), panel_builder(), move |ctx, _class| overlay_panel::show(ctx, &host));
        }
    }

    /// The chat chosen for the overlay in `server`, as a topic key.
    pub fn overlay_chat(&self, server: &str) -> Option<String> {
        self.chats.lock().unwrap_or_else(|e| e.into_inner()).get(server).cloned()
    }

    pub fn choose_overlay_chat(&self, server: &str, key: &str) {
        let mut chats = self.chats.lock().unwrap_or_else(|e| e.into_inner());
        chats.insert(server.to_string(), key.to_string());
        let saved = chats.clone();
        drop(chats);
        dissonance_core::config::update(|c| c.overlay_chats = saved);
    }

    /// The layer closed: no core keeps a chat live for it any more.
    #[cfg_attr(not(any(windows, target_os = "linux", target_os = "macos")), allow(dead_code))] // only the overlay's thread closes the layer
    fn close_chats(&self) {
        for core in self.cores.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            if core.store.overlay_chat().is_some() {
                let _ = core.cmd_tx.send(dissonance_core::Cmd::OverlayChat { key: None });
            }
        }
    }

    /// The core the interactive mode is about: the one in a call, or the first (arranging it
    /// from the settings, with no call).
    pub fn panel_core(&self) -> Option<Core> {
        self.call_core().or_else(|| self.cores.lock().unwrap_or_else(|e| e.into_inner()).first().cloned())
    }

    /// The core that is in a call now (not one still connecting).
    pub fn call_core(&self) -> Option<Core> {
        let cores = self.cores.lock().unwrap_or_else(|e| e.into_inner());
        cores.iter().find(|c| c.store.voice_session().is_some_and(|v| !v.connecting)).cloned()
    }

    /// The call as the overlay shows it now, from whichever core is in one. None outside
    /// a call (or while it still connects).
    pub fn scene_now(&self, cfg: &OverlayConfig) -> Option<Scene> {
        let store = self.call_core()?.store;
        Some(Scene::of(&store.voice_members(), &store.voice_speaking(), cfg.who, |user| Self::photo_of(&store, user)))
    }
}

fn viewport_id() -> ViewportId {
    ViewportId::from_hash_of("game-overlay")
}

fn wheel_viewport_id() -> ViewportId {
    ViewportId::from_hash_of("game-overlay-wheel")
}

fn toasts_viewport_id() -> ViewportId {
    ViewportId::from_hash_of("game-overlay-toasts")
}

fn arrivals_viewport_id() -> ViewportId {
    ViewportId::from_hash_of("game-overlay-arrivals")
}

fn card_viewport_id() -> ViewportId {
    ViewportId::from_hash_of("game-overlay-card")
}

fn panel_viewport_id() -> ViewportId {
    ViewportId::from_hash_of("game-overlay-panel")
}

/// The interactive mode's window as egui asks for it: like the others, but it takes the
/// mouse. Hidden until the thread places it over the screen in use.
fn panel_builder() -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title(overlay_panel::TITLE)
        .with_inner_size([640.0, 480.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_taskbar(false)
        .with_active(false)
        .with_visible(false)
        .with_window_level(WindowLevel::AlwaysOnTop)
}

/// A window of the overlay as egui asks for it. Hidden until the thread has prepared and
/// placed it; what egui can't ask for (no focus, no taskbar key, real transparency) the
/// thread sets.
fn builder(title: &str, w: f32, h: f32) -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title(title)
        .with_inner_size([w, h])
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_taskbar(false)
        .with_active(false)
        .with_visible(false)
        .with_window_level(WindowLevel::AlwaysOnTop)
        .with_mouse_passthrough(true)
}

/// `DISSONANCE_OVERLAY_DEMO`: the overlay with made-up people, with no call and over any
/// window (ours too), to look at it. Its words change the settings for the run: a corner
/// (`top_right`, `bottom_left`, `bottom_right`), a size (`small`, `large`), `speaking`,
/// `photos` (no names), `many` (more people than fit). `wheel` shows the sound wheel
/// instead, open with made-up sounds and following the mouse, playing nothing. `panel`
/// starts with the interactive mode open. `toasts` turns the notices on and keeps
/// made-up ones coming. `arrivals` keeps made-up people coming into the call.
/// `card` shows the alarm clock's card.
fn demo() -> Option<Vec<String>> {
    static DEMO: OnceLock<Option<Vec<String>>> = OnceLock::new();
    DEMO.get_or_init(|| std::env::var("DISSONANCE_OVERLAY_DEMO").ok().map(|v| v.split(',').map(|w| w.trim().to_lowercase()).collect())).clone()
}

/// Whether a demo is on and has `word`.
fn demo_has(word: &str) -> bool {
    demo().is_some_and(|words| words.iter().any(|w| w == word))
}

fn demo_config(mut cfg: OverlayConfig, words: &[String]) -> OverlayConfig {
    cfg.enabled = true;
    for word in words {
        match word.as_str() {
            "top_left" => (cfg.corner, cfg.at) = (OverlayCorner::TopLeft, None),
            "top_right" => (cfg.corner, cfg.at) = (OverlayCorner::TopRight, None),
            "bottom_left" => (cfg.corner, cfg.at) = (OverlayCorner::BottomLeft, None),
            "bottom_right" => (cfg.corner, cfg.at) = (OverlayCorner::BottomRight, None),
            "small" => cfg.size = OverlaySize::Small,
            "medium" => cfg.size = OverlaySize::Medium,
            "large" => cfg.size = OverlaySize::Large,
            "speaking" => cfg.who = OverlayWho::Speaking,
            "photos" => cfg.names = false,
            "toasts" => cfg.toasts.enabled = true,
            "call" => cfg.show = OverlayWhen::Call,
            _ => {}
        }
    }
    cfg
}

/// People to look at: the settings' preview and the demo. `me` goes first, speaking.
pub fn sample(me: Option<(String, String, Option<String>)>, who: OverlayWho, many: bool) -> Scene {
    use crate::i18n::t;
    let seat = |id: &str, name: &str, muted: bool, deafened: bool| VoiceSeat {
        user_id: id.into(),
        display_name: name.into(),
        muted,
        deafened,
        video: false,
        screen_share: false,
        quality: Default::default(),
        crypto: Default::default(),
        controllable: false,
        controlled_by: None,
    };
    let (my_id, my_name, my_photo) = me.unwrap_or_else(|| ("sample-me".into(), t("overlay.sampleA").into(), None));
    let mut seats = vec![
        seat(&my_id, &my_name, false, false),
        seat("sample-b", t("overlay.sampleB"), false, false),
        seat("sample-c", t("overlay.sampleC"), true, false),
        seat("sample-d", t("overlay.sampleD"), true, true),
    ];
    if many {
        seats.extend((0..MAX_ROWS).map(|i| seat(&format!("sample-x{i}"), t("overlay.sampleB"), false, false)));
    }
    let speaking = [my_id.clone(), "sample-b".to_string()];
    Scene::of(&seats, &speaking, who, |id| if id == my_id { my_photo.clone() } else { None })
}

/// A window of the system, as the thread holds it: a `HWND` on Windows, a window's id
/// under X11 and on macOS (there also a program, `sys_mac.rs`). Zero is no window.
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
pub type Win = isize;

/// A rectangle of the desktop, in physical px (macOS: in points, its own unit for it).
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// The window in front and the screen it is on.
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
#[derive(Debug, Clone, PartialEq)]
pub struct Front {
    pub win: Win,
    /// The window the keyboard is on: `win` itself, or under X11 possibly one inside
    /// it. What the interactive mode gives the keyboard back to.
    pub keyboard: Win,
    /// The process it belongs to (0 when the system doesn't tell).
    pub pid: u32,
    /// The whole monitor and the part the taskbar leaves.
    pub monitor: Area,
    pub work: Area,
    /// The window covers the whole monitor.
    pub full: bool,
    /// How many of those a point is on that monitor, before the app's zoom.
    pub scale: f32,
}

#[cfg(windows)]
#[path = "game_overlay/sys_windows.rs"]
mod sys;

/// Also how the main window comes back to the front (`Hub::show_window`).
#[cfg(windows)]
pub(crate) use sys::take_foreground;

#[cfg(target_os = "linux")]
#[path = "game_overlay/sys_x11.rs"]
mod sys;

#[cfg(target_os = "macos")]
#[path = "game_overlay/sys_mac.rs"]
mod sys;

/// The thread that shows, places, sizes and hides the overlay's windows. It talks to
/// them through the system (`sys`: Win32, the X server, or AppKit), never through egui.
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod run {
    use super::sys::{self, RawMouse};
    use super::*;
    use dissonance_core::Cmd;
    use std::time::{Duration, Instant};

    pub fn spawn(host: Arc<Host>) {
        let spawned = std::thread::Builder::new().name("game-overlay".into()).spawn(move || {
            let mut state = State::default();
            let mut wheel = Wheel::default();
            let mut panel = Panel::default();
            let mut toasts = Toasts::default();
            let mut arrivals = Arrivals::default();
            let mut card = CardState::default();
            // The call's window is looked at a few times a second; the wheel and the
            // interactive mode, while their keys can be pressed, much more often (they
            // have to open at once, and follow the mouse while open).
            let mut due = Instant::now();
            loop {
                if Instant::now() >= due {
                    due = Instant::now() + step(&host, &mut state);
                }
                let pause = wheel_step(&host, &mut wheel)
                    .min(panel_step(&host, &mut panel))
                    .min(toast_step(&host, &mut toasts))
                    .min(arrival_step(&host, &mut arrivals))
                    .min(card_step(&host, &mut card));
                std::thread::sleep(pause.min(due.saturating_duration_since(Instant::now())).max(Duration::from_millis(1)));
            }
        });
        if let Err(e) = spawned {
            tracing::warn!("game overlay thread failed to start: {e}");
        }
    }

    /// A window of the overlay as far as it has been made ready for the thread.
    #[derive(Default)]
    struct Ready {
        /// The window prepared last (egui makes another when its piece is turned off and on).
        win: Win,
        done: bool,
        /// It became ready since this was last looked at: what was known about it is stale.
        fresh: bool,
        /// When egui was last asked to show it (see [`ready`]).
        asked: Option<Instant>,
    }

    /// Gets `win` ready to be shown and hidden by the thread: what the system needs done
    /// to it (`sys::prepare`), once per window. False while that is still going on.
    ///
    /// Under X11 there is a second step. winit hides again any window it didn't show
    /// itself, so egui is asked to show it once, while `prepare` has it parked off the
    /// screen; once that happened it is hidden, and from then on showing and hiding are
    /// the thread's, straight through the X server.
    fn ready(host: &Host, r: &mut Ready, win: Win, id: ViewportId, passive: bool) -> bool {
        if r.win != win || (passive && !sys::styled(win)) {
            sys::prepare(win, passive);
            *r = Ready { win, done: !sys::SHOWN_BY_EGUI_FIRST, fresh: true, asked: None };
        }
        if r.done {
            return true;
        }
        if sys::visible(win) {
            sys::hide(win);
            r.done = true;
            return true;
        }
        if r.asked.is_none_or(|at| at.elapsed() > Duration::from_millis(500)) {
            if let Some(ctx) = host.ctx.get() {
                ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Visible(true));
            }
            r.asked = Some(Instant::now());
        }
        false
    }

    /// Gets a window ready ahead of its key, if egui made it already: the first press
    /// then opens it at once.
    fn warm(host: &Host, r: &mut Ready, title: &str, id: ViewportId, passive: bool) {
        if let Some(win) = sys::window(title) {
            ready(host, r, win, id, passive);
        }
    }

    #[derive(Default)]
    struct State {
        ready: Ready,
        shown: bool,
        /// What the window was last asked to paint.
        painted: Option<(Scene, OverlayConfig, [u8; 12])>,
        /// The window in front when last asked, and what it is.
        front: Seen,
        /// When "always on top" was last said again (a game going full screen can end up over us).
        raised: Option<Instant>,
    }

    impl State {
        fn hide(&mut self, win: Win) {
            if self.shown {
                sys::hide(win);
                self.shown = false;
                self.painted = None;
            }
        }
    }

    /// One look at the world; returns how long to wait for the next.
    fn step(host: &Host, state: &mut State) -> Duration {
        let idle = Duration::from_millis(300);
        if !host.wanted() {
            // Turned off: the main window stops declaring it, and it closes.
            *state = State::default();
            return idle;
        }
        let Some(win) = sys::window(TITLE) else {
            // Not made yet: the main window makes it on its next frame.
            *state = State::default();
            if let Some(ctx) = host.ctx.get() {
                ctx.request_repaint();
            }
            return idle;
        };
        if !ready(host, &mut state.ready, win, viewport_id(), true) {
            return Duration::from_millis(50);
        }
        if std::mem::take(&mut state.ready.fresh) {
            *state = State { ready: std::mem::take(&mut state.ready), ..Default::default() };
            state.shown = sys::visible(win);
        }
        // The interactive mode draws the call itself, where it can be dragged.
        if host.panel_asked() {
            state.hide(win);
            return Duration::from_millis(100);
        }
        let cfg = host.effective();
        sys::in_capture(win, cfg.in_lives);
        let Some((scene, area, scale)) = target(host, &cfg, state) else {
            state.hide(win);
            return Duration::from_millis(200);
        };
        let Some(ctx) = host.ctx.get() else { return idle };
        // Points to pixels as egui will draw them on that monitor: its scale times the app's zoom.
        let ppp = scale * ctx.zoom_factor();
        let size = content_size(&cfg, &scene) * ppp;
        let size = (size.x.ceil() as i32, size.y.ceil() as i32);
        let at = place((area.left, area.top, area.right, area.bottom), size, cfg.spot(), (MARGIN * ppp).round() as i32);

        let look = (scene.clone(), cfg, theme_key());
        let changed = state.painted.as_ref() != Some(&look);
        if changed {
            *host.scene.lock().unwrap_or_else(|e| e.into_inner()) = scene;
        }
        let moved = sys::rect(win) != (at.0, at.1, size.0, size.1);
        let raise = state.raised.is_none_or(|t| t.elapsed() > Duration::from_secs(1));
        if moved || !state.shown || raise {
            sys::show(win, at.0, at.1, size.0, size.1);
            state.raised = Some(Instant::now());
        }
        if changed || moved || !state.shown {
            sys::redraw(win);
            state.painted = Some(look);
        }
        state.shown = true;
        Duration::from_millis(100)
    }

    /// What to show, the area to put it in (physical px) and that monitor's scale. None hides it.
    fn target(host: &Host, cfg: &OverlayConfig, state: &mut State) -> Option<(Scene, Area, f32)> {
        let demo = demo();
        let front = sys::front()?;
        let scene = match &demo {
            Some(words) => sample(None, cfg.who, words.iter().any(|w| w == "many")),
            None => {
                if !allowed(host, cfg, &front, &mut state.front, true).call {
                    return None;
                }
                host.scene_now(cfg)?
            }
        };
        if scene.lines() == 0 {
            return None;
        }
        // A window over the whole screen (a game) covers the taskbar: use all of it.
        // Otherwise keep to the part the taskbar leaves.
        Some((scene, if front.full { front.monitor } else { front.work }, front.scale))
    }

    /// The window in front as last identified: asked of the system once per window, not
    /// on every look.
    #[derive(Default)]
    struct Seen {
        win: Win,
        /// The game the app knows it as, if any, and its executable's name (empty when
        /// the system doesn't tell: a program run as administrator).
        game: Option<String>,
        exe: String,
    }

    /// What of the overlay may show over the window in front: the settings' "when to
    /// show" and the rule for that game or program, if there is one
    /// (`dissonance_core::config::overlay_allowed`).
    fn allowed(host: &Host, cfg: &OverlayConfig, front: &Front, seen: &mut Seen, in_call: bool) -> dissonance_core::config::OverlayAllowed {
        if demo().is_some() {
            return dissonance_core::config::OverlayAllowed { call: true, toasts: true, arrivals: true, keys: true };
        }
        // Screenshot runs treat the app's own window like any other program's, so a
        // capture of the app can have the overlay in it.
        let ours = front.pid == std::process::id() && !crate::shot::Shot::active();
        if seen.win != front.win {
            let (game, exe) = dissonance_core::games::process_identity(front.pid).unwrap_or_default();
            *seen = Seen { win: front.win, game, exe };
        }
        dissonance_core::config::overlay_allowed(cfg, &host.rules(), seen.game.as_deref(), &seen.exe, ours, in_call)
    }

    // -----------------------------------------------------------------------------------
    // The notices
    // -----------------------------------------------------------------------------------

    #[derive(Default)]
    struct Toasts {
        ready: Ready,
        shown: bool,
        /// The notices showing, oldest first.
        stack: Vec<Toast>,
        watch: overlay_toasts::CallWatch,
        /// The window in front when last asked, and what it is.
        front: Seen,
        /// What the window was last asked to paint.
        painted: Option<(Vec<(Toast, f32)>, OverlayConfig, [u8; 12])>,
        raised: Option<Instant>,
        /// A demo's made-up notices: when the last one came, and how many so far.
        demo: Option<(Instant, usize)>,
        /// The soundboard last asked for (a server's id) and when: a sound's notice
        /// names the sound, and the name comes from there.
        asked: Option<(String, Instant)>,
    }

    impl Toasts {
        fn hide(&mut self) {
            if self.shown {
                sys::hide(self.ready.win);
                self.shown = false;
                self.painted = None;
            }
        }
    }

    /// One look at the notices; returns how long to wait for the next.
    fn toast_step(host: &Host, t: &mut Toasts) -> Duration {
        let take = || std::mem::take(&mut *host.toast_pending.lock().unwrap_or_else(|e| e.into_inner()));
        if !host.toasts_wanted() {
            t.hide();
            t.stack.clear();
            take();
            return Duration::from_millis(300);
        }
        let cfg = host.effective();
        let now = Instant::now();
        // What happened since the last look: notifications, and the call's own news.
        let mut new = take();
        let core = host.call_core();
        match &core {
            Some(core) => {
                let me = core.store.me().map(|m| m.id).unwrap_or_default();
                let channel = core.store.voice_session().map(|s| s.channel_id);
                let seats = core.store.voice_members();
                let photo = |user: &str| Host::photo_of(&core.store, user);
                for change in t.watch.people(channel.as_deref(), &me, &seats) {
                    use overlay_toasts::{change_text, Change, Kind};
                    // Who comes in has its own place (`arrival_step`): not told twice.
                    if !cfg.toasts.calls || (matches!(change, Change::Joined(..)) && host.arrivals_wanted()) {
                        continue;
                    }
                    new.push(match change {
                        Change::Joined(id, name) => Toast::person(Kind::Joined, &id, &name, photo(&id), change_text(Kind::Joined, None)),
                        Change::Left(id, name) => Toast::person(Kind::Left, &id, &name, photo(&id), change_text(Kind::Left, None)),
                    });
                }
                if cfg.toasts.sounds {
                    if let Some(server) = crate::views::soundboard::call_server_of(&core.store) {
                        let lately = t.asked.as_ref().is_some_and(|(s, at)| s == &server && at.elapsed() < Duration::from_secs(30));
                        if core.store.sounds(&server).is_none() && !lately {
                            let _ = core.cmd_tx.send(Cmd::LoadSounds { server_id: server.clone() });
                            t.asked = Some((server, now));
                        }
                    }
                }
                for (user, sound) in t.watch.sounds(&me, &core.store.sound_plays_now()) {
                    let Some(seat) = seats.iter().find(|s| s.user_id == user).filter(|_| cfg.toasts.sounds) else { continue };
                    // The sound's name, when the server's soundboard is here.
                    let name = sound.and_then(|id| {
                        let server = crate::views::soundboard::call_server_of(&core.store)?;
                        core.store.sounds(&server)?.0.into_iter().find(|s| s.id == id).map(|s| s.name)
                    });
                    let text = overlay_toasts::change_text(overlay_toasts::Kind::Sound, name.as_deref());
                    new.push(Toast::person(overlay_toasts::Kind::Sound, &user, &seat.display_name, photo(&user), text));
                }
            }
            None => {
                t.watch.people(None, "", &[]);
                t.watch.sounds("", &[]);
            }
        }
        if demo_has("toasts") && t.demo.is_none_or(|(at, _)| at.elapsed() > Duration::from_millis(1700)) {
            let n = t.demo.map_or(0, |(_, n)| n + 1);
            t.demo = Some((now, n));
            new.push(overlay_toasts::sample(n));
        }
        // A notice that comes while they may not show is dropped, and those showing go.
        // With no window in front at all (the system is between two), nothing is known:
        // they are kept, and wait for the next look.
        let front = sys::front();
        let allowed = front.as_ref().map(|f| allowed(host, &cfg, f, &mut t.front, core.is_some()).toasts);
        if allowed == Some(false) {
            new.clear();
            t.stack.clear();
        }
        let life = Duration::from_secs(cfg.toasts.seconds as u64);
        overlay_toasts::settle(&mut t.stack, new, life, now);
        // The interactive mode shows where they sit itself, to be dragged.
        let (Some(front), Some(true), false) = (front, allowed, t.stack.is_empty() || host.panel_asked()) else {
            t.hide();
            return Duration::from_millis(if t.stack.is_empty() { 200 } else { 50 });
        };
        let Some(win) = sys::window(overlay_toasts::TITLE) else {
            // Not made yet: the main window makes it on its next frame.
            if let Some(ctx) = host.ctx.get() {
                ctx.request_repaint();
            }
            return Duration::from_millis(200);
        };
        if !ready(host, &mut t.ready, win, toasts_viewport_id(), true) {
            return Duration::from_millis(50);
        }
        if std::mem::take(&mut t.ready.fresh) {
            t.shown = sys::visible(win);
            t.painted = None;
        }
        sys::in_capture(win, cfg.toasts_in_lives());
        let Some(ctx) = host.ctx.get() else { return Duration::from_millis(300) };
        let ppp = front.scale * ctx.zoom_factor();
        let size = overlay_toasts::content_size(&cfg, &t.stack) * ppp;
        let size = (size.x.ceil() as i32, size.y.ceil() as i32);
        let area = if front.full { front.monitor } else { front.work };
        let at = place((area.left, area.top, area.right, area.bottom), size, cfg.toasts.spot(), (MARGIN * ppp).round() as i32);
        // How solid each is now, in twentieths: a fade is a few frames, not a frame a tick.
        let age = |toast: &Toast| now.saturating_duration_since(toast.born);
        let scene: Vec<(Toast, f32)> = t.stack.iter().map(|toast| (toast.clone(), (Toast::opacity(age(toast), life) * 20.0).round() / 20.0)).collect();
        let look = (scene, cfg, theme_key());
        let changed = t.painted.as_ref() != Some(&look);
        if changed {
            *host.toasts.lock().unwrap_or_else(|e| e.into_inner()) = look.0.clone();
        }
        let moved = sys::rect(win) != (at.0, at.1, size.0, size.1);
        if moved || !t.shown || t.raised.is_none_or(|at| at.elapsed() > Duration::from_secs(1)) {
            sys::show(win, at.0, at.1, size.0, size.1);
            t.raised = Some(Instant::now());
        }
        if changed || moved || !t.shown {
            sys::redraw(win);
            t.painted = Some(look);
        }
        t.shown = true;
        let fading = t.stack.iter().any(|toast| Toast::fading(age(toast), life));
        Duration::from_millis(if fading { 33 } else { 120 })
    }

    // -----------------------------------------------------------------------------------
    // Who comes into the call
    // -----------------------------------------------------------------------------------

    #[derive(Default)]
    struct Arrivals {
        ready: Ready,
        shown: bool,
        /// Who is showing, oldest first.
        stack: Vec<Toast>,
        /// The newest one already told.
        told: Option<Instant>,
        /// The window in front when last asked, and what it is.
        front: Seen,
        /// What the window was last asked to paint.
        painted: Option<(Vec<(Toast, f32)>, OverlayConfig, [u8; 12])>,
        raised: Option<Instant>,
        /// When a demo's made-up person last came.
        demo: Option<Instant>,
    }

    impl Arrivals {
        fn hide(&mut self) {
            if self.shown {
                sys::hide(self.ready.win);
                self.shown = false;
                self.painted = None;
            }
        }
    }

    fn arrival_step(host: &Host, a: &mut Arrivals) -> Duration {
        if !host.arrivals_wanted() {
            a.hide();
            a.stack.clear();
            return Duration::from_millis(300);
        }
        let now = Instant::now();
        let core = host.call_core();
        let mut new = Vec::new();
        for who in core.iter().flat_map(|c| c.store.arrivals()) {
            if a.told.is_some_and(|last| who.at <= last) {
                continue;
            }
            a.told = Some(who.at);
            // One from before the overlay was looking isn't news any more.
            if who.at.elapsed() < Duration::from_secs(2) {
                new.push(Toast::person(overlay_toasts::Kind::Joined, &who.user_id, &who.name, None, String::new()));
            }
        }
        if demo_has("arrivals") && a.demo.is_none_or(|at| at.elapsed() > Duration::from_millis(1700)) {
            a.demo = Some(now);
            new.push(overlay_toasts::sample(0));
        }
        // Like the notices: not over what they may not show over, and kept for the next
        // look while nothing is in front.
        let cfg = host.effective();
        let front = sys::front();
        let allowed = front.as_ref().map(|f| allowed(host, &cfg, f, &mut a.front, core.is_some()).arrivals);
        if allowed == Some(false) {
            new.clear();
            a.stack.clear();
        }
        let life = overlay_arrivals::LIFE;
        overlay_toasts::settle(&mut a.stack, new, life, now);
        let (Some(front), false) = (front, a.stack.is_empty() || host.panel_asked()) else {
            a.hide();
            // Ready ahead of the first one.
            warm(host, &mut a.ready, overlay_arrivals::TITLE, arrivals_viewport_id(), true);
            return Duration::from_millis(if a.stack.is_empty() { 200 } else { 50 });
        };
        let Some(win) = sys::window(overlay_arrivals::TITLE) else {
            // Not made yet: the main window makes it on its next frame.
            if let Some(ctx) = host.ctx.get() {
                ctx.request_repaint();
            }
            return Duration::from_millis(200);
        };
        if !ready(host, &mut a.ready, win, arrivals_viewport_id(), true) {
            return Duration::from_millis(50);
        }
        if std::mem::take(&mut a.ready.fresh) {
            a.shown = sys::visible(win);
            a.painted = None;
        }
        sys::in_capture(win, cfg.in_lives);
        let Some(ctx) = host.ctx.get() else { return Duration::from_millis(300) };
        let ppp = front.scale * ctx.zoom_factor();
        let size = overlay_arrivals::content_size(&cfg, a.stack.len()) * ppp;
        let size = (size.x.ceil() as i32, size.y.ceil() as i32);
        let area = if front.full { front.monitor } else { front.work };
        let mut at = place((area.left, area.top, area.right, area.bottom), size, overlay_arrivals::SPOT, (MARGIN * ppp).round() as i32);
        // Beside the call or the notices, when those are in the same corner.
        for title in [TITLE, overlay_toasts::TITLE] {
            let Some((x, y, w, h)) = sys::window(title).filter(|w| sys::visible(*w)).map(sys::rect) else { continue };
            if x < at.0 + size.0 && at.0 < x + w && y < at.1 + size.1 && at.1 < y + h {
                at.0 = (x + w + (4.0 * ppp) as i32).min(area.right - size.0).max(area.left);
            }
        }
        // How solid each is now, in twentieths: a fade is a few frames, not a frame a tick.
        let age = |who: &Toast| now.saturating_duration_since(who.born);
        let scene: Vec<(Toast, f32)> = a.stack.iter().map(|who| (who.clone(), (Toast::opacity(age(who), life) * 20.0).round() / 20.0)).collect();
        let look = (scene, cfg, theme_key());
        let changed = a.painted.as_ref() != Some(&look);
        if changed {
            *host.arrivals.lock().unwrap_or_else(|e| e.into_inner()) = look.0.clone();
        }
        let moved = sys::rect(win) != (at.0, at.1, size.0, size.1);
        if moved || !a.shown || a.raised.is_none_or(|at| at.elapsed() > Duration::from_secs(1)) {
            sys::show(win, at.0, at.1, size.0, size.1);
            a.raised = Some(Instant::now());
        }
        if changed || moved || !a.shown {
            sys::redraw(win);
            a.painted = Some(look);
        }
        a.shown = true;
        let fading = a.stack.iter().any(|who| Toast::fading(age(who), life));
        Duration::from_millis(if fading { 33 } else { 120 })
    }

    // -----------------------------------------------------------------------------------
    // The card in the corner
    // -----------------------------------------------------------------------------------

    #[derive(Default)]
    struct CardState {
        ready: Ready,
        shown: bool,
        front: Seen,
        painted: Option<(Card, OverlayConfig, [u8; 12])>,
        raised: Option<Instant>,
    }

    impl CardState {
        fn hide(&mut self) {
            if self.shown {
                sys::hide(self.ready.win);
                self.shown = false;
                self.painted = None;
            }
        }
    }

    fn card_step(host: &Host, c: &mut CardState) -> Duration {
        let Some(card) = host.card() else {
            c.hide();
            return Duration::from_millis(300);
        };
        let cfg = host.effective();
        let Some(front) = sys::front() else { return Duration::from_millis(200) };
        // Anywhere a rule allows, in a call or not; in the app's own windows it has its own.
        if !allowed(host, &cfg, &front, &mut c.front, true).arrivals {
            c.hide();
            return Duration::from_millis(200);
        }
        let Some(win) = sys::window(overlay_card::TITLE) else {
            if let Some(ctx) = host.ctx.get() {
                ctx.request_repaint();
            }
            return Duration::from_millis(100);
        };
        if !ready(host, &mut c.ready, win, card_viewport_id(), true) {
            return Duration::from_millis(50);
        }
        if std::mem::take(&mut c.ready.fresh) {
            c.shown = sys::visible(win);
            c.painted = None;
        }
        sys::in_capture(win, cfg.in_lives);
        let Some(ctx) = host.ctx.get() else { return Duration::from_millis(300) };
        let ppp = front.scale * ctx.zoom_factor();
        let size = overlay_card::size() * ppp;
        let size = (size.x.ceil() as i32, size.y.ceil() as i32);
        let area = if front.full { front.monitor } else { front.work };
        let at = place((area.left, area.top, area.right, area.bottom), size, overlay_card::SPOT, (MARGIN * ppp).round() as i32);
        let look = (card, cfg, theme_key());
        let changed = c.painted.as_ref() != Some(&look);
        let moved = sys::rect(win) != (at.0, at.1, size.0, size.1);
        if moved || !c.shown || c.raised.is_none_or(|at| at.elapsed() > Duration::from_secs(1)) {
            sys::show(win, at.0, at.1, size.0, size.1);
            c.raised = Some(Instant::now());
        }
        if changed || moved || !c.shown {
            sys::redraw(win);
            c.painted = Some(look);
        }
        c.shown = true;
        Duration::from_millis(100)
    }

    /// A few of the theme's colors: a change of theme is a reason to paint again.
    fn theme_key() -> [u8; 12] {
        let p = theme::pal();
        let mut key = [0u8; 12];
        for (i, c) in [p.rail_bg, p.text, p.accent].into_iter().enumerate() {
            key[i * 4..i * 4 + 4].copy_from_slice(&c.to_array());
        }
        key
    }

    // -----------------------------------------------------------------------------------
    // The interactive mode
    // -----------------------------------------------------------------------------------

    #[derive(Default)]
    struct Panel {
        ready: Ready,
        /// When the window was last got ready ahead of the key.
        warmed: Option<Instant>,
        open: Option<PanelOpen>,
        /// The count of presses of the overlay's key last seen.
        presses: Option<u32>,
        /// The window in front when the layer was last asked for, and what it is.
        front: Seen,
    }

    /// The layer while it is open.
    struct PanelOpen {
        win: Win,
        /// The window that had the focus (the game): it gets it back.
        back_to: Win,
        /// The layer got the focus at some point. Until then, another program in front
        /// is just the focus not having arrived, not the person leaving.
        focused: bool,
    }

    /// One look at the interactive mode; returns how long to wait for the next.
    fn panel_step(host: &Host, p: &mut Panel) -> Duration {
        // The key, pressed during a call: open if closed, closed if open.
        let presses = dissonance_core::keys::overlay_presses();
        if p.presses.is_some_and(|seen| seen != presses) {
            if host.panel_asked() {
                host.close_panel();
            } else if key_opens(host, p) {
                host.open_panel();
            }
        }
        p.presses = Some(presses);

        let wanted = host.panel_asked() && host.panel_wanted();
        if !wanted {
            if p.open.is_some() {
                host.close_chats();
            }
            close_panel(p, true);
            if host.panel_wanted() && p.warmed.is_none_or(|at| at.elapsed() > Duration::from_secs(1)) {
                p.warmed = Some(Instant::now());
                warm(host, &mut p.ready, overlay_panel::TITLE, panel_viewport_id(), false);
            }
            return Duration::from_millis(if host.panel_bound.load(Ordering::Relaxed) { 30 } else { 250 });
        }
        if p.open.is_none() && !open_panel(host, p) {
            return Duration::from_millis(100);
        }
        let Some(open) = p.open.as_mut() else { return Duration::from_millis(100) };
        if sys::focused() == open.win {
            open.focused = true;
        } else if open.focused && sys::front().is_some_and(|f| f.pid != std::process::id()) {
            // The person went to another program (Alt+Tab, a click on another screen):
            // the layer goes away and leaves the focus where they put it.
            host.close_panel();
            host.close_chats();
            close_panel(p, false);
            return Duration::from_millis(30);
        }
        // While it is open it is painted at the screen's pace: the mouse is over it, and
        // a paint asked for by its own input could wait behind the main window's.
        sys::redraw(open.win);
        Duration::from_millis(16)
    }

    /// Whether the key opens the layer over the window in front now (it may be for games
    /// only). Opened from the settings, it doesn't ask.
    fn key_opens(host: &Host, p: &mut Panel) -> bool {
        if demo().is_some() {
            return true;
        }
        let Some(front) = sys::front() else { return false };
        let cfg = host.effective();
        // Also says what the window in front is.
        allowed(host, &cfg, &front, &mut p.front, true);
        let ours = front.pid == std::process::id() && !crate::shot::Shot::active();
        dissonance_core::config::overlay_key_opens(&cfg, &host.rules(), p.front.game.as_deref(), &p.front.exe, ours)
    }

    /// Covers the screen in use with the layer and takes the focus. False when the
    /// window isn't there yet.
    fn open_panel(host: &Host, p: &mut Panel) -> bool {
        let Some(win) = sys::window(overlay_panel::TITLE) else {
            // Not made yet: the main window makes it on its next frame.
            if let Some(ctx) = host.ctx.get() {
                ctx.request_repaint();
            }
            return false;
        };
        let Some(front) = sys::front() else { return false };
        // A game with a rule that keeps the overlay off it: the key does nothing there.
        if !allowed(host, &host.effective(), &front, &mut p.front, true).keys {
            host.close_panel();
            return false;
        }
        if !ready(host, &mut p.ready, win, panel_viewport_id(), false) {
            return false;
        }
        sys::in_capture(win, host.effective().in_lives);
        let m = front.monitor;
        // The pieces keep to the part of the screen they use outside the layer.
        let inset = if front.full { [0; 4] } else { [front.work.left - m.left, front.work.top - m.top, m.right - front.work.right, m.bottom - front.work.bottom] };
        let ppp = front.scale * host.ctx.get().map_or(1.0, |ctx| ctx.zoom_factor());
        *host.panel_inset.lock().unwrap_or_else(|e| e.into_inner()) = inset.map(|n| n as f32 / ppp.max(0.1));
        sys::cover(win, m);
        p.open = Some(PanelOpen { win, back_to: front.keyboard, focused: false });
        sys::redraw(win);
        true
    }

    /// Hides the layer; with `give_back`, the focus returns to the window that had it.
    fn close_panel(p: &mut Panel, give_back: bool) {
        let Some(open) = p.open.take() else { return };
        let ours = sys::focused() == open.win;
        sys::hide(open.win);
        if give_back && ours && open.back_to != open.win && sys::exists(open.back_to) {
            sys::give_focus(open.back_to);
        }
    }

    // -----------------------------------------------------------------------------------
    // The sound wheel
    // -----------------------------------------------------------------------------------

    /// The number keys of the wheel's places.
    const DIGITS: [&str; WheelConfig::MAX_SLOTS] = ["1", "2", "3", "4", "5", "6", "7", "8"];
    /// How long a place played by its number stays lit.
    const FLASH: Duration = Duration::from_millis(350);

    #[derive(Default)]
    struct Wheel {
        ready: Ready,
        open: Option<Open>,
        /// The window in front when the key was last pressed, and what it is.
        front: Seen,
        /// When a sound was last played from the wheel (the soundboard's pace applies).
        fired: Option<Instant>,
        /// The soundboard last asked for (a server's id) and when.
        asked: Option<(String, Instant)>,
        /// When a call was last looked for, and whether there was one.
        looked: Option<(Instant, bool)>,
        mouse: Option<RawMouse>,
        /// What the window was last asked to paint.
        painted: Option<(sound_wheel::Scene, f32, [u8; 12])>,
    }

    /// The wheel while its key is held.
    struct Open {
        win: Win,
        /// The call's core and server; none in a demo, which plays nothing.
        call: Option<(Core, String)>,
        slots: Vec<sound_wheel::Slot>,
        pointer: sound_wheel::Pointer,
        numbers: bool,
        /// The number keys as last seen: a press is a key that was up.
        digits: [bool; WheelConfig::MAX_SLOTS],
        /// A place just played by its number.
        flash: Option<(usize, Instant)>,
        /// Raw mouse movements seen while open, and how many of them with another
        /// program's window in front (what tells that the mouse is read under a game).
        moves: (u32, u32),
        /// Whether another program's window is in front, and when that was last asked.
        other_in_front: (bool, Instant),
        logged: Instant,
    }

    /// One look at the wheel; returns how long to wait for the next.
    fn wheel_step(host: &Host, w: &mut Wheel) -> Duration {
        if !host.wheel_wanted() || host.panel_asked() {
            close(w, false);
            return Duration::from_millis(300);
        }
        let demo = demo_has("wheel");
        if !(demo || dissonance_core::keys::wheel_held()) {
            close(w, true);
            // Between presses: now and then, see whether there is a call and have its
            // sounds here for when the key goes down. Outside a call the key does nothing.
            if w.looked.is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(1)) {
                w.looked = Some((Instant::now(), preload(host, w)));
                warm(host, &mut w.ready, sound_wheel::TITLE, wheel_viewport_id(), true);
            }
            return Duration::from_millis(if w.looked.is_some_and(|(_, call)| call) { 16 } else { 250 });
        }
        if w.open.is_none() && !open(host, w, demo) {
            return Duration::from_millis(100);
        }
        update(host, w, demo);
        Duration::from_millis(8)
    }

    /// Asks for the soundboard of the call's server if it isn't here. True in a call.
    fn preload(host: &Host, w: &mut Wheel) -> bool {
        let Some(core) = host.call_core() else { return false };
        let Some(server) = crate::views::soundboard::call_server_of(&core.store) else { return true };
        let asked_lately = w.asked.as_ref().is_some_and(|(s, at)| s == &server && at.elapsed() < Duration::from_secs(30));
        if core.store.sounds(&server).is_none() && !asked_lately {
            let _ = core.cmd_tx.send(Cmd::LoadSounds { server_id: server.clone() });
            w.asked = Some((server, Instant::now()));
        }
        true
    }

    /// The key went down: the sounds of the call's server on the wheel, in the middle of
    /// the screen in use, and the mouse followed from here on. False when it can't open
    /// (no window yet, or a call without a soundboard, like a DM's).
    fn open(host: &Host, w: &mut Wheel, demo: bool) -> bool {
        let Some(win) = sys::window(sound_wheel::TITLE) else {
            // Not made yet: the main window makes it on its next frame.
            if let Some(ctx) = host.ctx.get() {
                ctx.request_repaint();
            }
            return false;
        };
        let Some(ctx) = host.ctx.get() else { return false };
        let cfg = host.wheel_config();
        let (call, slots) = if demo {
            (None, sound_wheel::sample(&cfg))
        } else {
            let Some(core) = host.call_core() else { return false };
            let Some(server) = crate::views::soundboard::call_server_of(&core.store) else { return false };
            let sounds = core.store.sounds(&server).map(|(list, _)| list).unwrap_or_default();
            let slots = sound_wheel::slots(&sounds, &cfg, &server);
            (Some((core, server)), slots)
        };
        let Some(front) = sys::front() else { return false };
        // A game with a rule that keeps the overlay off it: the key does nothing there.
        if !allowed(host, &host.effective(), &front, &mut w.front, true).keys {
            return false;
        }
        if !ready(host, &mut w.ready, win, wheel_viewport_id(), true) {
            return false;
        }
        sys::in_capture(win, host.effective().in_lives);
        let ppp = front.scale * ctx.zoom_factor();
        let side = (sound_wheel::side(host.effective().size) * ppp).ceil() as i32;
        let m = front.monitor;
        let at = ((m.left + m.right - side) / 2, (m.top + m.bottom - side) / 2);
        sys::show(win, at.0, at.1, side, side);
        if w.mouse.is_none() {
            w.mouse = RawMouse::new();
        }
        if let Some(mouse) = &mut w.mouse {
            mouse.listen(true);
            mouse.take();
        }
        // A demo starts pointing at a sound, so a capture shows one picked.
        let pointer = if demo && slots.len() > 1 { sound_wheel::Pointer::at_slot(1, slots.len()) } else { Default::default() };
        // A number already down when the wheel opens is not a press.
        let digits = std::array::from_fn(|i| cfg.numbers && dissonance_core::keys::key_down(DIGITS[i]));
        w.painted = None;
        let other = front.pid != std::process::id();
        w.open = Some(Open {
            win,
            call,
            slots,
            pointer,
            numbers: cfg.numbers,
            digits,
            flash: None,
            moves: (0, 0),
            other_in_front: (other, Instant::now()),
            logged: Instant::now(),
        });
        true
    }

    /// While the key is held: the mouse's movement picks, a number plays at once.
    fn update(host: &Host, w: &mut Wheel, demo: bool) {
        let Wheel { open, fired, mouse, painted, .. } = w;
        let Some(open) = open.as_mut() else { return };
        if let Some(mouse) = mouse {
            let (dx, dy, events) = mouse.take();
            if events > 0 {
                open.pointer.push(dx as f32, dy as f32);
                open.moves.0 += events;
                // Only for the count below: asked a few times a second, not per movement.
                if open.other_in_front.1.elapsed() > Duration::from_millis(250) {
                    open.other_in_front = (sys::front().is_some_and(|f| f.pid != std::process::id()), Instant::now());
                }
                if open.other_in_front.0 {
                    open.moves.1 += events;
                }
            }
        }
        let n = open.slots.len();
        if open.numbers {
            for i in 0..n.min(DIGITS.len()) {
                let down = dissonance_core::keys::key_down(DIGITS[i]);
                if down && !open.digits[i] {
                    fire(fired, open, i);
                    open.flash = Some((i, Instant::now()));
                    // Letting the wheel's key go now doesn't play a second sound.
                    open.pointer.reset();
                }
                open.digits[i] = down;
            }
        }
        open.flash = open.flash.filter(|(_, at)| at.elapsed() < FLASH);
        let (ux, uy) = open.pointer.unit();
        let scene = sound_wheel::Scene {
            slots: open.slots.clone(),
            selected: open.flash.map(|(i, _)| i).or_else(|| open.pointer.selected(n)),
            // In hundredths: a tremor of the mouse is not a reason to paint.
            pointer: ((ux * 100.0).round() / 100.0, (uy * 100.0).round() / 100.0),
            numbers: open.numbers,
        };
        if demo && open.logged.elapsed() > Duration::from_secs(2) {
            open.logged = Instant::now();
            tracing::debug!("sound wheel: {} raw mouse moves so far, {} with another program in front", open.moves.0, open.moves.1);
        }
        let look = (scene, host.effective().opacity, theme_key());
        if painted.as_ref() != Some(&look) {
            *host.wheel.lock().unwrap_or_else(|e| e.into_inner()) = look.0.clone();
            sys::redraw(open.win);
            *painted = Some(look);
        }
    }

    /// The key went up (`play`), or the wheel is no longer wanted: the picked sound plays,
    /// the window hides and the mouse is no longer followed.
    fn close(w: &mut Wheel, play: bool) {
        let Some(open) = w.open.take() else { return };
        if play {
            if let Some(i) = open.pointer.selected(open.slots.len()) {
                fire(&mut w.fired, &open, i);
            }
        }
        sys::hide(open.win);
        if let Some(mouse) = &mut w.mouse {
            mouse.listen(false);
        }
        w.painted = None;
        tracing::debug!("sound wheel closed: {} raw mouse moves, {} with another program in front", open.moves.0, open.moves.1);
    }

    /// Plays place `i` to the call, at the soundboard's pace.
    fn fire(fired: &mut Option<Instant>, open: &Open, i: usize) {
        let (Some((core, server)), Some(slot)) = (&open.call, open.slots.get(i)) else { return };
        if fired.is_some_and(|at| at.elapsed() < crate::views::soundboard::COOLDOWN) {
            return;
        }
        *fired = Some(Instant::now());
        let _ = core.cmd_tx.send(Cmd::PlaySound { server_id: server.clone(), sound_id: slot.sound_id.clone() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seat(id: &str, muted: bool, deafened: bool) -> VoiceSeat {
        VoiceSeat {
            user_id: id.into(),
            display_name: id.to_uppercase(),
            muted,
            deafened,
            video: false,
            screen_share: false,
            quality: Default::default(),
            crypto: Default::default(),
            controllable: false,
            controlled_by: None,
        }
    }

    fn ids(scene: &Scene) -> Vec<&str> {
        scene.rows.iter().map(|r| r.user_id.as_str()).collect()
    }

    #[test]
    fn everyone_is_listed_in_the_rooms_order_with_who_speaks() {
        let seats = [seat("ana", false, false), seat("bruno", true, false), seat("carla", false, false)];
        let speaking = ["carla".to_string(), "bruno".to_string()];
        let scene = Scene::of(&seats, &speaking, OverlayWho::Everyone, |id| (id == "ana").then(|| "http://x/ana.png".to_string()));
        assert_eq!(ids(&scene), ["ana", "bruno", "carla"]);
        assert_eq!(scene.rows[0].avatar.as_deref(), Some("http://x/ana.png"));
        assert_eq!(scene.rows[0].name, "ANA");
        // Muted: the room may still report them as speaking; the overlay doesn't.
        assert!(!scene.rows[0].speaking && !scene.rows[1].speaking && scene.rows[2].speaking);
        assert!(scene.rows[1].muted);
        assert_eq!(scene.more, 0);
    }

    #[test]
    fn only_speaking_leaves_the_others_out() {
        let seats = [seat("ana", false, false), seat("bruno", false, true), seat("carla", false, false)];
        let speaking = ["carla".to_string(), "bruno".to_string()];
        let scene = Scene::of(&seats, &speaking, OverlayWho::Speaking, |_| None);
        assert_eq!(ids(&scene), ["carla"]);
        // Nobody speaking: nothing to show (the window hides).
        assert_eq!(Scene::of(&seats, &[], OverlayWho::Speaking, |_| None).lines(), 0);
    }

    #[test]
    fn a_big_call_is_cut_with_a_count_of_the_rest() {
        let seats: Vec<VoiceSeat> = (0..14).map(|i| seat(&format!("u{i}"), false, false)).collect();
        let scene = Scene::of(&seats, &[], OverlayWho::Everyone, |_| None);
        assert_eq!((scene.rows.len(), scene.more), (MAX_ROWS, 4));
        assert_eq!(scene.lines(), MAX_ROWS + 1);
    }

    #[test]
    fn the_window_is_as_big_as_its_rows() {
        let cfg = OverlayConfig::default();
        let seats = [seat("ana", false, false), seat("bruno", false, false)];
        let two = Scene::of(&seats, &[], OverlayWho::Everyone, |_| None);
        let one = Scene::of(&seats[..1], &[], OverlayWho::Everyone, |_| None);
        let (a, b) = (content_size(&cfg, &one), content_size(&cfg, &two));
        assert_eq!(a.x, b.x);
        assert_eq!(b.y - a.y, 34.0 + 4.0, "one more row and the gap before it");
        // Photos only: a narrow column. Bigger sizes: bigger rows.
        let photos = OverlayConfig { names: false, ..cfg };
        assert!(content_size(&photos, &two).x < 50.0);
        let large = OverlayConfig { size: OverlaySize::Large, ..cfg };
        assert!(content_size(&large, &two).y > b.y && content_size(&large, &two).x > b.x);
    }

    #[test]
    fn each_corner_keeps_the_margin_and_stays_on_the_screen() {
        // A second monitor to the left of the main one: negative coordinates.
        let area = (-1920, 0, 0, 1080);
        let size = (300, 200);
        let spot = |corner: OverlayCorner| OverlayConfig { corner, ..Default::default() }.spot();
        assert_eq!(place(area, size, spot(OverlayCorner::TopLeft), 16), (-1904, 16));
        assert_eq!(place(area, size, spot(OverlayCorner::TopRight), 16), (-316, 16));
        assert_eq!(place(area, size, spot(OverlayCorner::BottomLeft), 16), (-1904, 864));
        assert_eq!(place(area, size, spot(OverlayCorner::BottomRight), 16), (-316, 864));
        // Taller than the screen: it starts at the top rather than off it.
        assert_eq!(place((0, 0, 800, 100), (300, 200), (1.0, 1.0), 16), (484, 0));
        // Dragged to the middle: centered both ways.
        assert_eq!(place((0, 0, 1920, 1080), size, (0.5, 0.5), 16), (810, 440));
    }

    #[test]
    fn a_dragged_piece_keeps_its_place_and_snaps_to_the_edges_and_the_middle() {
        let area = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1920.0, 1080.0));
        let size = Vec2::new(236.0, 154.0);
        // Where it is dropped is where it is placed again.
        let dropped = Pos2::new(700.0, 300.0);
        let spot = spot_at(area, size, dropped, MARGIN);
        let again = place_in(area, size, spot, MARGIN);
        assert!((again - dropped).length() < 0.01, "{again:?}");
        // Dragged past the edges: it stops at them.
        assert_eq!(spot_at(area, size, Pos2::new(-500.0, 5000.0), MARGIN), (0.0, 1.0));
        // Near an edge or the middle it goes there; elsewhere it stays.
        let near_left = spot_at(area, size, Pos2::new(MARGIN + 9.0, 300.0), MARGIN);
        assert_eq!(snap(near_left, area, size, MARGIN).0, 0.0);
        let middle = place_in(area, size, (0.5, 0.5), MARGIN);
        let near_middle = spot_at(area, size, middle + Vec2::new(-10.0, 12.0), MARGIN);
        assert_eq!(snap(near_middle, area, size, MARGIN), (0.5, 0.5));
        let free = spot_at(area, size, Pos2::new(700.0, 300.0), MARGIN);
        assert_eq!(snap(free, area, size, MARGIN), free);
        // The same place on a bigger screen is the same part of the way across.
        let big = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(3840.0, 2160.0));
        let there = place_in(big, size, (1.0, 0.5), MARGIN);
        assert_eq!(there.x, 3840.0 - MARGIN - size.x);
        // No room to move (a piece as wide as the screen): no division by nothing.
        assert_eq!(spot_at(area, Vec2::new(1920.0, 154.0), Pos2::new(40.0, 0.0), MARGIN).0, 0.0);
    }

    #[test]
    fn a_demo_turns_it_on_and_takes_its_words() {
        let words: Vec<String> = ["bottom_right", "large", "speaking", "photos", "nonsense"].iter().map(|w| w.to_string()).collect();
        let cfg = demo_config(OverlayConfig::default(), &words);
        assert!(cfg.enabled && !cfg.names);
        assert_eq!((cfg.corner, cfg.size, cfg.who), (OverlayCorner::BottomRight, OverlaySize::Large, OverlayWho::Speaking));
    }
}
