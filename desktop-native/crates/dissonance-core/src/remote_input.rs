//! The other half of the controle remoto (`remote_control`): presses on this
//! computer what the person allowed sends, over the screen or window being
//! shared. Windows (`SendInput`) and macOS (`remote_input_mac.rs`, once the
//! person allows it there); elsewhere the app never says it can be
//! controlled, so nothing arrives here.
//!
//! Windows itself keeps this away from what an ordinary program must not
//! touch: the secure desktop (UAC prompts, Ctrl+Alt+Del) and windows of
//! programs running as administrator ignore it.
//!
//! There is one pointer for the two of them, so the person at this computer
//! comes first ([`OwnerPriority`]): when they move the mouse, what the
//! controller's mouse sends is left out until they have stopped for
//! [`OWNER_HOLD`], and the controller is told (`Msg::Busy`).
//!
//! And the controller's pointer is a ghost ([`ghost`]): where it is gets drawn
//! over the shared screen with their name (the app's overlay), and the real
//! pointer is only taken for a click, a drag or the wheel. A moment after
//! ([`RETURN_AFTER`]) it goes back to where the person here had it. So moving
//! alone presses nothing here: what only shows under a resting pointer (a
//! tooltip, a menu that opens by hovering) doesn't show for the controller.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::remote_control::{to_pixel, Button, InputEvent, Msg, OWNER_HOLD};

/// The pointer this far (pixels) from where it was left: the person here moved it.
const OWNER_MOVED_PX: i32 = 4;
/// While the person here keeps moving the mouse, the controller is told again this often.
const BUSY_EVERY: Duration = Duration::from_millis(400);
/// This long after the controller's last click or wheel turn, the pointer goes back to where
/// the person here had it (long enough for a double click to stay in one place).
pub const RETURN_AFTER: Duration = Duration::from_millis(400);

/// The one injector of the app (control comes from one person at a time).
static INJECTOR: LazyLock<Mutex<Injector>> = LazyLock::new(Default::default);
static WATCHING: AtomicBool = AtomicBool::new(false);

/// Presses `events` over the shared screen or window (`screen`: a screen, else a window; `id` its capture id).
pub fn inject(events: &[InputEvent], screen: bool, id: u64) {
    let bounds = shared_bounds(screen, id);
    INJECTOR.lock().apply(&mut System, events, bounds, Instant::now());
}

pub fn release_all() {
    INJECTOR.lock().release_all(&mut System);
}

/// Where the controller's pointer is, 0–1 of the shared picture, while someone controls
/// and has moved it: what the overlay draws on this screen.
pub fn ghost() -> Option<(f32, f32)> {
    INJECTOR.lock().ghost
}

