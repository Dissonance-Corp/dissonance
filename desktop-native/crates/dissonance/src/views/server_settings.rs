//! Server settings (full screen): profile, channels, members, roles,
//! invites, danger zone — gated by the viewer's permissions.

use crate::widgets::Tip as _;
use crate::app::{Confirm, DissonanceApp, RoleDraft, RoleTab, ServerSettings, ServerTab, ToastKind};
use crate::widgets::{self, Avatar, Btn, IconButton, Tone};
use crate::{icons, theme};
use super::frame;
use crate::i18n::{t, tf, tn, DateStyle};
use dissonance_core::models::{permissions as perm, Role, ServerDetail};
use dissonance_core::Cmd;
use egui::{Align, Align2, Color32, Context, FontId, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};

/// The web's role color palette.
const ROLE_COLORS: [&str; 20] = [
    "#1ABC9C", "#2ECC71", "#3498DB", "#9B59B6", "#E91E63", "#F1C40F", "#E67E22", "#E74C3C", "#95A5A6", "#607D8B",
    "#11806A", "#1F8B4C", "#206694", "#71368A", "#AD1457", "#C27C0E", "#A84300", "#992D22", "#979C9F", "#546E7A",
];

pub fn page(app: &mut DissonanceApp, ctx: &Context) {
    let Some(mut st) = app.server_settings.clone() else { return };
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        if st.role_editor.is_some() {
            st.role_editor = None;
            app.server_settings = Some(st);
        } else {
            app.server_settings = None;
        }
        return;
    }
    let Some(detail) = app.store.server_detail(&st.server_id) else {
        app.server_settings = None;
        return;
    };
    let perms = app.store.my_permissions(&detail.id);
    // The owner's powers (a platform admin has them too).
    let owner = super::role_access::i_own(app, &detail);
    if let Some((rid, tab)) = st.pending_role.clone() {
        if let Some(role) = detail.roles.iter().find(|r| r.id == rid) {
            let mut d = RoleDraft::from(role);
            if let Some(t) = tab {
                d.tab = t;
            }
            st.role_editor = Some(d);
            st.tab = ServerTab::Roles;
            st.pending_role = None;
        }
    }
    // Drafts follow the server until the user edits them.
    if !st.loaded {
        st.name = detail.name.clone();
        st.description = detail.description.clone().unwrap_or_default();
        st.banner = saved_banner(&detail);
        st.loaded = true;
    }
    let p = theme::pal();
    let mut close = false;
    let tab_before = st.tab;

    // After passing the server on, the danger zone is no longer theirs.
    if st.tab == ServerTab::Danger && !owner {
        st.tab = ServerTab::Members;
    }
    // No plans on this instance: no plan section either.
    if st.tab == ServerTab::Plan && detail.plan.is_none() {
        st.tab = ServerTab::Members;
    }
    // Messages waiting for review: a count on the assisted moderation key.
    let waiting = app.store.automod(&detail.id).map_or(0, |s| s.open);
    if rail(ctx, &mut st, perms, owner, waiting, detail.plan.is_some()) {
        close = true;
    }

    egui::CentralPanel::default().frame(Frame::NONE.fill(p.main_bg)).show(ctx, |ui| {
        // The profile is the server's card itself, without the header.
        if st.tab == ServerTab::Profile {
            profile(app, ui, &mut st, &detail, perms, owner);
            return;
        }
        let (icon, color, title) = meta(st.tab);
        let online = detail.members.iter().filter(|m| matches!(super::status_of(app, &m.user_id).as_deref(), Some("online") | Some("away") | Some("dnd") | Some("idle"))).count();
        let sub = match st.tab {
            ServerTab::Profile => t("serverSettings.sub.profile").to_string(),
            ServerTab::Welcome => t("serverSettings.sub.welcome").to_string(),
            ServerTab::Channels => t("serverSettings.sub.channels").to_string(),
            ServerTab::Members => tn("serverSettings.membersOnline", detail.members.len() as i64, &[("online", &online.to_string())]),
            ServerTab::Roles => t("serverSettings.sub.roles").to_string(),
            ServerTab::Emojis => t("serverSettings.sub.emojis").to_string(),
            ServerTab::Stickers => t("serverSettings.sub.stickers").to_string(),
            ServerTab::Soundboard => t("serverSettings.sub.soundboard").to_string(),
            ServerTab::Invites => tn("serverSettings.invites.activeLinks", app.store.invites(&detail.id).len() as i64, &[]),
            ServerTab::Bans => t("serverSettings.sub.bans").to_string(),
            ServerTab::AutoMod => t("automod.subtitle").to_string(),
            ServerTab::Plan => super::plan::name(detail.plan.as_deref().unwrap_or_default()).to_string(),
            ServerTab::Danger => t("serverSettings.sub.danger").to_string(),
        };
        frame::page(ui, icon, color, title, &sub, |ui| match st.tab {
            ServerTab::Profile => {}
            ServerTab::Welcome => welcome(app, ui, &mut st, &detail),
            ServerTab::Channels => channels(app, ui, &mut st, &detail),
            ServerTab::Members => members(app, ui, &mut st, &detail, perms, owner),
            ServerTab::Roles => match st.role_editor.clone() {
                Some(draft) => role_editor(app, ui, &mut st, &detail, draft, perms, owner),
                None => roles(app, ui, &mut st, &detail, perms, owner),
            },
            ServerTab::Emojis => emojis(app, ui, &mut st, &detail),
            ServerTab::Stickers => stickers(app, ui, &mut st, &detail),
            ServerTab::Soundboard => soundboard(app, ui, &mut st, &detail),
            ServerTab::Invites => invites(app, ui, &detail),
            ServerTab::Bans => bans(app, ui, &detail),
            ServerTab::AutoMod => super::automod::page(app, ui, &detail),
            ServerTab::Plan => super::plan::page(app, ui, &detail),
            ServerTab::Danger => danger(app, ui, &mut st, &detail),
        });
    });

    // The usage changes with every member, channel and emoji: read again on each visit.
    if st.tab == ServerTab::Plan && tab_before != ServerTab::Plan {
        let _ = app.cmd_tx.send(Cmd::LoadPlan { server_id: detail.id.clone() });
        let _ = app.cmd_tx.send(Cmd::LoadBilling { server_id: detail.id.clone() });
    }

    if close {
        app.server_settings = None;
    } else if app.server_settings.is_some() {
        app.server_settings = Some(st);
    }
}

/// Icon, color and title of each tab (web `TABS`).
fn meta(tab: ServerTab) -> (&'static str, Color32, &'static str) {
    match tab {
        ServerTab::Profile => (icons::STORE, crate::theme::pal().accent, t("serverSettings.tabs.profile")),
        ServerTab::Welcome => (icons::SMILE, crate::theme::pal().green, t("serverSettings.tabs.welcome")),
        ServerTab::Channels => (icons::HASH, crate::theme::pal().green, t("serverSettings.tabs.channels")),
        ServerTab::Members => (icons::USERS, crate::theme::pal().link, t("serverSettings.tabs.members")),
        ServerTab::Roles => (icons::SHIELD, crate::theme::pal().yellow, t("serverSettings.tabs.roles")),
        ServerTab::Emojis => (icons::SMILE_PLUS, crate::theme::pal().yellow, t("serverSettings.tabs.emojis")),
        ServerTab::Stickers => (icons::STICKER, frame::hex(0xFF7EB6), t("serverSettings.tabs.stickers")),
        ServerTab::Soundboard => (icons::AUDIO_WAVEFORM, crate::theme::pal().green, t("serverSettings.tabs.soundboard")),
        ServerTab::Invites => (icons::LINK_2, crate::theme::pal().text_brand, t("serverSettings.tabs.invites")),
        ServerTab::Bans => (icons::BAN, crate::theme::pal().text_danger, t("serverSettings.tabs.bans")),
        ServerTab::AutoMod => (icons::SHIELD_CHECK, crate::theme::pal().green, t("serverSettings.tabs.automod")),
        ServerTab::Plan => (icons::GAUGE, super::plan::color(), t("serverSettings.tabs.plan")),
        ServerTab::Danger => (icons::TRIANGLE_ALERT, crate::theme::pal().text_danger, t("serverSettings.danger.title")),
    }
}

/// The rail: the profile apart, the tabs this member may open, delete (the
/// owner) and close at the end. True when closing.
fn rail(ctx: &Context, st: &mut ServerSettings, perms: i64, owner: bool, waiting: u32, has_plan: bool) -> bool {
    use frame::KeyTone;
    let mut tabs: Vec<ServerTab> = Vec::new();
    if perm::has(perms, perm::MANAGE_SERVER) {
        tabs.push(ServerTab::Profile);
    }
    // The web's order; Channels (native only) next to Welcome.
    if perm::has(perms, perm::MANAGE_CHANNELS) {
        tabs.push(ServerTab::Welcome);
        tabs.push(ServerTab::Channels);
    }
    if perm::has(perms, perm::MANAGE_EMOJIS) {
        tabs.push(ServerTab::Emojis);
        tabs.push(ServerTab::Stickers);
    }
    if perm::has(perms, perm::MANAGE_SOUNDS) {
        tabs.push(ServerTab::Soundboard);
    }
    tabs.push(ServerTab::Members);
    tabs.push(ServerTab::Roles);
    if perm::has(perms, perm::MANAGE_INVITES) {
        tabs.push(ServerTab::Invites);
    }
    // Banning and the list of bans: "manage members" (web).
    if perm::has(perms, perm::MANAGE_MEMBERS) {
        tabs.push(ServerTab::Bans);
    }
    // Assisted moderation: the owner's settings, the moderators' queue.
    if perm::has(perms, perm::MANAGE_SERVER) || perm::has(perms, perm::MANAGE_MEMBERS) || perm::has(perms, perm::DELETE_MESSAGES) {
        tabs.push(ServerTab::AutoMod);
    }
    // The hosting plan: every member reads it, where the instance has plans.
    if has_plan {
        tabs.push(ServerTab::Plan);
    }
    // Opened from the server menu by someone who can change nothing here: the plan alone.
    if st.plan_only && has_plan {
        tabs.retain(|tab| *tab == ServerTab::Plan);
    }
    let mut pick = None;
    let mut delete = false;
    let mut close = false;
    frame::rail(
        ctx,
        "server_settings_rail",
        |ui| {
            for (i, tab) in tabs.iter().enumerate() {
                let (icon, _, label) = meta(*tab);
                let key = frame::rail_key(ui, icon, label, st.tab == *tab, KeyTone::Normal);
                // The rail scrolls when it has more keys than fit: bring the section just
                // opened into view (once, so the person can still scroll away from it).
                let shown = egui::Id::new("server_settings_rail_shown");
                if st.tab == *tab && ui.data(|d| d.get_temp::<ServerTab>(shown)) != Some(*tab) {
                    key.scroll_to_me(None);
                    ui.data_mut(|d| d.insert_temp(shown, *tab));
                }
                let reviewer = perm::has(perms, perm::MANAGE_MEMBERS) || perm::has(perms, perm::DELETE_MESSAGES);
                if *tab == ServerTab::AutoMod && reviewer {
                    super::automod::badge(ui, key.rect, waiting);
                }
                if key.clicked() {
                    pick = Some(*tab);
                }
                if i == 0 && tabs.len() > 1 {
                    frame::rail_divider(ui);
                }
            }
        },
        |ui| {
            if owner && frame::rail_key(ui, icons::TRIANGLE_ALERT, t("serverSettings.danger.title"), st.tab == ServerTab::Danger, KeyTone::Danger).clicked() {
                delete = true;
            }
            if frame::close_key(ui).clicked() {
                close = true;
            }
        },
    );
    if delete {
        pick = Some(ServerTab::Danger);
    }
    if let Some(tab) = pick {
        st.tab = tab;
        st.role_editor = None;
    }
    close
}

// ---------------------------------------------------------------------------
// Building blocks
// ---------------------------------------------------------------------------

fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    frame::card(ui, add);
}

fn field_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(theme::strong_font(11.0)).color(theme::text_faint()));
}

fn hint(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(12.0).color(theme::text_faint())).wrap_mode(egui::TextWrapMode::Wrap));
}

/// A text field `w` wide in a horizontal row: 34 px, the same dark fill
/// and border as the page's dropdowns (`widgets::dropdown`), accent when
/// focused.
fn field_in_row(ui: &mut Ui, w: f32, value: &mut String, hint: &str) -> egui::Response {
    field_in_row_marked(ui, w, value, hint, false)
}

/// The same field; `invalid` gives it the red border of a value that can't be used.
pub(super) fn field_in_row_marked(ui: &mut Ui, w: f32, value: &mut String, hint: &str, invalid: bool) -> egui::Response {
    let p = theme::pal();
    let w = w.max(80.0);
    // The fill goes in a slot reserved before the text, so it stays behind.
    let fill = ui.painter().add(egui::Shape::Noop);
    // One allocation (`put` after `allocate` ate the row's spacing).
    let out = ui.allocate_ui_with_layout(Vec2::new(w, 34.0), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_size(Vec2::new(w, 34.0));
        ui.add_space(12.0);
        ui.add(
            egui::TextEdit::singleline(value)
                .frame(false)
                .hint_text(RichText::new(hint).color(p.text_faint))
                .font(FontId::proportional(13.0))
                .text_color(p.text)
                .desired_width(w - 24.0),
        )
    });
    let (rect, resp) = (out.response.rect, out.inner);
    let border = if invalid { p.text_danger } else if resp.has_focus() { p.accent } else if resp.hovered() { p.border } else { p.line };
    ui.painter().set(fill, egui::epaint::RectShape::new(rect, crate::theme::cr(8), p.rail, Stroke::new(1.0_f32, border), egui::StrokeKind::Inside));
    resp
}

/// Bottom "unsaved changes" bar; returns (reset, save).
// ---------------------------------------------------------------------------
// Profile
// ---------------------------------------------------------------------------

/// Ready-made cover gradients, start → end (web `BANNER_PRESETS`).
const BANNER_PRESETS: [(&str, &str); 6] = [
    ("#4E3FD0", "#98734D"),
    ("#7667F5", "#35C98A"),
    ("#F23F43", "#F4B942"),
    ("#28A9F5", "#7667F5"),
    ("#EB459E", "#7667F5"),
    ("#141518", "#3C3F48"),
];

/// The cover the server has saved; `None` is the default one.
fn saved_banner(detail: &ServerDetail) -> Option<(String, String)> {
    Some((detail.banner_from.clone()?, detail.banner_to.clone()?))
}

fn same_banner(a: &Option<(String, String)>, b: &Option<(String, String)>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.0.eq_ignore_ascii_case(&b.0) && a.1.eq_ignore_ascii_case(&b.1),
        (None, None) => true,
        _ => false,
    }
}

fn hex_color(s: &str) -> Color32 {
    theme::parse_hex(s).unwrap_or(theme::accent())
}

/// Month and year of an ISO timestamp, in the app's language.
fn since(iso: &str) -> Option<String> {
    super::parse_time(&Some(iso.to_string())).map(|t| crate::i18n::date(&t, DateStyle::MonthYear))
}

