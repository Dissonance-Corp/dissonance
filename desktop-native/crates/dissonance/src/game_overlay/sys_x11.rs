//! The overlay's windows on Linux under X11: what the thread (`super::run`) asks of
//! the X server.
//!
//! The windows are egui's; this finds them by title among the app's own and makes them
//! what a window manager wouldn't: *override-redirect* windows, which no window manager
//! frames, focuses, lists or moves, and which stay where they are put, above whatever
//! is raised below them (menus and notifications are made the same way). A passive one
//! takes no mouse (an empty input shape); the interactive mode's takes the mouse and is
//! given the keyboard by hand, and gives it back by hand.
//!
//! What is see-through needs two things the app can't make itself: a visual with alpha
//! (the main window asks for one at start, since every window of the app shares it:
//! `main.rs`) and a compositor running (KWin, Mutter, xfwm4, picom…). Without the
//! compositor the windows show on black.
//!
//! X has no way to keep a window out of what screen capture sees: the overlay is always
//! part of a shared screen here.
//!
//! Wayland: not here. A Wayland app is told nothing about other windows and can't place
//! its own; the X server of a Wayland session (XWayland) only knows X windows.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::glx::ConnectionExt as _;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::res::{ClientIdMask, ClientIdSpec, ConnectionExt as _};
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xinput::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ClipOrdering, ConfigureWindowAux, ConnectionExt as _, EventMask, ExposeEvent, InputFocus, MapState,
    PropMode, StackMode, EXPOSE_EVENT,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::{Area, Front, Win};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        UTF8_STRING,
        _NET_WM_PID,
        _NET_WM_NAME,
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_CURRENT_DESKTOP,
        _NET_WORKAREA,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_NOTIFICATION,
        _NET_WM_WINDOW_TYPE_UTILITY,
        _GTK_FRAME_EXTENTS,
    }
}

/// winit hides again a window it didn't show itself: egui shows each window once
/// (`run::ready`), parked at [`PARKED`], before the thread takes over.
pub const SHOWN_BY_EGUI_FIRST: bool = true;
/// Where a window waits for that, off every screen.
const PARKED: i32 = -30000;

/// How long the screens' layout, the work area and the scale are reused.
const SCREENS_FRESH: Duration = Duration::from_secs(2);
/// How far up from the window with the keyboard its program's window is looked for.
const CLIMB: usize = 8;

/// One monitor: where it is, and its size in millimeters (0 when not told).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Monitor {
    area: Area,
    mm: (u32, u32),
    primary: bool,
}

struct X {
    conn: RustConnection,
    screen: usize,
    root: u32,
    /// The whole X screen, for when the server doesn't list monitors.
    size: (u16, u16),
    atoms: Atoms,
    /// The overlay's windows found so far, by title.
    found: HashMap<String, u32>,
    /// The monitors, the desktop's work area and the scale every window of the app
    /// gets (`None`: each monitor its own, from its size), as last asked.
    screens: Option<(Instant, Vec<Monitor>, Option<Area>, Option<f32>)>,
    /// Whether a compositor was running when last asked.
    composited: Option<(Instant, bool)>,
    /// The mouse: whether the XInput extension is there, the devices that report where
    /// they are instead of how far they moved, whether movement is being received, and
    /// what arrived since last asked (x, y, reports).
    xinput: bool,
    absolute: Vec<u16>,
    listening: bool,
    moved: (f64, f64, u32),
}

/// The connection of the overlay's thread; `None` outside an X11 session.
fn x() -> Option<&'static Mutex<X>> {
    static CONN: OnceLock<Option<Mutex<X>>> = OnceLock::new();
    CONN.get_or_init(|| {
        if dissonance_core::keys::wayland() || std::env::var_os("DISPLAY").is_none_or(|v| v.is_empty()) {
            return None;
        }
        let (conn, screen) = x11rb::connect(None).ok()?;
        let (root, size) = {
            let s = conn.setup().roots.get(screen)?;
            (s.root, (s.width_in_pixels, s.height_in_pixels))
        };
        let atoms = Atoms::new(&conn).ok()?.reply().ok()?;
        let xinput = conn.extension_information(xinput::X11_EXTENSION_NAME).ok().flatten().is_some()
            && conn.xinput_xi_query_version(2, 2).ok().and_then(|c| c.reply().ok()).is_some();
        Some(Mutex::new(X { conn, screen, root, size, atoms, found: HashMap::new(), screens: None, composited: None, xinput, absolute: Vec::new(), listening: false, moved: (0.0, 0.0, 0) }))
    })
    .as_ref()
}

