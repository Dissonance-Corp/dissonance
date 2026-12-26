//! Push-to-talk and the call's shortcuts.
//!
//! Three things can be bound to a key: holding the mic open (push-to-talk),
//! switching mute, and switching deafen. They have to work while another
//! window has the focus (a game), so where the system lets an app ask "is
//! this key down right now?" a small thread asks, about a hundred times a
//! second, and only while in a call with something bound. No keyboard hook
//! is installed: the key still reaches the other window, and nothing of ours
//! sits in the path of every keystroke. That is Windows, Linux under X11
//! (`keys_x11.rs`), and macOS, which shows letters and digits only once the
//! person allows it (`keys_mac.rs`). On Wayland the desktop's Global Shortcuts portal reports
//! the keys instead, where the desktop has one (`keys_portal.rs`). And
//! everywhere the app's own window reports the keys it sees
//! ([`set_window_held`]), so at the least they work while it has the focus.
//!
//! Push-to-talk is not the room's mute: the mic path (`crate::audio`) sends
//! silence while [`talking`] is false. It opens at once, and stays open for
//! the release delay after the key goes up so the end of a word isn't cut.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::mpsc::UnboundedSender;

use crate::cmd::Cmd;
use crate::store::Store;

/// How the mic decides when to send sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputMode {
    /// Whenever the voice is loud enough (the noise gate).
    #[default]
    VoiceActivity,
    /// Only while the push-to-talk key is held.
    PushToTalk,
}

/// What a key can be bound to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Talk = 0,
    Mute = 1,
    Deafen = 2,
}

/// The longest release delay the settings offer, in milliseconds.
pub const MAX_RELEASE_MS: u32 = 2000;
/// The release delay of a new install.
pub const DEFAULT_RELEASE_MS: u32 = 150;

/// The keys that can be bound, by the name they are saved under (the same
/// on every system). Punctuation keys are left out: which key they are
/// depends on the keyboard layout.
pub const KEYS: &[&str] = &[
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z",
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9",
    "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
    "F13", "F14", "F15", "F16", "F17", "F18", "F19", "F20", "F21", "F22", "F23", "F24",
    "Space", "Tab", "Enter", "Backspace", "CapsLock", "ScrollLock", "Pause",
    "Insert", "Delete", "Home", "End", "PageUp", "PageDown",
    "Left", "Up", "Right", "Down",
    "Numpad0", "Numpad1", "Numpad2", "Numpad3", "Numpad4", "Numpad5", "Numpad6", "Numpad7", "Numpad8", "Numpad9",
    "NumpadMultiply", "NumpadAdd", "NumpadSubtract", "NumpadDecimal", "NumpadDivide",
    "LeftShift", "RightShift", "LeftCtrl", "RightCtrl", "LeftAlt", "RightAlt",
    "Mouse3", "Mouse4", "Mouse5",
];

