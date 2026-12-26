//! Sidebar: the open server's channel tree, or the DM list at home.

use crate::widgets::Tip as _;
use crate::app::DissonanceApp;
use crate::widgets::{self, Avatar, IconButton, Lead, NavRow};
use crate::{icons, theme};
use crate::i18n::{t, tf};
use dissonance_core::models::{Channel, ServerDetail};
use dissonance_core::store::{Selection, VoiceSeat};
use dissonance_core::Cmd;
use egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Sense, Ui, Vec2};

pub fn sidebar(app: &mut DissonanceApp, ui: &mut Ui) {
    match app.store.selection() {
        Selection::Home => {
            home_header(app, ui);
            list(ui, |ui| dm_list(app, ui));
        }
        Selection::Server(ref id) => match app.store.server_detail(id) {
            Some(detail) => {
                header(ui, |ui| server_header(app, ui, &detail));
                Frame::NONE.inner_margin(Margin { left: 12, right: 12, top: 8, bottom: 0 }).show(ui, |ui| {
                    let field = widgets::search_field(ui, &mut app.channel_filter, t("sidebar.searchChannels"));
                    // Frost: a bevelled steel frame.
                    if crate::frost::on() {
                        let outer = egui::Rect::from_min_max(field.rect.min - egui::vec2(34.0, 9.0), field.rect.max + egui::vec2(26.0, 9.0)).expand(5.0);
                        crate::frost::frame(ui, outer, 10.0);
                    }
                    // Parchment: a gold frame with a gem on each corner.
                    if crate::parchment::on() {
                        let outer = egui::Rect::from_min_max(field.rect.min - egui::vec2(34.0, 9.0), field.rect.max + egui::vec2(26.0, 9.0)).expand(4.0);
                        crate::parchment::frame(ui, outer, 12.0);
                    }
                });
                list(ui, |ui| {
                    // The tour: the channels as they show.
                    super::tour::mark(ui, super::tour::Target::Channels, ui.clip_rect());
                    channel_tree(app, ui, &detail)
                });
            }
            None => {
                // The web's skeleton (MemberPanel / ChannelSidebar loading).
                header(ui, |ui| {
                    super::skeleton_bar(ui, 120.0, 16.0);
                });
                Frame::NONE.inner_margin(Margin::same(12)).show(ui, |ui| super::skeleton_rows(ui));
            }
        },
    }
}

/// Server name (click: menu) + invite button.
fn server_header(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail) {
    let p = theme::pal();
    // Assisted moderation: how many messages wait for me (None when not mine to review).
    let waiting = super::automod::waiting(app, detail);
    // Deleting: the owner or a platform admin; leaving: anyone but the owner.
    let owner = super::role_access::i_am_the_owner(app, detail);
    let can_delete = super::role_access::i_own(app, detail);
    let name = crate::widgets::cut_label(ui, egui::Label::new(RichText::new(&detail.name).font(theme::title_font(16.0)).color(if p.fantasy { p.text_brand } else { p.text }))
            .truncate()
            .sense(Sense::click()),
    );
    let name = name.on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.label(RichText::new(icons::CHEVRON_DOWN).size(14.0).color(p.text_faint));
    let popup = ui.make_persistent_id("server_menu");
    if name.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    egui::popup::popup_below_widget(ui, popup, &name, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_min_width(208.0);
        if can_invite(app, &detail.id) && ui.add(widgets::MenuItem::new(t("sidebar.invite")).icon(icons::USER_PLUS)).clicked() {
            app.open_invite(&detail.id);
        }
        if ui.add(widgets::MenuItem::new(t("sidebar.copyServerId")).icon(icons::COPY)).clicked() {
            ui.ctx().copy_text(detail.id.clone());
        }
        if can_manage(app, &detail.id) && ui.add(widgets::MenuItem::new(t("serverSettings.dialogTitle")).icon(icons::SETTINGS)).clicked() {
            app.open_server_settings(&detail.id, None);
        }
        // Where hosting is charged, every member can read the plan and help pay for it
        // (docs/hosting-plans.md): for someone who can open nothing else here, alone.
        if detail.plan.is_some() && ui.add(widgets::MenuItem::new(t("serverSettings.tabs.plan")).icon(icons::GAUGE)).clicked() {
            let plan_only = !can_manage(app, &detail.id) && waiting.is_none();
            app.open_server_settings(&detail.id, Some(crate::app::ServerTab::Plan));
            if let Some(settings) = app.server_settings.as_mut() {
                settings.plan_only = plan_only;
            }
        }
        if let Some(n) = waiting {
            let item = ui.add(widgets::MenuItem::new(t("automod.review")).icon(icons::SHIELD_CHECK));
            if n > 0 {
                // The count in place of the icon's corner.
                let corner = egui::pos2(item.rect.right() - 40.0, item.rect.center().y - 2.0);
                super::automod::badge(ui, egui::Rect::from_min_max(corner - Vec2::new(8.0, 0.0), corner + Vec2::new(0.0, 8.0)), n);
            }
            if item.clicked() {
                app.open_server_settings(&detail.id, Some(crate::app::ServerTab::AutoMod));
            }
        }
        widgets::menu_separator(ui);
        if !owner && ui.add(widgets::MenuItem::new(t("sidebar.leave")).icon(icons::DOOR_OPEN).danger()).clicked() {
            app.confirm = Some(crate::app::Confirm::LeaveServer(detail.id.clone()));
        }
        if can_delete && ui.add(widgets::MenuItem::new(&format!("{}…", t("serverSettings.tabs.delete"))).icon(icons::TRASH_2).danger()).clicked() {
            app.confirm = Some(crate::app::Confirm::DeleteServer(detail.id.clone()));
        }
    });
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if can_manage(app, &detail.id) || waiting.is_some() {
            let gear = ui.add(IconButton::new(icons::SETTINGS, t("serverSettings.dialogTitle")).size(30.0, 18.0));
            // Messages waiting for review: a red dot on the key.
            if waiting.unwrap_or(0) > 0 {
                let c = egui::pos2(gear.rect.right() - 6.0, gear.rect.top() + 6.0);
                ui.painter().circle_filled(c, 5.5, p.column);
                ui.painter().circle_filled(c, 4.0, p.red);
            }
            let gear = if waiting.unwrap_or(0) > 0 { gear.tip(tf("automod.badge", &[("count", &waiting.unwrap_or(0).to_string())])) } else { gear };
            if gear.clicked() {
                app.open_server_settings(&detail.id, if can_manage(app, &detail.id) { None } else { Some(crate::app::ServerTab::AutoMod) });
            }
        }
        if can_invite(app, &detail.id) {
            let invite = ui.add(IconButton::new(icons::USER_PLUS, t("sidebar.invite")).size(30.0, 18.0));
            super::tour::mark(ui, super::tour::Target::Invite, invite.rect);
            if invite.clicked() {
                app.open_invite(&detail.id);
            }
        }
    });
}

