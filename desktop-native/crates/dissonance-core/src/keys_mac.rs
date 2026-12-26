//! Asking macOS which keys are down (push-to-talk and the call's shortcuts;
//! see `crate::keys`).
//!
//! A plain question about the keyboard, like the one asked of Windows: no
//! event tap, and the key still reaches the other window. macOS always answers
//! about the mouse, the modifiers and the keys that write nothing (F1 to F20, Tab,
//! the arrows). About letters, digits and most of the number pad it says "up"
//! until the person allows the app under Privacy & Security › Input Monitoring;
//! for those, meanwhile, the app's own window reports its keys.

use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGMouseButton, CGPreflightListenEventAccess, CGRequestListenEventAccess};
use std::sync::OnceLock;

/// Whether every key is seen. Asked once: a change only reaches the app the
/// next time it opens.
pub fn available() -> bool {
    static ALLOWED: OnceLock<bool> = OnceLock::new();
    *ALLOWED.get_or_init(|| CGPreflightListenEventAccess())
}

/// Puts the app on the Input Monitoring list and opens that list. macOS asks by
/// itself only the first time, so the list is what works every time.
pub fn ask() {
    CGRequestListenEventAccess();
    open_privacy("Privacy_ListenEvent");
}

/// Opens one of the lists of System Settings › Privacy & Security.
pub fn open_privacy(list: &str) {
    let url = format!("x-apple.systempreferences:com.apple.preference.security?{list}");
    if let Err(e) = std::process::Command::new("open").arg(url).spawn() {
        tracing::warn!("System Settings did not open: {e}");
    }
}

/// Whether the key or mouse button is down now.
pub fn down(key: &str) -> bool {
    let state = CGEventSourceStateID::HIDSystemState;
    match key {
        "Mouse3" => CGEventSource::button_state(state, CGMouseButton(2)),
        "Mouse4" => CGEventSource::button_state(state, CGMouseButton(3)),
        "Mouse5" => CGEventSource::button_state(state, CGMouseButton(4)),
        _ => modifier(key, CGEventSource::flags_state(state).0).unwrap_or_else(|| code(key).is_some_and(|c| CGEventSource::key_state(state, c))),
    }
}

/// Whether a modifier is down, going by the event flags (`None`: `key` is not one).
/// Asked by its key code, the right one is reported as the left.
fn modifier(key: &str, flags: u64) -> Option<bool> {
    // The modifier on either side, then each side (`NX_DEVICE…KEYMASK`).
    let (either, left, right) = match key {
        "LeftShift" | "RightShift" => (0x2_0000, 0x02, 0x04),
        "LeftCtrl" | "RightCtrl" => (0x4_0000, 0x01, 0x2000),
        "LeftAlt" | "RightAlt" => (0x8_0000, 0x20, 0x40),
        _ => return None,
    };
    let on = |bit: u64| flags & bit != 0;
    // Some keyboard remappers don't say which side: that is the left one.
    Some(on(either) && if key.starts_with("Left") { on(left) || !on(right) } else { on(right) })
}

