//! A Mac's mouse and keyboard, for the controle remoto (`crate::remote_input`):
//! Quartz events, posted where the hardware's enter. Places are points of the
//! global screen space (0,0 at the main screen's top left), not pixels.
//!
//! macOS drops the events, without a word, until the person allows the app under
//! Privacy & Security › Accessibility ([`available`]). The Command key is never
//! pressed, like the Windows key on Windows: only ordinary keys.

use super::Button;
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{
    CGAssociateMouseAndMouseCursorPosition, CGEvent, CGEventField, CGEventFlags, CGEventTapLocation, CGEventType, CGMouseButton,
    CGPreflightPostEventAccess, CGRequestPostEventAccess, CGScrollEventUnit, CGWarpMouseCursorPosition,
};
use parking_lot::Mutex;
use std::time::{Duration, Instant};

/// Whether macOS lets the app press things.
pub fn available() -> bool {
    CGPreflightPostEventAccess()
}

/// Puts the app on the Accessibility list and opens that list.
pub fn ask() {
    CGRequestPostEventAccess();
    crate::keys_mac::open_privacy("Privacy_Accessibility");
}

/// Two presses closer than this are a double click (the system's usual time): on a Mac
/// the event itself says which click it is.
const DOUBLE_CLICK: Duration = Duration::from_millis(500);
const DOUBLE_CLICK_PT: i32 = 4;

/// What an event has to say about the ones before it.
struct Hands {
    /// The button held down: a move is then a drag.
    dragging: Option<Button>,
    /// The last press, and how many in a row it made.
    pressed: Option<(Button, (i32, i32), Instant, i64)>,
    /// The modifiers held, by side (`NX_DEVICE…KEYMASK`).
    modifiers: u64,
}

static HANDS: Mutex<Hands> = Mutex::new(Hands { dragging: None, pressed: None, modifiers: 0 });

impl Hands {
    /// Which click in a row a press of `button` at `at` is.
    fn press(&mut self, button: Button, at: (i32, i32), now: Instant) -> i64 {
        let count = match self.pressed {
            Some((b, (x, y), when, count))
                if b == button && now.duration_since(when) <= DOUBLE_CLICK && (x - at.0).abs().max((y - at.1).abs()) <= DOUBLE_CLICK_PT =>
            {
                count + 1
            }
            _ => 1,
        };
        self.pressed = Some((button, at, now, count));
        self.dragging = Some(button);
        count
    }

    /// The event flags for the modifiers held: each side's bit and the "either side" one.
    fn flags(&self) -> u64 {
        MODIFIERS.iter().filter(|m| self.modifiers & m.1 != 0).fold(0, |flags, m| flags | m.1 | m.2)
    }
}

/// Code, side's bit, either side's bit.
const MODIFIERS: [(&str, u64, u64); 6] = [
    ("ShiftLeft", 0x02, 0x2_0000),
    ("ShiftRight", 0x04, 0x2_0000),
    ("ControlLeft", 0x01, 0x4_0000),
    ("ControlRight", 0x2000, 0x4_0000),
    ("AltLeft", 0x20, 0x8_0000),
    ("AltRight", 0x40, 0x8_0000),
];
const CAPS_LOCK: u64 = 0x1_0000;
const NUMPAD: u64 = 0x20_0000;
const FN: u64 = 0x80_0000;

/// Posts it saying which modifiers are held: the controller's, and the `own` marks of its
/// key. Left to macOS, it would say what the events before it said: after an arrow or a
/// function key, that Fn is held, and then a plain letter is a system shortcut.
fn post(event: &CGEvent, hands: &Hands, own: u64) {
    let flags = CGEvent::flags(Some(event)).0 & CAPS_LOCK | hands.flags() | own;
    CGEvent::set_flags(Some(event), CGEventFlags(flags));
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(event));
}

fn point((x, y): (i32, i32)) -> CGPoint {
    CGPoint { x: x as f64, y: y as f64 }
}

fn cg(button: Button) -> CGMouseButton {
    match button {
        Button::Left => CGMouseButton::Left,
        Button::Right => CGMouseButton::Right,
        Button::Middle => CGMouseButton::Center,
    }
}