/// "Server profile" (web: the server's own card): the cover gradient with
/// its presets and custom ends on it, the icon (click to change) and the
/// name edited in place with the server's numbers, the description, and
/// shortcuts to the other sections. Name, description and cover wait for
/// the save bar; the icon applies at once.
fn profile(app: &mut DissonanceApp, ui: &mut Ui, st: &mut ServerSettings, detail: &ServerDetail, perms: i64, owner: bool) {
    let p = theme::pal();
    let panel = ui.max_rect();
    let online = detail.members.iter().filter(|m| matches!(super::status_of(app, &m.user_id).as_deref(), Some("online") | Some("away") | Some("dnd") | Some("idle"))).count();
    let members = detail.members.len();
    let roles = detail.roles.iter().filter(|r| !r.is_default).count();
    let mut go = None;

    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let full = ui.available_width();
        let side = frame::side(full);

        // Cover: the server's two-color gradient (the brand one by default).
        let (cover, _) = ui.allocate_exact_size(Vec2::new(full, frame::COVER), Sense::hover());
        match &st.banner {
            Some((a, b)) => {
                let (a, b) = (hex_color(a), hex_color(b));
                frame::gradient_rect(ui, cover, a, a.lerp_to_gamma(b, 0.5), b);
            }
            None => frame::gradient_rect(ui, cover, frame::hex(0x4E3FD0), crate::theme::pal().accent, frame::hex(0x98734D)),
        }
        // A plan without its own cover: the colors can't be picked (the server would refuse them).
        let cover_locked = app.store.plan(&detail.id).is_some_and(|plan| !plan.allows_cover());
        if cover_locked {
            frame::cover_pill(ui, cover, &format!("{}  {}", icons::LOCK, t("serverSettings.coverLocked")), 0.0, |_| {});
        } else {
        let default_label = ui.painter().layout_no_wrap(t("common.default").into(), theme::strong_font(12.0), Color32::WHITE);
        let default_w = default_label.size().x + 16.0;
        let n = BANNER_PRESETS.len() as f32;
        let mut content_w = n * 24.0 + 1.0 + 2.0 * 28.0 + (n + 2.0) * 6.0;
        if st.banner.is_some() {
            content_w += 6.0 + default_w;
        }
        frame::cover_pill(ui, cover, t("serverSettings.coverColor"), content_w, |ui| {
            for (a, b) in BANNER_PRESETS {
                let on = st.banner.as_ref().is_some_and(|(x, y)| x.eq_ignore_ascii_case(a) && y.eq_ignore_ascii_case(b));
                let resp = frame::swatch(ui, on, |ui, c, r| frame::gradient_dot(ui, c, r, hex_color(a), hex_color(b)));
                if resp.tip(format!("{a} → {b}")).clicked() {
                    st.banner = Some((a.to_string(), b.to_string()));
                }
            }
            let (sep, _) = ui.allocate_exact_size(Vec2::new(1.0, 20.0), Sense::hover());
            ui.painter().rect_filled(sep, crate::theme::cr(0), Color32::from_white_alpha(64));
            // A custom gradient: one color picker per end.
            let cur = st.banner.clone().unwrap_or_else(|| (BANNER_PRESETS[0].0.to_string(), BANNER_PRESETS[0].1.to_string()));
            for (end, tip) in [(0, t("serverSettings.coverStart")), (1, t("serverSettings.coverEnd"))] {
                let c = hex_color(if end == 0 { &cur.0 } else { &cur.1 });
                let mut rgb = [c.r(), c.g(), c.b()];
                ui.spacing_mut().interact_size = Vec2::splat(28.0);
                let r = egui::color_picker::color_edit_button_srgb(ui, &mut rgb).tip(tip);
                let ring = if r.hovered() { Color32::WHITE } else { Color32::from_white_alpha(180) };
                ui.painter().rect_stroke(r.rect, crate::theme::cr(8), Stroke::new(2.0_f32, ring), egui::StrokeKind::Inside);
                if r.changed() {
                    let hex = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                    let mut next = cur.clone();
                    if end == 0 {
                        next.0 = hex;
                    } else {
                        next.1 = hex;
                    }
                    st.banner = Some(next);
                }
            }
            if st.banner.is_some() {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(default_w, 28.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, crate::theme::cr(8), Color32::from_white_alpha(26));
                }
                let fg = if resp.hovered() { Color32::WHITE } else { Color32::from_white_alpha(204) };
                ui.painter().text(r.center(), Align2::CENTER_CENTER, t("common.default"), theme::strong_font(12.0), fg);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    st.banner = None;
                }
            }
        });
        }
        if detail.icon_url.is_some() {
            let label = ui.painter().layout_no_wrap(t("serverSettings.removeIcon").into(), theme::strong_font(12.0), p.red);
            let r = Rect::from_min_size(egui::pos2(cover.right() - 20.0 - label.size().x - 24.0, cover.bottom() - 12.0 - 32.0), Vec2::new(label.size().x + 24.0, 32.0));
            let resp = ui.interact(r, ui.id().with("remove_icon"), Sense::click());
            ui.painter().rect_filled(r, crate::theme::cr(8), p.rail.gamma_multiply(if resp.hovered() { 0.75 } else { 0.55 }));
            ui.painter().text(r.center(), Align2::CENTER_CENTER, t("serverSettings.removeIcon"), theme::strong_font(12.0), crate::theme::pal().text_danger);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                st.saving = true;
                let _ = app.cmd_tx.send(Cmd::UpdateServer { server_id: detail.id.clone(), name: None, description: None, icon: Some(None), banner: None });
            }
        }

        // The icon: click to pick a new one.
        let url = super::media_url(app, detail.icon_url.as_deref());
        let tip = if st.saving { t("common.uploading") } else { t("serverSettings.changeIcon") };
        let (photo, resp) = frame::photo_tile(ui, cover, side, icons::PENCIL, tip, |ui, r| {
            ui.painter().rect_filled(r, crate::theme::cr(22), p.surface);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, widgets::initials(if st.name.trim().is_empty() { &detail.name } else { &st.name }), theme::strong_font(30.0), Color32::WHITE);
            if let Some(url) = url {
                widgets::paint_cover(ui, r, &url, crate::theme::cr(22));
            }
        });
        if resp.clicked() && !st.saving {
            pick_icon(app, st, detail);
        }

        // Name, edited right in the title, and the server's numbers.
        let x = photo.right() + 26.0;
        let max_w = cover.right() - side - x;
        let edit = frame::title_edit(ui, x, cover.bottom() + 8.0, max_w, &mut st.name, 100);
        let mut mx = x;
        let y = edit.bottom() + 4.0;
        let font = FontId::proportional(13.0);
        let dot = Rect::from_min_size(egui::pos2(mx, y + 5.0), Vec2::splat(8.0));
        ui.painter().circle_filled(dot.center(), 4.0, p.green);
        mx += 14.0;
        let mut facts = vec![tf("serverSettings.onlineCount", &[("n", &online.to_string())]), tn("serverSettings.membersCount", members as i64, &[])];
        if let Some(s) = detail.created_at.as_deref().and_then(since) {
            facts.push(tf("serverSettings.since", &[("date", &s)]));
        }
        for fact in facts {
            let g = ui.painter().layout_no_wrap(fact, font.clone(), p.text_muted);
            let w = g.size().x;
            ui.painter().galley(egui::pos2(mx, y), g, p.text_muted);
            mx += w + 16.0;
        }

        ui.add_space((photo.bottom() + 6.0 + 28.0 - ui.cursor().top()).max(0.0));
        Frame::NONE.inner_margin(Margin { left: side as i8, right: side as i8, top: 0, bottom: 112 }).show(ui, |ui| {
            let w = (full - 2.0 * side).max(200.0);
            ui.set_width(w);
            ui.spacing_mut().item_spacing = Vec2::new(14.0, 14.0);
            frame::grid_card(ui, |ui| {
                frame::card_title(ui, t("serverSettings.description"), t("serverSettings.descriptionHint"));
                let id = ui.id().with("server_description");
                frame::field_frame(ui, id, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut st.description)
                            .id(id)
                            .hint_text(RichText::new(t("serverSettings.descriptionPlaceholder")).color(p.text_faint))
                            .desired_rows(3)
                            .frame(false)
                            .margin(Margin::ZERO)
                            .desired_width(f32::INFINITY),
                    )
                });
            });

            let mut tiles: Vec<(ServerTab, String)> = Vec::new();
            if perm::has(perms, perm::MANAGE_CHANNELS) {
                tiles.push((ServerTab::Welcome, t("serverSettings.sub.welcomeTile").into()));
                tiles.push((ServerTab::Channels, t("serverSettings.sub.channels").into()));
            }
            if perm::has(perms, perm::MANAGE_EMOJIS) {
                tiles.push((ServerTab::Emojis, t("serverSettings.sub.emojisTile").into()));
                tiles.push((ServerTab::Stickers, t("serverSettings.sub.stickersTile").into()));
            }
            if perm::has(perms, perm::MANAGE_SOUNDS) {
                tiles.push((ServerTab::Soundboard, t("serverSettings.sub.soundboardTile").into()));
            }
            tiles.push((ServerTab::Members, tn("serverSettings.peopleOnline", members as i64, &[("online", &online.to_string())])));
            tiles.push((ServerTab::Roles, tn("serverSettings.rolesAndPermissions", roles as i64, &[])));
            if perm::has(perms, perm::MANAGE_INVITES) {
                tiles.push((ServerTab::Invites, t("serverSettings.sub.invites").into()));
            }
            if detail.plan.is_some() {
                tiles.push((ServerTab::Plan, t("serverSettings.sub.planTile").into()));
            }
            let half = (w - 14.0) / 2.0;
            for pair in tiles.chunks(2) {
                ui.horizontal(|ui| {
                    for (tab, sub) in pair {
                        if shortcut(ui, half, *tab, sub).clicked() {
                            go = Some(*tab);
                        }
                    }
                });
            }
        });
    });

    // Owner only: delete, in the bottom-right corner.
    if owner {
        let label = ui.painter().layout_no_wrap(t("serverSettings.danger.title").into(), theme::strong_font(14.0), p.red);
        let w = label.size().x + 16.0 + 8.0 + 32.0;
        let r = Rect::from_min_size(egui::pos2(panel.right() - 32.0 - w, panel.bottom() - 24.0 - 40.0), Vec2::new(w, 40.0));
        egui::Area::new(ui.id().with("delete_server"))
            .order(egui::Order::Foreground)
            .fixed_pos(r.min)
            .show(ui.ctx(), |ui| {
                let (r, resp) = ui.allocate_exact_size(r.size(), Sense::click());
                let hot = resp.hovered();
                ui.painter().rect_filled(r, crate::theme::cr(12), if hot { crate::theme::pal().red } else { p.red.gamma_multiply(0.1) });
                let fg = if hot { Color32::WHITE } else { p.red };
                ui.painter().text(egui::pos2(r.left() + 16.0 + 8.0, r.center().y), Align2::CENTER_CENTER, icons::TRIANGLE_ALERT, FontId::proportional(16.0), fg);
                ui.painter().text(egui::pos2(r.left() + 16.0 + 24.0, r.center().y), Align2::LEFT_CENTER, t("serverSettings.danger.title"), theme::strong_font(14.0), fg);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    go = Some(ServerTab::Danger);
                }
            });
    }

    let saved = saved_banner(detail);
    let banner_changed = !same_banner(&st.banner, &saved);
    let dirty = st.name.trim() != detail.name || st.description.trim() != detail.description.as_deref().unwrap_or("").trim() || banner_changed;
    if dirty {
        let (reset, save) = frame::save_bar(ui, panel, st.saving, !st.name.trim().is_empty());
        if reset {
            st.loaded = false;
        }
        if save {
            st.saving = true;
            let _ = app.cmd_tx.send(Cmd::UpdateServer {
                server_id: detail.id.clone(),
                name: Some(st.name.trim().chars().take(100).collect()),
                description: Some(st.description.trim().to_string()),
                icon: None,
                // Only when touched: back to the default cover clears both colors.
                banner: banner_changed.then(|| st.banner.clone()),
            });
        }
    }
    if let Some(tab) = go {
        st.tab = tab;
    }
}

/// A shortcut tile to another section: colored icon, name, summary, chevron.
fn shortcut(ui: &mut Ui, w: f32, tab: ServerTab, sub: &str) -> egui::Response {
    let p = theme::pal();
    let (icon, color, title) = meta(tab);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 74.0), Sense::click());
    let hot = resp.hovered();
    ui.painter().rect(r, crate::theme::cr(12), p.column, Stroke::new(1.0_f32, if hot { crate::theme::pal().border } else { p.line }), egui::StrokeKind::Inside);
    let tile = Rect::from_min_size(egui::pos2(r.left() + 16.0, r.center().y - 20.0), Vec2::splat(40.0));
    ui.painter().rect_filled(tile, crate::theme::cr(10), color.gamma_multiply(0.14));
    ui.painter().text(tile.center(), Align2::CENTER_CENTER, icon, FontId::proportional(19.0), color);
    let x = tile.right() + 14.0;
    let max_w = r.right() - 16.0 - 16.0 - 8.0 - x;
    let t = widgets::elided(ui, title, theme::strong_font(14.0), p.text, max_w);
    let s = widgets::elided(ui, sub, FontId::proportional(12.0), p.text_faint, max_w);
    let top = r.center().y - (t.size().y + 2.0 + s.size().y) / 2.0;
    let th = t.size().y;
    ui.painter().galley(egui::pos2(x, top), t, p.text);
    ui.painter().galley(egui::pos2(x, top + th + 2.0), s, p.text_faint);
    ui.painter().text(egui::pos2(r.right() - 16.0, r.center().y), Align2::RIGHT_CENTER, icons::CHEVRON_RIGHT, FontId::proportional(16.0), if hot { p.text } else { p.text_faint });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn pick_icon(app: &mut DissonanceApp, st: &mut ServerSettings, detail: &ServerDetail) {
    if let Some(path) = rfd::FileDialog::new().add_filter("image", &["png", "jpg", "jpeg", "gif", "webp"]).pick_file() {
        match std::fs::read(&path) {
            Ok(bytes) => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "icon.png".into());
                st.saving = true;
                let _ = app.cmd_tx.send(Cmd::UploadServerIcon { server_id: detail.id.clone(), content_type: super::chat::guess_mime(&name), name, bytes });
            }
            Err(e) => app.toast(ToastKind::Error, tf("settings.account.readFailed", &[("error", &e.to_string())])),
        }
    }
}

// ---------------------------------------------------------------------------
// Channels
// ---------------------------------------------------------------------------

/// Width of a "Create" button (`Btn::primary`, measured), so rows end flush.
const CREATE_W: f32 = 74.0;

fn channels(app: &mut DissonanceApp, ui: &mut Ui, st: &mut ServerSettings, detail: &ServerDetail) {
    card(ui, |ui| {
        field_label(ui, t("serverSettings.channels.new"));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            // Ends flush with the card: two dropdowns, Create, 8 px gaps.
            field_in_row(ui, ui.available_width() - 120.0 - 170.0 - CREATE_W - 3.0 * 8.0, &mut st.new_channel_name, t("serverSettings.channels.namePlaceholder"));
            let kinds: [(&str, &str, &str); 3] = [
                ("text", t("serverSettings.channels.text"), icons::HASH),
                ("voice", t("serverSettings.channels.voice"), icons::VOLUME_2),
                ("polls", t("serverSettings.channels.polls"), icons::CHART_COLUMN),
            ];
            let kind = kinds.iter().find(|k| k.0 == st.new_channel_kind).unwrap_or(&kinds[0]);
            let choices: Vec<widgets::Choice> =
                kinds.iter().map(|k| widgets::Choice { icon: Some(k.2), label: k.1.into(), current: k.0 == kind.0 }).collect();
            if let Some(i) = widgets::dropdown(ui, "new_channel_kind", 120.0, 34.0, Some(kind.2), kind.1, &choices, true) {
                st.new_channel_kind = kinds[i].0.into();
            }
            let cat_name = st
                .new_channel_category
                .as_ref()
                .and_then(|id| detail.categories.iter().find(|c| &c.id == id))
                .map(|c| c.name.clone())
                .unwrap_or_else(|| t("serverSettings.channels.noCategory").into());
            let mut cats = vec![widgets::Choice { icon: None, label: t("serverSettings.channels.noCategory").into(), current: st.new_channel_category.is_none() }];
            cats.extend(detail.categories.iter().map(|c| widgets::Choice {
                icon: Some(icons::FOLDER),
                label: c.name.clone(),
                current: st.new_channel_category.as_deref() == Some(c.id.as_str()),
            }));
            if let Some(i) = widgets::dropdown(ui, "new_channel_cat", 170.0, 34.0, Some(icons::FOLDER), &cat_name, &cats, true) {
                st.new_channel_category = i.checked_sub(1).map(|i| detail.categories[i].id.clone());
            }
            let ok = !st.new_channel_name.trim().is_empty() && !st.saving;
            if ui.add(Btn::primary(t("common.create")).enabled(ok)).clicked() {
                st.saving = true;
                let _ = app.cmd_tx.send(Cmd::CreateChannel {
                    server_id: detail.id.clone(),
                    name: st.new_channel_name.trim().to_string(),
                    kind: st.new_channel_kind.clone(),
                    category_id: st.new_channel_category.clone(),
                    topic: None,
                    open: false,
                });
                st.new_channel_name.clear();
            }
        });
        ui.add_space(4.0);
        field_label(ui, t("serverSettings.channels.newCategory"));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            field_in_row(ui, ui.available_width() - CREATE_W - 8.0, &mut st.new_category_name, t("serverSettings.channels.categoryName"));
            let ok = !st.new_category_name.trim().is_empty() && !st.saving;
            if ui.add(Btn::primary(t("common.create")).enabled(ok)).clicked() {
                st.saving = true;
                let _ = app.cmd_tx.send(Cmd::CreateCategory { server_id: detail.id.clone(), name: st.new_category_name.trim().to_string() });
                st.new_category_name.clear();
            }
        });
    });

    let mut groups: Vec<(String, Vec<&dissonance_core::models::Channel>)> = Vec::new();
    groups.push((t("serverSettings.channels.noCategory").into(), detail.channels.iter().filter(|c| c.category_id.is_none()).collect()));
    let mut cats = detail.categories.clone();
    cats.sort_by_key(|c| c.position);
    for c in &cats {
        groups.push((c.name.clone(), detail.channels.iter().filter(|ch| ch.category_id.as_deref() == Some(c.id.as_str())).collect()));
    }
    for (name, list) in groups {
        if list.is_empty() {
            continue;
        }
        card(ui, |ui| {
            field_label(ui, &name);
            ui.add_space(4.0);
            for ch in list {
                let icon = match ch.channel_type.as_str() {
                    "voice" => icons::VOLUME_2,
                    "polls" => icons::CHART_COLUMN,
                    _ => icons::HASH,
                };
                channel_row(app, ui, detail, ch, icon);
            }
        });
    }
}