/// The virtual key code of a key of `crate::keys::KEYS` (`kVK_…` in Carbon's
/// Events.h). `None`: not on a Mac's keyboard, or Caps Lock, whose state is
/// its light and not the key.
///
/// shortcut: letters and digits are by their place on a US keyboard, so on
/// AZERTY or QWERTZ some show another letter's name; ask the layout
/// (`UCKeyTranslate`) if that bothers people.
pub fn code(key: &str) -> Option<u16> {
    Some(match key {
        "A" => 0x00,
        "S" => 0x01,
        "D" => 0x02,
        "F" => 0x03,
        "H" => 0x04,
        "G" => 0x05,
        "Z" => 0x06,
        "X" => 0x07,
        "C" => 0x08,
        "V" => 0x09,
        "B" => 0x0B,
        "Q" => 0x0C,
        "W" => 0x0D,
        "E" => 0x0E,
        "R" => 0x0F,
        "Y" => 0x10,
        "T" => 0x11,
        "1" => 0x12,
        "2" => 0x13,
        "3" => 0x14,
        "4" => 0x15,
        "6" => 0x16,
        "5" => 0x17,
        "9" => 0x19,
        "7" => 0x1A,
        "8" => 0x1C,
        "0" => 0x1D,
        "O" => 0x1F,
        "U" => 0x20,
        "I" => 0x22,
        "P" => 0x23,
        "L" => 0x25,
        "J" => 0x26,
        "K" => 0x28,
        "N" => 0x2D,
        "M" => 0x2E,
        "Enter" => 0x24,
        "Tab" => 0x30,
        "Space" => 0x31,
        "Backspace" => 0x33,
        "NumpadDecimal" => 0x41,
        "NumpadMultiply" => 0x43,
        "NumpadAdd" => 0x45,
        "NumpadDivide" => 0x4B,
        "NumpadSubtract" => 0x4E,
        "Numpad0" => 0x52,
        "Numpad1" => 0x53,
        "Numpad2" => 0x54,
        "Numpad3" => 0x55,
        "Numpad4" => 0x56,
        "Numpad5" => 0x57,
        "Numpad6" => 0x58,
        "Numpad7" => 0x59,
        "Numpad8" => 0x5B,
        "Numpad9" => 0x5C,
        "F1" => 0x7A,
        "F2" => 0x78,
        "F3" => 0x63,
        "F4" => 0x76,
        "F5" => 0x60,
        "F6" => 0x61,
        "F7" => 0x62,
        "F8" => 0x64,
        "F9" => 0x65,
        "F10" => 0x6D,
        "F11" => 0x67,
        "F12" => 0x6F,
        "F13" => 0x69,
        "F14" => 0x6B,
        "F15" => 0x71,
        "F16" => 0x6A,
        "F17" => 0x40,
        "F18" => 0x4F,
        "F19" => 0x50,
        "F20" => 0x5A,
        // "Help" on Apple's older keyboards.
        "Insert" => 0x72,
        "Home" => 0x73,
        "PageUp" => 0x74,
        "Delete" => 0x75,
        "End" => 0x77,
        "PageDown" => 0x79,
        "Left" => 0x7B,
        "Right" => 0x7C,
        "Down" => 0x7D,
        "Up" => 0x7E,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::KEYS;

    #[test]
    fn keys_have_a_code_of_their_own() {
        let mut seen = std::collections::HashMap::new();
        let mut missing = Vec::new();
        for key in KEYS {
            match code(key) {
                Some(c) => assert_eq!(seen.insert(c, key), None, "{key} shares its code"),
                None => missing.push(*key),
            }
        }
        // Not on a Mac's keyboard, then the ones asked about in another way.
        let modifiers = ["LeftShift", "RightShift", "LeftCtrl", "RightCtrl", "LeftAlt", "RightAlt"];
        missing.retain(|k| !modifiers.contains(k) && !k.starts_with("Mouse"));
        assert_eq!(missing, ["F21", "F22", "F23", "F24", "CapsLock", "ScrollLock", "Pause"]);
    }

    #[test]
    fn modifiers_are_told_apart_by_side() {
        let held = |flags| ["LeftShift", "RightShift", "LeftCtrl", "RightCtrl", "LeftAlt", "RightAlt"].into_iter().filter(|k| modifier(k, flags) == Some(true)).collect::<Vec<_>>();
        assert_eq!(held(0x2000_0000), [""; 0]);
        assert_eq!(held(0x2002_0004), ["RightShift"]);
        assert_eq!(held(0x2004_2000), ["RightCtrl"]);
        assert_eq!(held(0x2008_0040), ["RightAlt"]);
        assert_eq!(held(0x2006_0003), ["LeftShift", "LeftCtrl"]);
        assert_eq!(held(0x2002_0006), ["LeftShift", "RightShift"]);
        assert_eq!(held(0x2002_0000), ["LeftShift"], "side not said");
        assert_eq!(modifier("F5", 0), None);
    }
}