pub fn move_to(x: i32, y: i32) {
    // Already there: a move would make the click a drag to nowhere.
    if pointer() == Some((x, y)) {
        return;
    }
    let hands = HANDS.lock();
    // The pointer itself, at once (an event alone gets there a moment later, and the
    // place read back would look like the person here moving it). macOS then ignores the
    // real mouse for a quarter of a second, unless told not to.
    CGWarpMouseCursorPosition(point((x, y)));
    CGAssociateMouseAndMouseCursorPosition(true);
    // And the event, for the programs under it.
    let kind = match hands.dragging {
        None => CGEventType::MouseMoved,
        Some(Button::Left) => CGEventType::LeftMouseDragged,
        Some(Button::Right) => CGEventType::RightMouseDragged,
        Some(Button::Middle) => CGEventType::OtherMouseDragged,
    };
    if let Some(e) = CGEvent::new_mouse_event(None, kind, point((x, y)), hands.dragging.map_or(CGMouseButton::Left, cg)) {
        post(&e, &hands, 0);
    }
}

pub fn pointer() -> Option<(i32, i32)> {
    let at = CGEvent::location(Some(&*CGEvent::new(None)?));
    Some((at.x.round() as i32, at.y.round() as i32))
}

pub fn button(button: Button, down: bool) {
    let Some(at) = pointer() else { return };
    let mut hands = HANDS.lock();
    let kind = match (button, down) {
        (Button::Left, true) => CGEventType::LeftMouseDown,
        (Button::Left, false) => CGEventType::LeftMouseUp,
        (Button::Right, true) => CGEventType::RightMouseDown,
        (Button::Right, false) => CGEventType::RightMouseUp,
        (Button::Middle, true) => CGEventType::OtherMouseDown,
        (Button::Middle, false) => CGEventType::OtherMouseUp,
    };
    let clicks = if down {
        hands.press(button, at, Instant::now())
    } else {
        hands.dragging = hands.dragging.filter(|b| *b != button);
        hands.pressed.map_or(1, |p| p.3)
    };
    if let Some(e) = CGEvent::new_mouse_event(None, kind, point(at), cg(button)) {
        CGEvent::set_integer_value_field(Some(&e), CGEventField::MouseEventClickState, clicks);
        post(&e, &hands, 0);
    }
}

/// `amount`: 120 a notch, up and right positive (Windows' way). On a Mac it is pixels,
/// about 100 a notch, up and left positive.
pub fn wheel(horizontal: bool, amount: i32) {
    let pixels = (amount as f32 / 1.2).round() as i32;
    let (up, left) = if horizontal { (0, -pixels) } else { (pixels, 0) };
    if let Some(e) = CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Pixel, 2, up, left, 0) {
        post(&e, &HANDS.lock(), 0);
    }
}

pub fn key(code: &str, down: bool) {
    let Some(key) = virtual_key(code) else { return };
    let mut hands = HANDS.lock();
    if let Some((_, side, _)) = MODIFIERS.iter().find(|m| m.0 == code) {
        if down {
            hands.modifiers |= side;
        } else {
            hands.modifiers &= !side;
        }
    }
    if let Some(e) = CGEvent::new_keyboard_event(None, key, down) {
        // Let go without them, so that nothing after it is taken for Fn held.
        post(&e, &hands, if down { marks(code) } else { 0 });
    }
}

/// The marks a Mac's keyboard puts on the presses of some keys.
fn marks(code: &str) -> u64 {
    match code {
        _ if code.starts_with("Arrow") => NUMPAD | FN,
        _ if code.starts_with("Numpad") => NUMPAD,
        "Home" | "End" | "PageUp" | "PageDown" | "Insert" | "Delete" => FN,
        _ if code.strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok()) => FN,
        _ => 0,
    }
}

/// `KeyboardEvent.code` → virtual key (`kVK_…`), both by the key's place on the
/// keyboard. `None`: not on a Mac's keyboard, or Caps Lock (an event doesn't turn it on).
fn virtual_key(code: &str) -> Option<u16> {
    Some(match code {
        "Escape" => 0x35,
        "ShiftLeft" => 0x38,
        "ShiftRight" => 0x3C,
        "ControlLeft" => 0x3B,
        "ControlRight" => 0x3E,
        "AltLeft" => 0x3A,
        "AltRight" => 0x3D,
        "ContextMenu" => 0x6E,
        "NumpadEnter" => 0x4C,
        "Equal" => 0x18,
        "Minus" => 0x1B,
        "BracketRight" => 0x1E,
        "BracketLeft" => 0x21,
        "Quote" => 0x27,
        "Semicolon" => 0x29,
        "Backslash" => 0x2A,
        "Comma" => 0x2B,
        "Slash" => 0x2C,
        "Period" => 0x2F,
        "Backquote" => 0x32,
        "IntlBackslash" => 0x0A,
        "IntlRo" => 0x5E,
        // The rest are the shortcuts' keys, under almost the same names.
        _ => {
            let name = ["Key", "Digit", "Arrow"].iter().find_map(|p| code.strip_prefix(p)).unwrap_or(code);
            return crate::keys_mac::code(name);
        }
    })
}

