//! Modal dialogs: create/join a server, invite friends, quick switcher.

use crate::app::{Confirm, DissonanceApp, InviteDialog, ServerDialog, Switcher};
use crate::widgets::{self, Avatar, IconButton};
use crate::i18n::{t, tf};
use crate::{icons, theme};
use dissonance_core::Cmd;
use egui::{Align, Align2, Color32, Context, CornerRadius, FontId, Frame, Key, Layout, Margin, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
use std::time::{Duration, Instant};

pub(crate) fn dialog_frame() -> Frame {
    let p = theme::pal();
    Frame::NONE.fill(p.surface).corner_radius(crate::theme::cr(12)).stroke(Stroke::new(1.0_f32, p.border)).inner_margin(Margin::same(24))
}

fn title(ui: &mut Ui, text: &str, sub: &str) {
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(text).font(theme::strong_font(20.0)).color(theme::text()));
        if !sub.is_empty() {
            ui.label(theme::muted(sub));
        }
    });
    ui.add_space(20.0);
}

fn field_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(theme::strong_font(11.0)).color(theme::text_faint()));
    ui.add_space(4.0);
}

/// How many days a new server's trial lasts, where the instance charges for hosting and
/// offers one (`/api/health`); `None` elsewhere. A session restored from a saved sign-in
/// never saw the start page's check of the instance, so it is asked here, once.
fn trial_days(app: &mut DissonanceApp) -> Option<u64> {
    use dissonance_core::store::ServerHealth;
    let url = app.store.base_url()?;
    match app.store.server_health(&url) {
        ServerHealth::Online(info) => info.trial_days.filter(|days| *days > 0),
        ServerHealth::Unknown => {
            app.store.set_server_health(&url, ServerHealth::Checking);
            let _ = app.cmd_tx.send(Cmd::CheckServer { url });
            None
        }
        _ => None,
    }
}

/// The option to start a new server with a trial of the paid plan, ticked unless the
/// owner says no (web `CreateServerForm`): the whole card is the key.
fn trial_option(ui: &mut Ui, on: &mut bool, days: u64) {
    let p = theme::pal();
    let card = Frame::NONE
        .fill(p.main_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(crate::theme::cr(8))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                // The web's 16 px box in the accent (the calendar's guest list draws the same).
                let (slot, _) = ui.allocate_exact_size(Vec2::new(16.0, 18.0), Sense::hover());
                let tick = egui::Rect::from_center_size(slot.center(), Vec2::splat(16.0));
                if *on {
                    ui.painter().rect_filled(tick, crate::theme::cr(4), p.accent);
                    ui.painter().text(tick.center(), Align2::CENTER_CENTER, icons::CHECK, FontId::proportional(11.0), p.accent_text);
                } else {
                    ui.painter().rect_stroke(tick, crate::theme::cr(4), Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let option = tf("rail.trialOption", &[("days", &days.to_string())]);
                    ui.add(egui::Label::new(RichText::new(option).font(theme::strong_font(14.0)).color(p.text)).wrap().selectable(false));
                    ui.add(egui::Label::new(RichText::new(t("rail.trialHint")).size(12.0).color(p.text_faint)).wrap().selectable(false));
                });
            });
        });
    if card.response.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *on = !*on;
    }
}