fn with<R>(f: impl FnOnce(&mut X) -> Option<R>) -> Option<R> {
    let mut x = x()?.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut x)
}

/// Whether the overlay works in this session: Linux under X11.
pub fn available() -> bool {
    x().is_some()
}

/// Whether a window here can have alpha at all: the X server has a 32-bit visual, and
/// its OpenGL lists a way to draw on one. Asked before the main window is made: the
/// app only asks for such a visual where there is one (asking where there is none
/// leaves it with no way to draw at all).
pub fn alpha_visual() -> bool {
    // The attribute of a GLX configuration that names its visual.
    const GLX_VISUAL_ID: u32 = 0x800B;
    with(|x| {
        let deep: Vec<u32> = {
            let screen = x.conn.setup().roots.get(x.screen)?;
            screen.allowed_depths.iter().filter(|d| d.depth == 32).flat_map(|d| d.visuals.iter().map(|v| v.visual_id)).collect()
        };
        if deep.is_empty() {
            return Some(false);
        }
        let configs = x.conn.glx_get_fb_configs(x.screen as u32).ok()?.reply().ok()?;
        // Each configuration is a run of (attribute, value) pairs.
        let per = configs.num_properties as usize * 2;
        if per == 0 {
            return Some(false);
        }
        Some(configs.property_list.chunks_exact(per).any(|config| config.chunks_exact(2).any(|pair| pair[0] == GLX_VISUAL_ID && deep.contains(&pair[1]))))
    })
    .unwrap_or(false)
}

/// X can't keep a window out of screen capture.
pub fn hides_from_capture() -> bool {
    false
}

/// Whether what the overlay leaves undrawn shows what is behind: a compositor is
/// running. Without one the windows show on black.
pub fn see_through() -> bool {
    with(|x| {
        if let Some((at, yes)) = x.composited {
            if at.elapsed() < SCREENS_FRESH {
                return Some(yes);
            }
        }
        // A compositor owns this name for as long as it runs.
        let name = format!("_NET_WM_CM_S{}", x.screen);
        let atom = x.conn.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom;
        let yes = x.conn.get_selection_owner(atom).ok()?.reply().ok()?.owner != x11rb::NONE;
        x.composited = Some((Instant::now(), yes));
        Some(yes)
    })
    .unwrap_or(false)
}

/// The scale the app's main window has (egui's native pixels per point), told by the
/// main window on its frames: what winit gives every window of the app, unless each
/// monitor has its own (`WINIT_X11_SCALE_FACTOR=randr`).
static APP_SCALE: AtomicU32 = AtomicU32::new(0);

pub fn note_scale(scale: f32) {
    if scale.is_finite() && scale > 0.1 {
        APP_SCALE.store(scale.to_bits(), Ordering::Relaxed);
    }
}

impl X {
    /// Takes what the server sent since last time: the mouse's movement while it is
    /// followed, and the errors of requests nobody waited for.
    fn drain(&mut self) {
        while let Ok(Some(event)) = self.conn.poll_for_event() {
            let Event::XinputRawMotion(motion) = event else { continue };
            if !self.listening || self.absolute.contains(&motion.sourceid) {
                continue;
            }
            let (dx, dy) = raw_motion(&motion.valuator_mask, &motion.axisvalues_raw);
            if dx != 0.0 || dy != 0.0 {
                self.moved.0 += dx;
                self.moved.1 += dy;
                self.moved.2 += 1;
            }
        }
    }

    fn text(&self, win: u32, property: u32, kind: u32) -> Option<String> {
        let reply = self.conn.get_property(false, win, property, kind, 0, 256).ok()?.reply().ok()?;
        (reply.value_len > 0).then(|| String::from_utf8_lossy(&reply.value).into_owned())
    }