/// While someone controls: Ctrl+Alt+Backspace takes control back, from anywhere (even a game),
/// and the pointer is looked at, so the person here moving the mouse comes first.
/// The watch ends by itself once nobody controls.
pub fn watch_take_back(store: std::sync::Arc<crate::store::Store>, voice: crate::voice::VoiceHandle) {
    if !supported() || WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::Builder::new()
        .name("take-back".into())
        .spawn(move || {
            let mut was_down = false;
            let mut told: Option<Instant> = None;
            while let Some(controller) = store.control_view(|c| c.controller.as_ref().map(|c| c.identity.clone())) {
                let down = sys::take_back_pressed();
                if down && !was_down {
                    crate::remote_control::take_back(&store, &voice);
                }
                was_down = down;
                // The person here moved the mouse: the controller waits, and is told so.
                let now = Instant::now();
                if INJECTOR.lock().look(&mut System, now) && told.is_none_or(|t| now.duration_since(t) >= BUSY_EVERY) {
                    voice.send_control(&controller, Msg::Busy);
                    told = Some(now);
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            WATCHING.store(false, Ordering::SeqCst);
        })
        .ok();
}

/// Whether this computer can be controlled (screenshots: `DISSONANCE_CONTROL_DEMO` shows the option anywhere).
pub fn supported() -> bool {
    cfg!(any(windows, target_os = "macos")) || std::env::var_os("DISSONANCE_CONTROL_DEMO").is_some()
}

/// Whether macOS drops what we press until the person allows it ([`ask_permission`]).
pub fn needs_permission() -> bool {
    #[cfg(target_os = "macos")]
    return !sys::available();
    #[cfg(not(target_os = "macos"))]
    false
}

/// Asks the person to allow it, in the system's settings.
pub fn ask_permission() {
    #[cfg(target_os = "macos")]
    sys::ask();
}

/// The mouse and keyboard of this computer, as the injector uses them (the tests use a pretend one).
pub trait Desk {
    fn move_to(&mut self, x: i32, y: i32);
    fn button(&mut self, button: Button, down: bool);
    fn wheel(&mut self, horizontal: bool, amount: i32);
    /// `code`: a `KeyboardEvent.code`, already known (`remote_control::known_key`).
    fn key(&mut self, code: &str, down: bool);
    /// Where the pointer is, when the system tells.
    fn pointer(&mut self) -> Option<(i32, i32)>;
}

/// The real ones.
struct System;

impl Desk for System {
    fn move_to(&mut self, x: i32, y: i32) {
        sys::move_to(x, y);
    }
    fn button(&mut self, button: Button, down: bool) {
        sys::button(button, down);
    }
    fn wheel(&mut self, horizontal: bool, amount: i32) {
        sys::wheel(horizontal, amount);
    }
    fn key(&mut self, code: &str, down: bool) {
        sys::key(code, down);
    }
    fn pointer(&mut self) -> Option<(i32, i32)> {
        sys::pointer()
    }
}

/// Who has the mouse. The pointer is where the controller left it, or where it was last
/// seen; found somewhere else, the person at this computer moved it, and from then until
/// they have stopped for [`OWNER_HOLD`] the controller's mouse is left out.
#[derive(Debug, Default)]
pub struct OwnerPriority {
    expected: Option<(i32, i32)>,
    until: Option<Instant>,
}

impl OwnerPriority {
    /// The pointer is at `pos` now. True when the person here moved it.
    pub fn seen(&mut self, pos: (i32, i32), now: Instant) -> bool {
        // Small steps add up (the place is only taken anew once it counts as a move), so a
        // slow hand counts too; a mouse that trembles on the desk does not.
        let moved = self.expected.is_some_and(|e| (pos.0 - e.0).abs().max((pos.1 - e.1).abs()) >= OWNER_MOVED_PX);
        if moved {
            self.until = Some(now + OWNER_HOLD);
        }
        if moved || self.expected.is_none() {
            self.expected = Some(pos);
        }
        moved
    }

    /// The controller's mouse left the pointer at `pos`.
    pub fn placed(&mut self, pos: (i32, i32)) {
        self.expected = Some(pos);
    }

    /// Whether the controller's mouse is left out now.
    pub fn holds(&self, now: Instant) -> bool {
        self.until.is_some_and(|until| now < until)
    }
}

fn button_named(name: &str) -> Button {
    match name {
        "Right" => Button::Right,
        "Middle" => Button::Middle,
        _ => Button::Left,
    }
}

/// Presses events and remembers what is held down, so it can all go up at the end.
#[derive(Default)]
pub struct Injector {
    held: HashSet<String>,
    owner: OwnerPriority,
    /// Where the controller's pointer is (0–1 of the shared picture).
    ghost: Option<(f32, f32)>,
    /// Where the person here had the pointer when the controller took it for a click.
    home: Option<(i32, i32)>,
    /// When to put it back there.
    return_at: Option<Instant>,
}

impl Injector {
    /// Looks at the pointer. True when the person here moved it: the controller's mouse
    /// buttons go up at once (nothing is dragged along by the owner's hand).
    pub fn look(&mut self, desk: &mut dyn Desk, now: Instant) -> bool {
        let moved = desk.pointer().is_some_and(|pos| self.owner.seen(pos, now));
        if moved {
            let buttons: Vec<String> = self.held.iter().filter(|name| name.starts_with("b:")).cloned().collect();
            for name in buttons {
                self.held.remove(&name);
                desk.button(button_named(&name[2..]), false);
            }
            // The pointer is theirs again, where they put it: nowhere to take it back to.
            self.home = None;
            self.return_at = None;
        } else if self.return_at.is_some_and(|at| now >= at) && !self.buttons_held() {
            // The controller's click is over: the pointer goes back to where it was.
            self.return_at = None;
            if let Some((x, y)) = self.home.take() {
                self.place(desk, x, y);
            }
        }
        moved
    }

    fn buttons_held(&self) -> bool {
        self.held.iter().any(|name| name.starts_with("b:"))
    }

    /// Takes the real pointer to (x, y) for the controller, remembering where the person
    /// here had it.
    fn take(&mut self, desk: &mut dyn Desk, x: i32, y: i32) {
        if self.home.is_none() {
            self.home = desk.pointer();
        }
        self.return_at = None;
        self.place(desk, x, y);
    }

    /// Moves the pointer for the controller and remembers where it was left.
    fn place(&mut self, desk: &mut dyn Desk, x: i32, y: i32) {
        desk.move_to(x, y);
        // Read back: the system may have kept it inside the screens.
        let at = desk.pointer().unwrap_or((x, y));
        self.owner.placed(at);
    }

    /// `bounds`: the shared screen or window (x, y, width, height), see [`shared_bounds`].
    pub fn apply(&mut self, desk: &mut dyn Desk, events: &[InputEvent], bounds: Option<(i32, i32, i32, i32)>, now: Instant) {
        // Looked at here too: a move made just before these events counts.
        self.look(desk, now);
        // The person here is using the mouse: the controller's mouse waits. Keys still go.
        let waits = self.owner.holds(now);
        for e in events {
            match e {
                InputEvent::Move { x, y } => {
                    // Only the ghost moves, unless a button is down: then it is a drag.
                    self.ghost = Some((*x, *y));
                    if let (false, true, Some(b)) = (waits, self.buttons_held(), bounds) {
                        let (px, py) = to_pixel(b, *x, *y);
                        self.place(desk, px, py);
                    }
                }
                InputEvent::Button { button, down, x, y } => {
                    self.ghost = Some((*x, *y));
                    let Some(b) = bounds else { continue };
                    let name = format!("b:{button:?}");
                    // An "up" for a button never pressed here (it was down before control) is dropped.
                    if !*down && !self.held.remove(&name) {
                        continue;
                    }
                    if waits {
                        // No new press; a button still down goes up where the pointer is.
                        if !*down {
                            desk.button(*button, false);
                        }
                        continue;
                    }
                    let (px, py) = to_pixel(b, *x, *y);
                    if *down {
                        self.held.insert(name);
                        self.take(desk, px, py);
                    } else {
                        self.place(desk, px, py);
                    }
                    desk.button(*button, *down);
                    if !self.buttons_held() {
                        self.return_at = Some(now + RETURN_AFTER);
                    }
                }
                InputEvent::Wheel { dx, dy } => {
                    if waits {
                        continue;
                    }
                    // The wheel turns what is under the pointer: under the ghost, then.
                    if let (Some((gx, gy)), Some(b), false) = (self.ghost, bounds, self.buttons_held()) {
                        let (px, py) = to_pixel(b, gx, gy);
                        self.take(desk, px, py);
                        self.return_at = Some(now + RETURN_AFTER);
                    }
                    // Browsers give pixels (about 100 a notch); Windows wants 120 a notch, up positive.
                    if *dy != 0 {
                        desk.wheel(false, -dy * 120 / 100);
                    }
                    if *dx != 0 {
                        desk.wheel(true, dx * 120 / 100);
                    }
                }
                InputEvent::Key { code, down } => {
                    let name = format!("k:{code}");
                    if !*down && !self.held.remove(&name) {
                        continue;
                    }
                    if *down {
                        self.held.insert(name);
                    }
                    desk.key(code, *down);
                }
            }
        }
    }

    /// Everything held down goes up (control ended), and the next control starts afresh.
    pub fn release_all(&mut self, desk: &mut dyn Desk) {
        for name in self.held.drain() {
            if let Some(code) = name.strip_prefix("k:") {
                desk.key(code, false);
            } else if let Some(b) = name.strip_prefix("b:") {
                desk.button(button_named(b), false);
            }
        }
        // The pointer goes back to where the person here had it.
        if let Some((x, y)) = self.home.take() {
            desk.move_to(x, y);
        }
        self.return_at = None;
        self.ghost = None;
        self.owner = OwnerPriority::default();
    }
}

/// Where the shared screen or window is on this computer, in physical pixels
/// (on a Mac, in points: what its pointer moves in).
/// `screen`: a screen (its capture id) or a window (its handle).
pub fn shared_bounds(screen: bool, id: u64) -> Option<(i32, i32, i32, i32)> {
    sys::bounds(screen, id)
}

#[cfg(windows)]
mod sys {
    use super::Button;
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayDevicesW, EnumDisplaySettingsW, DEVMODEW, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC,
        MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
        MOUSEEVENTF_WHEEL, MOUSEINPUT,
    };
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect, IsIconic, IsWindow, SetCursorPos};

    fn send(input: INPUT) {
        unsafe {
            SendInput(1, &input, size_of::<INPUT>() as i32);
        }
    }

    fn mouse(flags: u32, data: i32) {
        send(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } } });
    }

    pub fn move_to(x: i32, y: i32) {
        unsafe {
            SetCursorPos(x, y);
        }
    }

    pub fn pointer() -> Option<(i32, i32)> {
        let mut p = POINT { x: 0, y: 0 };
        (unsafe { GetCursorPos(&mut p) } != 0).then_some((p.x, p.y))
    }

    pub fn button(b: Button, down: bool) {
        let flags = match (b, down) {
            (Button::Left, true) => MOUSEEVENTF_LEFTDOWN,
            (Button::Left, false) => MOUSEEVENTF_LEFTUP,
            (Button::Right, true) => MOUSEEVENTF_RIGHTDOWN,
            (Button::Right, false) => MOUSEEVENTF_RIGHTUP,
            (Button::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
            (Button::Middle, false) => MOUSEEVENTF_MIDDLEUP,
        };
        mouse(flags, 0);
    }

    pub fn wheel(horizontal: bool, amount: i32) {
        mouse(if horizontal { MOUSEEVENTF_HWHEEL } else { MOUSEEVENTF_WHEEL }, amount);
    }

    pub fn key(code: &str, down: bool) {
        let Some((vk, extended)) = crate::remote_control::windows_key(code) else { return };
        let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
        let mut flags = 0;
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if !down {
            flags |= KEYEVENTF_KEYUP;
        }
        send(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } });
    }

    /// Ctrl+Alt+Backspace held down right now.
    pub fn take_back_pressed() -> bool {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_BACK, VK_CONTROL, VK_MENU};
        let down = |vk: u16| (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0;
        down(VK_CONTROL) && down(VK_MENU) && down(VK_BACK)
    }

    pub fn bounds(screen: bool, id: u64) -> Option<(i32, i32, i32, i32)> {
        if screen {
            // The capture's screen id is the display device's index.
            let mut device: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
            device.cb = size_of::<DISPLAY_DEVICEW>() as u32;
            if unsafe { EnumDisplayDevicesW(std::ptr::null(), id as u32, &mut device, 0) } == 0 {
                return None;
            }
            let mut mode: DEVMODEW = unsafe { std::mem::zeroed() };
            mode.dmSize = size_of::<DEVMODEW>() as u16;
            if unsafe { EnumDisplaySettingsW(device.DeviceName.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) } == 0 {
                return None;
            }
            let pos = unsafe { mode.Anonymous1.Anonymous2.dmPosition };
            Some((pos.x, pos.y, mode.dmPelsWidth as i32, mode.dmPelsHeight as i32))
        } else {
            let hwnd = id as usize as HWND;
            if unsafe { IsWindow(hwnd) } == 0 || unsafe { IsIconic(hwnd) } != 0 {
                return None;
            }
            let mut r: RECT = unsafe { std::mem::zeroed() };
            if unsafe { GetWindowRect(hwnd, &mut r) } == 0 {
                return None;
            }
            Some((r.left, r.top, r.right - r.left, r.bottom - r.top))
        }
    }
}

