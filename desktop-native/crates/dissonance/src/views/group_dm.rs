//! Group DMs in the app (web `components/dm`): a group's picture,
//! and the side panel with its name, icon and people. The rules (who may
//! remove, what a conversation is called) are in `dissonance_core::group_dm`.

use crate::widgets::Tip as _;
use crate::app::DissonanceApp;
use crate::i18n::{t, tf};
use crate::widgets::{self, Avatar, Btn, IconButton, Kind};
use crate::{icons, theme};
use dissonance_core::group_dm;
use dissonance_core::models::Conversation;
use dissonance_core::Cmd;
use egui::{Align, Align2, Context, FontId, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke, Vec2};

/// A conversation's name as I see it (a group's name or its people; the other person).
pub fn title(app: &DissonanceApp, conv: &Conversation) -> String {
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    group_dm::title(conv, &me)
}

/// A group's picture: its icon, or the group glyph on the accent when it has none.
pub fn avatar<'a>(app: &DissonanceApp, conv: &'a Conversation, title: &'a str, size: f32) -> Avatar<'a> {
    Avatar::new(title, &conv.id, size).url(super::media_url(app, conv.icon_url.as_deref())).glyph(icons::USERS)
}

/// "4 members".
pub fn members_label(conv: &Conversation) -> String {
    tf("dm.group.members", &[("n", &conv.members.len().to_string())])
}

/// The open conversation when it is a group.
pub fn open_group(app: &DissonanceApp) -> Option<Conversation> {
    let id = app.store.active_channel().conversation_id?;
    app.store.dms().into_iter().find(|c| c.id == id && c.is_group())
}

/// The panel on the right of a group DM (web `GroupPanel`): icon and name,
/// which any member changes, then the people. The owner removes others;
/// anyone leaves.
pub fn panel(app: &mut DissonanceApp, ctx: &Context, conv: &Conversation) {
    let p = theme::pal();
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    let name = group_dm::title(conv, &me);
    egui::SidePanel::right("group_members")
        .exact_width(256.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(theme::column()))
        .show(ctx, |ui| {
            let r = ui.max_rect();
            ui.painter().vline(r.left() + 0.5, r.y_range(), Stroke::new(1.0_f32, theme::line()));
            ui.spacing_mut().item_spacing.y = 0.0;

            // "MEMBERS — 4/10" and the key that closes the panel, 48 px like every header.
            Frame::NONE.inner_margin(Margin::symmetric(12, 0)).show(ui, |ui| {
                ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 48.0), Layout::left_to_right(Align::Center), |ui| {
                    let count = tf("dm.group.membersCount", &[("n", &conv.members.len().to_string()), ("max", &group_dm::MAX_MEMBERS.to_string())]);
                    ui.label(RichText::new(count.to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(IconButton::new(icons::X, t("common.close")).size(24.0, 16.0)).clicked() {
                            app.group_panel = false;
                        }
                    });
                });
            });
            let line = ui.cursor().top();
            ui.painter().hline(r.x_range(), line, Stroke::new(1.0_f32, theme::line()));

            // The icon and the name.
            Frame::NONE.inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let (at, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                    avatar(app, conv, &name, 48.0).square().paint_at(ui, at);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.add_space(6.0);
                        if link(ui, icons::IMAGE_PLUS, t("dm.group.changeIcon"), p.link).clicked() {
                            if let Some(path) = rfd::FileDialog::new().add_filter("image", &["png", "jpg", "jpeg", "gif", "webp"]).pick_file() {
                                let _ = app.cmd_tx.send(Cmd::SetGroupIcon { conversation_id: conv.id.clone(), path: Some(path) });
                            }
                        }
                        if conv.icon_url.is_some() && link(ui, icons::TRASH_2, t("dm.group.removeIcon"), p.text_faint).clicked() {
                            let _ = app.cmd_tx.send(Cmd::SetGroupIcon { conversation_id: conv.id.clone(), path: None });
                        }
                    });
                });
                ui.add_space(10.0);
                name_field(app, ui, conv);
            });
            let line = ui.cursor().top();
            ui.painter().hline(r.x_range(), line, Stroke::new(1.0_f32, theme::line()));

            // The people, with what I can do at the bottom.
            let footer = 96.0;
            ScrollArea::vertical().auto_shrink([false, false]).max_height((ui.available_height() - footer).max(60.0)).show(ui, |ui| {
                Frame::NONE.inner_margin(Margin::symmetric(8, 8)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for m in &conv.members {
                        member_row(app, ui, conv, m, &me);
                    }
                });
            });
            let line = ui.cursor().top();
            ui.painter().hline(r.x_range(), line, Stroke::new(1.0_f32, theme::line()));
            Frame::NONE.inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                let full = group_dm::room_left(conv) == 0;
                let add = format!("{}  {}", icons::USER_PLUS, t("dm.group.addPeople"));
                let resp = ui.add_sized([ui.available_width(), 32.0], Btn::secondary(&add).enabled(!full));
                let resp = if full { resp.tip(tf("dm.group.full", &[("max", &group_dm::MAX_MEMBERS.to_string())])) } else { resp };
                if resp.clicked() && !full {
                    app.new_dm = Some(crate::app::NewDm::adding_to(&conv.id));
                }
                // Leaving can't be undone by yourself: a second click confirms.
                let confirm_id = egui::Id::new(("group_leave", &conv.id));
                let confirming = ui.data(|d| d.get_temp::<bool>(confirm_id)).unwrap_or(false);
                let label = format!("{}  {}", icons::LOG_OUT, t(if confirming { "dm.group.leaveConfirm" } else { "dm.group.leave" }));
                let leave = ui.add_sized([ui.available_width(), 32.0], Btn::new(&label, if confirming { Kind::Danger } else { Kind::DangerText }));
                if leave.clicked() {
                    if confirming {
                        let _ = app.cmd_tx.send(Cmd::RemoveGroupMember { conversation_id: conv.id.clone(), user_id: me.clone() });
                    }
                    ui.data_mut(|d| d.insert_temp(confirm_id, !confirming));
                } else if confirming && ui.input(|i| i.pointer.any_click()) {
                    // A click anywhere else takes the question back.
                    ui.data_mut(|d| d.insert_temp(confirm_id, false));
                }
            });
        });
}