    fn cardinals(&self, win: u32, property: u32, kind: AtomEnum, max: u32) -> Option<Vec<u32>> {
        let reply = self.conn.get_property(false, win, property, kind, 0, max).ok()?.reply().ok()?;
        let values: Vec<u32> = reply.value32()?.collect();
        Some(values)
    }

    fn pid_of(&self, win: u32) -> Option<u32> {
        self.cardinals(win, self.atoms._NET_WM_PID, AtomEnum::CARDINAL, 1)?.first().copied()
    }

    /// Whether `win` is the window of ours titled `title`.
    fn is_ours(&self, win: u32, title: &str) -> bool {
        self.pid_of(win) == Some(std::process::id()) && self.text(win, self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING).as_deref() == Some(title)
    }

    /// The window of ours titled `title`. Before it is first shown it is a plain child
    /// of the root; one a window manager already framed is in its list of clients.
    fn find(&mut self, title: &str) -> Option<u32> {
        if let Some(&win) = self.found.get(title) {
            if self.is_ours(win, title) {
                return Some(win);
            }
            self.found.remove(title);
        }
        let mut candidates = self.conn.query_tree(self.root).ok()?.reply().ok()?.children;
        candidates.extend(self.cardinals(self.root, self.atoms._NET_CLIENT_LIST, AtomEnum::WINDOW, 1024).unwrap_or_default());
        // Every question first, then the answers: one trip to the server, not one per window.
        let me = std::process::id();
        let asked: Vec<_> = candidates
            .iter()
            .map(|&w| (w, self.conn.get_property(false, w, self.atoms._NET_WM_PID, AtomEnum::CARDINAL, 0, 1), self.conn.get_property(false, w, self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING, 0, 256)))
            .collect();
        let mut hit = None;
        for (w, pid, name) in asked {
            let pid = pid.ok().and_then(|c| c.reply().ok()).and_then(|r| r.value32().and_then(|mut v| v.next()));
            let name = name.ok().and_then(|c| c.reply().ok()).map(|r| r.value);
            if hit.is_none() && pid == Some(me) && name.as_deref() == Some(title.as_bytes()) {
                hit = Some(w);
            }
        }
        let win = hit?;
        self.found.insert(title.to_string(), win);
        Some(win)
    }

    /// The process a window's program is, as the X server knows it from the program's
    /// connection (the X-Resource extension): right also for a program that doesn't say
    /// (`_NET_WM_PID` is the program's own word, and old ones leave it out).
    fn pid_by_server(&self, win: u32) -> Option<u32> {
        let spec = ClientIdSpec { client: win, mask: ClientIdMask::LOCAL_CLIENT_PID };
        let reply = self.conn.res_query_client_ids(&[spec]).ok()?.reply().ok()?;
        reply.ids.iter().find_map(|id| id.value.first().copied()).filter(|pid| *pid != 0)
    }

    /// The program's window for the one with the keyboard, `win`: itself or the nearest
    /// window above it that says which process it belongs to, else the last one before
    /// the root. And that process: our own by its word (the server may count processes
    /// differently from us, in a sandbox), another's by the server's, then by its word.
    fn program_of(&self, win: u32) -> (u32, u32) {
        let mut at = win;
        let mut said = None;
        for _ in 0..CLIMB {
            said = self.pid_of(at);
            if said.is_some() {
                break;
            }
            let Some(parent) = self.conn.query_tree(at).ok().and_then(|c| c.reply().ok()).map(|t| t.parent) else { break };
            if parent == x11rb::NONE || parent == self.root {
                break;
            }
            at = parent;
        }
        let pid = match said {
            Some(pid) if pid == std::process::id() => pid,
            _ => self.pid_by_server(win).or(said).unwrap_or(0),
        };
        (at, pid)
    }

    /// The window with the keyboard (`None`: nobody has it).
    fn focus(&self) -> Option<u32> {
        let focus = self.conn.get_input_focus().ok()?.reply().ok()?.focus;
        // 0 is "none", 1 is "whatever is under the pointer".
        (focus > 1).then_some(focus)
    }