#[cfg(target_os = "macos")]
#[path = "remote_input_mac.rs"]
mod sys;

#[cfg(not(any(windows, target_os = "macos")))]
mod sys {
    use super::Button;
    pub fn move_to(_x: i32, _y: i32) {}
    pub fn pointer() -> Option<(i32, i32)> {
        None
    }
    pub fn button(_b: Button, _down: bool) {}
    pub fn wheel(_horizontal: bool, _amount: i32) {}
    pub fn key(_code: &str, _down: bool) {}
    pub fn take_back_pressed() -> bool {
        false
    }
    pub fn bounds(_screen: bool, _id: u64) -> Option<(i32, i32, i32, i32)> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pretend computer: remembers what was done to it, and where its pointer is.
    struct Pretend {
        at: (i32, i32),
        log: Vec<String>,
    }

    impl Default for Pretend {
        fn default() -> Self {
            // The person here left the pointer at 640,480.
            Self { at: (640, 480), log: Vec::new() }
        }
    }

    impl Desk for Pretend {
        fn move_to(&mut self, x: i32, y: i32) {
            self.at = (x, y);
            self.log.push(format!("move {x},{y}"));
        }
        fn button(&mut self, button: Button, down: bool) {
            self.log.push(format!("{button:?} {}", if down { "down" } else { "up" }));
        }
        fn wheel(&mut self, _horizontal: bool, amount: i32) {
            self.log.push(format!("wheel {amount}"));
        }
        fn key(&mut self, code: &str, down: bool) {
            self.log.push(format!("key {code} {}", if down { "down" } else { "up" }));
        }
        fn pointer(&mut self) -> Option<(i32, i32)> {
            Some(self.at)
        }
    }

