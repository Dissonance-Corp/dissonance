//! Moderator view of one member (the web's `MemberModView.tsx`): server
//! activity, roles, how they joined, quick actions, and their messages.
//! For the owner and members who can manage members or roles.

use crate::widgets::Tip as _;
use crate::app::{Confirm, DissonanceApp};
use crate::widgets::{self, Avatar, IconButton};
use crate::{icons, theme};
use crate::i18n::{t, tf, tn};
use dissonance_core::models::{permissions as perm, MemberMessage, MemberOverview, ServerDetail};
use dissonance_core::Cmd;
use super::frame;
use egui::{Align, Align2, Color32, Context, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};

/// Page size of `GET …/members/:id/messages` (the backend's default).
const PAGE: usize = 50;

pub struct ModView {
    pub server_id: String,
    pub user_id: String,
    overview: Option<Result<MemberOverview, String>>,
    messages_open: bool,
    query: String,
    /// The search the list below belongs to.
    sent_query: String,
    messages: Vec<MemberMessage>,
    loading: bool,
    has_more: bool,
    messages_error: Option<String>,
}

/// Who may open it: the owner, or "manage members" / "manage roles".
pub fn can_moderate(perms: i64) -> bool {
    perm::has(perms, perm::MANAGE_MEMBERS) || perm::has(perms, perm::MANAGE_ROLES)
}

pub fn open(app: &mut DissonanceApp, server_id: &str, user_id: &str) {
    app.mod_view = Some(ModView {
        server_id: server_id.to_string(),
        user_id: user_id.to_string(),
        overview: None,
        messages_open: false,
        query: String::new(),
        sent_query: String::new(),
        messages: Vec::new(),
        loading: false,
        has_more: false,
        messages_error: None,
    });
    let _ = app.cmd_tx.send(Cmd::LoadMemberOverview { server_id: server_id.to_string(), user_id: user_id.to_string() });
}

/// Opens the messages list of the open view (screenshot runs).
pub fn open_messages(app: &mut DissonanceApp) {
    let Some(mut v) = app.mod_view.take() else { return };
    v.messages_open = true;
    load_messages(app, &mut v, false);
    app.mod_view = Some(v);
}

pub fn overview_loaded(app: &mut DissonanceApp, user_id: &str, result: Result<MemberOverview, String>) {
    if let Some(v) = app.mod_view.as_mut().filter(|v| v.user_id == user_id) {
        v.overview = Some(result);
    }
}

pub fn messages_loaded(app: &mut DissonanceApp, user_id: &str, query: &str, before: Option<String>, result: Result<Vec<MemberMessage>, String>) {
    let Some(v) = app.mod_view.as_mut().filter(|v| v.user_id == user_id && v.sent_query == query) else { return };
    v.loading = false;
    match result {
        Ok(page) => {
            v.has_more = page.len() >= PAGE;
            v.messages_error = None;
            if before.is_none() {
                v.messages = page;
            } else {
                v.messages.extend(page);
            }
        }
        Err(e) => v.messages_error = Some(e),
    }
}

fn load_messages(app: &DissonanceApp, v: &mut ModView, more: bool) {
    let before = if more { v.messages.last().map(|m| m.message.id.clone()) } else { None };
    if !more {
        v.sent_query = v.query.trim().to_string();
    }
    v.loading = true;
    let _ = app.cmd_tx.send(Cmd::LoadMemberMessages {
        server_id: v.server_id.clone(),
        user_id: v.user_id.clone(),
        before,
        query: v.sent_query.clone(),
    });
}