fn input(ui: &mut Ui, value: &mut String, hint: &str) -> egui::Response {
    let p = theme::pal();
    Frame::NONE
        .fill(p.main_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(crate::theme::cr(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| ui.add(egui::TextEdit::singleline(value).frame(false).hint_text(hint).desired_width(f32::INFINITY)))
        .inner
}

fn primary(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    let p = theme::pal();
    let b = egui::Button::new(RichText::new(text).font(theme::strong_font(14.0)).color(p.accent_text))
        .fill(p.accent)
        .corner_radius(crate::theme::cr(8))
        .min_size(Vec2::new(ui.available_width(), 42.0));
    // Centered label (the button is wider than its text).
    ui.with_layout(Layout::top_down(Align::Center).with_cross_justify(true), |ui| ui.add_enabled(enabled, b)).inner
}

fn secondary(ui: &mut Ui, text: impl Into<egui::WidgetText>) -> egui::Response {
    let p = theme::pal();
    let b = egui::Button::new(text)
        .fill(p.main_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(crate::theme::cr(8))
        .min_size(Vec2::new(ui.available_width(), 42.0));
    ui.with_layout(Layout::top_down(Align::Center).with_cross_justify(true), |ui| ui.add(b)).inner
}

// ---------------------------------------------------------------------------
// Create / join server
// ---------------------------------------------------------------------------

pub fn server_dialog(app: &mut DissonanceApp, ctx: &Context) {
    let Some(mut state) = app.server_dialog.clone() else { return };
    let mut close = false;
    let m = egui::Modal::new(egui::Id::new("server_dialog")).frame(dialog_frame()).show(ctx, |ui| {
        ui.set_width(400.0);
        let p = theme::pal();
        match &mut state {
            ServerDialog::Choose => {
                title(ui, t("rail.createTitle"), t("rail.createHint"));
                if primary(ui, t("rail.createMine"), true).clicked() {
                    state = ServerDialog::Create { name: String::new(), busy: false, error: None, trial: true };
                }
                ui.add_space(12.0);
                let mut job = egui::text::LayoutJob::default();
                job.append(icons::COMPASS, 0.0, egui::TextFormat::simple(FontId::proportional(16.0), p.green));
                job.append(&format!("   {}", t("rail.joinWithInvite")), 0.0, egui::TextFormat::simple(theme::strong_font(14.0), p.text));
                if secondary(ui, job).clicked() {
                    state = ServerDialog::Join { code: String::new(), busy: false, error: None };
                }
            }
            ServerDialog::Create { name, busy, error, trial } => {
                title(ui, t("rail.createTitle"), t("rail.nameHint"));
                field_label(ui, t("rail.serverName"));
                let edit = input(ui, name, t("rail.serverNamePlaceholder"));
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if let Some(e) = error {
                    ui.label(RichText::new(e.as_str()).size(12.0).color(p.red));
                }
                // Where hosting is charged, a new server can start with a trial of the paid
                // plan (docs/hosting-plans.md). Offered ticked; the owner may start on free.
                let trial_days = trial_days(app);
                if let Some(days) = trial_days {
                    ui.add_space(12.0);
                    trial_option(ui, trial, days);
                }
                ui.add_space(16.0);
                let ok = !name.trim().is_empty() && !*busy;
                if (primary(ui, t(if *busy { "common.creating" } else { "rail.createButton" }), ok).clicked() || (enter && ok)) && ok {
                    *busy = true;
                    *error = None;
                    let _ = app.cmd_tx.send(Cmd::CreateServer { name: name.trim().chars().take(100).collect(), trial: trial_days.map(|_| *trial) });
                }
                if name.trim().is_empty() && edit.lost_focus() && !enter {
                    *error = Some(t("rail.nameRequired").into());
                }
            }
            ServerDialog::Join { code, busy, error } => {
                title(ui, t("rail.joinTitle"), t("rail.joinHint"));
                field_label(ui, t("rail.inviteLabel"));
                let edit = input(ui, code, "https://your-server/app/invite/aBcDeF");
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if let Some(e) = error {
                    ui.label(RichText::new(e.as_str()).size(12.0).color(p.red));
                }
                ui.add_space(16.0);
                let ok = !code.trim().is_empty() && !*busy;
                if (primary(ui, t(if *busy { "rail.joining" } else { "rail.joinButton" }), ok).clicked() || (enter && ok)) && ok {
                    *busy = true;
                    *error = None;
                    // A full link: only the part after the last slash is the code. A link of
                    // another instance joins there, as a guest (docs/federation.md 7.1).
                    app.join_invite(code);
                }
            }
        }
        if !matches!(state, ServerDialog::Choose) {
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                if ui.add(egui::Button::new(theme::muted(t("common.back"))).frame(false)).clicked() {
                    state = ServerDialog::Choose;
                }
            });
        }
        let _ = &mut close;
    });
    if m.should_close() {
        app.server_dialog = None;
    } else if app.server_dialog.is_some() {
        // Keep edits unless an event replaced the dialog meanwhile.
        app.server_dialog = Some(state);
    }
}

// ---------------------------------------------------------------------------
// Invite friends
// ---------------------------------------------------------------------------

pub fn invite_dialog(app: &mut DissonanceApp, ctx: &Context) {
    let Some(mut d) = app.invite_dialog.clone() else { return };
    let p = theme::pal();
    let server = app.store.servers().into_iter().find(|s| s.id == d.server_id);
    let server_name = server.as_ref().map(|s| s.name.clone()).unwrap_or_default();
    let detail = app.store.server_detail(&d.server_id);
    let first_channel = detail
        .as_ref()
        .and_then(|dt| dt.channels.iter().find(|c| c.channel_type == "text").map(|c| c.name.clone()));
    // First invite that still works (not expired, not used up).
    let invite = app.store.invites(&d.server_id).into_iter().find(super::usable_invite);
    let link = invite.as_ref().map(|i| {
        format!("{}/app/invite/{}", app.store.base_url().unwrap_or_default().trim_end_matches('/'), i.code)
    });
    // Say what this link actually does, not a hardcoded promise.
    let footer = invite.as_ref().map(|i| {
        let expiry = match super::parse_time(&i.expires_at) {
            Some(when) => tf("invite.footerExpires", &[("date", &crate::i18n::date(&when, crate::i18n::DateStyle::Medium))]),
            None => t("invite.footerNever").to_string(),
        };
        match i.max_uses {
            Some(m) => tf("invite.footerUses", &[("expiry", expiry.trim_end_matches('.')), ("uses", &i.uses.to_string()), ("max", &m.to_string())]),
            None => expiry,
        }
    });

    let mut close = false;
    let m = egui::Modal::new(egui::Id::new("invite_dialog"))
        .frame(Frame::NONE.fill(p.surface).corner_radius(crate::theme::cr(12)).stroke(Stroke::new(1.0_f32, p.border)))
        .show(ctx, |ui| {
            ui.set_width(448.0);
            Frame::NONE.inner_margin(Margin::same(20)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(tf("invite.title", &[("server", &server_name)])).font(theme::strong_font(16.0)).color(p.text));
                        if let Some(ch) = &first_channel {
                            ui.label(theme::faint(tf("invite.landInChannel", &[("channel", ch)])));
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if ui.add(IconButton::new(icons::X, t("common.close")).size(32.0, 16.0)).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(12.0);
                Frame::NONE.fill(p.main_bg).corner_radius(crate::theme::cr(8)).inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(icons::SEARCH).size(14.0).color(p.text_faint));
                        ui.add(egui::TextEdit::singleline(&mut d.search).frame(false).hint_text(t("invite.searchFriends")).desired_width(f32::INFINITY));
                    });
                });
            });

            let needle = d.search.trim().to_lowercase();
            let members: std::collections::HashSet<String> =
                detail.as_ref().map(|dt| dt.members.iter().map(|m| m.user_id.clone()).collect()).unwrap_or_default();
            let friends: Vec<_> = app
                .store
                .friends()
                .into_iter()
                .filter(|f| needle.is_empty() || f.display_name.to_lowercase().contains(&needle) || f.username.as_deref().is_some_and(|u| u.to_lowercase().contains(&needle)))
                .collect();
            ScrollArea::vertical().max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                Frame::NONE.inner_margin(Margin::symmetric(20, 4)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if friends.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(12.0);
                            ui.label(RichText::new(icons::USERS).size(32.0).color(p.text_faint));
                            ui.label(theme::muted(t("invite.noFriends")));
                            ui.add_space(12.0);
                        });
                    }
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for f in &friends {
                        // Web row: hover fill, 32 px photo, name over
                        // username, an 80×32 key on the right.
                        let (row, row_resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
                        if row_resp.hovered() {
                            ui.painter().rect_filled(row, crate::theme::cr(6), p.hover_bg.gamma_multiply(0.6));
                        }
                        let photo = egui::Rect::from_min_size(egui::pos2(row.left() + 4.0, row.center().y - 16.0), Vec2::splat(32.0));
                        Avatar::new(&f.display_name, &f.id, 32.0).url(super::media_url(app, f.avatar_url.as_deref())).paint_at(ui, photo);
                        let key = egui::Rect::from_min_size(egui::pos2(row.right() - 4.0 - 80.0, row.center().y - 16.0), Vec2::new(80.0, 32.0));
                        let text_x = photo.right() + 12.0;
                        let text_w = key.left() - 12.0 - text_x;
                        let name = widgets::elided(ui, &f.display_name, theme::strong_font(14.0), p.text, text_w);
                        let name_h = name.size().y;
                        match &f.username {
                            Some(u) => {
                                let user = widgets::elided(ui, &format!("@{u}"), FontId::proportional(11.0), p.text_faint, text_w);
                                let top = row.center().y - (name_h + user.size().y) / 2.0;
                                ui.painter().galley(egui::pos2(text_x, top), name, p.text);
                                ui.painter().galley(egui::pos2(text_x, top + name_h), user, p.text_faint);
                            }
                            None => ui.painter().galley(egui::pos2(text_x, row.center().y - name_h / 2.0), name, p.text),
                        }
                        let (label, enabled) = if members.contains(&f.id) {
                            (t("invite.member"), false)
                        } else if d.sent.contains(&f.id) {
                            (t("invite.sent"), false)
                        } else if d.busy.contains(&f.id) {
                            (t("invite.sending"), false)
                        } else {
                            (t("invite.invite"), link.is_some())
                        };
                        let resp = ui.interact(key, ui.id().with(("invite_friend", &f.id)), if enabled { Sense::click() } else { Sense::hover() });
                        let fill = if enabled && resp.hovered() { theme::shade(p.input_bg, 1.25) } else { p.input_bg };
                        ui.painter().rect_filled(key, crate::theme::cr(4), fill);
                        let color = if enabled { p.text } else { p.text_faint };
                        ui.painter().text(key.center(), Align2::CENTER_CENTER, label, theme::strong_font(12.0), color);
                        if enabled && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            if let Some(link) = &link {
                                d.busy.insert(f.id.clone());
                                let _ = app.cmd_tx.send(Cmd::DmUser {
                                    user_id: f.id.clone(),
                                    text: tf("invite.message", &[("server", &server_name), ("link", link)]),
                                });
                            }
                        }
                    }
                });
            });

            widgets::hline(ui);
            Frame::NONE.inner_margin(Margin { left: 20, right: 20, top: 16, bottom: 20 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(t("invite.orLink")).font(theme::strong_font(13.0)).color(p.text));
                ui.add_space(8.0);
                // Web: the link in a dark row with Copy inside it (p-1 pl-3);
                // the link is cut before the key, never under it.
                let (field, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
                ui.painter().rect_filled(field, crate::theme::cr(6), p.rail_bg);
                let key = egui::Rect::from_min_size(egui::pos2(field.right() - 4.0 - 80.0, field.top() + 4.0), Vec2::new(80.0, 32.0));
                let shown = link.clone().unwrap_or_else(|| t("invite.generating").into());
                let text_w = key.left() - 8.0 - (field.left() + 12.0);
                let g = widgets::elided(ui, &shown, FontId::proportional(13.0), if link.is_some() { p.text } else { p.text_faint }, text_w);
                ui.painter().galley(egui::pos2(field.left() + 12.0, field.center().y - g.size().y / 2.0), g, p.text);
                let copied = d.copied_at.is_some_and(|t| t.elapsed() < Duration::from_secs(2));
                let resp = ui.interact(key, ui.id().with("invite_copy"), if link.is_some() { Sense::click() } else { Sense::hover() });
                let bg = if copied { p.green } else if resp.hovered() && link.is_some() { theme::shade(p.accent, 0.9) } else { p.accent };
                ui.painter().rect_filled(key, crate::theme::cr(4), if link.is_some() { bg } else { bg.gamma_multiply(0.5) });
                ui.painter().text(key.center(), Align2::CENTER_CENTER, t(if copied { "invite.copiedShort" } else { "common.copy" }), theme::strong_font(12.0), Color32::WHITE);
                if link.is_some() && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    ui.ctx().copy_text(link.clone().unwrap_or_default());
                    d.copied_at = Some(Instant::now());
                }
                if copied {
                    ui.ctx().request_repaint_after(Duration::from_millis(200));
                }
                ui.add_space(4.0);
                if let Some(note) = &footer {
                    ui.label(theme::faint(note));
                }
            });
        });
    if close || m.should_close() {
        app.invite_dialog = None;
    } else if app.invite_dialog.is_some() {
        app.invite_dialog = Some(d);
    }
    let _ = InviteDialog::clone;
}

