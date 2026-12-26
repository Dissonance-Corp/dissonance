//! The chat column: header, message list, typing line and composer.

use crate::widgets::Tip as _;
use super::{active_key, markdown, media_url};
use crate::app::{DissonanceApp, PollDraft, ToastKind};
use dissonance_core::store::Slot;
use crate::widgets::{self, Avatar, IconButton, Tone};
use crate::{icons, theme};
use crate::i18n::{t, tf, tn};
use dissonance_core::models::{permissions as perm, Message, ServerDetail};
use dissonance_core::Cmd;
use dissonance_core::attachment_links;
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke, Ui,
    UiBuilder, Vec2,
};
use dissonance_core::models::SearchQuery;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Quick reactions on the hover toolbar (same set as the web).
const QUICK: [&str; 6] = ["👍", "❤\u{fe0f}", "😂", "😮", "😢", "🎉"];
/// Messages from one author closer than this share a header.
const GROUP_GAP_SECS: i64 = 7 * 60;
const COMPOSER_ID: &str = "composer";

/// The egui id of the message box being drawn (the chat's or the thread panel's).
fn composer_id(app: &DissonanceApp) -> egui::Id {
    match app.composer_slot {
        Slot::Chat => egui::Id::new(COMPOSER_ID),
        Slot::Thread => egui::Id::new("thread_composer"),
    }
}

/// Reply to `msg_id` (hover key, menu): in the thread panel's box when the
/// message is one of the thread's, else the chat's; that box takes the keyboard.
fn start_reply(app: &mut DissonanceApp, ctx: &egui::Context, msg_id: &str) {
    let in_thread = app.store.thread_key().is_some_and(|k| app.store.messages(&k).iter().any(|m| m.id == msg_id));
    app.send_msg_cmd(msg_id, Cmd::ReplyTo { msg_id: Some(msg_id.to_string()) });
    let id = if in_thread { egui::Id::new("thread_composer") } else { egui::Id::new(COMPOSER_ID) };
    ctx.memory_mut(|m| m.request_focus(id));
    // Asked again right after the box is drawn: a quick click (press and release in the same
    // frame) would otherwise make the box drop the focus it was just given.
    app.focus_composer = Some(if in_thread { Slot::Thread } else { Slot::Chat });
}

/// The thread panel's message box: the chat's own box, with the
/// thread's text, files and reply.
pub fn thread_box(app: &mut DissonanceApp, ui: &mut Ui, key: &str) {
    app.with_thread_box(key, |app| composer(app, ui, key));
}

pub fn column(app: &mut DissonanceApp, ui: &mut Ui) {
    let Some(key) = active_key(app) else {
        nothing_open(app, ui);
        return;
    };
    // A polls channel is a list of polls, not a chat.
    if let Some(ch) = key
        .strip_prefix("channel:")
        .and_then(|id| super::current_server(app).and_then(|d| d.channels.iter().find(|c| c.id == id).cloned()))
        .filter(|c| c.channel_type == "polls")
    {
        super::polls::channel_view(app, ui, &ch);
        return;
    }
    let bar = egui::TopBottomPanel::top("chat_header")
        .exact_height(48.0)
        .show_separator_line(false)
        // The theme's header color (the columns' background unless it has its own).
        .frame(Frame::NONE.fill(theme::pal().el_header))
        .show_inside(ui, |ui| {
            // Frost: slate, an iron edge under it, icicles and the logo over the chat.
            if crate::frost::on() {
                let r = ui.max_rect();
                crate::frost::stone(ui, r, 0.25);
                ui.painter().hline(r.x_range(), r.bottom() - 1.5, Stroke::new(3.0_f32, Color32::from_rgb(0x2E, 0x3B, 0x46)));
                ui.painter().hline(r.x_range(), r.bottom() - 3.5, Stroke::new(1.0_f32, Color32::from_rgb(0x5B, 0x70, 0x84)));
            }
            // Parchment: a darker vellum (the trim under it is laid below).
            crate::parchment::vellum(ui, ui.max_rect(), 0.18);
            header(app, ui, &key)
        });
    if crate::frost::on() {
        let r = bar.response.rect;
        crate::frost::icicles(ui.ctx(), "header", r.x_range(), r.bottom() - 8.0);
        crate::frost::logo(ui.ctx(), r);
    }
    if crate::parchment::on() {
        let r = bar.response.rect;
        crate::parchment::trim(ui.ctx(), "header", r.x_range(), r.bottom());
    }
    // A call with this friend going on: a bar to go (back) into it.
    if let Some(conversation_id) = key.strip_prefix("dm:") {
        let conversation_id = conversation_id.to_string();
        egui::TopBottomPanel::top("dm_call_banner")
            .show_separator_line(false)
            .frame(Frame::NONE)
            .show_inside(ui, |ui| super::dm_call::banner(app, ui, &conversation_id));
    }
    egui::TopBottomPanel::bottom("chat_composer")
        .show_separator_line(false)
        // Web `px-4 pb-2` (frost: room above for the frame and below for the studded band).
        .frame(Frame::NONE.inner_margin(if crate::frost::on() { Margin { left: 16, right: 16, top: 4, bottom: 22 } } else if crate::parchment::on() { Margin { left: 16, right: 16, top: 4, bottom: 12 } } else { Margin { left: 16, right: 16, top: 0, bottom: 8 } }))
        .show_inside(ui, |ui| composer(app, ui, &key));
    egui::CentralPanel::default().frame(Frame::NONE).show_inside(ui, |ui| {
        focus_banner(app, ui, &key);
        message_list(app, ui, &key);
        typing_overlay(app, ui, &key);
    });
}

/// Focus mode: what you missed in a muted channel, once per visit.
fn focus_banner(app: &mut DissonanceApp, ui: &mut Ui, key: &str) {
    let Some(channel_id) = key.strip_prefix("channel:") else { return };
    if !app.store.is_muted(channel_id) || app.focus_dismissed.contains(channel_id) {
        return;
    }
    if app.focus_requested.insert(channel_id.to_string()) {
        let _ = app.cmd_tx.send(Cmd::LoadFocusSummary { channel_id: channel_id.to_string() });
    }
    let Some(s) = app.store.focus_summary(channel_id) else { return };
    let p = theme::pal();
    Frame::NONE.outer_margin(Margin { left: 16, right: 16, top: 12, bottom: 0 }).show(ui, |ui| {
        Frame::NONE
            .fill(p.surface)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(crate::theme::cr(12))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icons::BELL_OFF).size(15.0).color(p.accent));
                    let headline = if s.total == 0 {
                        t("focus.nothingNew").to_string()
                    } else {
                        tn(if s.truncated { "focus.moreThan" } else { "focus.newMessages" }, s.total as i64, &[])
                    };
                    ui.label(RichText::new(tf("focus.title", &[("headline", &headline)])).font(theme::strong_font(13.0)).color(p.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(IconButton::new(icons::X, t("focus.dismiss")).size(24.0, 13.0)).clicked() {
                            app.focus_dismissed.insert(channel_id.to_string());
                        }
                    });
                });
                if !s.authors.is_empty() {
                    let who: Vec<String> = s.authors.iter().map(|a| format!("{} ({})", a.author_name, a.count)).collect();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(t("focus.whoTalked")).size(12.0).color(p.text_faint));
                        ui.label(RichText::new(who.join(", ")).size(12.0).color(p.text_muted));
                    });
                }
                if !s.mentions.is_empty() {
                    ui.label(RichText::new(format!("{} {}", icons::AT_SIGN, t("focus.mentions"))).size(12.0).color(p.text_faint));
                    for m in &s.mentions {
                        let everyone = if m.kind == "everyone" { " (@everyone)" } else { "" };
                        let b = egui::Button::new(RichText::new(format!("{}{everyone}: {}", m.author_name, m.preview)).size(12.0).color(p.text_muted))
                            .fill(p.main_bg)
                            .corner_radius(crate::theme::cr(6));
                        if ui.add(b).clicked() {
                            app.highlight_msg = Some((m.message_id.clone(), Instant::now()));
                            app.highlight_scroll_pending = true;
                        }
                    }
                }
                if !s.links.is_empty() {
                    ui.label(RichText::new(format!("{} {}", icons::LINK, t("moderation.links"))).size(12.0).color(p.text_faint));
                    for l in &s.links {
                        let r = crate::widgets::cut_label(ui, egui::Label::new(RichText::new(&l.url).size(12.0).color(p.link)).truncate().sense(Sense::click()));
                        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(&l.url));
                        }
                    }
                }
                if ui.add(egui::Button::new(RichText::new(format!("{}  {}", icons::BELL_RING, t("focus.unmute"))).size(12.0).color(p.accent)).frame(false)).clicked() {
                    let _ = app.cmd_tx.send(Cmd::MuteChannel { channel_id: channel_id.to_string(), muted: false, minutes: None });
                }
            });
    });
}

/// Nothing selected (web `WelcomePage`): the 80 px logo, "Welcome to
/// Dissonance" (20 px bold) and the hint (14 px, at most 320 wide), 12 px
/// apart, in the middle.
fn nothing_open(app: &mut DissonanceApp, ui: &mut Ui) {
    let logo = app.logo(ui.ctx());
    let p = theme::pal();
    let block_h = 80.0 + 12.0 + 28.0 + 12.0 + 40.0;
    ui.vertical_centered(|ui| {
        ui.add_space(((ui.available_height() - block_h) / 2.0).max(0.0));
        ui.add(egui::Image::new((logo.id(), Vec2::splat(80.0))));
        ui.add_space(12.0);
        ui.label(RichText::new(t("home.welcome")).font(theme::strong_font(20.0)).color(p.text));
        ui.add_space(12.0);
        ui.scope(|ui| {
            ui.set_max_width(320.0);
            ui.label(RichText::new(t("home.hint")).size(14.0).color(p.text_faint));
        });
    });
}

// ---------------------------------------------------------------------------
// Header
// ---------------------------------------------------------------------------

fn header(app: &mut DissonanceApp, ui: &mut Ui, key: &str) {
    let rect = ui.max_rect();
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0_f32, theme::line()));
    let mut bar = ui.new_child(
        UiBuilder::new().max_rect(rect.shrink2(Vec2::new(16.0, 0.0))).layout(Layout::left_to_right(Align::Center)),
    );
    let ui = &mut bar;
    let p = theme::pal();

    // Room for the buttons (and the search box on channels).
    let right_w = if key.starts_with("channel:") { 400.0 } else { 80.0 };
    if let Some(channel_id) = key.strip_prefix("channel:") {
        let ch = super::current_server(app).and_then(|d| d.channels.iter().find(|c| c.id == channel_id).cloned());
        ui.label(RichText::new(icons::HASH).size(20.0).color(p.accent));
        let name = ch.as_ref().map(|c| c.name.clone()).or_else(|| app.store.channel_title(channel_id)).unwrap_or_default();
        let title = if p.fantasy { p.text_brand } else { p.text };
        super::markdown::line(ui, &name, theme::title_font(15.0), title, (ui.available_width() - right_w).max(20.0)).show(ui, title);
        // Assisted moderation is on: members know their messages may go to the moderators.
        if super::current_server(app).is_some_and(|d| d.auto_moderation) {
            ui.label(RichText::new(icons::SHIELD_CHECK).size(14.0).color(p.text_faint)).tip(t("automod.notice"));
        }
        if let Some(topic) = ch.and_then(|c| c.topic).filter(|t| !t.is_empty()) {
            // ChannelTopic: a 1×16 `#2B2D33` line, 10 px each side.
            ui.add_space(10.0 - ui.spacing().item_spacing.x);
            let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 16.0), Sense::hover());
            ui.painter().rect_filled(r, crate::theme::cr(0), p.surface);
            ui.add_space(10.0 - ui.spacing().item_spacing.x);
            ui.scope(|ui| {
                ui.set_max_width((ui.available_width() - right_w).max(20.0));
                super::markdown::line(ui, &topic, FontId::proportional(13.0), p.text_faint, ui.available_width()).show(ui, p.text_faint).tip(topic);
            });
        }
    } else if let Some(conv_id) = key.strip_prefix("dm:") {
        let conv = app.store.dms().into_iter().find(|c| c.id == conv_id);
        if let Some(conv) = conv.as_ref().filter(|c| c.is_group()) {
            // A group: its picture, its name (or its people) and how many they are.
            let title = super::group_dm::title(app, conv);
            let (at, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
            super::group_dm::avatar(app, conv, &title, 32.0).circle().paint_at(ui, at);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_space(6.0);
                ui.set_max_width((ui.available_width() - 260.0).max(80.0));
                crate::widgets::cut_label(ui, egui::Label::new(RichText::new(&title).font(theme::strong_font(14.0)).color(p.text)).truncate());
                ui.label(RichText::new(super::group_dm::members_label(conv)).size(11.0).color(p.text_faint));
            });
        } else if let Some(conv) = conv {
            let status = super::status_of(app, &conv.recipient.id).or(Some(conv.recipient.status.clone()));
            let url = media_url(app, conv.recipient.avatar_url.as_deref());
            // Web: a 32 px round photo in the DM header.
            ui.add(
                Avatar::new(&conv.recipient.display_name, &conv.recipient.id, 32.0)
                    .circle()
                    .url(url)
                    .status(widgets::status_color(status.as_deref()), p.panel_bg)
                    .mobile(super::is_mobile(app, &conv.recipient.id)),
            );
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_space(6.0);
                ui.label(RichText::new(&conv.recipient.display_name).font(theme::strong_font(14.0)).color(p.text));
                ui.label(RichText::new(super::status_label(status.as_deref())).size(11.0).color(p.text_faint));
            });
        }
    }

    // Web order, left to right: bell, pin, members, search (gap-1.5).
    // Reloading is Ctrl+R / F5 (`ui::paint`), as in the web's desktop app.
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if let Some(channel_id) = key.strip_prefix("channel:") {
            message_search(app, ui, channel_id);
        }
        if let Some(conv_id) = key.strip_prefix("dm:") {
            dm_search(app, ui, conv_id);
        }
        if key.starts_with("channel:") && members_toggle(ui, app.members_open).clicked() {
            app.set_members_open(!app.members_open);
        }
        if let Some(channel_id) = key.strip_prefix("channel:") {
            super::thread::list_button(app, ui, channel_id);
        }
        pins_button(app, ui, key);
        // Group DMs (9.14), web order: "add people" (in any DM), then a group's people, then pins.
        if let Some(conv_id) = key.strip_prefix("dm:") {
            if super::group_dm::open_group(app).is_some() && members_toggle(ui, app.group_panel).clicked() {
                app.group_panel = !app.group_panel;
            }
            if ui.add(IconButton::new(icons::USER_PLUS, t("dm.group.addPeople")).size(32.0, 18.0)).clicked() {
                app.new_dm = Some(crate::app::NewDm::adding_to(conv_id));
            }
            // Calls are between two people: not in a group.
            if super::group_dm::open_group(app).is_none() {
                super::dm_call::header_keys(app, ui, conv_id);
            }
            encryption_key(app, ui, conv_id);
        }
        if let Some(channel_id) = key.strip_prefix("channel:") {
            let name = super::current_server(app)
                .and_then(|d| d.channels.iter().find(|c| c.id == channel_id).cloned())
                .map(|c| c.name)
                .unwrap_or_default();
            notifications_button(app, ui, channel_id, &name);
        }
    });
}

/// End-to-end encryption of a DM (docs/e2ee.md): a closed lock in the accent while it is
/// on, which opens its safety numbers (it cannot be turned off); an open lock that asks to
/// turn it on otherwise, where this app has a device to do it with.
fn encryption_key(app: &mut DissonanceApp, ui: &mut Ui, conversation_id: &str) {
    let encrypted = app.store.dms().iter().any(|c| c.id == conversation_id && c.e2ee.is_some());
    if encrypted {
        // The moment the backup is offered (once; `views::backup`).
        app.backup.seen_encrypted = true;
        if ui.add(IconButton::new(icons::LOCK, t("e2ee.safety.open")).size(32.0, 18.0).tone(widgets::Tone::Active)).clicked() {
            super::safety::open(app, conversation_id);
        }
    } else if app.store.e2ee_ready() && ui.add(IconButton::new(icons::LOCK_OPEN, t("e2ee.turnOn")).size(32.0, 18.0)).clicked() {
        app.confirm = Some(crate::app::Confirm::EncryptConversation(conversation_id.to_string()));
    }
}

/// Members list toggle: accent tint and an underline while the list shows.
fn members_toggle(ui: &mut Ui, open: bool) -> egui::Response {
    let p = theme::pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    let (bg, fg) = match (open, resp.hovered()) {
        (true, _) => (Some(p.accent.gamma_multiply(0.15)), p.accent),
        (false, true) => (Some(p.surface), p.text),
        (false, false) => (None, p.text_muted),
    };
    if let Some(bg) = bg {
        ui.painter().rect_filled(rect, crate::theme::cr(8), bg);
    }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icons::USERS, FontId::proportional(18.0), fg);
    if open {
        let line = Rect::from_min_max(egui::pos2(rect.left() + 7.0, rect.bottom() - 5.0), egui::pos2(rect.right() - 7.0, rect.bottom() - 3.0));
        ui.painter().rect_filled(line, crate::theme::cr(1), p.accent);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .tip(t(if open { "chat.hideMembers" } else { "chat.showMembers" }))
}

/// Time left of a timed silence, short ("15min", "1h02", "1d 3h").
pub fn mute_left(ms: i64) -> String {
    let minutes = ((ms + 59_999) / 60_000).max(1);
    let hours = minutes / 60;
    if hours < 1 {
        format!("{minutes}min")
    } else if hours < 24 {
        format!("{hours}h{:02}", minutes % 60)
    } else {
        format!("{}d {}h", hours / 24, hours % 24)
    }
}

/// The channel's bell (web `ChannelNotificationsButton`): red with the time
/// left while silenced, "@" on mentions-only, crossed out on "nothing".
/// Opens: silence for 15 min … always, turn back on, and "Notify me of".
fn notifications_button(app: &mut DissonanceApp, ui: &mut Ui, channel_id: &str, channel_name: &str) {
    let p = theme::pal();
    let muted = app.store.is_muted(channel_id);
    let until = app.store.muted_until(channel_id);
    let level = app.store.notification_level(channel_id);
    let now = chrono::Utc::now().timestamp_millis();
    let left = muted.then(|| until.map(|u| mute_left(u - now)).unwrap_or_else(|| "∞".into()));
    if until.is_some() {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(30));
    }
    let popup = ui.make_persistent_id(("bell", channel_id));
    let open = ui.memory(|m| m.is_popup_open(popup));
    let icon = if muted || level == "none" { icons::BELL_OFF } else { icons::BELL };
    let extra = left.clone().or_else(|| (level == "mentions").then(|| "@".to_string()));
    let font = theme::strong_font(11.0);
    let extra_w = extra.as_ref().map_or(0.0, |t| ui.fonts(|f| f.layout_no_wrap(t.clone(), font.clone(), p.text)).size().x + 4.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(32.0 + extra_w, 32.0), Sense::click());
    let fg = if muted {
        p.red
    } else if open {
        p.accent
    } else if resp.hovered() {
        p.text
    } else {
        p.text_muted
    };
    if open {
        ui.painter().rect_filled(rect, crate::theme::cr(8), p.accent.gamma_multiply(0.15));
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, crate::theme::cr(8), p.surface);
    }
    ui.painter().text(egui::pos2(rect.left() + 16.0, rect.center().y), Align2::CENTER_CENTER, icon, FontId::proportional(18.0), fg);
    if let Some(t) = &extra {
        ui.painter().text(egui::pos2(rect.left() + 28.0, rect.center().y), Align2::LEFT_CENTER, t, font, fg);
    }
    let tip = if muted {
        tf("chat.mutedLabel", &[("channel", channel_name)])
    } else {
        t(match level.as_str() {
            "mentions" => "chat.notif.mentions",
            "none" => "chat.notif.none",
            _ => "chat.notif.title",
        })
        .to_string()
    };
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip);
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    egui::popup::popup_below_widget(ui, popup, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_width(300.0);
        widgets::menu_heading(ui, &tf("chat.muteChannel", &[("channel", channel_name)]));
        ui.add_space(4.0);
        let durations: [(&str, Option<u32>); 6] = [
            (t("chat.duration.15m"), Some(15)),
            (t("chat.duration.1h"), Some(60)),
            (t("chat.duration.3h"), Some(180)),
            (t("chat.duration.8h"), Some(480)),
            (t("chat.duration.24h"), Some(1440)),
            (t("chat.duration.always"), None),
        ];
        let w = (ui.available_width() - 8.0) / 3.0;
        for row in durations.chunks(3) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (label, minutes) in row {
                    let (r, b) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
                    let hot = b.hovered();
                    ui.painter().rect(
                        r,
                        crate::theme::cr(7),
                        if hot { p.accent } else { p.field },
                        Stroke::new(1.0_f32, if hot { p.accent } else { p.surface }),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, *label, theme::strong_font(12.0), if hot { p.accent_text } else { p.text });
                    if b.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        let _ = app.cmd_tx.send(Cmd::MuteChannel { channel_id: channel_id.to_string(), muted: true, minutes: *minutes });
                        ui.memory_mut(|m| m.close_popup());
                    }
                }
            });
        }
        if muted {
            ui.add_space(4.0);
            let text = match &left {
                Some(l) if until.is_some() => tf("chat.turnOnNowLeft", &[("left", l)]),
                _ => t("chat.turnOnNow").into(),
            };
            let (r, b) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
            ui.painter().rect_filled(r, crate::theme::cr(7), p.accent.gamma_multiply(if b.hovered() { 0.25 } else { 0.15 }));
            ui.painter().text(r.center(), Align2::CENTER_CENTER, text, theme::strong_font(12.0), p.accent);
            if b.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                let _ = app.cmd_tx.send(Cmd::MuteChannel { channel_id: channel_id.to_string(), muted: false, minutes: None });
                ui.memory_mut(|m| m.close_popup());
            }
        }
        ui.add_space(6.0);
        widgets::hline(ui);
        ui.add_space(4.0);
        widgets::menu_heading(ui, t("chat.notifyMeOf"));
        for (value, label, hint) in [
            ("all", t("chat.level.all"), t("chat.level.allHint")),
            ("mentions", t("chat.level.mentions"), t("chat.level.mentionsHint")),
            ("none", t("chat.level.none"), t("chat.level.noneHint")),
        ] {
            let on = level == value;
            let (r, b) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
            if on {
                ui.painter().rect_filled(r, crate::theme::cr(8), p.accent.gamma_multiply(0.12));
            } else if b.hovered() {
                ui.painter().rect_filled(r, crate::theme::cr(8), p.surface);
            }
            let box_r = Rect::from_center_size(egui::pos2(r.left() + 16.0, r.center().y), Vec2::splat(14.0));
            if on {
                ui.painter().rect_filled(box_r, crate::theme::cr(4), p.accent);
                ui.painter().rect_filled(Rect::from_center_size(box_r.center(), Vec2::splat(4.0)), crate::theme::cr(1), Color32::WHITE);
            } else {
                ui.painter().rect_stroke(box_r, crate::theme::cr(4), Stroke::new(2.0_f32, p.text_faint), egui::StrokeKind::Inside);
            }
            ui.painter().text(egui::pos2(r.left() + 32.0, r.top() + 15.0), Align2::LEFT_CENTER, label, theme::strong_font(13.0), p.text);
            ui.painter().text(egui::pos2(r.left() + 32.0, r.top() + 32.0), Align2::LEFT_CENTER, hint, FontId::proportional(11.0), p.text_faint);
            if b.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
                let _ = app.cmd_tx.send(Cmd::SetNotificationLevel { channel_id: channel_id.to_string(), level: value.to_string() });
            }
        }
    });
}

