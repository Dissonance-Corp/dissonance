//! The overlay's small text chat, a card of the interactive mode (`overlay_panel.rs`): read
//! and write in a channel of the call's server without going back to the app.
//!
//! In a server's call it is one of that server's text channels, chosen on the card and
//! remembered per server on this machine; in a call with a friend, their conversation. The
//! core keeps it live next to the chat open in the app (`Cmd::OverlayChat`), so neither
//! disturbs the other.

use std::sync::Arc;
use std::time::{Duration, Instant};

use dissonance_core::models::{permissions as perm, Message};
use dissonance_core::store::Store;
use dissonance_core::Cmd;
use egui::{Align, FontId, Key, Layout, Margin, Rect, RichText, ScrollArea, Sense, Ui, Vec2};

use crate::game_overlay::{Core, Host};
use crate::i18n::{t, tf};
use crate::views::{markdown, stickers};
use crate::widgets::{self, Avatar};
use crate::{icons, theme};

/// Messages drawn at most: a glance at the conversation, the rest is in the app.
const SHOWN: usize = 60;
const PHOTO: f32 = 28.0;
const COMPOSER: f32 = 40.0;
/// One author's lines in a row share a photo when they are this close (web `messageGroups`).
const GROUP: chrono::Duration = chrono::Duration::minutes(7);

/// A chat the card can show.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// "channel:<id>" or "dm:<id>".
    pub key: String,
    pub name: String,
}

/// What the card can show now, and whose it is: the text channels of the call's server, or
/// the conversation of a call with a friend. Outside a call (the settings' "arrange"), the
/// chat open in the app stands for them.
pub fn choices(store: &Store) -> (Option<String>, Vec<Choice>) {
    let call = store.voice_session().map(|s| s.channel_id);
    if let Some(conversation) = call.as_deref().and_then(dissonance_core::dm_call::conversation_of) {
        return (None, conversation_choice(store, conversation).into_iter().collect());
    }
    let open = store.active_topic_key();
    let server = match &call {
        Some(channel) => store.server_of_channel(channel),
        None => open.as_deref().and_then(|k| k.strip_prefix("channel:")).and_then(|id| store.server_of_channel(id)),
    };
    if let Some(server) = server {
        let mut channels: Vec<_> = store
            .server_detail(&server)
            .map(|d| d.channels.iter().filter(|c| c.channel_type == "text").cloned().collect())
            .unwrap_or_default();
        channels.sort_by_key(|c: &dissonance_core::models::Channel| (c.position, c.name.to_lowercase()));
        let list = channels.into_iter().map(|c| Choice { key: format!("channel:{}", c.id), name: c.name }).collect();
        return (Some(server), list);
    }
    match open.as_deref().and_then(|k| k.strip_prefix("dm:")) {
        Some(id) if call.is_none() => (None, conversation_choice(store, id).into_iter().collect()),
        _ => (None, Vec::new()),
    }
}

fn conversation_choice(store: &Store, id: &str) -> Option<Choice> {
    let c = store.dms().into_iter().find(|c| c.id == id)?;
    Some(Choice { key: format!("dm:{id}"), name: c.recipient.display_name.clone() })
}

/// Which of `list` to show: the one chosen here before, the chat open in the app when it is
/// one of them, or the first.
pub fn pick<'a>(list: &'a [Choice], chosen: Option<&str>, open: Option<&str>) -> Option<&'a Choice> {
    let find = |key: Option<&str>| key.and_then(|k| list.iter().find(|c| c.key == k));
    find(chosen).or_else(|| find(open)).or_else(|| list.first())
}

/// A message's own place in the list.
#[derive(Debug, Clone, PartialEq)]
enum Line {
    /// Under the one before: same author, moments apart.
    Grouped,
    Head,
}

fn line_of(msg: &Message, before: Option<&Message>) -> Line {
    let close = |a: &Message| match (crate::views::parse_time(&a.inserted_at), crate::views::parse_time(&msg.inserted_at)) {
        (Some(x), Some(y)) => y.signed_duration_since(x) < GROUP,
        _ => false,
    };
    match before {
        Some(b) if b.author_id == msg.author_id && b.kind == msg.kind && msg.reply_to_id.is_none() && close(b) => Line::Grouped,
        _ => Line::Head,
    }
}

