//! Member list (right side of server channels), like the web client's
//! `MemberPanel`: who's in a call here first (with the room), then hoisted
//! roles, online and offline.

use crate::widgets::Tip as _;
use crate::app::DissonanceApp;
use crate::widgets::{self, Avatar};
use crate::{icons, theme};
use crate::i18n::{t, tf};
use dissonance_core::models::{Member, ServerDetail};
use egui::{Align2, Color32, Context, FontId, Frame, Margin, ScrollArea, Sense, Stroke, Ui, Vec2};

pub fn panel(app: &mut DissonanceApp, ctx: &Context) {
    let Some(detail) = super::current_server(app) else {
        // Still loading: the web's skeleton (`MemberPanel`).
        egui::SidePanel::right("members")
            .exact_width(240.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(theme::column()).inner_margin(Margin::same(16)))
            .show(ctx, |ui| super::skeleton_rows(ui));
        return;
    };
    egui::SidePanel::right("members")
        .exact_width(240.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(theme::column()))
        .show(ctx, |ui| {
            let r = ui.max_rect();
            super::tour::mark(ui, super::tour::Target::Members, r);
            crate::frost::stone(ui, r, 0.35);
            crate::frost::ivy(ui, r);
            crate::parchment::vellum(ui, r, 0.0);
            ui.painter().vline(r.left() + 0.5, r.y_range(), Stroke::new(1.0_f32, theme::line()));
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                Frame::NONE.inner_margin(Margin::symmetric(8, 12)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for g in groups(app, &detail) {
                        group(app, ui, &detail, &g);
                    }
                });
            });
        });
}

struct Group<'a> {
    key: String,
    title: String,
    /// Title color (hoisted roles with a color).
    color: Option<Color32>,
    led: Color32,
    /// The "In call" LED glows.
    glow: bool,
    /// The server's members, borrowed (copying a thousand of them each frame showed).
    members: Vec<&'a Member>,
    /// Offline: faded until hovered.
    dim: bool,
}

fn online(app: &DissonanceApp, user_id: &str) -> bool {
    matches!(super::status_of(app, user_id).as_deref(), Some("online") | Some("away") | Some("idle") | Some("dnd"))
}

/// "Live in hh" / "In hh" when they're in one of this server's voice rooms.
fn voice_activity(app: &DissonanceApp, detail: &ServerDetail, user_id: &str) -> Option<String> {
    let entry = app.store.presence_entry(user_id)?;
    let room = detail.channels.iter().find(|c| Some(&c.id) == entry.voice_channel_id.as_ref())?;
    Some(tf(if entry.voice_sharing == Some(true) { "members.liveIn" } else { "members.inRoom" }, &[("room", &room.name)]))
}

fn groups<'a>(app: &DissonanceApp, detail: &'a ServerDetail) -> Vec<Group<'a>> {
    let p = theme::pal();
    let mut hoisted: Vec<_> = detail.roles.iter().filter(|r| r.hoist && !r.is_default).collect();
    hoisted.sort_by_key(|r| r.position);
    let mut members: Vec<&Member> = detail.members.iter().collect();
    // Each name lowered once (sorting with `to_lowercase` in the key made one per comparison:
    // ~10 000 strings a frame with a thousand members).
    members.sort_by_cached_key(|m| m.display_name.to_lowercase());

    let mut roles: Vec<Group> = hoisted
        .iter()
        .map(|r| {
            let color = r.color.as_deref().and_then(theme::parse_hex);
            Group { key: format!("role:{}", r.id), title: r.name.clone(), color, led: color.unwrap_or(p.accent), glow: false, members: vec![], dim: false }
        })
        .collect();
    let (mut in_call, mut available, mut offline) = (Vec::new(), Vec::new(), Vec::new());
    for m in members {
        if !online(app, &m.user_id) {
            offline.push(m);
        } else if voice_activity(app, detail, &m.user_id).is_some() {
            in_call.push(m);
        } else if let Some(g) = roles.iter_mut().find(|g| {
            let id = g.key.trim_start_matches("role:");
            m.role_ids.iter().any(|r| r == id) || m.role.as_ref().is_some_and(|r| r.id == id)
        }) {
            g.members.push(m);
        } else {
            available.push(m);
        }
    }
    let mut out = vec![Group { key: "call".into(), title: t("members.inCall").into(), color: None, led: p.green, glow: true, members: in_call, dim: false }];
    out.extend(roles);
    out.push(Group { key: "online".into(), title: t("status.online").into(), color: None, led: p.accent, glow: false, members: available, dim: false });
    out.push(Group { key: "offline".into(), title: t("status.offline").into(), color: None, led: p.gray.gamma_multiply(0.6), glow: false, members: offline, dim: true });
    out.retain(|g| !g.members.is_empty());
    out
}