/// Any settings page is available (profile, channels, roles, invites).
/// Listing/creating invites needs the manage-invites bit (owners hold ALL).
fn can_invite(app: &DissonanceApp, server_id: &str) -> bool {
    use dissonance_core::models::permissions as perm;
    perm::has(app.store.my_permissions(server_id), perm::MANAGE_INVITES)
}

fn can_manage(app: &DissonanceApp, server_id: &str) -> bool {
    use dissonance_core::models::permissions as perm;
    let p = app.store.my_permissions(server_id);
    perm::has(p, perm::MANAGE_SERVER) || perm::has(p, perm::MANAGE_CHANNELS) || perm::has(p, perm::MANAGE_ROLES) || perm::has(p, perm::MANAGE_INVITES)
}

/// 48px bar with a bottom border, aligned with the chat header.
fn header(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        egui::Stroke::new(1.0_f32, theme::line()),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(16.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    add(&mut child);
}

/// Home's 48px bar (web `DmSidebar`, `h-12 px-3`): "Find or start a
/// conversation" and a + key. Both open the switcher (Ctrl+K), which lists
/// conversations and friends to start one with.
fn home_header(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, egui::Stroke::new(1.0_f32, p.line));
    let inner = rect.shrink2(Vec2::new(12.0, 6.0));
    let plus = egui::Rect::from_min_size(egui::pos2(inner.right() - 36.0, inner.top()), Vec2::splat(36.0));
    let field = egui::Rect::from_min_max(inner.min, egui::pos2(plus.left() - 8.0, inner.bottom()));
    let edge = egui::Stroke::new(1.0_f32, p.border.gamma_multiply(0.4));

    let find = ui.interact(field, ui.id().with("dm_find"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    super::tour::mark(ui, super::tour::Target::Search, field);
    let hot = find.hovered();
    ui.painter().rect(field, crate::theme::cr(8), p.main_bg, if hot { egui::Stroke::new(1.0_f32, p.accent) } else { edge }, egui::StrokeKind::Inside);
    let text_w = field.width() - 24.0;
    let galley = ui.fonts(|f| {
        let mut job = egui::text::LayoutJob::single_section(
            t("dm.findOrStart").to_owned(),
            egui::TextFormat::simple(egui::FontId::proportional(12.0), if hot { p.text } else { p.text_faint }),
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(text_w.max(10.0));
        f.layout_job(job)
    });
    ui.painter().galley(egui::pos2(field.left() + 12.0, field.center().y - galley.size().y / 2.0), galley, p.text_faint);

    let add = ui.interact(plus, ui.id().with("dm_new"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let add = add.tip(t("dm.new"));
    let fill = if add.hovered() { p.input_bg } else { p.surface };
    ui.painter().rect(plus, crate::theme::cr(8), fill, edge, egui::StrokeKind::Inside);
    let color = if add.hovered() { p.text } else { p.text_muted };
    ui.painter().text(plus.center(), egui::Align2::CENTER_CENTER, icons::PLUS, egui::FontId::proportional(18.0), color);

    if find.clicked() || add.clicked() {
        app.switcher = Some(Default::default());
    }
}

fn list(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        Frame::NONE.inner_margin(Margin { left: 8, right: 8, top: 8, bottom: 8 }).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            add(ui);
        });
    });
}

// ---------------------------------------------------------------------------
// Channels
// ---------------------------------------------------------------------------

/// Sections of the channel list, by type (the web dropped categories):
/// type, title (translation key), LED color is green for voice. Text and voice always show
/// (their "+" creates channels); polls only when there are some.
const SECTIONS: [(&str, &str, bool); 3] = [("text", "sidebar.textChannels", true), ("voice", "sidebar.voiceChannels", true), ("polls", "sidebar.pollChannels", false)];

fn channel_tree(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail) {
    use dissonance_core::models::permissions as perm;
    let active = app.store.active_channel().channel_id;
    let manage = perm::has(app.store.my_permissions(&detail.id), perm::MANAGE_CHANNELS);
    let needle = app.channel_filter.trim().to_lowercase();
    let searching = !needle.is_empty();
    let mut channels: Vec<Channel> = detail
        .channels
        .iter()
        .filter(|c| !searching || c.name.to_lowercase().contains(&needle))
        .cloned()
        .collect();
    channels.sort_by_key(|c| c.position);

    let show = |app: &mut DissonanceApp, ui: &mut Ui, ch: &Channel, collapsed: bool| {
        if ch.channel_type == "voice" {
            voice_channel(app, ui, &detail, ch, collapsed);
        } else {
            let selected = !app.call_view && active.as_deref() == Some(ch.id.as_str());
            let unread = app.store.unread_for(&format!("channel:{}", ch.id));
            // Collapsed sections still show the open or unread channels.
            if collapsed && !selected && unread == 0 {
                return;
            }
            text_channel(app, ui, detail, ch, selected, unread);
        }
    };

    // The default channel ("geral") sits alone on top.
    if let Some(def) = channels.iter().find(|c| c.is_default).cloned() {
        ui.add_space(4.0);
        show(app, ui, &def, false);
    }
    for (kind, title, always) in SECTIONS {
        let list: Vec<Channel> = channels.iter().filter(|c| c.channel_type == kind && !c.is_default).cloned().collect();
        if list.is_empty() && (searching || !always) {
            continue;
        }
        ui.add_space(8.0);
        let key = format!("section:{kind}");
        let collapsed = app.collapsed.contains(&key);
        let (toggle, add) = section_header(ui, t(title), kind, collapsed, !list.is_empty(), manage);
        if toggle.is_some_and(|r| r.clicked()) {
            if collapsed {
                app.collapsed.remove(&key);
            } else {
                app.collapsed.insert(key.clone());
            }
        }
        // Web: the "+" opens a name field under the section (and expands it).
        if add.is_some_and(|a| a.clicked()) {
            app.collapsed.remove(&key);
            app.channel_draft = Some(crate::app::ChannelDraft {
                server_id: detail.id.clone(),
                kind: kind.to_string(),
                name: String::new(),
                busy: false,
            });
            ui.memory_mut(|m| m.request_focus(new_channel_field(kind)));
        }
        let collapsed = app.collapsed.contains(&key);
        for ch in &list {
            show(app, ui, ch, collapsed);
        }
        if !collapsed {
            new_channel_form(app, ui, &detail.id, kind);
        }
    }
    if searching && channels.is_empty() {
        ui.add_space(12.0);
        ui.label(theme::faint(t("sidebar.noChannel")));
    }
}

/// Section title (web `ChannelSection`): LED (accent, or glowing green for
/// voice), the 11 px name, then two buttons: the collapse arrow (when there
/// is something to hide; on hover, or always while collapsed) and, for who
/// manages channels, an always-visible "+". Returns (arrow, "+").
fn section_header(
    ui: &mut Ui,
    title: &str,
    kind: &str,
    collapsed: bool,
    collapsible: bool,
    manage: bool,
) -> (Option<egui::Response>, Option<egui::Response>) {
    let p = theme::pal();
    let voice = kind == "voice";
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
    let hovered = resp.contains_pointer();
    let led = egui::pos2(rect.left() + 11.0, rect.center().y);
    if voice {
        ui.painter().circle_filled(led, 6.0, p.green.gamma_multiply(0.18));
        ui.painter().circle_filled(led, 3.0, p.green);
    } else {
        ui.painter().circle_filled(led, 3.0, p.accent);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        theme::strong_font(11.0),
        p.text_faint,
    );
    // size-5 buttons, right to left.
    let mut right = rect.right() - 8.0;
    let (create_key, show_key, collapse_key, _) = section_keys(kind);
    let mut button = |ui: &mut Ui, salt: &str, icon: &str, size: f32, tip: &str| {
        let r = egui::Rect::from_center_size(egui::pos2(right - 10.0, rect.center().y), Vec2::splat(20.0));
        right -= 22.0;
        let b = ui.interact(r, resp.id.with(salt), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let color = if b.hovered() { p.text } else { p.text_faint };
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(size), color);
        b.tip(tip)
    };
    let add = manage.then(|| button(ui, "add", icons::PLUS, 14.0, t(create_key)));
    let toggle = (collapsible && (hovered || collapsed)).then(|| {
        let (icon, tip) = if collapsed { (icons::CHEVRON_RIGHT, show_key) } else { (icons::CHEVRON_DOWN, collapse_key) };
        button(ui, "toggle", icon, 13.0, t(tip))
    });
    (toggle, add)
}

/// What sits before a channel name.
enum Glyph {
    Icon(&'static str),
    /// The web's voice icon: four audio bars.
    VoiceBars,
}

/// Per-section translation keys ("sidebar.create.text", …).
fn section_keys(kind: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    match kind {
        "voice" => ("sidebar.create.voice", "sidebar.show.voice", "sidebar.collapse.voice", "sidebar.newChannel.voice"),
        "polls" => ("sidebar.create.polls", "sidebar.show.polls", "sidebar.collapse.polls", "sidebar.newChannel.polls"),
        _ => ("sidebar.create.text", "sidebar.show.text", "sidebar.collapse.text", "sidebar.newChannel.text"),
    }
}

/// Id of the name field of the new-channel form for `kind`.
fn new_channel_field(kind: &str) -> egui::Id {
    egui::Id::new(("new_channel_field", kind))
}

/// The web's inline form under a section: a name field and Create / Cancel.
/// Enter creates (and opens) the channel, Esc cancels.
fn new_channel_form(app: &mut DissonanceApp, ui: &mut Ui, server_id: &str, kind: &str) {
    let p = theme::pal();
    let Some(draft) = app.channel_draft.as_mut().filter(|d| d.server_id == server_id && d.kind == kind) else {
        return;
    };
    let mut create = false;
    let mut cancel = false;
    ui.add_space(4.0);
    // px-2 py-2 rounded bg-[#1e1f22], fields and buttons 6 px apart.
    egui::Frame::NONE.fill(p.field).corner_radius(crate::theme::cr(4)).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let id = new_channel_field(kind);
        let edit = egui::Frame::NONE
            .fill(p.surface)
            .stroke(egui::Stroke::new(1.0_f32, p.border))
            .corner_radius(crate::theme::cr(4))
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.add_enabled(
                    !draft.busy,
                    egui::TextEdit::singleline(&mut draft.name)
                        .id(id)
                        .frame(false)
                        .font(egui::FontId::proportional(12.0))
                        .hint_text(RichText::new(t(section_keys(kind).3)).color(p.text_faint))
                        .desired_width(f32::INFINITY),
                )
            })
            .inner;
        if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            create = true;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) && (edit.has_focus() || edit.lost_focus()) {
            cancel = true;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let font = theme::strong_font(11.0);
            let cancel_g = ui.fonts(|f| f.layout_no_wrap(t("common.cancel").to_string(), egui::FontId::proportional(11.0), p.text_faint));
            let cancel_w = cancel_g.size().x + 16.0;
            // Create: flex-1, accent, half faded while it can't be sent.
            let ok = !draft.name.trim().is_empty() && !draft.busy;
            let (r, b) = ui.allocate_exact_size(Vec2::new(ui.available_width() - cancel_w - 4.0, 24.0), if ok { Sense::click() } else { Sense::hover() });
            let fill = if ok && b.hovered() { p.accent_hover } else { p.accent };
            ui.painter().rect_filled(r, crate::theme::cr(4), if ok { fill } else { fill.gamma_multiply(0.5) });
            let label = t(if draft.busy { "common.creating" } else { "common.create" });
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, font, if ok { p.accent_text } else { p.accent_text.gamma_multiply(0.5) });
            if ok && b.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                create = true;
            }
            let (r, c) = ui.allocate_exact_size(Vec2::new(cancel_w, 24.0), Sense::click());
            let color = if c.hovered() { p.text } else { p.text_faint };
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, t("common.cancel"), egui::FontId::proportional(11.0), color);
            if c.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                cancel = true;
            }
        });
    });
    if cancel {
        app.channel_draft = None;
    } else if create && !draft.busy && !draft.name.trim().is_empty() {
        draft.busy = true;
        let _ = app.cmd_tx.send(Cmd::CreateChannel {
            server_id: server_id.to_string(),
            name: draft.name.trim().to_string(),
            kind: kind.to_string(),
            category_id: None,
            topic: None,
            open: true,
        });
    }
}

