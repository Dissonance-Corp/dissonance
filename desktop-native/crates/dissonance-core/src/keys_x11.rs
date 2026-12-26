//! Asking an X server which keys are down (push-to-talk and the call's
//! shortcuts on Linux under X11; see `crate::keys`).
//!
//! The X server answers for the whole keyboard whatever window has the
//! focus, so this is a plain question (`QueryKeymap`), like the one asked of
//! Windows: no grab, and the key still reaches the other window. It doesn't
//! work on Wayland, where the X server only knows about its own windows;
//! `crate::keys` doesn't connect there.
//!
//! Of the mouse, only the middle button is seen: the side buttons are not
//! part of the answer X gives about the pointer.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::ConnectionExt;
use x11rb::rust_connection::RustConnection;

/// One answer is reused for this long: a look at several keys costs one question.
const FRESH: Duration = Duration::from_millis(4);
/// The middle button in the pointer's button mask.
const BUTTON2_MASK: u16 = 1 << 9;

/// A connection to the X server and where each key is on its keyboard.
pub struct Keyboard {
    conn: RustConnection,
    root: u32,
    /// The keycodes that produce each named key (a key can be on more than one).
    codes: HashMap<&'static str, Vec<u8>>,
    /// The last answer: when, the keys' bitmap, the pointer's buttons.
    seen: Option<(Instant, [u8; 32], u16)>,
}

impl Keyboard {
    /// Connects to the display of the session (`DISPLAY`) and finds `names`
    /// on its keyboard. `None` when there is no X server to ask.
    pub fn connect(names: &[&'static str]) -> Option<Self> {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let setup = conn.setup();
        let root = setup.roots.get(screen)?.root;
        let (min, max) = (setup.min_keycode, setup.max_keycode);
        let mapping = conn.get_keyboard_mapping(min, max - min + 1).ok()?.reply().ok()?;
        let per = mapping.keysyms_per_keycode as usize;
        if per == 0 {
            return None;
        }
        let mut codes: HashMap<&'static str, Vec<u8>> = HashMap::new();
        for name in names {
            let Some(sym) = keysym(name) else { continue };
            for (i, syms) in mapping.keysyms.chunks(per).enumerate() {
                if syms.contains(&sym) {
                    codes.entry(name).or_default().push(min + i as u8);
                }
            }
        }
        Some(Self { conn, root, codes, seen: None })
    }

    /// Whether the named key (or the middle mouse button) is down now.
    pub fn down(&mut self, key: &str) -> bool {
        let Some((keys, buttons)) = self.look() else { return false };
        if key == "Mouse3" {
            return buttons & BUTTON2_MASK != 0;
        }
        self.codes.get(key).is_some_and(|codes| codes.iter().any(|c| keys[(*c / 8) as usize] & (1 << (*c % 8)) != 0))
    }

    /// The state of every key and of the pointer's buttons, asked at most every [`FRESH`].
    fn look(&mut self) -> Option<([u8; 32], u16)> {
        if let Some((at, keys, buttons)) = self.seen {
            if at.elapsed() < FRESH {
                return Some((keys, buttons));
            }
        }
        let keys = self.conn.query_keymap().ok()?.reply().ok()?.keys;
        let buttons = u16::from(self.conn.query_pointer(self.root).ok()?.reply().ok()?.mask);
        self.seen = Some((Instant::now(), keys, buttons));
        Some((keys, buttons))
    }
}

/// The X keysym of a key of `crate::keys::KEYS` (`None`: not on a keyboard, or not seen here).
fn keysym(name: &str) -> Option<u32> {
    let b = name.as_bytes();
    Some(match name {
        // Letters by their lower-case symbol, digits as they are.
        _ if b.len() == 1 && b[0].is_ascii_uppercase() => b[0].to_ascii_lowercase() as u32,
        _ if b.len() == 1 && b[0].is_ascii_digit() => b[0] as u32,
        "Space" => 0x20,
        "Tab" => 0xff09,
        "Enter" => 0xff0d,
        "Backspace" => 0xff08,
        "CapsLock" => 0xffe5,
        "ScrollLock" => 0xff14,
        "Pause" => 0xff13,
        "Insert" => 0xff63,
        "Delete" => 0xffff,
        "Home" => 0xff50,
        "End" => 0xff57,
        "PageUp" => 0xff55,
        "PageDown" => 0xff56,
        "Left" => 0xff51,
        "Up" => 0xff52,
        "Right" => 0xff53,
        "Down" => 0xff54,
        "NumpadMultiply" => 0xffaa,
        "NumpadAdd" => 0xffab,
        "NumpadSubtract" => 0xffad,
        "NumpadDecimal" => 0xffae,
        "NumpadDivide" => 0xffaf,
        "LeftShift" => 0xffe1,
        "RightShift" => 0xffe2,
        "LeftCtrl" => 0xffe3,
        "RightCtrl" => 0xffe4,
        "LeftAlt" => 0xffe9,
        "RightAlt" => 0xffea,
        _ => {
            if let Some(n) = name.strip_prefix("Numpad").and_then(|n| n.parse::<u32>().ok()).filter(|n| *n <= 9) {
                0xffb0 + n
            } else if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=24).contains(n)) {
                0xffbe + n - 1
            } else {
                return None;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_their_x_symbols() {
        assert_eq!(keysym("A"), Some(0x61));
        assert_eq!(keysym("7"), Some(0x37));
        assert_eq!(keysym("F1"), Some(0xffbe));
        assert_eq!(keysym("F24"), Some(0xffd5));
        assert_eq!(keysym("Numpad0"), Some(0xffb0));
        assert_eq!(keysym("Numpad9"), Some(0xffb9));
        assert_eq!(keysym("RightCtrl"), Some(0xffe4));
        // The mouse isn't a key, and unknown names have no symbol.
        assert_eq!(keysym("Mouse4"), None);
        assert_eq!(keysym("Semicolon"), None);
    }

    /// With an X server and a key held on it (run by hand, e.g. under Xvfb:
    /// `xdotool keydown F9 sleep 5 keyup F9 &`, then
    /// `DISSONANCE_TEST_KEY_HELD=F9 cargo test … -- --ignored`; the key is
    /// let go when xdotool leaves, so it has to stay meanwhile).
    #[test]
    #[ignore]
    fn sees_the_key_held_on_the_x_server() {
        let held = std::env::var("DISSONANCE_TEST_KEY_HELD").expect("DISSONANCE_TEST_KEY_HELD");
        let names: &[&'static str] = &["A", "F8", "F9", "LeftCtrl", "Space", "Mouse3"];
        let mut kb = Keyboard::connect(names).expect("an X server (DISPLAY)");
        for name in names {
            assert_eq!(kb.down(name), *name == held, "{name}");
        }
    }
}
