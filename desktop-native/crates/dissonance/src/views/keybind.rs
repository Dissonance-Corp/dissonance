//! Choosing and showing the keys of push-to-talk and the call's shortcuts
//! (the keys themselves are followed by `dissonance_core::keys`).
//!
//! A key field shows the bound key and, after a click, takes the next key
//! pressed ("Press a key…", Escape cancels). Where the system tells which
//! keys are down (Windows) that is what it reads, so mouse side buttons and
//! a modifier alone can be chosen; elsewhere it reads the window's own key
//! events, and the window also reports the bound keys it sees held, so they
//! work while it has the focus.

use crate::app::DissonanceApp;
use crate::i18n::{t, tf};
use crate::icons;
use crate::widgets::{Btn, IconButton};
use dissonance_core::keys::{self, Action, Binding};
use egui::Ui;

/// The key field waiting for a key.
#[derive(Debug, Clone, PartialEq)]
pub struct Capture {
    /// Which field (its id).
    pub field: &'static str,
    /// False until no key is down: what was held at the click doesn't count.
    armed: bool,
    /// A modifier pressed alone so far (it becomes the key if released alone).
    modifier: Option<&'static str>,
}

const MODIFIERS: [&str; 6] = ["LeftCtrl", "RightCtrl", "LeftShift", "RightShift", "LeftAlt", "RightAlt"];

/// A key's name as shown: the legend on the key, with the few plain words translated.
fn key_label(name: &str) -> String {
    let side = |key: &'static str, word: &str| tf(key, &[("key", word)]);
    match name {
        "Space" => t("keys.space").into(),
        "Left" => t("keys.arrowLeft").into(),
        "Up" => t("keys.arrowUp").into(),
        "Right" => t("keys.arrowRight").into(),
        "Down" => t("keys.arrowDown").into(),
        "LeftCtrl" => side("keys.left", "Ctrl"),
        "RightCtrl" => side("keys.right", "Ctrl"),
        "LeftShift" => side("keys.left", "Shift"),
        "RightShift" => side("keys.right", "Shift"),
        "LeftAlt" => side("keys.left", "Alt"),
        "RightAlt" => side("keys.right", "Alt"),
        "Mouse3" | "Mouse4" | "Mouse5" => tf("keys.mouse", &[("n", &name[5..])]),
        "NumpadMultiply" => side("keys.numpad", "*"),
        "NumpadAdd" => side("keys.numpad", "+"),
        "NumpadSubtract" => side("keys.numpad", "-"),
        "NumpadDecimal" => side("keys.numpad", "."),
        "NumpadDivide" => side("keys.numpad", "/"),
        "CapsLock" => "Caps Lock".into(),
        "ScrollLock" => "Scroll Lock".into(),
        "PageUp" => "Page Up".into(),
        "PageDown" => "Page Down".into(),
        _ => match name.strip_prefix("Numpad") {
            Some(digit) => side("keys.numpad", digit),
            None => name.into(),
        },
    }
}

/// A binding as shown: `Ctrl + Shift + M`.
pub fn label(b: &Binding) -> String {
    let mut parts: Vec<String> = Vec::new();
    for (on, name) in [(b.ctrl, "Ctrl"), (b.shift, "Shift"), (b.alt, "Alt")] {
        if on {
            parts.push(name.into());
        }
    }
    parts.push(key_label(&b.key));
    parts.join(" + ")
}

/// What the keys held now mean for a field being captured: the binding to
/// take, if it is decided. `with_modifiers`: a shortcut (Ctrl/Shift/Alt go
/// with the key); else one key alone, and a modifier counts as a key at once.
fn decide(capture: &mut Capture, held: &[&'static str], with_modifiers: bool) -> Option<Binding> {
    if !capture.armed {
        capture.armed = held.is_empty();
        return None;
    }
    let is_mod = |k: &&'static str| MODIFIERS.contains(k);
    let has = |a: &str, b: &str| held.contains(&a) || held.contains(&b);
    if let Some(key) = held.iter().find(|k| !is_mod(k)) {
        let mut b = Binding::key(key);
        if with_modifiers {
            b.ctrl = has("LeftCtrl", "RightCtrl");
            b.shift = has("LeftShift", "RightShift");
            b.alt = has("LeftAlt", "RightAlt");
        }
        return Some(b);
    }
    match held.iter().find(|k| is_mod(k)) {
        Some(m) if !with_modifiers => Some(Binding::key(m)),
        Some(m) => {
            capture.modifier.get_or_insert(m);
            None
        }
        // A modifier pressed and released with nothing else: that is the key.
        None => capture.modifier.take().map(Binding::key),
    }
}

/// The keys the window sees held, by the names of `keys::KEYS` (where the
/// system doesn't tell).
fn window_held(ctx: &egui::Context) -> Vec<&'static str> {
    ctx.input(|i| {
        let mut held: Vec<&'static str> = keys::KEYS.iter().copied().filter(|name| egui::Key::from_name(name).is_some_and(|k| i.key_down(k))).collect();
        for (button, name) in [(egui::PointerButton::Middle, "Mouse3"), (egui::PointerButton::Extra1, "Mouse4"), (egui::PointerButton::Extra2, "Mouse5")] {
            if i.pointer.button_down(button) {
                held.push(name);
            }
        }
        // The window knows a modifier is down, not which side: the left one stands for both.
        for (on, name) in [(i.modifiers.ctrl, "LeftCtrl"), (i.modifiers.shift, "LeftShift"), (i.modifiers.alt, "LeftAlt")] {
            if on {
                held.push(name);
            }
        }
        held
    })
}