/// Pin icon with a count; opens the pinned-messages popover.
fn pins_button(app: &mut DissonanceApp, ui: &mut Ui, key: &str) {
    let p = theme::pal();
    let pinned: Vec<Message> = app.store.messages(key).iter().cloned().filter(|m| m.pinned && !m.deleted).collect();
    // No count on the key (only the loaded page is known, and it wouldn't
    // fit past a few): yellow (web `#F4B942`) when there are pins; the
    // list says how many.
    let resp = if pinned.is_empty() {
        ui.add(IconButton::new(icons::PIN, t("chat.pinnedMessages")).size(32.0, 17.0))
    } else {
        let (r, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, crate::theme::cr(8), p.surface);
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::PIN, FontId::proportional(17.0), p.yellow);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("chat.pinnedMessages"))
    };
    let popup = ui.make_persistent_id("pins_popup");
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    egui::popup::popup_below_widget(ui, popup, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_width(320.0);
        ui.label(RichText::new(tf("chat.pinnedCount", &[("n", &pinned.len().to_string())])).font(theme::strong_font(14.0)).color(p.text));
        ui.add_space(4.0);
        widgets::hline(ui);
        ui.add_space(6.0);
        if pinned.is_empty() {
            ui.label(theme::muted(t("chat.noPins")));
        }
        ScrollArea::vertical().max_height(256.0).min_scrolled_height(256.0).auto_shrink([false, true]).show(ui, |ui| {
            for m in &pinned {
                Frame::NONE
                    .fill(p.main_bg)
                    .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4)))
                    .corner_radius(crate::theme::cr(8))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let a = ui.add(egui::Label::new(RichText::new(&m.author_name).font(theme::strong_font(12.0)).color(p.link)).sense(Sense::click()));
                            if a.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                app.highlight_msg = Some((m.id.clone(), Instant::now()));
                                app.highlight_scroll_pending = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if can_pin(app) && ui.add(IconButton::new(icons::X, t("chat.unpinShort")).size(20.0, 12.0).tone(Tone::Danger)).clicked() {
                                    let _ = app.cmd_tx.send(Cmd::PinMessage { msg_id: m.id.clone(), pinned: false });
                                }
                            });
                        });
                        let body = if m.content.trim().is_empty() { t("chat.attachment").to_string() } else { m.content.clone() };
                        let mut job = egui::text::LayoutJob::simple(body, FontId::proportional(12.0), p.text_muted, ui.available_width());
                        job.wrap.max_rows = 3;
                        ui.label(job);
                    });
                ui.add_space(6.0);
            }
        });
    });
}

// ---------------------------------------------------------------------------
// Messages
// ---------------------------------------------------------------------------

/// Name colors from the open server's roles (user id → color).
fn name_colors(detail: Option<&ServerDetail>) -> HashMap<String, Color32> {
    detail
        .map(|d| {
            d.members
                .iter()
                .filter_map(|m| Some((m.user_id.clone(), theme::parse_hex(m.color.as_deref()?)?)))
                .collect()
        })
        .unwrap_or_default()
}

/// A click on someone's `@mention` in a message (the chat, a thread) opens their profile
/// (web `FormattedMessage`'s `Mention`).
pub fn mention_clicks(app: &mut DissonanceApp, ctx: &egui::Context) {
    let Some(name) = markdown::take_clicked_mention(ctx) else { return };
    if let Some(id) = mentioned_user(app, &name) {
        app.open_profile(&id);
    }
}

/// Who `name` (a mention without its `@`) is: me, a member of the open server (display name,
/// then username) or someone in my conversations; ignoring case.
fn mentioned_user(app: &DissonanceApp, name: &str) -> Option<String> {
    let n = name.to_lowercase();
    let same = |s: &str| s.to_lowercase() == n;
    if let Some(me) = app.store.me() {
        if same(&me.display_name) || me.username.as_deref().is_some_and(same) {
            return Some(me.id);
        }
    }
    if let Some(d) = super::current_server(app) {
        let found = d.members.iter().find(|m| same(&m.display_name)).or_else(|| d.members.iter().find(|m| m.username.as_deref().is_some_and(same)));
        if let Some(m) = found {
            return Some(m.user_id.clone());
        }
    }
    for c in app.store.dms() {
        for u in c.members.iter().chain(std::iter::once(&c.recipient)) {
            if same(&u.display_name) || u.username.as_deref().is_some_and(same) {
                return Some(u.id.clone());
            }
        }
    }
    None
}

fn message_list(app: &mut DissonanceApp, ui: &mut Ui, key: &str) {
    let store = app.store.clone();
    let all = store.messages(key);
    let me = store.me();
    sync_unread_divider(app, key, &all);
    let visit = chat_visit(ui.ctx(), key);
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("spoiler_visit"), visit));
    // The DM header's search keeps the messages whose text or author match.
    let filtered: Option<Vec<Message>> = dm_filter(app, key).map(|needle| {
        all.iter()
            .filter(|m| m.content.to_lowercase().contains(&needle) || m.author_name.to_lowercase().contains(&needle))
            .cloned()
            .collect()
    });
    let messages: &[Message] = filtered.as_deref().unwrap_or(&all);
    let detail = super::current_server(app);
    let colors = name_colors(detail.as_deref());
    let my_names: Vec<String> = me
        .iter()
        .flat_map(|m| [Some(m.display_name.clone()), m.username.clone()])
        .flatten()
        .collect();
    // Who can be mentioned here, so names with spaces highlight whole.
    let mut mentionable = my_names.clone();
    if let Some(d) = &detail {
        mentionable.extend(d.members.iter().map(|m| m.display_name.clone()));
    } else if let Some(id) = key.strip_prefix("dm:") {
        // The other person, or everyone in the group.
        for c in store.dms().into_iter().filter(|c| c.id == id) {
            if c.is_group() {
                mentionable.extend(c.members.into_iter().map(|m| m.display_name));
            } else {
                mentionable.push(c.recipient.display_name);
            }
        }
    }
    markdown::set_mention_names(mentionable);

    // ---- The rows, cheap to build: only their kind and what they need -------
    let mut rows: Vec<Row> = Vec::with_capacity(messages.len() + 8);
    rows.push(Row { key: "top".into(), kind: RowKind::Top });
    let mut prev: Option<&Message> = None;
    let mut prev_t: Option<chrono::DateTime<chrono::Local>> = None;
    for (i, msg) in messages.iter().enumerate() {
        let t = super::parse_time(&msg.inserted_at);
        if let Some(t) = &t {
            if prev_t.is_none_or(|pt| pt.date_naive() != t.date_naive()) {
                rows.push(Row { key: format!("day:{}", msg.id), kind: RowKind::Day(super::day_label(t)) });
            }
        }
        let new_here = match &app.unread_divider {
            Some(crate::app::DividerPos::Top) => prev.is_none(),
            Some(crate::app::DividerPos::After(id)) => prev.is_some_and(|p| &p.id == id),
            None => false,
        };
        if new_here {
            rows.push(Row { key: "unread".into(), kind: RowKind::Unread });
        }
        let grouped = !new_here && prev.is_some_and(|p| {
            p.author_id == msg.author_id
                // A greeting card isn't a message to continue (its
                // author is the new member, who often writes next).
                && p.is_plain()
                && msg.reply_to_id.is_none()
                && match (&t, &prev_t) {
                    (Some(a), Some(b)) => (*a - *b).num_seconds() < GROUP_GAP_SECS && a.date_naive() == b.date_naive(),
                    _ => false,
                }
        });
        rows.push(Row { key: format!("m:{}:{}", msg.id, grouped as u8), kind: RowKind::Msg { index: i, grouped } });
        prev = Some(msg);
        prev_t = t;
    }

    // ---- Heights: measured where a row was drawn, estimated elsewhere -------
    // The bar floats over the rows (web: the list's thin bar), so a row's
    // hover and mention background reach the column's right edge.
    let width = ui.available_width();
    let view_h = ui.available_height();
    let chat = &mut app.chat_list;
    if chat.key != key || (chat.width - width).abs() > 1.0 {
        // Another conversation, or another width: earlier measurements don't apply.
        *chat = ChatListState { key: key.to_string(), width, ..Default::default() };
    }
    let height_of = |chat: &ChatListState, row: &Row| -> f32 {
        chat.heights.get(&row.key).copied().unwrap_or_else(|| estimate(row, messages, width, store.has_more(key)))
    };
    let mut tops = Vec::with_capacity(rows.len() + 1);
    let mut y = 0.0;
    for row in &rows {
        tops.push(y);
        y += height_of(chat, row);
    }
    let total = y + 20.0;

    // ---- Where the list stands: keep what is on screen where it was ---------
    // While jumping to one of its messages (a reply, a search hit) the list
    // must not stick to its end: egui would put it back there every frame. A
    // hit elsewhere (the thread beside it, or not loaded) leaves it at the end.
    let target = app.highlight_msg.as_ref().and_then(|(id, _)| rows.iter().position(|r| matches!(r.kind, RowKind::Msg { index, .. } if &messages[index].id == id)));
    let jumping_here = target.is_some();
    let mut scroll = ScrollArea::vertical().id_salt(("messages", key)).auto_shrink([false, false]).stick_to_bottom(!jumping_here);
    let at_bottom = chat.content_h - chat.offset - chat.view_h < 4.0;
    if std::mem::take(&mut app.scroll_to_latest) {
        scroll = scroll.vertical_scroll_offset((total - view_h).max(0.0));
    } else if let (Some(i), true) = (target, app.highlight_scroll_pending) {
        // A message off screen isn't drawn: bring it into view first (it then centres itself).
        let visible = tops[i] >= chat.offset && tops[i] < chat.offset + view_h;
        if !visible {
            scroll = scroll.vertical_scroll_offset((tops[i] - view_h / 3.0).max(0.0));
        }
    } else if let Some((anchor, delta)) = chat.anchor.as_ref().filter(|_| !at_bottom) {
        // Something above changed size (a picture loaded, older messages arrived): the row that
        // was at the top of the screen stays exactly where it was.
        if let Some(i) = rows.iter().position(|r| &r.key == anchor) {
            let want = (tops[i] - delta).max(0.0);
            if (want - chat.offset).abs() > 0.5 {
                scroll = scroll.vertical_scroll_offset(want);
            }
        }
    }

    let my_names_ref: Vec<&str> = my_names.iter().map(String::as_str).collect();
    let list_rect = ui.max_rect();
    let mut measured: Vec<(String, f32)> = Vec::new();
    let mut anchor: Option<(String, f32)> = None;
    let out = scroll.show_viewport(ui, |ui, viewport| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let origin = ui.max_rect().min;
        let ptr = ui.input(|i| i.pointer.hover_pos());
        let mut hover_next: Option<String> = None;
        let mut hover_sticky: Option<String> = None;
        // Drawn: what is on screen and a margin around it (scrolling a little needs no layout).
        let from = viewport.min.y - OVERSCAN;
        let to = viewport.max.y + OVERSCAN;
        let first = tops.partition_point(|&t| t <= from).saturating_sub(1);
        let mut y = tops.get(first).copied().unwrap_or(0.0);
        let mut drawn_bottom = y;
        let mut i = first;
        while i < rows.len() && y < to {
            let row = &rows[i];
            let mut child = ui.new_child(
                UiBuilder::new()
                    .id_salt(("row", &row.key))
                    .max_rect(Rect::from_min_size(origin + Vec2::new(0.0, y), Vec2::new(width, f32::INFINITY)))
                    .layout(Layout::top_down(Align::Min)),
            );
            child.spacing_mut().item_spacing.y = 0.0;
            match &row.kind {
                RowKind::Top => {
                    if store.has_more(key) {
                        // Paging: fetch older as soon as the top comes into view.
                        let (r, _) = child.allocate_exact_size(Vec2::new(width, 36.0), Sense::hover());
                        child.put(r, egui::Spinner::new().size(18.0));
                        if !store.loading_older() && !messages.is_empty() {
                            let older = if app.store.thread_key().as_deref() == Some(key) { Cmd::InThread { cmd: Box::new(Cmd::LoadOlder) } } else { Cmd::LoadOlder };
                            let _ = app.cmd_tx.send(older);
                        }
                    } else {
                        channel_intro(app, &mut child, key);
                    }
                }
                RowKind::Day(label) => day_divider(&mut child, label),
                RowKind::Unread => unread_divider(&mut child),
                RowKind::Msg { index, grouped } => {
                    let msg = &messages[*index];
                    // "welcome": the server greeting a new member.
                    if msg.kind == "system" || msg.kind == "welcome" {
                        system_row(&mut child, msg);
                    } else if dissonance_core::group_dm::is_line(&msg.kind) {
                        // A line about a group DM ("Ana added Bruno").
                        group_line(&mut child, msg);
                    } else if msg.kind == "call" {
                        // What a call between the two left: how long it lasted, or missed.
                        let me = me.as_ref().map(|m| m.id.clone()).unwrap_or_default();
                        call_line(&mut child, msg, &me);
                    } else {
                        let mention = !msg.deleted && markdown::mentions_me(&msg.content, &my_names_ref);
                        let ctx = RowCtx {
                            grouped: *grouped,
                            mine: me.as_ref().is_some_and(|m| m.id == msg.author_id),
                            mention,
                            name_color: colors.get(&msg.author_id).copied(),
                            show_tools: app.hovered_msg.as_deref() == Some(msg.id.as_str()),
                        };
                        let (rect, tools) = message_row(app, &mut child, msg, messages, ctx);
                        if let Some(pos) = ptr {
                            if rect.contains(pos) {
                                hover_next = Some(msg.id.clone());
                            }
                            if tools.is_some_and(|t| t.contains(pos)) {
                                hover_sticky = Some(msg.id.clone());
                            }
                        }
                    }
                }
            }
            let h = child.min_rect().height().max(1.0);
            measured.push((row.key.clone(), h));
            // The row at the top of the screen, and where it starts in the list.
            if anchor.is_none() && y + h > viewport.min.y {
                anchor = Some((row.key.clone(), y));
            }
            y += h;
            drawn_bottom = y;
            i += 1;
        }
        // What wasn't drawn keeps its estimated room, so the bar and the end are right.
        let rest: f32 = rows[i..].iter().map(|r| height_of(&app.chat_list, r)).sum();
        ui.set_min_height(drawn_bottom + rest + 20.0);
        // Minimized, the window is 0 wide and `width` below 0.
        ui.set_min_width(width.max(0.0));
        app.hovered_msg = hover_sticky.or(hover_next);
        // A search hit that isn't in the loaded page: say so once.
        if let Some((id, since)) = app.highlight_msg.clone() {
            if since.elapsed() > Duration::from_secs(3) {
                // Found in the thread beside it counts too.
                let in_thread = app.store.thread_key().is_some_and(|k| app.store.messages(&k).iter().any(|m| m.id == id));
                if !messages.iter().any(|m| m.id == id) && !in_thread {
                    app.toast_detail(ToastKind::Warning, t("chat.oldMessage"), t("chat.oldMessageHint"));
                }
                app.highlight_msg = None;
            }
        }
    });
    let chat = &mut app.chat_list;
    for (k, h) in measured {
        chat.heights.insert(k, h);
    }
    // Its distance from where the list stands at the end of this frame. The wheel and the bar move
    // the list after it is drawn: measured from where it was drawn, the next frame took that for
    // a change of size above and put the list back, so it never scrolled.
    chat.anchor = anchor.map(|(key, top)| (key, top - out.state.offset.y));
    chat.offset = out.state.offset.y;
    chat.view_h = out.inner_rect.height();
    chat.content_h = out.content_size.y;
    // Web: "Jump to latest" once more than 100 px above the end (with more
    // than 5 messages), bottom right of the list.
    let below = out.content_size.y - out.state.offset.y - out.inner_rect.height();
    if below > 100.0 && messages.len() > 5 {
        jump_to_latest(app, ui, list_rect);
    }
}

/// How far above and below the screen rows are still drawn.
const OVERSCAN: f32 = 600.0;

/// One row of the message list.
struct Row {
    /// Stable across frames: what its measured height is kept under.
    key: String,
    kind: RowKind,
}

enum RowKind {
    /// Older messages loading, or the channel's introduction.
    Top,
    Day(String),
    Unread,
    Msg { index: usize, grouped: bool },
}

/// The message list's layout between frames (`message_list`).
#[derive(Default)]
pub struct ChatListState {
    key: String,
    width: f32,
    /// Measured height of every row drawn so far.
    heights: HashMap<String, f32>,
    /// The row at the top of the screen and its distance from it, last frame.
    anchor: Option<(String, f32)>,
    offset: f32,
    view_h: f32,
    content_h: f32,
}

/// A row's height before it was ever drawn. Close is enough: once drawn it is measured, and the
/// list keeps what is on screen in place while the guesses above it turn into measurements.
fn estimate(row: &Row, messages: &[Message], width: f32, has_more: bool) -> f32 {
    match &row.kind {
        RowKind::Top => {
            if has_more {
                36.0
            } else {
                150.0
            }
        }
        RowKind::Day(_) => 40.0,
        RowKind::Unread => 22.0,
        RowKind::Msg { index, grouped } => {
            let msg = &messages[*index];
            if msg.kind == "system" || msg.kind == "welcome" {
                return 52.0;
            }
            if dissonance_core::group_dm::is_line(&msg.kind) || msg.kind == "call" {
                return 28.0;
            }
            // Text: about 7.5 px a character at 14 px, 23 px a line (`LEADING_TEXT`), in the column beside the avatar.
            let column = (width - 27.0 - 48.0 - 44.0).max(120.0);
            let chars = msg.content.chars().count() as f32;
            let lines = if msg.content.is_empty() { 0.0 } else { (chars * 7.5 / column).ceil().max(1.0) + msg.content.matches('\n').count() as f32 };
            let mut h = if *grouped { 1.0 + 1.0 } else { 12.0 + 1.0 + 22.0 };
            h += lines * 23.0;
            if !*grouped && msg.reply_to_id.is_some() {
                h += 22.0;
            }
            for a in &msg.attachments {
                h += 4.0;
                h += match (a.width, a.height) {
                    (Some(w), Some(hh)) if w > 0 && hh > 0 && is_image(a) => {
                        let s = (512.0_f32.min(column) / w as f32).min(380.0 / hh as f32).min(1.0);
                        hh as f32 * s
                    }
                    // Until it arrives: the placeholder of `media_room` (384 wide, 16:9).
                    _ if is_image(a) => 220.0,
                    _ if is_media(a, "video/") => 290.0,
                    _ => 64.0,
                };
            }
            if !msg.embeds.is_empty() {
                h += 130.0 * msg.embeds.len() as f32;
            }
            if !msg.reactions.is_empty() {
                h += 28.0;
            }
            h.max(if *grouped { 25.0 } else { 57.0 })
        }
    }
}

/// The floating pill (web `bg-[#5865f2] rounded-full px-3 py-1.5 text-xs`).
fn jump_to_latest(app: &mut DissonanceApp, ui: &mut Ui, list: Rect) {
    let label = ui.painter().layout_no_wrap(t("chat.jumpLatest").to_string(), theme::strong_font(12.0), Color32::WHITE);
    let size = Vec2::new(12.0 + label.size().x + 6.0 + 14.0 + 12.0, 28.0);
    let rect = Rect::from_min_size(egui::pos2(list.right() - 20.0 - size.x, list.bottom() - 12.0 - size.y), size);
    egui::Area::new(egui::Id::new("jump_to_latest"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(ui.ctx(), |ui| {
            let (r, resp) = ui.allocate_exact_size(size, Sense::click());
            let fill = if resp.hovered() { crate::theme::pal().accent_hover } else { crate::theme::pal().accent };
            ui.painter().add(egui::Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(90) }.as_shape(r, crate::theme::cr(14)));
            ui.painter().rect_filled(r, crate::theme::cr(14), fill);
            let label_h = label.size().y;
            ui.painter().galley(egui::pos2(r.left() + 12.0, r.center().y - label_h / 2.0), label, Color32::WHITE);
            ui.painter().text(egui::pos2(r.right() - 12.0 - 7.0, r.center().y), Align2::CENTER_CENTER, icons::CHEVRON_DOWN, FontId::proportional(14.0), Color32::WHITE);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                app.scroll_to_latest = true;
            }
        });
}

/// Top of a channel's history: what this place is.
fn channel_intro(app: &DissonanceApp, ui: &mut Ui, key: &str) {
    let p = theme::pal();
    Frame::NONE.inner_margin(Margin { left: 16, right: 16, top: 24, bottom: 8 }).show(ui, |ui| {
        let (icon, title, sub) = if let Some(id) = key.strip_prefix("channel:") {
            // An open thread is a channel the list doesn't hold: it has its own name.
            let thread = app.store.thread_panel().filter(|t| t.id == id).map(|t| t.name);
            let name = thread.or_else(|| app.store.channel_title(id)).unwrap_or_default();
            let name = name.trim_start_matches('#').trim().to_string();
            // Where the server's plan hides older messages, this is not the channel's start.
            let sub = if app.store.older_hidden(key) { t("chat.olderHidden").to_string() } else { tf("chat.channelStart", &[("channel", &name)]) };
            (icons::HASH, tf("chat.welcomeChannel", &[("channel", &name)]), sub)
        } else {
            let who = key
                .strip_prefix("dm:")
                .and_then(|id| app.store.dms().into_iter().find(|c| c.id == id))
                .map(|c| super::group_dm::title(app, &c))
                .unwrap_or_default();
            (icons::MESSAGE_CIRCLE, who.clone(), tf("chat.dmStart", &[("name", &who)]))
        };
        let (r, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 32.0, p.surface);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(32.0), p.text);
        ui.add_space(8.0);
        super::markdown::wrapped(ui, &title, theme::strong_font(26.0), p.text);
        ui.add_space(2.0);
        super::markdown::wrapped(ui, &sub, FontId::proportional(14.0), p.text_muted);
    });
}

/// Decides, once per conversation visit, where the "NEW" divider sits. The
/// anchor is the join reply's `last_read_message_id`, which the backend sends
/// fresh on every (re)join, and the decision is frozen so messages arriving
/// while you watch don't sprout a divider mid-read.
fn sync_unread_divider(app: &mut DissonanceApp, key: &str, messages: &[Message]) {
    if app.divider_key.as_deref() != Some(key) {
        app.divider_key = Some(key.to_string());
        app.unread_divider = None;
        app.divider_decided = false;
    }
    if app.divider_decided || messages.is_empty() {
        return;
    }
    let Some(last_read) = app.store.last_read(key) else { return };
    app.divider_decided = true;
    app.unread_divider = match messages.iter().position(|m| m.id == last_read) {
        // Everything after the last read message is new.
        Some(i) if i + 1 < messages.len() => Some(crate::app::DividerPos::After(last_read)),
        // Already caught up.
        Some(_) => None,
        // Older than the loaded page: the whole page is new.
        None => Some(crate::app::DividerPos::Top),
    };
}