    const SCREEN: Option<(i32, i32, i32, i32)> = Some((0, 0, 1001, 1001));
    const MS: Duration = Duration::from_millis(1);

    fn mv(x: f32, y: f32) -> InputEvent {
        InputEvent::Move { x, y }
    }

    fn left(down: bool) -> InputEvent {
        InputEvent::Button { button: Button::Left, down, x: 0.5, y: 0.5 }
    }

    #[test]
    fn the_controllers_pointer_is_a_ghost_until_it_clicks() {
        let (mut desk, mut inj, t0) = (Pretend::default(), Injector::default(), Instant::now());
        // Moving: only the ghost goes there; the real pointer stays with the person here.
        inj.apply(&mut desk, &[mv(0.1, 0.1), mv(0.2, 0.2)], SCREEN, t0);
        assert_eq!(inj.ghost, Some((0.2, 0.2)));
        assert!(desk.log.is_empty());
        assert_eq!(desk.at, (640, 480));
        // A click takes the pointer there; a move with the button down is a drag.
        inj.apply(&mut desk, &[left(true), mv(0.6, 0.6)], SCREEN, t0 + MS * 40);
        assert_eq!(desk.log, ["move 500,500", "Left down", "move 600,600"]);
        inj.apply(&mut desk, &[left(false)], SCREEN, t0 + MS * 80);
        assert_eq!(desk.log[3..], ["move 500,500", "Left up"]);
        // None of that is taken for the owner moving the mouse.
        assert!(!inj.look(&mut desk, t0 + MS * 120));
        assert_eq!(desk.at, (500, 500), "still there: a second click may come");
        // A moment later the pointer is back where the person here had it.
        assert!(!inj.look(&mut desk, t0 + MS * 80 + RETURN_AFTER));
        assert_eq!(desk.at, (640, 480));
        assert!(!inj.look(&mut desk, t0 + MS * 120 + RETURN_AFTER), "nor is the way back");
        assert_eq!(inj.ghost, Some((0.5, 0.5)));
    }