/// Every key held now, from the system where it tells, else from the window.
fn held_now(ctx: &egui::Context) -> Vec<&'static str> {
    if keys::global() {
        return keys::held_keys();
    }
    let mut held = window_held(ctx);
    if keys::needs_permission() {
        // macOS tells which side a modifier is on, the window doesn't.
        held.retain(|k| !["LeftCtrl", "LeftShift", "LeftAlt"].contains(k));
        held.extend(keys::held_keys());
    }
    held
}

/// A key field: the bound key (or "Not set") on a button that starts the
/// capture, and a key to clear it. True when the binding changed.
pub fn field(app: &mut DissonanceApp, ui: &mut Ui, id: &'static str, binding: &mut Option<Binding>, with_modifiers: bool) -> bool {
    let mut changed = false;
    let capturing = app.key_capture.as_ref().is_some_and(|c| c.field == id);
    if capturing {
        let ctx = ui.ctx().clone();
        // Keys pressed now are for the field, not for a button that has the keyboard.
        ctx.memory_mut(|m| {
            if let Some(focused) = m.focused() {
                m.surrender_focus(focused);
            }
        });
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            app.key_capture = None;
        } else if let Some(capture) = app.key_capture.as_mut() {
            if let Some(b) = decide(capture, &held_now(&ctx), with_modifiers) {
                *binding = Some(b);
                app.key_capture = None;
                changed = true;
            }
        }
        // The system's keys make no window event: keep looking.
        crate::widgets::repaint_in(&ctx, std::time::Duration::from_millis(30));
    }
    let capturing = app.key_capture.as_ref().is_some_and(|c| c.field == id);
    let text = match binding {
        _ if capturing => t("settings.voice.keyPress").to_string(),
        Some(b) => label(b),
        None => t("settings.voice.keyNotSet").to_string(),
    };
    let button = if capturing { Btn::primary(&text) } else { Btn::secondary(&text) };
    if ui.add(button.small()).clicked() {
        app.key_capture = if capturing { None } else { Some(Capture { field: id, armed: false, modifier: None }) };
    }
    if binding.is_some() && !capturing && ui.add(IconButton::new(icons::X, t("settings.voice.keyClear")).size(26.0, 14.0)).clicked() {
        *binding = None;
        changed = true;
    }
    changed
}

/// Tells the core which bound keys the window sees held, where the system
/// doesn't (every frame; a key event repaints the window).
pub fn report_window_keys(app: &DissonanceApp, ctx: &egui::Context) {
    if keys::global() {
        return;
    }
    let settings = app.store.key_settings();
    // While a field waits for a key, a press is for the field.
    let held = if app.key_capture.is_some() { Vec::new() } else { window_held(ctx) };
    let down = |name: &str| held.iter().any(|k| *k == name);
    for (action, binding, exact) in [(Action::Talk, &settings.talk, false), (Action::Mute, &settings.mute, true), (Action::Deafen, &settings.deafen, true)] {
        keys::set_window_held(action, binding.as_ref().is_some_and(|b| b.held(exact, &down)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capture() -> Capture {
        Capture { field: "f", armed: false, modifier: None }
    }

    #[test]
    fn what_was_held_at_the_click_does_not_count() {
        let mut c = capture();
        assert_eq!(decide(&mut c, &["V"], false), None, "still held from before");
        assert_eq!(decide(&mut c, &[], false), None);
        assert_eq!(decide(&mut c, &["V"], false), Some(Binding::key("V")));
    }

    #[test]
    fn push_to_talk_takes_one_key_and_a_modifier_counts_at_once() {
        let mut c = capture();
        decide(&mut c, &[], false);
        assert_eq!(decide(&mut c, &["LeftCtrl"], false), Some(Binding::key("LeftCtrl")));
        let mut c = capture();
        decide(&mut c, &[], false);
        // No modifiers are saved with it.
        assert_eq!(decide(&mut c, &["LeftShift", "Mouse4"], false), Some(Binding::key("Mouse4")));
    }

    #[test]
    fn a_shortcut_takes_the_key_with_its_modifiers() {
        let mut c = capture();
        decide(&mut c, &[], true);
        assert_eq!(decide(&mut c, &["LeftCtrl"], true), None, "waiting for the key");
        assert_eq!(decide(&mut c, &["LeftCtrl", "RightShift"], true), None);
        let got = decide(&mut c, &["LeftCtrl", "RightShift", "M"], true);
        assert_eq!(got, Some(Binding { key: "M".into(), ctrl: true, shift: true, alt: false }));
    }

    #[test]
    fn a_modifier_released_alone_becomes_the_shortcut() {
        let mut c = capture();
        decide(&mut c, &[], true);
        assert_eq!(decide(&mut c, &["RightCtrl"], true), None);
        assert_eq!(decide(&mut c, &[], true), Some(Binding::key("RightCtrl")));
    }

    #[test]
    fn every_key_the_window_can_see_is_one_the_core_knows() {
        // The window's key names are egui's: the ones it shares with the core must match.
        for name in ["A", "Z", "0", "9", "F1", "F12", "Space", "Tab", "Enter", "Backspace", "Insert", "Delete", "Home", "End", "PageUp", "PageDown", "Left", "Up", "Right", "Down"] {
            assert!(keys::KEYS.contains(&name), "{name}");
            assert!(egui::Key::from_name(name).is_some(), "egui doesn't know {name}");
        }
    }
}