    /// Where `win` is on the desktop: x, y, width, height.
    fn place_of(&self, win: u32) -> Option<(i32, i32, i32, i32)> {
        let geometry = self.conn.get_geometry(win).ok()?.reply().ok()?;
        let at = self.conn.translate_coordinates(win, self.root, 0, 0).ok()?.reply().ok()?;
        Some((at.dst_x as i32, at.dst_y as i32, geometry.width as i32, geometry.height as i32))
    }

    /// The monitors, the work area and the app's scale, asked again every [`SCREENS_FRESH`].
    fn screens(&mut self) -> (Vec<Monitor>, Option<Area>, Option<f32>) {
        if let Some((at, monitors, work, scale)) = &self.screens {
            if at.elapsed() < SCREENS_FRESH {
                return (monitors.clone(), *work, *scale);
            }
        }
        let mut monitors: Vec<Monitor> = self
            .conn
            .randr_get_monitors(self.root, true)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| {
                r.monitors
                    .iter()
                    .filter(|m| m.width > 0 && m.height > 0)
                    .map(|m| Monitor {
                        area: Area { left: m.x as i32, top: m.y as i32, right: m.x as i32 + m.width as i32, bottom: m.y as i32 + m.height as i32 },
                        mm: (m.width_in_millimeters, m.height_in_millimeters),
                        primary: m.primary,
                    })
                    .collect()
            })
            .unwrap_or_default();
        if monitors.is_empty() {
            monitors.push(Monitor { area: Area { left: 0, top: 0, right: self.size.0 as i32, bottom: self.size.1 as i32 }, mm: (0, 0), primary: true });
        }
        // The work area of the desktop in use: one rectangle for the whole X screen.
        let desktop = self.cardinals(self.root, self.atoms._NET_CURRENT_DESKTOP, AtomEnum::CARDINAL, 1).and_then(|v| v.first().copied()).unwrap_or(0) as usize;
        let work = self.cardinals(self.root, self.atoms._NET_WORKAREA, AtomEnum::CARDINAL, 4 * 64).and_then(|v| {
            let r = v.chunks_exact(4).nth(desktop).or_else(|| v.chunks_exact(4).next())?;
            Some(Area { left: r[0] as i32, top: r[1] as i32, right: (r[0] + r[2]) as i32, bottom: (r[1] + r[3]) as i32 })
        });
        let xft = x11rb::resource_manager::new_from_default(&self.conn).ok().and_then(|db| db.get_string("Xft.dpi", "").and_then(|s| s.trim().parse::<f32>().ok()));
        let scale = global_scale(std::env::var("WINIT_X11_SCALE_FACTOR").ok().as_deref(), xft, f32::from_bits(APP_SCALE.load(Ordering::Relaxed)));
        self.screens = Some((Instant::now(), monitors.clone(), work, scale));
        (monitors, work, scale)
    }

    /// The devices whose first axis says where the pointer is, not how far it moved
    /// (a tablet, a virtual machine's mouse): their reports can't be added up.
    fn absolute_devices(&self) -> Vec<u16> {
        let Some(reply) = self.conn.xinput_xi_query_device(0u16).ok().and_then(|c| c.reply().ok()) else { return Vec::new() };
        reply
            .infos
            .iter()
            .filter(|device| {
                device.classes.iter().any(|class| matches!(&class.data, xinput::DeviceClassData::Valuator(v) if v.number == 0 && v.mode == xinput::ValuatorMode::ABSOLUTE))
            })
            .map(|device| device.deviceid)
            .collect()
    }
}

/// The scale winit gives every window of the app, when it gives them all the same:
/// the variable's number, else what the main window reports, else the session's
/// `Xft.dpi`. `None`: each monitor has its own, worked out from its size
/// ([`monitor_scale`]) — the variable says `randr`, or nothing above is known.
fn global_scale(variable: Option<&str>, xft_dpi: Option<f32>, app: f32) -> Option<f32> {
    let valid = |s: f32| s.is_finite() && s > 0.1 && s < 20.0;
    match variable.map(str::trim) {
        Some(v) if v.eq_ignore_ascii_case("randr") => return None,
        Some(v) => {
            if let Some(scale) = v.parse::<f32>().ok().filter(|s| valid(*s)) {
                return Some(scale);
            }
        }
        None => {}
    }
    if valid(app) {
        return Some(app);
    }
    xft_dpi.map(|dpi| dpi / 96.0).filter(|s| valid(*s))
}