/// The red "NEW" line above the first unread message.
fn unread_divider(ui: &mut Ui) {
    let p = theme::pal();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
    let g = ui.fonts(|f| f.layout_no_wrap(t("chat.newDivider").into(), theme::strong_font(10.0), p.red));
    let pill = Rect::from_center_size(egui::pos2(rect.right() - 16.0 - g.size().x / 2.0 - 8.0, rect.center().y), g.size() + Vec2::new(16.0, 4.0));
    ui.painter().hline((rect.left() + 16.0)..=(pill.left() - 6.0), rect.center().y, Stroke::new(1.0_f32, p.red.gamma_multiply(0.8)));
    ui.painter().rect_filled(pill, crate::theme::cr(8), p.red.gamma_multiply(0.15));
    ui.painter().galley(pill.center() - g.size() / 2.0, g, p.red);
}

fn day_divider(ui: &mut Ui, label: &str) {
    let p = theme::pal();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
    let g = ui.fonts(|f| f.layout_no_wrap(label.to_string(), theme::strong_font(11.0), p.text_faint));
    let pill = Rect::from_center_size(rect.center(), g.size() + Vec2::new(16.0, 0.0));
    let line = Stroke::new(1.0_f32, p.line);
    ui.painter().hline((rect.left() + 16.0)..=pill.left(), rect.center().y, line);
    ui.painter().hline(pill.right()..=(rect.right() - 16.0), rect.center().y, line);
    ui.painter().galley(pill.center() - g.size() / 2.0, g, p.text_faint);
}

/// A line about a group DM (web `data-testid="group-line"`): centered, 12 px,
/// faint, the people glyph before it and the time after. Not a message to
/// answer or edit.
fn group_line(ui: &mut Ui, msg: &Message) {
    let p = theme::pal();
    // A line about an encrypted conversation's devices has the lock; one about a device
    // that should not have been there, the alert shield.
    let glyph = match msg.kind.as_str() {
        "e2ee_suspicious" | "e2ee_verification_changed" | "e2ee_account_key_changed" => icons::SHIELD_ALERT,
        kind if dissonance_core::e2ee::glue::is_line(kind) => icons::LOCK,
        _ => icons::USERS,
    };
    let text = format!("{glyph}  {}", dissonance_core::group_dm::line_text(msg));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
    let time = ui.painter().layout_no_wrap(super::time_label(&msg.inserted_at), FontId::proportional(11.0), p.text_faint.gamma_multiply(0.7));
    let line = widgets::elided(ui, &text, FontId::proportional(12.0), p.text_faint, (rect.width() - time.size().x - 40.0).max(40.0));
    let total = line.size().x + 8.0 + time.size().x;
    let x = rect.center().x - total / 2.0;
    let (line_w, line_h) = (line.size().x, line.size().y);
    ui.painter().galley(egui::pos2(x, rect.center().y - line_h / 2.0), line, p.text_faint);
    ui.painter().galley(egui::pos2(x + line_w + 8.0, rect.center().y - time.size().y / 2.0), time, p.text_faint);
}

/// What a call between two friends left (web `data-testid="call-line"`): like a group line,
/// with the phone (red when missed, a camera for a video call) before it.
fn call_line(ui: &mut Ui, msg: &Message, me: &str) {
    let p = theme::pal();
    let missed = msg.meta.get("missed").and_then(|v| v.as_bool()).unwrap_or(false);
    let video = msg.meta.get("video").and_then(|v| v.as_bool()).unwrap_or(false);
    let (icon, icon_color) = if missed { (icons::PHONE_MISSED, p.red) } else if video { (icons::VIDEO, p.green) } else { (icons::PHONE, p.green) };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
    let glyph = ui.painter().layout_no_wrap(icon.to_string(), FontId::proportional(13.0), icon_color);
    let time = ui.painter().layout_no_wrap(super::time_label(&msg.inserted_at), FontId::proportional(11.0), p.text_faint.gamma_multiply(0.7));
    let text = dissonance_core::dm_call::line_text(msg, me);
    let line = widgets::elided(ui, &text, FontId::proportional(12.0), p.text_faint, (rect.width() - time.size().x - 60.0).max(40.0));
    let total = glyph.size().x + 6.0 + line.size().x + 8.0 + time.size().x;
    let mut x = rect.center().x - total / 2.0;
    let cy = rect.center().y;
    let (gw, lw) = (glyph.size().x, line.size().x);
    ui.painter().galley(egui::pos2(x, cy - glyph.size().y / 2.0), glyph, icon_color);
    x += gw + 6.0;
    ui.painter().galley(egui::pos2(x, cy - line.size().y / 2.0), line, p.text_faint);
    x += lw + 8.0;
    ui.painter().galley(egui::pos2(x, cy - time.size().y / 2.0), time, p.text_faint);
}

fn system_row(ui: &mut Ui, msg: &Message) {
    let p = theme::pal();
    Frame::NONE.outer_margin(Margin::symmetric(16, 4)).show(ui, |ui| {
        Frame::NONE
            .fill(p.accent.gamma_multiply(0.08))
            .stroke(Stroke::new(1.0_f32, p.accent.gamma_multiply(0.3)))
            .corner_radius(crate::theme::cr(8))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let text = if msg.kind == "welcome" { welcome_text(&msg.content) } else { msg.content.clone() };
                    // The wave as part of the line: drawn as the emoji's
                    // picture (not the font's outline glyph) on the text's row.
                    let para = markdown::inline(&format!("👋  {text}"), 14.0, p.text);
                    ui.allocate_ui(egui::vec2(ui.available_width() - 90.0, 0.0), |ui| markdown::paint_inline(ui, para));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(super::time_label(&msg.inserted_at)).size(11.0).color(p.text_faint));
                    });
                });
            });
    });
}

/// The server stores the welcome greeting in Portuguese, always as
/// "Bem-vindo(a) a {server}, @{name}! Fique à vontade 🎉": shown in the
/// reader's language instead (anything else as it is).
fn welcome_text(content: &str) -> String {
    let parsed = content
        .strip_prefix("Bem-vindo(a) a ")
        .and_then(|rest| rest.strip_suffix("! Fique à vontade 🎉"))
        .and_then(|rest| rest.rsplit_once(", @"));
    match parsed {
        Some((server, name)) => tf("serverSettings.welcome.message", &[("server", server), ("user", &format!("@{name}"))]),
        None => content.to_string(),
    }
}

#[derive(Clone, Copy)]
struct RowCtx {
    grouped: bool,
    mine: bool,
    mention: bool,
    name_color: Option<Color32>,
    show_tools: bool,
}

/// One message. Returns its rect and (if shown) the toolbar's rect.
/// A message from someone I blocked (web: "⃠ Mensagem bloqueada — Mostrar").
fn blocked_row(app: &mut DissonanceApp, ui: &mut Ui, msg: &Message) -> Rect {
    let p = theme::pal();
    Frame::NONE
        .inner_margin(Margin { left: 27, right: 48, top: 4, bottom: 4 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let (g, _) = ui.allocate_exact_size(Vec2::new(40.0, 20.0), Sense::hover());
                ui.painter().text(g.center(), Align2::CENTER_CENTER, icons::BAN, FontId::proportional(14.0), p.text_faint);
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(RichText::new(t("chat.blockedMessage")).size(14.0).color(p.text_faint));
                ui.label(RichText::new("—").size(14.0).color(p.text_faint));
                let show = ui.add(egui::Label::new(RichText::new(t("chat.showBlocked")).font(theme::strong_font(14.0)).color(p.link)).sense(Sense::click()));
                if show.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    app.revealed_blocked.insert(msg.id.clone());
                }
            });
        })
        .response
        .rect
}

fn message_row(
    app: &mut DissonanceApp,
    ui: &mut Ui,
    msg: &Message,
    all: &[Message],
    mut c: RowCtx,
) -> (Rect, Option<Rect>) {
    // The author's menu wants the server for its moderation entries.
    let server_id = match app.store.selection() {
        dissonance_core::store::Selection::Server(id) => Some(id),
        _ => None,
    };
    let p = theme::pal();
    if !msg.deleted && app.store.is_blocked(&msg.author_id) && !app.revealed_blocked.contains(&msg.id) {
        return (blocked_row(app, ui, msg), None);
    }
    // Opened with "Show": it says who wrote it (the lines around it are collapsed).
    if app.store.is_blocked(&msg.author_id) {
        c.grouped = false;
    }
    let bg = ui.painter().add(egui::Shape::Noop);
    let top = if c.grouped { 1 } else { 12 };
    let resp = ui
        .scope_builder(UiBuilder::new().sense(Sense::click()), |ui| {
            // Web: 60% while sending, 40% once it failed.
            if msg.pending {
                ui.multiply_opacity(0.6);
            } else if msg.failed {
                ui.multiply_opacity(0.4);
            }
            // 27 px: the 40 px avatar's centre sits over the composer's + key.
            Frame::NONE.inner_margin(Margin { left: 27, right: 48, top, bottom: 1 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if !c.grouped {
                    if let Some(reply_id) = &msg.reply_to_id {
                        // Web: a click goes to the original and flashes it.
                        if reply_line(app, ui, reply_id, all) {
                            app.highlight_msg = Some((reply_id.clone(), Instant::now()));
                            app.highlight_scroll_pending = true;
                        }
                    }
                }
                ui.horizontal_top(|ui| {
                    // 40px gutter: avatar (web `mt-0.5`: 2 px down), or the time on
                    // hover for grouped lines, in the middle of their first line.
                    let (gutter, gutter_resp) = ui.allocate_exact_size(
                        Vec2::new(40.0, if c.grouped { 14.0 * 1.625 } else { 42.0 }),
                        if c.grouped { Sense::hover() } else { Sense::click() },
                    );
                    if c.grouped {
                        if c.show_tools {
                            if let Some(t) = super::parse_time(&msg.inserted_at) {
                                ui.painter().text(
                                    gutter.center(),
                                    Align2::CENTER_CENTER,
                                    t.format("%H:%M").to_string(),
                                    FontId::proportional(10.0),
                                    p.text_faint,
                                );
                            }
                        }
                    } else {
                        let url = media_url(app, msg.author_avatar.as_deref());
                        let gutter = Rect::from_min_size(gutter.min + Vec2::new(0.0, 2.0), Vec2::splat(40.0));
                        Avatar::new(&msg.author_name, &msg.author_id, 40.0).url(url).square().paint_at(ui, gutter);
                        let gutter_resp = gutter_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        if gutter_resp.clicked() {
                            app.open_profile(&msg.author_id);
                        }
                        gutter_resp.context_menu(|ui| {
                            super::person_menu::show(app, ui, &msg.author_id, &msg.author_name, server_id.as_deref());
                        });
                    }
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if !c.grouped {
                            ui.horizontal(|ui| {
                                // Web: a 20 px line (`text-sm`), 2 px above the text.
                                ui.set_min_height(20.0);
                                // Fantasy: names in gold and in its serif (a role's color still wins).
                                let color = c.name_color.unwrap_or(if p.fantasy { p.text_brand } else if c.mine { p.accent } else { p.text });
                                let name = egui::Label::new(RichText::new(markdown::shown_name(&msg.author_name)).font(theme::title_font(14.0)).color(color))
                                    .sense(Sense::click());
                                let name = ui.add(name).on_hover_cursor(egui::CursorIcon::PointingHand);
                                if name.clicked() {
                                    app.open_profile(&msg.author_id);
                                }
                                name.context_menu(|ui| {
                                    super::person_menu::show(app, ui, &msg.author_id, &msg.author_name, server_id.as_deref());
                                });
                                // Someone of another instance (docs/federation.md 7.4): where they come from, as the web shows it.
                                if let Some(home) = msg.author_home.as_deref() {
                                    ui.label(RichText::new(format!("@{home}")).font(theme::strong_font(11.0)).color(p.text_faint))
                                        .tip(tf("chat.authorHome", &[("domain", home)]));
                                }
                                ui.label(RichText::new(super::time_label(&msg.inserted_at)).size(11.0).color(p.text_faint));
                                // Web: "(edited)" in the header, 10 px.
                                if msg.edited_at.is_some() && !msg.deleted {
                                    ui.label(RichText::new(t("common.edited")).size(10.0).color(p.text_faint));
                                }
                                if msg.pinned {
                                    pinned_tag(ui);
                                }
                                if msg.failed {
                                    failed_note(app, ui, msg);
                                }
                            });
                        } else if msg.pinned {
                            pinned_tag(ui);
                        }
                        if app.editing.as_deref() == Some(msg.id.as_str()) && !msg.deleted {
                            edit_box(app, ui, msg);
                        } else {
                            body(app, ui, msg, c.mine, c.grouped);
                        }
                        attachments(app, ui, msg);
                        reactions(app, ui, msg);
                        if c.grouped && msg.failed {
                            ui.horizontal(|ui| failed_note(app, ui, msg));
                        }
                    });
                });
            });
        })
        .response;
    let rect = resp.rect;

    // Flash (and scroll to) a message we jumped to from search.
    let mut flash = app.highlight_msg.as_ref().filter(|(id, _)| *id == msg.id).map(|(_, t)| t.elapsed());
    if flash.is_some() && app.highlight_scroll_pending {
        // First frame the target actually renders (a cross-channel jump needs
        // a fetch first): start the scroll-and-flash clock now.
        app.highlight_scroll_pending = false;
        app.highlight_msg = Some((msg.id.clone(), std::time::Instant::now()));
        flash = Some(Duration::ZERO);
    }
    if flash.is_some_and(|age| age < Duration::from_millis(400)) {
        resp.scroll_to_me(Some(Align::Center));
    }
    let fill = if flash.is_some_and(|age| age < Duration::from_secs(2)) {
        ui.ctx().request_repaint();
        p.accent.gamma_multiply(0.25)
    } else if c.mention {
        p.accent.gamma_multiply(if c.show_tools { 0.14 } else { 0.08 })
    } else if c.show_tools {
        // Web `hover:bg-[#2B2D33]/40`, rounded-md.
        p.surface.gamma_multiply(0.4)
    } else if let (true, Some(mine)) = (c.mine, p.el_mine) {
        // My messages: the theme's own color for them (none unless it sets one).
        mine
    } else {
        Color32::TRANSPARENT
    };
    let radius = if c.mention { CornerRadius::ZERO } else { crate::theme::cr(6) };
    ui.painter().set(bg, egui::Shape::rect_filled(rect, radius, fill));
    // Web: `ring-2 ring-[#7667F5]` around a message jumped to.
    if flash.is_some_and(|age| age < Duration::from_secs(2)) {
        ui.painter().rect_stroke(rect.shrink(1.0), crate::theme::cr(6), Stroke::new(2.0_f32, p.accent), egui::StrokeKind::Inside);
    }
    if c.mention {
        let bar = Rect::from_min_size(rect.min, Vec2::new(2.0, rect.height()));
        ui.painter().rect_filled(bar, CornerRadius::ZERO, p.accent);
    }

    // Not on the server yet (or never): no actions.
    if !msg.is_local() {
        resp.context_menu(|ui| menu_items(app, ui, msg, c.mine));
    }

    let tools = (c.show_tools && !msg.deleted && !msg.is_local()).then(|| toolbar(app, ui, msg, rect, c.mine));
    (rect, tools)
}

/// "Failed to send", and a key that takes the message away: it never reached the server, so it
/// has no menu or toolbar, and only this list has it.
fn failed_note(app: &mut DissonanceApp, ui: &mut Ui, msg: &Message) {
    let p = theme::pal();
    ui.label(RichText::new(t("chat.sendFailed")).size(12.0).color(p.red));
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, crate::theme::cr(4), p.red.gamma_multiply(0.15));
    }
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, icons::TRASH_2, egui::FontId::proportional(12.0), p.red);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("chat.deleteMessage")).clicked() {
        let thread = app.store.thread_key().filter(|k| app.store.messages(k).iter().any(|m| m.id == msg.id));
        if let Some(key) = thread.or_else(|| app.store.active_topic_key()) {
            app.store.remove_message(&key, &msg.id);
        }
    }
}

fn pinned_tag(ui: &mut Ui) {
    let p = theme::pal();
    Frame::NONE.fill(p.yellow.gamma_multiply(0.12)).corner_radius(crate::theme::cr(4)).inner_margin(Margin::symmetric(6, 1)).show(ui, |ui| {
        ui.label(RichText::new(format!("{} {}", icons::PIN, t("chat.pinned"))).size(10.0).color(p.yellow));
    });
}

/// The line above a reply: who and what it answers. True when clicked.
fn reply_line(app: &DissonanceApp, ui: &mut Ui, reply_id: &str, all: &[Message]) -> bool {
    let p = theme::pal();
    let line = ui.horizontal(|ui| {
        // Web: `pl-7`, then a 13 px CornerUpLeft.
        ui.add_space(28.0);
        ui.label(RichText::new(icons::CORNER_UP_LEFT).size(13.0).color(p.text_faint));
        match all.iter().find(|m| m.id == reply_id) {
            Some(q) => {
                let url = media_url(app, q.author_avatar.as_deref());
                ui.add(Avatar::new(&q.author_name, &q.author_id, 16.0).url(url).square());
                ui.label(RichText::new(format!("@{}", markdown::shown_name(&q.author_name))).font(theme::strong_font(12.0)).color(p.link));
                // Only a file: say so (web `chat.attachmentTag`).
                let text = match first_line(&q.content) {
                    line if line.is_empty() && !q.attachments.is_empty() => t("chat.attachmentTag").to_string(),
                    line if line.is_empty() => format!("[{}]", t("chat.message")),
                    line => line,
                };
                // Emoji as pictures (the font only has outlines, or boxes).
                let quote = super::markdown::line(ui, &text, FontId::proportional(12.0), p.text_faint, ui.available_width());
                quote.show(ui, p.text_faint);
            }
            None => {
                ui.label(RichText::new(t("chat.originalMissing")).italics().size(12.0).color(p.text_faint));
            }
        }
    });
    let found = all.iter().any(|m| m.id == reply_id);
    let resp = ui.interact(line.response.rect, ui.id().with(("reply_line", reply_id)), if found { Sense::click() } else { Sense::hover() });
    found && resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("chat.goToReply")).clicked()
}

/// What the delete dialog shows of a message (web: its text, or a tag).
fn delete_preview(msg: &Message) -> String {
    if msg.content.contains("[POLL:") {
        t("chat.pollTag").to_string()
    } else if !msg.content.trim().is_empty() {
        msg.content.clone()
    } else if !msg.attachments.is_empty() {
        t("chat.attachmentTag").to_string()
    } else {
        format!("[{}]", t("chat.message"))
    }
}

/// "Delete message" (web `MessageItem` dialog): the question, up to three
/// lines of the message, Cancel and a red Delete.
pub fn delete_dialog(app: &mut DissonanceApp, ctx: &egui::Context) {
    let Some((id, preview)) = app.delete_msg.clone() else { return };
    let p = theme::pal();
    let mut done = false;
    let m = egui::Modal::new(egui::Id::new("delete_message"))
        .frame(Frame::NONE.fill(p.surface).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(crate::theme::cr(16)).inner_margin(Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(408.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new(t("chat.deleteMessage")).font(theme::strong_font(16.0)).color(p.text));
            ui.add_space(8.0);
            ui.add(egui::Label::new(RichText::new(t("chat.deleteConfirm")).size(12.0).color(p.text_muted)).wrap_mode(egui::TextWrapMode::Wrap));
            ui.add_space(12.0);
            Frame::NONE
                .fill(p.main_bg)
                .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.5)))
                .corner_radius(crate::theme::cr(12))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // line-clamp-3
                    let mut job = egui::text::LayoutJob::simple(preview.clone(), FontId::proportional(12.0), p.text_faint, ui.available_width());
                    job.wrap.max_rows = 3;
                    ui.label(job);
                });
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let delete = egui::Button::new(RichText::new(t("chat.delete")).font(theme::strong_font(12.0)).color(Color32::WHITE))
                        .fill(p.red)
                        .stroke(Stroke::NONE)
                        .corner_radius(crate::theme::cr(12))
                        .min_size(Vec2::new(0.0, 32.0));
                    if ui.add(delete).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        app.send_msg_cmd(&id, Cmd::DeleteMessage { msg_id: id.clone() });
                        done = true;
                    }
                    let cancel = egui::Button::new(RichText::new(t("common.cancel")).font(theme::strong_font(12.0)).color(p.text_muted))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(crate::theme::cr(12))
                        .min_size(Vec2::new(0.0, 32.0));
                    if ui.add(cancel).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        done = true;
                    }
                });
            });
        });
    if done || m.should_close() {
        app.delete_msg = None;
    }
}

pub fn first_line(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or("");
    if line.chars().count() > 80 {
        format!("{}…", line.chars().take(80).collect::<String>())
    } else {
        line.to_string()
    }
}

fn body(app: &mut DissonanceApp, ui: &mut Ui, msg: &Message, mine: bool, grouped: bool) {
    if msg.deleted {
        ui.label(RichText::new(t("chat.deleted")).italics().color(theme::text_faint()));
        return;
    }
    if msg.content.is_empty() {
        return;
    }
    // An encrypted message this device has no text for: what happened, as a note.
    if msg.undecrypted {
        ui.label(RichText::new(format!("{}  {}", icons::LOCK, msg.content)).italics().color(theme::text_faint()));
        return;
    }
    if let Some((poll_id, title)) = dissonance_core::models::poll_tag(&msg.content) {
        super::polls::card(app, ui, poll_id, title);
        return;
    }
    // A sticker is the whole message: shown big, on its own.
    if let Some(id) = super::stickers::sticker_of(&msg.content) {
        super::stickers::message(app, ui, id);
        return;
    }
    // Grouped lines have no header: their "(edited)" follows the text.
    let base = app.store.base_url();
    let images = markdown::Images { links: Some(&msg.images), base: base.as_deref() };
    let shown = markdown::show(ui, &msg.content, (grouped && msg.edited_at.is_some()).then_some(t("common.edited")), images);
    if let Some(text) = shown.text.filter(|_| !msg.is_local()) {
        // The text takes right-clicks from the row (it's selectable).
        text.context_menu(|ui| menu_items(app, ui, msg, mine));
    }
    // A linked GIF or picture opens in the viewer, like an attachment (the
    // link above it still opens the browser).
    if let Some(url) = shown.open_image {
        let name = url.split(['?', '#']).next().and_then(|u| u.rsplit('/').next()).unwrap_or("image").to_string();
        super::image_viewer::open(app, url, name);
    }
    // Link previews (the server builds them after the message is saved).
    if !msg.embeds.is_empty() {
        link_embeds(app, ui, msg, mine);
    }
    // The thread started from this message.
    if let Some(th) = msg.thread.as_ref().filter(|_| super::thread::threadable(app, msg)) {
        super::thread::chip(app, ui, th);
    }
}

