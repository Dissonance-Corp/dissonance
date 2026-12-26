//! Takes the core's events before the window does: fires the OS
//! notifications and keeps the taskbar badge current — both must work
//! while the window is hidden in the tray or minimized, when egui never
//! paints — then hands each event to the UI and asks for a frame.

use crate::hub::Hub;
use dissonance_core::store::Store;
use dissonance_core::CoreEvent;
use std::collections::HashSet;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

pub fn spawn(rx: Receiver<CoreEvent>, store: Arc<Store>, hub: Arc<Hub>, overlay: Arc<crate::game_overlay::Host>) -> Receiver<CoreEvent> {
    let (tx, ui_rx) = channel();
    let spawned = std::thread::Builder::new().name("events".into()).spawn(move || {
        let mut reminders_seen: HashSet<String> = HashSet::new();
        // A notification goes to the system and, over a game, to the overlay's notices.
        // `open`: the conversation a click on it shows.
        let announce = |title: &str, body: &str, open: Option<&str>| {
            crate::notify::notify(title, body, open);
            overlay.notify(title, body);
        };
        // Ends when the core drops its sender.
        for ev in rx {
            let notify = store.notifications_enabled();
            // Asks the system where it can (`Store::set_focus_probe`).
            let focused = store.focused();
            match &ev {
                CoreEvent::ShowWindow => hub.show_window(),
                // Only while the window isn't in front (web `document.hidden`).
                CoreEvent::NotifyRequest { title, body, channel_key } if notify && !focused => announce(title, body, Some(channel_key)),
                CoreEvent::FriendRequestReceived { from } if notify && !focused => {
                    let body = if from.is_empty() {
                        crate::i18n::t("notif.friendRequestAnon").to_string()
                    } else {
                        crate::i18n::tf("notif.friendRequestFrom", &[("name", from)])
                    };
                    announce(crate::i18n::t("notif.friendRequest"), &body, None);
                }
                CoreEvent::WowServersBack if notify && !focused => {
                    announce(crate::i18n::t("wowStatus.back.title"), crate::i18n::t("wowStatus.back.body"), None);
                }
                CoreEvent::NudgeReceived { from_name } if notify && !focused => {
                    announce("Dissonance", &crate::i18n::tf("notify.nudged", &[("name", &from_name)]), None);
                }
                CoreEvent::CalendarNotice { kind, event, by } if notify && !focused => {
                    let (title, body) = crate::views::calendar::notice_text(*kind, event, by.as_deref());
                    announce(&title, &body, None);
                }
                // The card is over the screen; in the window, its own (`views::alarms`).
                CoreEvent::Alarm(dissonance_core::alarms::Event::Rang(alarm)) => {
                    let card = crate::views::alarms::card(alarm);
                    if !focused {
                        crate::notify::notify(&card.title, &card.text, None);
                    }
                    overlay.set_card(Some(card));
                }
                CoreEvent::Alarm(dissonance_core::alarms::Event::Ended { alarm, missed }) => {
                    if crate::views::alarms::clock().is_none_or(|c| c.ringing().is_none()) {
                        overlay.set_card(None);
                    }
                    if *missed {
                        crate::notify::notify(crate::i18n::t("alarm.title"), &crate::views::alarms::missed_text(alarm, false), None);
                    }
                }
                CoreEvent::Alarm(dissonance_core::alarms::Event::Late(alarm)) => {
                    crate::notify::notify(crate::i18n::t("alarm.title"), &crate::views::alarms::missed_text(alarm, true), None);
                }
                CoreEvent::ReminderDue { reminder } => {
                    // Due reminders are re-announced until acknowledged.
                    if reminders_seen.insert(reminder.id.clone()) && notify && !focused {
                        announce(crate::i18n::t("notify.reminder"), &format!("{}: {}", reminder.author_name, reminder.preview), None);
                    }
                }
                _ => {}
            }
            if let Some(hwnd) = hub.hwnd() {
                crate::badge::sync(hwnd, crate::badge::state(&store));
            }
            crate::perf::event(&ev);
            if tx.send(ev).is_err() {
                break;
            }
            hub.repaint();
        }
    });
    if let Err(e) = spawned {
        tracing::error!("event thread failed to start: {e}");
    }
    ui_rx
}
