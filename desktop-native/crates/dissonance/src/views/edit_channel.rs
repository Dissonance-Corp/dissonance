//! "Edit channel" (the web's `EditChannelModal`), from the channel menu
//! and the server settings' channel list: the name (fixed for the default
//! channel), the topic shown at the top of the channel, slow mode (text
//! channels) and deleting it.

use crate::widgets::Tip as _;
use crate::app::{Confirm, DissonanceApp};
use crate::i18n::{t, tf};
use crate::{icons, theme, widgets};
use dissonance_core::Cmd;
use egui::{Align2, Color32, Context, CornerRadius, FontId, Frame, Margin, Rect, RichText, Sense, Stroke, Vec2};

const NAME_MAX: usize = 100;
const TOPIC_MAX: usize = 1024;
const W: f32 = 384.0;

/// Slow mode choices in seconds, 0 is off (web `lib/slowmode.ts`). The
/// server allows up to 6 hours and enforces it.
pub const SLOWMODE_OPTIONS: [u64; 14] = [0, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 21600];

/// "Off", "30 s", "5 min", "2 h" (web `slowmodeLabel`).
pub fn slowmode_label(seconds: u64) -> String {
    match seconds {
        0 => t("channel.slowmodeOff").to_string(),
        s if s < 60 => tf("channel.slowmodeSeconds", &[("n", &s.to_string())]),
        s if s < 3600 => tf("channel.slowmodeMinutes", &[("n", &(s / 60).to_string())]),
        s => tf("channel.slowmodeHours", &[("n", &(s / 3600).to_string())]),
    }
}

/// The open dialog: which channel, the drafts, and whether a save is out.
#[derive(Clone)]
pub struct EditChannel {
    pub server_id: String,
    pub channel_id: String,
    name: String,
    topic: String,
    slowmode: u64,
    pub busy: bool,
}

pub fn open(app: &mut DissonanceApp, server_id: &str, ch: &dissonance_core::models::Channel) {
    app.edit_channel = Some(EditChannel {
        server_id: server_id.to_string(),
        channel_id: ch.id.clone(),
        name: ch.name.clone(),
        topic: ch.topic.clone().unwrap_or_default(),
        slowmode: ch.slowmode_seconds,
        busy: false,
    });
}

/// The save came back: closes on success, lets the user retry otherwise
/// (the toast says which).
pub fn saved(app: &mut DissonanceApp, server_id: &str, ok: bool) {
    if let Some(e) = app.edit_channel.as_mut().filter(|e| e.busy && e.server_id == server_id) {
        if ok {
            app.edit_channel = None;
        } else {
            e.busy = false;
        }
    }
}