/// One channel in the list: 36 px row with a hover fill, icon, name, topic
/// (faint, cut), and the edit / delete keys in fixed slots on the right
/// (the default channel can't be deleted: its slot stays empty, so the
/// pencils line up).
fn channel_row(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, ch: &dissonance_core::models::Channel, icon: &str) {
    let p = theme::pal();
    let (row, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::hover());
    let hot = resp.hovered() || ui.rect_contains_pointer(row);
    if hot {
        ui.painter().rect_filled(row, crate::theme::cr(6), p.hover_bg.gamma_multiply(0.5));
    }
    let y = row.center().y;
    ui.painter().text(egui::pos2(row.left() + 16.0, y), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), p.text_faint);
    let trash = Rect::from_center_size(egui::pos2(row.right() - 18.0, y), Vec2::splat(28.0));
    let pencil = Rect::from_center_size(egui::pos2(trash.center().x - 32.0, y), Vec2::splat(28.0));
    let x = row.left() + 34.0;
    let name = widgets::elided(ui, &ch.name, FontId::proportional(14.0), p.text, (pencil.left() - 12.0 - x).max(20.0));
    let name_w = name.size().x;
    ui.painter().galley(egui::pos2(x, y - name.size().y / 2.0), name, p.text);
    if let Some(t) = ch.topic.as_deref().filter(|t| !t.is_empty()) {
        let tx = x + name_w + 10.0;
        let room = pencil.left() - 12.0 - tx;
        if room > 30.0 {
            let g = widgets::elided(ui, t, FontId::proportional(12.0), p.text_faint, room);
            ui.painter().galley(egui::pos2(tx, y - g.size().y / 2.0), g, p.text_faint);
        }
    }
    if crate::widgets::place(ui, pencil, IconButton::new(icons::PENCIL, t("common.edit")).size(28.0, 15.0)).clicked() {
        super::edit_channel::open(app, &detail.id, ch);
    }
    if !ch.is_default && crate::widgets::place(ui, trash, IconButton::new(icons::TRASH_2, t("serverSettings.channels.delete")).size(28.0, 15.0).tone(Tone::Danger)).clicked() {
        app.confirm = Some(Confirm::DeleteChannel(detail.id.clone(), ch.id.clone(), ch.name.clone()));
    }
}

/// The soundboard: add (the same trim dialog as the call's), hear it,
/// rename in place, change the emoji and volume, remove; up to the server's limit (100).
fn soundboard(app: &mut DissonanceApp, ui: &mut Ui, st: &mut ServerSettings, detail: &ServerDetail) {
    let p = theme::pal();
    let (list, limit) = app.store.sounds(&detail.id).unwrap_or_default();
    let limit = if limit == 0 { 48 } else { limit };
    let full = list.len() >= limit;
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 150.0);
                ui.label(RichText::new(t("serverSettings.sounds.add")).font(theme::strong_font(14.0)).color(p.text));
                hint(ui, t("serverSettings.sounds.addHint"));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = format!("{}  {}", icons::PLUS, t("serverSettings.sounds.add"));
                if ui.add(Btn::primary(&label).enabled(!full)).clicked() {
                    app.add_sound = Some(super::soundboard::AddSound::new(&detail.id));
                }
            });
        });
    });

    card(ui, |ui| {
        ui.horizontal(|ui| {
            field_label(ui, t("serverSettings.sounds.list"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let color = if full { p.red } else { p.text_faint };
                ui.label(RichText::new(format!("{}/{limit}", list.len())).font(theme::strong_font(12.0)).color(color));
            });
        });
        ui.add_space(4.0);
        if list.is_empty() {
            ui.add_space(12.0);
            ui.vertical_centered(|ui| ui.label(theme::faint(t("serverSettings.sounds.empty"))));
            ui.add_space(12.0);
        }
        for s in &list {
            let (row, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
            let hot = resp.hovered() || ui.rect_contains_pointer(row);
            if hot {
                ui.painter().rect_filled(row, crate::theme::cr(6), p.hover_bg.gamma_multiply(0.5));
            }
            // Hear it alone, in a call or not; Stop while it plays (web).
            let playing = app.store.previewing(&s.url);
            if playing {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
            let play = Rect::from_center_size(egui::pos2(row.left() + 20.0, row.center().y), Vec2::splat(32.0));
            let pr = ui.interact(play, ui.id().with(("sound_play", &s.id)), Sense::click());
            let on = pr.hovered();
            ui.painter().rect_filled(play, crate::theme::cr(8), if on { p.accent } else { theme::shade(p.rail_bg, 1.25) });
            let (glyph, size) = if playing { (icons::SQUARE, 13.0) } else { (icons::PLAY, 14.0) };
            ui.painter().text(play.center(), Align2::CENTER_CENTER, glyph, FontId::proportional(size), if on { Color32::WHITE } else { p.text_muted });
            let tip = if playing {
                tf("serverSettings.sounds.stopNamed", &[("name", &s.name)])
            } else {
                tf("serverSettings.sounds.playNamed", &[("name", &s.name)])
            };
            if pr.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip).clicked() {
                let _ = app.cmd_tx.send(if playing { Cmd::StopPreview } else { Cmd::PreviewSound { url: s.url.clone(), volume: s.volume } });
            }
            // The sound's emoji; clicking opens the picker (standard emoji
            // only: the server keeps up to 16 characters of it).
            let key = Rect::from_center_size(egui::pos2(row.left() + 56.0, row.center().y), Vec2::new(36.0, 32.0));
            let kr = ui.interact(key, ui.id().with(("sound_emoji", &s.id)), Sense::click());
            let open = st.sound_emoji_open.as_deref() == Some(s.id.as_str());
            let edge = if open {
                p.accent
            } else if kr.hovered() {
                p.border
            } else {
                p.line
            };
            ui.painter().rect(key, crate::theme::cr(8), p.rail, Stroke::new(1.0_f32, edge), egui::StrokeKind::Inside);
            match s.emoji.as_deref().map(str::trim).filter(|e| crate::emoji::image_for(e).is_some()) {
                Some(e) => super::emoji_picker::paint(ui, Rect::from_center_size(key.center(), Vec2::splat(20.0)), e),
                None => {
                    ui.painter().text(key.center(), Align2::CENTER_CENTER, icons::SMILE, FontId::proportional(15.0), p.text_faint);
                }
            }
            if kr.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("serverSettings.sounds.changeEmoji")).clicked() {
                st.sound_emoji_open = if open { None } else { Some(s.id.clone()) };
                app.emoji_picker = Default::default();
            }
            if st.sound_emoji_open.as_deref() == Some(s.id.as_str()) {
                sound_emoji_popup(app, ui, st, detail, s, &key);
            }
            // The name, edited in place.
            let draft = st.sound_names.entry(s.id.clone()).or_insert_with(|| s.name.clone());
            let text_w = ui.fonts(|f| f.layout_no_wrap(draft.clone(), theme::strong_font(14.0), p.text).size().x);
            let field = Rect::from_min_size(egui::pos2(key.right() + 12.0, row.center().y - 15.0), Vec2::new((text_w.max(16.0) + 6.0).min(220.0), 30.0));
            let edit = crate::widgets::place(ui, 
                field,
                egui::TextEdit::singleline(draft)
                    .font(theme::strong_font(14.0))
                    .text_color(p.text)
                    .frame(false)
                    .char_limit(32)
                    .margin(egui::Margin::symmetric(2, 6)),
            );
            if edit.has_focus() {
                ui.painter().rect_stroke(field.expand(2.0), crate::theme::cr(6), Stroke::new(1.0_f32, p.accent), egui::StrokeKind::Inside);
            }
            if edit.lost_focus() {
                let next = draft.trim().to_string();
                if next.is_empty() || next == s.name {
                    *draft = s.name.clone();
                } else {
                    let _ = app.cmd_tx.send(Cmd::UpdateSound {
                        server_id: detail.id.clone(),
                        sound_id: s.id.clone(),
                        name: Some(next),
                        emoji: None,
                        volume: None,
                    });
                }
            }
            // Right side: remove (on hover), the volume, the play count.
            let trash = Rect::from_center_size(egui::pos2(row.right() - 22.0, row.center().y), Vec2::splat(28.0));
            if hot && crate::widgets::place(ui, trash, IconButton::new(icons::TRASH_2, t("serverSettings.sounds.remove")).size(28.0, 15.0).tone(Tone::Danger)).clicked() {
                let _ = app.cmd_tx.send(Cmd::DeleteSound { server_id: detail.id.clone(), sound_id: s.id.clone() });
            }
            let vol = st.sound_volumes.entry(s.id.clone()).or_insert(s.volume * 100.0);
            let pill = Rect::from_center_size(egui::pos2(row.right() - 44.0 - 55.0, row.center().y), Vec2::new(110.0, 32.0));
            let mut committed = false;
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(pill), |ui| {
                let r = widgets::volume_pill(ui, ("sound_volume", &s.id), vol, 100.0, 110.0);
                committed = r.drag_stopped() || (r.changed() && !r.dragged());
            });
            if committed && (*vol / 100.0 - s.volume).abs() > 0.004 {
                let _ = app.cmd_tx.send(Cmd::UpdateSound {
                    server_id: detail.id.clone(),
                    sound_id: s.id.clone(),
                    name: None,
                    emoji: None,
                    volume: Some(*vol / 100.0),
                });
            }
            let plays = tn("serverSettings.sounds.plays", s.plays as i64, &[]);
            ui.painter().text(
                egui::pos2(pill.left() - 12.0, row.center().y),
                Align2::RIGHT_CENTER,
                plays,
                FontId::proportional(11.0),
                p.text_faint,
            );
        }
    });
    // Names and volumes change on the server too.
    st.sound_names.retain(|id, _| list.iter().any(|s| &s.id == id));
    st.sound_volumes.retain(|id, _| list.iter().any(|s| &s.id == id));
    for s in &list {
        if !ui.memory(|m| m.focused().is_some()) {
            if let Some(d) = st.sound_names.get_mut(&s.id) {
                if *d != s.name {
                    *d = s.name.clone();
                }
            }
        }
        if ui.input(|i| i.pointer.primary_down()) {
            continue; // mid-drag: keep the pill where the hand is
        }
        if let Some(v) = st.sound_volumes.get_mut(&s.id) {
            if (*v / 100.0 - s.volume).abs() > 0.004 {
                *v = s.volume * 100.0;
            }
        }
    }
}

/// The picker under a sound's emoji key (standard emoji only), with a way
/// back to none. A pick, a click outside or Esc closes it.
fn sound_emoji_popup(
    app: &mut DissonanceApp,
    ui: &Ui,
    st: &mut ServerSettings,
    detail: &ServerDetail,
    s: &dissonance_core::models::Sound,
    key: &Rect,
) {
    let ctx = ui.ctx().clone();
    let screen = ctx.screen_rect();
    let size = Vec2::new(426.0, 500.0);
    let pos = egui::pos2(
        key.left().clamp(screen.left() + 8.0, screen.right() - size.x - 8.0),
        (key.bottom() + 6.0).min(screen.bottom() - size.y - 8.0).max(screen.top() + 8.0),
    );
    let mut change: Option<Option<String>> = None;
    let area = egui::Area::new(ui.id().with(("sound_emoji_popup", &s.id))).order(egui::Order::Foreground).fixed_pos(pos).show(&ctx, |ui| {
        let p = theme::pal();
        Frame::NONE
            .fill(p.main_bg)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(crate::theme::cr(12))
            .inner_margin(Margin::same(12))
            .shadow(ui.visuals().popup_shadow)
            .show(ui, |ui| {
                if let Some(e) = super::emoji_picker::picker_standard(app, ui) {
                    change = Some(Some(e));
                }
                if s.emoji.is_some() {
                    ui.add_space(8.0);
                    if ui.add(Btn::secondary(t("serverSettings.sounds.noEmoji")).small()).clicked() {
                        change = Some(None);
                    }
                }
            });
    });
    if let Some(emoji) = change {
        let _ = app.cmd_tx.send(Cmd::UpdateSound {
            server_id: detail.id.clone(),
            sound_id: s.id.clone(),
            name: None,
            emoji: Some(emoji),
            volume: None,
        });
        st.sound_emoji_open = None;
        return;
    }
    let outside = ctx.input(|i| i.pointer.any_pressed())
        && !area.response.contains_pointer()
        && !ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| key.contains(p));
    if outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        st.sound_emoji_open = None;
    }
}