/// A monitor's scale from its size, as winit works it out: pixels per millimeter
/// against 96 per inch, in twelfths, never under 1.
fn monitor_scale(px: (i32, i32), mm: (u32, u32)) -> f32 {
    if mm.0 == 0 || mm.1 == 0 || px.0 <= 0 || px.1 <= 0 {
        return 1.0;
    }
    let ppmm = ((px.0 as f64 * px.1 as f64) / (mm.0 as f64 * mm.1 as f64)).sqrt();
    let scale = ((ppmm * (12.0 * 25.4 / 96.0)).round() / 12.0).max(1.0);
    if scale <= 20.0 {
        scale as f32
    } else {
        1.0
    }
}

/// The monitor a window is on: the one its middle is in, else the nearest to it.
fn monitor_of(monitors: &[Monitor], (x, y, w, h): (i32, i32, i32, i32)) -> Option<Monitor> {
    let (cx, cy) = (x + w / 2, y + h / 2);
    let away = |m: &Monitor| {
        let dx = (m.area.left - cx).max(cx - (m.area.right - 1)).max(0) as i64;
        let dy = (m.area.top - cy).max(cy - (m.area.bottom - 1)).max(0) as i64;
        (dx * dx + dy * dy, !m.primary)
    };
    monitors.iter().copied().min_by_key(away)
}

/// The part of `monitor` inside the desktop's `work` area (all of it when they don't meet).
fn work_on(monitor: Area, work: Option<Area>) -> Area {
    let Some(w) = work else { return monitor };
    let cut = Area { left: monitor.left.max(w.left), top: monitor.top.max(w.top), right: monitor.right.min(w.right), bottom: monitor.bottom.min(w.bottom) };
    if cut.right - cut.left > 0 && cut.bottom - cut.top > 0 {
        cut
    } else {
        monitor
    }
}

/// The movement in a raw report: the values of the axes its mask names, in order;
/// the first two axes are x and y (the others are wheels).
fn raw_motion(mask: &[u32], values: &[xinput::Fp3232]) -> (f64, f64) {
    let (mut dx, mut dy) = (0.0, 0.0);
    let mut next = 0;
    for axis in 0..mask.len() * 32 {
        if mask[axis / 32] & (1 << (axis % 32)) == 0 {
            continue;
        }
        let Some(v) = values.get(next) else { break };
        next += 1;
        let value = v.integral as f64 + v.frac as f64 / 4294967296.0;
        match axis {
            0 => dx = value,
            1 => dy = value,
            _ => {}
        }
    }
    (dx, dy)
}

/// The window in front (the one with the keyboard) and the screen it is on.
pub fn front() -> Option<Front> {
    with(|x| {
        x.drain();
        // The keyboard's window; a desktop with none says which window is active.
        let start = x.focus().or_else(|| x.cardinals(x.root, x.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW, 1)?.first().copied().filter(|w| *w != 0))?;
        let (win, pid) = x.program_of(start);
        let at = x.place_of(win)?;
        let (monitors, work, scale) = x.screens();
        let monitor = monitor_of(&monitors, at)?;
        let m = monitor.area;
        let covers = at.0 <= m.left && at.1 <= m.top && at.0 + at.2 >= m.right && at.1 + at.3 >= m.bottom;
        let full_screen = x.cardinals(win, x.atoms._NET_WM_STATE, AtomEnum::ATOM, 32).is_some_and(|states| states.contains(&x.atoms._NET_WM_STATE_FULLSCREEN));
        let scale = scale.unwrap_or_else(|| monitor_scale((m.right - m.left, m.bottom - m.top), monitor.mm));
        Some(Front { win: win as Win, keyboard: start as Win, pid, monitor: m, work: work_on(m, work), full: covers || full_screen, scale })
    })
}