/// The cards of a message's links (web `LinkEmbeds`): site, linked title,
/// description (3 lines), image through the server's route; YouTube with a
/// play mark; the author's ✕ removes them.
fn link_embeds(app: &mut DissonanceApp, ui: &mut Ui, msg: &Message, mine: bool) {
    let p = theme::pal();
    for e in &msg.embeds {
        ui.add_space(6.0);
        let card = Frame::NONE
            .fill(p.panel_bg)
            .stroke(Stroke::new(1.0_f32, theme::line()))
            .corner_radius(crate::theme::cr(6))
            .inner_margin(Margin { left: 16, right: 12, top: 10, bottom: 12 })
            .show(ui, |ui| {
                ui.set_max_width(432.0_f32.min(ui.available_width()) - 28.0);
                if let Some(site) = &e.site_name {
                    ui.label(RichText::new(site).size(12.0).color(p.text_faint));
                }
                if let Some(title) = &e.title {
                    let r = ui.add(egui::Label::new(RichText::new(title).font(theme::strong_font(15.0)).color(p.link)).sense(Sense::click()).wrap());
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).tip(&e.url).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(&e.url));
                    }
                }
                if let Some(desc) = &e.description {
                    ui.add_space(2.0);
                    let job = egui::text::LayoutJob::simple(desc.clone(), FontId::proportional(13.0), p.text, ui.available_width());
                    let mut job = job;
                    job.wrap.max_rows = 3;
                    ui.label(job);
                }
                if let Some(src) = &e.image {
                    ui.add_space(8.0);
                    let url = super::media_url(app, Some(src)).unwrap_or_default();
                    let img = egui::Image::new(url.as_str())
                        .fit_to_original_size(1.0)
                        .max_size(egui::vec2(ui.available_width(), 300.0))
                        .corner_radius(crate::theme::cr(6))
                        .sense(Sense::click());
                    let room = super::media_room(ui);
                    let r = super::image_or_skeleton(ui, img, room, 6);
                    if is_video(&e.url) {
                        // A play mark over the thumbnail (web: a 48 px dark circle).
                        let c = r.rect.center();
                        ui.painter().circle_filled(c, 24.0, Color32::from_black_alpha(180));
                        ui.painter().text(c + Vec2::new(2.0, 0.0), Align2::CENTER_CENTER, icons::PLAY, FontId::proportional(22.0), Color32::WHITE);
                    }
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(&e.url));
                    }
                }
            });
        let rect = card.response.rect;
        // The 4 px bar on the left (web `bg-border`).
        let bar = Rect::from_min_max(rect.min, egui::pos2(rect.left() + 4.0, rect.bottom()));
        ui.painter().rect_filled(bar, CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 }, p.border);
        // The author's ✕ on hover: an interaction on its own rect (no layout), so the
        // card's laid-out content can't swallow the click.
        if mine && !msg.is_local() {
            let x = Rect::from_center_size(egui::pos2(rect.right() - 16.0, rect.top() + 16.0), Vec2::splat(24.0));
            let resp = ui.interact(x, ui.id().with(("embed_remove", &msg.id, &e.url)), Sense::click());
            if ui.rect_contains_pointer(rect) || resp.hovered() {
                if resp.hovered() {
                    ui.painter().rect_filled(x, crate::theme::cr(4), p.surface);
                }
                ui.painter().text(x.center(), Align2::CENTER_CENTER, icons::X, FontId::proportional(14.0), if resp.hovered() { p.text } else { p.text_muted });
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("chat.removeEmbeds")).clicked() {
                let _ = app.cmd_tx.send(Cmd::SuppressEmbeds { msg_id: msg.id.clone() });
            }
        }
    }
}

/// "Disponível até hoje / amanhã / <data> às 21:04" (web `clipUntil`).
fn clip_until(at: chrono::DateTime<chrono::Local>) -> String {
    let now = chrono::Local::now();
    let time = at.format("%H:%M").to_string();
    match (at.date_naive() - now.date_naive()).num_days() {
        0 => tf("chat.clipUntilToday", &[("time", &time)]),
        1 => tf("chat.clipUntilTomorrow", &[("time", &time)]),
        _ => tf("chat.clipUntilDate", &[("date", &at.format("%d/%m/%Y").to_string()), ("time", &time)]),
    }
}

fn is_video(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    ["https://www.youtube.com/watch", "https://youtube.com/watch", "https://m.youtube.com/watch", "https://youtu.be/"].iter().any(|p| u.starts_with(p))
}

/// Screenshot runs: `DISSONANCE_OPEN_IMAGE=1` opens the first image drawn.
fn screenshot_opens_image() -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DONE: AtomicBool = AtomicBool::new(false);
    crate::shot::Shot::active()
        && std::env::var_os("DISSONANCE_OPEN_IMAGE").is_some()
        && !DONE.swap(true, Ordering::Relaxed)
}

fn is_image(a: &dissonance_core::models::Attachment) -> bool {
    a.content_type.as_deref().is_some_and(|t| t.starts_with("image/"))
        || a.filename.as_deref().is_some_and(markdown::is_image_url)
}

/// A file's name as people see it: a spoiler picture's without the mark.
fn shown_name(a: &dissonance_core::models::Attachment, fallback: &str) -> String {
    let name = a.filename.as_deref().unwrap_or(fallback);
    if is_image(a) { dissonance_core::spoiler_file::plain(name) } else { name }.to_string()
}

/// Which visit to the chat `key` this is: a new one when it opens, and when it comes back after
/// a frame without it (another chat or page filled the screen). A spoiler picture that was shown
/// is shown only for the visit, like the web, which forgets it when the list goes away.
fn chat_visit(ctx: &egui::Context, key: &str) -> u64 {
    let id = egui::Id::new(("chat_visit", key));
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let (last, visit) = d.get_temp::<(u64, u64)>(id).unwrap_or_default();
        let visit = if visit == 0 || pass > last + 1 { visit + 1 } else { visit };
        d.insert_temp(id, (pass, visit));
        visit
    })
}

fn is_spoiler_image(a: &dissonance_core::models::Attachment) -> bool {
    is_image(a) && a.filename.as_deref().is_some_and(dissonance_core::spoiler_file::is_spoiler)
}

/// Where "this spoiler picture is shown" is kept, for this visit to the chat.
fn spoiler_id(ui: &Ui, a: &dissonance_core::models::Attachment) -> egui::Id {
    let visit = ui.data(|d| d.get_temp::<u64>(egui::Id::new("spoiler_visit"))).unwrap_or_default();
    // A signed link changes when it is renewed: the address without it.
    egui::Id::new(("spoiler_image", visit, a.id.as_deref(), a.url.split('?').next()))
}

/// On a spoiler picture that was shown, while the pointer is on it: a key that hides it again.
fn hide_again_key(ui: &mut Ui, a: &dissonance_core::models::Attachment, image: Rect) {
    if !is_spoiler_image(a) || !ui.rect_contains_pointer(image) {
        return;
    }
    let id = spoiler_id(ui, a);
    let rect = Rect::from_min_size(image.right_top() + Vec2::new(-32.0, 8.0), Vec2::splat(24.0));
    let resp = ui.interact(rect, id.with("hide"), Sense::click());
    let fill = Color32::from_black_alpha(if resp.hovered() { 204 } else { 153 });
    ui.painter().rect_filled(rect, crate::theme::cr(255), fill);
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, icons::EYE_OFF, egui::FontId::proportional(14.0), Color32::WHITE);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("chat.hideSpoiler")).clicked() {
        ui.data_mut(|d| d.remove::<bool>(id));
        ui.ctx().request_repaint();
    }
}

/// A picture sent as a spoiler, until it is clicked (web `SpoilerCover`): the room it takes,
/// and nothing of it. True while it covers the picture, which is not even loaded.
fn spoiler_cover(ui: &mut Ui, a: &dissonance_core::models::Attachment) -> bool {
    if !is_spoiler_image(a) {
        return false;
    }
    let id = spoiler_id(ui, a);
    if ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        return false;
    }
    let p = theme::pal();
    let room = match (a.width, a.height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => {
            let s = (512.0_f32.min(ui.available_width()) / w as f32).min(380.0 / h as f32).min(1.0);
            Vec2::new(w as f32 * s, h as f32 * s)
        }
        _ => super::media_room(ui),
    };
    let (rect, resp) = ui.allocate_exact_size(room.max(Vec2::new(96.0, 40.0)), Sense::click());
    ui.painter().rect_filled(rect, crate::theme::cr(8), if resp.hovered() { p.hover_bg } else { p.rail });
    let text = ui.painter().layout_no_wrap(format!("{}  {}", icons::EYE_OFF, t("chat.spoilerTag")), theme::strong_font(12.0), Color32::WHITE);
    let pill = Rect::from_center_size(rect.center(), text.size() + Vec2::new(24.0, 8.0));
    ui.painter().rect_filled(pill, crate::theme::cr(255), Color32::from_black_alpha(153));
    ui.painter().galley(pill.center() - text.size() / 2.0, text, Color32::WHITE);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("chat.spoiler")).clicked() {
        ui.data_mut(|d| d.insert_temp(id, true));
        ui.ctx().request_repaint();
    }
    true
}

fn attachments(app: &mut DissonanceApp, ui: &mut Ui, msg: &Message) {
    let p = theme::pal();
    let mut renew = Vec::new();
    for a in &msg.attachments {
        ui.add_space(4.0);
        if msg.is_local() && a.url.is_empty() {
            upload_card(ui, a, msg.pending);
            continue;
        }
        if spoiler_cover(ui, a) {
            continue;
        }
        // A private attachment's signed link expires (attachment_links): show the freshest one
        // known, and ask for a new one when it is about to expire or the server refused it.
        let link = app.store.attachment_link(&a.url);
        let url = media_url(app, Some(&link)).unwrap_or_else(|| link.clone());
        // A file of an encrypted message: the core downloads and decrypts it.
        if let Some(sealed) = &a.sealed {
            if attachment_links::is_private(&link) && attachment_links::expiring(&link, now_secs()) && app.store.want_fresh_link(&link) {
                renew.push(link.clone());
            }
            encrypted_attachment(app, ui, a, sealed, &url);
            continue;
        }
        if attachment_links::is_private(&link) {
            let refused = is_image(a) && ui.ctx().try_load_bytes(&url).is_err();
            if (refused || attachment_links::expiring(&link, now_secs())) && app.store.want_fresh_link(&link) {
                renew.push(link.clone());
            }
        }
        if is_image(a) {
            // A GIF behind a signed link plays too (`image_loader::playable`).
            let shown = crate::image_loader::playable(&url);
            let mut img = egui::Image::new(shown.as_ref()).corner_radius(crate::theme::cr(8)).sense(Sense::click());
            // The room it takes, also while it is still coming (the pulsing placeholder).
            let room;
            (img, room) = match (a.width, a.height) {
                // Known size: reserve the space now so the list doesn't jump.
                (Some(w), Some(h)) if w > 0 && h > 0 => {
                    let s = (512.0_f32.min(ui.available_width()) / w as f32).min(380.0 / h as f32).min(1.0);
                    let size = Vec2::new(w as f32 * s, h as f32 * s);
                    (img.fit_to_exact_size(size), size)
                }
                // From the image's own size: a bare max_size scales it to the
                // space left in the scroll view, which near the bottom of the
                // chat is a sliver (images came out emoji-sized).
                _ => (img.fit_to_original_size(1.0).max_size(Vec2::new(512.0_f32.min(ui.available_width()), 380.0)), super::media_room(ui)),
            };
            let name = shown_name(a, "image");
            let resp = super::image_or_skeleton(ui, img, room, 8).on_hover_cursor(egui::CursorIcon::ZoomIn);
            hide_again_key(ui, a, resp.rect);
            if resp.clicked() || screenshot_opens_image() {
                super::image_viewer::open(app, url, name);
            }
            continue;
        }
        // Audio and video play here (plans 9.6 and 9.12).
        if is_media(a, "audio/") {
            audio_card(app, ui, a, &url);
            continue;
        }
        // A video only when its file is named as one: the type is the sender's word, and
        // a "video" called x.bat is a file to download, not something to play.
        if is_media(a, "video/") && dissonance_core::player::video_file_name(&url).is_some() {
            // A clip of a live: kept a day on the server, then deleted.
            let expires = a.expires_at.as_deref().and_then(|e| chrono::DateTime::parse_from_rfc3339(e).ok());
            if expires.is_some_and(|e| e <= chrono::Utc::now()) {
                Frame::NONE.fill(p.surface).stroke(Stroke::new(1.0_f32, p.field)).corner_radius(crate::theme::cr(8)).inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
                    ui.label(RichText::new(format!("{}  {}", icons::CLAPPERBOARD, t("chat.clipExpired"))).size(13.0).color(p.text_muted));
                });
                continue;
            }
            super::video_player::card(app, ui, a, &url);
            if let Some(e) = expires {
                ui.label(RichText::new(format!("{}  {}", icons::CLAPPERBOARD, clip_until(e.with_timezone(&chrono::Local)))).size(12.0).color(p.text_muted));
            }
            continue;
        }
        // Web file card: p-3, `#2B2D31` with a `#1E1F22` line, the 24 px
        // FileText in a `#1E1F22` box, the name 12 px semibold in blue.
        Frame::NONE
            .fill(p.surface)
            .stroke(Stroke::new(1.0_f32, p.field))
            .corner_radius(crate::theme::cr(8))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_max_width(384.0);
                file_head(ui, a, &url, icons::FILE_TEXT);
            });
    }
    if !renew.is_empty() {
        let _ = app.cmd_tx.send(dissonance_core::Cmd::RefreshAttachmentLinks { urls: renew });
    }
}

/// A file of an end-to-end encrypted message (docs/e2ee.md §7). The core downloads it and
/// checks and decrypts it (`Cmd::OpenEncryptedFile`); it is kept in memory, never written to
/// disk unless the person saves it. A picture shows in place, from those bytes; anything
/// else is a file card whose key saves the decrypted file in the downloads folder.
fn encrypted_attachment(
    app: &mut DissonanceApp,
    ui: &mut Ui,
    a: &dissonance_core::models::Attachment,
    sealed: &dissonance_core::models::SealedFile,
    url: &str,
) {
    use dissonance_core::store::EncryptedFile;
    let p = theme::pal();
    let name = shown_name(a, "file");
    let state = app.store.encrypted_file(&sealed.sha256);
    if matches!(state, Some(EncryptedFile::Failed)) {
        Frame::NONE.fill(p.surface).stroke(Stroke::new(1.0_f32, p.field)).corner_radius(crate::theme::cr(8)).inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.set_max_width(384.0);
            ui.label(RichText::new(format!("{}  {}  ·  {}", icons::LOCK, name, t("e2ee.fileUnreadable"))).size(13.0).color(p.text_muted));
        });
        return;
    }
    if !is_image(a) {
        Frame::NONE.fill(p.surface).stroke(Stroke::new(1.0_f32, p.field)).corner_radius(crate::theme::cr(8)).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_max_width(384.0);
            if encrypted_file_head(ui, a) {
                let _ = app.cmd_tx.send(dissonance_core::Cmd::SaveEncryptedFile { url: url.to_string(), file: sealed.clone(), name: name.clone() });
            }
        });
        return;
    }

    // Its own address, with the file's extension so a GIF or WebP plays.
    let ext: String = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).filter(|e| e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric())).unwrap_or_default();
    let uri = format!("bytes://e2ee/{}.{ext}", sealed.sha256_hex());
    let room = match (a.width, a.height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => {
            let s = (512.0_f32.min(ui.available_width()) / w as f32).min(380.0 / h as f32).min(1.0);
            Vec2::new(w as f32 * s, h as f32 * s)
        }
        _ => super::media_room(ui),
    };
    let Some(EncryptedFile::Ready(bytes)) = state else {
        if state.is_none() && app.store.want_encrypted_file(&sealed.sha256) {
            let _ = app.cmd_tx.send(dissonance_core::Cmd::OpenEncryptedFile { url: url.to_string(), file: sealed.clone() });
        }
        let (rect, _) = ui.allocate_exact_size(room, Sense::hover());
        super::skeleton_rect(ui, rect, 8);
        return;
    };
    // egui forgets pictures long off screen (`image_budget`), and their bytes with them.
    if ui.ctx().try_load_bytes(&uri).is_err() {
        ui.ctx().include_bytes(uri.clone(), bytes);
    }
    let mut img = egui::Image::new(uri.clone()).corner_radius(crate::theme::cr(8)).sense(Sense::click());
    img = match (a.width, a.height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => img.fit_to_exact_size(room),
        _ => img.fit_to_original_size(1.0).max_size(Vec2::new(512.0_f32.min(ui.available_width()), 380.0)),
    };
    let resp = super::image_or_skeleton(ui, img, room, 8).on_hover_cursor(egui::CursorIcon::ZoomIn);
    hide_again_key(ui, a, resp.rect);
    if resp.clicked() {
        super::image_viewer::open(app, uri, name);
    }
}

/// The top of an encrypted file's card, like `file_head`: true when its download key was
/// clicked.
fn encrypted_file_head(ui: &mut Ui, a: &dissonance_core::models::Attachment) -> bool {
    let p = theme::pal();
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let (bx, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
        ui.painter().rect_filled(bx, crate::theme::cr(4), p.field);
        ui.painter().text(bx.center(), Align2::CENTER_CENTER, icons::FILE_TEXT, FontId::proportional(24.0), p.text_faint);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(3.0);
            let name = a.filename.clone().unwrap_or_else(|| "file".into());
            crate::widgets::cut_label(ui, egui::Label::new(RichText::new(name).font(theme::strong_font(12.0)).color(p.link)).truncate());
            if let Some(size) = a.size {
                ui.label(RichText::new(format!("{}  {}", icons::LOCK, super::human_size(size))).size(11.0).color(p.text_faint));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            clicked = ui.add(IconButton::new(icons::DOWNLOAD, t("settings.about.download")).size(30.0, 18.0)).clicked();
        });
    });
    clicked
}

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// An attachment of this kind (`audio/`, `video/`) by its type, or by the
/// extension when the type is missing.
fn is_media(a: &dissonance_core::models::Attachment, kind: &str) -> bool {
    if let Some(t) = a.content_type.as_deref() {
        return t.starts_with(kind);
    }
    let ext = a.filename.as_deref().and_then(|n| n.rsplit_once('.')).map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match kind {
        "audio/" => ["mp3", "ogg", "wav"].contains(&ext.as_str()),
        "video/" => ["mp4", "webm"].contains(&ext.as_str()),
        _ => false,
    }
}

/// The top of a file card: the 40 px box with `icon`, the name in blue and
/// the size, and the download key on the right.
fn file_head(ui: &mut Ui, a: &dissonance_core::models::Attachment, url: &str, icon: &str) {
    let p = theme::pal();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let (bx, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
        ui.painter().rect_filled(bx, crate::theme::cr(4), p.field);
        ui.painter().text(bx.center(), Align2::CENTER_CENTER, icon, FontId::proportional(24.0), p.text_faint);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(3.0);
            let name = a.filename.clone().unwrap_or_else(|| "file".into());
            crate::widgets::cut_label(ui, egui::Label::new(RichText::new(name).font(theme::strong_font(12.0)).color(p.link)).truncate());
            if let Some(size) = a.size {
                ui.label(RichText::new(super::human_size(size)).size(11.0).color(p.text_faint));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add(IconButton::new(icons::DOWNLOAD, t("settings.about.download")).size(30.0, 18.0)).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
        });
    });
}

/// An audio attachment (web `AudioPlayer`): the file card's top, then
/// play/pause (a 32 px accent circle), the clock, a bar to seek, mute and
/// the volume. One file plays at a time (`dissonance_core::player`).
fn audio_card(app: &mut DissonanceApp, ui: &mut Ui, a: &dissonance_core::models::Attachment, url: &str) {
    let p = theme::pal();
    let player = &app.store.player;
    let st = player.state().filter(|s| s.url == url);
    let playing = st.as_ref().is_some_and(|s| s.playing);
    let loading = st.as_ref().is_some_and(|s| s.loading);
    let failed = st.as_ref().is_some_and(|s| s.failed);
    let cfg = app.store.audio_config();
    let muted = media_muted(ui);
    Frame::NONE
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.field))
        .corner_radius(crate::theme::cr(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            // Web `w-full max-w-[400px]` with `p-3`.
            ui.set_width(400.0_f32.min(ui.available_width()) - 24.0);
            file_head(ui, a, url, icons::FILE_AUDIO);
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                // Play / pause.
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t(if playing { "chat.player.pause" } else { "chat.player.play" }));
                ui.painter().circle_filled(r.center(), 16.0, if resp.hovered() { p.accent_hover } else { p.accent });
                if loading {
                    ui.put(Rect::from_center_size(r.center(), Vec2::splat(16.0)), egui::Spinner::new().size(16.0).color(Color32::WHITE));
                } else {
                    // Filled, like the web's `fill-current` (the font's glyphs are outlines).
                    if playing {
                        pause_mark(ui.painter(), r.center(), 16.0, Color32::WHITE);
                    } else {
                        play_mark(ui.painter(), r.center() + Vec2::new(1.0, 0.0), 16.0, Color32::WHITE);
                    }
                }
                if resp.clicked() && !loading {
                    match &st {
                        Some(s) if !s.failed && s.playing => player.pause(),
                        Some(s) if !s.failed => player.play(),
                        _ => {
                            let chat = app.store.active_topic_key().unwrap_or_default();
                            let _ = app.cmd_tx.send(Cmd::PlayAudio { url: url.to_string(), chat });
                        }
                    }
                }
                // The clock.
                let position = st.as_ref().map_or(0.0, |s| s.position);
                let duration = st.as_ref().and_then(|s| s.duration).filter(|d| *d > 0.0);
                let mut clock = dissonance_core::player::format_time(position);
                if let Some(d) = duration {
                    clock = format!("{clock} / {}", dissonance_core::player::format_time(d));
                }
                let clock = if failed { t("chat.player.failed").to_string() } else { clock };
                ui.label(RichText::new(clock).size(11.0).color(if failed { p.red } else { p.text_faint }));
                // Seek bar, then mute and the volume on the right.
                let bar_w = (ui.available_width() - 26.0 - 64.0 - 20.0).max(40.0);
                let frac = duration.map_or(0.0, |d| (position / d) as f32);
                if let Some(f) = range_bar(ui, ("chat_audio_seek", url), bar_w, frac, duration.is_some()).tip(t("chat.player.seek")).changed_to() {
                    if let Some(d) = duration {
                        player.seek(f as f64 * d);
                    }
                }
                let icon = if muted || cfg.media_volume <= 0.0 { icons::VOLUME_X } else { icons::VOLUME_2 };
                let tip = t(if muted { "chat.player.unmute" } else { "chat.player.mute" });
                if ui.add(IconButton::new(icon, tip).size(26.0, 18.0)).clicked() {
                    toggle_media_mute(app, ui);
                }
                let shown = if muted { 0.0 } else { cfg.media_volume };
                let vol = range_bar(ui, ("chat_audio_volume", url), 64.0, shown, true).tip(t("chat.player.volume"));
                set_media_volume(app, ui, &vol);
            });
        });
    if playing || loading {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
}