// ---------------------------------------------------------------------------
// Quick switcher (Ctrl+K)
// ---------------------------------------------------------------------------

enum Target {
    Server(String),
    Dm(String),
    Friend(String),
}

struct Item {
    title: String,
    sub: String,
    target: Target,
    avatar: Option<(String, Option<String>)>, // (seed, url)
    icon: (&'static str, Color32),
}

fn items(app: &DissonanceApp, query: &str) -> Vec<Item> {
    let p = theme::pal();
    let q = query.trim().to_lowercase();
    let mut out = Vec::new();
    for s in app.store.servers() {
        out.push(Item {
            title: s.name.clone(),
            sub: t("switcher.server").into(),
            target: Target::Server(s.id.clone()),
            avatar: None,
            icon: (icons::SERVER, p.accent),
        });
    }
    let mut dm_users = std::collections::HashSet::new();
    for c in app.store.dms() {
        if c.is_group() {
            // A group: its name (or its people) and how many they are.
            out.push(Item {
                title: super::group_dm::title(app, &c),
                sub: super::group_dm::members_label(&c),
                target: Target::Dm(c.id.clone()),
                avatar: c.icon_url.as_ref().map(|_| (c.id.clone(), super::media_url(app, c.icon_url.as_deref()))),
                icon: (icons::USERS, p.accent),
            });
            continue;
        }
        dm_users.insert(c.recipient.id.clone());
        let status = super::status_of(app, &c.recipient.id).unwrap_or_else(|| c.recipient.status.clone());
        out.push(Item {
            title: c.recipient.display_name.clone(),
            sub: tf("switcher.dm", &[("status", &super::status_label(Some(&status)))]),
            target: Target::Dm(c.id.clone()),
            avatar: Some((c.recipient.id.clone(), super::media_url(app, c.recipient.avatar_url.as_deref()))),
            icon: (icons::MESSAGE_SQUARE, p.text_muted),
        });
    }
    for f in app.store.friends() {
        if dm_users.contains(&f.id) {
            continue;
        }
        let status = super::status_of(app, &f.id).unwrap_or_else(|| f.status.clone());
        out.push(Item {
            title: f.display_name.clone(),
            sub: tf("switcher.friend", &[("status", &super::status_label(Some(&status)))]),
            target: Target::Friend(f.id.clone()),
            avatar: Some((f.id.clone(), super::media_url(app, f.avatar_url.as_deref()))),
            icon: (icons::USERS, p.green),
        });
    }
    if q.is_empty() {
        return out;
    }
    out.into_iter()
        .filter(|i| i.title.to_lowercase().contains(&q) || i.sub.to_lowercase().contains(&q))
        .collect()
}

pub fn quick_switcher(app: &mut DissonanceApp, ctx: &Context) {
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::K)) {
        app.switcher = if app.switcher.is_some() { None } else { Some(Switcher::default()) };
    }
    let Some(mut sw) = app.switcher.clone() else { return };
    let p = theme::pal();
    let list = items(app, &sw.query);
    if !list.is_empty() {
        sw.selected = sw.selected.min(list.len() - 1);
    }
    let mut go: Option<usize> = None;
    let mut close = false;
    ctx.input_mut(|i| {
        if i.consume_key(egui::Modifiers::NONE, Key::ArrowDown) && !list.is_empty() {
            sw.selected = (sw.selected + 1) % list.len();
        }
        if i.consume_key(egui::Modifiers::NONE, Key::ArrowUp) && !list.is_empty() {
            sw.selected = (sw.selected + list.len() - 1) % list.len();
        }
        if i.consume_key(egui::Modifiers::NONE, Key::Enter) && !list.is_empty() {
            go = Some(sw.selected);
        }
        if i.consume_key(egui::Modifiers::NONE, Key::Escape) {
            close = true;
        }
    });

    egui::Area::new(egui::Id::new("switcher_backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(ctx.screen_rect().min)
        .show(ctx, |ui| {
            let r = ctx.screen_rect();
            if ui.allocate_rect(r, Sense::click()).clicked() {
                close = true;
            }
            ui.painter().rect_filled(r, crate::theme::cr(0), Color32::from_black_alpha(160));
        });
    egui::Area::new(egui::Id::new("switcher"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 96.0))
        .show(ctx, |ui| {
            Frame::NONE
                .fill(p.surface)
                .corner_radius(crate::theme::cr(12))
                .stroke(Stroke::new(1.0_f32, p.border))
                .shadow(ui.visuals().window_shadow)
                .show(ui, |ui| {
                    ui.set_width(576.0_f32.min(ctx.screen_rect().width() - 32.0));
                    ui.spacing_mut().item_spacing.y = 0.0;
                    Frame::NONE.fill(p.main_bg).corner_radius(CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 }).inner_margin(Margin::symmetric(16, 14)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(icons::SEARCH).size(18.0).color(p.text_faint));
                            let edit = ui.add(
                                egui::TextEdit::singleline(&mut sw.query)
                                    .frame(false)
                                    .font(FontId::proportional(14.0))
                                    .hint_text(t("switcher.placeholder"))
                                    .desired_width(ui.available_width() - 44.0),
                            );
                            edit.request_focus();
                            if edit.changed() {
                                sw.selected = 0;
                            }
                            Frame::NONE.fill(p.input_bg).corner_radius(crate::theme::cr(4)).inner_margin(Margin::symmetric(6, 2)).show(ui, |ui| {
                                ui.label(RichText::new("ESC").font(theme::strong_font(10.0)).color(p.text_muted));
                            });
                        });
                    });
                    ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
                        Frame::NONE.inner_margin(Margin::same(8)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 4.0;
                            if list.is_empty() {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(16.0);
                                    ui.label(theme::muted(tf("switcher.noResults", &[("query", sw.query.trim())])));
                                    ui.add_space(16.0);
                                });
                            }
                            for (i, item) in list.iter().enumerate() {
                                let selected = i == sw.selected;
                                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
                                if selected {
                                    ui.painter().rect_filled(rect, crate::theme::cr(8), p.accent);
                                }
                                let fg = if selected { p.accent_text } else { p.text };
                                let sub_fg = if selected { p.accent_text.gamma_multiply(0.8) } else { p.text_faint };
                                let ix = rect.left() + 12.0;
                                match &item.avatar {
                                    Some((seed, url)) => {
                                        let av = egui::Rect::from_min_size(egui::pos2(ix, rect.center().y - 10.0), Vec2::splat(20.0));
                                        Avatar::new(&item.title, seed, 20.0).url(url.clone()).paint_at(ui, av);
                                    }
                                    None => {
                                        ui.painter().text(
                                            egui::pos2(ix + 10.0, rect.center().y),
                                            Align2::CENTER_CENTER,
                                            item.icon.0,
                                            FontId::proportional(16.0),
                                            if selected { p.accent_text } else { item.icon.1 },
                                        );
                                    }
                                }
                                ui.painter().text(egui::pos2(ix + 32.0, rect.center().y - 8.0), Align2::LEFT_CENTER, &item.title, FontId::proportional(14.0), fg);
                                ui.painter().text(egui::pos2(ix + 32.0, rect.center().y + 9.0), Align2::LEFT_CENTER, &item.sub, FontId::proportional(11.0), sub_fg);
                                ui.painter().text(egui::pos2(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, icons::ARROW_RIGHT, FontId::proportional(14.0), sub_fg);
                                if resp.hovered() {
                                    sw.selected = i;
                                }
                                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    go = Some(i);
                                }
                            }
                        });
                    });
                    Frame::NONE.fill(p.main_bg).corner_radius(CornerRadius { nw: 0, ne: 0, sw: 12, se: 12 }).inner_margin(Margin::symmetric(16, 8)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{} ↑ ↓", t("switcher.navigate"))).size(11.0).color(p.text_faint));
                            ui.add_space(12.0);
                            ui.label(RichText::new(format!("{} ↵", t("switcher.select"))).size(11.0).color(p.text_faint));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new("Dissonance").font(theme::strong_font(11.0)).color(p.accent));
                            });
                        });
                    });
                });
        });

    if let Some(i) = go {
        if let Some(item) = list.get(i) {
            app.call_view = false;
            match &item.target {
                Target::Server(id) => {
                    let _ = app.cmd_tx.send(Cmd::SelectServer { server_id: id.clone(), channel_id: None });
                }
                Target::Dm(id) => {
                    let _ = app.cmd_tx.send(Cmd::SelectDm { conversation_id: id.clone() });
                }
                Target::Friend(id) => {
                    let _ = app.cmd_tx.send(Cmd::OpenDm { user_id: id.clone() });
                }
            }
        }
        close = true;
    }
    app.switcher = if close { None } else { Some(sw) };
}