    #[test]
    fn a_double_click_stays_in_one_place() {
        let (mut desk, mut inj, t0) = (Pretend::default(), Injector::default(), Instant::now());
        inj.apply(&mut desk, &[left(true), left(false)], SCREEN, t0);
        // The second press comes before the pointer went back: it doesn't go in between.
        inj.look(&mut desk, t0 + MS * 150);
        inj.apply(&mut desk, &[left(true), left(false)], SCREEN, t0 + MS * 200);
        assert!(!desk.log.iter().any(|l| l == "move 640,480"));
        inj.look(&mut desk, t0 + MS * 200 + RETURN_AFTER);
        assert_eq!(desk.at, (640, 480), "back to where the owner had it, not to the first click");
    }

    #[test]
    fn the_wheel_turns_what_is_under_the_ghost() {
        let (mut desk, mut inj, t0) = (Pretend::default(), Injector::default(), Instant::now());
        inj.apply(&mut desk, &[mv(0.3, 0.3), InputEvent::Wheel { dx: 0, dy: 100 }], SCREEN, t0);
        assert_eq!(desk.log, ["move 300,300", "wheel -120"]);
        inj.look(&mut desk, t0 + RETURN_AFTER);
        assert_eq!(desk.at, (640, 480));
    }

    #[test]
    fn the_owner_moving_the_mouse_comes_first() {
        let (mut desk, mut inj, t0) = (Pretend::default(), Injector::default(), Instant::now());
        inj.apply(&mut desk, &[mv(0.1, 0.1), left(true)], SCREEN, t0);
        desk.log.clear();
        // The owner takes the mouse somewhere else.
        desk.at = (700, 300);
        assert!(inj.look(&mut desk, t0 + MS * 40), "seen as the owner's move");
        // The controller's button goes up at once, where the pointer is (no jump back).
        assert_eq!(desk.log, ["Left up"]);
        desk.log.clear();
        // What the controller's mouse sends meanwhile is left out; the ghost and the keys still go.
        let events = [mv(0.9, 0.9), left(true), left(false), InputEvent::Wheel { dx: 0, dy: 100 }, InputEvent::Key { code: "KeyA".into(), down: true }];
        inj.apply(&mut desk, &events, SCREEN, t0 + MS * 500);
        assert_eq!(desk.log, ["key KeyA down"]);
        assert_eq!(desk.at, (700, 300), "the pointer stayed with the owner");
        assert_eq!(inj.ghost, Some((0.5, 0.5)), "the ghost went on");
        // The owner keeps moving: the wait goes on from the last move.
        desk.at = (760, 300);
        assert!(inj.look(&mut desk, t0 + MS * 900));
        inj.apply(&mut desk, &[left(true)], SCREEN, t0 + MS * 1800);
        assert_eq!(desk.at, (760, 300));
        // Nothing takes the pointer "back" from where the owner put it.
        inj.look(&mut desk, t0 + MS * 1850);
        assert_eq!(desk.at, (760, 300));
        // Stopped for the whole wait: the controller can click again.
        inj.apply(&mut desk, &[left(true)], SCREEN, t0 + MS * 900 + OWNER_HOLD);
        assert_eq!(desk.at, (500, 500));
    }