/// Whether the chat's players (audio and video share it) are muted.
pub(super) fn media_muted(ui: &Ui) -> bool {
    ui.data(|d| d.get_temp::<bool>(egui::Id::new("chat_audio_muted"))).unwrap_or(false)
}

/// The mute key of a chat player.
pub(super) fn toggle_media_mute(app: &DissonanceApp, ui: &Ui) {
    let mut cfg = app.store.audio_config();
    let now_muted = !media_muted(ui);
    ui.data_mut(|d| d.insert_temp(egui::Id::new("chat_audio_muted"), now_muted));
    // Unmuting from zero brings the sound back at a usable level.
    if !now_muted && cfg.media_volume <= 0.0 {
        cfg.media_volume = 0.5;
        app.store.set_audio_config(cfg.clone());
        let _ = app.cmd_tx.send(Cmd::SetAudioConfig { config: cfg.clone() });
    }
    app.store.player.set_gain(if now_muted { 0.0 } else { cfg.media_gain() });
}

/// Applies what the volume bar of a chat player did this frame: the new
/// level at once, saved when the pointer lets go.
pub(super) fn set_media_volume(app: &DissonanceApp, ui: &Ui, vol: &RangeBar) {
    let mut cfg = app.store.audio_config();
    if let Some(v) = vol.changed_to() {
        let v = (v * 20.0).round() / 20.0; // web step 0.05
        cfg.media_volume = v;
        ui.data_mut(|d| d.insert_temp(egui::Id::new("chat_audio_muted"), v <= 0.0));
        app.store.set_audio_config(cfg.clone());
    }
    if vol.resp.drag_stopped() || vol.resp.clicked() {
        let _ = app.cmd_tx.send(Cmd::SetAudioConfig { config: cfg });
    }
}

/// Lucide `play` filled, `size` px: the polygon 6,3 → 20,12 → 6,21 of its
/// 24 px box, with the round joins of its stroke.
pub(super) fn play_mark(painter: &egui::Painter, center: egui::Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    let at = |x: f32, y: f32| center + Vec2::new((x - 12.0) * s, (y - 12.0) * s);
    let pts = vec![at(6.0, 3.0), at(20.0, 12.0), at(6.0, 21.0)];
    painter.add(egui::Shape::convex_polygon(pts.clone(), color, Stroke::NONE));
    painter.add(egui::Shape::closed_line(pts, Stroke::new(2.0 * s, color)));
}

/// Lucide `pause` filled: two 4×16 bars (x 6 and 14) of its 24 px box.
pub(super) fn pause_mark(painter: &egui::Painter, center: egui::Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    for x in [6.0, 14.0] {
        let min = center + Vec2::new((x - 12.0 - 1.0) * s, (4.0 - 12.0 - 1.0) * s);
        painter.rect_filled(Rect::from_min_size(min, Vec2::new(6.0 * s, 18.0 * s)), crate::theme::cr(2), color);
    }
}

/// What a [`range_bar`] did this frame.
pub(super) struct RangeBar {
    pub(super) resp: egui::Response,
    value: Option<f32>,
}

impl RangeBar {
    pub(super) fn tip(mut self, text: &str) -> Self {
        self.resp = self.resp.tip(text);
        self
    }
    /// The new value (0..1) when it was clicked or dragged.
    pub(super) fn changed_to(&self) -> Option<f32> {
        self.value
    }
}

/// The web's `<input type="range">` with `accent-brand`: a 4 px track, the
/// part before the 16 px thumb in the accent, the rest light.
pub(super) fn range_bar(ui: &mut Ui, id: impl std::hash::Hash, width: f32, value: f32, enabled: bool) -> RangeBar {
    let p = theme::pal();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 16.0), Sense::hover());
    let sense = if enabled { Sense::click_and_drag() } else { Sense::hover() };
    let mut resp = ui.interact(rect, ui.make_persistent_id(id), sense);
    if enabled {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    // The thumb stays inside the bar, as in the browser.
    let (left, right) = (rect.left() + 8.0, rect.right() - 8.0);
    let mut value = value.clamp(0.0, 1.0);
    let mut changed = None;
    if enabled && (resp.dragged() || resp.clicked()) {
        if let Some(pos) = resp.interact_pointer_pos() {
            value = ((pos.x - left) / (right - left).max(1.0)).clamp(0.0, 1.0);
            changed = Some(value);
        }
    }
    let y = rect.center().y;
    let x = left + (right - left) * value;
    let track = Rect::from_min_max(egui::pos2(rect.left(), y - 2.0), egui::pos2(rect.right(), y + 2.0));
    let fade = if enabled { 1.0 } else { 0.5 };
    ui.painter().rect_filled(track, crate::theme::cr(2), Color32::from_gray(0xEF).gamma_multiply(fade));
    let done = Rect::from_min_max(track.min, egui::pos2(x, track.bottom()));
    ui.painter().rect_filled(done, crate::theme::cr(2), p.accent.gamma_multiply(fade));
    ui.painter().circle_filled(egui::pos2(x, y), 8.0, p.accent.gamma_multiply(fade));
    RangeBar { resp, value: changed }
}

/// A file of a message still being sent (web `AttachmentView` uploading):
/// a 36×44 accent box with FileText, the name and size, and a bar. The
/// upload reports no progress, so the bar sweeps while it goes; a failed
/// send keeps the card without it.
fn upload_card(ui: &mut Ui, a: &dissonance_core::models::Attachment, sending: bool) {
    let p = theme::pal();
    Frame::NONE
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(crate::theme::cr(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_min_width(256.0);
            ui.set_max_width(316.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let (bx, _) = ui.allocate_exact_size(Vec2::new(36.0, 44.0), Sense::hover());
                ui.painter().rect_filled(bx, crate::theme::cr(4), p.accent.gamma_multiply(0.15));
                ui.painter().text(bx.center(), Align2::CENTER_CENTER, icons::FILE_TEXT, FontId::proportional(24.0), p.accent);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space(6.0);
                    let name = shown_name(a, "");
                    crate::widgets::cut_label(ui, egui::Label::new(RichText::new(name).font(theme::strong_font(12.0)).color(p.text)).truncate());
                    if let Some(size) = a.size {
                        ui.label(RichText::new(super::human_size(size)).size(11.0).color(p.text_faint));
                    }
                });
            });
            if sending {
                ui.add_space(12.0);
                let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
                ui.painter().rect_filled(bar, crate::theme::cr(3), p.main_bg);
                let t = (ui.input(|i| i.time) as f32 * 0.8).fract();
                let w = bar.width() * 0.3;
                let x = bar.left() - w + (bar.width() + w) * t;
                let fill = Rect::from_min_max(egui::pos2(x.max(bar.left()), bar.top()), egui::pos2((x + w).min(bar.right()), bar.bottom()));
                if fill.width() > 0.0 {
                    ui.painter().rect_filled(fill, crate::theme::cr(3), p.accent);
                }
                ui.ctx().request_repaint();
            }
        });
}

/// At most this many names in a reaction's tip; the rest are counted (web `MAX_NAMED`).
const MAX_NAMED: usize = 15;

/// The server's members for these ids (`None`: someone who left).
fn reactor_names(app: &DissonanceApp, ids: &[String]) -> Vec<Option<(String, Option<String>)>> {
    let detail = super::current_server(app);
    let members = detail.as_ref().map_or(&[][..], |d| d.members.as_slice());
    ids.iter()
        .map(|id| members.iter().find(|m| m.user_id.eq_ignore_ascii_case(id)).map(|m| (m.display_name.clone(), m.avatar_url.clone())))
        .collect()
}

/// "Ana, Bruno e Carla", or "… e mais 3" past `MAX_NAMED` (web `reactorList`,
/// which uses Intl.ListFormat: the catalog's list keys give the same words).
fn reactor_list(people: &[Option<(String, Option<String>)>]) -> String {
    let mut names: Vec<String> = people
        .iter()
        .take(MAX_NAMED)
        .map(|p| p.as_ref().map_or_else(|| t("chat.someone").to_string(), |(n, _)| n.clone()))
        .collect();
    if people.len() > MAX_NAMED {
        names.push(tf("chat.moreReactors", &[("n", &(people.len() - MAX_NAMED).to_string())]));
    }
    match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => tf("chat.listTwo", &[("a", a), ("b", b)]),
        [rest @ .., last] => tf("chat.listLast", &[("rest", &rest.join(t("chat.listSep"))), ("last", last)]),
    }
}

/// The "Reactions" dialog: one tab per emoji with its count, and the people
/// of the chosen one (web ReactionsDialog).
pub fn reactions_dialog(app: &mut DissonanceApp, ctx: &egui::Context) {
    let Some(msg_id) = app.reactions_of.clone() else { return };
    let key = app.store.active_topic_key().unwrap_or_default();
    let Some(msg) = app.store.messages(&key).iter().cloned().find(|m| m.id == msg_id).filter(|m| !m.reactions.is_empty()) else {
        app.reactions_of = None;
        return;
    };
    let p = theme::pal();
    let tab_id = egui::Id::new(("reactions_tab", &msg_id));
    let mut tab = ctx.data(|d| d.get_temp::<String>(tab_id)).filter(|e| msg.reactions.iter().any(|r| &r.emoji == e)).unwrap_or_else(|| msg.reactions[0].emoji.clone());
    let mut close = false;
    let m = egui::Modal::new(egui::Id::new("reactions_dialog"))
        .frame(Frame::NONE.fill(p.column).corner_radius(crate::theme::cr(12)).stroke(Stroke::new(1.0_f32, p.border)).inner_margin(Margin::same(16)))
        .show(ctx, |ui| {
            ui.set_width(384.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("chat.reactionsTitle")).font(theme::strong_font(16.0)).color(p.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(widgets::IconButton::new(icons::X, t("common.close")).size(28.0, 15.0)).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(8.0);
            // One tab per emoji, with its count.
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for r in &msg.reactions {
                    let on = r.emoji == tab;
                    let count = ui.painter().layout_no_wrap(r.count.to_string(), theme::strong_font(12.0), if on { p.accent } else { p.text_muted });
                    let (chip, resp) = ui.allocate_exact_size(Vec2::new(10.0 + 16.0 + 6.0 + count.size().x + 10.0, 26.0), Sense::click());
                    let fill = if on { p.accent.gamma_multiply(0.2) } else if resp.hovered() { p.hover_bg } else { p.surface };
                    ui.painter().rect_filled(chip, crate::theme::cr(6), fill);
                    super::emoji_picker::paint(ui, Rect::from_center_size(egui::pos2(chip.left() + 18.0, chip.center().y), Vec2::splat(16.0)), &r.emoji);
                    let c = count.size();
                    ui.painter().galley(egui::pos2(chip.left() + 32.0, chip.center().y - c.y / 2.0), count, p.text);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        tab = r.emoji.clone();
                    }
                }
            });
            ui.add_space(8.0);
            ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), Stroke::new(1.0_f32, theme::line()));
            ui.add_space(6.0);
            let ids = msg.reactions.iter().find(|r| r.emoji == tab).map(|r| r.user_ids.clone()).unwrap_or_default();
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for (id, person) in ids.iter().zip(reactor_names(app, &ids)) {
                    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
                    let (name, url) = person.map_or_else(|| (t("chat.someone").to_string(), None), |(n, u)| (n, u));
                    let av = Rect::from_min_size(egui::pos2(row.left() + 6.0, row.center().y - 16.0), Vec2::splat(32.0));
                    widgets::Avatar::new(&name, id, 32.0).url(super::media_url(app, url.as_deref())).paint_at(ui, av);
                    ui.painter().text(egui::pos2(av.right() + 12.0, row.center().y), Align2::LEFT_CENTER, &name, theme::strong_font(14.0), p.text);
                }
            });
        });
    ctx.data_mut(|d| d.insert_temp(tab_id, tab));
    if close || m.should_close() {
        app.reactions_of = None;
    }
}

fn reactions(app: &mut DissonanceApp, ui: &mut Ui, msg: &Message) {
    if msg.reactions.is_empty() {
        return;
    }
    let p = theme::pal();
    let me = app.store.me().map(|m| m.id);
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for r in &msg.reactions {
            let mine = me.as_ref().is_some_and(|id| r.user_ids.contains(id));
            // Web: px-2.5 py-1 rounded-md, a 16 px emoji, the count 11 px
            // (accent with an accent line when it's mine).
            let count_color = if mine { p.accent } else { p.text_muted };
            let count = ui.painter().layout_no_wrap(r.count.to_string(), theme::strong_font(11.0), count_color);
            let (chip, resp) = ui.allocate_exact_size(Vec2::new(10.0 + 16.0 + 6.0 + count.size().x + 10.0, 24.0), Sense::click());
            let fill = if mine { p.accent.gamma_multiply(0.2) } else if resp.hovered() { p.hover_bg } else { p.surface };
            let edge = if mine { p.accent } else { p.border.gamma_multiply(0.5) };
            ui.painter().rect(chip, crate::theme::cr(6), fill, Stroke::new(1.0_f32, edge), egui::StrokeKind::Inside);
            super::emoji_picker::paint(ui, Rect::from_center_size(egui::pos2(chip.left() + 10.0 + 8.0, chip.center().y), Vec2::splat(16.0)), &r.emoji);
            ui.painter().galley(egui::pos2(chip.left() + 10.0 + 16.0 + 6.0, chip.center().y - count.size().y / 2.0), count, count_color);
            // Who reacted (9.4): "Ana, Bruno e Carla reagiram com 👍". Written only while the
            // pointer is on it: every reaction on screen did it every frame.
            let resp = if resp.hovered() {
                let names = reactor_list(&reactor_names(app, &r.user_ids));
                let tip = tn("chat.reactedWith", r.user_ids.len() as i64, &[("names", &names), ("emoji", &r.emoji)]);
                resp.tip(tip)
            } else {
                resp
            };
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                app.send_msg_cmd(&msg.id, Cmd::React { msg_id: msg.id.clone(), emoji: r.emoji.clone(), added: !mine });
            }
        }
    });
}

/// Floating actions at the message's top-right corner (web: `#2B2D33`
/// with a `#3C3F48` line, rounded-lg, px-1.5 py-0.5, 16 px from the right
/// and 14 px above; 26 px keys 2 px apart, no divider).
/// Only someone else's DM message that reached the server can be reported (web `canReport`).
fn can_report(app: &DissonanceApp, msg: &Message, mine: bool) -> bool {
    !mine && !msg.deleted && !msg.is_local() && app.store.active_topic_key().is_some_and(|k| k.starts_with("dm:"))
}

fn start_report(app: &mut DissonanceApp, msg: &Message) {
    let Some(conversation_id) = app.store.active_topic_key().and_then(|k| k.strip_prefix("dm:").map(str::to_string)) else { return };
    app.report_msg = Some(crate::app::ReportDraft {
        conversation_id,
        message_id: msg.id.clone(),
        author: msg.author_name.clone(),
        preview: delete_preview(msg),
        reason: String::new(),
        sending: false,
        encrypted: msg.encrypted,
    });
}

/// Longest reason the server keeps (web `REPORT_REASON_MAX`).
const REPORT_REASON_MAX: usize = 1000;

/// "Report message" (web `ReportMessageModal`): what the team gets, the message, an optional
/// reason with its count, Cancel and a red Send.
pub fn report_dialog(app: &mut DissonanceApp, ctx: &egui::Context) {
    let Some(draft) = app.report_msg.as_mut() else { return };
    let p = theme::pal();
    let mut close = false;
    let mut send = false;
    let m = egui::Modal::new(egui::Id::new("report_message"))
        .frame(Frame::NONE.fill(p.surface).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(crate::theme::cr(16)).inner_margin(Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(408.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (b, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                ui.painter().rect_filled(b, crate::theme::cr(8), p.red.gamma_multiply(0.15));
                ui.painter().text(b.center(), Align2::CENTER_CENTER, icons::FLAG, FontId::proportional(16.0), p.red);
                ui.label(RichText::new(t("report.title")).font(theme::strong_font(16.0)).color(p.text));
            });
            ui.add_space(12.0);
            let about = tf("report.description", &[("name", &draft.author)]);
            ui.add(egui::Label::new(RichText::new(about).size(12.0).color(p.text_muted)).wrap_mode(egui::TextWrapMode::Wrap));
            ui.add_space(12.0);
            Frame::NONE
                .fill(p.main_bg)
                .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.5)))
                .corner_radius(crate::theme::cr(12))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(&draft.author).font(theme::strong_font(12.0)).color(p.text));
                    let mut job = egui::text::LayoutJob::simple(draft.preview.clone(), FontId::proportional(12.0), p.text_faint, ui.available_width());
                    job.wrap.max_rows = 3;
                    ui.label(job);
                });
            if draft.encrypted {
                ui.add_space(12.0);
                ui.add(egui::Label::new(RichText::new(t("report.encryptedNote")).size(12.0).color(p.text_muted)).wrap_mode(egui::TextWrapMode::Wrap));
            }
            ui.add_space(16.0);
            ui.label(RichText::new(t("report.reasonLabel").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
            ui.add_space(6.0);
            Frame::NONE
                .fill(p.main_bg)
                .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.5)))
                .corner_radius(crate::theme::cr(12))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut draft.reason)
                            .frame(false)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY)
                            .char_limit(REPORT_REASON_MAX)
                            .hint_text(t("report.reasonPlaceholder")),
                    );
                });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{}/{REPORT_REASON_MAX}", draft.reason.chars().count())).size(11.0).color(p.text_faint));
                });
            });
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let send_btn = egui::Button::new(RichText::new(t("report.send")).font(theme::strong_font(12.0)).color(Color32::WHITE))
                        .fill(p.red)
                        .stroke(Stroke::NONE)
                        .corner_radius(crate::theme::cr(12))
                        .min_size(Vec2::new(0.0, 32.0));
                    if ui.add_enabled(!draft.sending, send_btn).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        send = true;
                    }
                    let cancel = egui::Button::new(RichText::new(t("common.cancel")).font(theme::strong_font(12.0)).color(p.text_muted))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(crate::theme::cr(12))
                        .min_size(Vec2::new(0.0, 32.0));
                    if ui.add(cancel).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        close = true;
                    }
                });
            });
        });
    if send {
        draft.sending = true;
        // Encrypted messages: the server has no text; this app sends what it read.
        let texts = encrypted_texts(&app.store.messages(&format!("dm:{}", draft.conversation_id)), &draft.message_id);
        let _ = app.cmd_tx.send(Cmd::ReportDm {
            conversation_id: draft.conversation_id.clone(),
            message_id: draft.message_id.clone(),
            reason: draft.reason.trim().to_string(),
            texts,
        });
    } else if (close || m.should_close()) && !draft.sending {
        app.report_msg = None;
    }
}

/// The server copies the reported message and up to 49 before it; of those, the encrypted
/// ones it has no text for go as this app read them (docs/e2ee.md section 9).
fn encrypted_texts(messages: &[Message], message_id: &str) -> Vec<(String, String)> {
    let Some(at) = messages.iter().position(|m| m.id == message_id) else { return Vec::new() };
    messages[at.saturating_sub(49)..=at].iter().filter(|m| m.encrypted && !m.content.is_empty()).map(|m| (m.id.clone(), m.content.clone())).collect()
}

fn toolbar(app: &mut DissonanceApp, ui: &mut Ui, msg: &Message, row: Rect, mine: bool) -> Rect {
    const KEY: f32 = 26.0;
    const GAP: f32 = 2.0;
    let p = theme::pal();
    // DM topics support replies but not reactions.
    let is_dm = app.store.active_topic_key().is_some_and(|k| k.starts_with("dm:"));
    let report = can_report(app, msg, mine);
    let thread = super::thread::threadable(app, msg);
    let keys = if is_dm { 0 } else { QUICK.len() + 1 } + if mine { 4 } else { 2 } + usize::from(report) + usize::from(thread);
    let w = keys as f32 * KEY + (keys - 1) as f32 * GAP + 12.0 + 2.0;
    let rect = Rect::from_min_size(egui::pos2(row.right() - 16.0 - w, row.top() - 14.0), Vec2::new(w, KEY + 4.0 + 2.0));
    let rect = rect.translate(Vec2::new(0.0, (ui.clip_rect().top() + 2.0 - rect.top()).max(0.0)));
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    Frame::NONE
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(crate::theme::cr(8))
        .inner_margin(Margin::symmetric(6, 2))
        // shadow-xl (the menus' big popup shadow got clipped by the row).
        .shadow(egui::Shadow { offset: [0, 6], blur: 14, spread: 0, color: Color32::from_black_alpha(70) })
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            if !is_dm {
                for e in QUICK {
                    let tip = crate::emoji::lookup(e).map(|x| x.shortcode()).unwrap_or_default();
                    if quick_emoji(ui, e, KEY).tip(tip).clicked() {
                        let added = !msg.reactions.iter().any(|r| r.emoji == e && app.store.me().is_some_and(|m| r.user_ids.contains(&m.id)));
                        app.send_msg_cmd(&msg.id, Cmd::React { msg_id: msg.id.clone(), emoji: e.to_string(), added });
                    }
                }
                let add = tool_key(ui, icons::SMILE_PLUS, t("chat.addReaction"), p.text_faint, p.text);
                if add.clicked() {
                    app.emoji_picker = Default::default();
                    app.react_picker = Some((msg.id.clone(), add.rect.left_bottom()));
                }
            }
            if tool_key(ui, icons::REPLY, t("chat.reply"), p.text_faint, p.text).clicked() {
                start_reply(app, ui.ctx(), &msg.id);
            }
            // Threads: open its thread, or start one.
            if super::thread::threadable(app, msg) {
                let tip = t(if msg.thread.is_some() { "thread.open" } else { "thread.create" });
                if tool_key(ui, icons::MESSAGES_SQUARE, tip, p.text_faint, p.text).clicked() {
                    super::thread::act(app, msg);
                }
            }
            // Pinned: yellow `#F4B942` (web, filled).
            let (color, tip) = if msg.pinned { (p.yellow, t("chat.unpin")) } else { (p.text_faint, t("chat.pin")) };
            if can_pin(app) && tool_key(ui, icons::PIN, tip, color, if msg.pinned { p.yellow } else { p.text }).clicked() {
                let _ = app.cmd_tx.send(Cmd::PinMessage { msg_id: msg.id.clone(), pinned: !msg.pinned });
            }
            // Muted, red on hover (web `report-message`).
            if report && tool_key(ui, icons::FLAG, t("report.action"), p.text_faint, p.red).clicked() {
                start_report(app, msg);
            }
            if mine {
                if tool_key(ui, icons::PENCIL, t("common.edit"), p.text_faint, p.text).clicked() {
                    start_edit(app, ui, msg);
                }
                // Muted, red only on hover.
                if tool_key(ui, icons::TRASH_2, t("chat.delete"), p.text_faint, p.red).clicked() {
                    app.delete_msg = Some((msg.id.clone(), delete_preview(msg)));
                }
            }
        });
    rect
}

/// A toolbar key: a 14 px glyph in a 26 px square (`p-1.5`), `#3B3E47`
/// behind it on hover, `color` turning `hover` on hover.
fn tool_key(ui: &mut Ui, icon: &str, tip: &str, color: Color32, hover: Color32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    let hot = resp.hovered();
    if hot {
        ui.painter().rect_filled(r, crate::theme::cr(4), theme::pal().hover_bg);
    }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(14.0), if hot { hover } else { color });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip)
}