/// A small text link with an icon before it.
fn link(ui: &mut egui::Ui, icon: &str, text: &str, color: egui::Color32) -> egui::Response {
    let resp = ui.add(egui::Label::new(RichText::new(format!("{icon}  {text}")).size(12.0).color(color)).sense(Sense::click()));
    if resp.hovered() {
        ui.painter().hline(resp.rect.x_range(), resp.rect.bottom(), Stroke::new(1.0_f32, color));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The group's name, saved on Enter or when the field loses the keyboard.
fn name_field(app: &mut DissonanceApp, ui: &mut egui::Ui, conv: &Conversation) {
    let saved = conv.name.clone().unwrap_or_default();
    // The text being typed, kept while this group's field is in use.
    let mut draft = match &app.group_name {
        Some((id, text)) if *id == conv.id => text.clone(),
        _ => saved.clone(),
    };
    let resp = widgets::text_field(ui, &mut draft, t("dm.group.namePlaceholder"), None);
    if draft.chars().count() > group_dm::MAX_NAME {
        draft = draft.chars().take(group_dm::MAX_NAME).collect();
    }
    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if resp.lost_focus() || enter {
        if draft.trim() != saved.trim() {
            let _ = app.cmd_tx.send(Cmd::RenameGroupDm { conversation_id: conv.id.clone(), name: draft.trim().to_string() });
        }
        app.group_name = None;
    } else if resp.has_focus() || draft != saved {
        app.group_name = Some((conv.id.clone(), draft));
    }
}

fn member_row(app: &mut DissonanceApp, ui: &mut egui::Ui, conv: &Conversation, m: &dissonance_core::models::DmUser, me: &str) {
    let p = theme::pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
    let hovered = resp.hovered() || ui.rect_contains_pointer(rect);
    if hovered {
        ui.painter().rect_filled(rect, crate::theme::cr(6), p.hover_bg.gamma_multiply(0.5));
    }
    let status = super::status_of(app, &m.id).or_else(|| (!m.status.is_empty()).then(|| m.status.clone()));
    let at = egui::Rect::from_min_size(egui::pos2(rect.left() + 8.0, rect.center().y - 16.0), Vec2::splat(32.0));
    Avatar::new(&m.display_name, &m.id, 32.0).url(super::media_url(app, m.avatar_url.as_deref())).square().paint_at(ui, at);
    let cutout = if hovered { theme::shade(p.hover_bg, 0.75) } else { p.column };
    widgets::paint_status(ui, at, widgets::status_color(status.as_deref()), cutout, super::is_mobile(app, &m.id));

    let owner = conv.owner_id.as_deref() == Some(m.id.as_str());
    let removable = group_dm::can_remove(conv, me, &m.id);
    let x = at.right() + 10.0;
    let max_w = rect.right() - x - if owner { 26.0 } else { 8.0 } - if removable { 30.0 } else { 0.0 };
    let name = widgets::elided(ui, &m.display_name, theme::strong_font(13.0), if owner { p.yellow } else { p.text }, max_w);
    let (name_w, name_h) = (name.size().x, name.size().y);
    ui.painter().galley(egui::pos2(x, rect.center().y - name_h / 2.0), name, p.text);
    if owner {
        let crown = egui::Rect::from_center_size(egui::pos2(x + name_w + 13.0, rect.center().y), Vec2::splat(16.0));
        ui.painter().text(crown.center(), Align2::CENTER_CENTER, icons::CROWN, FontId::proportional(13.0), p.yellow);
        ui.interact(crown, ui.make_persistent_id(("group_owner", &m.id)), Sense::hover()).tip(t("dm.group.owner"));
    }
    // "Remove from group", for the owner, while the pointer is on the row.
    if removable && hovered {
        let key = egui::Rect::from_center_size(egui::pos2(rect.right() - 18.0, rect.center().y), Vec2::splat(26.0));
        if ui.put(key, IconButton::new(icons::USER_MINUS, t("dm.group.remove")).size(26.0, 15.0).tone(widgets::Tone::QuietDanger)).clicked() {
            let _ = app.cmd_tx.send(Cmd::RemoveGroupMember { conversation_id: conv.id.clone(), user_id: m.id.clone() });
        }
    }
}