/// The "⋯" of a channel row: its popup id and how far from the row's right
/// end it sits (left of the voice chip; over the hidden badge otherwise).
struct More {
    id: egui::Id,
    offset: f32,
}

/// Width of the "⋯" button (web `p-1` around a 14 px icon) plus its gap.
const MORE_W: f32 = 22.0;

/// One channel line (web `ChannelRow`): accent tint + bar when open, icon
/// colored by state, 13 px name, square accent unread count. With `more`,
/// hovering (or the menu being open) shows the "⋯" button and hides the
/// unread count, as on the web. Returns the row, the rect left free on the
/// right for trailing marks, and where to put the "⋯" when it shows.
fn channel_row(
    ui: &mut Ui,
    glyph: Glyph,
    name: &str,
    active: bool,
    unread: u64,
    live: bool,
    dim: bool,
    trailing: f32,
    more: Option<More>,
) -> (egui::Response, egui::Rect, Option<egui::Rect>) {
    let p = theme::pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    let hovered = resp.hovered() || resp.contains_pointer();
    let trailing_rect = egui::Rect::from_min_max(egui::pos2(rect.right() - trailing - 8.0, rect.top()), egui::pos2(rect.right() - 8.0, rect.bottom()));
    let more_rect = more.and_then(|m| {
        let open = ui.memory(|mem| mem.is_popup_open(m.id));
        (hovered || open).then(|| {
            egui::Rect::from_center_size(egui::pos2(rect.right() - 8.0 - m.offset - MORE_W / 2.0, rect.center().y), Vec2::splat(MORE_W))
        })
    });
    if !ui.is_rect_visible(rect) {
        return (resp, trailing_rect, more_rect);
    }
    let fade = if dim && !active { 0.5 } else { 1.0 };
    if active {
        ui.painter().rect_filled(rect, crate::theme::cr(6), p.accent.gamma_multiply(0.15));
        let bar = egui::Rect::from_min_size(egui::pos2(rect.left(), rect.center().y - 9.0), Vec2::new(3.0, 18.0));
        ui.painter().rect_filled(bar, CornerRadius { nw: 0, sw: 0, ne: 2, se: 2 }, p.accent);
    } else if hovered {
        ui.painter().rect_filled(rect, crate::theme::cr(6), p.hover_bg.gamma_multiply(if live { 0.6 } else { 0.5 }));
    }
    let icon_color = if active {
        p.accent
    } else if unread > 0 {
        p.text
    } else if live {
        p.green
    } else if hovered {
        p.text
    } else {
        p.text_faint
    }
    .gamma_multiply(fade);
    let ic = egui::pos2(rect.left() + 19.0, rect.center().y);
    match glyph {
        Glyph::Icon(icon) => {
            ui.painter().text(ic, egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(17.0), icon_color);
        }
        Glyph::VoiceBars => paint_voice_bars(ui, egui::Rect::from_center_size(ic, Vec2::splat(18.0)), icon_color),
    }
    let (color, strong) = if active {
        (p.text, true)
    } else if unread > 0 {
        (p.text, true)
    } else if live || hovered {
        (p.text, false)
    } else {
        (p.text_muted, false)
    };
    let font = if strong { theme::strong_font(13.0) } else { egui::FontId::proportional(13.0) };
    let x = rect.left() + 38.0;
    let badge = unread > 0 && !active && !dim && more_rect.is_none();
    let right = if badge { rect.right() - 34.0 } else { rect.right() - 8.0 }
        - if hovered || active || trailing > 0.0 { trailing } else { 0.0 }
        - if more_rect.is_some() { MORE_W + 4.0 } else { 0.0 };
    // With its emoji as pictures (people put them in room names).
    let g = super::markdown::line(ui, name, font, color.gamma_multiply(fade), (right - x).max(10.0));
    g.paint(ui, egui::pos2(x, rect.center().y - g.size().y / 2.0), color);
    if badge {
        widgets::paint_count(ui, egui::pos2(rect.right() - 8.0, rect.center().y), unread, egui::Align2::RIGHT_CENTER, p.accent, 18.0);
    }
    (resp.on_hover_cursor(egui::CursorIcon::PointingHand), trailing_rect, more_rect)
}