pub fn modal(app: &mut DissonanceApp, ctx: &Context) {
    let Some(mut v) = app.mod_view.take() else { return };
    let Some(detail) = app.store.server_detail(&v.server_id) else { return };
    // Kicked or banned meanwhile (or left): nothing left to show.
    let Some(member) = detail.members.iter().find(|m| m.user_id == v.user_id).cloned() else { return };
    let p = theme::pal();
    let line = theme::shade(p.rail_bg, 1.25);
    let mut close = false;
    let mut done = false;
    let frame = Frame::NONE.fill(p.rail_bg).corner_radius(crate::theme::cr(16)).stroke(Stroke::new(1.0_f32, line));
    let m = egui::Modal::new(egui::Id::new("mod_view")).frame(frame).show(ctx, |ui| {
        ui.set_width(W);
        ui.spacing_mut().item_spacing.y = 0.0;
        let owner = detail.owner_id.as_deref() == Some(member.user_id.as_str());
        let color = member.color.as_deref().and_then(theme::parse_hex);

        // Cover: the member's role colour fading out; plain dark without one.
        let (cover, _) = ui.allocate_exact_size(Vec2::new(W, 80.0), Sense::hover());
        let radius = CornerRadius { nw: 15, ne: 15, sw: 0, se: 0 };
        match color {
            Some(c) => {
                // linear-gradient(120deg, c, c/33% 60%, #1B1C20)
                let end = p.rail_bg;
                let mid = c.gamma_multiply(0.33);
                ui.painter().add(super::game_card::wash(cover, radius, move |x, y| {
                    let k = ((x * 0.87 * W + y * 0.5 * 80.0) / (0.87 * W + 0.5 * 80.0)).clamp(0.0, 1.0);
                    if k < 0.6 {
                        c.lerp_to_gamma(blend(mid, end), k / 0.6)
                    } else {
                        blend(mid, end).lerp_to_gamma(end, (k - 0.6) / 0.4)
                    }
                }));
            }
            None => {
                ui.painter().rect_filled(cover, radius, p.column);
            }
        }
        let glass = crate::theme::alpha(crate::theme::pal().overlay, 140);
        if !v.messages_open {
            let g = ui.painter().layout_no_wrap(t("moderation.title").to_string(), theme::strong_font(12.0), Color32::WHITE);
            let chip = Rect::from_min_size(cover.min + Vec2::new(16.0, 14.0), Vec2::new(10.0 + 14.0 + 6.0 + g.size().x + 10.0, 24.0));
            ui.painter().rect_filled(chip, crate::theme::cr(8), glass);
            ui.painter().text(egui::pos2(chip.left() + 10.0 + 7.0, chip.center().y), Align2::CENTER_CENTER, icons::SCAN_EYE, FontId::proportional(14.0), Color32::WHITE);
            ui.painter().galley(egui::pos2(chip.left() + 10.0 + 14.0 + 6.0, chip.center().y - g.size().y / 2.0), g, Color32::WHITE);
        }
        let x = Rect::from_min_size(egui::pos2(cover.right() - 12.0 - 32.0, cover.top() + 12.0), Vec2::splat(32.0));
        let xr = ui.interact(x, ui.id().with("mod_close"), Sense::click());
        ui.painter().rect_filled(x, crate::theme::cr(8), if xr.hovered() { crate::theme::alpha(crate::theme::pal().overlay, 204) } else { glass });
        ui.painter().text(x.center(), Align2::CENTER_CENTER, icons::X, FontId::proportional(17.0), if xr.hovered() { Color32::WHITE } else { crate::theme::pal().text_normal });
        if xr.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("common.close")).clicked() {
            close = true;
        }

        // The photo over the cover's edge, the name in their colour.
        let (head, _) = ui.allocate_exact_size(Vec2::new(W, 44.0), Sense::hover());
        let photo = Rect::from_min_size(egui::pos2(head.left() + 20.0, head.bottom() - 76.0 - 4.0), Vec2::splat(76.0));
        ui.painter().rect_filled(photo.expand(5.0), crate::theme::cr(24), p.rail_bg);
        Avatar::new(&member.display_name, &member.user_id, 76.0)
            .url(super::media_url(app, member.avatar_url.as_deref()))
            .square()
            .paint_at(ui, photo);
        let tx = photo.right() + 12.0;
        let name_color = color.unwrap_or(p.text);
        let crown_w = if owner { 21.0 } else { 0.0 };
        let name = widgets::elided(ui, &member.display_name, theme::strong_font(18.0), name_color, (head.right() - 20.0 - tx - crown_w).max(40.0));
        let has_user = member.username.is_some();
        let name_y = if has_user { head.bottom() - 4.0 - 16.0 - name.size().y } else { head.bottom() - 4.0 - name.size().y };
        let name_w = name.size().x;
        ui.painter().galley(egui::pos2(tx, name_y), name.clone(), name_color);
        if owner {
            let c = egui::pos2(tx + name_w + 6.0 + 7.5, name_y + name.size().y / 2.0);
            ui.painter().text(c, Align2::CENTER_CENTER, icons::CROWN, FontId::proportional(15.0), p.yellow);
            ui.interact(Rect::from_center_size(c, Vec2::splat(16.0)), ui.id().with("owner_crown"), Sense::hover()).tip(t("common.owner"));
        }
        if let Some(u) = &member.username {
            ui.painter().text(egui::pos2(tx, head.bottom() - 4.0 - 8.0), Align2::LEFT_CENTER, format!("@{u}"), FontId::proportional(12.0), p.text_muted);
        }

        Frame::NONE.inner_margin(Margin { left: 20, right: 20, top: 0, bottom: 20 }).show(ui, |ui| {
            ui.set_width(W - 40.0);
            ScrollArea::vertical().max_height(ctx.screen_rect().height() * 0.88 - 80.0 - 44.0 - 68.0 - 20.0).auto_shrink([false, true]).show(ui, |ui| {
                if v.messages_open {
                    ui.add_space(16.0);
                    messages(app, ui, &mut v, &detail);
                } else {
                    summary(app, ui, &mut v, &detail, owner);
                }
            });
        });
        done = actions(app, ui, &detail, &member, owner);
    });
    if close || done || m.should_close() {
        return;
    }
    app.mod_view = Some(v);
}