    #[test]
    fn a_trembling_mouse_is_not_the_owner_but_a_slow_hand_is() {
        let mut owner = OwnerPriority::default();
        let t0 = Instant::now();
        assert!(!owner.seen((100, 100), t0), "the first look only notes the place");
        assert!(!owner.seen((101, 99), t0));
        assert!(!owner.seen((99, 101), t0));
        assert!(!owner.holds(t0));
        // One pixel at a time, always the same way: it adds up.
        assert!(!owner.seen((102, 100), t0));
        assert!(!owner.seen((103, 100), t0));
        assert!(owner.seen((104, 100), t0));
        assert!(owner.holds(t0 + OWNER_HOLD - MS));
        assert!(!owner.holds(t0 + OWNER_HOLD));
    }

    #[test]
    fn the_end_of_control_lets_go_and_starts_afresh() {
        let (mut desk, mut inj, t0) = (Pretend::default(), Injector::default(), Instant::now());
        inj.apply(&mut desk, &[left(true), InputEvent::Key { code: "ShiftLeft".into(), down: true }], SCREEN, t0);
        desk.log.clear();
        inj.release_all(&mut desk);
        // Both go up (in any order), then the pointer is back where the person here had it.
        let mut ups = desk.log[..2].to_vec();
        ups.sort();
        assert_eq!(ups, ["Left up", "key ShiftLeft up"]);
        assert_eq!(desk.log[2..], ["move 640,480"]);
        assert_eq!(inj.ghost, None, "no ghost left on the screen");
        // The next person allowed starts from nothing.
        desk.log.clear();
        inj.apply(&mut desk, &[mv(0.5, 0.5)], SCREEN, t0 + MS * 10);
        assert!(desk.log.is_empty());
        assert_eq!(inj.ghost, Some((0.5, 0.5)));
    }
}