/// The window that has the keyboard (0: none). One of the overlay's own is told by
/// itself, also when the keyboard is on something inside it.
pub fn focused() -> Win {
    with(|x| {
        let mut at = x.focus()?;
        for _ in 0..CLIMB {
            if x.found.values().any(|w| *w == at) {
                break;
            }
            let Some(parent) = x.conn.query_tree(at).ok().and_then(|c| c.reply().ok()).map(|t| t.parent) else { break };
            if parent == x11rb::NONE || parent == x.root {
                break;
            }
            at = parent;
        }
        Some(at as Win)
    })
    .unwrap_or(0)
}

/// One of the overlay's windows, once egui made it.
pub fn window(title: &str) -> Option<Win> {
    with(|x| x.find(title).map(|w| w as Win))
}

/// Whether `win` is still a window (the game may have closed meanwhile).
pub fn exists(win: Win) -> bool {
    with(|x| x.conn.get_window_attributes(win as u32).ok()?.reply().ok()).is_some()
}

pub fn visible(win: Win) -> bool {
    with(|x| x.conn.get_window_attributes(win as u32).ok()?.reply().ok()).is_some_and(|a| a.map_state == MapState::VIEWABLE)
}

/// Where the window is and how big: x, y, width, height, in px.
pub fn rect(win: Win) -> (i32, i32, i32, i32) {
    with(|x| x.place_of(win as u32)).unwrap_or_default()
}

/// Whether the window still is what [`prepare`] made it.
pub fn styled(win: Win) -> bool {
    with(|x| x.conn.get_window_attributes(win as u32).ok()?.reply().ok()).is_some_and(|a| a.override_redirect)
}

/// What egui and winit don't do for a window of the overlay: out of the window
/// manager's hands, and for a `passive` one no mouse. Done while it isn't showing
/// (a window manager only reads this when a window is shown).
pub fn prepare(win: Win, passive: bool) {
    with(|x| {
        let win = win as u32;
        let attrs = x.conn.get_window_attributes(win).ok()?.reply().ok()?;
        if attrs.map_state != MapState::UNMAPPED {
            let _ = x.conn.unmap_window(win);
        }
        let _ = x.conn.change_window_attributes(win, &ChangeWindowAttributesAux::new().override_redirect(1));
        // Off the screen until the thread places it: egui shows it once first.
        let _ = x.conn.configure_window(win, &ConfigureWindowAux::new().x(PARKED).y(PARKED));
        // What compositors go by for shadows and effects: a notification gets none of
        // a normal window's.
        let kinds = [x.atoms._NET_WM_WINDOW_TYPE_NOTIFICATION, x.atoms._NET_WM_WINDOW_TYPE_UTILITY];
        let _ = x.conn.change_property32(PropMode::REPLACE, win, x.atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &kinds);
        // "This window draws its own edges" (what GTK's windows say): compositors then
        // add no shadow of their own, which would be a box around what is see-through
        // (picom's stock settings draw one otherwise).
        let _ = x.conn.change_property32(PropMode::REPLACE, win, x.atoms._GTK_FRAME_EXTENTS, AtomEnum::CARDINAL, &[0, 0, 0, 0]);
        if passive {
            // No part of it takes the mouse: clicks go to what is under it.
            let _ = x.conn.shape_rectangles(shape::SO::SET, shape::SK::INPUT, ClipOrdering::UNSORTED, win, 0, 0, &[]);
        } else {
            let _ = x.conn.shape_mask(shape::SO::SET, shape::SK::INPUT, win, 0, 0, x11rb::NONE);
        }
        let _ = x.conn.flush();
        // See-through needs a visual with alpha; the app asks for one at start.
        let depth = x.conn.get_geometry(win).ok()?.reply().ok()?.depth;
        if depth != 32 {
            tracing::warn!("game overlay: the window has no alpha ({depth} bits); it shows on black");
        }
        Some(())
    });
}

/// Nothing to do: X has no way to keep a window out of screen capture.
pub fn in_capture(_win: Win, _show: bool) {}

