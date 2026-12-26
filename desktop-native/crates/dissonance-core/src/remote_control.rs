//! Controle remoto ("Pedir controle"): someone watching a live asks to use the
//! mouse and keyboard of the computer that is sharing; the person sharing
//! allows it or not, every time, and can take it back at any moment.
//!
//! Rules, all enforced here on the computer being controlled:
//! * Off unless the person turned on "Permitir que peçam o controle da minha
//!   tela" (`config`); only then does the app say, in its LiveKit attributes,
//!   that it can be controlled ([`ATTRIBUTE`]), and only while it shares.
//! * Nothing happens without "Permitir" for that request. Only the person
//!   allowed is obeyed, only while the live runs, for at most [`MAX_CONTROL`].
//! * One person at a time: while someone controls, nobody else can ask. Their
//!   request is refused at once (`taken`) and never reaches the person sharing;
//!   the control has to be given back (or taken back) first. The app also says
//!   who controls ([`CONTROLLER_ATTRIBUTE`]), so the others see the key taken.
//! * Ctrl+Alt+Backspace, the "Retomar" key, stopping the live or leaving the
//!   call take control back at once, and everything held down goes up.
//! * The pointer only moves inside the screen or window being shared; only
//!   ordinary keys are pressed (the Windows keys never).
//! * The person at the computer comes first: while they move the mouse, and
//!   for [`OWNER_HOLD`] after, the other person's mouse is left out (`remote_input`).
//! * The other person's pointer is drawn over the shared screen with their name;
//!   the real pointer is only taken for a click, a drag or the wheel, and goes back after.
//! * A local log says who controlled and when; nothing is sent anywhere.
//!
//! Messages go on [`TOPIC`], reliable, only to the other person:
//!   viewer → sharer `{"t":"request"}`, `{"t":"release"}`, `{"t":"input","e":[…]}`
//!   sharer → viewer `{"t":"grant"}`, `{"t":"deny"}`, `{"t":"revoke"}`,
//!   `{"t":"busy"}` (the sharer is using the mouse: yours waits a moment),
//!   `{"t":"taken"}` (someone else controls already; a `deny` follows it, for
//!   apps that don't know `taken`)
//! Input: `{"k":"move","x","y"}` (0–1 of the shared picture),
//! `{"k":"button","b":"left|right|middle","down","x","y"}`, `{"k":"wheel","dx","dy"}`
//! (pixels, about 100 a notch), `{"k":"key","code":<KeyboardEvent.code>,"down"}`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use crate::store::Store;
use crate::voice::VoiceHandle;

pub const TOPIC: &str = "dissonance-remote-control";
pub const ATTRIBUTE: &str = "dissonance.control";
/// Who controls this computer now (their identity), in the same attributes: empty when
/// nobody does. The others' "Pedir controle" key shows it taken instead of asking in vain.
pub const CONTROLLER_ATTRIBUTE: &str = "dissonance.controller";

/// Control ends by itself after this long; asking again is one click.
pub const MAX_CONTROL: Duration = Duration::from_secs(30 * 60);
/// After the person at the computer moves the mouse, the controller's mouse waits this long.
pub const OWNER_HOLD: Duration = Duration::from_millis(1000);
/// How long a `busy` counts for the viewer: the wait, and the gap to the next `busy`.
pub const BUSY_SHOWN: Duration = Duration::from_millis(1400);
/// At most this many input events in one message.
pub const MAX_EVENTS: usize = 64;
/// Lines kept in the local log.
const LOG_LINES: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