/// Ctrl+Alt+Backspace (Control+Option+Delete) held down right now.
pub fn take_back_pressed() -> bool {
    let down = crate::keys_mac::down;
    (down("LeftCtrl") || down("RightCtrl")) && (down("LeftAlt") || down("RightAlt")) && down("Backspace")
}

/// Everything is shared through the system's picker, so nothing here has an id.
pub fn bounds(_screen: bool, _id: u64) -> Option<(i32, i32, i32, i32)> {
    crate::screen_audio::picked_bounds()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_a_controller_sends_has_a_code_of_its_own() {
        let mut codes: Vec<String> = ('A'..='Z').map(|c| format!("Key{c}")).collect();
        codes.extend((0..=9).flat_map(|n| [format!("Digit{n}"), format!("Numpad{n}")]));
        codes.extend((1..=20).map(|n| format!("F{n}")));
        let named = "Backspace Tab Enter ShiftLeft ShiftRight ControlLeft ControlRight AltLeft AltRight Escape Space PageUp PageDown End Home ArrowLeft \
            ArrowUp ArrowRight ArrowDown Insert Delete ContextMenu Semicolon Equal Comma Minus Period Slash Backquote BracketLeft Backslash BracketRight \
            Quote IntlBackslash IntlRo NumpadMultiply NumpadAdd NumpadSubtract NumpadDecimal NumpadDivide NumpadEnter";
        codes.extend(named.split_whitespace().map(String::from));
        let mut seen = std::collections::HashMap::new();
        for code in codes {
            let key = virtual_key(&code).unwrap_or_else(|| panic!("{code} has no key"));
            assert_eq!(seen.insert(key, code.clone()), None, "{code} shares its key");
        }
        assert_eq!((virtual_key("KeyA"), virtual_key("Digit1"), virtual_key("ArrowUp")), (Some(0), Some(0x12), Some(0x7E)));
        // Command (0x36, 0x37) is under no name.
        assert!(!seen.contains_key(&0x36) && !seen.contains_key(&0x37));
    }

    #[test]
    fn clicks_in_a_row_are_counted() {
        let mut hands = Hands { dragging: None, pressed: None, modifiers: 0 };
        let t = Instant::now();
        let ms = Duration::from_millis;
        assert_eq!(hands.press(Button::Left, (10, 10), t), 1);
        assert_eq!(hands.press(Button::Left, (12, 9), t + ms(200)), 2);
        assert_eq!(hands.press(Button::Left, (12, 9), t + ms(400)), 3);
        assert_eq!(hands.press(Button::Right, (12, 9), t + ms(500)), 1, "another button");
        assert_eq!(hands.press(Button::Right, (90, 9), t + ms(600)), 1, "another place");
        assert_eq!(hands.press(Button::Right, (90, 9), t + ms(1200)), 1, "too late");
    }

    #[test]
    fn modifiers_say_their_side_too() {
        let hands = |modifiers| Hands { dragging: None, pressed: None, modifiers }.flags();
        assert_eq!(hands(0), 0);
        assert_eq!(hands(0x02), 0x2_0002);
        assert_eq!(hands(0x04 | 0x01), 0x6_0005);
        // Never Command's (0x10_0000 and its sides).
        assert_eq!(hands(!0) & 0x10_0018, 0);
    }

    #[test]
    fn only_some_keys_carry_a_mark() {
        assert_eq!(marks("ArrowLeft"), 0xA0_0000);
        assert_eq!((marks("F5"), marks("Delete")), (FN, FN));
        assert_eq!((marks("Numpad4"), marks("NumpadEnter")), (NUMPAD, NUMPAD));
        assert_eq!((marks("KeyF"), marks("Digit1"), marks("Backspace")), (0, 0, 0));
    }
}