fn group(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, g: &Group) {
    let p = theme::pal();
    let collapse_key = format!("members:{}:{}", detail.id, g.key);
    let collapsed = app.collapsed.contains(&collapse_key);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
    let hovered = resp.hovered();
    let led = egui::pos2(rect.left() + 11.0, rect.center().y);
    if g.glow {
        ui.painter().circle_filled(led, 6.0, g.led.gamma_multiply(0.18));
    }
    ui.painter().circle_filled(led, 3.0, g.led);
    let fg = if hovered { p.text } else { p.text_faint };
    let title_color = g.color.unwrap_or(fg);
    let chevron_x = rect.right() - 8.0;
    ui.painter().text(
        egui::pos2(chevron_x, rect.center().y),
        Align2::RIGHT_CENTER,
        if collapsed { icons::CHEVRON_RIGHT } else { icons::CHEVRON_DOWN },
        FontId::proportional(13.0),
        fg,
    );
    let count = ui.painter().text(
        egui::pos2(chevron_x - 18.0, rect.center().y),
        Align2::RIGHT_CENTER,
        g.members.len().to_string(),
        theme::strong_font(11.0),
        fg,
    );
    let title = widgets::elided(ui, &g.title, theme::strong_font(11.0), title_color, (count.left() - rect.left() - 28.0).max(10.0));
    ui.painter().galley(egui::pos2(rect.left() + 20.0, rect.center().y - title.size().y / 2.0), title, title_color);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        if collapsed {
            app.collapsed.remove(&collapse_key);
        } else {
            app.collapsed.insert(collapse_key);
        }
    }
    if !collapsed {
        // Offline fades as a block and comes back while the pointer is over it.
        let hot = g.dim && ui.rect_contains_pointer(egui::Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), g.members.len() as f32 * 46.0)));
        for m in &g.members {
            row(app, ui, detail, m, g.dim && !hot);
        }
    }
    ui.add_space(12.0);
}