/// Places, sizes and shows a passive window on top, without giving it the keyboard.
pub fn show(win: Win, x: i32, y: i32, w: i32, h: i32) {
    with(|c| {
        let aux = ConfigureWindowAux::new().x(x).y(y).width(w.max(1) as u32).height(h.max(1) as u32).stack_mode(StackMode::ABOVE);
        let _ = c.conn.configure_window(win as u32, &aux);
        let _ = c.conn.map_window(win as u32);
        c.conn.flush().ok()
    });
}

/// Covers a screen with the interactive mode's window and gives it the keyboard.
pub fn cover(win: Win, m: Area) {
    show(win, m.left, m.top, m.right - m.left, m.bottom - m.top);
    give_focus(win);
}

pub fn hide(win: Win) {
    with(|x| {
        let _ = x.conn.unmap_window(win as u32);
        x.conn.flush().ok()
    });
}

/// Gives the keyboard to a window: ours, or back to the program that had it.
pub fn give_focus(win: Win) {
    with(|x| {
        let _ = x.conn.set_input_focus(InputFocus::POINTER_ROOT, win as u32, x11rb::CURRENT_TIME);
        x.conn.flush().ok()
    });
}

/// Asks a window of the overlay for a frame: "this part of you has to be drawn again",
/// which winit answers by painting that window, whatever the main window is doing.
pub fn redraw(win: Win) {
    with(|x| {
        let event = ExposeEvent { response_type: EXPOSE_EVENT, sequence: 0, window: win as u32, x: 0, y: 0, width: 1, height: 1, count: 0 };
        let _ = x.conn.send_event(false, win as u32, EventMask::EXPOSURE, event);
        x.conn.flush().ok()
    });
}

/// The mouse's raw movement, also while another window has the keyboard and holds or
/// hides the pointer (a game): the server reports it to whoever asks, and only while
/// the wheel is open. Movement is read, never held back: the game gets it too.
pub struct RawMouse {
    on: bool,
}

impl RawMouse {
    pub fn new() -> Option<Self> {
        let there = with(|x| Some(x.xinput)).unwrap_or(false);
        if !there {
            tracing::warn!("sound wheel: the X server doesn't report the mouse's movement; only the number keys pick");
            return None;
        }
        Some(Self { on: false })
    }

    /// Starts or stops receiving the mouse's movement.
    pub fn listen(&mut self, on: bool) {
        if self.on == on {
            return;
        }
        let done = with(|x| {
            if on {
                x.absolute = x.absolute_devices();
            }
            // Every pointer of the session (device 1: "all master devices").
            let mask = xinput::EventMask { deviceid: 1, mask: vec![if on { xinput::XIEventMask::RAW_MOTION } else { xinput::XIEventMask::from(0u32) }] };
            x.conn.xinput_xi_select_events(x.root, &[mask]).ok()?;
            x.conn.flush().ok()?;
            x.listening = on;
            x.moved = (0.0, 0.0, 0);
            Some(())
        });
        if done.is_none() && on {
            tracing::warn!("sound wheel: the mouse can't be followed; only the number keys pick");
            return;
        }
        self.on = on;
    }