/// A quick-reaction key: the Twemoji image in a `size` square, hover fill.
fn quick_emoji(ui: &mut Ui, e: &str, size: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, crate::theme::cr(4), theme::pal().hover_bg);
    }
    super::emoji_picker::paint(ui, Rect::from_center_size(r.center(), Vec2::splat(size * 0.68)), e);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// "Add reaction": the full picker floating under the toolbar's key, kept
/// while the pointer moves around (the toolbar itself only shows on hover).
/// A pick reacts and closes it; Esc or a click outside closes it.
pub fn reaction_picker(app: &mut DissonanceApp, ctx: &egui::Context) {
    let Some((msg_id, anchor)) = app.react_picker.clone() else { return };
    let p = theme::pal();
    let size = Vec2::new(402.0 + 24.0, 470.0);
    let screen = ctx.screen_rect();
    let pos = egui::pos2(
        (anchor.x - size.x).clamp(screen.left() + 8.0, screen.right() - size.x - 8.0),
        (anchor.y + 6.0).min(screen.bottom() - size.y - 8.0).max(screen.top() + 8.0),
    );
    let mut picked = None;
    let area = egui::Area::new(egui::Id::new("reaction_picker")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
        Frame::NONE
            .fill(p.main_bg)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(crate::theme::cr(12))
            .inner_margin(Margin::same(12))
            .shadow(ui.visuals().popup_shadow)
            .show(ui, |ui| picked = super::emoji_picker::picker(app, ui));
    });
    let outside = ctx.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer();
    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    if let Some(e) = picked {
        let mine = app
            .store
            .messages(&app.store.active_topic_key().unwrap_or_default())
            .iter()
            .cloned()
            .chain(app.store.thread_key().map(|k| app.store.messages(&k)).unwrap_or_default().iter().cloned())
            .find(|m| m.id == msg_id)
            .is_some_and(|m| m.reactions.iter().any(|r| r.emoji == e && app.store.me().is_some_and(|me| r.user_ids.contains(&me.id))));
        app.send_msg_cmd(&msg_id, Cmd::React { msg_id: msg_id.clone(), emoji: e, added: !mine });
        if !ctx.input(|i| i.modifiers.shift) {
            app.react_picker = None;
        }
    } else if outside || escape {
        app.react_picker = None;
    }
}

fn edit_field_id(msg_id: &str) -> egui::Id {
    egui::Id::new(("edit_message", msg_id))
}

/// Edit a message where it is (web `MessageItem` editing).
fn start_edit(app: &mut DissonanceApp, ui: &Ui, msg: &Message) {
    app.editing = Some(msg.id.clone());
    app.edit_draft = msg.content.clone();
    ui.memory_mut(|m| m.request_focus(edit_field_id(&msg.id)));
}

/// Takes an Enter pressed without Shift. Shift+Enter is left for the text
/// box, where it is a new line: egui's `consume_key` ignores an extra Shift,
/// so asking it for plain Enter took Shift+Enter too.
fn consume_enter_alone(i: &mut egui::InputState) -> bool {
    let mut pressed = false;
    i.events.retain(|e| {
        let hit = matches!(e, egui::Event::Key { key: egui::Key::Enter, pressed: true, modifiers, .. }
            if !modifiers.shift && modifiers.matches_logically(egui::Modifiers::NONE));
        pressed |= hit;
        !hit
    });
    pressed
}

fn enter_alone(ui: &Ui) -> bool {
    ui.input_mut(consume_enter_alone)
}

/// Enter pressed while nothing has the keyboard and nothing is open over the chat (a
/// dialog, a menu, the picture viewer): it takes the message box. The key is left for
/// anyone else who reads it (the dialogs that take Enter are open, so never both).
fn enter_goes_to_composer(app: &DissonanceApp, ctx: &egui::Context) -> bool {
    let enter = ctx.input(|i| {
        i.events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::Enter, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none()))
    });
    enter
        && app.image_view.is_none()
        && ctx.memory(|m| {
            m.focused().is_none()
                && !m.any_popup_open()
                && m.top_modal_layer().is_none()
                // Dialogs, menus and pickers drawn as areas of their own.
                && !m.areas().visible_layer_ids().iter().any(|l| l.order == egui::Order::Foreground)
        })
        && !ctx.is_context_menu_open()
}

/// The message's text as a box to edit (web: secondary fill, a border,
/// two rows, 14 px), then "✓ Save" and "✕ Cancel". Enter saves (Shift+Enter
/// is a new line), Esc cancels.
fn edit_box(app: &mut DissonanceApp, ui: &mut Ui, msg: &Message) {
    let p = theme::pal();
    let id = edit_field_id(&msg.id);
    let focused = ui.memory(|m| m.has_focus(id));
    let (mut save, mut cancel) = (false, false);
    if focused {
        save = enter_alone(ui);
        cancel = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    }
    Frame::NONE
        .fill(p.panel_bg)
        .stroke(Stroke::new(1.0_f32, if focused { p.accent } else { p.border }))
        .corner_radius(crate::theme::cr(4))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut app.edit_draft)
                    .id(id)
                    .frame(false)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .font(FontId::proportional(14.0))
                    .text_color(p.text),
            );
        });
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let action = |ui: &mut Ui, glyph: &str, label: &str, hover: Color32| {
            let text = format!("{glyph} {label}");
            let g = ui.painter().layout_no_wrap(text.clone(), FontId::proportional(12.0), p.text_faint);
            let (r, resp) = ui.allocate_exact_size(g.size(), Sense::click());
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, text, FontId::proportional(12.0), if resp.hovered() { hover } else { p.text_faint });
            resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
        };
        save |= action(ui, icons::CHECK, t("common.save"), p.green);
        cancel |= action(ui, icons::X, t("common.cancel"), p.red);
    });
    if save {
        let text = app.edit_draft.trim().to_string();
        if !text.is_empty() && text != msg.content.trim() {
            app.send_msg_cmd(&msg.id, Cmd::EditMessage { msg_id: msg.id.clone(), content: text });
        }
        app.editing = None;
    } else if cancel {
        app.editing = None;
    }
    // Typing goes on in the message box.
    if save || cancel {
        ui.memory_mut(|m| m.request_focus(egui::Id::new(COMPOSER_ID)));
    }
}

/// My last message in the chat that can still be edited: on the server,
/// not deleted, a normal message (web `lastEditableMessage`).
fn last_editable(app: &DissonanceApp, key: &str) -> Option<Message> {
    let me = app.store.me()?.id;
    app.store.messages(key).iter().cloned().rev().find(|m| m.author_id == me && !m.deleted && !m.is_local() && m.is_plain())
}

fn menu_items(app: &mut DissonanceApp, ui: &mut Ui, msg: &Message, mine: bool) {
    ui.set_min_width(208.0);
    // DM topics support replies but not reactions.
    let is_dm = app.store.active_topic_key().is_some_and(|k| k.starts_with("dm:"));
    if !is_dm {
        ui.horizontal(|ui| {
            for e in QUICK {
                if quick_emoji(ui, e, 30.0).clicked() {
                    app.send_msg_cmd(&msg.id, Cmd::React { msg_id: msg.id.clone(), emoji: e.to_string(), added: true });
                    ui.close_menu();
                }
            }
        });
        widgets::menu_separator(ui);
    }
    if ui.add(widgets::MenuItem::new(t("chat.reply")).icon(icons::REPLY)).clicked() {
        start_reply(app, ui.ctx(), &msg.id);
        ui.close_menu();
    }
    if super::thread::threadable(app, msg) {
        let label = t(if msg.thread.is_some() { "thread.open" } else { "thread.create" });
        if ui.add(widgets::MenuItem::new(label).icon(icons::MESSAGES_SQUARE)).clicked() {
            super::thread::act(app, msg);
            ui.close_menu();
        }
    }
    // Who reacted, one tab per emoji (web ReactionsDialog).
    if !msg.reactions.is_empty() && ui.add(widgets::MenuItem::new(t("chat.reactionsTitle")).icon(icons::SMILE_PLUS)).clicked() {
        app.reactions_of = Some(msg.id.clone());
        ui.close_menu();
    }
    if can_pin(app) && ui.add(widgets::MenuItem::new(t(if msg.pinned { "chat.unpin" } else { "chat.pin" })).icon(icons::PIN)).clicked() {
        let _ = app.cmd_tx.send(Cmd::PinMessage { msg_id: msg.id.clone(), pinned: !msg.pinned });
        ui.close_menu();
    }
    if !msg.deleted {
        widgets::submenu(ui, icons::BELL_RING, t("chat.remindMe"), |ui| {
            ui.set_min_width(170.0);
            let now = chrono::Local::now();
            let tomorrow9 = (now + chrono::Duration::days(1)).date_naive().and_hms_opt(9, 0, 0).and_then(|t| t.and_local_timezone(chrono::Local).single());
            let presets: [(&str, Option<chrono::DateTime<chrono::Local>>); 4] = [
                (t("chat.remind.20m"), Some(now + chrono::Duration::minutes(20))),
                (t("chat.remind.1h"), Some(now + chrono::Duration::hours(1))),
                (t("chat.remind.3h"), Some(now + chrono::Duration::hours(3))),
                (t("chat.remind.tomorrow"), tomorrow9),
            ];
            for (label, at) in presets {
                if let Some(at) = at {
                    if ui.add(widgets::MenuItem::new(label)).clicked() {
                        let scope = if app.store.active_topic_key().is_some_and(|k| k.starts_with("dm:")) { "dm" } else { "channel" };
                        let _ = app.cmd_tx.send(Cmd::CreateReminder {
                            scope: scope.into(),
                            message_id: msg.id.clone(),
                            remind_at: at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                        });
                        ui.close_menu();
                    }
                }
            }
        });
    }
    if !msg.content.is_empty() && ui.add(widgets::MenuItem::new(t("chat.copyText")).icon(icons::COPY)).clicked() {
        ui.ctx().copy_text(msg.content.clone());
        ui.close_menu();
    }
    if mine && !msg.deleted {
        if ui.add(widgets::MenuItem::new(t("chat.editMessage")).icon(icons::PENCIL)).clicked() {
            start_edit(app, ui, msg);
            ui.close_menu();
        }
        widgets::menu_separator(ui);
        if ui.add(widgets::MenuItem::new(t("chat.deleteMessage")).icon(icons::TRASH_2).danger()).clicked() {
            app.delete_msg = Some((msg.id.clone(), delete_preview(msg)));
            ui.close_menu();
        }
    }
    if can_report(app, msg, mine) {
        widgets::menu_separator(ui);
        if ui.add(widgets::MenuItem::new(t("report.title")).icon(icons::FLAG).danger()).clicked() {
            start_report(app, msg);
            ui.close_menu();
        }
    }
    widgets::menu_separator(ui);
    if ui.add(widgets::MenuItem::new(t("chat.copyId")).icon(icons::COPY)).clicked() {
        ui.ctx().copy_text(msg.id.clone());
        ui.close_menu();
    }
}

// ---------------------------------------------------------------------------
// Typing + composer
// ---------------------------------------------------------------------------

/// "X is typing…" over the bottom edge of the list (web `TypingIndicator`):
/// a strip that fades from clear into the chat background, so the
/// messages run all the way down to the composer and nothing jumps.
pub fn typing_overlay(app: &DissonanceApp, ui: &mut Ui, key: &str) {
    let names = app.store.typing_names(key);
    let shown = ui.ctx().animate_bool_with_time(ui.id().with(("typing", key)), !names.is_empty(), 0.3);
    if shown <= 0.0 {
        return;
    }
    let p = theme::pal();
    let area = ui.max_rect();
    let strip = Rect::from_min_max(egui::pos2(area.left(), area.bottom() - 36.0), area.max);
    // Clear → background by 65% of the height, like the web's gradient.
    let bg = p.main_bg.gamma_multiply(shown);
    let mid = strip.top() + strip.height() * 0.65;
    let mut mesh = egui::Mesh::default();
    let clear = Color32::TRANSPARENT;
    for (y0, y1, c0, c1) in [(strip.top(), mid, clear, bg), (mid, strip.bottom(), bg, bg)] {
        let i = mesh.vertices.len() as u32;
        mesh.colored_vertex(egui::pos2(strip.left(), y0), c0);
        mesh.colored_vertex(egui::pos2(strip.right(), y0), c0);
        mesh.colored_vertex(egui::pos2(strip.right(), y1), c1);
        mesh.colored_vertex(egui::pos2(strip.left(), y1), c1);
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i, i + 2, i + 3);
    }
    ui.painter().add(egui::Shape::mesh(mesh));
    if names.is_empty() {
        // Fading out: keep painting until the strip is gone.
        ui.ctx().request_repaint();
        return;
    }
    let rect = Rect::from_min_max(egui::pos2(strip.left() + 16.0, strip.bottom() - 22.0), egui::pos2(strip.right() - 16.0, strip.bottom() - 4.0));
    // Three bouncing dots.
    let now = ui.input(|i| i.time) as f32;
    for i in 0..3 {
        let phase = (now * 6.0 - i as f32 * 0.9).sin().max(0.0);
        let c = egui::pos2(rect.left() + 6.0 + i as f32 * 7.0, rect.center().y - phase * 3.0);
        ui.painter().circle_filled(c, 2.0, p.text_muted.gamma_multiply(shown));
    }
    // 30 frames a second is smooth for three dots (the display's rate, up to 120, is not needed).
    crate::widgets::repaint_in(ui.ctx(), std::time::Duration::from_millis(33));
    let text = match names.as_slice() {
        [one] => tf("chat.typing.one", &[("name", one)]),
        [a, b] => tf("chat.typing.two", &[("a", a), ("b", b)]),
        _ => t("chat.typing.many").to_string(),
    };
    ui.painter().text(
        egui::pos2(rect.left() + 30.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(12.0),
        p.text_muted.gamma_multiply(shown),
    );
}

/// A 32 px key of the composer (+, poll, GIF, emoji): the voice room's
/// keys in small (web `COMPOSER_KEY`).
/// The send key (web: 32 px, rounded 9, the theme's send color with its label color).
fn send_key(ui: &mut Ui) -> egui::Response {
    let p = theme::pal();
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    let fill = if resp.hovered() { theme::shade(p.el_send, 1.1) } else { p.el_send };
    ui.painter().rect_filled(r, crate::theme::cr(9), fill);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::SEND_HORIZONTAL, FontId::proportional(16.0), p.accent_text);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("chat.send"))
}

fn composer_key(ui: &mut Ui, label: &str, font: FontId, tip: &str) -> egui::Response {
    let p = theme::pal();
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    let hot = resp.hovered();
    if p.fantasy {
        theme::metal_key(ui.painter(), r, crate::theme::cr(6), hot);
        let gold = if hot { Color32::from_rgb(0xF6, 0xDC, 0x9A) } else { Color32::from_rgb(0xE6, 0xC4, 0x7A) };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, label, font, gold);
        return resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip);
    }
    // Parchment: plain ink on the paper, a red wash on hover.
    if crate::parchment::on() {
        if hot {
            ui.painter().rect_filled(r, crate::theme::cr(6), Color32::from_rgba_unmultiplied(122, 25, 14, 26));
        }
        let c = if hot { p.text_brand } else { p.text_muted };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, label, font, c);
        return resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip);
    }
    // Frost: plain glyphs on the plank, an icy wash on hover.
    if crate::frost::on() {
        if hot {
            ui.painter().rect_filled(r, crate::theme::cr(6), Color32::from_rgba_unmultiplied(120, 190, 240, 30));
        }
        let c = if hot { Color32::WHITE } else { Color32::from_rgb(0xC9, 0xDC, 0xE9) };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, label, font, c);
        return resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip);
    }
    ui.painter().rect_filled(r, crate::theme::cr(9), if hot { p.input_bg } else { p.surface });
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, font, if hot { p.text } else { p.text_muted });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip)
}

/// Pinning in a server needs "manage messages" (the owner has it); in a DM both
/// people pin. The server refuses it otherwise, so the key isn't shown.
/// The thread panel's list: the chat's own list on the thread's key, with its
/// own "NEW" line (swapped in while it draws) and who's typing there.
pub fn thread_messages(app: &mut DissonanceApp, ui: &mut Ui, key: &str) {
    let swap = |app: &mut DissonanceApp| {
        std::mem::swap(&mut app.divider_key, &mut app.thread_divider.0);
        std::mem::swap(&mut app.divider_decided, &mut app.thread_divider.1);
        std::mem::swap(&mut app.unread_divider, &mut app.thread_divider.2);
    };
    swap(app);
    message_list(app, ui, key);
    swap(app);
    typing_overlay(app, ui, key);
}

/// "Manage messages" here (pins, and moderating threads).
pub fn can_pin_public(app: &DissonanceApp) -> bool {
    can_pin(app)
}

fn can_pin(app: &DissonanceApp) -> bool {
    super::current_server(app).is_none_or(|d| perm::has(app.store.my_permissions(&d.id), perm::DELETE_MESSAGES))
}