/// The "⋯" button in `rect` and the channel menu it opens below it, right
/// edges aligned (web `DropdownMenu` with `align="end"`).
fn more_button(app: &mut DissonanceApp, ui: &mut Ui, id: egui::Id, rect: egui::Rect, detail: &ServerDetail, ch: &Channel) {
    // A child Ui: `ui.put` would move the list's cursor into the row.
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt(id));
    let open = child.memory(|m| m.is_popup_open(id));
    let mut more = IconButton::new(icons::ELLIPSIS, t("channel.menu")).size(MORE_W, 14.0);
    if open {
        more = more.filled();
    }
    let button = child.add(more);
    if button.clicked() {
        child.memory_mut(|m| m.toggle_popup(id));
    }
    if !child.memory(|m| m.is_popup_open(id)) {
        return;
    }
    egui::Area::new(id.with("area"))
        .kind(egui::UiKind::Menu)
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::RIGHT_TOP)
        .fixed_pos(button.rect.right_bottom() + Vec2::new(0.0, 6.0))
        // Like egui's own menus: start at the menu width, grow to the labels.
        .default_width(ui.spacing().menu_width)
        .show(ui.ctx(), |ui| {
            egui::Frame::menu(ui.style()).show(ui, |ui| {
                ui.set_min_width(208.0);
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| channel_menu(app, ui, detail, ch));
            });
        });
    // Any click closes it: on an item (already acted on) or elsewhere.
    let dismiss = ui.input(|i| i.pointer.any_click() || i.key_pressed(egui::Key::Escape));
    if dismiss && !button.clicked() {
        ui.memory_mut(|m| m.close_popup());
    }
}

