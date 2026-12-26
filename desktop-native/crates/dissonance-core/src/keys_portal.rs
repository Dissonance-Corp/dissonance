//! Push-to-talk and the call's shortcuts on Wayland, through the desktop's
//! Global Shortcuts portal (GNOME, KDE, Hyprland; see `crate::keys`).
//!
//! On Wayland an app can't ask which keys are down. It tells the desktop
//! which shortcuts it has, the desktop asks the person to confirm them (in
//! its own dialog, where the keys can also be changed), and from then on it
//! reports each one being pressed and released, whatever window has the
//! focus. So here the desktop has the last word on the key: the one chosen
//! in our settings is sent as the preferred one.
//!
//! Where the desktop has no such portal this ends quietly, and the keys work
//! only while the app's window has the focus.

use std::sync::Arc;
use std::time::Duration;

use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
use futures_util::StreamExt;

use crate::keys::{Action, Binding, KeySettings};
use crate::store::Store;

/// The shortcuts to register: the id the desktop reports back, the action,
/// what it is called in the desktop's dialog, and the key to prefer.
type Wanted = Vec<(&'static str, Action, String, Option<String>)>;

fn wanted(settings: &KeySettings) -> Wanted {
    let name = |key: &str, english: &str| crate::text::tr(key, english, &[]);
    [
        ("talk", Action::Talk, &settings.talk, name("settings.voice.pttKey", "Push-to-talk key")),
        ("mute", Action::Mute, &settings.mute, name("settings.voice.muteKey", "Mute / unmute")),
        ("deafen", Action::Deafen, &settings.deafen, name("settings.voice.deafenKey", "Deafen / undeafen")),
    ]
    .into_iter()
    .filter_map(|(id, action, binding, text)| binding.as_ref().map(|b| (id, action, text, trigger(b))))
    .collect()
}

/// A binding in the form the portal takes as the preferred key (the XDG
/// "shortcuts" notation: `CTRL+SHIFT+m`). `None` for what it can't name
/// (mouse buttons): the desktop then asks for a key.
fn trigger(b: &Binding) -> Option<String> {
    let k = b.key.as_str();
    let bytes = k.as_bytes();
    let key = match k {
        _ if bytes.len() == 1 && bytes[0].is_ascii_uppercase() => k.to_ascii_lowercase(),
        _ if bytes.len() == 1 && bytes[0].is_ascii_digit() => k.to_string(),
        "Space" => "space".into(),
        "Enter" => "Return".into(),
        "Backspace" => "BackSpace".into(),
        "CapsLock" => "Caps_Lock".into(),
        "ScrollLock" => "Scroll_Lock".into(),
        "PageUp" => "Page_Up".into(),
        "PageDown" => "Page_Down".into(),
        "Tab" | "Pause" | "Insert" | "Delete" | "Home" | "End" | "Left" | "Up" | "Right" | "Down" => k.to_string(),
        "NumpadMultiply" => "KP_Multiply".into(),
        "NumpadAdd" => "KP_Add".into(),
        "NumpadSubtract" => "KP_Subtract".into(),
        "NumpadDecimal" => "KP_Decimal".into(),
        "NumpadDivide" => "KP_Divide".into(),
        "LeftShift" => "Shift_L".into(),
        "RightShift" => "Shift_R".into(),
        "LeftCtrl" => "Control_L".into(),
        "RightCtrl" => "Control_R".into(),
        "LeftAlt" => "Alt_L".into(),
        "RightAlt" => "Alt_R".into(),
        _ => {
            if let Some(n) = k.strip_prefix("Numpad").filter(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit()) {
                format!("KP_{n}")
            } else if k.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| (1..=24).contains(&n)) {
                k.to_string()
            } else {
                return None;
            }
        }
    };
    let mut parts = Vec::new();
    for (on, name) in [(b.ctrl, "CTRL"), (b.shift, "SHIFT"), (b.alt, "ALT")] {
        if on {
            parts.push(name.to_string());
        }
    }
    parts.push(key);
    Some(parts.join("+"))
}

/// Follows the bound keys through the portal for the app's lifetime. Ends
/// when the desktop has no Global Shortcuts portal.
pub async fn run(store: Arc<Store>) {
    // What the desktop refused (the dialog was dismissed): not asked again until it changes.
    let mut refused: Option<Wanted> = None;
    loop {
        let want = wanted(&store.key_settings());
        if want.is_empty() || refused.as_ref() == Some(&want) {
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        }
        match serve(&store, &want).await {
            Ok(()) => refused = None,
            Err(Stop::NoPortal(e)) => {
                tracing::info!("call keys: no global shortcuts on this desktop ({e}); they work with the window in focus");
                return;
            }
            Err(Stop::Refused(e)) => {
                tracing::info!("call keys: the desktop didn't take the shortcuts ({e})");
                refused = Some(want);
            }
        }
        crate::keys::portal_cleared();
    }
}