// ---------------------------------------------------------------------------
// Confirm (leave / delete server)
// ---------------------------------------------------------------------------

pub fn confirm_dialog(app: &mut DissonanceApp, ctx: &Context) {
    let Some(confirm) = app.confirm.clone() else { return };
    let p = theme::pal();
    let server_id = match &confirm {
        Confirm::LeaveServer(id) | Confirm::DeleteServer(id) | Confirm::DeleteChannel(id, _, _) | Confirm::TransferServer(id, _, _) => id.clone(),
        Confirm::AdminSetRole(..)
        | Confirm::AdminSuspend(..)
        | Confirm::AdminRevoke(..)
        | Confirm::AdminResetTwoFactor(..)
        | Confirm::RevokeAccountInvite(..)
        | Confirm::SignOutOtherSessions(..)
        | Confirm::SignOut
        | Confirm::BlockUser(..)
        | Confirm::EncryptConversation(..)
        | Confirm::DisableBackup
        | Confirm::DeleteThread(..)
        | Confirm::FederationRotateKey
        | Confirm::FederationTrustKey(..)
        | Confirm::FederationRemovePeer(..) => {
            String::new()
        }
        Confirm::KickMember(id, _, _)
        | Confirm::BanMember(id, _, _)
        | Confirm::Unban(id, _, _)
        | Confirm::DeleteRole(id, _, _)
        | Confirm::CancelRenewal(id, _, _) => id.clone(),
    };
    let name = app.store.servers().into_iter().find(|s| s.id == server_id).map(|s| s.name).unwrap_or_default();
    let (title_text, body, action) = match &confirm {
        Confirm::LeaveServer(_) => (
            tf("confirm.leave.title", &[("name", &name)]),
            t("confirm.leave.body").to_string(),
            t("sidebar.leave"),
        ),
        Confirm::DeleteServer(_) => (
            tf("confirm.deleteServer.title", &[("name", &name)]),
            t("confirm.deleteServer.body").to_string(),
            t("confirm.deleteServer.action"),
        ),
        Confirm::TransferServer(_, _, who) => (
            t("serverSettings.transfer.confirmTitle").to_string(),
            tf("serverSettings.transfer.confirm", &[("server", &name), ("name", who)]),
            t("serverSettings.transfer.confirmYes"),
        ),
        Confirm::DeleteChannel(_, _, ch) => (
            tf("confirm.deleteChannel.title", &[("channel", ch)]),
            t("confirm.deleteChannel.body").to_string(),
            t("confirm.deleteChannel.action"),
        ),
        Confirm::AdminSetRole(_, who, role) => (
            tf("admin.roleConfirm", &[("name", who), ("role", t(super::admin::role_key(role)))]),
            t("admin.roleMenuTip").to_string(),
            t(super::admin::set_role_key(role)),
        ),
        Confirm::AdminSuspend(_, who, true) => (
            t("admin.suspend").to_string(),
            tf("admin.suspendConfirm", &[("name", who)]),
            t("admin.suspend"),
        ),
        Confirm::AdminSuspend(_, who, false) => (
            t("admin.unsuspend").to_string(),
            tf("admin.unsuspendConfirm", &[("name", who)]),
            t("admin.unsuspend"),
        ),
        Confirm::DeleteThread(name) => (
            t("thread.delete").to_string(),
            tf("thread.deleteConfirm", &[("name", name)]),
            t("thread.delete"),
        ),
        Confirm::BlockUser(_, who) => (
            t("block.action").to_string(),
            tf("block.confirm", &[("name", who)]),
            t("block.action"),
        ),
        Confirm::SignOutOtherSessions(n) => (
            t("sessions.signOutOthers").to_string(),
            crate::i18n::tn("sessions.signOutOthersConfirm", *n as i64, &[]),
            t("sessions.signOutOthers"),
        ),
        Confirm::SignOut => (t("settings.signOut").to_string(), t("settings.signOutConfirm").to_string(), t("settings.signOut")),
        // What it protects and what it doesn't, in plain words, before it is turned on:
        // it cannot be turned off (docs/e2ee.md §3).
        Confirm::EncryptConversation(_) => {
            (t("e2ee.confirm.title").to_string(), t("e2ee.confirm.body").to_string(), t("e2ee.confirm.action"))
        }
        Confirm::DisableBackup => (t("e2ee.backup.off.title").to_string(), t("e2ee.backup.off.body").to_string(), t("e2ee.backup.turnOff")),
        Confirm::AdminResetTwoFactor(_, who) => (
            t("admin.resetTwoFactor").to_string(),
            tf("admin.resetTwoFactorConfirm", &[("name", who)]),
            t("admin.resetTwoFactor"),
        ),
        Confirm::FederationRotateKey => (
            t("admin.federation.rotate").to_string(),
            t("admin.federation.rotateConfirm").to_string(),
            t("admin.federation.rotate"),
        ),
        Confirm::FederationTrustKey(domain) => (
            t("admin.federation.trustKey").to_string(),
            tf("admin.federation.trustKeyConfirm", &[("domain", domain)]),
            t("admin.federation.trustKey"),
        ),
        Confirm::FederationRemovePeer(domain) => (
            t("admin.federation.remove").to_string(),
            tf("admin.federation.removeConfirm", &[("domain", domain)]),
            t("admin.federation.remove"),
        ),
        Confirm::AdminRevoke(_, who) => (
            tf("confirm.disconnect.title", &[("name", who)]),
            t("confirm.disconnect.body").to_string(),
            t("confirm.disconnect.action"),
        ),
        Confirm::RevokeAccountInvite(_, code) => (
            t("admin.invites.revoke").to_string(),
            tf("admin.invites.revokeConfirm", &[("code", code)]),
            t("admin.invites.revoke"),
        ),
        Confirm::KickMember(_, _, who) => (
            tf("moderation.kickTitle", &[("name", who)]),
            tf("moderation.kickBody", &[("server", &name)]),
            t("moderation.kickAction"),
        ),
        Confirm::BanMember(_, _, who) => (
            tf("moderation.banTitle", &[("name", who)]),
            tf("moderation.banBody", &[("server", &name)]),
            t("moderation.banAction"),
        ),
        Confirm::Unban(_, _, who) => (
            tf("serverSettings.bans.unbanTitle", &[("name", who)]),
            t("serverSettings.bans.unbanBody").to_string(),
            t("serverSettings.bans.unban"),
        ),
        Confirm::DeleteRole(_, _, role) => (
            tf("confirm.deleteRole.title", &[("role", role)]),
            t("confirm.deleteRole.body").to_string(),
            t("serverSettings.roles.delete"),
        ),
        Confirm::CancelRenewal(_, _, date) => (
            t("billing.cancel.button").to_string(),
            tf("billing.cancel.confirm", &[("date", date)]),
            t("billing.cancel.button"),
        ),
    };
    let mut done = false;
    let m = egui::Modal::new(egui::Id::new("confirm_dialog")).frame(dialog_frame()).show(ctx, |ui| {
        ui.set_width(400.0);
        ui.label(RichText::new(title_text).font(theme::strong_font(20.0)).color(p.text));
        ui.add_space(8.0);
        ui.add(egui::Label::new(RichText::new(body).color(p.text_muted)).wrap_mode(egui::TextWrapMode::Wrap));
        // Passing the server on: the seats I pay for here stay mine (docs/hosting-plans.md,
        // section 5), said before confirming. Nothing where hosting is not charged.
        if let Confirm::TransferServer(id, _, _) = &confirm {
            let billing = app.store.billing(id);
            if let Some((seats, until)) = billing.as_ref().and_then(|b| b.my_seats()) {
                let date = until
                    .and_then(|iso| super::parse_time(&Some(iso.to_string())))
                    .map(|at| crate::i18n::date(&at, crate::i18n::DateStyle::Medium))
                    .unwrap_or_else(|| "…".into());
                ui.add_space(12.0);
                Frame::NONE
                    .fill(p.rail)
                    .stroke(Stroke::new(1.0_f32, p.line))
                    .corner_radius(crate::theme::cr(8))
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let note = tf("billing.transferNote", &[("seats", &seats.to_string()), ("date", &date)]);
                        ui.add(egui::Label::new(RichText::new(note).size(12.0).color(p.text_normal)).wrap_mode(egui::TextWrapMode::Wrap));
                    });
            }
        }
        // Banning takes an optional reason, shown in the server's list of bans.
        if matches!(confirm, Confirm::BanMember(..)) {
            ui.add_space(14.0);
            ui.label(RichText::new(t("moderation.reasonOptional").to_uppercase()).font(theme::strong_font(10.0)).color(p.text_faint));
            ui.add_space(6.0);
            ui.add(
                egui::TextEdit::multiline(&mut app.ban_reason)
                    .char_limit(512)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text(RichText::new(t("moderation.reasonPlaceholder")).color(p.text_faint)),
            );
        }
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Kicking is orange, a role change in the accent, the rest red (web `ConfirmRemove`).
                let fill = match confirm {
                    Confirm::KickMember(..) => crate::theme::pal().moderation,
                    Confirm::AdminSetRole(..) => p.accent,
                    Confirm::TransferServer(..) => p.yellow,
                    Confirm::AdminSuspend(_, _, false) => p.green,
                    Confirm::Unban(..) | Confirm::EncryptConversation(..) => p.accent,
                    _ => p.red,
                };
                // Dark text on the yellow of a transfer (web `bg-warning text-bg-rail`).
                let text = if matches!(confirm, Confirm::TransferServer(..)) { p.rail } else { Color32::WHITE };
                let b = egui::Button::new(RichText::new(action).font(theme::strong_font(14.0)).color(text))
                    .fill(fill)
                    .corner_radius(crate::theme::cr(8))
                    .min_size(Vec2::new(140.0, 38.0));
                if ui.add(b).clicked() {
                    let cmd = match &confirm {
                        Confirm::LeaveServer(id) => Cmd::LeaveServer { server_id: id.clone() },
                        Confirm::DeleteServer(id) => Cmd::DeleteServer { server_id: id.clone() },
                        Confirm::TransferServer(id, user, who) => Cmd::TransferServer { server_id: id.clone(), user_id: user.clone(), name: who.clone() },
                        Confirm::DeleteChannel(id, ch, _) => Cmd::DeleteChannel { server_id: id.clone(), channel_id: ch.clone() },
                        Confirm::AdminSetRole(id, _, role) => Cmd::AdminSetRole { user_id: id.clone(), role: role.to_string() },
                        Confirm::AdminRevoke(id, _) => Cmd::AdminRevoke { user_id: id.clone() },
                        Confirm::FederationRotateKey => Cmd::FederationRotateKey,
                        Confirm::FederationTrustKey(domain) => Cmd::FederationTrustKey { domain: domain.clone() },
                        Confirm::FederationRemovePeer(domain) => Cmd::FederationRemovePeer { domain: domain.clone() },
                        Confirm::AdminResetTwoFactor(id, who) => Cmd::AdminResetTwoFactor { user_id: id.clone(), name: who.clone() },
                        Confirm::AdminSuspend(id, _, suspended) => Cmd::AdminSetSuspended { user_id: id.clone(), suspended: *suspended },
                        Confirm::RevokeAccountInvite(id, _) => Cmd::DeleteAccountInvite { id: id.clone() },
                        Confirm::SignOutOtherSessions(_) => Cmd::SignOutOtherSessions,
                        Confirm::SignOut => Cmd::Logout,
                        Confirm::EncryptConversation(id) => Cmd::EnableEncryption { conversation_id: id.clone() },
                        Confirm::DisableBackup => Cmd::DisableBackup,
                        Confirm::DeleteThread(_) => Cmd::DeleteThread,
                        Confirm::BlockUser(id, who) => Cmd::SetBlocked { user_id: id.clone(), name: who.clone(), blocked: true },
                        Confirm::KickMember(id, user, _) => Cmd::KickMember { server_id: id.clone(), user_id: user.clone() },
                        Confirm::BanMember(id, user, _) => {
                            Cmd::BanMember { server_id: id.clone(), user_id: user.clone(), reason: Some(app.ban_reason.trim().to_string()).filter(|r| !r.is_empty()) }
                        }
                        Confirm::Unban(id, user, who) => Cmd::Unban { server_id: id.clone(), user_id: user.clone(), name: who.clone() },
                        Confirm::DeleteRole(id, role, _) => Cmd::DeleteRole { server_id: id.clone(), role_id: role.clone() },
                        Confirm::CancelRenewal(id, subscription, _) => {
                            Cmd::CancelSubscription { server_id: id.clone(), subscription_id: subscription.clone() }
                        }
                    };
                    let _ = app.cmd_tx.send(cmd);
                    // Opened from assisted moderation's queue: the flag records the decision.
                    match &confirm {
                        Confirm::KickMember(id, user, _) => super::automod::after(app, id, user, "kick"),
                        Confirm::BanMember(id, user, _) => super::automod::after(app, id, user, "ban"),
                        _ => {}
                    }
                    if confirm == Confirm::SignOut {
                        super::settings::close(app);
                    }
                    done = true;
                }
                if ui.add(egui::Button::new(t("common.cancel")).frame(false).min_size(Vec2::new(0.0, 38.0))).clicked() {
                    done = true;
                }
            });
        });
    });
    if done || m.should_close() {
        app.confirm = None;
        app.ban_reason.clear();
        app.automod_after = None;
    }
}