impl Button {
    fn name(self) -> &'static str {
        match self {
            Button::Left => "left",
            Button::Right => "right",
            Button::Middle => "middle",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum InputEvent {
    Move { x: f32, y: f32 },
    Button { button: Button, down: bool, x: f32, y: f32 },
    Wheel { dx: i32, dy: i32 },
    Key { code: String, down: bool },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    Request,
    Release,
    Grant,
    Deny,
    Revoke,
    /// The sharer is using the mouse: the viewer's waits.
    Busy,
    /// Someone else controls already: the request was not even shown.
    Taken,
    Input(Vec<InputEvent>),
}

fn unit(v: Option<&serde_json::Value>) -> Option<f32> {
    let v = v?.as_f64()?;
    v.is_finite().then(|| v.clamp(0.0, 1.0) as f32)
}

/// A known key code (`KeyboardEvent.code`): letters, digits, F-keys, the numpad and the named keys.
pub fn known_key(code: &str) -> bool {
    windows_key(code).is_some()
}

fn event(v: &serde_json::Value) -> Option<InputEvent> {
    match v.get("k")?.as_str()? {
        "move" => Some(InputEvent::Move { x: unit(v.get("x"))?, y: unit(v.get("y"))? }),
        "button" => {
            let button = match v.get("b")?.as_str()? {
                "left" => Button::Left,
                "right" => Button::Right,
                "middle" => Button::Middle,
                _ => return None,
            };
            Some(InputEvent::Button { button, down: v.get("down")?.as_bool()?, x: unit(v.get("x"))?, y: unit(v.get("y"))? })
        }
        "wheel" => {
            let clamp = |k: &str| v.get(k).and_then(|n| n.as_f64()).filter(|n| n.is_finite()).map_or(0, |n| n.round().clamp(-2000.0, 2000.0) as i32);
            let (dx, dy) = (clamp("dx"), clamp("dy"));
            (dx != 0 || dy != 0).then_some(InputEvent::Wheel { dx, dy })
        }
        "key" => {
            let code = v.get("code")?.as_str()?;
            let down = v.get("down")?.as_bool()?;
            known_key(code).then(|| InputEvent::Key { code: code.to_string(), down })
        }
        _ => None,
    }
}

pub fn parse(payload: &[u8]) -> Option<Msg> {
    let v: serde_json::Value = serde_json::from_slice(payload).ok()?;
    Some(match v.get("t")?.as_str()? {
        "request" => Msg::Request,
        "release" => Msg::Release,
        "grant" => Msg::Grant,
        "deny" => Msg::Deny,
        "revoke" => Msg::Revoke,
        "busy" => Msg::Busy,
        "taken" => Msg::Taken,
        "input" => {
            let events: Vec<InputEvent> = v.get("e")?.as_array()?.iter().take(MAX_EVENTS).filter_map(event).collect();
            if events.is_empty() {
                return None;
            }
            Msg::Input(events)
        }
        _ => return None,
    })
}

pub fn packet(msg: &Msg) -> Vec<u8> {
    let v = match msg {
        Msg::Request => serde_json::json!({ "t": "request" }),
        Msg::Release => serde_json::json!({ "t": "release" }),
        Msg::Grant => serde_json::json!({ "t": "grant" }),
        Msg::Deny => serde_json::json!({ "t": "deny" }),
        Msg::Revoke => serde_json::json!({ "t": "revoke" }),
        Msg::Busy => serde_json::json!({ "t": "busy" }),
        Msg::Taken => serde_json::json!({ "t": "taken" }),
        Msg::Input(events) => {
            let e: Vec<serde_json::Value> = events
                .iter()
                .map(|e| match e {
                    InputEvent::Move { x, y } => serde_json::json!({ "k": "move", "x": x, "y": y }),
                    InputEvent::Button { button, down, x, y } => serde_json::json!({ "k": "button", "b": button.name(), "down": down, "x": x, "y": y }),
                    InputEvent::Wheel { dx, dy } => serde_json::json!({ "k": "wheel", "dx": dx, "dy": dy }),
                    InputEvent::Key { code, down } => serde_json::json!({ "k": "key", "code": code, "down": down }),
                })
                .collect();
            serde_json::json!({ "t": "input", "e": e })
        }
    };
    v.to_string().into_bytes()
}

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

/// Where my request to someone's live stands (as a viewer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Asked {
    #[default]
    Idle,
    Pending,
    Granted,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LogEntry {
    /// Who controlled (display name) and when it started and ended (unix ms; end `None` while on).
    pub name: String,
    pub started: u64,
    pub ended: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct Controller {
    pub identity: String,
    pub name: String,
    pub since: Instant,
}

/// Everything about control in this call.
#[derive(Debug, Default)]
pub struct ControlState {
    /// As a viewer: my requests, by sharer identity.
    pub asked: HashMap<String, Asked>,
    /// As a viewer: when each sharer last said they are using the mouse.
    pub busy: HashMap<String, Instant>,
    /// As the one sharing: who asked (identity, name), oldest first, and who controls.
    pub requests: Vec<(String, String)>,
    pub controller: Option<Controller>,
    pub log: Vec<LogEntry>,
}

/// What the call must do after a message (send something, press keys, tell the person).
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Nothing,
    /// Press these on this computer.
    Inject(Vec<InputEvent>),
    /// Let go of everything held down.
    ReleaseAll,
    /// Someone asked (a prompt shows).
    Asked,
    /// As a viewer: the sharer allowed, refused, or took control back.
    Granted,
    Denied,
    Revoked,
    /// As the one sharing: someone asked while another person controls. They are told
    /// it is taken; nothing shows here.
    Refuse,
    /// As a viewer: I asked, and someone else controls already.
    Taken,
}

impl ControlState {
    /// A message from `sender` (`name`: their display name). `sharing`: I share now;
    /// `allowed`: I turned on "Permitir que peçam o controle". `now_ms`: unix ms for the log.
    pub fn receive(&mut self, msg: Msg, sender: &str, name: &str, sharing: bool, allowed: bool, now_ms: u64) -> Outcome {
        match msg {
            // One at a time: nobody takes control from whoever has it.
            Msg::Request if sharing && allowed && self.controller.is_some() => {
                if self.controller.as_ref().is_some_and(|c| c.identity == sender) { Outcome::Nothing } else { Outcome::Refuse }
            }
            Msg::Request if sharing && allowed => {
                self.requests.retain(|(id, _)| id != sender);
                self.requests.push((sender.to_string(), name.to_string()));
                Outcome::Asked
            }
            Msg::Request => Outcome::Nothing,
            Msg::Release => {
                self.requests.retain(|(id, _)| id != sender);
                if self.controller.as_ref().is_some_and(|c| c.identity == sender) {
                    self.end(now_ms);
                    Outcome::ReleaseAll
                } else {
                    Outcome::Nothing
                }
            }
            Msg::Input(events) => {
                let obeyed = sharing && allowed && self.controller.as_ref().is_some_and(|c| c.identity == sender && c.since.elapsed() < MAX_CONTROL);
                if obeyed { Outcome::Inject(events) } else { Outcome::Nothing }
            }
            Msg::Grant => match self.asked.get(sender) {
                Some(Asked::Pending) => {
                    self.asked.insert(sender.to_string(), Asked::Granted);
                    Outcome::Granted
                }
                _ => Outcome::Nothing,
            },
            Msg::Busy => {
                if self.asked.get(sender) == Some(&Asked::Granted) {
                    self.busy.insert(sender.to_string(), Instant::now());
                }
                Outcome::Nothing
            }
            Msg::Taken => match self.asked.get(sender) {
                Some(Asked::Pending) => {
                    self.asked.insert(sender.to_string(), Asked::Idle);
                    Outcome::Taken
                }
                _ => Outcome::Nothing,
            },
            Msg::Deny | Msg::Revoke => {
                self.busy.remove(sender);
                let was = self.asked.insert(sender.to_string(), Asked::Idle);
                match (msg, was) {
                    (Msg::Deny, Some(Asked::Pending)) => Outcome::Denied,
                    (Msg::Revoke, Some(Asked::Granted)) => Outcome::Revoked,
                    _ => Outcome::Nothing,
                }
            }
        }
    }

    /// As a viewer: `sharer` is using their mouse, so mine waits (they said so just now).
    pub fn owner_busy(&self, sharer: &str) -> bool {
        self.busy.get(sharer).is_some_and(|at| at.elapsed() < BUSY_SHOWN)
    }

    /// I allow `identity`. `None` when nothing came of it (they didn't ask, or someone
    /// controls already: one at a time). Otherwise the others who were waiting too: they
    /// are told it is taken, and stop waiting.
    pub fn grant(&mut self, identity: &str, now_ms: u64) -> Option<Vec<String>> {
        if self.controller.is_some() {
            return None;
        }
        let name = self.requests.iter().find(|(id, _)| id == identity).map(|(_, n)| n.clone())?;
        let others = self.requests.drain(..).map(|(id, _)| id).filter(|id| id != identity).collect();
        self.controller = Some(Controller { identity: identity.to_string(), name: name.clone(), since: Instant::now() });
        self.log.push(LogEntry { name, started: now_ms, ended: None });
        if self.log.len() > LOG_LINES {
            self.log.remove(0);
        }
        Some(others)
    }

    pub fn deny(&mut self, identity: &str) {
        self.requests.retain(|(id, _)| id != identity);
    }

    /// Control ends (taken back, timed out, released). Returns who had it.
    pub fn end(&mut self, now_ms: u64) -> Option<String> {
        let c = self.controller.take()?;
        if let Some(entry) = self.log.iter_mut().rev().find(|e| e.ended.is_none()) {
            entry.ended = Some(now_ms);
        }
        Some(c.identity)
    }

    /// Control that ran past [`MAX_CONTROL`]: ends it, returns who had it.
    pub fn expire(&mut self, now_ms: u64) -> Option<String> {
        if self.controller.as_ref().is_some_and(|c| c.since.elapsed() >= MAX_CONTROL) {
            self.end(now_ms)
        } else {
            None
        }
    }

    /// `identity` left the call.
    pub fn forget(&mut self, identity: &str, now_ms: u64) -> bool {
        self.requests.retain(|(id, _)| id != identity);
        self.asked.remove(identity);
        self.busy.remove(identity);
        if self.controller.as_ref().is_some_and(|c| c.identity == identity) {
            self.end(now_ms);
            return true;
        }
        false
    }

    /// My live ended or I left: nobody controls, nobody waits. Returns everyone to tell (who controlled, who asked).
    pub fn stop_sharing(&mut self, now_ms: u64) -> (Option<String>, Vec<String>) {
        let had = self.end(now_ms);
        let waiting = self.requests.drain(..).map(|(id, _)| id).collect();
        (had, waiting)
    }
}

// ---------------------------------------------------------------------------
// The option, and what the app does (called by the UI and by the call)
// ---------------------------------------------------------------------------

static ALLOWED: LazyLock<AtomicBool> = LazyLock::new(|| AtomicBool::new(crate::config::Config::load().allow_remote_control));

/// Whether this computer can be controlled at all (Windows, macOS) and the person turned it on.
pub fn allowed() -> bool {
    crate::remote_input::supported() && ALLOWED.load(Ordering::Relaxed)
}

/// "Permitir que peçam o controle da minha tela". Turning it off ends any control at once.
pub fn set_allowed(store: &Store, voice: &VoiceHandle, on: bool) {
    ALLOWED.store(on, Ordering::Relaxed);
    crate::config::update(|c| c.allow_remote_control = on);
    if !on {
        stop_sharing(store, voice);
    }
    voice.announce_control();
}

fn now_ms() -> u64 {
    crate::store::unix_ms()
}

/// Viewer: asks `sharer` for control.
pub fn request(store: &Store, voice: &VoiceHandle, sharer: &str) {
    store.control(|c| c.asked.insert(sharer.to_string(), Asked::Pending));
    voice.send_control(sharer, Msg::Request);
}

/// Viewer: gives control back (or withdraws the request).
pub fn release(store: &Store, voice: &VoiceHandle, sharer: &str) {
    store.control(|c| c.asked.insert(sharer.to_string(), Asked::Idle));
    voice.send_control(sharer, Msg::Release);
}

/// Viewer: input for `sharer`'s computer (only while allowed).
pub fn send_input(store: &Store, voice: &VoiceHandle, sharer: &str, events: Vec<InputEvent>) {
    if events.is_empty() || store.control_view(|c| c.asked.get(sharer).copied()) != Some(Asked::Granted) {
        return;
    }
    for chunk in events.chunks(MAX_EVENTS) {
        voice.send_control(sharer, Msg::Input(chunk.to_vec()));
    }
}

/// Sharer: allows `identity`. The take-back shortcut starts listening.
pub fn grant(store: &std::sync::Arc<Store>, voice: &VoiceHandle, identity: &str) {
    if !allowed() {
        return;
    }
    let Some(others) = store.control(|c| c.grant(identity, now_ms())) else { return };
    voice.send_control(identity, Msg::Grant);
    voice.announce_control();
    crate::remote_input::watch_take_back(store.clone(), voice.clone());
    // Whoever else was waiting: it is taken now.
    for other in others {
        refuse_taken(voice, &other);
    }
}

/// Tells `identity` that someone else controls already. `taken` says why; the `deny` after
/// it is for an app that doesn't know `taken` (it would wait for an answer for ever).
pub fn refuse_taken(voice: &VoiceHandle, identity: &str) {
    voice.send_control(identity, Msg::Taken);
    voice.send_control(identity, Msg::Deny);
}

pub fn deny(store: &Store, voice: &VoiceHandle, identity: &str) {
    store.control(|c| c.deny(identity));
    voice.send_control(identity, Msg::Deny);
}

/// The shortcut that takes control back from anywhere, as a binding to show
/// (`remote_input` watches for these same keys).
pub fn take_back_keys() -> crate::keys::Binding {
    crate::keys::Binding { key: "Backspace".into(), ctrl: true, alt: true, shift: false }
}

/// Sharer: takes control back (the "Retomar" key, Ctrl+Alt+Backspace, the time limit).
pub fn take_back(store: &Store, voice: &VoiceHandle) {
    crate::remote_input::release_all();
    if let Some(who) = store.control(|c| c.end(now_ms())) {
        voice.send_control(&who, Msg::Revoke);
    }
    voice.announce_control();
}

/// My live ended, the option was turned off, or I left: nobody controls, nobody waits.
pub fn stop_sharing(store: &Store, voice: &VoiceHandle) {
    crate::remote_input::release_all();
    let (had, waiting) = store.control(|c| c.stop_sharing(now_ms()));
    if let Some(who) = had {
        voice.send_control(&who, Msg::Revoke);
    }
    for who in waiting {
        voice.send_control(&who, Msg::Deny);
    }
}

// ---------------------------------------------------------------------------
// Keys
// ---------------------------------------------------------------------------

/// `KeyboardEvent.code` → Windows virtual-key code and whether it is an "extended" key.
/// The only keys that can be pressed; the Windows keys are left out on purpose.
pub fn windows_key(code: &str) -> Option<(u16, bool)> {
    if let Some(c) = code.strip_prefix("Key").filter(|c| c.len() == 1 && c.as_bytes()[0].is_ascii_uppercase()) {
        return Some((c.as_bytes()[0] as u16, false));
    }
    if let Some(d) = code.strip_prefix("Digit").and_then(|d| d.parse::<u16>().ok()).filter(|d| *d <= 9) {
        return Some((0x30 + d, false));
    }
    if let Some(d) = code.strip_prefix("Numpad").and_then(|d| d.parse::<u16>().ok()).filter(|d| *d <= 9) {
        return Some((0x60 + d, false));
    }
    if let Some(n) = code.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()).filter(|n| (1..=24).contains(n)) {
        return Some((0x6F + n, false));
    }
    Some(match code {
        "Backspace" => (0x08, false),
        "Tab" => (0x09, false),
        "Enter" => (0x0D, false),
        "ShiftLeft" => (0xA0, false),
        "ShiftRight" => (0xA1, false),
        "ControlLeft" => (0xA2, false),
        "ControlRight" => (0xA3, true),
        "AltLeft" => (0xA4, false),
        "AltRight" => (0xA5, true),
        "Pause" => (0x13, false),
        "CapsLock" => (0x14, false),
        "Escape" => (0x1B, false),
        "Space" => (0x20, false),
        "PageUp" => (0x21, true),
        "PageDown" => (0x22, true),
        "End" => (0x23, true),
        "Home" => (0x24, true),
        "ArrowLeft" => (0x25, true),
        "ArrowUp" => (0x26, true),
        "ArrowRight" => (0x27, true),
        "ArrowDown" => (0x28, true),
        "Insert" => (0x2D, true),
        "Delete" => (0x2E, true),
        "ContextMenu" => (0x5D, true),
        "Semicolon" => (0xBA, false),
        "Equal" => (0xBB, false),
        "Comma" => (0xBC, false),
        "Minus" => (0xBD, false),
        "Period" => (0xBE, false),
        "Slash" => (0xBF, false),
        "Backquote" => (0xC0, false),
        "BracketLeft" => (0xDB, false),
        "Backslash" => (0xDC, false),
        "BracketRight" => (0xDD, false),
        "Quote" => (0xDE, false),
        "IntlBackslash" => (0xE2, false),
        "IntlRo" => (0xC1, false),
        "NumpadMultiply" => (0x6A, false),
        "NumpadAdd" => (0x6B, false),
        "NumpadSubtract" => (0x6D, false),
        "NumpadDecimal" => (0x6E, false),
        "NumpadDivide" => (0x6F, true),
        "NumpadEnter" => (0x0D, true),
        _ => return None,
    })
}

/// A point 0–1 of the shared picture → pixels inside `bounds` (x, y, width, height).
pub fn to_pixel(bounds: (i32, i32, i32, i32), x: f32, y: f32) -> (i32, i32) {
    let (bx, by, bw, bh) = bounds;
    (bx + (x * (bw - 1).max(0) as f32).round() as i32, by + (y * (bh - 1).max(0) as f32).round() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_message() {
        let input = Msg::Input(vec![
            InputEvent::Move { x: 0.25, y: 0.5 },
            InputEvent::Button { button: Button::Right, down: true, x: 0.0, y: 1.0 },
            InputEvent::Wheel { dx: 0, dy: -120 },
            InputEvent::Key { code: "KeyW".into(), down: false },
        ]);
        for m in [Msg::Request, Msg::Release, Msg::Grant, Msg::Deny, Msg::Revoke, Msg::Busy, Msg::Taken, input] {
            assert_eq!(parse(&packet(&m)), Some(m));
        }
    }

    #[test]
    fn drops_what_isnt_safe() {
        // Off-screen points are clamped, unknown keys and the Windows key dropped.
        let m = parse(br#"{"t":"input","e":[{"k":"move","x":7,"y":-3},{"k":"key","code":"MetaLeft","down":true},{"k":"key","code":"KeyA"}]}"#);
        assert_eq!(m, Some(Msg::Input(vec![InputEvent::Move { x: 1.0, y: 0.0 }])));
        assert_eq!(parse(br#"{"t":"input","e":[{"k":"key","code":"OSLeft","down":true}]}"#), None);
        assert_eq!(parse(br#"{"t":"run","cmd":"x"}"#), None);
        assert_eq!(windows_key("MetaRight"), None);
        assert_eq!(windows_key("KeyA"), Some((0x41, false)));
        assert_eq!(windows_key("F12"), Some((0x7B, false)));
        assert_eq!(windows_key("ArrowUp"), Some((0x26, true)));
    }

    #[test]
    fn nothing_happens_without_permission() {
        let mut s = ControlState::default();
        let keys = Msg::Input(vec![InputEvent::Key { code: "KeyA".into(), down: true }]);
        // The option is off: the request is ignored.
        assert_eq!(s.receive(Msg::Request, "bruno", "Bruno", true, false, 1), Outcome::Nothing);
        // Not sharing: ignored too.
        assert_eq!(s.receive(Msg::Request, "bruno", "Bruno", false, true, 1), Outcome::Nothing);
        // Asked, but not allowed yet: input is ignored.
        assert_eq!(s.receive(Msg::Request, "bruno", "Bruno", true, true, 1), Outcome::Asked);
        assert_eq!(s.receive(keys.clone(), "bruno", "Bruno", true, true, 2), Outcome::Nothing);
        // Allowed: only Bruno is obeyed.
        assert_eq!(s.grant("bruno", 3), Some(vec![]));
        assert!(matches!(s.receive(keys.clone(), "bruno", "Bruno", true, true, 4), Outcome::Inject(_)));
        assert_eq!(s.receive(keys.clone(), "carla", "Carla", true, true, 4), Outcome::Nothing);
        // The live ended: no longer obeyed.
        assert_eq!(s.receive(keys.clone(), "bruno", "Bruno", false, true, 5), Outcome::Nothing);
        // Taken back: logged, and no longer obeyed.
        assert_eq!(s.end(6), Some("bruno".into()));
        assert_eq!(s.receive(keys, "bruno", "Bruno", true, true, 7), Outcome::Nothing);
        assert_eq!(s.log, vec![LogEntry { name: "Bruno".into(), started: 3, ended: Some(6) }]);
    }

    #[test]
    fn one_person_controls_at_a_time() {
        let mut s = ControlState::default();
        assert_eq!(s.grant("bruno", 1), None);
        assert!(s.controller.is_none(), "nobody asked");
        // Two people ask; one is allowed: the other stops waiting and is told.
        s.receive(Msg::Request, "bruno", "Bruno", true, true, 1);
        s.receive(Msg::Request, "carla", "Carla", true, true, 1);
        assert_eq!(s.grant("bruno", 2), Some(vec!["carla".to_string()]));
        assert!(s.requests.is_empty());
        // While Bruno controls, nobody takes it from him: a new request is refused and
        // never shows, and there is nothing left to allow.
        assert_eq!(s.receive(Msg::Request, "carla", "Carla", true, true, 3), Outcome::Refuse);
        assert!(s.requests.is_empty());
        assert_eq!(s.grant("carla", 3), None);
        assert_eq!(s.controller.as_ref().map(|c| c.identity.as_str()), Some("bruno"));
        // Bruno asking again changes nothing.
        assert_eq!(s.receive(Msg::Request, "bruno", "Bruno", true, true, 3), Outcome::Nothing);
        // He gives it back: now Carla can ask and be allowed.
        assert_eq!(s.receive(Msg::Release, "bruno", "Bruno", true, true, 4), Outcome::ReleaseAll);
        assert_eq!(s.receive(Msg::Request, "carla", "Carla", true, true, 5), Outcome::Asked);
        assert_eq!(s.grant("carla", 6), Some(vec![]));
        let (had, waiting) = s.stop_sharing(7);
        assert_eq!((had.as_deref(), waiting.len()), (Some("carla"), 0));
    }

    #[test]
    fn asking_while_someone_else_controls_says_so() {
        // As the viewer: "taken" ends my wait with its own reason; the "deny" that follows is nothing new.
        let mut s = ControlState::default();
        assert_eq!(s.receive(Msg::Taken, "ana", "Ana", false, false, 1), Outcome::Nothing, "I didn't ask");
        s.asked.insert("ana".into(), Asked::Pending);
        assert_eq!(s.receive(Msg::Taken, "ana", "Ana", false, false, 2), Outcome::Taken);
        assert_eq!(s.asked.get("ana"), Some(&Asked::Idle));
        assert_eq!(s.receive(Msg::Deny, "ana", "Ana", false, false, 3), Outcome::Nothing);
    }

    #[test]
    fn as_a_viewer_only_answers_to_my_own_request_count() {
        let mut s = ControlState::default();
        assert_eq!(s.receive(Msg::Grant, "ana", "Ana", false, false, 1), Outcome::Nothing);
        s.asked.insert("ana".into(), Asked::Pending);
        assert_eq!(s.receive(Msg::Grant, "ana", "Ana", false, false, 1), Outcome::Granted);
        assert_eq!(s.receive(Msg::Revoke, "ana", "Ana", false, false, 2), Outcome::Revoked);
        assert_eq!(s.asked.get("ana"), Some(&Asked::Idle));
    }

    #[test]
    fn busy_only_counts_from_who_lets_me_control() {
        let mut s = ControlState::default();
        s.receive(Msg::Busy, "ana", "Ana", false, false, 1);
        assert!(!s.owner_busy("ana"), "I don't control Ana");
        s.asked.insert("ana".into(), Asked::Granted);
        s.receive(Msg::Busy, "ana", "Ana", false, false, 2);
        assert!(s.owner_busy("ana"));
        assert!(!s.owner_busy("bruno"));
        // Control taken back: nothing to wait for.
        s.receive(Msg::Revoke, "ana", "Ana", false, false, 3);
        assert!(!s.owner_busy("ana"));
    }

    #[test]
    fn maps_points_inside_the_shared_area() {
        assert_eq!(to_pixel((100, 50, 1920, 1080), 0.0, 0.0), (100, 50));
        assert_eq!(to_pixel((100, 50, 1920, 1080), 1.0, 1.0), (2019, 1129));
        assert_eq!(to_pixel((-1920, 0, 1920, 1080), 0.5, 0.5), (-960, 540));
    }
}