pub fn dialog(app: &mut DissonanceApp, ctx: &Context) {
    let Some(mut e) = app.edit_channel.take() else { return };
    let Some(ch) = app.store.server_detail(&e.server_id).and_then(|d| d.channels.iter().find(|c| c.id == e.channel_id).cloned()) else {
        return; // deleted meanwhile
    };
    let p = theme::pal();
    let accent = match ch.channel_type.as_str() {
        "voice" => crate::theme::pal().green,
        "polls" => crate::theme::pal().yellow,
        _ => crate::theme::pal().accent,
    };
    let icon = match ch.channel_type.as_str() {
        "voice" => icons::VOLUME_2,
        "polls" => icons::CHART_COLUMN,
        _ => icons::HASH,
    };
    let kind_key = match ch.channel_type.as_str() {
        "voice" => "channel.kind.voice",
        "polls" => "channel.kind.polls",
        _ => "channel.kind.text",
    };
    let line = theme::shade(p.rail_bg, 1.25);
    let field_bg = p.rail;
    let mut close = false;
    let mut save = false;
    let mut delete = false;

    let name = e.name.trim().to_string();
    let topic = e.topic.trim().to_string();
    let name_changed = !ch.is_default && name != ch.name;
    let topic_changed = topic != ch.topic.as_deref().unwrap_or("").trim();
    let slowmode_changed = e.slowmode != ch.slowmode_seconds;
    let can_save = !name.is_empty() && (name_changed || topic_changed || slowmode_changed) && !e.busy;

    let m = egui::Modal::new(egui::Id::new("edit_channel"))
        .frame(Frame::NONE.fill(p.column).corner_radius(crate::theme::cr(18)).stroke(Stroke::new(1.0_f32, p.surface)))
        .show(ctx, |ui| {
            ui.set_width(W);
            ui.spacing_mut().item_spacing.y = 0.0;

            // Header: the kind's colour glowing from the top left.
            let (head, _) = ui.allocate_exact_size(Vec2::new(W, 68.0), Sense::hover());
            ui.painter().add(super::game_card::wash(head.shrink(1.0), CornerRadius { nw: 17, ne: 17, sw: 0, se: 0 }, |x, y| {
                let d = ((x * 1.0 / 1.2).powi(2) + (y / 1.4).powi(2)).sqrt();
                accent.gamma_multiply(0.15 * (1.0 - d / 0.6).clamp(0.0, 1.0))
            }));
            ui.painter().hline(head.x_range(), head.bottom(), Stroke::new(1.0_f32, line));
            let chip = Rect::from_min_size(egui::pos2(head.left() + 16.0, head.center().y - 18.0), Vec2::splat(36.0));
            ui.painter().rect_filled(chip, crate::theme::cr(11), accent.gamma_multiply(0.13));
            ui.painter().text(chip.center(), Align2::CENTER_CENTER, icon, FontId::proportional(18.0), accent);
            let tx = chip.right() + 10.0;
            ui.painter().text(egui::pos2(tx, head.center().y - 8.0), Align2::LEFT_CENTER, t("channel.edit"), theme::strong_font(15.0), p.text);
            ui.painter().text(egui::pos2(tx, head.center().y + 10.0), Align2::LEFT_CENTER, t(kind_key), FontId::proportional(11.5), p.text_faint);
            let x = Rect::from_center_size(egui::pos2(head.right() - 16.0 - 14.0, head.center().y), Vec2::splat(28.0));
            let xr = ui.interact(x, ui.id().with("edit_channel_close"), Sense::click());
            ui.painter().rect_filled(x, crate::theme::cr(8), p.rail_bg);
            ui.painter().text(x.center(), Align2::CENTER_CENTER, icons::X, FontId::proportional(14.0), if xr.hovered() { p.text } else { p.text_muted });
            if xr.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("common.close")).clicked() {
                close = true;
            }

            Frame::NONE.inner_margin(Margin::same(16)).show(ui, |ui| {
                ui.set_width(W - 32.0);
                // Name, with the channel's icon; fixed for the default channel.
                label(ui, t("channel.name"));
                let id = ui.id().with("edit_channel_name");
                let focused = ui.memory(|m| m.has_focus(id));
                Frame::NONE
                    .fill(field_bg)
                    .stroke(Stroke::new(if focused { 1.5_f32 } else { 1.0 }, if focused { p.accent } else { p.surface }))
                    .corner_radius(crate::theme::cr(10))
                    .inner_margin(Margin::symmetric(12, 10))
                    .multiply_with_opacity(if ch.is_default { 0.6 } else { 1.0 })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(icon).size(15.0).color(accent));
                            let edit = egui::TextEdit::singleline(&mut e.name)
                                .id(id)
                                .char_limit(NAME_MAX)
                                .frame(false)
                                .font(theme::strong_font(13.0))
                                .desired_width(f32::INFINITY);
                            let r = ui.add_enabled(!ch.is_default, edit);
                            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                save = true;
                            }
                        });
                    });
                if ch.is_default {
                    ui.add_space(6.0);
                    ui.label(RichText::new(t("channel.defaultName")).size(10.5).color(p.text_faint));
                }
                ui.add_space(14.0);

                // Topic, up to 1024 characters.
                label(ui, t("channel.topic"));
                let tid = ui.id().with("edit_channel_topic");
                let tfocused = ui.memory(|m| m.has_focus(tid));
                Frame::NONE
                    .fill(field_bg)
                    .stroke(Stroke::new(if tfocused { 1.5_f32 } else { 1.0 }, if tfocused { p.accent } else { p.surface }))
                    .corner_radius(crate::theme::cr(10))
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut e.topic)
                                .id(tid)
                                .char_limit(TOPIC_MAX)
                                .frame(false)
                                .desired_rows(3)
                                .font(FontId::proportional(12.5))
                                .text_color(crate::theme::pal().text_normal)
                                .hint_text(RichText::new(t("channel.topicPlaceholder")).color(crate::theme::pal().text_faint))
                                .desired_width(f32::INFINITY),
                        );
                    });
                ui.add_space(6.0);
                ui.label(RichText::new(t("channel.topicHint")).size(10.5).color(p.text_faint));

                // Slow mode, text channels only (the web's picker).
                if ch.channel_type == "text" {
                    ui.add_space(14.0);
                    label(ui, t("channel.slowmode"));
                    let choices: Vec<widgets::Choice> = SLOWMODE_OPTIONS
                        .iter()
                        .map(|&s| widgets::Choice { icon: None, label: slowmode_label(s), current: s == e.slowmode })
                        .collect();
                    let current = slowmode_label(e.slowmode);
                    if let Some(i) = widgets::dropdown(ui, "edit_channel_slowmode", ui.available_width(), 38.0, Some(icons::TIMER), &current, &choices, true) {
                        e.slowmode = SLOWMODE_OPTIONS[i];
                    }
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(RichText::new(t("channel.slowmodeHint")).size(10.5).color(p.text_faint)).wrap());
                }

                // Delete, apart and red (not the default channel).
                if !ch.is_default {
                    ui.add_space(14.0);
                    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
                    let red = crate::theme::pal().red;
                    ui.painter().rect(row, crate::theme::cr(11), red.gamma_multiply(0.07), Stroke::new(1.0_f32, red.gamma_multiply(0.2)), egui::StrokeKind::Inside);
                    ui.painter().text(egui::pos2(row.left() + 12.0, row.center().y), Align2::LEFT_CENTER, t("channel.deleteThis"), theme::strong_font(12.0), crate::theme::pal().text_normal);
                    let key = Rect::from_center_size(egui::pos2(row.right() - 12.0 - 14.0, row.center().y), Vec2::splat(28.0));
                    let kr = ui.interact(key, ui.id().with("edit_channel_delete"), Sense::click());
                    if kr.hovered() {
                        ui.painter().rect_filled(key, crate::theme::cr(8), red);
                    }
                    let fg = if kr.hovered() { Color32::WHITE } else { crate::theme::pal().text_danger };
                    ui.painter().text(key.center(), Align2::CENTER_CENTER, icons::TRASH_2, FontId::proportional(14.0), fg);
                    if kr.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("serverSettings.channels.delete")).clicked() {
                        delete = true;
                    }
                }
            });

            // Save (wide) and Cancel.
            Frame::NONE.inner_margin(Margin { left: 16, right: 16, top: 0, bottom: 16 }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let cancel_label = ui.painter().layout_no_wrap(t("common.cancel").to_string(), theme::strong_font(13.0), Color32::WHITE);
                    let cancel_w = cancel_label.size().x + 32.0;
                    let save_w = ui.available_width() - cancel_w - 8.0;
                    let (sr, sresp) = ui.allocate_exact_size(Vec2::new(save_w, 38.0), Sense::click());
                    let fill = if can_save && sresp.hovered() { p.accent_hover } else { p.accent };
                    ui.painter().rect_filled(sr, crate::theme::cr(11), fill.gamma_multiply(if can_save { 1.0 } else { 0.5 }));
                    let label = t(if e.busy { "common.saving" } else { "common.save" });
                    ui.painter().text(sr.center(), Align2::CENTER_CENTER, label, theme::strong_font(13.0), Color32::WHITE.gamma_multiply(if can_save { 1.0 } else { 0.6 }));
                    if can_save && sresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        save = true;
                    }
                    let (cr, cresp) = ui.allocate_exact_size(Vec2::new(cancel_w, 38.0), Sense::click());
                    ui.painter().rect_filled(cr, crate::theme::cr(11), if cresp.hovered() { p.input_bg } else { p.surface });
                    ui.painter().galley(cr.center() - cancel_label.size() / 2.0, cancel_label, crate::theme::pal().text_normal);
                    if cresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        close = true;
                    }
                });
            });
        });

    if save && can_save {
        e.busy = true;
        let _ = app.cmd_tx.send(Cmd::UpdateChannel {
            server_id: e.server_id.clone(),
            channel_id: e.channel_id.clone(),
            name: name_changed.then(|| name.clone()),
            topic: topic_changed.then(|| (!topic.is_empty()).then(|| topic.clone())),
            slowmode: slowmode_changed.then_some(e.slowmode),
        });
    }
    if delete {
        app.confirm = Some(Confirm::DeleteChannel(e.server_id.clone(), ch.id.clone(), ch.name.clone()));
        return;
    }
    if close || (m.should_close() && !e.busy) {
        return;
    }
    app.edit_channel = Some(e);
}

/// A field's small uppercase label.
fn label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(theme::strong_font(10.0)).color(theme::text_faint()));
    ui.add_space(6.0);
}