/// A key (or mouse button) with the modifiers held along with it.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Binding {
    /// One of [`KEYS`].
    pub key: String,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Binding {
    /// A key alone.
    pub fn key(name: &str) -> Self {
        Self { key: name.into(), ..Default::default() }
    }

    /// Whether it names a key this app knows.
    pub fn is_valid(&self) -> bool {
        KEYS.contains(&self.key.as_str())
    }

    /// The modifier this key is itself (`LeftCtrl` is "ctrl"), if it is one.
    fn own_modifier(&self) -> Option<Modifier> {
        match self.key.as_str() {
            "LeftCtrl" | "RightCtrl" => Some(Modifier::Ctrl),
            "LeftShift" | "RightShift" => Some(Modifier::Shift),
            "LeftAlt" | "RightAlt" => Some(Modifier::Alt),
            _ => None,
        }
    }

    /// Whether this binding is held, given which keys and modifiers are down.
    ///
    /// Push-to-talk (`exact` false) only looks at the key: holding Shift to
    /// run in a game doesn't close the mic. A shortcut (`exact` true) wants
    /// its modifiers and no others, so Ctrl+M doesn't fire on Ctrl+Shift+M.
    pub fn held(&self, exact: bool, down: &dyn Fn(&str) -> bool) -> bool {
        if !down(&self.key) {
            return false;
        }
        if !exact {
            return true;
        }
        let own = self.own_modifier();
        [(Modifier::Ctrl, self.ctrl), (Modifier::Shift, self.shift), (Modifier::Alt, self.alt)]
            .into_iter()
            .all(|(m, wanted)| own == Some(m) || wanted == m.keys().iter().any(|k| down(k)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Modifier {
    Ctrl,
    Shift,
    Alt,
}

impl Modifier {
    fn keys(self) -> [&'static str; 2] {
        match self {
            Modifier::Ctrl => ["LeftCtrl", "RightCtrl"],
            Modifier::Shift => ["LeftShift", "RightShift"],
            Modifier::Alt => ["LeftAlt", "RightAlt"],
        }
    }
}

/// What the watcher needs from the settings (a small copy, read often).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct KeySettings {
    /// The push-to-talk key, when that mode is on and a key is set.
    pub talk: Option<Binding>,
    pub mute: Option<Binding>,
    pub deafen: Option<Binding>,
    /// Held to open the sound wheel (the app's overlay follows [`wheel_held`]).
    pub wheel: Option<Binding>,
    /// Pressed to open the overlay for the mouse and to close it again (the app's
    /// overlay follows [`overlay_presses`]).
    pub overlay: Option<Binding>,
    /// Some soundboard sound has a key (`AudioConfig::sound_keys`; the watcher reads
    /// the keys of the call's server from there).
    pub sound_keys: bool,
    pub release: Duration,
}

impl KeySettings {
    pub fn any(&self) -> bool {
        self.talk.is_some() || self.mute.is_some() || self.deafen.is_some() || self.wheel.is_some() || self.overlay.is_some() || self.sound_keys
    }
}

/// The keys that each play a sound of the call's server: which were pressed, one sound
/// at a time and no faster than the soundboard's pace.
#[derive(Debug, Default)]
pub struct SoundKeys {
    server: Option<String>,
    /// (sound id, its key, whether it was held at the last look)
    keys: Vec<(String, Binding, Presses)>,
    played: Option<Instant>,
}

impl SoundKeys {
    /// The call is in `server` (none: a DM's call, or a server not loaded) and these are
    /// its sounds' keys. A key that is held while this changes is not a new press.
    pub fn set(&mut self, server: Option<&str>, keys: &[crate::config::SoundKey]) {
        let same_server = self.server.as_deref() == server;
        let mut before = std::mem::take(&mut self.keys);
        self.server = server.map(str::to_string);
        if server.is_none() {
            return;
        }
        for k in keys.iter().filter(|k| k.key.is_valid()) {
            let kept = before.iter().position(|(id, key, _)| same_server && id == &k.sound_id && key == &k.key).map(|i| before.swap_remove(i).2);
            self.keys.push((k.sound_id.clone(), k.key.clone(), kept.unwrap_or_default()));
        }
    }

    /// Whether there is anything to ask the system about.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Looks at the keys (`down`: is this key down now) at `now`. The sound to play, as
    /// (server id, sound id), when one of them was just pressed. A press inside the
    /// soundboard's pace after the last sound is dropped, not kept for later.
    pub fn pressed(&mut self, down: &dyn Fn(&str) -> bool, now: Instant) -> Option<(String, String)> {
        let mut hit = None;
        for (sound, key, presses) in &mut self.keys {
            // Every key is looked at, so one held through another's press isn't a press later.
            if presses.update(key.held(true, down)) && hit.is_none() {
                hit = Some(sound.clone());
            }
        }
        let sound = hit?;
        if self.played.is_some_and(|at| now.saturating_duration_since(at) < crate::soundboard::COOLDOWN) {
            return None;
        }
        self.played = Some(now);
        Some((self.server.clone()?, sound))
    }
}

/// Turns "is the key held right now" into presses: one each time it goes down, and none
/// for a key that was already down at the first look.
#[derive(Debug, Default)]
pub struct Presses {
    was: Option<bool>,
}

impl Presses {
    /// True when `held` is a new press.
    pub fn update(&mut self, held: bool) -> bool {
        let pressed = held && self.was == Some(false);
        self.was = Some(held);
        pressed
    }
}

/// Whether the wheel's key counts as held. A key bound alone is like push-to-talk's:
/// holding Shift to run in a game doesn't close the wheel. Bound with modifiers, it
/// wants them and no others, like a shortcut.
pub fn wheel_binding_held(binding: &Binding, down: &dyn Fn(&str) -> bool) -> bool {
    binding.held(binding.ctrl || binding.shift || binding.alt, down)
}

/// Turns "which actions are held right now" into what to do: the mic open
/// or closed (with the release delay), and one switch of mute or deafen per
/// press.
#[derive(Debug, Default)]
pub struct Tracker {
    /// Held at the last look, per [`Action`].
    was: [bool; 3],
    /// False until the first look: a key already down then is not a press.
    primed: bool,
    talking: bool,
    /// When the mic closes, once the talk key went up.
    close_at: Option<Duration>,
}

impl Tracker {
    /// `held` per [`Action`] at time `now` (any clock that only goes
    /// forward). Returns the switches to make (`Mute`, `Deafen`).
    pub fn update(&mut self, held: [bool; 3], now: Duration, release: Duration) -> Vec<Action> {
        if held[Action::Talk as usize] {
            self.talking = true;
            self.close_at = None;
        } else if self.talking {
            let at = *self.close_at.get_or_insert(now + release);
            if now >= at {
                self.talking = false;
                self.close_at = None;
            }
        }
        let mut pressed = Vec::new();
        for action in [Action::Mute, Action::Deafen] {
            let i = action as usize;
            if self.primed && held[i] && !self.was[i] {
                pressed.push(action);
            }
        }
        self.was = held;
        self.primed = true;
        pressed
    }

    /// Whether the mic is open for push-to-talk.
    pub fn talking(&self) -> bool {
        self.talking
    }
}

// ---------------------------------------------------------------------------
// What the rest of the app reads and reports
// ---------------------------------------------------------------------------

static TALKING: AtomicBool = AtomicBool::new(false);
/// The sound wheel's key is held, during a call.
static WHEEL: AtomicBool = AtomicBool::new(false);
/// How many times the overlay's key was pressed during calls, since the app started.
static OVERLAY_PRESSES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Keys our own window sees held, per [`Action`].
static WINDOW_HELD: [AtomicBool; 3] = [AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false)];
/// Shortcuts the desktop's portal reports held, per [`Action`] (Wayland).
static PORTAL_HELD: [AtomicBool; 3] = [AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false)];
/// What the desktop's portal bound each action to, in its own words.
static PORTAL_KEYS: parking_lot::Mutex<Vec<(Action, String)>> = parking_lot::Mutex::new(Vec::new());

/// Whether push-to-talk has the mic open right now (key held, or just released).
pub fn talking() -> bool {
    TALKING.load(Ordering::Relaxed)
}

/// Whether the sound wheel's key is held right now, during a call. Only where keys are
/// seen while another window has the focus ([`global`]).
pub fn wheel_held() -> bool {
    WHEEL.load(Ordering::Relaxed)
}

/// How many times the overlay's key was pressed during calls so far: whoever follows it
/// keeps the last count seen, and a different one means "pressed". Only where keys are
/// seen while another window has the focus ([`global`]).
pub fn overlay_presses() -> u32 {
    OVERLAY_PRESSES.load(Ordering::Relaxed)
}

/// Whether `key` (one of [`KEYS`]) is down now, where the system tells ([`global`]):
/// the open wheel asks about the number keys.
pub fn key_down(key: &str) -> bool {
    global() && system::down(key)
}

/// The app's window reports a bound key it sees held or released. This is
/// what makes the keys work, with the window in focus, where the system
/// doesn't tell ([`global`] false).
pub fn set_window_held(action: Action, held: bool) {
    WINDOW_HELD[action as usize].store(held, Ordering::Relaxed);
}

/// Whether every key is seen while another window has the focus on this
/// system: Windows, Linux in an X11 session, and macOS when the person
/// allowed it.
pub fn global() -> bool {
    system::available()
}

/// Whether macOS shows us only some keys (function keys, modifiers, the mouse)
/// until the person allows the rest ([`ask_permission`]).
pub fn needs_permission() -> bool {
    cfg!(target_os = "macos") && !global()
}

/// Asks the person to allow it, in the system's settings.
pub fn ask_permission() {
    #[cfg(target_os = "macos")]
    system::ask();
}

/// Whether this is a Wayland session (Linux): the desktop, not the app,
/// decides the keys there.
pub fn wayland() -> bool {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    cfg!(target_os = "linux") && (set("WAYLAND_DISPLAY") || std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland"))
}

/// What the desktop bound `action` to (its own description of the key),
/// once its portal took our shortcuts.
pub fn portal_key(action: Action) -> Option<String> {
    PORTAL_KEYS.lock().iter().find(|(a, _)| *a == action).map(|(_, key)| key.clone())
}

/// The portal reports a shortcut pressed or released.
#[cfg(target_os = "linux")]
pub(crate) fn set_portal_held(action: Action, held: bool) {
    PORTAL_HELD[action as usize].store(held, Ordering::Relaxed);
}

/// The portal took our shortcuts: what it bound each to.
#[cfg(target_os = "linux")]
pub(crate) fn portal_bound(keys: Vec<(Action, String)>) {
    *PORTAL_KEYS.lock() = keys;
}

/// The portal's session ended: nothing is held or bound through it.
#[cfg(target_os = "linux")]
pub(crate) fn portal_cleared() {
    for held in &PORTAL_HELD {
        held.store(false, Ordering::Relaxed);
    }
    PORTAL_KEYS.lock().clear();
}

/// Starts following the keys through the desktop's portal, on Wayland.
#[cfg(target_os = "linux")]
pub fn spawn_portal(store: Arc<Store>, rt: &tokio::runtime::Handle) {
    if wayland() {
        rt.spawn(crate::keys_portal::run(store));
    }
}

/// Starts the thread that follows the bound keys for the app's lifetime.
pub fn spawn(store: Arc<Store>, cmd_tx: UnboundedSender<Cmd>) {
    let _ = std::thread::Builder::new().name("call-keys".into()).spawn(move || watch(store, cmd_tx));
}

fn watch(store: Arc<Store>, cmd_tx: UnboundedSender<Cmd>) {
    let started = Instant::now();
    let mut tracker = Tracker::default();
    // Whether it was this watcher that said the wheel's key is held (each core has a
    // watcher; one that is not in a call must not undo what the one in the call said).
    let mut wheel = false;
    let mut set_wheel = |held: bool| {
        if held != wheel {
            wheel = held;
            WHEEL.store(held, Ordering::Relaxed);
        }
    };
    let mut overlay = Presses::default();
    // The keys of the call's server's sounds, read again from the settings twice a second.
    let mut sounds = SoundKeys::default();
    let mut sounds_read: Option<Instant> = None;
    // The soundboard last asked for (a server's id) and when.
    let mut asked: Option<(String, Instant)> = None;
    loop {
        let settings = store.key_settings();
        let session = store.voice_session().filter(|_| settings.any());
        let Some(session) = session else {
            // Not in a call, or nothing bound: nothing is asked of the system.
            tracker = Tracker::default();
            TALKING.store(false, Ordering::Relaxed);
            set_wheel(false);
            overlay = Presses::default();
            sounds = SoundKeys::default();
            sounds_read = None;
            std::thread::sleep(Duration::from_millis(250));
            continue;
        };
        let held = |action: Action, binding: &Option<Binding>, exact: bool| {
            let i = action as usize;
            WINDOW_HELD[i].load(Ordering::Relaxed) || PORTAL_HELD[i].load(Ordering::Relaxed) || binding.as_ref().is_some_and(|b| b.held(exact, &system::down))
        };
        let now = [held(Action::Talk, &settings.talk, false), held(Action::Mute, &settings.mute, true), held(Action::Deafen, &settings.deafen, true)];
        let was_talking = tracker.talking();
        let switches = tracker.update(now, started.elapsed(), settings.release);
        // A tick when the mic opens and when it closes again (after the release delay).
        if tracker.talking() != was_talking {
            store.cue(if tracker.talking() { crate::cues::SoundEvent::PttOn } else { crate::cues::SoundEvent::PttOff });
        }
        for action in switches {
            let cmd = match action {
                Action::Mute => Cmd::VoiceMute { muted: !session.muted },
                Action::Deafen => Cmd::VoiceDeafen { deafened: !session.deafened },
                Action::Talk => continue,
            };
            let _ = cmd_tx.send(cmd);
        }
        TALKING.store(tracker.talking(), Ordering::Relaxed);
        set_wheel(settings.wheel.as_ref().is_some_and(|b| wheel_binding_held(b, &system::down)));
        if overlay.update(settings.overlay.as_ref().is_some_and(|b| b.held(true, &system::down))) {
            OVERLAY_PRESSES.fetch_add(1, Ordering::Relaxed);
        }
        // A sound's key: the sound plays to the call, as a click on the soundboard would.
        if settings.sound_keys && system::available() {
            if sounds_read.is_none_or(|at| at.elapsed() > Duration::from_millis(500)) {
                sounds_read = Some(Instant::now());
                let server = store.server_of_channel(&session.channel_id);
                let keys = server.as_ref().and_then(|s| store.audio_config().sound_keys.get(s).cloned()).unwrap_or_default();
                sounds.set(server.as_deref(), &keys);
                // Playing needs the server's soundboard here: asked for ahead of the first press.
                if let Some(server) = server.filter(|s| !sounds.is_empty() && store.sounds(s).is_none()) {
                    if asked.as_ref().is_none_or(|(s, at)| s != &server || at.elapsed() > Duration::from_secs(30)) {
                        let _ = cmd_tx.send(Cmd::LoadSounds { server_id: server.clone() });
                        asked = Some((server, Instant::now()));
                    }
                }
            }
            if let Some((server_id, sound_id)) = sounds.pressed(&system::down, Instant::now()) {
                if store.sounds(&server_id).is_none() {
                    // Not here yet: loaded first (commands are handled in order).
                    let _ = cmd_tx.send(Cmd::LoadSounds { server_id: server_id.clone() });
                }
                let _ = cmd_tx.send(Cmd::PlaySound { server_id, sound_id });
            }
        } else if !sounds.is_empty() {
            sounds = SoundKeys::default();
            sounds_read = None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Every key of [`KEYS`] that is down now, for the settings' "press a
/// key". Empty where the system doesn't tell (the window's own key events
/// are used there), and only some of them while macOS [`needs_permission`].
pub fn held_keys() -> Vec<&'static str> {
    if !global() && !needs_permission() {
        return Vec::new();
    }
    KEYS.iter().copied().filter(|k| system::down(k)).collect()
}

/// Asking the system whether a key is down.
#[cfg(windows)]
mod system {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

    /// The Windows virtual-key code of a key of [`super::KEYS`].
    pub(super) fn code(key: &str) -> Option<i32> {
        let b = key.as_bytes();
        Some(match key {
            _ if b.len() == 1 && (b[0].is_ascii_uppercase() || b[0].is_ascii_digit()) => b[0] as i32,
            "Space" => 0x20,
            "Tab" => 0x09,
            "Enter" => 0x0D,
            "Backspace" => 0x08,
            "CapsLock" => 0x14,
            "ScrollLock" => 0x91,
            "Pause" => 0x13,
            "Insert" => 0x2D,
            "Delete" => 0x2E,
            "Home" => 0x24,
            "End" => 0x23,
            "PageUp" => 0x21,
            "PageDown" => 0x22,
            "Left" => 0x25,
            "Up" => 0x26,
            "Right" => 0x27,
            "Down" => 0x28,
            "NumpadMultiply" => 0x6A,
            "NumpadAdd" => 0x6B,
            "NumpadSubtract" => 0x6D,
            "NumpadDecimal" => 0x6E,
            "NumpadDivide" => 0x6F,
            "LeftShift" => 0xA0,
            "RightShift" => 0xA1,
            "LeftCtrl" => 0xA2,
            "RightCtrl" => 0xA3,
            "LeftAlt" => 0xA4,
            "RightAlt" => 0xA5,
            "Mouse3" => 0x04,
            "Mouse4" => 0x05,
            "Mouse5" => 0x06,
            _ => {
                if let Some(n) = key.strip_prefix("Numpad").and_then(|n| n.parse::<i32>().ok()).filter(|n| (0..=9).contains(n)) {
                    0x60 + n
                } else if let Some(n) = key.strip_prefix('F').and_then(|n| n.parse::<i32>().ok()).filter(|n| (1..=24).contains(n)) {
                    0x70 + n - 1
                } else {
                    return None;
                }
            }
        })
    }

    pub(super) fn available() -> bool {
        true
    }

    pub(super) fn down(key: &str) -> bool {
        let Some(code) = code(key) else { return false };
        // SAFETY: a plain query with a virtual-key code; no pointers involved.
        // The top bit says the key is down now.
        (unsafe { GetAsyncKeyState(code) } as u16 & 0x8000) != 0
    }
}

/// Linux: the X server is asked (`keys_x11.rs`), in an X11 session only.
/// On Wayland the X server knows just its own windows, so nothing is asked.
#[cfg(target_os = "linux")]
mod system {
    use crate::keys_x11::Keyboard;
    use parking_lot::Mutex;
    use std::sync::OnceLock;

    /// The connection, made the first time it is needed; `None` when this
    /// isn't an X11 session or the server didn't answer.
    fn keyboard() -> Option<&'static Mutex<Keyboard>> {
        static KEYBOARD: OnceLock<Option<Mutex<Keyboard>>> = OnceLock::new();
        KEYBOARD
            .get_or_init(|| {
                if super::wayland() || std::env::var_os("DISPLAY").is_none_or(|v| v.is_empty()) {
                    return None;
                }
                Keyboard::connect(super::KEYS).map(Mutex::new)
            })
            .as_ref()
    }

    pub(super) fn available() -> bool {
        keyboard().is_some()
    }

    pub(super) fn down(key: &str) -> bool {
        keyboard().is_some_and(|k| k.lock().down(key))
    }
}

#[cfg(target_os = "macos")]
use crate::keys_mac as system;

/// Not known here: only the window's own keys count.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod system {
    pub(super) fn available() -> bool {
        false
    }

    pub(super) fn down(_key: &str) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);
    const RELEASE: Duration = Duration::from_millis(150);

    fn held(talk: bool, mute: bool, deafen: bool) -> [bool; 3] {
        [talk, mute, deafen]
    }

    #[test]
    fn the_mic_opens_at_once_and_closes_after_the_delay() {
        let mut t = Tracker::default();
        t.update(held(false, false, false), 0 * MS, RELEASE);
        assert!(!t.talking());
        t.update(held(true, false, false), 10 * MS, RELEASE);
        assert!(t.talking(), "open on the press");
        t.update(held(false, false, false), 500 * MS, RELEASE);
        assert!(t.talking(), "the key just went up");
        t.update(held(false, false, false), 640 * MS, RELEASE);
        assert!(t.talking(), "still inside the delay");
        t.update(held(false, false, false), 650 * MS, RELEASE);
        assert!(!t.talking(), "closed 150 ms after the release");
    }

    #[test]
    fn pressing_again_inside_the_delay_keeps_it_open() {
        let mut t = Tracker::default();
        t.update(held(true, false, false), 0 * MS, RELEASE);
        t.update(held(false, false, false), 100 * MS, RELEASE);
        t.update(held(true, false, false), 200 * MS, RELEASE);
        t.update(held(false, false, false), 1000 * MS, RELEASE);
        // The delay counts from the second release, not the first.
        t.update(held(false, false, false), 1100 * MS, RELEASE);
        assert!(t.talking());
        t.update(held(false, false, false), 1150 * MS, RELEASE);
        assert!(!t.talking());
    }

    #[test]
    fn no_delay_closes_on_the_release() {
        let mut t = Tracker::default();
        t.update(held(true, false, false), 0 * MS, Duration::ZERO);
        t.update(held(false, false, false), 10 * MS, Duration::ZERO);
        assert!(!t.talking());
    }

    #[test]
    fn a_shortcut_switches_once_per_press() {
        let mut t = Tracker::default();
        assert!(t.update(held(false, false, false), 0 * MS, RELEASE).is_empty());
        assert_eq!(t.update(held(false, true, false), 10 * MS, RELEASE), vec![Action::Mute]);
        assert!(t.update(held(false, true, false), 20 * MS, RELEASE).is_empty(), "held: no repeat");
        assert!(t.update(held(false, false, false), 30 * MS, RELEASE).is_empty());
        assert_eq!(t.update(held(false, true, true), 40 * MS, RELEASE), vec![Action::Mute, Action::Deafen]);
    }

    #[test]
    fn a_key_already_down_when_watching_starts_is_not_a_press() {
        // Joined the call with the mute key held: nothing switches until it is pressed again.
        let mut t = Tracker::default();
        assert!(t.update(held(false, true, false), 0 * MS, RELEASE).is_empty());
        assert!(t.update(held(false, false, false), 10 * MS, RELEASE).is_empty());
        assert_eq!(t.update(held(false, true, false), 20 * MS, RELEASE), vec![Action::Mute]);
    }

    #[test]
    fn push_to_talk_ignores_modifiers_and_shortcuts_want_theirs_exactly() {
        let down = |keys: &'static [&'static str]| move |k: &str| keys.contains(&k);
        let v = Binding::key("V");
        assert!(v.held(false, &down(&["V"])));
        assert!(v.held(false, &down(&["V", "LeftShift"])), "running in a game while talking");
        assert!(!v.held(false, &down(&["LeftShift"])));

        let ctrl_m = Binding { key: "M".into(), ctrl: true, ..Default::default() };
        assert!(ctrl_m.held(true, &down(&["M", "LeftCtrl"])));
        assert!(ctrl_m.held(true, &down(&["M", "RightCtrl"])));
        assert!(!ctrl_m.held(true, &down(&["M"])), "needs Ctrl");
        assert!(!ctrl_m.held(true, &down(&["M", "LeftCtrl", "LeftShift"])), "Ctrl+Shift+M is another shortcut");

        // A modifier bound by itself doesn't count as its own extra modifier.
        let caps_like = Binding::key("RightCtrl");
        assert!(caps_like.held(true, &down(&["RightCtrl"])));
        assert!(!caps_like.held(true, &down(&["RightCtrl", "LeftAlt"])));
    }

    #[test]
    fn a_sounds_key_plays_it_once_per_press_at_the_soundboards_pace() {
        use crate::config::SoundKey;
        let key = |sound: &str, key: Binding| SoundKey { sound_id: sound.into(), name: sound.into(), key };
        let ctrl_1 = Binding { key: "1".into(), ctrl: true, ..Default::default() };
        let list = [key("boom", Binding::key("F6")), key("horn", ctrl_1), key("odd", Binding::key("Semicolon"))];
        let down = |keys: &'static [&'static str]| move |k: &str| keys.contains(&k);
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut s = SoundKeys::default();
        s.set(Some("srv"), &list);
        assert!(!s.is_empty());
        // Nothing held, then F6 goes down: its sound, once.
        assert_eq!(s.pressed(&down(&[]), at(0)), None);
        assert_eq!(s.pressed(&down(&["F6"]), at(10)), Some(("srv".into(), "boom".into())));
        assert_eq!(s.pressed(&down(&["F6"]), at(20)), None, "held: no repeat");
        assert_eq!(s.pressed(&down(&[]), at(30)), None);
        // Again too soon: dropped. After the pace: played.
        assert_eq!(s.pressed(&down(&["F6"]), at(500)), None);
        assert_eq!(s.pressed(&down(&[]), at(600)), None);
        assert_eq!(s.pressed(&down(&["F6"]), at(1600)), Some(("srv".into(), "boom".into())));
        assert_eq!(s.pressed(&down(&[]), at(1700)), None);
        // A shortcut wants its modifiers exactly: 1 alone is not Ctrl+1, and F6 with Shift is not F6.
        assert_eq!(s.pressed(&down(&["1"]), at(4000)), None);
        assert_eq!(s.pressed(&down(&[]), at(4010)), None);
        assert_eq!(s.pressed(&down(&["F6", "LeftShift"]), at(4020)), None);
        assert_eq!(s.pressed(&down(&[]), at(4030)), None);
        assert_eq!(s.pressed(&down(&["1", "LeftCtrl"]), at(4040)), Some(("srv".into(), "horn".into())));
        // Held when the keys are read again: still the same press. In another server: nothing.
        s.set(Some("srv"), &list);
        assert_eq!(s.pressed(&down(&["1", "LeftCtrl"]), at(9000)), None);
        s.set(Some("other"), &[]);
        assert!(s.is_empty());
        assert_eq!(s.pressed(&down(&["F6"]), at(12000)), None);
        // A DM's call has no soundboard.
        s.set(None, &list);
        assert!(s.is_empty());
        // A key held when the call starts is not a press.
        let mut fresh = SoundKeys::default();
        fresh.set(Some("srv"), &list);
        assert_eq!(fresh.pressed(&down(&["F6"]), at(0)), None);
        assert_eq!(fresh.pressed(&down(&[]), at(10)), None);
        assert_eq!(fresh.pressed(&down(&["F6"]), at(20)), Some(("srv".into(), "boom".into())));
    }

    #[test]
    fn a_press_is_a_key_going_down_and_not_one_already_held() {
        let mut p = Presses::default();
        assert!(!p.update(true), "held when the call started: not a press");
        assert!(!p.update(true));
        assert!(!p.update(false));
        assert!(p.update(true), "down again: a press");
        assert!(!p.update(true), "held: no repeat");
        assert!(!p.update(false));
        assert!(p.update(true));
        // Up at the first look, then down: a press.
        let mut q = Presses::default();
        assert!(!q.update(false));
        assert!(q.update(true));
    }

    #[test]
    fn the_wheels_key_alone_ignores_modifiers_and_with_them_wants_them() {
        let down = |keys: &'static [&'static str]| move |k: &str| keys.contains(&k);
        let g = Binding::key("G");
        assert!(wheel_binding_held(&g, &down(&["G"])));
        assert!(wheel_binding_held(&g, &down(&["G", "LeftShift"])), "running in a game with the wheel open");
        assert!(!wheel_binding_held(&g, &down(&["LeftShift"])));
        let alt_g = Binding { key: "G".into(), alt: true, ..Default::default() };
        assert!(wheel_binding_held(&alt_g, &down(&["G", "LeftAlt"])));
        assert!(!wheel_binding_held(&alt_g, &down(&["G"])), "needs Alt");
        assert!(!wheel_binding_held(&alt_g, &down(&["G", "LeftAlt", "LeftCtrl"])));
    }

    #[test]
    fn bindings_save_and_load_and_unknown_keys_are_refused() {
        let b = Binding { key: "F9".into(), shift: true, ..Default::default() };
        let json = serde_json::to_string(&b).unwrap();
        assert_eq!(serde_json::from_str::<Binding>(&json).unwrap(), b);
        assert!(b.is_valid());
        assert!(!Binding::key("Semicolon").is_valid());
        assert!(!Binding::key("").is_valid());
        // Only the key is required in a saved file.
        assert_eq!(serde_json::from_str::<Binding>(r#"{"key":"V"}"#).unwrap(), Binding::key("V"));
        assert_eq!(serde_json::to_string(&InputMode::PushToTalk).unwrap(), r#""push_to_talk""#);
    }

    #[cfg(windows)]
    #[test]
    fn every_key_has_a_windows_code_and_no_two_share_one() {
        let mut seen = std::collections::HashMap::new();
        for key in KEYS {
            let code = system::code(key).unwrap_or_else(|| panic!("{key} has no code"));
            if let Some(other) = seen.insert(code, key) {
                panic!("{key} and {other} share code {code:#x}");
            }
        }
        assert_eq!(system::code("F1"), Some(0x70));
        assert_eq!(system::code("F24"), Some(0x87));
        assert_eq!(system::code("Numpad9"), Some(0x69));
        assert_eq!(system::code("Semicolon"), None);
    }

    /// Presses F24 for the whole system and reads it back (run by hand on a
    /// desktop session: `--ignored`).
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn sees_a_key_pressed_anywhere() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP};
        let send = |up: bool| {
            let input = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: 0x87, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 } },
            };
            // SAFETY: one valid INPUT of the size given.
            assert_eq!(unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) }, 1);
            std::thread::sleep(Duration::from_millis(30));
        };
        assert!(!system::down("F24"));
        send(false);
        assert!(system::down("F24"));
        assert_eq!(held_keys(), vec!["F24"]);
        send(true);
        assert!(!system::down("F24"));
    }

    /// The whole watcher against a call that isn't real: F24 held anywhere
    /// opens the mic and closes it after the delay, F23 switches mute once
    /// (run by hand on a desktop session: `--ignored`).
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn the_watcher_follows_keys_pressed_anywhere_during_a_call() {
        use crate::store::{ShareState, VoiceLink, VoiceSession};
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP};
        let key = |code: u16, up: bool| {
            let input = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: code, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 } },
            };
            // SAFETY: one valid INPUT of the size given.
            assert_eq!(unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) }, 1);
        };
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));

        let (events, _keep) = std::sync::mpsc::channel();
        let store = Arc::new(Store::new(events, false, false));
        store.set_audio_config(crate::config::AudioConfig {
            input_mode: InputMode::PushToTalk,
            ptt_key: Some(Binding::key("F24")),
            ptt_release_ms: 200,
            mute_key: Some(Binding::key("F23")),
            ..Default::default()
        });
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel();
        spawn(store.clone(), cmd_tx);

        // Not in a call: the key does nothing.
        key(0x87, false);
        wait(400);
        assert!(!talking());
        key(0x87, true);

        store.set_voice_session(Some(VoiceSession {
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
        }));
        wait(400);
        assert!(!talking(), "closed until the key is held");
        key(0x87, false);
        wait(60);
        assert!(talking(), "open while held");
        key(0x87, true);
        wait(100);
        assert!(talking(), "inside the release delay");
        wait(250);
        assert!(!talking(), "closed after it");

        // The mute shortcut: one command per press, asking for the opposite of now.
        key(0x86, false);
        wait(80);
        key(0x86, true);
        wait(80);
        assert!(matches!(cmd_rx.try_recv(), Ok(Cmd::VoiceMute { muted: true })));
        assert!(cmd_rx.try_recv().is_err());
    }
}