/// The channel menu (web `ChannelMenuItems`), the same from a right click
/// and from the "⋯": Edit, Invite, Mute (text channels), Copy link, then
/// Delete. Voice rooms add the native Disconnect and E2EE password.
fn channel_menu(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, ch: &Channel) {
    use dissonance_core::models::permissions as perm;
    let manage = perm::has(app.store.my_permissions(&detail.id), perm::MANAGE_CHANNELS);
    let voice = ch.channel_type == "voice";
    if voice && app.store.voice_session().is_some_and(|s| s.channel_id == ch.id) {
        if ui.add(widgets::MenuItem::new(t("sidebar.disconnect")).icon(icons::PHONE_OFF)).clicked() {
            let _ = app.cmd_tx.send(Cmd::VoiceLeave);
            ui.close_menu();
        }
        widgets::menu_separator(ui);
    }
    // Right here, in a dialog (web `EditChannelModal`).
    if manage && ui.add(widgets::MenuItem::new(t("channel.edit")).icon(icons::PENCIL)).clicked() {
        super::edit_channel::open(app, &detail.id, ch);
        ui.close_menu();
    }
    // Only for who may mint invites (the server refuses the others).
    if can_invite(app, &detail.id) && ui.add(widgets::MenuItem::new(t("channel.invite")).icon(icons::USER_PLUS)).clicked() {
        app.open_invite(&detail.id);
        ui.close_menu();
    }
    if ch.channel_type == "text" {
        let muted = app.store.is_muted(&ch.id);
        let (icon, label) = if muted { (icons::BELL_RING, t("sidebar.unmuteChannel")) } else { (icons::BELL_OFF, t("sidebar.muteChannel")) };
        if ui.add(widgets::MenuItem::new(label).icon(icon)).clicked() {
            let _ = app.cmd_tx.send(Cmd::MuteChannel { channel_id: ch.id.clone(), muted: !muted, minutes: None });
            ui.close_menu();
        }
    }
    if ui.add(widgets::MenuItem::new(t("channel.copyLink")).icon(icons::LINK)).clicked() {
        // The web's address of the channel, as the web copies it.
        match app.store.base_url() {
            Some(base) => {
                ui.ctx().copy_text(format!("{}/app/servers/{}/channels/{}", base.trim_end_matches('/'), detail.id, ch.id));
                app.toast(crate::app::ToastKind::Success, t("channel.linkCopied"));
            }
            None => app.toast(crate::app::ToastKind::Error, t("channel.linkCopyFailed")),
        }
        ui.close_menu();
    }
    if voice {
        let encrypted = app.store.has_e2ee_key(&ch.id);
        let label = t(if encrypted { "sidebar.changePass" } else { "sidebar.setPass" });
        if ui.add(widgets::MenuItem::new(label).icon(icons::LOCK)).clicked() {
            app.key_dialog = Some((ch.id.clone(), ch.name.clone(), String::new()));
            ui.close_menu();
        }
    }
    if manage && !ch.is_default {
        widgets::menu_separator(ui);
        if ui.add(widgets::MenuItem::new(t("serverSettings.channels.delete")).icon(icons::TRASH_2).danger()).clicked() {
            app.confirm = Some(crate::app::Confirm::DeleteChannel(detail.id.clone(), ch.id.clone(), ch.name.clone()));
            ui.close_menu();
        }
    }
}

/// Four rounded audio bars in `rect` (the web's 120×120 SVG, scaled).
pub(super) fn paint_voice_bars(ui: &Ui, rect: egui::Rect, color: egui::Color32) {
    let s = rect.width() / 120.0;
    for (x, y, h) in [(14.0, 44.0, 32.0), (38.0, 20.0, 80.0), (62.0, 36.0, 48.0), (86.0, 28.0, 64.0)] {
        let r = egui::Rect::from_min_size(rect.min + Vec2::new(x * s, y * s), Vec2::new(12.0 * s, h * s));
        ui.painter().rect_filled(r, CornerRadius::same((6.0 * s).round() as u8), color);
    }
}

fn text_channel(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, ch: &Channel, selected: bool, unread: u64) {
    let muted = app.store.is_muted(&ch.id);
    // Unsent text left here (9.3): a pencil where the bell would go.
    let draft = !selected && app.has_draft(&format!("channel:{}", ch.id));
    let icon = if ch.channel_type == "polls" { icons::CHART_COLUMN } else { icons::HASH };
    let more_id = ui.make_persistent_id(("channel_more", &ch.id));
    let more = More { id: more_id, offset: 0.0 };
    let (resp, trailing, more_rect) = channel_row(
        ui,
        Glyph::Icon(icon),
        &ch.name,
        selected,
        if muted { 0 } else { unread },
        false,
        muted,
        if muted || draft { 18.0 } else { 0.0 },
        Some(more),
    );
    // The bell (or the pencil) makes way for the "⋯" (web: hidden on hover).
    if muted && more_rect.is_none() {
        ui.put(trailing, egui::Label::new(RichText::new(icons::BELL_OFF).size(13.0).color(theme::text_faint())).selectable(false))
            .tip(t("sidebar.channelMuted"));
    } else if draft && more_rect.is_none() {
        ui.put(trailing, egui::Label::new(RichText::new(icons::PENCIL).size(12.0).color(theme::text_faint())).selectable(false))
            .tip(t("chat.hasDraft"));
    }
    if resp.clicked() {
        app.call_view = false;
        let _ = app.cmd_tx.send(Cmd::SelectServer { server_id: detail.id.clone(), channel_id: Some(ch.id.clone()) });
    }
    let resp = match ch.topic.as_ref().filter(|t| !t.is_empty()) {
        Some(topic) => resp.tip(topic),
        None => resp,
    };
    resp.context_menu(|ui| {
        ui.set_min_width(208.0);
        channel_menu(app, ui, detail, ch);
    });
    if let Some(r) = more_rect {
        more_button(app, ui, more_id, r, detail, ch);
    }
}

/// How long a voice room has had people, short ("now", "12 min", "1h02",
/// "1d 3h") — the web's `formatRoomTime`.
fn room_time(seconds: i64) -> String {
    let total = seconds.max(0);
    let (minutes, hours) = (total / 60, total / 3600);
    if minutes < 1 {
        crate::i18n::t("time.now").into()
    } else if hours < 1 {
        crate::i18n::tf("game.minutes", &[("m", &minutes.to_string())])
    } else if hours < 24 {
        format!("{hours}h{:02}", minutes % 60)
    } else {
        crate::i18n::tf("time.dayHours", &[("d", &(hours / 24).to_string()), ("h", &(hours % 24).to_string())])
    }
}