/// Stickers: add (images from disk, names from the files), edit name,
/// related emoji and description in place (saved on Enter or leaving the
/// field), remove; up to 30.
fn stickers(app: &mut DissonanceApp, ui: &mut Ui, st: &mut ServerSettings, detail: &ServerDetail) {
    let p = theme::pal();
    let (list, limit) = app.store.server_stickers(&detail.id).unwrap_or_default();
    let limit = if limit == 0 { 30 } else { limit };
    let full = list.len() >= limit;
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 170.0);
                ui.label(RichText::new(t("serverSettings.stickers.add")).font(theme::strong_font(14.0)).color(p.text));
                hint(ui, t("serverSettings.stickers.addHint"));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = format!("{}  {}", icons::IMAGE_PLUS, t("common.uploadImage"));
                if ui.add(Btn::primary(&label).enabled(!full)).clicked() {
                    if let Some(files) = rfd::FileDialog::new().add_filter("image", &["png", "apng", "gif", "webp"]).pick_files() {
                        for path in files.into_iter().take(limit - list.len()) {
                            let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "sticker.png".into());
                            match std::fs::read(&path) {
                                Ok(bytes) => {
                                    let name = sticker_name_from_file(&file_name);
                                    let _ = app.cmd_tx.send(Cmd::CreateSticker { server_id: detail.id.clone(), name, file_name, bytes });
                                }
                                Err(e) => app.toast(crate::app::ToastKind::Error, tf("common.readFileFailed", &[("file", &file_name), ("error", &e.to_string())])),
                            }
                        }
                    }
                }
            });
        });
    });

    card(ui, |ui| {
        ui.horizontal(|ui| {
            field_label(ui, t("serverSettings.stickers.list"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let color = if full { p.red } else { p.text_faint };
                ui.label(RichText::new(format!("{}/{limit}", list.len())).font(theme::strong_font(12.0)).color(color));
            });
        });
        ui.add_space(4.0);
        if list.is_empty() {
            ui.add_space(12.0);
            ui.vertical_centered(|ui| ui.label(theme::faint(t("serverSettings.stickers.empty"))));
            ui.add_space(12.0);
        }
        // Web `StickerRow`: px-4 py-2, a line between rows, the row lit on hover; the image
        // (56 px), then name and emoji side by side over the description (32 px fields).
        ui.spacing_mut().item_spacing.y = 0.0;
        let n = list.len();
        for (i, s) in list.iter().enumerate() {
            let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 84.0), Sense::hover());
            // Edge to edge of the card (its 16 px padding is the row's px-4).
            let band = row.expand2(Vec2::new(16.0, 0.0));
            let hot = ui.rect_contains_pointer(band);
            if hot {
                ui.painter().rect_filled(band, egui::CornerRadius::ZERO, p.hover_bg.gamma_multiply(0.5));
            }
            if i + 1 < n {
                ui.painter().hline(band.x_range(), band.bottom() - 0.5, Stroke::new(1.0_f32, p.line));
            }
            // Everything is placed in a child: `put` moves the cursor of the Ui it is
            // called on, and the next row would start under whatever was placed last.
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(row));
            let ui = &mut ui;
            let img = Rect::from_min_size(egui::pos2(row.left(), row.center().y - 28.0), Vec2::splat(56.0));
            egui::Image::new(super::stickers::url(&s.id)).show_loading_spinner(false).paint_at(ui, img);
            let draft = st
                .sticker_drafts
                .entry(s.id.clone())
                .or_insert_with(|| (s.name.clone(), s.emoji.clone().unwrap_or_default(), s.description.clone().unwrap_or_default()));
            // Right: the GIF tag, then the remove key (32 px).
            let trash = Rect::from_min_size(egui::pos2(row.right() - 32.0, row.center().y - 16.0), Vec2::splat(32.0));
            let mut right = trash.left() - 12.0;
            if s.animated {
                let g = ui.painter().layout_no_wrap("GIF".into(), theme::strong_font(10.0), p.text_muted);
                let tag = Rect::from_min_size(egui::pos2(right - g.size().x - 12.0, row.center().y - 9.0), Vec2::new(g.size().x + 12.0, 18.0));
                ui.painter().rect_filled(tag, crate::theme::cr(4), p.surface);
                ui.painter().galley(tag.center() - g.size() / 2.0, g, p.text_muted);
                right = tag.left() - 12.0;
            }
            let x = img.right() + 12.0;
            let field = |ui: &mut Ui, rect: Rect, text: &mut String, font: FontId, color: Color32, hint: &str, limit: usize, centered: bool| {
                let mut edit = egui::TextEdit::singleline(text)
                    .font(font)
                    .text_color(color)
                    .hint_text(RichText::new(hint).color(p.text_faint))
                    .frame(false)
                    .char_limit(limit)
                    .vertical_align(Align::Center)
                    .margin(egui::Margin::symmetric(8, 0));
                if centered {
                    edit = edit.horizontal_align(Align::Center);
                }
                let edit = crate::widgets::place(ui, rect, edit);
                // Web: no border until hovered (line) or focused (brand).
                let stroke = if edit.has_focus() { p.accent } else if edit.hovered() { p.line } else { Color32::TRANSPARENT };
                ui.painter().rect_stroke(rect, crate::theme::cr(6), Stroke::new(1.0_f32, stroke), egui::StrokeKind::Inside);
                edit
            };
            let top = row.top() + 8.0;
            let name_r = Rect::from_min_max(egui::pos2(x, top), egui::pos2(right - 4.0 - 56.0, top + 32.0));
            let emoji_r = Rect::from_min_size(egui::pos2(name_r.right() + 4.0, top), Vec2::new(56.0, 32.0));
            let desc_r = Rect::from_min_max(egui::pos2(x, top + 36.0), egui::pos2(emoji_r.right(), top + 68.0));
            let name = field(ui, name_r, &mut draft.0, theme::strong_font(14.0), p.text, t("common.name"), 30, false);
            let emoji = field(ui, emoji_r, &mut draft.1, FontId::proportional(14.0), p.text, "😀", 16, true);
            let desc = field(ui, desc_r, &mut draft.2, FontId::proportional(12.0), p.text_muted, t("serverSettings.stickers.descriptionPlaceholder"), 100, false);
            let update = |name: Option<String>, emoji: Option<String>, description: Option<String>| {
                let _ = app.cmd_tx.send(Cmd::UpdateSticker { server_id: detail.id.clone(), sticker_id: s.id.clone(), name, emoji, description });
            };
            if name.lost_focus() {
                let next = draft.0.trim().to_string();
                if next.chars().count() < 2 || next == s.name {
                    draft.0 = s.name.clone();
                } else {
                    update(Some(next), None, None);
                }
            }
            if emoji.lost_focus() && draft.1.trim() != s.emoji.as_deref().unwrap_or("") {
                update(None, Some(draft.1.trim().to_string()), None);
            }
            if desc.lost_focus() && draft.2.trim() != s.description.as_deref().unwrap_or("") {
                update(None, None, Some(draft.2.trim().to_string()));
            }
            // Web: shown while the row is hovered or one of its fields is being edited.
            let editing = name.has_focus() || emoji.has_focus() || desc.has_focus();
            if (hot || editing) && crate::widgets::place(ui, trash, IconButton::new(icons::TRASH_2, t("serverSettings.stickers.remove")).size(32.0, 16.0).tone(Tone::Danger)).clicked() {
                let _ = app.cmd_tx.send(Cmd::DeleteSticker { server_id: detail.id.clone(), sticker_id: s.id.clone() });
            }
        }
    });
    // The server's version wins once nobody is typing.
    st.sticker_drafts.retain(|id, _| list.iter().any(|s| &s.id == id));
    if !ui.memory(|m| m.focused().is_some()) {
        for s in &list {
            if let Some(d) = st.sticker_drafts.get_mut(&s.id) {
                *d = (s.name.clone(), s.emoji.clone().unwrap_or_default(), s.description.clone().unwrap_or_default());
            }
        }
    }
}

/// A sticker name from a file name: spaces for separators, 2–30 characters.
fn sticker_name_from_file(file: &str) -> String {
    let base = file.rsplit_once('.').map(|(b, _)| b).unwrap_or(file);
    let spaced: String = base.chars().map(|c| if c == '_' || c == '-' { ' ' } else { c }).collect();
    let name: String = spaced.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(30).collect();
    if name.chars().count() >= 2 { name } else { t("serverSettings.stickers.defaultName").into() }
}

/// Custom emoji: add (images from disk, names from the files), rename in
/// place (`:name:`, saved on Enter or leaving the field), remove; up to 50.
fn emojis(app: &mut DissonanceApp, ui: &mut Ui, st: &mut ServerSettings, detail: &ServerDetail) {
    let p = theme::pal();
    let (list, limit) = app.store.server_emojis(&detail.id).unwrap_or_default();
    let limit = if limit == 0 { 50 } else { limit };
    let full = list.len() >= limit;
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 170.0);
                ui.label(RichText::new(t("serverSettings.emojis.add")).font(theme::strong_font(14.0)).color(p.text));
                hint(ui, t("serverSettings.emojis.addHint"));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(Btn::primary(&format!("{}  {}", icons::IMAGE_PLUS, t("common.uploadImage"))).enabled(!full)).clicked() {
                    if let Some(files) = rfd::FileDialog::new().add_filter("image", &["png", "gif", "webp", "jpg", "jpeg"]).pick_files() {
                        for path in files.into_iter().take(limit - list.len()) {
                            let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "emoji.png".into());
                            match std::fs::read(&path) {
                                Ok(bytes) => {
                                    let name = emoji_name_from_file(&file_name);
                                    let _ = app.cmd_tx.send(Cmd::CreateEmoji { server_id: detail.id.clone(), name, file_name, bytes });
                                }
                                Err(e) => app.toast(crate::app::ToastKind::Error, tf("common.readFileFailed", &[("file", &file_name), ("error", &e.to_string())])),
                            }
                        }
                    }
                }
            });
        });
    });

    card(ui, |ui| {
        ui.horizontal(|ui| {
            field_label(ui, t("serverSettings.emojis.list"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let color = if full { p.red } else { p.text_faint };
                ui.label(RichText::new(format!("{}/{limit}", list.len())).font(theme::strong_font(12.0)).color(color));
            });
        });
        ui.add_space(4.0);
        if list.is_empty() {
            ui.add_space(12.0);
            ui.vertical_centered(|ui| ui.label(theme::faint(t("serverSettings.emojis.empty"))));
            ui.add_space(12.0);
        }
        for e in &list {
            let (row, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
            let hot = resp.hovered() || ui.rect_contains_pointer(row);
            if hot {
                ui.painter().rect_filled(row, crate::theme::cr(6), p.hover_bg.gamma_multiply(0.5));
            }
            let img = Rect::from_center_size(egui::pos2(row.left() + 22.0, row.center().y), Vec2::splat(32.0));
            egui::Image::new(crate::emoji::custom_url(&e.id)).show_loading_spinner(false).paint_at(ui, img);
            // `:name:` with the name editable in place.
            let draft = st.emoji_names.entry(e.id.clone()).or_insert_with(|| e.name.clone());
            let x = img.right() + 14.0;
            ui.painter().text(egui::pos2(x, row.center().y), Align2::LEFT_CENTER, ":", theme::strong_font(14.0), p.text_faint);
            let text_w = ui.fonts(|f| f.layout_no_wrap(draft.clone(), theme::strong_font(14.0), p.text).size().x);
            let field_w = (text_w.max(16.0) + 6.0).min(280.0);
            let field = Rect::from_min_size(egui::pos2(x + 8.0, row.center().y - 15.0), Vec2::new(field_w, 30.0));
            let edit = crate::widgets::place(ui, 
                field,
                egui::TextEdit::singleline(draft)
                    .font(theme::strong_font(14.0))
                    .text_color(p.text)
                    .frame(false)
                    .char_limit(32)
                    .margin(egui::Margin::symmetric(2, 6)),
            );
            ui.painter().text(egui::pos2(field.right(), row.center().y), Align2::LEFT_CENTER, ":", theme::strong_font(14.0), p.text_faint);
            if edit.has_focus() {
                ui.painter().rect_stroke(field.expand(2.0), crate::theme::cr(6), Stroke::new(1.0_f32, p.accent), egui::StrokeKind::Inside);
            }
            let commit = edit.lost_focus();
            if commit {
                let next = draft.trim().to_string();
                if next.is_empty() || next == e.name {
                    *draft = e.name.clone();
                } else {
                    let _ = app.cmd_tx.send(Cmd::RenameEmoji { server_id: detail.id.clone(), emoji_id: e.id.clone(), name: next });
                }
            }
            let trash = Rect::from_center_size(egui::pos2(row.right() - 22.0, row.center().y), Vec2::splat(28.0));
            if e.animated {
                let tag = egui::pos2(trash.left() - 12.0, row.center().y);
                ui.painter().text(tag, Align2::RIGHT_CENTER, "GIF", theme::strong_font(10.0), p.text_muted);
            }
            if hot && crate::widgets::place(ui, trash, IconButton::new(icons::TRASH_2, t("serverSettings.emojis.remove")).size(28.0, 15.0).tone(Tone::Danger)).clicked() {
                let _ = app.cmd_tx.send(Cmd::DeleteEmoji { server_id: detail.id.clone(), emoji_id: e.id.clone() });
            }
        }
    });
    // Names change on the server too (rename here or elsewhere).
    st.emoji_names.retain(|id, _| list.iter().any(|e| &e.id == id));
    for e in &list {
        if let Some(d) = st.emoji_names.get_mut(&e.id) {
            if !ui.memory(|m| m.focused().is_some()) && *d != e.name {
                *d = e.name.clone();
            }
        }
    }
}

/// An emoji name from a file name: letters, digits and `_`, 2–32.
fn emoji_name_from_file(file: &str) -> String {
    let base = file.rsplit_once('.').map(|(b, _)| b).unwrap_or(file);
    let mut out = String::new();
    for c in base.chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' => 'a',
            'é' | 'ê' | 'è' | 'É' | 'Ê' => 'e',
            'í' | 'Í' => 'i',
            'ó' | 'ô' | 'õ' | 'Ó' | 'Ô' | 'Õ' => 'o',
            'ú' | 'ü' | 'Ú' => 'u',
            'ç' | 'Ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let out: String = out.trim_matches('_').chars().take(32).collect();
    if out.len() >= 2 { out } else { "emoji".into() }
}

/// The Welcome tab (web `WelcomeSettings`): the channel picker, a preview
/// of the greeting, and where it goes when nothing is picked.
fn welcome(app: &mut DissonanceApp, ui: &mut Ui, st: &mut ServerSettings, detail: &ServerDetail) {
    let p = theme::pal();
    welcome_card(app, ui, st, detail);
    ui.add_space(12.0);
    card(ui, |ui| {
        ui.label(RichText::new(t("serverSettings.welcome.preview").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
        ui.add_space(10.0);
        // The same frame as the welcome message in the channel.
        let accent = crate::theme::pal().accent;
        Frame::NONE
            .fill(accent.gamma_multiply(0.08))
            .stroke(Stroke::new(1.0_f32, accent.gamma_multiply(0.3)))
            .corner_radius(crate::theme::cr(8))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    super::emoji_picker::paint(ui, r, "👋");
                    // The sample mention stands out: the sentence is split around it.
                    let sentence = tf("serverSettings.welcome.message", &[("server", &detail.name), ("user", "\u{0}")]);
                    let mut job = egui::text::LayoutJob::default();
                    let plain = egui::TextFormat::simple(egui::FontId::proportional(14.0), p.text);
                    let mention = egui::TextFormat::simple(theme::strong_font(14.0), crate::theme::pal().text_brand);
                    for (i, part) in sentence.split('\u{0}').enumerate() {
                        if i > 0 {
                            job.append(t("serverSettings.welcome.sampleUser"), 0.0, mention.clone());
                        }
                        job.append(part, 0.0, plain.clone());
                    }
                    job.wrap.max_width = ui.available_width();
                    ui.label(job);
                });
            });
    });
    let default = detail.channels.iter().find(|c| c.channel_type == "text" && c.is_default);
    if let Some(d) = default {
        ui.add_space(12.0);
        hint(ui, &tf("serverSettings.welcome.fallback", &[("channel", &d.name)]));
    }
}

/// Which text channel gets the automatic welcome message. Picking the
/// default channel stores nothing, so welcomes keep following it (as on the web).
fn welcome_card(app: &mut DissonanceApp, ui: &mut Ui, st: &mut ServerSettings, detail: &ServerDetail) {
    let text: Vec<&dissonance_core::models::Channel> = detail.channels.iter().filter(|c| c.channel_type == "text").collect();
    let default = text.iter().find(|c| c.is_default).copied();
    let current = detail
        .welcome_channel_id
        .as_ref()
        .and_then(|id| text.iter().find(|c| &c.id == id).copied())
        .or(default)
        .or(text.first().copied());
    let label = |c: &dissonance_core::models::Channel| if c.is_default { format!("#{}  ({})", c.name, t("common.default").to_lowercase()) } else { format!("#{}", c.name) };
    card(ui, |ui| {
        field_label(ui, t("serverSettings.welcome.channel"));
        hint(ui, t("serverSettings.welcome.channelHint"));
        // Web: the full-width h-11 select with a # icon.
        let shown = current.map(|c| label(c).trim_start_matches('#').to_string()).unwrap_or_else(|| t("serverSettings.welcome.noTextChannel").into());
        let choices: Vec<widgets::Choice> = text
            .iter()
            .map(|c| widgets::Choice {
                icon: Some(icons::HASH),
                label: label(c).trim_start_matches('#').to_string(),
                current: current.is_some_and(|cur| cur.id == c.id),
            })
            .collect();
        ui.add_space(6.0);
        let enabled = !st.saving && !text.is_empty();
        let pick = widgets::dropdown(ui, "welcome_channel", ui.available_width(), 44.0, Some(icons::HASH), &shown, &choices, enabled)
            .map(|i| text[i]);
        ui.add_space(4.0);
        if let Some(c) = pick.filter(|c| current.is_none_or(|cur| cur.id != c.id)) {
            st.saving = true;
            let _ = app.cmd_tx.send(Cmd::SetWelcomeChannel {
                server_id: detail.id.clone(),
                channel_id: (!c.is_default).then(|| c.id.clone()),
            });
        }
    });
}

// ---------------------------------------------------------------------------
// Members
// ---------------------------------------------------------------------------

/// Members on one page of the list.
const MEMBERS_PAGE: usize = 12;

/// A date cell: icon tile in the column's color, "how long ago" big, the
/// date below (the full date on hover).
fn date_cell(ui: &Ui, r: Rect, iso: &Option<String>, icon: &str, color: Color32) -> Option<String> {
    let p = theme::pal();
    let tile = Rect::from_min_size(egui::pos2(r.left(), r.center().y - 16.0), Vec2::splat(32.0));
    ui.painter().rect_filled(tile, crate::theme::cr(8), color.gamma_multiply(0.12));
    ui.painter().text(tile.center(), Align2::CENTER_CENTER, icon, FontId::proportional(15.0), color);
    let x = tile.right() + 10.0;
    let max_w = r.right() - x;
    let Some(t) = super::parse_time(iso) else {
        ui.painter().text(egui::pos2(x, r.center().y), Align2::LEFT_CENTER, "—", theme::strong_font(14.0), p.text);
        return None;
    };
    let big = widgets::elided(ui, &crate::i18n::time_ago(&t), theme::strong_font(14.0), p.text, max_w);
    let small = widgets::elided(ui, &crate::i18n::date(&t, DateStyle::Medium), FontId::proportional(11.0), p.text_faint, max_w);
    let top = r.center().y - (big.size().y + small.size().y) / 2.0;
    let bh = big.size().y;
    ui.painter().galley(egui::pos2(x, top), big, p.text);
    ui.painter().galley(egui::pos2(x, top + bh), small, p.text_faint);
    Some(crate::i18n::date(&t, DateStyle::Long))
}

/// Page numbers around the current one (at most 7).
fn page_window(page: usize, pages: usize) -> std::ops::RangeInclusive<usize> {
    let size = pages.min(7);
    let start = page.saturating_sub(3).max(1).min(pages + 1 - size);
    start..=start + size - 1
}