    /// The movement since the last call (x, y, reports).
    pub fn take(&mut self) -> (i32, i32, u32) {
        with(|x| {
            x.drain();
            let (dx, dy, reports) = std::mem::take(&mut x.moved);
            Some((dx.round() as i32, dy.round() as i32, reports))
        })
        .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(left: i32, top: i32, w: i32, h: i32, primary: bool) -> Monitor {
        Monitor { area: Area { left, top, right: left + w, bottom: top + h }, mm: (0, 0), primary }
    }

    #[test]
    fn the_apps_scale_is_the_variable_then_the_main_window_then_the_session() {
        assert_eq!(global_scale(Some("1.5"), Some(192.0), 2.0), Some(1.5));
        assert_eq!(global_scale(None, Some(192.0), 1.25), Some(1.25));
        assert_eq!(global_scale(None, Some(144.0), 0.0), Some(1.5));
        // Each monitor its own: asked for, or nothing known.
        assert_eq!(global_scale(Some("randr"), Some(192.0), 2.0), None);
        assert_eq!(global_scale(None, None, 0.0), None);
        // A value that isn't a scale is as good as none.
        assert_eq!(global_scale(Some("big"), Some(96.0), 0.0), Some(1.0));
        assert_eq!(global_scale(Some(""), None, 1.0), Some(1.0));
    }

    #[test]
    fn a_monitors_own_scale_comes_from_its_size_in_twelfths() {
        // 24" at 1920x1080 is about 92 dpi: 1. The same pixels on 13": 1.75.
        assert_eq!(monitor_scale((1920, 1080), (531, 299)), 1.0);
        assert_eq!(monitor_scale((1920, 1080), (294, 165)), 1.75);
        // A 27" 4K: 163 dpi is 1.6667 in twelfths.
        assert!((monitor_scale((3840, 2160), (597, 336)) - 20.0 / 12.0).abs() < 1e-4);
        // No size told (a virtual screen): 1.
        assert_eq!(monitor_scale((1920, 1080), (0, 0)), 1.0);
    }

    #[test]
    fn a_window_is_on_the_monitor_its_middle_is_in() {
        let two = [monitor(0, 0, 1920, 1080, true), monitor(1920, 0, 2560, 1440, false)];
        assert_eq!(monitor_of(&two, (100, 100, 800, 600)), Some(two[0]));
        assert_eq!(monitor_of(&two, (1800, 100, 800, 600)), Some(two[1]));
        // Off every monitor: the nearest one.
        assert_eq!(monitor_of(&two, (6000, 100, 100, 100)), Some(two[1]));
        assert_eq!(monitor_of(&[], (0, 0, 10, 10)), None);
    }

    #[test]
    fn the_work_area_is_cut_to_the_monitor() {
        let m = Area { left: 1920, top: 0, right: 4480, bottom: 1440 };
        // A panel at the top of the whole desktop.
        let work = Area { left: 0, top: 32, right: 4480, bottom: 1440 };
        assert_eq!(work_on(m, Some(work)), Area { left: 1920, top: 32, right: 4480, bottom: 1440 });
        assert_eq!(work_on(m, None), m);
        // A work area that doesn't reach this monitor says nothing about it.
        assert_eq!(work_on(m, Some(Area { left: 0, top: 0, right: 1920, bottom: 1080 })), m);
    }

    #[test]
    fn a_raw_report_gives_x_and_y_and_leaves_the_wheels_out() {
        let fp = |v: f64| xinput::Fp3232 { integral: v.floor() as i32, frac: ((v - v.floor()) * 4294967296.0) as u32 };
        // x and y.
        assert_eq!(raw_motion(&[0b11], &[fp(3.0), fp(-2.0)]), (3.0, -2.0));
        // Only y moved.
        assert_eq!(raw_motion(&[0b10], &[fp(5.5)]), (0.0, 5.5));
        // A wheel (axis 3) alone is no movement; with x, x is still the first value.
        assert_eq!(raw_motion(&[0b1000], &[fp(15.0)]), (0.0, 0.0));
        assert_eq!(raw_motion(&[0b1001], &[fp(-4.0), fp(15.0)]), (-4.0, 0.0));
        // Fewer values than the mask promises: what is there.
        assert_eq!(raw_motion(&[0b11], &[fp(1.0)]), (1.0, 0.0));
    }

    /// With an X server (run by hand, e.g. under Xvfb with `xdotool mousemove_relative
    /// 30 0` going meanwhile: `DISSONANCE_TEST_MOUSE=1 cargo test … -- --ignored`).
    #[test]
    #[ignore]
    fn the_mouse_is_read_from_the_x_server() {
        let mut mouse = RawMouse::new().expect("an X server with XInput 2");
        mouse.listen(true);
        let started = Instant::now();
        let (mut x, mut reports) = (0, 0);
        while started.elapsed() < Duration::from_secs(3) {
            let (dx, _, n) = mouse.take();
            x += dx;
            reports += n;
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(reports > 0 && x > 0, "moved right: {x} in {reports} reports");
    }
}