/// The voice room chip: "12 min | 2" (time only when someone reports it),
/// anchored at `at` by `align`.
pub(super) fn room_chip(ui: &mut Ui, at: egui::Pos2, align: egui::Align2, since: Option<i64>, count: usize) -> egui::Rect {
    let p = theme::pal();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let time = since.map(|s| room_time(now - s));
    let font = theme::strong_font(11.0);
    let count_g = ui.fonts(|f| f.layout_no_wrap(count.to_string(), font.clone(), p.text));
    let time_g = time.as_ref().map(|t| ui.fonts(|f| f.layout_no_wrap(t.clone(), font.clone(), p.text_faint)));
    let time_w = time_g.as_ref().map_or(0.0, |g| g.size().x + 12.0);
    let w = time_w + count_g.size().x + 12.0;
    let rect = align.anchor_size(at, Vec2::new(w, 20.0));
    ui.painter().rect_stroke(rect, crate::theme::cr(5), egui::Stroke::new(1.0_f32, p.surface), egui::StrokeKind::Inside);
    if let Some(g) = time_g {
        ui.painter().galley(egui::pos2(rect.left() + 6.0, rect.center().y - g.size().y / 2.0), g, p.text_faint);
        let x = rect.left() + time_w;
        ui.painter().vline(x, rect.y_range(), egui::Stroke::new(1.0_f32, p.surface));
    }
    ui.painter().galley(egui::pos2(rect.left() + time_w + 6.0, rect.center().y - count_g.size().y / 2.0), count_g, p.text);
    // Minute resolution: a repaint now and then keeps the time current.
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(30));
    rect
}

fn voice_channel(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, ch: &Channel, collapsed: bool) {
    let seats = app.store.voice_seats(&ch.id);
    let joined_here = app.store.voice_session().is_some_and(|s| s.channel_id == ch.id);
    if collapsed && seats.is_empty() && !joined_here {
        return;
    }
    let encrypted = app.store.has_e2ee_key(&ch.id);
    let live = !seats.is_empty() || joined_here;
    let since = app.store.voice_room_since(&ch.id);
    // Room for the chip ("12 min | 2") and the lock.
    let chip_w = if seats.is_empty() { 0.0 } else if since.is_some() { 74.0 } else { 26.0 };
    let lock_w = if encrypted { 18.0 } else { 0.0 };
    let more_id = ui.make_persistent_id(("channel_more", &ch.id));
    // Left of the chip and the lock, which stay (web: the "⋯" never covers the count).
    let more = More { id: more_id, offset: chip_w + lock_w + if chip_w + lock_w > 0.0 { 4.0 } else { 0.0 } };
    // Under the row: lit while someone is dragged over this room.
    let drop_slot = ui.painter().add(egui::Shape::Noop);
    let (resp, trailing, more_rect) = channel_row(ui, Glyph::VoiceBars, &ch.name, joined_here && app.call_view, 0, live, false, chip_w + lock_w, Some(more));
    super::tour::mark_first(ui, super::tour::Target::VoiceChannel, resp.rect);
    let mut right = trailing.right();
    if !seats.is_empty() {
        let chip = room_chip(ui, egui::pos2(right, trailing.center().y), egui::Align2::RIGHT_CENTER, since, seats.len());
        right = chip.left() - 4.0;
    }
    if encrypted {
        let r = egui::Rect::from_min_max(egui::pos2(right - 16.0, trailing.top()), egui::pos2(right, trailing.bottom()));
        ui.put(r, egui::Label::new(RichText::new(icons::LOCK).size(13.0).color(theme::green())).selectable(false))
            .tip(t("sidebar.e2ee"));
    }
    let resp = resp.tip(t(if joined_here { "sidebar.openCall" } else { "sidebar.joinVoice" }));
    if resp.clicked() {
        if joined_here {
            app.call_view = true;
        } else {
            let _ = app.cmd_tx.send(Cmd::VoiceJoin { channel_id: ch.id.clone() });
            app.open_call_view();
        }
    }
    resp.context_menu(|ui| {
        ui.set_min_width(208.0);
        channel_menu(app, ui, detail, ch);
    });
    if let Some(r) = more_rect {
        more_button(app, ui, more_id, r, detail, ch);
    }

    let speaking = if joined_here { app.store.voice_speaking() } else { Vec::new() };
    for seat in seats {
        // space-y-1 between the people (the list's own spacing is 2).
        ui.add_space(2.0);
        let drag = movable(app, detail, &seat.user_id).then(|| MoveDrag {
            user_id: seat.user_id.clone(),
            name: seat.display_name.clone(),
            from: ch.id.clone(),
        });
        voice_seat(app, ui, &ch.id, &seat, speaking.contains(&seat.user_id), drag);
    }

    // Someone dragged over the room (its row or its people) moves there on release.
    let Some(drag) = egui::DragAndDrop::payload::<MoveDrag>(ui.ctx()) else { return };
    if drag.from.eq_ignore_ascii_case(&ch.id) {
        return;
    }
    let zone = egui::Rect::from_min_max(resp.rect.min, egui::pos2(resp.rect.right(), ui.cursor().top().max(resp.rect.bottom())));
    let over = ui.ctx().pointer_latest_pos().is_some_and(|pos| zone.contains(pos) && ui.clip_rect().contains(pos));
    if !over {
        return;
    }
    // Web: bg-brand/20 with a 1px brand ring.
    let p = theme::pal();
    ui.painter().set(
        drop_slot,
        egui::epaint::RectShape::new(resp.rect, crate::theme::cr(6), p.accent.gamma_multiply(0.2), egui::Stroke::new(1.0_f32, p.accent), egui::StrokeKind::Inside),
    );
    if ui.input(|i| i.pointer.any_released()) {
        if let Some(drag) = egui::DragAndDrop::take_payload::<MoveDrag>(ui.ctx()) {
            let _ = app.cmd_tx.send(Cmd::MoveMemberVoice {
                server_id: detail.id.clone(),
                user_id: drag.user_id.clone(),
                name: drag.name.clone(),
                channel_id: ch.id.clone(),
                channel_name: ch.name.clone(),
            });
        }
    }
}

/// Someone in a voice room being dragged to another one ("Mover membros").
#[derive(Clone)]
struct MoveDrag {
    user_id: String,
    name: String,
    from: String,
}

/// Whether I may drag `user_id` to another room: a member of the server I
/// may move (same rules as the menu's "Move to": rank, owner, myself).
fn movable(app: &DissonanceApp, detail: &ServerDetail, user_id: &str) -> bool {
    detail.members.iter().any(|m| m.user_id.eq_ignore_ascii_case(user_id))
        && super::role_access::voice_block(app, detail, user_id, dissonance_core::models::permissions::MOVE_MEMBERS).is_none()
}