/// "Members" (web `MembersSettings`): search and a count, then each member
/// as a card — photo and name, when they joined the server and Dissonance
/// (both sortable), their roles (managed from the pencil), the moderator
/// view and kick / ban — 12 to a page.
fn members(app: &mut DissonanceApp, ui: &mut Ui, st: &mut ServerSettings, detail: &ServerDetail, perms: i64, owner: bool) {
    let p = theme::pal();
    let can_roles = perm::has(perms, perm::MANAGE_ROLES);
    let can_kick = perm::has(perms, perm::MANAGE_MEMBERS);
    let can_moderate = super::moderation::can_moderate(perms);
    let me_id = app.store.me().map(|m| m.id).unwrap_or_default();
    let mut roles: Vec<&Role> = detail.roles.iter().filter(|r| !r.is_default).collect();
    roles.sort_by_key(|r| r.position);

    let needle = st.member_filter.trim().to_lowercase();
    let mut list: Vec<_> = detail
        .members
        .iter()
        .filter(|m| needle.is_empty() || m.display_name.to_lowercase().contains(&needle) || m.username.as_deref().is_some_and(|u| u.to_lowercase().contains(&needle)))
        .collect();
    let (by_account, asc) = st.member_sort;
    let when = |m: &&dissonance_core::models::Member| {
        let iso = if by_account { &m.account_created_at } else { &m.joined_at };
        super::parse_time(iso).map_or(0, |t| t.timestamp_millis())
    };
    list.sort_by_key(|m| if asc { when(m) } else { -when(m) });
    let pages = list.len().div_ceil(MEMBERS_PAGE).max(1);
    st.member_page = st.member_page.clamp(1, pages);
    let page = st.member_page;

    // Toolbar: search and how many match.
    ui.horizontal(|ui| {
        let count = tn("serverSettings.membersCount", list.len() as i64, &[]);
        let cg = ui.painter().layout_no_wrap(count.clone(), theme::strong_font(14.0), p.text_muted);
        let pill_w = cg.size().x + 32.0;
        let field_w = ui.available_width() - pill_w - 12.0;
        let id = ui.id().with("member_search");
        let focused = ui.memory(|m| m.has_focus(id));
        let before = st.member_filter.clone();
        let field = Frame::NONE
            .fill(p.column)
            .stroke(Stroke::new(1.0_f32, if focused { p.accent } else { p.line }))
            .corner_radius(crate::theme::cr(12))
            .inner_margin(Margin { left: 40, right: 12, top: 13, bottom: 13 })
            .show(ui, |ui| {
                ui.set_width(field_w - 52.0);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut st.member_filter)
                        .id(id)
                        .frame(false)
                        .margin(Margin::ZERO)
                        .hint_text(RichText::new(t("serverSettings.members.search")).color(p.text_faint))
                        .desired_width(f32::INFINITY),
                );
                ui.painter().text(egui::pos2(r.rect.left() - 20.0, r.rect.center().y), Align2::CENTER_CENTER, icons::SEARCH, FontId::proportional(16.0), p.text_faint);
            });
        if st.member_filter != before {
            st.member_page = 1;
        }
        let (pill, _) = ui.allocate_exact_size(Vec2::new(pill_w, field.response.rect.height()), Sense::hover());
        ui.painter().rect(pill, crate::theme::cr(12), p.column, Stroke::new(1.0_f32, p.line), egui::StrokeKind::Inside);
        ui.painter().galley(pill.center() - cg.size() / 2.0, cg, p.text_muted);
    });
    ui.add_space(8.0);

    // Columns: name takes the rest; the second date goes when it's narrow.
    let w = ui.available_width();
    let actions_w = if can_moderate || can_kick { 84.0 } else { 0.0 };
    let (date_w, roles_w) = (170.0, 230.0);
    let show_account = w - actions_w - roles_w - 2.0 * date_w >= 220.0;
    let name_w = w - actions_w - roles_w - date_w - if show_account { date_w } else { 0.0 };

    // Header.
    let (head, _) = ui.allocate_exact_size(Vec2::new(w, 20.0), Sense::hover());
    let label = |ui: &Ui, x: f32, text: &str, color: Color32| {
        let g = ui.painter().layout_no_wrap(text.to_uppercase(), theme::strong_font(11.0), color);
        let gw = g.size().x;
        ui.painter().galley(egui::pos2(x, head.center().y - g.size().y / 2.0), g, color);
        gw
    };
    label(ui, head.left() + 16.0, t("serverSettings.members.name"), p.text_faint);
    let mut x = head.left() + name_w;
    let mut sort_cols = vec![(false, t("serverSettings.members.since"), x)];
    x += date_w;
    if show_account {
        sort_cols.push((true, t("serverSettings.members.joinedDissonance"), x));
        x += date_w;
    }
    for (key, text, cx) in sort_cols {
        let active = st.member_sort.0 == key;
        let color = if active { crate::theme::pal().text_brand } else { p.text_faint };
        let gw = label(ui, cx + 12.0, text, color);
        let arrow = if !active { icons::ARROW_UP_DOWN } else if st.member_sort.1 { icons::ARROW_UP } else { icons::ARROW_DOWN };
        ui.painter().text(egui::pos2(cx + 12.0 + gw + 5.0, head.center().y), Align2::LEFT_CENTER, arrow, FontId::proportional(13.0), color.gamma_multiply(if active { 1.0 } else { 0.6 }));
        let hit = Rect::from_min_size(egui::pos2(cx + 8.0, head.top()), Vec2::new(gw + 26.0, head.height()));
        let resp = ui.interact(hit, ui.id().with(("member_sort", key)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            st.member_sort = if active { (key, !st.member_sort.1) } else { (key, false) };
            st.member_page = 1;
        }
    }
    label(ui, x + 12.0, t("serverSettings.tabs.roles"), p.text_faint);
    ui.add_space(2.0);

    ui.spacing_mut().item_spacing.y = 6.0;
    for m in list.iter().skip((page - 1) * MEMBERS_PAGE).take(MEMBERS_PAGE) {
        let is_owner = detail.owner_id.as_deref() == Some(m.user_id.as_str());
        let status = super::status_of(app, &m.user_id);
        let online = matches!(status.as_deref(), Some("online") | Some("away") | Some("dnd") | Some("idle"));
        let (row, resp) = ui.allocate_exact_size(Vec2::new(w, 60.0), Sense::hover());
        let hot = resp.hovered() || ui.rect_contains_pointer(row);
        let fill = if hot { crate::theme::pal().column } else { p.column };
        ui.painter().rect(row, crate::theme::cr(12), fill, Stroke::new(1.0_f32, if hot { crate::theme::pal().border } else { p.line }), egui::StrokeKind::Inside);

        // Name: photo (opens the profile), name in the role color, crown.
        let av = Rect::from_min_size(egui::pos2(row.left() + 16.0, row.center().y - 20.0), Vec2::splat(40.0));
        Avatar::new(&m.display_name, &m.user_id, 40.0).url(super::media_url(app, m.avatar_url.as_deref())).paint_at(ui, av);
        widgets::paint_status(ui, av, if online { p.green } else { crate::theme::pal().border }, fill, super::is_mobile(app, &m.user_id));
        if ui.interact(av, ui.id().with(("member_av", &m.user_id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            app.open_profile(&m.user_id);
        }
        let nx = av.right() + 12.0;
        let max_w = row.left() + name_w - nx - 8.0;
        let color = m.color.as_deref().and_then(theme::parse_hex).unwrap_or(p.text);
        let crown_w = if is_owner { 18.0 } else { 0.0 };
        let name = widgets::elided(ui, &m.display_name, theme::strong_font(14.0), color, max_w - crown_w);
        let sub = if is_owner {
            t("common.owner").to_string()
        } else {
            m.username.clone().map(|u| format!("@{u}")).unwrap_or_else(|| super::status_label(Some(if online { "online" } else { "offline" })).into())
        };
        let sub = widgets::elided(ui, &sub, FontId::proportional(12.0), p.text_faint, max_w);
        let top = row.center().y - (name.size().y + sub.size().y) / 2.0;
        let (nw, nh) = (name.size().x, name.size().y);
        ui.painter().galley(egui::pos2(nx, top), name, color);
        if is_owner {
            ui.painter().text(egui::pos2(nx + nw + 5.0, top + nh / 2.0), Align2::LEFT_CENTER, icons::CROWN, FontId::proportional(13.0), p.yellow);
        }
        ui.painter().galley(egui::pos2(nx, top + nh), sub, p.text_faint);

        // Dates.
        let mut x = row.left() + name_w;
        let cell = Rect::from_min_size(egui::pos2(x + 12.0, row.top()), Vec2::new(date_w - 16.0, row.height()));
        if let Some(full) = date_cell(ui, cell, &m.joined_at, icons::USER_PLUS, crate::theme::pal().link) {
            ui.interact(cell, ui.id().with(("joined", &m.user_id)), Sense::hover()).tip(full);
        }
        x += date_w;
        if show_account {
            let cell = Rect::from_min_size(egui::pos2(x + 12.0, row.top()), Vec2::new(date_w - 16.0, row.height()));
            if let Some(full) = date_cell(ui, cell, &m.account_created_at, icons::CALENDAR_DAYS, crate::theme::pal().text_brand) {
                ui.interact(cell, ui.id().with(("account", &m.user_id)), Sense::hover()).tip(full);
            }
            x += date_w;
        }

        // Roles: the first two as chips, then "+N"; the pencil manages them.
        let held: Vec<&&Role> = roles.iter().filter(|r| m.role_ids.contains(&r.id)).collect();
        let pencil = Rect::from_min_size(egui::pos2(x + roles_w - 8.0 - 32.0, row.center().y - 16.0), Vec2::splat(32.0));
        let mut cx = x + 12.0;
        let chips_end = if can_roles { pencil.left() - 6.0 } else { x + roles_w - 8.0 };
        if held.is_empty() {
            ui.painter().text(egui::pos2(cx, row.center().y), Align2::LEFT_CENTER, t("serverSettings.members.noRoles"), FontId::proportional(13.0), p.text_faint);
        }
        for (i, r) in held.iter().enumerate() {
            let rest = held.len() - i;
            if i == 2 || (i > 0 && cx + 60.0 > chips_end) {
                let more = format!("+{rest}");
                let g = ui.painter().layout_no_wrap(more, theme::strong_font(12.0), p.text_muted);
                let chip = Rect::from_min_size(egui::pos2(cx, row.center().y - 12.0), Vec2::new(g.size().x + 12.0, 24.0));
                ui.painter().rect_filled(chip, crate::theme::cr(6), p.surface);
                ui.painter().galley(chip.center() - g.size() / 2.0, g, p.text_muted);
                break;
            }
            let rc = r.color.as_deref().and_then(theme::parse_hex).unwrap_or(p.text_muted);
            let g = widgets::elided(ui, &r.name, theme::strong_font(12.0), p.text, (chips_end - cx - 30.0).max(30.0));
            let chip = Rect::from_min_size(egui::pos2(cx, row.center().y - 12.0), Vec2::new(g.size().x + 26.0, 24.0));
            ui.painter().rect_filled(chip, crate::theme::cr(6), rc.gamma_multiply(0.14));
            ui.painter().circle_filled(egui::pos2(chip.left() + 11.0, chip.center().y), 4.0, rc);
            let gh = g.size().y;
            ui.painter().galley(egui::pos2(chip.left() + 19.0, chip.center().y - gh / 2.0), g, p.text);
            cx = chip.right() + 6.0;
        }
        if !held.is_empty() {
            let names = held.iter().map(|r| r.name.as_str()).collect::<Vec<_>>().join(", ");
            ui.interact(Rect::from_min_max(egui::pos2(x + 12.0, row.top()), egui::pos2(chips_end, row.bottom())), ui.id().with(("roles_tip", &m.user_id)), Sense::hover())
                .tip(names);
        }
        if can_roles && !roles.is_empty() {
            let resp = ui.interact(pencil, ui.id().with(("roles", &m.user_id)), Sense::click());
            let on = resp.hovered();
            ui.painter().rect_filled(pencil, crate::theme::cr(8), if on { crate::theme::pal().input_bg } else { p.surface });
            let fg = if on { p.text } else if hot { p.text_muted } else { p.text_muted.gamma_multiply(0.6) };
            ui.painter().text(pencil.center(), Align2::CENTER_CENTER, icons::PENCIL, FontId::proportional(14.0), fg);
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("permissions.manageRoles"));
            // The member-roles dialog, as on the web (`MemberRolesCell`).
            if resp.clicked() {
                super::member_roles::open(app, &detail.id, &m.user_id);
            }
        }
        x += roles_w;

        // Actions: moderator view, and kick / ban under "more".
        let mut ax = x + 8.0;
        if can_moderate {
            let b = Rect::from_min_size(egui::pos2(ax, row.center().y - 16.0), Vec2::splat(32.0));
            let resp = ui.interact(b, ui.id().with(("modview", &m.user_id)), Sense::click());
            let on = resp.hovered();
            ui.painter().rect_filled(b, crate::theme::cr(8), if on { p.accent } else { p.surface });
            ui.painter().text(b.center(), Align2::CENTER_CENTER, icons::SCAN_EYE, FontId::proportional(16.0), if on { Color32::WHITE } else { p.text_muted });
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("moderation.title")).clicked() {
                super::moderation::open(app, &detail.id, &m.user_id);
            }
            ax = b.right() + 6.0;
        }
        // The backend still checks role hierarchy; this only hides the
        // clearly impossible targets (yourself, the owner).
        if can_kick && !is_owner && m.user_id != me_id {
            let b = Rect::from_min_size(egui::pos2(ax, row.center().y - 16.0), Vec2::splat(32.0));
            let resp = ui.interact(b, ui.id().with(("member_more", &m.user_id)), Sense::click());
            let on = resp.hovered();
            ui.painter().rect_filled(b, crate::theme::cr(8), if on { crate::theme::pal().input_bg } else { p.surface });
            ui.painter().text(b.center(), Align2::CENTER_CENTER, icons::ELLIPSIS, FontId::proportional(16.0), if on { p.text } else { p.text_muted });
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("common.more"));
            let menu_id = ui.make_persistent_id(("member_more_menu", &m.user_id));
            if resp.clicked() {
                ui.memory_mut(|mem| mem.toggle_popup(menu_id));
            }
            egui::popup::popup_below_widget(ui, menu_id, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                ui.set_width(180.0);
                if ui.add(widgets::MenuItem::new(&tf("serverSettings.members.kick", &[("name", &m.display_name)])).icon(icons::DOOR_OPEN).danger()).clicked() {
                    app.confirm = Some(Confirm::KickMember(detail.id.clone(), m.user_id.clone(), m.display_name.clone()));
                }
                if ui.add(widgets::MenuItem::new(&tf("serverSettings.members.ban", &[("name", &m.display_name)])).icon(icons::BAN).danger()).clicked() {
                    app.confirm = Some(Confirm::BanMember(detail.id.clone(), m.user_id.clone(), m.display_name.clone()));
                }
            });
        }
    }
    if list.is_empty() {
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, 96.0), Sense::hover());
        // Dashed border, like the web's empty row.
        let stroke = Stroke::new(1.0_f32, p.surface);
        let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        for seg in pts.windows(2) {
            ui.painter().add(egui::Shape::dashed_line(seg, stroke, 6.0, 4.0));
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, t("serverSettings.members.none"), FontId::proportional(14.0), p.text_faint);
    }

    // Pages.
    if pages > 1 {
        ui.add_space(6.0);
        let mut go = None;
        let n = page_window(page, pages).count() as f32;
        let prev = ui.painter().layout_no_wrap(t("common.previous").into(), theme::strong_font(14.0), p.text);
        let next = ui.painter().layout_no_wrap(t("common.next").into(), theme::strong_font(14.0), p.text);
        let (pw, nw) = (prev.size().x + 40.0, next.size().x + 40.0);
        let total = pw + nw + n * 36.0 + (n + 1.0) * 6.0;
        ui.horizontal(|ui| {
            ui.add_space(((w - total) / 2.0).max(0.0));
            ui.spacing_mut().item_spacing.x = 6.0;
            let nav = |ui: &mut Ui, text: &str, w: f32, enabled: bool, back: bool| {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 36.0), if enabled { Sense::click() } else { Sense::hover() });
                let hot = enabled && resp.hovered();
                ui.painter().rect_filled(r, crate::theme::cr(8), if hot { crate::theme::pal().input_bg } else { p.surface });
                let fade = if enabled { 1.0 } else { 0.4 };
                let fg = p.text.gamma_multiply(fade);
                let (icon, ix, tx) = if back { (icons::CHEVRON_LEFT, r.left() + 18.0, r.left() + 30.0) } else { (icons::CHEVRON_RIGHT, r.right() - 18.0, r.left() + 12.0) };
                ui.painter().text(egui::pos2(ix, r.center().y), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), fg);
                ui.painter().text(egui::pos2(tx, r.center().y), Align2::LEFT_CENTER, text, theme::strong_font(14.0), fg);
                enabled && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
            };
            if nav(ui, t("common.previous"), pw, page > 1, true) {
                go = Some(page - 1);
            }
            for i in page_window(page, pages) {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
                let cur = i == page;
                let bg = if cur { p.accent } else if resp.hovered() { p.surface } else { p.column };
                ui.painter().rect_filled(r, crate::theme::cr(8), bg);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, i.to_string(), theme::strong_font(14.0), if cur { Color32::WHITE } else { p.text });
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    go = Some(i);
                }
            }
            if nav(ui, t("common.next"), nw, page < pages, false) {
                go = Some(page + 1);
            }
        });
        if let Some(n) = go {
            st.member_page = n;
        }
    }
    let _ = owner;
}