/// The card's inside. `core` is None before the app has an account.
pub fn show(ui: &mut Ui, host: &Arc<Host>, core: Option<&Core>) {
    let p = theme::pal();
    let Some(core) = core else { return };
    let (server, list) = choices(&core.store);
    let open = core.store.active_topic_key();
    let chosen = server.as_deref().and_then(|s| host.overlay_chat(s));
    let Some(now) = pick(&list, chosen.as_deref(), open.as_deref()).cloned() else {
        ui.add_space(40.0);
        ui.label(RichText::new(t("overlay.chat.none")).size(13.0).color(p.text_muted));
        return;
    };
    // The core keeps it live while the layer is open; asked again if that didn't take.
    if core.store.overlay_chat().as_deref() != Some(now.key.as_str()) {
        let asked = egui::Id::new("overlay_chat_asked");
        let recent = ui.data(|d| d.get_temp::<(String, Instant)>(asked)).is_some_and(|(k, at)| k == now.key && at.elapsed() < Duration::from_secs(5));
        if !recent {
            ui.data_mut(|d| d.insert_temp(asked, (now.key.clone(), Instant::now())));
            let _ = core.cmd_tx.send(Cmd::OverlayChat { key: Some(now.key.clone()) });
        }
    }
    header(ui, host, server.as_deref(), &list, &now);
    ui.add_space(8.0);
    let room = (ui.available_height() - COMPOSER - 8.0).max(40.0);
    let width = ui.available_width();
    ui.allocate_ui_with_layout(Vec2::new(width, room), Layout::top_down(Align::Min), |ui| {
        ui.set_min_size(Vec2::new(width, room));
        messages(ui, core, &now.key);
    });
    ui.add_space(8.0);
    composer(ui, core, server.as_deref(), &now);
}

/// The channel's name; with more than one to choose from, a key that lists them.
fn header(ui: &mut Ui, host: &Arc<Host>, server: Option<&str>, list: &[Choice], now: &Choice) {
    let p = theme::pal();
    let channel = now.key.starts_with("channel:");
    let many = list.len() > 1;
    let room = ui.available_width() - 40.0;
    let name = widgets::elided(ui, &now.name, theme::strong_font(14.0), p.text, room - 44.0);
    let w = name.size().x + 24.0 + if many { 20.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), if many { Sense::click() } else { Sense::hover() });
    if many && resp.hovered() {
        ui.painter().rect_filled(rect.expand2(Vec2::new(5.0, 1.0)), theme::cr(6), p.input_bg);
    }
    let icon = if channel { icons::HASH } else { icons::MESSAGE_SQUARE };
    ui.painter().text(egui::pos2(rect.left(), rect.center().y), egui::Align2::LEFT_CENTER, icon, FontId::proportional(14.0), p.text_faint);
    ui.painter().galley(egui::pos2(rect.left() + 20.0, rect.center().y - name.size().y / 2.0), name, p.text);
    if !many {
        return;
    }
    ui.painter().text(egui::pos2(rect.right(), rect.center().y), egui::Align2::RIGHT_CENTER, icons::CHEVRON_DOWN, FontId::proportional(14.0), p.text_faint);
    let popup = ui.id().with("overlay_chat_list");
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    egui::popup::popup_below_widget(ui, popup, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_width(220.0);
        ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
            for c in list {
                if ui.add(widgets::MenuItem::new(&c.name).icon(icons::HASH).checked(c.key == now.key)).clicked() {
                    if let Some(server) = server {
                        host.choose_overlay_chat(server, &c.key);
                    }
                }
            }
        });
    });
}