fn composer(app: &mut DissonanceApp, ui: &mut Ui, key: &str) {
    let p = theme::pal();
    // The box belongs to this chat: switching parks it and brings this one's.
    app.sync_draft(key);
    // Like the web: no box to type in where the server won't take the message.
    let can_send = !key.starts_with("channel:")
        || super::current_server(app).is_none_or(|d| perm::has(app.store.my_permissions(&d.id), perm::SEND_MESSAGES));
    // A DM needs a friendship: the server says so per conversation (`canSend`).
    let dm_locked = key.strip_prefix("dm:").and_then(|id| {
        app.store.dms().into_iter().find(|c| c.id == id).filter(|c| c.can_send == Some(false))
    });
    // Timed out by a moderator in this server: locked until then (web ChannelPage).
    let timed_out = if key.starts_with("channel:") {
        let me = app.store.me().map(|m| m.id).unwrap_or_default();
        super::current_server(app)
            .and_then(|d| d.members.iter().find(|m| m.user_id == me).cloned())
            .and_then(|m| dissonance_core::models::active_timeout(m.timed_out_until.as_deref()))
    } else {
        None
    };
    if let Some(end) = timed_out {
        // Unlock by itself when it ends.
        let left = (end - chrono::Utc::now()).to_std().unwrap_or_default();
        ui.ctx().request_repaint_after(left + Duration::from_millis(250));
    }
    let reason = match (&dm_locked, timed_out) {
        (Some(c), _) => tf("chat.dmNotFriends", &[("name", &c.recipient.display_name)]),
        (None, Some(end)) => tf("chat.timedOutUntil", &[("time", &super::timeout::end_label(end))]),
        (None, None) => t("chat.noPermission").to_string(),
    };
    if !can_send || dm_locked.is_some() || timed_out.is_some() {
        Frame::NONE
            .fill(p.surface.gamma_multiply(0.6))
            .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.5)))
            .corner_radius(crate::theme::cr(8))
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icons::LOCK).size(14.0).color(p.text_faint));
                    ui.label(RichText::new(reason).color(p.text_faint));
                });
            });
        return;
    }
    // Screenshots: `DISSONANCE_ATTACH=<path>|<path>` starts with those files
    // in the composer (the first time it shows, after the session began);
    // `DISSONANCE_ATTACH_TO=thread`: in the thread panel's instead.
    static SHOT_ATTACH: std::sync::Once = std::sync::Once::new();
    let chat_box = app.composer_slot == Slot::Chat;
    let attach_box = if std::env::var("DISSONANCE_ATTACH_TO").as_deref() == Ok("thread") { Slot::Thread } else { Slot::Chat };
    (app.composer_slot == attach_box && !SHOT_ATTACH.is_completed()).then(|| SHOT_ATTACH.call_once(|| {
        for path in std::env::var("DISSONANCE_ATTACH").unwrap_or_default().split('|').filter(|p| !p.is_empty()) {
            if let Ok(bytes) = std::fs::read(path) {
                let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                app.composer_cmd(Cmd::AddAttachment { content_type: guess_mime(&name), name, bytes });
            }
        }
    }));
    // Screenshots: `DISSONANCE_SEND=<ms>` sends the draft (and files) that
    // long after start, once (the pending and failed states).
    static SHOT_SEND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if let Some(ms) = std::env::var("DISSONANCE_SEND").ok().and_then(|v| v.parse::<f64>().ok()).filter(|_| chat_box) {
        if ui.input(|i| i.time) * 1000.0 >= ms && !SHOT_SEND.swap(true, std::sync::atomic::Ordering::Relaxed) {
            submit(app);
        }
        crate::widgets::repaint_in(ui.ctx(), std::time::Duration::from_millis(50));
    }
    let slot = app.composer_slot;
    let reply = app.store.pending_reply(slot);
    let uploads = app.store.pending_uploads(slot);
    // Thumbnails go once neither box has files (they are shared).
    if !app.store.has_pending_uploads(Slot::Chat) && !app.store.has_pending_uploads(Slot::Thread) && !app.upload_thumbs.is_empty() {
        app.upload_thumbs.clear();
    }
    let has_bar = reply.is_some() || !uploads.is_empty();
    let mut composer_top: Option<f32> = None;

    // Bar above the box: editing / replying / attachment.
    if has_bar {
        let bar = Frame::NONE
            .fill(p.column)
            .corner_radius(CornerRadius { nw: 18, ne: 18, sw: 0, se: 0 })
            .inner_margin(Margin::symmetric(14, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if let Some(reply_id) = &reply {
                    let (who, what) = app
                        .store
                        .messages(key)
                        .iter().cloned()
                        .find(|m| &m.id == reply_id)
                        .map(|m| {
                            let what = if m.content.trim().is_empty() { t("chat.attachment").to_string() } else { first_line(&m.content) };
                            (format!("@{}", m.author_name), what)
                        })
                        .unwrap_or_default();
                    if reply_bar_row(ui, &who, &what) {
                        app.composer_cmd(Cmd::ReplyTo { msg_id: None });
                    }
                }
                if !uploads.is_empty() {
                    upload_chips(app, ui, &uploads);
                }
            });
        composer_top = Some(bar.response.rect.top());
    }

    // The web's pill: the only rounded element of the chat.
    let radius = if has_bar { CornerRadius { nw: 0, ne: 0, sw: 18, se: 18 } } else { crate::theme::cr(18) };
    let radius = if crate::frost::on() || crate::parchment::on() { CornerRadius::ZERO } else { radius };
    let id = composer_id(app);
    let focused = ui.memory(|m| m.has_focus(id));
    // Enter with nothing else taking the keyboard: into the chat's box, to type.
    if slot == Slot::Chat && !focused && enter_goes_to_composer(app, ui.ctx()) {
        app.focus_composer = Some(Slot::Chat);
    }
    let cursor = egui::TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range()).map_or(app.draft.chars().count(), |r| r.primary.index);
    // `@`, `#` or `$` right before the cursor (web: after a space or at the start).
    let ac = if focused || app.ac_closed.is_some() || app.ac_pointer { autocomplete_query(&app.draft, cursor) } else { None };
    let ac = ac.filter(|q| app.ac_closed.as_deref() != Some(q.key().as_str()));
    if app.ac_closed.as_ref().is_some_and(|k| autocomplete_query(&app.draft, cursor).is_none_or(|q| &q.key() != k)) {
        app.ac_closed = None;
    }
    let items = ac.as_ref().map(|q| autocomplete_items(app, key, q)).unwrap_or_default();
    if let Some(q) = &ac {
        if app.ac_query != q.key() {
            app.ac_query = q.key();
            app.ac_index = 0;
        }
    }
    let ac_open = ac.is_some() && !items.is_empty();
    let char_count = app.draft.chars().count();
    // The channel's slow mode, shown in the box like the web (⏱ 30 s).
    let slowmode = key
        .strip_prefix("channel:")
        .and_then(|id| super::current_server(app).and_then(|d| d.channels.iter().find(|c| c.id == id).cloned()))
        .map_or(0, |c| c.slowmode_seconds);
    let slowmode_text = (slowmode > 0).then(|| super::edit_channel::slowmode_label(slowmode));
    let slowmode_w = slowmode_text.as_ref().map_or(0.0, |s| {
        ui.painter().layout_no_wrap(s.clone(), theme::strong_font(11.0), p.text_faint).size().x + 14.0 + 4.0 + 8.0
    });
    // Frost: the box is a sunk, nearly black field, laid under it once its size is known.
    let plank = ui.painter().add(egui::Shape::Noop);
    let box_resp = Frame::NONE
        .fill(if crate::frost::on() { Color32::TRANSPARENT } else { p.field })
        .stroke(Stroke::new(1.0_f32, if focused { p.accent } else { p.surface }))
        .corner_radius(radius)
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            // 48 px tall (web `min-h-[66px]` with the border and py-2), more
            // only for a multi-line draft. Not `horizontal_centered`: it fills
            // the panel's remembered height, so the box never shrank back.
            let size = Vec2::new(ui.available_width(), 48.0);
            ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                // The whole width (the box hugs what's laid out in it): it
                // ended 10 px short of the messages and the bar above.
                ui.set_min_width(size.x);
                ui.spacing_mut().item_spacing.x = 10.0;
                if composer_key(ui, icons::PLUS, FontId::proportional(17.0), t("chat.attach")).clicked() {
                    attach_from_disk(app);
                }

                // The suggestions take the arrows, Enter/Tab and Esc first.
                if focused && ac_open {
                    let n = items.len();
                    let (down, up, pick, close) = ui.input_mut(|i| {
                        (
                            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                            consume_enter_alone(i) || i.consume_key(egui::Modifiers::NONE, egui::Key::Tab),
                            i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                        )
                    });
                    if down {
                        app.ac_index = (app.ac_index + 1) % n;
                    }
                    if up {
                        app.ac_index = (app.ac_index + n - 1) % n;
                    }
                    if pick {
                        if let (Some(q), Some(item)) = (&ac, items.get(app.ac_index.min(n - 1))) {
                            apply_autocomplete(app, ui.ctx(), key, q, item, cursor);
                        }
                    }
                    if close {
                        app.ac_closed = ac.as_ref().map(|q| q.key());
                    }
                }
                // Ctrl+V with an image or copied files: egui only pastes text.
                if focused && ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::V, pressed: false, modifiers, .. } if modifiers.command))) {
                    paste_files(app);
                }
                // Up-arrow in an empty box: edit my last message (web 9.3).
                if focused && !ac_open && app.draft.is_empty() && !app.store.has_pending_uploads(slot) {
                    let up = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp));
                    if up {
                        if let Some(msg) = last_editable(app, key) {
                            start_edit(app, ui, &msg);
                        }
                    }
                }
                // Enter sends; Shift+Enter is a new line; Esc cancels editing.
                if focused {
                    let send = enter_alone(ui);
                    if send {
                        submit(app);
                    }
                }
                let hint = composer_hint(app, key);
                // Emoji as their pictures (Twemoji, the server's own), like
                // in the messages: the layouter leaves the room, then we
                // paint them over the laid-out text.
                const EMOJI_PX: f32 = 19.0;
                let emojis = std::cell::RefCell::new(Vec::new());
                let before = (
                    app.draft.clone(),
                    egui::TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range()).map_or(0, |r| r.primary.index),
                );
                let mut layouter = |ui: &Ui, text: &str, wrap: f32| {
                    let (mut job, found) = super::markdown::plain_job(text, FontId::proportional(14.0), p.text, EMOJI_PX);
                    job.wrap.max_width = wrap;
                    let galley = super::markdown::layout_fitted(ui, job, &found, EMOJI_PX);
                    *emojis.borrow_mut() = found;
                    galley
                };
                let edit = egui::TextEdit::multiline(&mut app.draft)
                    .layouter(&mut layouter)
                    .id(id)
                    .frame(false)
                    .desired_rows(1)
                    .desired_width(ui.available_width() - 166.0 - slowmode_w - if char_count > MAX_LENGTH - 200 { 40.0 } else { 0.0 })
                    .font(FontId::proportional(14.0))
                    .text_color(p.text)
                    .hint_text(RichText::new(hint).color(p.text_faint))
                    .margin(Margin::symmetric(0, 4))
                    // Tab picks a suggestion: keep the focus while the list is open.
                    .lock_focus(ac_open);
                // min_scrolled_height: egui's default 64 px made the box taller.
                let out = ScrollArea::vertical()
                    .max_height(200.0)
                    .min_scrolled_height(0.0)
                    .id_salt("composer_scroll")
                    .show(ui, |ui| {
                        let out = edit.show(ui);
                        super::markdown::paint_emojis(ui, out.galley_pos, &out.galley, &emojis.borrow(), EMOJI_PX);
                        out.response
                    })
                    .inner;
                if app.focus_composer == Some(slot) {
                    out.request_focus();
                    app.focus_composer = None;
                }
                let whole = super::markdown::keep_emoji_whole(ui.ctx(), id, &mut app.draft, &before);
                if out.changed() || whole {
                    app.on_draft_typed();
                }
                // Web: the characters left, from 200 before the limit; red past it.
                if char_count > MAX_LENGTH - 200 {
                    let left = MAX_LENGTH as i64 - char_count as i64;
                    ui.label(RichText::new(left.to_string()).size(12.0).color(if left < 0 { p.red } else { p.text_faint }));
                }
                if let Some(text) = &slowmode_text {
                    let g = ui.painter().layout_no_wrap(text.clone(), theme::strong_font(11.0), p.text_faint);
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(14.0 + 4.0 + g.size().x, 32.0), Sense::hover());
                    ui.painter().text(egui::pos2(r.left() + 7.0, r.center().y), Align2::CENTER_CENTER, icons::TIMER, FontId::proportional(14.0), p.text_faint);
                    ui.painter().galley(egui::pos2(r.left() + 18.0, r.center().y - g.size().y / 2.0), g, p.text_faint);
                    resp.tip(tf("chat.slowmodeOn", &[("time", text)]));
                }
                ui.spacing_mut().item_spacing.x = 6.0;
                // Polls post their card in the open chat: not from the thread panel.
                if slot == Slot::Chat && composer_key(ui, icons::VOTE, FontId::proportional(17.0), t("chat.createPoll")).clicked() {
                    app.poll_create = Some(poll_draft(key, ""));
                }
                gif_button(app, ui);
                let sticker = composer_key(ui, icons::STICKER, FontId::proportional(17.0), t("chat.sendSticker"));
                if let Some(token) = super::stickers::key(app, ui, &sticker) {
                    app.composer_cmd(Cmd::Send { text: token });
                }
                emoji_button(app, ui);
                // Web: the send key once there is something to send, in the theme's send color.
                if app.composer_slot == slot && (!app.draft.trim().is_empty() || app.store.has_pending_uploads(slot)) && send_key(ui).clicked() {
                    submit(app);
                }
            });
        });
    // Fantasy: the message box in an ornate gold frame.
    if p.fantasy {
        theme::ornate_frame(ui.painter(), box_resp.response.rect);
    }
    // Parchment: pale paper in a gold frame with a gem on each corner.
    if crate::parchment::on() {
        let r = box_resp.response.rect;
        crate::parchment::frame(ui, r.expand(6.0), 12.0);
        if focused {
            ui.painter().rect_stroke(r.shrink(5.0), 0.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(201, 162, 74, 200)), egui::StrokeKind::Inside);
        }
    }
    // Frost: a bevelled steel frame, a studded band under it (Warcraft III's chat box).
    if crate::frost::on() {
        let r = box_resp.response.rect;
        if let Some(field) = crate::frost::field_shape(r) {
            ui.painter().set(plank, field);
        }
        crate::frost::frame(ui, r, 11.0);
        crate::frost::band(ui, r.x_range(), r.bottom() - 7.0);
        if focused {
            ui.painter().rect_stroke(r.shrink(11.0), 0.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(143, 216, 255, 90)), egui::StrokeKind::Inside);
        }
    }
    let top = composer_top.unwrap_or(box_resp.response.rect.top());
    if ac_open {
        if let Some(q) = &ac {
            let rect = egui::Rect::from_min_max(egui::pos2(box_resp.response.rect.left(), top), box_resp.response.rect.max);
            autocomplete_popup(app, ui, key, q, &items, rect, cursor);
        }
    } else {
        app.ac_pointer = false;
    }
}

/// The web's `MAX_LENGTH`.
const MAX_LENGTH: usize = 4000;

/// What the user is completing: the trigger, the text after it, and where
/// the trigger sits (char index).
struct AcQuery {
    trigger: char,
    query: String,
    start: usize,
}

impl AcQuery {
    fn key(&self) -> String {
        format!("{}{}@{}", self.trigger, self.query, self.start)
    }
}

/// Web: `/(?:^|\s)([@#$])([a-zA-Z0-9_\-\u00C0-\u017F]*)$/` on the text before the cursor.
fn autocomplete_query(text: &str, cursor: usize) -> Option<AcQuery> {
    let chars: Vec<char> = text.chars().collect();
    let cursor = cursor.min(chars.len());
    // Slash commands: `/` and part of a name, from the very start.
    let before: String = chars[..cursor].iter().collect();
    if super::commands::suggestions(&before).is_some() {
        return Some(AcQuery { trigger: '/', query: before[1..].to_string(), start: 0 });
    }
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-' || ('\u{C0}'..='\u{17F}').contains(&c);
    let mut i = cursor;
    while i > 0 && word(chars[i - 1]) {
        i -= 1;
    }
    let trigger = *chars.get(i.checked_sub(1)?)?;
    if !matches!(trigger, '@' | '#' | '$') {
        return None;
    }
    if i >= 2 && !chars[i - 2].is_whitespace() {
        return None;
    }
    Some(AcQuery { trigger, query: chars[i..cursor].iter().collect(), start: i - 1 })
}

/// One suggestion row.
enum AcKind {
    /// A person: their id (avatar seed) and photo.
    Member { id: String, avatar: Option<String> },
    /// `@everyone` / `@here`.
    Special,
    Channel { voice: bool },
    Poll,
    /// A slash command: its argument's label, and whether it is required.
    Command { arg: &'static str, required: bool },
}

struct AcItem {
    kind: AcKind,
    name: String,
    desc: Option<String>,
}

/// The suggestions for `q` (web `autocompleteItems`): up to 8 people (with
/// @everyone and @here first) or channels, or the poll action.
fn autocomplete_items(app: &DissonanceApp, key: &str, q: &AcQuery) -> Vec<AcItem> {
    let needle = q.query.to_lowercase();
    let detail = super::current_server(app).filter(|_| key.starts_with("channel:"));
    match q.trigger {
        '@' => {
            let mut list = Vec::new();
            for (name, desc) in [("everyone", "chat.mention.everyone"), ("here", "chat.mention.here")] {
                if name.contains(&needle) {
                    list.push(AcItem { kind: AcKind::Special, name: name.into(), desc: Some(t(desc).into()) });
                }
            }
            let people: Vec<(String, String, Option<String>)> = match (&detail, key.strip_prefix("dm:")) {
                (Some(d), _) => d.members.iter().map(|m| (m.user_id.clone(), m.display_name.clone(), m.avatar_url.clone())).collect(),
                // The other person, or the others of the group.
                (None, Some(conv)) => {
                    let me = app.store.me().map(|m| m.id).unwrap_or_default();
                    app.store
                        .dms()
                        .into_iter()
                        .filter(|c| c.id == conv)
                        .flat_map(|c| if c.is_group() { c.members.into_iter().filter(|m| m.id != me).collect() } else { vec![c.recipient] })
                        .map(|m| (m.id, m.display_name, m.avatar_url))
                        .collect()
                }
                _ => Vec::new(),
            };
            for (id, name, avatar) in people {
                if name.to_lowercase().contains(&needle) {
                    list.push(AcItem { kind: AcKind::Member { id, avatar }, name, desc: None });
                }
            }
            list.truncate(8);
            list
        }
        '#' => detail
            .map(|d| {
                let mut chans = d.channels.clone();
                chans.sort_by_key(|c| c.position);
                chans
                    .into_iter()
                    .filter(|c| c.name.to_lowercase().contains(&needle))
                    .take(8)
                    .map(|c| AcItem { kind: AcKind::Channel { voice: c.channel_type == "voice" }, name: c.name, desc: None })
                    .collect()
            })
            .unwrap_or_default(),
        '/' => super::commands::suggestions(&format!("/{}", q.query))
            .unwrap_or_default()
            .into_iter()
            .filter(|c| app.composer_slot == Slot::Chat || c.name != "poll")
            .map(|c| {
                crate::theme::want_scripts_for(t(c.desc));
                AcItem { kind: AcKind::Command { arg: t(c.arg), required: c.required }, name: c.name.into(), desc: Some(t(c.desc).into()) }
            })
            .collect(),
        _ if app.composer_slot == Slot::Thread => Vec::new(),
        _ => {
            let (name, desc) = (t("chat.createPoll").to_string(), t("chat.createPollHint").to_string());
            if name.to_lowercase().contains(&needle) || desc.to_lowercase().contains(&needle) {
                vec![AcItem { kind: AcKind::Poll, name, desc: Some(desc) }]
            } else {
                Vec::new()
            }
        }
    }
}

/// Puts the chosen suggestion in the draft (`@name `, `#name `) or, for the
/// poll action, drops the `$…` and opens the poll form.
fn apply_autocomplete(app: &mut DissonanceApp, ctx: &egui::Context, key: &str, q: &AcQuery, item: &AcItem, cursor: usize) {
    let chars: Vec<char> = app.draft.chars().collect();
    let cursor = cursor.min(chars.len()).max(q.start);
    let before: String = chars[..q.start].iter().collect();
    let after: String = chars[cursor..].iter().collect();
    let insertion = match item.kind {
        AcKind::Poll => String::new(),
        _ => format!("{}{} ", q.trigger, item.name),
    };
    app.draft = format!("{before}{insertion}{after}");
    let at = before.chars().count() + insertion.chars().count();
    let id = composer_id(app);
    if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at))));
        state.store(ctx, id);
    }
    ctx.memory_mut(|m| m.request_focus(id));
    app.ac_closed = None;
    if matches!(item.kind, AcKind::Poll) {
        app.poll_create = Some(poll_draft(key, ""));
    }
}

/// The poll form for this chat (the composer's poll key, `$` and `/poll`),
/// with a question when one was given.
fn poll_draft(key: &str, question: &str) -> PollDraft {
    let (scope, target) = match key.split_once(':') {
        Some(("dm", id)) => ("dm", id),
        Some((_, id)) => ("channel", id),
        None => ("channel", key),
    };
    let mut draft = PollDraft::new(scope, target, true);
    if !question.trim().is_empty() {
        draft.title = question.trim().to_string();
    }
    draft
}

/// The suggestions above the composer (web: `#2B2D33`, rounded 8, a 10 px
/// uppercase header with "Tab or Enter to select", rows of 24 px marks with
/// 14 px names; the highlighted row `#34363E`).
fn autocomplete_popup(app: &mut DissonanceApp, ui: &mut Ui, key: &str, q: &AcQuery, items: &[AcItem], composer: egui::Rect, cursor: usize) {
    let p = theme::pal();
    let title = match q.trigger {
        '@' => t("chat.ac.members"),
        '#' => t("serverSettings.tabs.channels"),
        '/' => t("chat.ac.commands"),
        _ => t("chat.ac.actions"),
    };
    let mut chosen: Option<usize> = None;
    let area = egui::Area::new(egui::Id::new("composer_autocomplete"))
        .order(egui::Order::Foreground)
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(egui::pos2(composer.left(), composer.top() - 8.0))
        .show(ui.ctx(), |ui| {
            Frame::NONE
                .fill(p.surface)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(crate::theme::cr(8))
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    ui.set_width(composer.width());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    // Header: px-3 py-1.5 on the sidebar fill, a line under it.
                    let (h, _) = ui.allocate_exact_size(Vec2::new(composer.width(), 26.0), Sense::hover());
                    ui.painter().rect_filled(h, CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, p.panel_bg);
                    ui.painter().hline(h.x_range(), h.bottom() - 0.5, Stroke::new(1.0_f32, p.border));
                    ui.painter().text(egui::pos2(h.left() + 12.0, h.center().y), Align2::LEFT_CENTER, title.to_uppercase(), theme::strong_font(10.0), p.text_faint);
                    ui.painter().text(egui::pos2(h.right() - 12.0, h.center().y), Align2::RIGHT_CENTER, t("chat.ac.pick"), FontId::proportional(9.0), p.text_faint);
                    // The height from the rows themselves (web `max-h-52`): left to the scroll
                    // area, the first frame used its 64 px minimum, one row, until a repaint.
                    let rows_h: f32 = items.iter().map(|i| if i.desc.is_some() { 48.0 } else { 36.0 }).sum::<f32>() + 8.0;
                    let list_h = rows_h.min(208.0);
                    ScrollArea::vertical().max_height(list_h).min_scrolled_height(list_h).auto_shrink([false, true]).show(ui, |ui| {
                        ui.add_space(4.0);
                        for (i, item) in items.iter().enumerate() {
                            let row_h = if item.desc.is_some() { 48.0 } else { 36.0 };
                            let (r, resp) = ui.allocate_exact_size(Vec2::new(composer.width(), row_h), Sense::click());
                            if resp.hovered() {
                                app.ac_index = i;
                            }
                            let selected = i == app.ac_index;
                            if selected {
                                ui.painter().rect_filled(r, crate::theme::cr(0), p.input_bg);
                            }
                            let mark = egui::Rect::from_min_size(egui::pos2(r.left() + 12.0, r.center().y - 12.0), Vec2::splat(24.0));
                            match &item.kind {
                                AcKind::Member { id, avatar } => {
                                    Avatar::new(&item.name, id, 24.0).circle().url(media_url(app, avatar.as_deref())).paint_at(ui, mark);
                                }
                                AcKind::Special => {
                                    ui.painter().circle_filled(mark.center(), 12.0, p.yellow.gamma_multiply(0.2));
                                    ui.painter().text(mark.center(), Align2::CENTER_CENTER, icons::USERS, FontId::proportional(13.0), p.yellow);
                                }
                                AcKind::Poll => {
                                    ui.painter().rect_filled(mark, crate::theme::cr(8), p.accent.gamma_multiply(0.2));
                                    ui.painter().text(mark.center(), Align2::CENTER_CENTER, icons::VOTE, FontId::proportional(14.0), p.accent);
                                }
                                AcKind::Channel { voice } => {
                                    let glyph = if *voice { icons::VOLUME_2 } else { icons::HASH };
                                    ui.painter().text(mark.center(), Align2::CENTER_CENTER, glyph, FontId::proportional(16.0), p.text_faint);
                                }
                                AcKind::Command { .. } => {
                                    ui.painter().rect_filled(mark, crate::theme::cr(8), p.accent.gamma_multiply(0.2));
                                    ui.painter().text(mark.center(), Align2::CENTER_CENTER, "/", theme::strong_font(14.0), p.accent);
                                }
                            }
                            let x = mark.right() + 8.0;
                            let w = r.right() - 12.0 - x;
                            let fg = if selected { p.text } else { p.text_muted };
                            // Commands: "/name" and, fainter, "<argument>" (required) or "[argument]".
                            let shown = match &item.kind {
                                AcKind::Command { .. } => format!("/{}", item.name),
                                _ => item.name.clone(),
                            };
                            let name = widgets::elided(ui, &shown, theme::strong_font(14.0), fg, w);
                            if let AcKind::Command { arg, required } = &item.kind {
                                let arg = if *required { format!("<{arg}>") } else { format!("[{arg}]") };
                                let left = (w - name.size().x - 4.0).max(0.0);
                                let g = widgets::elided(ui, &arg, FontId::proportional(14.0), p.text_faint, left);
                                let y = if item.desc.is_some() {
                                    r.center().y - (name.size().y + ui.fonts(|f| f.row_height(&FontId::proportional(11.0)))) / 2.0
                                } else {
                                    r.center().y - name.size().y / 2.0
                                };
                                ui.painter().galley(egui::pos2(x + name.size().x + 4.0, y), g, p.text_faint);
                            }
                            match &item.desc {
                                Some(desc) => {
                                    let d = widgets::elided(ui, desc, FontId::proportional(11.0), p.text_faint, w);
                                    let top = r.center().y - (name.size().y + d.size().y) / 2.0;
                                    let nh = name.size().y;
                                    ui.painter().galley(egui::pos2(x, top), name, fg);
                                    ui.painter().galley(egui::pos2(x, top + nh), d, p.text_faint);
                                }
                                None => {
                                    ui.painter().galley(egui::pos2(x, r.center().y - name.size().y / 2.0), name, fg);
                                }
                            }
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                chosen = Some(i);
                            }
                        }
                        ui.add_space(4.0);
                    });
                });
        });
    // A press on a row takes the focus from the composer; while the pointer is here the
    // suggestions stay open so the click (on release) still lands on the row.
    app.ac_pointer = area.response.contains_pointer();
    if let Some(i) = chosen {
        apply_autocomplete(app, ui.ctx(), key, q, &items[i], cursor);
    }
}

/// Ctrl+V when the clipboard has no text: an image (sent as `image.png`,
/// like a browser) or files copied in the file manager join the composer.
fn paste_files(app: &mut DissonanceApp) {
    let Ok(mut clip) = arboard::Clipboard::new() else { return };
    if clip.get_text().is_ok_and(|t| !t.is_empty()) {
        return; // egui pasted it
    }
    if let Ok(paths) = clip.get().file_list() {
        if !paths.is_empty() {
            for path in paths {
                match std::fs::read(&path) {
                    Ok(bytes) => {
                        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
                        app.composer_cmd(Cmd::AddAttachment { content_type: guess_mime(&name), name, bytes });
                    }
                    Err(_) => app.toast(ToastKind::Error, t("chat.readFileFailed")),
                }
            }
            return;
        }
    }
    if let Ok(img) = clip.get_image() {
        let Some(rgba) = image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.into_owned()) else { return };
        let mut png = std::io::Cursor::new(Vec::new());
        if rgba.write_to(&mut png, image::ImageFormat::Png).is_ok() {
            app.composer_cmd(Cmd::AddAttachment { name: "image.png".into(), content_type: Some("image/png".into()), bytes: png.into_inner() });
        }
    }
}