/// The dialog's width (web `w-[min(94vw,28rem)]`).
const W: f32 = 448.0;

/// `over` painted on `base` (opaque result).
fn blend(over: Color32, base: Color32) -> Color32 {
    let a = over.a() as f32 / 255.0;
    let mix = |o: u8, b: u8| (o as f32 + b as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(mix(over.r(), base.r()), mix(over.g(), base.g()), mix(over.b(), base.b()))
}

/// A section title (web `h3`), with an optional key on the right.
fn heading(ui: &mut Ui, title: &str, top: f32) -> Rect {
    ui.add_space(top);
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
    ui.painter().text(egui::pos2(r.left(), r.center().y), Align2::LEFT_CENTER, title.to_uppercase(), theme::strong_font(12.0), theme::text_faint());
    ui.add_space(8.0);
    r
}

/// The bordered box of a section (web `Section`), rows split by lines.
fn boxed(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let p = theme::pal();
    Frame::NONE
        .fill(p.column)
        .stroke(Stroke::new(1.0_f32, theme::shade(p.rail_bg, 1.25)))
        .corner_radius(crate::theme::cr(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui);
        });
}

/// A label/value line of a section (web `Row`), 44 px.
fn row(ui: &mut Ui, icon: &str, label: &str, value: &str, first: bool) {
    let p = theme::pal();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
    if !first {
        ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0_f32, theme::shade(p.rail_bg, 1.25)));
    }
    let y = rect.center().y;
    ui.painter().text(egui::pos2(rect.left() + 12.0 + 8.0, y), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), p.text_muted);
    ui.painter().text(egui::pos2(rect.left() + 12.0 + 16.0 + 12.0, y), Align2::LEFT_CENTER, label, theme::strong_font(13.0), crate::theme::pal().text_normal);
    ui.painter().text(egui::pos2(rect.right() - 12.0, y), Align2::RIGHT_CENTER, value, FontId::proportional(13.0), p.text);
}