fn messages(ui: &mut Ui, core: &Core, key: &str) {
    let p = theme::pal();
    let all = core.store.messages(key);
    let from = all.len().saturating_sub(SHOWN);
    let base = core.store.base_url();
    ScrollArea::vertical().id_salt(("overlay_chat", key)).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        if all.is_empty() {
            ui.label(RichText::new(t("overlay.chat.empty")).size(13.0).color(p.text_faint));
        }
        let mut before: Option<&Message> = None;
        for msg in &all[from..] {
            let line = line_of(msg, before);
            before = Some(msg);
            ui.push_id(&msg.id, |ui| message(ui, core, base.as_deref(), msg, line == Line::Head));
        }
    });
}

fn message(ui: &mut Ui, core: &Core, base: Option<&str>, msg: &Message, head: bool) {
    let p = theme::pal();
    if head {
        ui.add_space(8.0);
    }
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (photo, _) = ui.allocate_exact_size(Vec2::new(PHOTO, if head { PHOTO } else { 1.0 }), Sense::hover());
        if head {
            let url = msg
                .author_avatar
                .clone()
                .or_else(|| core.store.presence_entry(&msg.author_id).and_then(|e| e.avatar_url))
                .filter(|u| !u.is_empty())
                .map(|u| widgets::resolve_url(base, &u));
            Avatar::new(&msg.author_name, &msg.author_id, PHOTO).url(url).paint_at(ui, photo);
        }
        ui.vertical(|ui| {
            ui.set_max_width(ui.available_width() - 8.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            if msg.pending || msg.failed {
                ui.set_opacity(0.55);
            }
            if head {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let name = widgets::elided(ui, &msg.author_name, theme::strong_font(13.0), p.text, (ui.available_width() - 90.0).max(40.0));
                    let (r, _) = ui.allocate_exact_size(name.size(), Sense::hover());
                    ui.painter().galley(r.min, name, p.text);
                    ui.label(RichText::new(crate::views::time_label(&msg.inserted_at)).size(10.5).color(p.text_faint));
                });
            }
            body(ui, msg, base);
            if msg.failed {
                ui.label(RichText::new(t("chat.sendFailed")).size(11.0).color(p.red));
            }
        });
    });
}

/// What a message says. Pictures, polls and stickers are only named: they open in the app.
fn body(ui: &mut Ui, msg: &Message, base: Option<&str>) {
    let p = theme::pal();
    let note = |ui: &mut Ui, icon: &str, text: &str| {
        crate::widgets::cut_label(ui, egui::Label::new(RichText::new(format!("{icon}  {text}")).size(13.0).color(p.text_muted)).truncate());
    };
    if msg.deleted {
        ui.label(RichText::new(t("chat.deleted")).italics().size(13.0).color(p.text_faint));
        return;
    }
    if msg.kind == "call" {
        note(ui, icons::PHONE, t("dmCall.lastMessage"));
        return;
    }
    if dissonance_core::group_dm::is_line(&msg.kind) {
        ui.label(RichText::new(dissonance_core::group_dm::line_text(msg)).size(13.0).color(p.text_muted));
        return;
    }
    if msg.undecrypted {
        note(ui, icons::LOCK, &msg.content);
    } else if let Some((_, title)) = dissonance_core::models::poll_tag(&msg.content) {
        note(ui, icons::CHART_COLUMN, title);
    } else if stickers::sticker_of(&msg.content).is_some() {
        note(ui, icons::STICKER, t("overlay.chat.sticker"));
    } else if !msg.content.is_empty() {
        markdown::show(ui, &msg.content, msg.edited_at.is_some().then(|| t("common.edited")), markdown::Images { links: Some(&msg.images), base });
    }
    for a in &msg.attachments {
        note(ui, icons::PAPERCLIP, a.filename.as_deref().unwrap_or(t("chat.attachment")));
    }
}

/// Why I can't write here, if I can't.
fn locked(store: &Store, server: Option<&str>, key: &str) -> Option<String> {
    if let Some(id) = key.strip_prefix("dm:") {
        let c = store.dms().into_iter().find(|c| c.id == id)?;
        return (c.can_send == Some(false)).then(|| tf("chat.dmNotFriends", &[("name", &c.recipient.display_name)]));
    }
    let server = server?;
    if !perm::has(store.my_permissions(server), perm::SEND_MESSAGES) {
        return Some(t("chat.noPermission").to_string());
    }
    let me = store.me()?.id;
    let detail = store.server_detail(server)?;
    let until = detail.members.iter().find(|m| m.user_id == me)?.timed_out_until.clone();
    let end = dissonance_core::models::active_timeout(until.as_deref())?;
    Some(tf("chat.timedOutUntil", &[("time", &crate::views::timeout::end_label(end))]))
}