// ---------------------------------------------------------------------------
// Roles
// ---------------------------------------------------------------------------

fn role_color(r: &Role) -> Color32 {
    r.color.as_deref().and_then(theme::parse_hex).unwrap_or_else(|| frame::hex(0x99AAB5))
}

use super::role_access::can_edit_role;

/// The web's role field: column fill, a soft line, accent on focus.
fn role_field(ui: &mut Ui, text: &mut String, hint: &str, icon: Option<&str>, enabled: bool) -> egui::Response {
    let p = theme::pal();
    let id = ui.id().with(("role_field", hint));
    let focused = ui.memory(|m| m.has_focus(id));
    let left = if icon.is_some() { 36 } else { 12 };
    Frame::NONE
        .fill(p.column)
        .stroke(Stroke::new(1.0_f32, if focused { p.accent } else { crate::theme::pal().border.gamma_multiply(0.6) }))
        .corner_radius(crate::theme::cr(8))
        .inner_margin(Margin { left, right: 12, top: 11, bottom: 11 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let r = ui.add_enabled(
                enabled,
                egui::TextEdit::singleline(text)
                    .id(id)
                    .frame(false)
                    .margin(Margin::ZERO)
                    .hint_text(RichText::new(hint).color(p.text_faint))
                    .desired_width(f32::INFINITY),
            );
            if let Some(icon) = icon {
                ui.painter().text(egui::pos2(r.rect.left() - 18.0, r.rect.center().y), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), p.text_faint);
            }
            r
        })
        .inner
}

/// A 36 px key of a role row (edit / view, more).
fn role_key(ui: &mut Ui, rect: Rect, id: impl std::hash::Hash, icon: &str, tip: &str, enabled: bool) -> egui::Response {
    let p = theme::pal();
    let resp = ui.interact(rect, ui.id().with(id), if enabled { Sense::click() } else { Sense::hover() });
    let hot = enabled && resp.hovered();
    let fade = if enabled { 1.0 } else { 0.4 };
    ui.painter().rect_filled(rect, crate::theme::cr(8), if hot { crate::theme::pal().input_bg } else { p.surface }.gamma_multiply(fade));
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), crate::theme::pal().text_normal.gamma_multiply(fade));
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip)
    } else {
        resp
    }
}

/// "Roles" (web `RolesSettings`): the @everyone permissions, search and
/// "Create role", then the roles top to bottom with their member count,
/// edit (or view, above your own) and a menu to reorder or delete, and the
/// suggested roles (R7) below.
fn roles(app: &mut DissonanceApp, ui: &mut Ui, st: &mut ServerSettings, detail: &ServerDetail, perms: i64, owner: bool) {
    let p = theme::pal();
    let can = owner || perm::has(perms, perm::MANAGE_ROLES);
    if let Some(def) = detail.roles.iter().find(|r| r.is_default) {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::click());
        let hot = resp.hovered();
        ui.painter().rect(rect, crate::theme::cr(12), if hot { p.main_bg } else { p.column }, Stroke::new(1.0_f32, p.line), egui::StrokeKind::Inside);
        let c = egui::pos2(rect.left() + 16.0 + 18.0, rect.center().y);
        ui.painter().circle_filled(c, 18.0, p.surface);
        ui.painter().text(c, Align2::CENTER_CENTER, icons::USERS, FontId::proportional(18.0), p.text_muted);
        let x = c.x + 18.0 + 12.0;
        ui.painter().text(egui::pos2(x, rect.center().y - 9.0), Align2::LEFT_CENTER, t("serverSettings.roles.defaultPermissions"), theme::strong_font(15.0), p.text);
        ui.painter().text(egui::pos2(x, rect.center().y + 10.0), Align2::LEFT_CENTER, t("serverSettings.roles.everyoneHint"), FontId::proportional(12.0), p.text_muted);
        ui.painter().text(egui::pos2(rect.right() - 16.0, rect.center().y), Align2::RIGHT_CENTER, icons::CHEVRON_RIGHT, FontId::proportional(18.0), p.text_muted);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            st.role_editor = Some(RoleDraft::from(def));
        }
    }
    ui.add_space(16.0);

    ui.horizontal(|ui| {
        let label = ui.painter().layout_no_wrap(t("serverSettings.roles.create").into(), theme::strong_font(14.0), Color32::WHITE);
        let bw = if can { label.size().x + 32.0 + 12.0 } else { 0.0 };
        ui.allocate_ui(Vec2::new(ui.available_width() - bw, 40.0), |ui| {
            role_field(ui, &mut st.role_filter, t("serverSettings.roles.search"), Some(icons::SEARCH), true);
        });
        if can {
            let b = egui::Button::new(RichText::new(t("serverSettings.roles.create")).font(theme::strong_font(14.0)).color(Color32::WHITE))
                .fill(p.accent)
                .corner_radius(crate::theme::cr(8))
                .min_size(Vec2::new(0.0, 40.0));
            if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                let _ = app.cmd_tx.send(Cmd::CreateRole { server_id: detail.id.clone() });
            }
        }
    });
    ui.add(egui::Label::new(RichText::new(tf("serverSettings.roles.orderHint", &[("menu", icons::ELLIPSIS)])).size(12.0).color(p.text_muted)).wrap_mode(egui::TextWrapMode::Wrap));
    ui.add_space(16.0);

    let needle = st.role_filter.trim().to_lowercase();
    let mut all: Vec<&Role> = detail.roles.iter().filter(|r| !r.is_default).collect();
    all.sort_by_key(|r| r.position);
    let ids: Vec<String> = all.iter().map(|r| r.id.clone()).collect();
    let list: Vec<&Role> = all.iter().copied().filter(|r| needle.is_empty() || r.name.to_lowercase().contains(&needle)).collect();

    // Header: "Roles – N" and the members column, over a line.
    let w = ui.available_width();
    let (head, _) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::hover());
    let font = theme::strong_font(12.0);
    ui.painter().text(egui::pos2(head.left(), head.top() + 8.0), Align2::LEFT_CENTER, tf("serverSettings.roles.listHeader", &[("n", &all.len().to_string())]), font.clone(), p.text_muted);
    let members_x = head.right() - 84.0 - 48.0;
    ui.painter().text(egui::pos2(members_x, head.top() + 8.0), Align2::CENTER_CENTER, t("serverSettings.tabs.members"), font, p.text_muted);
    ui.painter().hline(head.x_range(), head.bottom() - 0.5, Stroke::new(1.0_f32, crate::theme::pal().border.gamma_multiply(0.6)));

    if list.is_empty() {
        ui.add_space(16.0);
        let text = t(if all.is_empty() { "serverSettings.roles.noneYet" } else { "serverSettings.roles.noneFound" });
        ui.vertical_centered(|ui| ui.label(RichText::new(text).size(14.0).color(p.text_faint)));
    }
    for (i, r) in list.iter().enumerate() {
        let editable = can_edit_role(app, detail, r, perms, owner);
        let index = all.iter().position(|x| x.id == r.id).unwrap_or(i);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 58.0), Sense::click());
        // Name: shield in the role color, lock when it sits above yours.
        ui.painter().text(egui::pos2(rect.left() + 9.0, rect.center().y), Align2::CENTER_CENTER, icons::SHIELD, FontId::proportional(18.0), role_color(r));
        let name = widgets::elided(ui, &r.name, FontId::proportional(15.0), p.text, members_x - 48.0 - rect.left() - 28.0);
        let nw = name.size().x;
        ui.painter().galley(egui::pos2(rect.left() + 28.0, rect.center().y - name.size().y / 2.0), name, p.text);
        if !editable {
            ui.painter().text(egui::pos2(rect.left() + 28.0 + nw + 8.0, rect.center().y), Align2::LEFT_CENTER, icons::LOCK, FontId::proportional(13.0), p.text_faint);
        }
        // Member count with a person.
        let count = ui.painter().layout_no_wrap(r.member_count.to_string(), FontId::proportional(14.0), p.text_muted);
        let total = count.size().x + 4.0 + 14.0;
        let cx = members_x - total / 2.0;
        let ch = count.size().y;
        ui.painter().galley(egui::pos2(cx, rect.center().y - ch / 2.0), count, p.text_muted);
        ui.painter().text(egui::pos2(members_x + total / 2.0, rect.center().y), Align2::RIGHT_CENTER, icons::USER, FontId::proportional(14.0), p.text_muted);
        // Keys: edit (view when above you) and more.
        let more = Rect::from_min_size(egui::pos2(rect.right() - 36.0, rect.center().y - 18.0), Vec2::splat(36.0));
        let edit = more.translate(Vec2::new(-42.0, 0.0));
        let (icon, tip) = if editable { (icons::PENCIL, t("serverSettings.roles.edit")) } else { (icons::EYE, t("serverSettings.roles.view")) };
        let open = role_key(ui, edit, ("role_edit", &r.id), icon, tip, true).clicked();
        let more_resp = role_key(ui, more, ("role_more", &r.id), icons::ELLIPSIS, t("common.moreOptions"), editable);
        if editable {
            let popup = ui.make_persistent_id(("role_more_menu", &r.id));
            if more_resp.clicked() {
                ui.memory_mut(|m| m.toggle_popup(popup));
            }
            // Moving up only while the role above is also below me.
            let up = index > 0 && can_edit_role(app, detail, all[index - 1], perms, owner);
            egui::popup::popup_below_widget(ui, popup, &more_resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                ui.set_min_width(180.0);
                role_row_menu(app, ui, detail, &ids, up, index, r);
            });
            more_resp.context_menu(|ui| role_row_menu(app, ui, detail, &ids, up, index, r));
        }
        let on_keys = ui.rect_contains_pointer(edit.union(more));
        if open || (resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on_keys) {
            st.role_editor = Some(RoleDraft::from(*r));
        }
        if i + 1 < list.len() {
            ui.painter().hline(rect.x_range(), rect.bottom() + ui.spacing().item_spacing.y / 2.0, Stroke::new(1.0_f32, crate::theme::pal().border.gamma_multiply(0.4)));
        }
    }
    if can {
        role_suggestions(app, ui, detail, if owner { perm::ALL } else { perms });
    }
}

/// "Sugestões" (web `RoleSuggestions`, R7): Admin and Moderador with their
/// permissions ready, each until the server has a role with its name (in
/// English or translated), and only when `mine` can grant all it carries.
fn role_suggestions(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, mine: i64) {
    let p = theme::pal();
    let taken: Vec<String> = detail.roles.iter().map(|r| r.name.trim().to_lowercase()).collect();
    let offered: Vec<_> = perm::SUGGESTIONS
        .iter()
        .filter(|(key, _, english, _, bits)| !taken.contains(&t(key).to_lowercase()) && !taken.contains(&english.to_lowercase()) && bits & !mine == 0)
        .collect();
    if offered.is_empty() {
        return;
    }
    ui.add_space(24.0);
    Frame::NONE.fill(p.column).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(crate::theme::cr(12)).inner_margin(Margin::same(16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(RichText::new(icons::SPARKLES).size(15.0).color(p.accent));
            ui.label(RichText::new(t("serverSettings.roles.suggestions")).font(theme::strong_font(14.0)).color(p.text));
        });
        ui.add(egui::Label::new(RichText::new(t("serverSettings.roles.suggestionsHint")).size(12.0).color(p.text_muted)).wrap_mode(egui::TextWrapMode::Wrap));
        ui.add_space(8.0);
        for (i, (key, hint_key, _, color, bits)) in offered.iter().enumerate() {
            if i > 0 {
                ui.add_space(8.0);
            }
            let name = t(key).to_string();
            Frame::NONE.fill(p.main_bg).corner_radius(crate::theme::cr(8)).inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let shield = theme::parse_hex(color).unwrap_or(p.text);
                    ui.label(RichText::new(icons::SHIELD).size(18.0).color(shield));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = format!("{}  {}", icons::PLUS, t("serverSettings.roles.suggest.add"));
                        let b = egui::Button::new(RichText::new(label).font(theme::strong_font(14.0)).color(crate::theme::pal().text_normal))
                            .fill(p.surface)
                            .corner_radius(crate::theme::cr(8))
                            .min_size(Vec2::new(0.0, 32.0));
                        let resp = ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.tip(tf("serverSettings.roles.suggest.addNamed", &[("name", &name)])).clicked() {
                            let _ = app.cmd_tx.send(Cmd::CreateSuggestedRole {
                                server_id: detail.id.clone(),
                                name: name.clone(),
                                color: (*color).to_string(),
                                permissions: *bits,
                            });
                        }
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(RichText::new(&name).font(theme::strong_font(15.0)).color(p.text));
                            ui.add(egui::Label::new(RichText::new(t(hint_key)).size(12.0).color(p.text_muted)).wrap_mode(egui::TextWrapMode::Wrap));
                        });
                    });
                });
            });
        }
    });
}

/// Items of a role row's "more" menu: move up / down, delete.
fn role_row_menu(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, ids: &[String], up: bool, index: usize, role: &Role) {
    let moved = |delta: isize| {
        let mut order = ids.to_vec();
        let to = index as isize + delta;
        if to >= 0 && (to as usize) < order.len() {
            order.swap(index, to as usize);
            let _ = app.cmd_tx.send(Cmd::ReorderRoles { server_id: detail.id.clone(), role_ids: order });
        }
    };
    if ui.add_enabled(up, widgets::MenuItem::new(t("serverSettings.roles.moveUp")).icon(icons::ARROW_UP)).clicked() {
        moved(-1);
        ui.close_menu();
    }
    if ui.add_enabled(index + 1 < ids.len(), widgets::MenuItem::new(t("serverSettings.roles.moveDown")).icon(icons::ARROW_DOWN)).clicked() {
        moved(1);
        ui.close_menu();
    }
    widgets::menu_separator(ui);
    if ui.add(widgets::MenuItem::new(t("serverSettings.roles.delete")).icon(icons::TRASH_2).danger()).clicked() {
        app.confirm = Some(Confirm::DeleteRole(detail.id.clone(), role.id.clone(), role.name.clone()));
        ui.close_menu();
    }
}

/// A row of the editor: title and hint on the left, `trailing` on the right.
fn editor_row(ui: &mut Ui, title: &str, hint_text: &str, trailing: impl FnOnce(&mut Ui)) {
    editor_row_badge(ui, title, None, hint_text, trailing);
}

/// [`editor_row`] with a small grey badge after the title ("coming soon").
fn editor_row_badge(ui: &mut Ui, title: &str, badge: Option<&str>, hint_text: &str, trailing: impl FnOnce(&mut Ui)) {
    let p = theme::pal();
    ui.horizontal_top(|ui| {
        ui.allocate_ui(Vec2::new(ui.available_width() - 64.0, 0.0), |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(RichText::new(title).size(15.0).color(p.text));
                    if let Some(badge) = badge {
                        Frame::NONE.fill(p.surface).corner_radius(crate::theme::cr(4)).inner_margin(Margin::symmetric(6, 2)).show(ui, |ui| {
                            ui.label(RichText::new(badge.to_uppercase()).font(theme::strong_font(10.0)).color(p.text_muted));
                        });
                    }
                });
                ui.add(egui::Label::new(RichText::new(hint_text).size(12.0).color(p.text_muted)).wrap_mode(egui::TextWrapMode::Wrap));
            });
        });
        ui.with_layout(Layout::right_to_left(Align::Min), trailing);
    });
}

fn editor_rule(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0_f32, crate::theme::pal().border.gamma_multiply(0.6)));
}

/// The role editor (web `RoleEditor`), in a 660 px column: back link, the
/// role's name, a lock notice when it's view-only, underlined tabs, then
/// display / permissions / members without cards.
fn role_editor(app: &mut DissonanceApp, ui: &mut Ui, st: &mut ServerSettings, detail: &ServerDetail, d: RoleDraft, perms: i64, owner: bool) {
    let panel = ui.clip_rect();
    let w = ui.available_width().min(660.0);
    ui.allocate_ui_with_layout(Vec2::new(w, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(w);
        role_editor_body(app, ui, st, detail, d, perms, owner, panel);
    });
}