/// "1.5 MB" (web `formatFileSize`).
fn file_size(bytes: usize) -> String {
    if bytes == 0 {
        return "0 B".into();
    }
    let units = ["B", "KB", "MB", "GB"];
    let i = ((bytes as f64).ln() / 1024f64.ln()).floor().clamp(0.0, 3.0) as usize;
    let v = bytes as f64 / 1024f64.powi(i as i32);
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s} {}", units[i])
}

/// The files waiting to go (web: chips with a 32 px thumbnail or a file
/// icon, the name over the size, and an ✕), wrapping as needed.
fn upload_chips(app: &mut DissonanceApp, ui: &mut Ui, uploads: &[(String, usize, Option<String>)]) {
    let p = theme::pal();
    let mut remove = None;
    let mut spoil = None;
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        for (i, (name, size, mime)) in uploads.iter().enumerate() {
            let is_image = mime.as_deref().is_some_and(|m| m.starts_with("image/"));
            let spoiler = is_image && dissonance_core::spoiler_file::is_spoiler(name);
            let name = if is_image { dissonance_core::spoiler_file::plain(name) } else { name.as_str() };
            let key = format!("{name}:{size}");
            if is_image && !app.upload_thumbs.contains_key(&key) {
                let tex = app.store.pending_upload_bytes(app.composer_slot, i).and_then(|b| image::load_from_memory(&b).ok()).map(|img| {
                    let small = img.thumbnail(64, 64).to_rgba8();
                    let ci = egui::ColorImage::from_rgba_unmultiplied([small.width() as usize, small.height() as usize], small.as_raw());
                    ui.ctx().load_texture(format!("upload:{key}"), ci, egui::TextureOptions::LINEAR)
                });
                app.upload_thumbs.insert(key.clone(), tex);
            }
            let thumb = app.upload_thumbs.get(&key).cloned().flatten();
            Frame::NONE
                .fill(p.surface)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(crate::theme::cr(6))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_max_width(if is_image { 230.0 } else { 200.0 });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        match &thumb {
                            Some(tex) => {
                                // A spoiler: the picture dimmed under the mark (web blurs it).
                                let tint = if spoiler { Color32::from_white_alpha(60) } else { Color32::WHITE };
                                let r = ui.add(egui::Image::new((tex.id(), Vec2::splat(32.0))).corner_radius(crate::theme::cr(4)).tint(tint));
                                if spoiler {
                                    ui.painter().text(r.rect.center(), Align2::CENTER_CENTER, icons::EYE_OFF, FontId::proportional(16.0), p.text);
                                }
                            }
                            None => {
                                ui.label(RichText::new(icons::FILE_TEXT).size(18.0).color(p.text_faint));
                            }
                        }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.set_max_width(116.0);
                            crate::widgets::cut_label(ui, egui::Label::new(RichText::new(name).size(12.0).color(p.text)).truncate());
                            let mark = if spoiler { format!("{} · ", t("chat.spoilerTag")) } else { String::new() };
                            ui.label(RichText::new(format!("{mark}{}", file_size(*size))).size(10.0).color(p.text_faint));
                        });
                        if is_image {
                            let (icon, tip, tone) = if spoiler {
                                (icons::EYE_OFF, t("chat.unmarkSpoiler"), Tone::Active)
                            } else {
                                (icons::EYE, t("chat.markSpoiler"), Tone::Normal)
                            };
                            if ui.add(IconButton::new(icon, tip).size(22.0, 13.0).tone(tone)).clicked() {
                                spoil = Some(i);
                            }
                        }
                        if ui.add(IconButton::new(icons::X, t("chat.removeAttachment")).size(22.0, 13.0).tone(Tone::Danger)).clicked() {
                            remove = Some(i);
                        }
                    });
                });
        }
    });
    ui.add_space(2.0);
    if let Some(i) = remove {
        app.composer_cmd(Cmd::RemoveAttachment { index: i });
    }
    if let Some(i) = spoil {
        app.composer_cmd(Cmd::ToggleSpoiler { index: i });
    }
}

/// "Replying to @name" with the name in the link blue (web: the sentence
/// split around it), then the quoted line; true when dismissed.
fn reply_bar_row(ui: &mut Ui, who: &str, what: &str) -> bool {
    let p = theme::pal();
    let template = tf("chat.replyingTo", &[("name", "\u{0}")]);
    let mut job = egui::text::LayoutJob::default();
    let plain = egui::TextFormat::simple(FontId::proportional(12.0), p.text_faint);
    let mut parts = template.split('\u{0}');
    job.append(&format!("{}  ", icons::REPLY), 0.0, egui::TextFormat::simple(FontId::proportional(13.0), p.text_faint));
    if let Some(first) = parts.next() {
        job.append(first, 0.0, plain.clone());
    }
    for rest in parts {
        job.append(who, 0.0, egui::TextFormat::simple(theme::strong_font(12.0), p.link));
        job.append(rest, 0.0, plain.clone());
    }
    ui.horizontal(|ui| {
        ui.label(job);
        if !what.is_empty() {
            crate::widgets::cut_label(ui, egui::Label::new(RichText::new(what).size(12.0).color(p.text_muted)).truncate());
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(IconButton::new(icons::X, t("chat.cancelReply")).size(22.0, 13.0)).clicked()
        })
        .inner
    })
    .inner
}

fn composer_hint(app: &DissonanceApp, key: &str) -> String {
    if let Some(id) = key.strip_prefix("channel:") {
        let thread = app.store.thread_panel().filter(|t| t.id == id).map(|t| t.name);
        let name = thread.or_else(|| app.store.channel_title(id)).unwrap_or_default();
        return tf("chat.placeholderChannel", &[("channel", name.trim_start_matches('#').trim())]);
    }
    if let Some(id) = key.strip_prefix("dm:") {
        if let Some(c) = app.store.dms().into_iter().find(|c| c.id == id) {
            if c.is_group() {
                return tf("chat.placeholderGroup", &[("name", &super::group_dm::title(app, &c))]);
            }
            return tf("chat.placeholderDm", &[("name", &c.recipient.display_name)]);
        }
    }
    t("chat.message").into()
}

fn submit(app: &mut DissonanceApp) {
    // Slash commands: rewrite the text, or open a tool and clear the box.
    let command = super::commands::run(&app.draft);
    let text = match command {
        Some(super::commands::Outcome::Incomplete) => return,
        Some(super::commands::Outcome::Gif(search)) => {
            app.on_sent();
            app.gif_picker = crate::views::gif_picker::GifPickerState::default();
            app.gif_picker.search = search;
            app.gif_picker.open = true;
            return;
        }
        // Not from the thread panel (the poll card goes to the open chat).
        Some(super::commands::Outcome::Poll(_)) if app.composer_slot == Slot::Thread => return,
        Some(super::commands::Outcome::Poll(question)) => {
            app.on_sent();
            if let Some(key) = active_key(app) {
                app.poll_create = Some(poll_draft(&key, &question));
            }
            return;
        }
        Some(super::commands::Outcome::Send(text)) => text,
        None => app.draft.trim_end_matches('\n').to_string(),
    };
    if text.trim().is_empty() && !app.store.has_pending_uploads(app.composer_slot) {
        return;
    }
    // Past the limit nothing goes (the counter is red).
    if text.chars().count() > MAX_LENGTH {
        return;
    }
    app.composer_cmd(Cmd::Send { text });
    app.on_sent();
}

/// The "+": pick one or more files (web `<input type="file" multiple>`).
fn attach_from_disk(app: &mut DissonanceApp) {
    let Some(paths) = rfd::FileDialog::new().pick_files() else { return };
    for path in paths {
        let Ok(bytes) = std::fs::read(&path) else {
            app.toast(ToastKind::Error, t("chat.readFileFailed"));
            continue;
        };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
        app.composer_cmd(Cmd::AddAttachment { content_type: guess_mime(&name), name, bytes });
    }
}

pub fn guess_mime(name: &str) -> Option<String> {
    let ext = name.rsplit('.').next()?.to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "txt" => "text/plain",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => return None,
    };
    Some(mime.to_string())
}

// ---------------------------------------------------------------------------
// Message search (channel header)
// ---------------------------------------------------------------------------

const SEARCH_DEBOUNCE: Duration = Duration::from_millis(300);

/// Filter hints shown while the box is empty: (token, what it does, color).
fn search_hints() -> [(&'static str, &'static str, Color32); 5] {
    let p = theme::pal();
    [
        ("from:", t("search.from"), p.link),
        ("has:link", t("search.hasLink"), p.green),
        ("has:image", t("search.hasImage"), p.yellow),
        ("has:file", t("search.hasFile"), p.text_muted),
        ("is:pinned", t("search.isPinned"), p.red),
    ]
}

fn send_search(app: &mut DissonanceApp, server_id: &str, channel_id: &str, before: Option<String>) {
    let mut q = SearchQuery::parse(&app.search_draft);
    if q.is_empty() {
        app.store.set_search(None);
        return;
    }
    if app.search_only_channel {
        q.channel_id = Some(channel_id.to_string());
    }
    let _ = app.cmd_tx.send(Cmd::Search { server_id: server_id.to_string(), query: q, before });
}

/// The DM search text for `key`, lowercased, while there is one.
fn dm_filter(app: &DissonanceApp, key: &str) -> Option<String> {
    let (conv, text) = &app.dm_filter;
    let needle = text.trim().to_lowercase();
    (key.strip_prefix("dm:") == Some(conv.as_str()) && !needle.is_empty()).then_some(needle)
}

/// The DM header's search box (web `DmPage`): 144 px, 224 while focused or
/// typed in, a search glyph or a clear ✕ on the right. Filters the loaded
/// messages of this conversation.
fn dm_search(app: &mut DissonanceApp, ui: &mut Ui, conv_id: &str) {
    let p = theme::pal();
    if app.dm_filter.0 != conv_id {
        app.dm_filter = (conv_id.to_string(), String::new());
    }
    let id = egui::Id::new(("dm_search", conv_id));
    let focused = ui.memory(|m| m.has_focus(id));
    let wide = focused || !app.dm_filter.1.is_empty();
    let w = if wide { 224.0 } else { 144.0 };
    Frame::NONE
        .fill(p.main_bg)
        .stroke(Stroke::new(1.0_f32, if focused { p.accent } else { p.border.gamma_multiply(0.4) }))
        .corner_radius(crate::theme::cr(8))
        .inner_margin(Margin { left: 10, right: 6, top: 4, bottom: 4 })
        .show(ui, |ui| {
            let w = w - 16.0;
            ui.set_width(w);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.dm_filter.1)
                        .id(id)
                        .frame(false)
                        .font(FontId::proportional(12.0))
                        .hint_text(RichText::new(t("dmPage.search")).color(p.text_faint))
                        .desired_width(w - 22.0),
                );
                if app.dm_filter.1.is_empty() {
                    ui.label(RichText::new(icons::SEARCH).size(13.0).color(p.text_faint));
                } else if ui.add(widgets::IconButton::new(icons::X, t("common.clearSearch")).size(16.0, 12.0)).clicked() {
                    app.dm_filter.1.clear();
                }
            });
        });
}

fn message_search(app: &mut DissonanceApp, ui: &mut Ui, channel_id: &str) {
    let Some(detail) = super::current_server(app) else { return };
    let p = theme::pal();
    let w = if app.search_open { 256.0 } else { 176.0 };
    let resp = Frame::NONE
        .fill(p.main_bg)
        .stroke(Stroke::new(1.0_f32, if app.search_open { p.accent } else { p.border.gamma_multiply(0.5) }))
        .corner_radius(crate::theme::cr(8))
        .inner_margin(Margin { left: 10, right: 4, top: 3, bottom: 3 })
        .show(ui, |ui| {
            // `w` is the whole box (web `w-44` / `focus:w-64`), so take
            // out the padding and the border.
            let w = w - 16.0;
            ui.set_width(w);
            ui.horizontal(|ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut app.search_draft)
                        .frame(false)
                        .font(FontId::proportional(12.0))
                        .hint_text(t("search.placeholder"))
                        .desired_width(w - 34.0),
                );
                if edit.gained_focus() {
                    app.search_open = true;
                }
                if edit.changed() {
                    app.search_open = true;
                    app.search_typed_at = Some(Instant::now());
                }
                if app.search_draft.is_empty() {
                    ui.label(RichText::new(icons::SEARCH).size(13.0).color(p.text_faint));
                } else if ui.add(IconButton::new(icons::X, t("common.clearSearch")).size(20.0, 12.0)).clicked() {
                    app.search_draft.clear();
                    app.store.set_search(None);
                }
            });
        })
        .response;

    // Send 300 ms after the last keystroke.
    if let Some(t) = app.search_typed_at {
        if t.elapsed() >= SEARCH_DEBOUNCE {
            app.search_typed_at = None;
            send_search(app, &detail.id, channel_id, None);
        } else {
            ui.ctx().request_repaint_after(SEARCH_DEBOUNCE - t.elapsed());
        }
    }
    if app.search_open {
        search_dropdown(app, ui, resp.rect, &detail.id, channel_id);
    }
}

fn search_dropdown(app: &mut DissonanceApp, ui: &mut Ui, anchor: Rect, server_id: &str, channel_id: &str) {
    let p = theme::pal();
    let ctx = ui.ctx().clone();
    let state = app.store.search();
    let channel_name = app.store.channel_title(channel_id).unwrap_or_default();
    let mut close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let mut jump: Option<(String, String)> = None; // (channel, message)
    let mut resend = false;
    let mut more: Option<String> = None;

    let area = egui::Area::new(egui::Id::new("search_dropdown"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(anchor.right() - 384.0, anchor.bottom() + 6.0))
        .show(&ctx, |ui| {
            Frame::NONE
                .fill(p.surface)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(crate::theme::cr(12))
                .shadow(ui.visuals().popup_shadow)
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(384.0 - 16.0);
                    let query = SearchQuery::parse(&app.search_draft);
                    if query.is_empty() {
                        ui.label(RichText::new(t("search.filters").to_uppercase()).font(theme::strong_font(10.0)).color(p.text_faint));
                        ui.add_space(4.0);
                        for (token, what, color) in search_hints() {
                            let r = ui
                                .horizontal(|ui| {
                                    ui.label(RichText::new(token).font(theme::strong_font(12.0)).color(color));
                                    ui.label(RichText::new(what).size(12.0).color(p.text_muted));
                                })
                                .response;
                            if r.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                if !app.search_draft.is_empty() && !app.search_draft.ends_with(' ') {
                                    app.search_draft.push(' ');
                                }
                                app.search_draft.push_str(token);
                                app.search_typed_at = Some(Instant::now());
                            }
                        }
                        return;
                    }
                    ui.horizontal(|ui| {
                        let head = match &state {
                            Some(s) if s.loading && s.results.is_empty() => t("search.searching").to_string(),
                            Some(s) => tn("search.resultsCount", s.results.len() as i64, &[("more", if s.has_more { "+" } else { "" })]),
                            None => t("search.searching").to_string(),
                        };
                        ui.label(RichText::new(head).font(theme::strong_font(12.0)).color(p.text_muted));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let label = RichText::new(tf("search.onlyChannel", &[("channel", channel_name.trim_start_matches('#'))])).size(12.0);
                            if ui.checkbox(&mut app.search_only_channel, label).changed() {
                                resend = true;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    // Up to 320 px, shrinking to the hits (the Area reports
                    // almost no "available" height, hence the min).
                    ScrollArea::vertical()
                        .max_height(320.0)
                        .min_scrolled_height(320.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                        let Some(s) = &state else { return };
                        if let Some(e) = &s.error {
                            ui.label(RichText::new(e).size(12.0).color(p.red));
                            return;
                        }
                        if s.results.is_empty() && !s.loading {
                            ui.label(theme::muted(t("search.none")));
                        }
                        for hit in &s.results {
                            let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
                            if r.hovered() {
                                ui.painter().rect_filled(rect, crate::theme::cr(6), p.hover_bg.gamma_multiply(0.5));
                            }
                            let date = super::parse_time(&hit.inserted_at).map(|t| t.format("%d/%m/%y").to_string()).unwrap_or_default();
                            let mut line1 = egui::text::LayoutJob::default();
                            let f10 = FontId::proportional(10.0);
                            line1.append(&format!("{} {}  ·  {}", icons::HASH, hit.channel_name, date), 0.0, egui::TextFormat::simple(f10.clone(), p.text_faint));
                            if hit.pinned {
                                line1.append(&format!("  {}", icons::PIN), 0.0, egui::TextFormat::simple(f10.clone(), p.yellow));
                            }
                            if hit.attachment_count > 0 {
                                line1.append(&format!("  {}", icons::PAPERCLIP), 0.0, egui::TextFormat::simple(f10, p.text_faint));
                            }
                            let g1 = ui.fonts(|f| f.layout_job(line1));
                            ui.painter().galley(egui::pos2(rect.left() + 10.0, rect.top() + 6.0), g1, p.text_faint);
                            let mut line2 = egui::text::LayoutJob::default();
                            line2.append(&hit.author_name, 0.0, egui::TextFormat::simple(theme::strong_font(12.0), p.link));
                            let body = if hit.content.trim().is_empty() { t("chat.attachment").to_string() } else { first_line(&hit.content) };
                            line2.append(&format!("  {body}"), 0.0, egui::TextFormat::simple(FontId::proportional(12.0), p.text));
                            line2.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 20.0);
                            let g2 = ui.fonts(|f| f.layout_job(line2));
                            ui.painter().galley(egui::pos2(rect.left() + 10.0, rect.top() + 24.0), g2, p.text);
                            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                jump = Some((hit.channel_id.clone(), hit.id.clone()));
                            }
                        }
                        if s.has_more {
                            ui.add_space(4.0);
                            ui.vertical_centered(|ui| {
                                let label = t(if s.loading { "common.loading" } else { "common.loadMore" });
                                if ui.add_enabled(!s.loading, egui::Button::new(RichText::new(label).size(12.0))).clicked() {
                                    more = s.results.last().map(|h| h.id.clone());
                                }
                            });
                        }
                    });
                });
        });

    // Click outside the box and the dropdown closes it.
    if ctx.input(|i| i.pointer.any_pressed()) {
        if let Some(pos) = ctx.pointer_interact_pos() {
            if !area.response.rect.contains(pos) && !anchor.contains(pos) {
                close = true;
            }
        }
    }
    if resend {
        send_search(app, server_id, channel_id, None);
    }
    if let Some(before) = more {
        send_search(app, server_id, channel_id, Some(before));
    }
    if let Some((channel, msg_id)) = jump {
        // Its channel, or a thread beside its channel: the core tells them apart.
        let _ = app.cmd_tx.send(Cmd::OpenSearchHit { server_id: server_id.to_string(), channel_id: channel });
        app.highlight_msg = Some((msg_id, Instant::now()));
        app.highlight_scroll_pending = true;
        close = true;
    }
    if close {
        app.search_open = false;
    }
}

// ---------------------------------------------------------------------------
// Emoji picker (composer)
// ---------------------------------------------------------------------------

fn emoji_button(app: &mut DissonanceApp, ui: &mut Ui) {
    let resp = composer_key(ui, icons::SMILE, FontId::proportional(18.0), t("chat.emoji"));
    let popup = ui.make_persistent_id("emoji_picker");
    if resp.clicked() {
        app.emoji_picker = Default::default();
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    egui::popup::popup_above_or_below_widget(
        ui,
        popup,
        &resp,
        egui::AboveOrBelow::Above,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            if let Some(e) = super::emoji_picker::picker(app, ui) {
                app.draft.push_str(&e);
                app.on_draft_typed();
                // Like Discord: a click picks one and closes; Shift+click
                // keeps the picker open for more.
                if !ui.input(|i| i.modifiers.shift) {
                    ui.memory_mut(|m| {
                        m.close_popup();
                        m.request_focus(composer_id(app));
                    });
                }
            }
        },
    );
}

// ---------------------------------------------------------------------------
// GIF picker (composer)
// ---------------------------------------------------------------------------

fn gif_button(app: &mut DissonanceApp, ui: &mut Ui) {
    let resp = composer_key(ui, "GIF", theme::strong_font(11.0), t("chat.sendGif"));
    if resp.clicked() {
        // Open in another box (chat / thread): this click opens it here instead.
        let open = !app.gif_picker.open || app.gif_slot != app.composer_slot;
        // A fresh look every time it opens (status and favorites reload).
        app.gif_picker = crate::views::gif_picker::GifPickerState::default();
        app.gif_picker.open = open;
        app.gif_slot = app.composer_slot;
    }
    if !app.gif_picker.open || app.gif_slot != app.composer_slot {
        return;
    }
    // Right-aligned over the key, like the web's `align="end"`: a left-anchored
    // popup ran off the window's right edge.
    let p = theme::pal();
    let screen = ui.ctx().screen_rect();
    let anchor = egui::pos2(resp.rect.right().min(screen.right() - 8.0), resp.rect.top() - 8.0);
    let mut sent: Option<String> = None;
    let area = egui::Area::new(egui::Id::new("gif_picker_area"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::RIGHT_BOTTOM)
        .fixed_pos(anchor)
        .constrain(true)
        .show(ui.ctx(), |ui| {
            Frame::NONE
                .fill(p.main_bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(crate::theme::cr(12))
                .inner_margin(Margin::same(12))
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| sent = super::gif_picker::picker(app, ui));
        });
    if let Some(text) = sent {
        // Like the web: the GIF goes out at once as its own message. The
        // typed draft and any edit in progress stay untouched.
        app.composer_cmd(Cmd::Send { text });
        app.gif_picker.open = false;
        return;
    }
    let outside = ui.input(|i| i.pointer.any_pressed())
        && !area.response.contains_pointer()
        && !resp.contains_pointer()
        // The file dialog's own clicks, and egui tooltips, land elsewhere.
        && ui.ctx().is_pointer_over_area();
    let escape = app.gif_picker.staged_none() && ui.input(|i| i.key_pressed(egui::Key::Escape));
    if outside || escape {
        app.gif_picker.open = false;
    }
}

#[cfg(test)]
mod reactor_tests {
    use super::{reactor_list, MAX_NAMED};

    fn people(names: &[Option<&str>]) -> Vec<Option<(String, Option<String>)>> {
        names.iter().map(|n| n.map(|n| (n.to_string(), None))).collect()
    }

    /// The same words as the web's Intl.ListFormat.
    #[test]
    fn names_join_like_the_web() {
        let _turn = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        crate::i18n::set_language("pt-BR");
        assert_eq!(reactor_list(&people(&[Some("Ana")])), "Ana");
        assert_eq!(reactor_list(&people(&[Some("Ana"), None])), "Ana e alguém");
        assert_eq!(reactor_list(&people(&[Some("Ana"), Some("Bruno"), Some("Carla")])), "Ana, Bruno e Carla");
        let many: Vec<Option<&str>> = vec![Some("P"); MAX_NAMED + 3];
        assert!(reactor_list(&people(&many)).ends_with(" e mais 3"));
        crate::i18n::set_language("en");
        assert_eq!(reactor_list(&people(&[Some("Ana"), Some("Bruno"), Some("Carla")])), "Ana, Bruno, and Carla");
        assert_eq!(reactor_list(&people(&[Some("Ana"), Some("Bruno")])), "Ana and Bruno");
    }
}