/// One activity number (web `Stat`); clickable when `onClick`.
fn stat(ui: &mut Ui, w: f32, icon: &str, label: &str, value: &str, color: Color32, clickable: bool) -> egui::Response {
    let p = theme::pal();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 102.0), if clickable { Sense::click() } else { Sense::hover() });
    let edge = if clickable && resp.hovered() { p.border } else { theme::shade(p.rail_bg, 1.25) };
    ui.painter().rect(r, crate::theme::cr(12), p.column, Stroke::new(1.0_f32, edge), egui::StrokeKind::Inside);
    let chip = Rect::from_min_size(r.min + Vec2::splat(12.0), Vec2::splat(28.0));
    ui.painter().rect_filled(chip, crate::theme::cr(8), color.gamma_multiply(0.14));
    ui.painter().text(chip.center(), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), color);
    if clickable {
        ui.painter().text(egui::pos2(r.right() - 12.0 - 7.5, chip.center().y), Align2::CENTER_CENTER, icons::CHEVRON_RIGHT, FontId::proportional(15.0), p.text_faint);
    }
    ui.painter().text(egui::pos2(r.left() + 12.0, chip.bottom() + 8.0), Align2::LEFT_TOP, value, theme::strong_font(20.0), p.text);
    ui.painter().text(egui::pos2(r.left() + 12.0, r.bottom() - 12.0), Align2::LEFT_BOTTOM, label, theme::strong_font(12.0), p.text_faint);
    if clickable { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

fn long_date(iso: &Option<String>) -> String {
    super::parse_time(iso).map(|when| crate::i18n::date(&when, crate::i18n::DateStyle::Medium)).unwrap_or_else(|| "—".into())
}

/// Activity, roles and account.
fn summary(app: &mut DissonanceApp, ui: &mut Ui, v: &mut ModView, detail: &ServerDetail, owner: bool) {
    let p = theme::pal();
    let Some(member) = detail.members.iter().find(|m| m.user_id == v.user_id).cloned() else { return };
    let count = |f: fn(&MemberOverview) -> u64| match &v.overview {
        Some(Ok(o)) => f(o).to_string(),
        Some(Err(_)) => "—".into(),
        None => "…".into(),
    };
    let (msgs, links, media) = (count(|o| o.messages), count(|o| o.links), count(|o| o.media));

    heading(ui, t("moderation.activity"), 20.0);
    if let Some(Err(e)) = &v.overview {
        ui.label(RichText::new(tf("moderation.activityFailed", &[("error", &e.to_string())])).size(12.0).color(p.red));
        ui.add_space(6.0);
    }
    let w = (ui.available_width() - 16.0) / 3.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let open = stat(ui, w, icons::MESSAGE_CIRCLE, t("moderation.messages"), &msgs, crate::theme::pal().text_brand, true).tip(t("moderation.seeMessages"));
        if open.clicked() {
            v.messages_open = true;
            if v.messages.is_empty() && !v.loading {
                load_messages(app, v, false);
            }
        }
        stat(ui, w, icons::LINK, t("moderation.links"), &links, crate::theme::pal().link, false);
        stat(ui, w, icons::IMAGE, t("moderation.media"), &media, crate::theme::pal().green, false);
    });

    // Roles, with "Edit" (the member-roles dialog) when the server would accept a change.
    let can_edit = super::role_access::can_change_roles_of(app, detail, &member.user_id);
    let head = heading(ui, t("serverSettings.tabs.roles"), 20.0);
    if can_edit {
        let label = t("common.edit");
        let g = ui.painter().layout_no_wrap(label.to_string(), theme::strong_font(12.0), Color32::WHITE);
        let r = Rect::from_min_size(egui::pos2(head.right() - (10.0 + 12.0 + 6.0 + g.size().x + 10.0), head.top()), Vec2::new(10.0 + 12.0 + 6.0 + g.size().x + 10.0, 28.0));
        let resp = ui.interact(r, ui.id().with("roles_edit"), Sense::click());
        let on = resp.hovered();
        ui.painter().rect_filled(r, crate::theme::cr(8), if on { p.input_bg } else { p.surface });
        let fg = if on { Color32::WHITE } else { crate::theme::pal().text_normal };
        ui.painter().text(egui::pos2(r.left() + 10.0 + 6.0, r.center().y), Align2::CENTER_CENTER, icons::PENCIL, FontId::proportional(12.0), fg);
        ui.painter().galley_with_override_text_color(egui::pos2(r.left() + 10.0 + 12.0 + 6.0, r.center().y - g.size().y / 2.0), g, fg);
        let tip = tf("serverSettings.members.manageRolesOf", &[("name", &member.display_name)]);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip).clicked() {
            super::member_roles::open(app, &detail.id, &member.user_id);
        }
    }
    boxed(ui, |ui| {
        Frame::NONE.inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                let mut roles: Vec<_> = detail.roles.iter().filter(|r| !r.is_default && member.role_ids.contains(&r.id)).collect();
                roles.sort_by_key(|r| r.position);
                if roles.is_empty() {
                    ui.label(RichText::new(t("serverSettings.members.noRoles")).size(12.0).color(p.text_faint));
                }
                for r in roles {
                    let color = r.color.as_deref().and_then(theme::parse_hex).unwrap_or_else(|| frame::hex(0x99AAB5));
                    let g = ui.painter().layout_no_wrap(r.name.clone(), FontId::proportional(12.0), crate::theme::pal().text_normal);
                    let (c, _) = ui.allocate_exact_size(Vec2::new(8.0 + 10.0 + 6.0 + g.size().x + 8.0, 24.0), Sense::hover());
                    ui.painter().rect_filled(c, crate::theme::cr(6), p.surface);
                    ui.painter().circle_filled(egui::pos2(c.left() + 8.0 + 5.0, c.center().y), 5.0, color);
                    ui.painter().galley(egui::pos2(c.left() + 8.0 + 10.0 + 6.0, c.center().y - g.size().y / 2.0), g, crate::theme::pal().text_normal);
                }
            });
        });
    });

    heading(ui, t("moderation.account"), 20.0);
    let how = if owner {
        t("moderation.createdServer").to_string()
    } else {
        match &v.overview {
            None => "…".into(),
            Some(Ok(o)) => match (&o.invite_code, &o.invited_by) {
                (Some(code), Some(by)) => tf("moderation.inviteFrom", &[("code", code), ("name", &by.display_name)]),
                (Some(code), None) => tf("moderation.invite", &[("code", code)]),
                _ => t("moderation.unknown").to_string(),
            },
            Some(Err(_)) => "—".into(),
        }
    };
    boxed(ui, |ui| {
        row(ui, icons::CALENDAR_DAYS, t("serverSettings.members.joinedDissonance"), &long_date(&member.account_created_at), true);
        row(ui, icons::USER_PLUS, t("moderation.joinedServer"), &long_date(&member.joined_at), false);
        row(ui, icons::TICKET, t("moderation.howJoined"), &how, false);
    });
}