fn row(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, m: &Member, dim: bool) {
    let p = theme::pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
    // Off screen: the room is kept, nothing is laid out or painted (a server of thousands
    // drew every row each frame).
    if !ui.is_rect_visible(rect) {
        return;
    }
    // Someone from another instance shows where they come from (docs/federation.md 7.4),
    // unless the line says what they are doing.
    let activity = voice_activity(app, detail, &m.user_id)
        .or_else(|| m.username.as_deref().and_then(dissonance_core::models::home_domain_of).map(|d| format!("@{d}")));
    let hovered = resp.hovered();
    if hovered {
        ui.painter().rect_filled(rect, crate::theme::cr(6), p.hover_bg.gamma_multiply(0.5));
    }
    let alpha = if dim { 0.6 } else { 1.0 };
    let status = super::status_of(app, &m.user_id);
    let url = super::media_url(app, m.avatar_url.as_deref());
    let av = egui::Rect::from_min_size(egui::pos2(rect.left() + 8.0, rect.center().y - 16.0), Vec2::splat(32.0));
    Avatar::new(&m.display_name, &m.user_id, 32.0).url(url).square().paint_at(ui, av);
    let cutout = if hovered { theme::shade(p.hover_bg, 0.75) } else { p.column };
    widgets::paint_status(ui, av, widgets::status_color(status.as_deref()), cutout, super::is_mobile(app, &m.user_id));
    if alpha < 1.0 {
        ui.painter().rect_filled(av.expand(2.0), crate::theme::cr(9), p.column.gamma_multiply(1.0 - alpha));
    }

    let owner = detail.owner_id.as_deref() == Some(m.user_id.as_str());
    let base = m.color.as_deref().and_then(theme::parse_hex).unwrap_or(if owner { p.yellow } else { p.text });
    let color = base.gamma_multiply(alpha);
    let x = av.right() + 10.0;
    let timed_out = dissonance_core::models::active_timeout(m.timed_out_until.as_deref());
    let max_w = rect.right() - x - if owner { 26.0 } else { 8.0 } - if m.supporter { 19.0 } else { 0.0 } - if timed_out.is_some() { 18.0 } else { 0.0 };
    // Names and rooms with their emoji as pictures.
    let name = super::markdown::line(ui, &m.display_name, theme::strong_font(13.0), color, max_w);
    let name_w = name.size().x;
    let name_h = name.size().y;
    let sub = activity.as_ref().map(|a| super::markdown::line(ui, a, FontId::proportional(11.0), p.text_faint.gamma_multiply(alpha), max_w));
    let total = name_h + sub.as_ref().map_or(0.0, |s| s.size().y + 1.0);
    let top = rect.center().y - total / 2.0;
    name.paint(ui, egui::pos2(x, top), color);
    if owner {
        ui.painter().text(
            egui::pos2(x + name_w + 6.0, top + name_h / 2.0),
            Align2::LEFT_CENTER,
            icons::CROWN,
            FontId::proportional(13.0),
            p.yellow.gamma_multiply(alpha),
        );
    }
    // Helps pay for the server (docs/hosting-plans.md): shown to everyone in it.
    if m.supporter {
        let cx = x + name_w + 6.0 + if owner { 19.0 } else { 0.0 };
        ui.painter().text(
            egui::pos2(cx, top + name_h / 2.0),
            Align2::LEFT_CENTER,
            icons::HEART_HANDSHAKE,
            FontId::proportional(13.0),
            p.text_brand.gamma_multiply(alpha),
        );
    }
    // Timed out: an orange clock (web MemberPanel), its end in the tip.
    if timed_out.is_some() {
        let cx = x + name_w + 6.0 + if owner { 19.0 } else { 0.0 } + if m.supporter { 19.0 } else { 0.0 };
        ui.painter().text(
            egui::pos2(cx, top + name_h / 2.0),
            Align2::LEFT_CENTER,
            icons::CLOCK,
            FontId::proportional(12.0),
            crate::theme::pal().moderation.gamma_multiply(alpha),
        );
    }
    if let Some(sub) = sub {
        sub.paint(ui, egui::pos2(x, top + name_h + 1.0), p.text_faint);
    }
    let role = m.role.as_ref().map(|r| r.name.clone()).unwrap_or_default();
    let mut tip = if owner { format!("{role} · {}", t("moderation.serverOwner")) } else { role };
    if m.supporter {
        tip = if tip.trim().is_empty() { t("billing.supporterTip").to_string() } else { format!("{tip} · {}", t("billing.supporterTip")) };
    }
    if let Some(end) = timed_out {
        let until = tf("moderation.timeout.until", &[("time", &super::timeout::end_label(end))]);
        tip = if tip.trim().is_empty() { until } else { format!("{tip} · {until}") };
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        app.open_profile(&m.user_id);
    }
    resp.context_menu(|ui| super::person_menu::show(app, ui, &m.user_id, &m.display_name, Some(&detail.id)));
    if !tip.trim().is_empty() {
        resp.tip(tip.trim_start_matches(" · "));
    }
}