#[allow(clippy::too_many_arguments)]
fn role_editor_body(app: &mut DissonanceApp, ui: &mut Ui, st: &mut ServerSettings, detail: &ServerDetail, mut d: RoleDraft, perms: i64, owner: bool, panel: Rect) {
    let p = theme::pal();
    let Some(role) = detail.roles.iter().find(|r| r.id == d.role_id) else {
        st.role_editor = None;
        return;
    };
    let editable = can_edit_role(app, detail, role, perms, owner);
    let member_count = detail.members.iter().filter(|m| m.role_ids.contains(&role.id)).count();

    let back = ui.add(egui::Label::new(RichText::new(format!("{}  {}", icons::ARROW_LEFT, t("serverSettings.roles.back"))).font(theme::strong_font(14.0)).color(p.text_muted)).sense(Sense::click()));
    if back.hovered() {
        ui.painter().text(back.rect.left_center(), Align2::LEFT_CENTER, format!("{}  {}", icons::ARROW_LEFT, t("serverSettings.roles.back")), theme::strong_font(14.0), p.text);
    }
    if back.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        st.role_editor = None;
        return;
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let (icon, color) = if role.is_default {
            (icons::USERS, p.text_muted)
        } else {
            (icons::SHIELD, d.color.as_deref().and_then(theme::parse_hex).unwrap_or_else(|| frame::hex(0x99AAB5)))
        };
        ui.label(RichText::new(icon).size(20.0).color(color));
        let title = if role.is_default {
            t("serverSettings.roles.defaultPermissions").to_string()
        } else {
            tf("serverSettings.roles.editTitle", &[("name", if d.name.trim().is_empty() { &role.name } else { d.name.trim() })])
        };
        crate::widgets::cut_label(ui, egui::Label::new(RichText::new(title).font(theme::strong_font(20.0)).color(p.text)).truncate());
    });
    if role.is_default {
        ui.label(RichText::new(t("serverSettings.roles.defaultHint")).size(14.0).color(p.text_muted));
    }
    if !editable {
        ui.add_space(6.0);
        Frame::NONE.fill(p.surface).corner_radius(crate::theme::cr(8)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let why = t(if perm::has(perms, perm::MANAGE_ROLES) { "serverSettings.roles.viewOnlyHierarchy" } else { "serverSettings.roles.viewOnlyPermission" });
            ui.label(RichText::new(format!("{}  {why}", icons::LOCK)).size(12.0).color(p.text_muted));
        });
    }
    ui.add_space(14.0);

    // Underlined tabs over a line.
    let mut tabs = vec![(RoleTab::Permissions, t("serverSettings.roles.tabPermissions").to_string())];
    if !role.is_default {
        tabs.insert(0, (RoleTab::Display, t("serverSettings.roles.tabDisplay").into()));
        tabs.push((RoleTab::Members, tf("serverSettings.roles.tabMembers", &[("n", &member_count.to_string())])));
    } else {
        d.tab = RoleTab::Permissions;
    }
    let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
    ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0_f32, crate::theme::pal().border.gamma_multiply(0.6)));
    let mut x = bar.left();
    for (tab, label) in tabs {
        let g = ui.painter().layout_no_wrap(label, theme::strong_font(14.0), p.text);
        let r = Rect::from_min_size(egui::pos2(x, bar.top()), Vec2::new(g.size().x, bar.height()));
        let resp = ui.interact(r, ui.id().with(("role_tab", tab as u8)), Sense::click());
        let on = d.tab == tab;
        let color = if on || resp.hovered() { p.text } else { p.text_muted };
        ui.painter().galley_with_override_text_color(egui::pos2(x, bar.top() + 2.0), g.clone(), color);
        if on {
            ui.painter().hline(r.x_range(), bar.bottom() - 1.0, Stroke::new(2.0_f32, p.accent));
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            d.tab = tab;
        }
        x += g.size().x + 20.0;
    }
    ui.add_space(24.0);

    match d.tab {
        RoleTab::Display => {
            ui.label(RichText::new(t("serverSettings.roles.name")).size(15.0).strong().color(p.text));
            ui.add_space(4.0);
            role_field(ui, &mut d.name, t("serverSettings.roles.name"), None, editable);
            if d.name.chars().count() > 50 {
                d.name = d.name.chars().take(50).collect();
            }
            ui.add_space(28.0);
            ui.label(RichText::new(t("serverSettings.roles.color")).size(15.0).strong().color(p.text));
            ui.label(RichText::new(t("serverSettings.roles.colorHint")).size(12.0).color(p.text_muted));
            ui.add_space(8.0);
            ui.add_enabled_ui(editable, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    // No color.
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(56.0, 48.0), Sense::click());
                    ui.painter().rect_filled(r, crate::theme::cr(6), frame::hex(0x99AAB5));
                    if d.color.is_none() {
                        ui.painter().rect_stroke(r, crate::theme::cr(6), Stroke::new(2.0_f32, Color32::WHITE), egui::StrokeKind::Inside);
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::CHECK, FontId::proportional(16.0), Color32::WHITE);
                    }
                    if resp.tip(t("serverSettings.roles.noColor")).clicked() {
                        d.color = None;
                    }
                    // Custom: the color picker, a pencil on top.
                    let custom = d.color.as_deref().is_some_and(|c| !ROLE_COLORS.iter().any(|x| x.eq_ignore_ascii_case(c)));
                    let mut c = d.color.as_deref().and_then(theme::parse_hex).unwrap_or_else(|| frame::hex(0x99AAB5));
                    let r = ui
                        .scope(|ui| {
                            ui.spacing_mut().interact_size = Vec2::new(56.0, 48.0);
                            egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque)
                        })
                        .inner
                        .tip(t("serverSettings.roles.customColor"));
                    if r.changed() {
                        d.color = Some(theme::to_hex(c));
                    }
                    let ring = if custom { Color32::WHITE } else { crate::theme::pal().border };
                    ui.painter().rect_stroke(r.rect, crate::theme::cr(6), Stroke::new(2.0_f32, ring), egui::StrokeKind::Inside);
                    ui.painter().text(r.rect.center(), Align2::CENTER_CENTER, icons::PENCIL, FontId::proportional(14.0), Color32::WHITE);
                    // The palette, ten to a row.
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                        for row in ROLE_COLORS.chunks(10) {
                            ui.horizontal(|ui| {
                                for hex in row {
                                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                                    ui.painter().rect_filled(r, crate::theme::cr(4), theme::parse_hex(hex).unwrap_or(p.accent));
                                    if d.color.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(hex)) {
                                        ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::CHECK, FontId::proportional(12.0), Color32::WHITE);
                                    }
                                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(*hex).clicked() {
                                        d.color = Some(hex.to_string());
                                    }
                                }
                            });
                        }
                    });
                });
            });
            ui.add_space(28.0);
            editor_rule(ui);
            ui.add_space(24.0);
            editor_row(ui, t("serverSettings.roles.hoist"), t("serverSettings.roles.hoistHint"), |ui| {
                ui.add_enabled_ui(editable, |ui| {
                    widgets::toggle_marked(ui, &mut d.hoist);
                });
            });
            if editable {
                ui.add_space(24.0);
                editor_rule(ui);
                ui.add_space(24.0);
                let label = ui.painter().layout_no_wrap(t("serverSettings.roles.delete").into(), theme::strong_font(14.0), p.red);
                let (r, resp) = ui.allocate_exact_size(Vec2::new(label.size().x + 32.0, 36.0), Sense::click());
                let hot = resp.hovered();
                ui.painter().rect_filled(r, crate::theme::cr(6), if hot { p.red } else { p.red.gamma_multiply(0.1) });
                ui.painter().text(r.center(), Align2::CENTER_CENTER, t("serverSettings.roles.delete"), theme::strong_font(14.0), if hot { Color32::WHITE } else { p.red });
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    app.confirm = Some(Confirm::DeleteRole(detail.id.clone(), role.id.clone(), role.name.clone()));
                }
            }
        }
        RoleTab::Permissions => {
            // @everyone never moderates (R8): the server refuses it, so it isn't
            // offered. One already on (from before) still shows, to be turned off.
            if role.is_default {
                ui.add(egui::Label::new(RichText::new(t("serverSettings.roles.everyoneNoModeration")).size(12.0).color(p.text_muted)).wrap_mode(egui::TextWrapMode::Wrap));
                ui.add_space(20.0);
            }
            let offered = |bit: i64| !role.is_default || bit & perm::MODERATION == 0 || perm::has(role.permissions, bit);
            for (group, rows) in [(t("permissions.groups.general"), perm::GENERAL), (t("permissions.groups.text"), perm::TEXT), (t("permissions.groups.voice"), perm::VOICE)] {
                ui.label(RichText::new(group.to_uppercase()).font(theme::strong_font(12.0)).color(p.text_muted));
                ui.add_space(4.0);
                let rows: Vec<_> = rows.iter().filter(|(bit, _, _)| offered(*bit)).collect();
                for (i, (bit, name, what)) in rows.iter().enumerate() {
                    if i > 0 {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                        ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0_f32, crate::theme::pal().border.gamma_multiply(0.4)));
                    }
                    ui.add_space(14.0);
                    let mut on = perm::has(d.permissions, *bit);
                    // Turning one on needs it yourself (unless it was on); off is always fine.
                    let grant = owner || perm::has(perms, *bit) || perm::has(role.permissions, *bit);
                    // Not enforced by the server yet (web `comingSoon`): attaching
                    // files is part of sending messages for now.
                    let soon = (*bit == perm::ATTACH_FILES).then(|| t("serverSettings.roles.comingSoon"));
                    editor_row_badge(ui, crate::i18n::lookup(name).unwrap_or(name), soon, crate::i18n::lookup(what).unwrap_or(what), |ui| {
                        ui.add_enabled_ui(editable && (on || grant), |ui| {
                            if widgets::toggle_marked(ui, &mut on).changed() {
                                d.permissions = if on { d.permissions | bit } else { d.permissions & !bit };
                            }
                        });
                    });
                    ui.add_space(14.0);
                }
                ui.add_space(20.0);
            }
        }
        RoleTab::Members => {
            if editable {
                let r = role_field(ui, &mut d.member_add, t("serverSettings.roles.addMember"), Some(icons::SEARCH), true);
                let needle = d.member_add.trim().to_lowercase();
                if !needle.is_empty() {
                    // Only people the server would let me give it to.
                    let found: Vec<_> = detail
                        .members
                        .iter()
                        .filter(|m| !m.role_ids.contains(&role.id) && m.display_name.to_lowercase().contains(&needle))
                        .filter(|m| super::role_access::role_assign_block(app, detail, role, &m.user_id).is_none())
                        .take(8)
                        .collect();
                    egui::Area::new(ui.id().with("role_member_add"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(egui::pos2(r.rect.left() - 36.0, r.rect.bottom() + 16.0))
                        .show(ui.ctx(), |ui| {
                            Frame::NONE
                                .fill(crate::theme::pal().rail)
                                .stroke(Stroke::new(1.0_f32, crate::theme::pal().border))
                                .corner_radius(crate::theme::cr(8))
                                .inner_margin(Margin::same(4))
                                .shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(110) })
                                .show(ui, |ui| {
                                    ui.set_width(r.rect.width() + 48.0 - 8.0);
                                    if found.is_empty() {
                                        ui.label(RichText::new(t("serverSettings.roles.nobodyMatches")).size(14.0).color(p.text_faint));
                                    }
                                    for m in found {
                                        let (row, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
                                        let hot = resp.hovered();
                                        if hot {
                                            ui.painter().rect_filled(row, crate::theme::cr(6), p.accent);
                                        }
                                        let av = Rect::from_min_size(egui::pos2(row.left() + 8.0, row.center().y - 12.0), Vec2::splat(24.0));
                                        Avatar::new(&m.display_name, &m.user_id, 24.0).url(super::media_url(app, m.avatar_url.as_deref())).paint_at(ui, av);
                                        ui.painter().text(egui::pos2(av.right() + 10.0, row.center().y), Align2::LEFT_CENTER, &m.display_name, FontId::proportional(14.0), if hot { Color32::WHITE } else { crate::theme::pal().text_normal });
                                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                            let _ = app.cmd_tx.send(Cmd::SetMemberRole { server_id: detail.id.clone(), user_id: m.user_id.clone(), role_id: role.id.clone(), add: true });
                                            d.member_add.clear();
                                        }
                                    }
                                });
                        });
                }
                ui.add_space(12.0);
            }
            let holders: Vec<_> = detail.members.iter().filter(|m| m.role_ids.contains(&role.id)).collect();
            if holders.is_empty() {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| ui.label(RichText::new(t("serverSettings.roles.nobodyHas")).size(14.0).color(p.text_faint)));
            }
            for (i, m) in holders.iter().enumerate() {
                if i > 0 {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0_f32, crate::theme::pal().border.gamma_multiply(0.4)));
                }
                let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::hover());
                let av = Rect::from_min_size(egui::pos2(row.left(), row.center().y - 16.0), Vec2::splat(32.0));
                Avatar::new(&m.display_name, &m.user_id, 32.0).url(super::media_url(app, m.avatar_url.as_deref())).paint_at(ui, av);
                let color = m.color.as_deref().and_then(theme::parse_hex).unwrap_or(p.text);
                let name = widgets::elided(ui, &m.display_name, theme::strong_font(14.0), color, row.width() - 32.0 - 12.0 - 44.0);
                let nh = name.size().y;
                ui.painter().galley(egui::pos2(av.right() + 12.0, row.center().y - nh / 2.0), name, color);
                if editable && super::role_access::role_assign_block(app, detail, role, &m.user_id).is_none() {
                    let x = Rect::from_center_size(egui::pos2(row.right() - 16.0, row.center().y), Vec2::splat(32.0));
                    let resp = ui.interact(x, ui.id().with(("role_holder_x", &m.user_id)), Sense::click());
                    let hot = resp.hovered();
                    if hot {
                        ui.painter().circle_filled(x.center(), 16.0, p.surface);
                    }
                    ui.painter().text(x.center(), Align2::CENTER_CENTER, icons::X, FontId::proportional(16.0), if hot { Color32::WHITE } else { p.text_muted });
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("serverSettings.roles.take")).clicked() {
                        let _ = app.cmd_tx.send(Cmd::SetMemberRole { server_id: detail.id.clone(), user_id: m.user_id.clone(), role_id: role.id.clone(), add: false });
                    }
                }
            }
        }
    }

    let dirty = d.name.trim() != role.name
        || d.color.as_deref().map(|c| c.to_uppercase()) != role.color.as_deref().map(|c| c.to_uppercase())
        || d.hoist != role.hoist
        || d.permissions != role.permissions;
    if editable && dirty {
        let (reset, save) = frame::save_bar(ui, panel, st.saving, !d.name.trim().is_empty());
        if reset {
            d = RoleDraft::from(role);
        }
        if save {
            st.saving = true;
            let _ = app.cmd_tx.send(Cmd::UpdateRole {
                server_id: detail.id.clone(),
                role_id: role.id.clone(),
                name: (!role.is_default && d.name.trim() != role.name).then(|| d.name.trim().to_string()),
                color: (!role.is_default).then_some(d.color.clone()),
                hoist: (!role.is_default).then_some(d.hoist),
                permissions: Some(d.permissions),
            });
        }
    }
    if st.role_editor.is_some() {
        st.role_editor = Some(d);
    }
}

// ---------------------------------------------------------------------------
// Invites + danger zone
// ---------------------------------------------------------------------------