// ---------------------------------------------------------------------------
// New message / add people: tick friends (web `FriendPickerModal`)
// ---------------------------------------------------------------------------

/// What the dialog does with the friends ticked.
enum PickFor {
    /// A new conversation: one friend opens the one-to-one DM, several create a group.
    New,
    /// More people for this group.
    Group(String),
    /// "Add people" in a one-to-one DM: a new group of the two of us (the
    /// other is this id) and who is ticked.
    WithFriend(String),
}

pub fn new_dm_dialog(app: &mut DissonanceApp, ctx: &Context) {
    use dissonance_core::group_dm;
    let Some(mut state) = app.new_dm.clone() else { return };
    let p = theme::pal();
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    let friends = app.store.friends();
    let conv = state.add_to.as_ref().and_then(|id| app.store.dms().into_iter().find(|c| &c.id == id));
    // Who isn't offered (already there), how many can be ticked, and what happens then.
    let (mode, exclude, max) = match &conv {
        Some(c) if c.is_group() => (PickFor::Group(c.id.clone()), c.members.iter().map(|m| m.id.clone()).collect::<Vec<_>>(), group_dm::room_left(c)),
        Some(c) => (PickFor::WithFriend(c.recipient.id.clone()), vec![c.recipient.id.clone(), me.clone()], group_dm::MAX_MEMBERS - 2),
        None => (PickFor::New, Vec::new(), group_dm::MAX_MEMBERS - 1),
    };
    let adding = !matches!(mode, PickFor::New);
    let offered: Vec<_> = friends.iter().filter(|f| !exclude.contains(&f.id)).cloned().collect();
    let needle = state.search.trim().to_lowercase();
    let shown: Vec<_> = offered
        .iter()
        .filter(|f| {
            needle.is_empty()
                || f.display_name.to_lowercase().contains(&needle)
                || f.email.as_deref().unwrap_or("").to_lowercase().contains(&needle)
        })
        .cloned()
        .collect();
    state.picked.retain(|id| offered.iter().any(|f| &f.id == id));
    let full = state.picked.len() >= max;
    let group = matches!(mode, PickFor::New) && state.picked.len() >= 2;
    let mut confirmed = false;
    let mut cancelled = false;
    // max-w-md, rounded-lg, p-5, the tertiary fill.
    let m = egui::Modal::new(egui::Id::new("new_dm_dialog"))
        .frame(Frame::NONE.fill(p.main_bg).corner_radius(crate::theme::cr(8)).stroke(Stroke::new(1.0_f32, p.border)).inner_margin(Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(408.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new(t(if adding { "dm.group.addPeople" } else { "dm.pickFriend" })).font(theme::strong_font(18.0)).color(p.text));
            ui.add_space(4.0);
            let hint = if adding {
                tf("dm.group.addHint", &[("n", &max.to_string())])
            } else {
                tf("dm.group.pickHint", &[("max", &(max + 1).to_string())])
            };
            ui.add(egui::Label::new(RichText::new(hint).size(12.0).color(p.text_faint)).wrap());
            ui.add_space(12.0);
            let edit = Frame::NONE
                .fill(p.rail_bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(crate::theme::cr(4))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.search)
                            .frame(false)
                            .font(egui::FontId::proportional(14.0))
                            .hint_text(RichText::new(t("dm.searchFriends")).color(p.text_faint))
                            .desired_width(f32::INFINITY),
                    )
                })
                .inner;
            if !edit.has_focus() && !edit.lost_focus() && ui.memory(|m| m.focused().is_none()) {
                edit.request_focus();
            }
            ui.add_space(12.0);
            if shown.is_empty() {
                ui.add_space(16.0);
                ui.vertical_centered(|ui| {
                    let key = if friends.is_empty() {
                        "dm.noFriends"
                    } else if offered.is_empty() {
                        "dm.group.noneLeft"
                    } else {
                        "dm.noFriendFound"
                    };
                    ui.label(RichText::new(t(key)).size(12.0).color(p.text_faint));
                });
                ui.add_space(16.0);
            } else {
                egui::ScrollArea::vertical().max_height(240.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for f in &shown {
                        let on = state.picked.contains(&f.id);
                        let enabled = on || !full;
                        // px-3 py-2 rows on the secondary fill: photo, name over e-mail, a tick box.
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 48.0), egui::Sense::click());
                        let fade = if enabled { 1.0 } else { 0.4 };
                        let fill = if resp.hovered() && enabled { p.panel_bg.gamma_multiply(0.9) } else { p.panel_bg };
                        ui.painter().rect_filled(rect, crate::theme::cr(4), fill);
                        if on {
                            ui.painter().rect_stroke(rect.shrink(0.5), crate::theme::cr(4), Stroke::new(1.0_f32, p.accent), egui::StrokeKind::Inside);
                        }
                        let online = super::status_of(app, &f.id).is_some_and(|s| s != "offline");
                        let photo = egui::Rect::from_min_size(egui::pos2(rect.left() + 12.0, rect.center().y - 16.0), egui::Vec2::splat(32.0));
                        widgets::Avatar::new(&f.display_name, &f.id, 32.0)
                            .circle()
                            .url(super::media_url(app, f.avatar_url.as_deref()))
                            .status(if online { p.green } else { p.text_faint }, p.panel_bg)
                            .paint_at(ui, photo);
                        let x = photo.right() + 12.0;
                        let max_w = rect.right() - 44.0 - x;
                        let name = widgets::elided(ui, &f.display_name, egui::FontId::proportional(14.0), p.text.gamma_multiply(fade), max_w);
                        // The e-mail under the name, when the list has one.
                        let mail = f
                            .email
                            .as_deref()
                            .filter(|m| !m.is_empty())
                            .map(|m| widgets::elided(ui, m, egui::FontId::proportional(12.0), p.text_faint.gamma_multiply(fade), max_w));
                        let name_h = name.size().y;
                        let top = rect.center().y - (name_h + mail.as_ref().map_or(0.0, |g| g.size().y)) / 2.0;
                        ui.painter().galley(egui::pos2(x, top), name, p.text);
                        if let Some(mail) = mail {
                            ui.painter().galley(egui::pos2(x, top + name_h), mail, p.text_faint);
                        }
                        // The tick box (web: 20 px, the accent when on).
                        let tick = egui::Rect::from_center_size(egui::pos2(rect.right() - 22.0, rect.center().y), egui::Vec2::splat(20.0));
                        if on {
                            ui.painter().rect_filled(tick, crate::theme::cr(4), p.accent);
                            ui.painter().text(tick.center(), egui::Align2::CENTER_CENTER, icons::CHECK, egui::FontId::proportional(14.0), egui::Color32::WHITE);
                        } else {
                            ui.painter().rect_stroke(tick, crate::theme::cr(4), Stroke::new(1.0_f32, p.border.gamma_multiply(fade)), egui::StrokeKind::Inside);
                        }
                        let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
                        if resp.clicked() && enabled {
                            if on {
                                state.picked.retain(|id| id != &f.id);
                            } else {
                                state.picked.push(f.id.clone());
                            }
                        }
                    }
                });
            }
            if full && max > 0 {
                ui.add_space(8.0);
                ui.label(RichText::new(tf("dm.group.full", &[("max", &group_dm::MAX_MEMBERS.to_string())])).size(12.0).color(p.yellow));
            }
            // A new group can have a name.
            if group {
                ui.add_space(12.0);
                widgets::text_field(ui, &mut state.name, t("dm.group.namePlaceholder"), None);
                if state.name.chars().count() > group_dm::MAX_NAME {
                    state.name = state.name.chars().take(group_dm::MAX_NAME).collect();
                }
            }
            ui.add_space(16.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let label = t(if adding {
                    "dm.group.add"
                } else if group {
                    "dm.group.create"
                } else {
                    "dm.group.open"
                });
                if ui.add(widgets::Btn::primary(label).enabled(!state.picked.is_empty())).clicked() && !state.picked.is_empty() {
                    confirmed = true;
                }
                if ui.add(widgets::Btn::secondary(t("common.cancel"))).clicked() {
                    cancelled = true;
                }
            });
        });
    if confirmed {
        app.call_view = false;
        let picked = state.picked.clone();
        let cmd = match mode {
            PickFor::Group(conversation_id) => Cmd::AddGroupMembers { conversation_id, user_ids: picked },
            PickFor::WithFriend(friend) => Cmd::CreateGroupDm { user_ids: std::iter::once(friend).chain(picked).collect(), name: String::new() },
            PickFor::New if picked.len() == 1 => Cmd::OpenDm { user_id: picked[0].clone() },
            PickFor::New => Cmd::CreateGroupDm { user_ids: picked, name: state.name.trim().to_string() },
        };
        let _ = app.cmd_tx.send(cmd);
        app.new_dm = None;
    } else if cancelled || m.should_close() {
        app.new_dm = None;
    } else {
        app.new_dm = Some(state);
    }
}