/// Three bars bouncing (the web's `SpeakingBars`, in the accent), right-aligned at
/// `right`; returns their left edge.
pub fn speaking_bars(ui: &Ui, right: f32, cy: f32, color: egui::Color32) -> f32 {
    let t = ui.input(|i| i.time) as f32;
    let left = right - 13.0;
    for i in 0..3 {
        // 0.9 s per bounce, each bar a third of a beat behind the previous one.
        let phase = (t / 0.9 + i as f32 / 3.0) * std::f32::consts::TAU;
        let scale = 0.35 + 0.65 * (0.5 - 0.5 * phase.cos());
        let h = 12.0 * scale;
        let r = egui::Rect::from_center_size(egui::pos2(left + 1.5 + i as f32 * 5.0, cy), Vec2::new(3.0, h));
        ui.painter().rect_filled(r, crate::theme::cr(2), color);
    }
    // 30 frames a second is smooth for the bars, and they run for a whole call: fewer
    // while the window is behind another (a game).
    crate::widgets::repaint_ambient(ui.ctx(), std::time::Duration::from_millis(33));
    left
}

/// A person sitting in a voice channel, under the channel row: square
/// avatar, name, and at the end the speaking bars, LIVE, mic/deaf marks.
fn voice_seat(app: &mut DissonanceApp, ui: &mut Ui, channel_id: &str, seat: &VoiceSeat, speaking: bool, drag: Option<MoveDrag>) {
    let speaking = speaking && !seat.muted && !seat.deafened;
    let sense = if drag.is_some() { Sense::click_and_drag() } else { Sense::click() };
    let (row, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), sense);
    if let Some(drag) = drag {
        resp.dnd_set_drag_payload(drag);
        if resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            drag_ghost(ui, &seat.display_name);
        }
    }
    let rect = row.with_min_x(row.left() + 24.0);
    let p = theme::pal();
    if resp.hovered() {
        ui.painter().rect_filled(rect, crate::theme::cr(6), p.hover_bg.gamma_multiply(0.5));
    }
    let url = super::media_url(app, app.store.presence_entry(&seat.user_id).and_then(|e| e.avatar_url).as_deref());
    let av = egui::Rect::from_min_size(egui::pos2(rect.left() + 8.0, rect.center().y - 12.0), Vec2::splat(24.0));
    Avatar::new(&seat.display_name, &seat.user_id, 24.0)
        .url(url)
        .square()
        .sound(app.store.sound_playing_by(&seat.user_id))
        .playing(speaking)
        .paint_at(ui, av);

    // Right side: speaking bars, LIVE, camera, mic off, deafened.
    let mut right = rect.right() - 6.0;
    let glyph_at = |ui: &Ui, right: &mut f32, icon: &str, color: egui::Color32| {
        ui.painter().text(
            egui::pos2(*right, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            icon,
            egui::FontId::proportional(14.0),
            color,
        );
        *right -= 20.0;
    };
    if seat.deafened {
        glyph_at(ui, &mut right, icons::HEADPHONE_OFF, p.red);
    }
    if seat.muted {
        glyph_at(ui, &mut right, icons::MIC_OFF, p.text_faint);
    }
    if seat.video {
        // Web: the camera icon between LIVE and the microphone, "Câmera ligada" on hover.
        let at = egui::Rect::from_center_size(egui::pos2(right - 7.0, rect.center().y), Vec2::splat(16.0));
        glyph_at(ui, &mut right, icons::VIDEO, p.text_faint);
        ui.interact(at, ui.id().with(("camera_on", &seat.user_id)), Sense::hover()).tip(t("sidebar.cameraOnTip"));
    }
    if seat.screen_share {
        let g = ui.fonts(|f| f.layout_no_wrap(t("sidebar.live").into(), theme::strong_font(9.0), egui::Color32::WHITE));
        let tag = egui::Rect::from_min_size(
            egui::pos2(right - g.size().x - 10.0, rect.center().y - 8.0),
            Vec2::new(g.size().x + 10.0, 16.0),
        );
        // Web: the tag watches the live (joining the room if needed).
        let tag_resp = ui.interact(tag, ui.id().with(("live_tag", &seat.user_id)), Sense::click());
        ui.painter().rect_filled(tag, crate::theme::cr(4), if tag_resp.hovered() { p.red_hover } else { p.red });
        ui.painter().galley(tag.center() - g.size() / 2.0, g, egui::Color32::WHITE);
        right = tag.left() - 6.0;
        let tag_resp = tag_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        if tag_resp.clicked() {
            app.live_card = None;
            super::call::watch_from_list(app, channel_id, &seat.user_id);
        }
        // Hovering their row shows the live's card beside the list.
        if resp.hovered() || tag_resp.hovered() {
            app.live_card = Some(super::call::LiveCard {
                user_id: seat.user_id.clone(),
                name: seat.display_name.clone(),
                channel_id: channel_id.to_string(),
                anchor: egui::pos2(ui.clip_rect().right() + 10.0, row.center().y),
                until: std::time::Instant::now() + std::time::Duration::from_millis(180),
            });
        }
    }
    // The game's badge sits with the icons at the end, before LIVE (web:
    // VoiceGameBadge in the row's right group); hovering it opens the card.
    if let Some(game) = app.store.presence_entry(&seat.user_id).and_then(|e| e.game) {
        let art = app.game_pictures(&ui.ctx().clone(), &seat.user_id, &game);
        let left = right - 18.0;
        super::game_card::badge(ui, egui::pos2(left, rect.center().y), rect.right(), &game, &seat.user_id, &art);
        right = left - 6.0;
    }
    if speaking {
        right = speaking_bars(ui, right, rect.center().y, p.accent) - 6.0;
    }
    let name_color = if speaking || resp.hovered() { p.text } else { p.text_muted };
    let font = if speaking { theme::strong_font(12.0) } else { egui::FontId::proportional(12.0) };
    let x = av.right() + 8.0;
    let g = widgets::elided(ui, &seat.display_name, font, name_color, (right - x).max(10.0));
    ui.painter().galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, name_color);

    // A click opens their profile (web: the voice list's row).
    if resp.hovered() && !resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        app.open_profile(&seat.user_id);
    }
    resp.context_menu(|ui| super::person_menu::show(app, ui, &seat.user_id, &seat.display_name, None));
}