/// Server settings › Bans (web `BansSettings`): who is banned, by whom, when
/// and why, with a search and Unban (asks first). Loaded on first show.
fn bans(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail) {
    let p = theme::pal();
    let line = theme::shade(p.rail_bg, 1.25);
    let asked_id = ui.id().with(("bans_asked", &detail.id));
    let list = app.store.bans(&detail.id);
    if list.is_none() && !ui.data(|d| d.get_temp::<bool>(asked_id).unwrap_or(false)) {
        ui.data_mut(|d| d.insert_temp(asked_id, true));
        let _ = app.cmd_tx.send(Cmd::LoadBans { server_id: detail.id.clone() });
    }
    let search_id = ui.id().with(("bans_search", &detail.id));
    let mut search = ui.data(|d| d.get_temp::<String>(search_id).unwrap_or_default());

    Frame::NONE
        .fill(p.column)
        .stroke(Stroke::new(1.0_f32, line))
        .corner_radius(crate::theme::cr(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            Frame::NONE.inner_margin(Margin { left: 16, right: 16, top: 12, bottom: 8 }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("serverSettings.bans.listTitle").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
                    if list.as_ref().is_some_and(|l| !l.is_empty()) {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.set_max_width(224.0);
                            widgets::search_field(ui, &mut search, t("serverSettings.bans.search"));
                        });
                    }
                });
            });
            let Some(list) = list else {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 68.0), Sense::hover());
                ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, line));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, t("common.loading"), FontId::proportional(14.0), p.text_faint);
                return;
            };
            let needle = search.trim().to_lowercase();
            let shown: Vec<_> = list
                .iter()
                .filter(|b| {
                    needle.is_empty()
                        || [&b.display_name, &b.username, &b.reason].iter().any(|v| v.as_deref().unwrap_or("").to_lowercase().contains(&needle))
                })
                .collect();
            if shown.is_empty() {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 68.0), Sense::hover());
                ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, line));
                let empty = t(if list.is_empty() { "serverSettings.bans.none" } else { "serverSettings.bans.noMatch" });
                ui.painter().text(r.center(), Align2::CENTER_CENTER, empty, FontId::proportional(14.0), p.text_faint);
            }
            for b in shown {
                let name = b.display_name.clone().or_else(|| b.username.clone()).unwrap_or_else(|| "?".into());
                let h = if b.reason.is_some() { 74.0 } else { 58.0 };
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
                ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, line));
                let av = Rect::from_min_size(egui::pos2(r.left() + 16.0, r.top() + 12.0), Vec2::splat(36.0));
                Avatar::new(&name, &b.user_id, 36.0).url(super::media_url(app, b.avatar_url.as_deref())).paint_at(ui, av);
                let x = av.right() + 12.0;
                let max_w = r.right() - 16.0 - 90.0 - x;
                // Name and @username.
                let g = widgets::elided(ui, &name, theme::strong_font(14.0), p.text, max_w);
                let name_w = g.size().x;
                ui.painter().galley(egui::pos2(x, r.top() + 12.0), g, p.text);
                if let (Some(u), Some(_)) = (&b.username, &b.display_name) {
                    ui.painter().text(egui::pos2(x + name_w + 6.0, r.top() + 21.0), Align2::LEFT_CENTER, format!("@{u}"), FontId::proportional(12.0), p.text_faint);
                }
                // By whom and when.
                let when = super::parse_time(&b.banned_at).map(|t| crate::i18n::date(&t, DateStyle::Medium)).unwrap_or_default();
                let who = match &b.banned_by {
                    Some(by) => tf("serverSettings.bans.byWhen", &[("name", &by.display_name), ("date", &when)]),
                    None => tf("serverSettings.bans.when", &[("date", &when)]),
                };
                let g = widgets::elided(ui, &who, FontId::proportional(12.0), p.text_faint, max_w);
                ui.painter().galley(egui::pos2(x, r.top() + 32.0), g, p.text_faint);
                if let Some(reason) = &b.reason {
                    let g = widgets::elided(ui, &format!("\u{201C}{reason}\u{201D}"), FontId::proportional(12.0), p.text, max_w);
                    ui.painter().galley(egui::pos2(x, r.top() + 50.0), g, p.text);
                }
                // Unban (asks first).
                let key = Rect::from_min_size(egui::pos2(r.right() - 16.0 - 80.0, r.center().y - 16.0), Vec2::new(80.0, 32.0));
                let kr = ui.interact(key, ui.id().with(("unban", &b.user_id)), Sense::click());
                ui.painter().rect_filled(key, crate::theme::cr(8), if kr.hovered() { p.input_bg } else { p.surface });
                ui.painter().text(key.center(), Align2::CENTER_CENTER, t("serverSettings.bans.unban"), theme::strong_font(12.0), if kr.hovered() { p.text } else { p.text_muted });
                let tip = tf("serverSettings.bans.unbanName", &[("name", &name)]);
                if kr.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip).clicked() {
                    app.confirm = Some(Confirm::Unban(detail.id.clone(), b.user_id.clone(), name.clone()));
                }
            }
        });
    ui.data_mut(|d| d.insert_temp(search_id, search));
    ui.add_space(12.0);
    ui.label(RichText::new(t("serverSettings.bans.hint")).size(12.0).color(p.text_faint));
}

fn invites(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail) {
    let p = theme::pal();
    let list = app.store.invites(&detail.id);
    let base = app.store.base_url().unwrap_or_default();
    let line = theme::shade(p.rail_bg, 1.25);
    // Guests of other instances (docs/federation.md section 7), as the web shows it: while this
    // instance talks to others, to whoever may change the server.
    let federation = app.store.me().is_some_and(|me| me.federation);
    if federation && perm::has(app.store.my_permissions(&detail.id), perm::MANAGE_SERVER) {
        Frame::NONE
            .fill(p.column)
            .stroke(Stroke::new(1.0_f32, line))
            .corner_radius(crate::theme::cr(12))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    let mut allowed = detail.allow_guests;
                    ui.allocate_ui(Vec2::new(ui.available_width() - 56.0, 0.0), |ui| {
                        ui.horizontal_top(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                            ui.painter().rect_filled(r, crate::theme::cr(8), p.accent.gamma_multiply(0.15));
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::GLOBE, FontId::proportional(17.0), p.text_brand);
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(t("serverSettings.guests.title")).font(theme::strong_font(14.0)).color(p.text));
                                ui.add(egui::Label::new(RichText::new(t("serverSettings.guests.hint")).size(12.0).color(p.text_muted)).wrap_mode(egui::TextWrapMode::Wrap));
                            });
                        });
                    });
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if widgets::toggle(ui, &mut allowed).changed() {
                            let _ = app.cmd_tx.send(Cmd::SetServerAllowGuests { server_id: detail.id.clone(), value: allowed });
                        }
                    });
                });
            });
        ui.add_space(16.0);
    }
    // Native extras: make a link here, and refresh.
    ui.horizontal(|ui| {
        if ui.add(Btn::primary(&format!("{}  {}", icons::LINK_2, t("serverSettings.invites.create")))).clicked() {
            let _ = app.cmd_tx.send(Cmd::CreateInvite { server_id: detail.id.clone() });
        }
        if ui.add(Btn::secondary(&format!("{}  {}", icons::REFRESH_CW, t("common.refresh")))).clicked() {
            let _ = app.cmd_tx.send(Cmd::LoadInvites { server_id: detail.id.clone() });
        }
    });
    ui.add_space(12.0);
    // The list (web): a title, then one row per link, split by lines.
    Frame::NONE
        .fill(p.column)
        .stroke(Stroke::new(1.0_f32, line))
        .corner_radius(crate::theme::cr(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            Frame::NONE.inner_margin(Margin { left: 16, right: 16, top: 12, bottom: 8 }).show(ui, |ui| {
                ui.label(RichText::new(t("serverSettings.invites.listTitle").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
            });
            if list.is_empty() {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 68.0), Sense::hover());
                ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, line));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, t("serverSettings.invites.none"), FontId::proportional(14.0), p.text_faint);
            }
            for inv in &list {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 60.0), Sense::hover());
                ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, line));
                let tile = Rect::from_min_size(egui::pos2(r.left() + 16.0, r.center().y - 18.0), Vec2::splat(36.0));
                ui.painter().rect_filled(tile, crate::theme::cr(8), crate::theme::pal().accent.gamma_multiply(0.15));
                ui.painter().text(tile.center(), Align2::CENTER_CENTER, icons::LINK_2, FontId::proportional(17.0), crate::theme::pal().text_brand);
                let x = tile.right() + 12.0;
                let uses = match inv.max_uses {
                    Some(m) => tn("serverSettings.invites.usesOf", inv.uses as i64, &[("max", &m.to_string())]),
                    None => tn("serverSettings.invites.uses", inv.uses as i64, &[]),
                };
                ui.painter().text(egui::pos2(x, r.center().y - 9.0), Align2::LEFT_CENTER, &inv.code, FontId::monospace(14.0), p.text);
                ui.painter().text(egui::pos2(x, r.center().y + 10.0), Align2::LEFT_CENTER, uses, FontId::proportional(12.0), p.text_faint);
                // Revoke (red), and copy the link.
                let revoke = Rect::from_center_size(egui::pos2(r.right() - 16.0 - 16.0, r.center().y), Vec2::splat(32.0));
                let rr = ui.interact(revoke, ui.id().with(("revoke", &inv.code)), Sense::click());
                let pink = crate::theme::pal().text_danger;
                if rr.hovered() {
                    ui.painter().rect_filled(revoke, crate::theme::cr(8), pink.gamma_multiply(0.1));
                }
                ui.painter().text(revoke.center(), Align2::CENTER_CENTER, icons::TRASH_2, FontId::proportional(16.0), pink);
                let tip = tf("serverSettings.invites.revokeCode", &[("code", &inv.code)]);
                if rr.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip).clicked() {
                    let _ = app.cmd_tx.send(Cmd::DeleteInvite { server_id: detail.id.clone(), code: inv.code.clone() });
                }
                let copy = Rect::from_center_size(egui::pos2(revoke.center().x - 38.0, r.center().y), Vec2::splat(32.0));
                if crate::widgets::place(ui, copy, IconButton::new(icons::COPY, t("serverSettings.invites.copyLink")).size(32.0, 16.0)).clicked() {
                    ui.ctx().copy_text(format!("{}/app/invite/{}", base.trim_end_matches('/'), inv.code));
                }
            }
        });
    ui.add_space(12.0);
    hint(ui, t("serverSettings.invites.revokeHint"));
}

fn danger(app: &mut DissonanceApp, ui: &mut Ui, st: &mut ServerSettings, detail: &ServerDetail) {
    transfer(app, ui, st, detail);
    ui.add_space(16.0);
    // Web: radius 12, a trash can by the 14 px title, a 36 px button.
    let pink = crate::theme::pal().text_danger;
    Frame::NONE
        .fill(pink.gamma_multiply(0.06))
        .stroke(Stroke::new(1.0_f32, pink.gamma_multiply(0.35)))
        .corner_radius(crate::theme::cr(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 12.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new(icons::TRASH_2).size(18.0).color(pink));
                ui.label(RichText::new(t("serverSettings.tabs.delete")).font(theme::strong_font(14.0)).color(pink));
                ui.label(RichText::new(format!("· {}", t("serverSettings.sub.delete"))).size(12.0).color(theme::pal().text_faint));
            });
            ui.add(egui::Label::new(RichText::new(tf("serverSettings.danger.body", &[("name", &detail.name)])).size(14.0).color(crate::theme::pal().text_normal)).wrap_mode(egui::TextWrapMode::Wrap));
            let label = tf("serverSettings.danger.delete", &[("name", &detail.name)]);
            let g = ui.painter().layout_no_wrap(label, theme::strong_font(14.0), Color32::WHITE);
            let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 32.0, 36.0), Sense::click());
            ui.painter().rect_filled(r, crate::theme::cr(8), if resp.hovered() { crate::theme::pal().red_hover } else { crate::theme::pal().red });
            ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                app.confirm = Some(Confirm::DeleteServer(detail.id.clone()));
            }
        });
}

/// "Transferir posse" (web `TransferOwnership`): search, pick a member, then the
/// "Tem certeza?" dialog (`Confirm::TransferServer`) passes the server on.
fn transfer(app: &mut DissonanceApp, ui: &mut Ui, st: &mut ServerSettings, detail: &ServerDetail) {
    let p = theme::pal();
    let yellow = p.yellow;
    let owner_id = detail.owner_id.clone().unwrap_or_default();
    let q = st.transfer_filter.trim().to_lowercase();
    let mut list: Vec<_> = detail
        .members
        .iter()
        .filter(|m| !m.user_id.eq_ignore_ascii_case(&owner_id))
        // Guests from other instances (`name@domain`) can't own a server here.
        .filter(|m| m.username.as_deref().and_then(dissonance_core::models::home_domain_of).is_none())
        .filter(|m| q.is_empty() || m.display_name.to_lowercase().contains(&q) || m.username.as_deref().unwrap_or("").to_lowercase().contains(&q))
        .collect();
    list.sort_by_key(|m| m.display_name.to_lowercase());
    let chosen = st.transfer_to.as_ref().and_then(|id| detail.members.iter().find(|m| &m.user_id == id));

    Frame::NONE
        .fill(yellow.gamma_multiply(0.06))
        .stroke(Stroke::new(1.0_f32, yellow.gamma_multiply(0.35)))
        .corner_radius(crate::theme::cr(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 12.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new(icons::CROWN).size(18.0).color(yellow));
                ui.label(RichText::new(t("serverSettings.transfer.title")).font(theme::strong_font(14.0)).color(yellow));
            });
            ui.add(egui::Label::new(RichText::new(tf("serverSettings.transfer.body", &[("name", &detail.name)])).size(14.0).color(crate::theme::pal().text_normal)).wrap_mode(egui::TextWrapMode::Wrap));
            widgets::search_field(ui, &mut st.transfer_filter, t("serverSettings.transfer.search"));

            // The members, in a box that scrolls past five rows.
            Frame::NONE.fill(p.column).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(crate::theme::cr(8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ScrollArea::vertical().id_salt("transfer_members").max_height(5.0 * 52.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if list.is_empty() {
                        ui.add_space(20.0);
                        ui.vertical_centered(|ui| ui.label(RichText::new(t("serverSettings.transfer.none")).size(14.0).color(p.text_faint)));
                        ui.add_space(20.0);
                        return;
                    }
                    let w = ui.available_width();
                    for (i, m) in list.iter().enumerate() {
                        let selected = st.transfer_to.as_deref() == Some(m.user_id.as_str());
                        let (row, resp) = ui.allocate_exact_size(Vec2::new(w, 52.0), Sense::click());
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        if selected {
                            ui.painter().rect_filled(row, crate::theme::cr(0), yellow.gamma_multiply(0.1));
                        } else if resp.hovered() {
                            ui.painter().rect_filled(row, crate::theme::cr(0), p.hover_bg);
                        }
                        if i > 0 {
                            ui.painter().hline(row.x_range(), row.top(), Stroke::new(1.0_f32, p.line));
                        }
                        let av = Rect::from_min_size(egui::pos2(row.left() + 12.0, row.center().y - 16.0), Vec2::splat(32.0));
                        Avatar::new(&m.display_name, &m.user_id, 32.0).url(super::media_url(app, m.avatar_url.as_deref())).paint_at(ui, av);
                        let nx = av.right() + 12.0;
                        let max_w = row.right() - 44.0 - nx;
                        let color = m.color.as_deref().and_then(theme::parse_hex).unwrap_or(p.text);
                        let name = widgets::elided(ui, &m.display_name, theme::strong_font(14.0), color, max_w);
                        let sub = m.username.as_deref().map(|u| widgets::elided(ui, u, FontId::proportional(12.0), p.text_faint, max_w));
                        let h = name.size().y + sub.as_ref().map_or(0.0, |s| s.size().y);
                        let top = row.center().y - h / 2.0;
                        let nh = name.size().y;
                        ui.painter().galley(egui::pos2(nx, top), name, color);
                        if let Some(sub) = sub {
                            ui.painter().galley(egui::pos2(nx, top + nh), sub, p.text_faint);
                        }
                        // The radio on the right: a ring, filled with a check once chosen.
                        let c = egui::pos2(row.right() - 22.0, row.center().y);
                        if selected {
                            ui.painter().circle_filled(c, 10.0, yellow);
                            ui.painter().text(c, Align2::CENTER_CENTER, icons::CHECK, FontId::proportional(12.0), p.rail);
                        } else {
                            ui.painter().circle_stroke(c, 9.0, Stroke::new(2.0_f32, p.border));
                        }
                        if resp.clicked() {
                            st.transfer_to = Some(m.user_id.clone());
                        }
                    }
                });
            });

            // The button names who gets it; nothing chosen, it asks for a pick.
            let label = match chosen {
                Some(m) => tf("serverSettings.transfer.button", &[("name", &m.display_name)]),
                None => t("serverSettings.transfer.pick").to_string(),
            };
            let g = ui.painter().layout_no_wrap(label, theme::strong_font(14.0), p.rail);
            let sense = if chosen.is_some() { Sense::click() } else { Sense::hover() };
            let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 32.0, 36.0), sense);
            let fill = if chosen.is_none() { yellow.gamma_multiply(0.5) } else if resp.hovered() { yellow.gamma_multiply(0.92) } else { yellow };
            ui.painter().rect_filled(r, crate::theme::cr(8), fill);
            ui.painter().galley(r.center() - g.size() / 2.0, g, p.rail);
            if let Some(m) = chosen {
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    app.confirm = Some(Confirm::TransferServer(detail.id.clone(), m.user_id.clone(), m.display_name.clone()));
                }
            }
        });
}