/// The key bar at the bottom (web `MemberActions`): message and copy ID,
/// then kick and ban in red, greyed out with the reason when not allowed.
/// True when the view should close (a DM opened).
fn actions(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, member: &dissonance_core::models::Member, owner: bool) -> bool {
    let p = theme::pal();
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    let is_me = member.user_id == me;
    let can_manage = super::role_access::i_own(app, detail) || perm::has(app.store.my_permissions(&detail.id), perm::MANAGE_MEMBERS);
    let blocked = if is_me {
        Some(t("moderation.blocked.self"))
    } else if owner {
        Some(t("moderation.blocked.owner"))
    } else if !can_manage {
        Some(t("moderation.blocked.permission"))
    } else if super::role_access::removal_block(app, detail, &member.user_id).is_some() {
        Some(t("moderation.blocked.hierarchy"))
    } else {
        None
    };
    let mut done = false;
    let top = ui.cursor().min;
    let bar = Frame::NONE
        .fill(p.column)
        .inner_margin(Margin::symmetric(20, 12))
        .corner_radius(CornerRadius { nw: 0, ne: 0, sw: 15, se: 15 })
        .show(ui, |ui| {
            ui.set_width(W - 40.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if !is_me && action_key(ui, icons::MESSAGE_SQUARE, t("moderation.sendMessage"), false, None) {
                    let _ = app.cmd_tx.send(Cmd::OpenDm { user_id: member.user_id.clone() });
                    done = true;
                }
                if action_key(ui, icons::COPY, t("moderation.copyId"), false, None) {
                    ui.ctx().copy_text(member.user_id.clone());
                    app.toast(crate::app::ToastKind::Success, t("moderation.idCopied"));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let ban_tip = blocked.map(|r| tf("moderation.banBlocked", &[("reason", r)]));
                    if action_key(ui, icons::BAN, t("moderation.ban"), true, ban_tip.as_deref()) {
                        app.confirm = Some(Confirm::BanMember(detail.id.clone(), member.user_id.clone(), member.display_name.clone()));
                    }
                    let kick_tip = blocked.map(|r| tf("moderation.kickBlocked", &[("reason", r)]));
                    if action_key(ui, icons::USER_MINUS, t("moderation.kick"), true, kick_tip.as_deref()) {
                        app.confirm = Some(Confirm::KickMember(detail.id.clone(), member.user_id.clone(), member.display_name.clone()));
                    }
                    // Timeout: same rank rules as kicking.
                    let timeout_tip = blocked.map(|r| tf("moderation.timeout.blocked", &[("reason", r)]));
                    let running = super::timeout::running(app, &detail.id, &member.user_id);
                    let timeout_label = match running {
                        Some(end) => tf("moderation.timeout.until", &[("time", &super::timeout::end_label(end))]),
                        None => t("moderation.timeout.menu").to_string(),
                    };
                    if action_key(ui, icons::CLOCK, &timeout_label, true, timeout_tip.as_deref()) {
                        super::timeout::open(app, &detail.id, &member.user_id, &member.display_name);
                    }
                });
            });
        });
    ui.painter().hline(top.x..=top.x + bar.response.rect.width(), top.y, Stroke::new(1.0_f32, theme::shade(p.rail_bg, 1.25)));
    done
}