fn composer(ui: &mut Ui, core: &Core, server: Option<&str>, now: &Choice) {
    let p = theme::pal();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), COMPOSER), Sense::hover());
    ui.painter().rect_filled(rect, theme::cr(10), p.input_bg);
    if let Some(why) = locked(&core.store, server, &now.key) {
        let g = widgets::elided(ui, &format!("{}  {why}", icons::LOCK), FontId::proportional(12.0), p.text_faint, rect.width() - 24.0);
        ui.painter().galley(egui::pos2(rect.left() + 12.0, rect.center().y - g.size().y / 2.0), g, p.text_faint);
        return;
    }
    // What is being written stays with its chat while the app runs.
    let draft = egui::Id::new(("overlay_chat_draft", &now.key));
    let mut text = ui.data(|d| d.get_temp::<String>(draft)).unwrap_or_default();
    let hint = if now.key.starts_with("channel:") { tf("chat.placeholderChannel", &[("channel", &now.name)]) } else { tf("chat.placeholderDm", &[("name", &now.name)]) };
    let inner = Rect::from_min_max(rect.min + Vec2::new(12.0, 4.0), rect.max - Vec2::new(12.0, 4.0));
    let edit = egui::TextEdit::singleline(&mut text)
        .id(egui::Id::new(("overlay_chat_box", &now.key)))
        .hint_text(RichText::new(hint).color(p.text_faint))
        .frame(false)
        .margin(Margin::symmetric(0, 6))
        .char_limit(4000)
        .desired_width(f32::INFINITY);
    let resp = ui.put(inner, edit);
    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
        let message = std::mem::take(&mut text).trim().to_string();
        if !message.is_empty() {
            let _ = core.cmd_tx.send(Cmd::SendTo { key: now.key.clone(), text: message });
        }
        // Enter leaves a one-line box: the next message goes on from here.
        resp.request_focus();
    }
    ui.data_mut(|d| d.insert_temp(draft, text));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(key: &str) -> Choice {
        Choice { key: key.into(), name: key.into() }
    }

    #[test]
    fn the_chat_is_the_one_chosen_then_the_open_one_then_the_first() {
        let list = [choice("channel:a"), choice("channel:b"), choice("channel:c")];
        let picked = |chosen, open| pick(&list, chosen, open).map(|c| c.key.as_str());
        assert_eq!(picked(Some("channel:c"), Some("channel:b")), Some("channel:c"));
        // Chosen once, but gone (deleted, or no longer visible to me).
        assert_eq!(picked(Some("channel:x"), Some("channel:b")), Some("channel:b"));
        assert_eq!(picked(None, Some("dm:1")), Some("channel:a"));
        assert_eq!(pick(&[], Some("channel:a"), None), None);
    }

    #[test]
    fn lines_of_one_person_moments_apart_share_a_photo() {
        let msg = |author: &str, at: &str| Message { author_id: author.into(), kind: "user".into(), inserted_at: Some(at.into()), ..Default::default() };
        let first = msg("ana", "2026-11-24T12:00:00Z");
        assert_eq!(line_of(&first, None), Line::Head);
        assert_eq!(line_of(&msg("ana", "2026-11-24T12:06:59Z"), Some(&first)), Line::Grouped);
        assert_eq!(line_of(&msg("ana", "2026-11-24T12:07:01Z"), Some(&first)), Line::Head);
        assert_eq!(line_of(&msg("bruno", "2026-11-24T12:00:10Z"), Some(&first)), Line::Head);
        let reply = Message { reply_to_id: Some("m1".into()), ..msg("ana", "2026-11-24T12:00:10Z") };
        assert_eq!(line_of(&reply, Some(&first)), Line::Head);
    }
}