enum Stop {
    /// The portal isn't there (or can't make a session).
    NoPortal(ashpd::Error),
    /// The shortcuts weren't accepted (the person closed the desktop's dialog).
    Refused(ashpd::Error),
}

/// Registers `want` and reports presses and releases until the settings change.
async fn serve(store: &Store, want: &Wanted) -> Result<(), Stop> {
    let portal = GlobalShortcuts::new().await.map_err(Stop::NoPortal)?;
    let session = portal.create_session().await.map_err(Stop::NoPortal)?;
    let shortcuts: Vec<NewShortcut> = want.iter().map(|(id, _, text, trigger)| NewShortcut::new(*id, text.as_str()).preferred_trigger(trigger.as_deref())).collect();
    let bound = async { portal.bind_shortcuts(&session, &shortcuts, None).await?.response() }.await;
    let bound = match bound {
        Ok(b) => b,
        Err(e) => {
            let _ = session.close().await;
            return Err(Stop::Refused(e));
        }
    };
    let action = |id: &str| want.iter().find(|(known, ..)| *known == id).map(|(_, action, ..)| *action);
    // What the desktop bound each one to, for the settings to show.
    crate::keys::portal_bound(bound.shortcuts().iter().filter_map(|s| Some((action(s.id())?, s.trigger_description().to_string()))).collect());

    let on = portal.receive_activated().await.map_err(Stop::NoPortal)?;
    let off = portal.receive_deactivated().await.map_err(Stop::NoPortal)?;
    let mut on = std::pin::pin!(on);
    let mut off = std::pin::pin!(off);
    let mut look = tokio::time::interval(Duration::from_secs(1));
    loop {
        tokio::select! {
            pressed = on.next() => match pressed {
                Some(p) => {
                    if let Some(a) = action(p.shortcut_id()) {
                        crate::keys::set_portal_held(a, true);
                    }
                }
                None => break,
            },
            released = off.next() => match released {
                Some(r) => {
                    if let Some(a) = action(r.shortcut_id()) {
                        crate::keys::set_portal_held(a, false);
                    }
                }
                None => break,
            },
            _ = look.tick() => {
                if wanted(&store.key_settings()) != *want {
                    break;
                }
            }
        }
    }
    let _ = session.close().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings_become_the_portals_preferred_keys() {
        let b = |key: &str, ctrl, shift, alt| Binding { key: key.into(), ctrl, shift, alt };
        assert_eq!(trigger(&b("V", false, false, false)).as_deref(), Some("v"));
        assert_eq!(trigger(&b("M", true, true, false)).as_deref(), Some("CTRL+SHIFT+m"));
        assert_eq!(trigger(&b("F9", false, false, true)).as_deref(), Some("ALT+F9"));
        assert_eq!(trigger(&b("Space", false, false, false)).as_deref(), Some("space"));
        assert_eq!(trigger(&b("Numpad5", false, false, false)).as_deref(), Some("KP_5"));
        assert_eq!(trigger(&b("RightCtrl", false, false, false)).as_deref(), Some("Control_R"));
        // The portal has no name for a mouse button: the desktop asks for a key.
        assert_eq!(trigger(&b("Mouse4", false, false, false)), None);
        assert_eq!(trigger(&b("Nope", false, false, false)), None);
    }

    #[test]
    fn only_bound_actions_are_registered() {
        let settings = KeySettings { talk: Some(Binding::key("V")), mute: None, deafen: Some(Binding::key("Mouse5")), wheel: None, overlay: None, sound_keys: false, release: Duration::ZERO };
        let want = wanted(&settings);
        assert_eq!(want.len(), 2);
        assert_eq!((want[0].0, want[0].1, want[0].3.as_deref()), ("talk", Action::Talk, Some("v")));
        assert_eq!((want[1].0, want[1].1, want[1].3.as_deref()), ("deafen", Action::Deafen, None));
        assert!(wanted(&KeySettings::default()).is_empty());
    }

    /// Where there is no portal (no session bus, or a desktop without global
    /// shortcuts) following the keys ends by itself instead of hanging or
    /// failing loudly. Run by hand in such a place (`--ignored`): on a
    /// desktop that has the portal it would open the desktop's dialog.
    #[tokio::test]
    #[ignore]
    async fn ends_quietly_without_a_portal() {
        let (events, _keep) = std::sync::mpsc::channel();
        let store = Arc::new(Store::new(events, false, false));
        store.set_audio_config(crate::config::AudioConfig { mute_key: Some(Binding::key("F9")), ..Default::default() });
        tokio::time::timeout(Duration::from_secs(10), run(store)).await.expect("it ended");
    }
}