/// A 44 px key of the bar (web `ActionButton`); `blocked` greys it out and
/// is its tip. True when clicked (never while blocked).
fn action_key(ui: &mut Ui, icon: &str, tip: &str, danger: bool, blocked: Option<&str>) -> bool {
    let p = theme::pal();
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::click());
    let live = blocked.is_none() && resp.hovered();
    let pink = crate::theme::pal().text_danger;
    let (bg, fg) = match (danger, live) {
        (true, true) => (crate::theme::pal().red, Color32::WHITE),
        (true, false) => (pink.gamma_multiply(0.1), pink),
        (false, true) => (p.input_bg, Color32::WHITE),
        (false, false) => (p.surface, crate::theme::pal().text_normal),
    };
    let alpha = if blocked.is_some() { 0.4 } else { 1.0 };
    ui.painter().rect_filled(r, crate::theme::cr(12), bg.gamma_multiply(alpha));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(18.0), fg.gamma_multiply(alpha));
    let resp = resp.tip(blocked.unwrap_or(tip));
    match blocked {
        Some(_) => false,
        None => resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked(),
    }
}

fn messages(app: &mut DissonanceApp, ui: &mut Ui, v: &mut ModView, _detail: &ServerDetail) {
    let p = theme::pal();
    ui.horizontal(|ui| {
        if ui.add(IconButton::new(icons::ARROW_LEFT, t("common.back")).size(30.0, 16.0)).clicked() {
            v.messages_open = false;
        }
        ui.label(RichText::new(t("moderation.messagesSent")).font(theme::strong_font(14.0)).color(p.text));
    });
    let search = ui.add(egui::TextEdit::singleline(&mut v.query).hint_text(format!("{} — Enter", t("moderation.searchMessages"))).desired_width(f32::INFINITY));
    if search.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && v.query.trim() != v.sent_query {
        load_messages(app, v, false);
    }
    ui.add_space(6.0);
    if let Some(e) = &v.messages_error {
        ui.label(RichText::new(format!("{} {e}", t("moderation.messagesFailed"))).color(p.red));
    }
    ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show(ui, |ui| {
        for mm in &v.messages {
            let m = &mm.message;
            Frame::NONE.fill(p.main_bg).corner_radius(crate::theme::cr(8)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if let Some(ch) = &mm.channel_name {
                        ui.label(RichText::new(format!("#{ch}")).font(theme::strong_font(12.0)).color(p.text_muted));
                    }
                    ui.label(theme::faint(super::time_label(&m.inserted_at)));
                });
                let text = if m.deleted {
                    t("moderation.deletedMessage").to_string()
                } else if m.content.trim().is_empty() {
                    tn("moderation.attachments", m.attachments.len() as i64, &[])
                } else {
                    m.content.chars().take(400).collect()
                };
                let para = super::markdown::inline(&text, 13.0, p.text);
                super::markdown::paint_inline(ui, para);
            });
            ui.add_space(4.0);
        }
        if v.loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(theme::muted(t("common.loading")));
            });
        } else if v.messages.is_empty() && v.messages_error.is_none() {
            let text = if v.sent_query.is_empty() { t("moderation.noMessages").to_string() } else { tf("moderation.noMatch", &[("query", &v.sent_query)]) };
            ui.label(theme::muted(text));
        } else if v.has_more && ui.add(widgets::Btn::secondary(t("common.loadMore")).small()).clicked() {
            load_messages(app, v, true);
        }
    });
}