/// The name riding the pointer while someone is dragged (the browser's drag
/// image on the web).
fn drag_ghost(ui: &Ui, name: &str) {
    let Some(pos) = ui.ctx().pointer_latest_pos() else { return };
    let p = theme::pal();
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("voice_move_ghost")));
    let g = ui.fonts(|f| f.layout_no_wrap(name.to_string(), egui::FontId::proportional(12.0), p.text));
    let rect = egui::Rect::from_min_size(pos + Vec2::new(12.0, 6.0), g.size() + Vec2::new(16.0, 10.0));
    painter.rect_filled(rect, crate::theme::cr(6), p.surface);
    painter.galley(rect.min + Vec2::new(8.0, 5.0), g, p.text);
}

// ---------------------------------------------------------------------------
// DMs
// ---------------------------------------------------------------------------

fn dm_list(app: &mut DissonanceApp, ui: &mut Ui) {
    let dms = app.store.dms();
    let active = app.store.active_channel().conversation_id;
    ui.add_space(4.0);
    let pending = app.store.friend_requests().incoming.len() as u64;
    let (friends, _) = NavRow::new(t("dm.friends"))
        .lead(Lead::Icon(icons::USERS))
        .selected(active.is_none() && !app.call_view)
        .badge(pending)
        .height(40.0)
        .show(ui);
    if friends.clicked() {
        app.call_view = false;
        let _ = app.cmd_tx.send(Cmd::SelectHome);
    }
    ui.add_space(10.0);
    // Web: "Mensagens diretas" with a + (start one) on the right.
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        // text-[11px] font-bold uppercase (the friends page's are 12).
        ui.label(RichText::new(t("dm.title").to_uppercase()).font(theme::strong_font(11.0)).color(theme::text_faint()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(8.0);
            if ui.add(IconButton::new(icons::PLUS, t("dm.create")).size(20.0, 16.0)).clicked() {
                app.new_dm = Some(crate::app::NewDm::default());
            }
        });
    });
    ui.add_space(4.0);
    if dms.is_empty() {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(icons::MESSAGE_CIRCLE).size(32.0).color(theme::text_faint()));
            ui.add_space(6.0);
            ui.label(theme::faint(t("dm.none")));
        });
        return;
    }
    let p = theme::pal();
    for conv in dms {
        let unread = app.store.unread_for(&format!("dm:{}", conv.id));
        let group = conv.is_group();
        // A group is called by its name, or by its people.
        let title = super::group_dm::title(app, &conv);
        let status = if group { None } else { super::status_of(app, &conv.recipient.id).or(Some(conv.recipient.status.clone())) };
        let selected = active.as_deref() == Some(conv.id.as_str());
        let url = super::media_url(app, conv.recipient.avatar_url.as_deref());
        let bg = if selected { p.input_bg } else { p.panel_bg };
        // Web `ConversationItem`: 36 px photo, rows of ~52 px, radius 12.
        let avatar = if group {
            super::group_dm::avatar(app, &conv, &title, 36.0)
        } else {
            Avatar::new(&title, &conv.recipient.id, 36.0)
                .url(url)
                .status(widgets::status_color(status.as_deref()), bg)
                .mobile(super::is_mobile(app, &conv.recipient.id))
        };
        // The newest message, else the status (web: `lastMessage?.content || status`).
        let preview = if !selected && app.has_draft(&format!("dm:{}", conv.id)) {
            // Unsent text left here (9.3), like the web's DM row.
            format!("{}  {}", icons::PENCIL, t("chat.draft"))
        } else {
            // The newest message; else the person's status, or the group's size.
            dm_preview(app, &conv).unwrap_or_else(|| {
                if group {
                    super::group_dm::members_label(&conv)
                } else {
                    super::status_label(status.as_deref()).to_string()
                }
            })
        };
        let (resp, _) = NavRow::new(&title)
            .lead(Lead::Avatar(avatar))
            .sub(Some(&preview))
            .selected(selected)
            .unread(unread > 0)
            .badge(if selected { 0 } else { unread })
            .height(52.0)
            .radius(12)
            .show(ui);
        if resp.clicked() {
            app.call_view = false;
            let _ = app.cmd_tx.send(Cmd::SelectDm { conversation_id: conv.id.clone() });
        }
        resp.context_menu(|ui| {
            if group {
                // A group has no one person to act on: what I can do here is leave.
                let me = app.store.me().map(|m| m.id).unwrap_or_default();
                if ui.add(widgets::MenuItem::new(t("dm.group.leave")).icon(icons::LOG_OUT).danger()).clicked() {
                    let _ = app.cmd_tx.send(Cmd::RemoveGroupMember { conversation_id: conv.id.clone(), user_id: me });
                    ui.close_menu();
                }
            } else {
                super::person_menu::show(app, ui, &conv.recipient.id, &conv.recipient.display_name, None);
            }
        });
    }
}

/// The DM row's second line: the newest message this session has (they
/// arrive live), else the one the list came with; one line, never empty,
/// spoilers hidden.
fn dm_preview(app: &DissonanceApp, conv: &dissonance_core::models::Conversation) -> Option<String> {
    // A send that failed never reached the server: not the last message.
    // A line about the group ("Ana added Bruno") reads as its text.
    let loaded = app
        .store
        .messages(&format!("dm:{}", conv.id))
        .iter().cloned()
        .rev()
        .find(|m| !m.deleted && !m.failed)
        .map(|m| if m.kind == "call" { t("dmCall.lastMessage").to_string() } else if dissonance_core::group_dm::is_line(&m.kind) { dissonance_core::group_dm::line_text(&m) } else { m.content });
    loaded
        .or_else(|| conv.last_message.as_ref().map(|m| m.content.clone()))
        .map(|c| super::markdown::hide_spoilers(&c))
        .map(|c| c.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string())
        .filter(|c| !c.is_empty())
}

#[cfg(test)]
mod tests {
    use super::room_time;

    #[test]
    fn room_time_matches_the_web() {
        let _turn = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        crate::i18n::set_language("en");
        assert_eq!(room_time(30), "now");
        assert_eq!(room_time(12 * 60 + 5), "12 min");
        assert_eq!(room_time(3600 + 2 * 60), "1h02");
        assert_eq!(room_time(27 * 3600), "1d 3h");
        assert_eq!(room_time(-5), "now");
    }
}
