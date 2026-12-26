//! Concrete egui views of the signed-in app, one module per area:
//!
//! - `rail`: server icons on the far left
//! - `sidebar`: server header + channel tree, or the DM list
//! - `user_panel`: the card under both (voice connection + you)
//! - `chat`: channel header, messages, composer
//! - `markdown`: message text formatting
//! - `members`: member list on the right
//! - `call`: the voice stage, call controls, call chat, E2EE dialog
//! - `settings`: the full-screen settings view
//! - `friends`: the Home → Friends page
//! - `profile`: the user profile card (modal)
//! - `dialogs`: create/join server, invite friends, quick switcher
//! - `server_settings`: the full-screen server settings
//! - `polls`: poll cards, the polls channel, create/details dialogs
//! - `admin`: the admin panel (analytics, users, allow-list)
//!
//! Layout (which panel goes where) lives in `ui.rs`.

pub mod admin;
pub mod admin_bi;
pub mod admin_security;
pub mod automod;
pub mod calendar;
pub mod call;
pub mod chat;
pub mod clip;
pub mod commands;
pub mod dialogs;
pub mod edit_channel;
pub mod emoji_picker;
pub mod frame;
pub mod friends;
pub mod group_dm;
pub mod dm_call;
pub mod image_viewer;
pub mod inbox;
pub mod keybind;
pub mod video_player;
pub mod alarms;
pub mod whats_new;
pub mod detached;
pub mod live;
pub mod markdown;
pub mod polls;
pub mod profile_file;
pub mod tour;
pub mod profile;
pub mod role_access;
pub mod game_card;
pub mod armory;
pub mod wow_status;
pub mod armory_tabs;
pub mod gif_picker;
pub mod highlight;
pub mod members;
pub mod person_menu;
pub mod plan;
pub mod seats;
pub mod member_roles;
pub mod moderation;
pub mod rail;
pub mod safety;
pub mod remote;
pub mod server_settings;
pub mod share_picker;
pub mod settings;
pub mod sessions;
pub mod avatar_crop;
pub mod backup;
pub mod blocked;
pub mod sidebar;
pub mod themes;
pub mod soundboard;
pub mod stickers;
pub mod timeout;
pub mod thread;
pub mod two_factor;
pub mod user_panel;

use crate::widgets::Tip as _;
use crate::app::{DissonanceApp, ToastKind};
use crate::{icons, theme};
use dissonance_core::store::Selection;
use egui::{Align, Context, Frame, Layout, RichText};

/// `channel:<id>` / `dm:<id>` for whatever is open, or None.
pub fn active_key(app: &DissonanceApp) -> Option<String> {
    app.store.active_topic_key()
}

/// Absolute URL for an avatar/icon/attachment path from the server.
pub fn media_url(app: &DissonanceApp, url: Option<&str>) -> Option<String> {
    let url = url.filter(|u| !u.is_empty())?;
    let base = app.store.base_url();
    Some(crate::widgets::resolve_url(base.as_deref(), url))
}

/// Presence status string for a user ("online", "away", "dnd", "offline").
pub fn status_of(app: &DissonanceApp, user_id: &str) -> Option<String> {
    // Live presence first; our own chosen status while the socket is down.
    app.store
        .presence_entry(user_id)
        .map(|e| e.status)
        .or_else(|| app.store.me().filter(|m| m.id == user_id).map(|m| m.status))
}

/// On a phone or tablet right now (presence): the status mark is a phone.
pub fn is_mobile(app: &DissonanceApp, user_id: &str) -> bool {
    app.store.presence_entry(user_id).is_some_and(|e| e.mobile)
}

pub fn status_label(status: Option<&str>) -> &'static str {
    crate::i18n::t(match status {
        Some("online") => "status.online",
        Some("away") | Some("idle") => "status.away",
        Some("dnd") => "status.dnd",
        Some("invisible") => "status.invisible",
        _ => "status.offline",
    })
}

/// The open server's detail, if a server is selected and loaded.
/// The open server, shared with the store (nothing is copied).
pub fn current_server(app: &DissonanceApp) -> Option<std::sync::Arc<dissonance_core::models::ServerDetail>> {
    match app.store.selection() {
        Selection::Server(ref id) => app.store.server_detail(id),
        Selection::Home => None,
    }
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{bytes} B") } else { format!("{v:.1} {}", UNITS[i]) }
}

/// Opens a file/folder/URL with the OS default handler.
pub fn open_path(path: &std::path::Path) {
    #[cfg(target_os = "linux")]
    let cmd = std::process::Command::new("xdg-open").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let cmd = std::process::Command::new("open").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let cmd = std::process::Command::new("explorer").arg(path).spawn();
    if let Err(e) = cmd {
        tracing::warn!("could not open {}: {e}", path.display());
    }
}

// ---------------------------------------------------------------------------
// Time
// ---------------------------------------------------------------------------

/// An invite that can still be redeemed (not expired, not used up).
pub fn usable_invite(i: &dissonance_core::models::Invite) -> bool {
    let spent = i.max_uses.is_some_and(|m| i.uses >= m);
    let expired = parse_time(&i.expires_at).is_some_and(|t| t < chrono::Local::now());
    !spent && !expired
}

pub fn parse_time(iso: &Option<String>) -> Option<chrono::DateTime<chrono::Local>> {
    let s = iso.as_deref()?;
    let utc = chrono::DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&chrono::Utc))
        // Phoenix NaiveDateTime: no offset, UTC by convention.
        .or_else(|_| {
            chrono::NaiveDateTime::parse_from_str(s.trim_end_matches('Z'), "%Y-%m-%dT%H:%M:%S%.f")
                .map(|n| n.and_utc())
        })
        .ok()?;
    Some(utc.with_timezone(&chrono::Local))
}

/// "Today at 14:32", "Yesterday at 09:10", "31/10/2026 14:32".
pub fn time_label(iso: &Option<String>) -> String {
    let Some(t) = parse_time(iso) else { return String::new() };
    let today = chrono::Local::now().date_naive();
    let day = t.date_naive();
    if day == today {
        crate::i18n::tf("chat.today", &[("time", &t.format("%H:%M").to_string())])
    } else if today.pred_opt() == Some(day) {
        crate::i18n::tf("chat.yesterday", &[("time", &t.format("%H:%M").to_string())])
    } else {
        t.format("%d/%m/%Y %H:%M").to_string()
    }
}

/// Day divider text: "Today", "Yesterday", "Saturday, October 31" (web
/// `DateSeparator`: weekday, month and day, no year).
pub fn day_label(t: &chrono::DateTime<chrono::Local>) -> String {
    let today = chrono::Local::now().date_naive();
    let day = t.date_naive();
    if day == today {
        crate::i18n::t("chat.todayDivider").into()
    } else if today.pred_opt() == Some(day) {
        crate::i18n::t("chat.yesterdayDivider").into()
    } else {
        crate::i18n::date(t, crate::i18n::DateStyle::DayMonth)
    }
}

// ---------------------------------------------------------------------------
// Toasts + connection banner
// ---------------------------------------------------------------------------

pub fn toasts(app: &mut DissonanceApp, ctx: &Context) {
    if app.toasts.is_empty() {
        return;
    }
    // The web's ToastContainer: top right, dark cards with a colored icon
    // per kind, the text, and an ✕ to dismiss.
    let mut dismiss: Vec<(String, Option<String>)> = Vec::new();
    let mut acted: Option<crate::app::ToastAction> = None;
    egui::Area::new(egui::Id::new("toasts"))
        .anchor(egui::Align2::RIGHT_TOP, [-16.0, 48.0])
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                for toast in &app.toasts {
                    if let Some((gone, act)) = toast_card(ui, toast) {
                        dismiss.push(gone);
                        if act.is_some() {
                            acted = act;
                        }
                    }
                }
            });
        });
    app.toasts.retain(|t| !dismiss.iter().any(|(m, d)| *m == t.message && *d == t.detail));
    if let Some(action) = acted {
        app.run_toast_action(action);
    }
}

/// How long a toast takes to come in and to go out.
const TOAST_IN: f32 = 0.18;
const TOAST_OUT: f32 = 0.25;

/// How far in a toast is, from 0 (just came, or gone) to 1 (settled): it eases in when
/// it is born and fades out just before its time is over.
fn toast_presence(born: std::time::Instant, until: std::time::Instant, now: std::time::Instant) -> f32 {
    let age = now.saturating_duration_since(born).as_secs_f32();
    let left = until.saturating_duration_since(now).as_secs_f32();
    (age / TOAST_IN).min(left / TOAST_OUT).clamp(0.0, 1.0)
}

/// One toast (web `Toast.Root`): a card 360 px wide (all the same, so a stack of them has
/// straight edges) with 12 px corners and padding;
/// the kind's icon on a tile tinted with the kind's color; the title (13 px semibold)
/// over an optional 12 px description; an optional key under them; and an ✕. The same
/// card as the overlay's notices (`overlay_toasts.rs`). It slides down into place as it
/// fades in, and fades out. Returns the toast's key when it goes (dismissed, or its key
/// clicked: then with its action).
#[allow(clippy::type_complexity)]
fn toast_card(ui: &mut egui::Ui, toast: &crate::app::Toast) -> Option<((String, Option<String>), Option<crate::app::ToastAction>)> {
    const PAD: f32 = 12.0;
    const TILE: f32 = 32.0;
    const ICON: f32 = 16.0;
    const GAP: f32 = 12.0;
    const CLOSE: f32 = 20.0;
    const WIDTH: f32 = 360.0;
    let chrome = PAD + TILE + GAP + GAP + CLOSE + PAD;
    let p = theme::pal();
    let (icon, tint) = match toast.kind {
        ToastKind::Success => (icons::CIRCLE_CHECK, crate::theme::pal().green),
        ToastKind::Error => (icons::CIRCLE_ALERT, crate::theme::pal().red),
        ToastKind::Warning => (icons::TRIANGLE_ALERT, crate::theme::pal().yellow),
        ToastKind::Info => (icons::INFO, crate::theme::pal().accent),
    };
    // Sized by hand: a layout helper here would stretch to the whole screen.
    let wrap = WIDTH - chrome;
    let title = ui.fonts(|f| f.layout(toast.message.clone(), theme::strong_font(13.0), p.text, wrap));
    let detail = toast
        .detail
        .as_ref()
        .map(|d| ui.fonts(|f| f.layout(d.clone(), egui::FontId::proportional(12.0), p.text_muted, wrap)));
    // The key under the text (web: `mt-2 h-7`).
    const KEY_H: f32 = 28.0;
    let key = toast.action.as_ref().map(|(label, _)| ui.fonts(|f| f.layout_no_wrap(label.clone(), theme::strong_font(11.0), p.accent_text)));
    let text_h = title.size().y + detail.as_ref().map_or(0.0, |d| 2.0 + d.size().y) + if key.is_some() { 8.0 + KEY_H } else { 0.0 };
    let size = egui::vec2(WIDTH, PAD + text_h.max(TILE) + PAD);
    let (slot, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    // Coming in or going out: it is partly there, a little above its place.
    let presence = toast_presence(toast.born, toast.until, std::time::Instant::now());
    if presence < 1.0 {
        ui.ctx().request_repaint();
    } else {
        // Settled: the next thing to draw is its way out.
        let left = toast.until.saturating_duration_since(std::time::Instant::now());
        ui.ctx().request_repaint_after(left.saturating_sub(std::time::Duration::from_secs_f32(TOAST_OUT)));
    }
    let eased = 1.0 - (1.0 - presence).powi(3);
    let rect = slot.translate(egui::vec2(0.0, -10.0 * (1.0 - eased)));
    let before = ui.opacity();
    ui.set_opacity(before * presence);
    // shadow-2xl
    ui.painter().add(
        egui::Shadow { offset: [0, 25], blur: 50, spread: 0, color: egui::Color32::from_black_alpha(if p.light { 40 } else { 90 }) }
            .as_shape(rect, crate::theme::cr(12)),
    );
    ui.painter().rect(
        rect,
        crate::theme::cr(12),
        if p.light { p.column } else { crate::theme::pal().rail },
        egui::Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
    let top = rect.top() + PAD;
    let tile = egui::Rect::from_min_size(egui::pos2(rect.left() + PAD, top), egui::Vec2::splat(TILE));
    ui.painter().rect_filled(tile, crate::theme::cr(8), tint.gamma_multiply(0.15));
    ui.painter().text(tile.center(), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(ICON), tint);
    let x = tile.right() + GAP;
    // The text (with its key) centers on the tile while it is no taller than it; longer
    // text starts at the top, level with the tile's.
    let title_y = top + ((TILE - text_h) / 2.0).max(0.0);
    let title_h = title.size().y;
    ui.painter().galley(egui::pos2(x, title_y), title, p.text);
    let mut below = title_y + title_h;
    if let Some(d) = detail {
        let h = d.size().y;
        ui.painter().galley(egui::pos2(x, title_y + title_h + 2.0), d, p.text_muted);
        below += 2.0 + h;
    }
    let mut acted = None;
    if let (Some(galley), Some((_, action))) = (key, toast.action.as_ref()) {
        let r = egui::Rect::from_min_size(egui::pos2(x, below + 8.0), egui::vec2(galley.size().x + 24.0, KEY_H));
        let resp = ui.interact(r, ui.id().with(("toast_key", &toast.message)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let fill = if resp.hovered() { p.accent_hover } else { p.accent };
        ui.painter().rect_filled(r, crate::theme::cr(6), fill);
        ui.painter().galley(r.center() - galley.size() / 2.0, galley, p.accent_text);
        if resp.clicked() {
            acted = Some(action.clone());
        }
    }
    // The ✕, level with the tile's middle.
    let close = egui::Rect::from_min_size(egui::pos2(rect.right() - PAD - CLOSE, top + (TILE - CLOSE) / 2.0), egui::Vec2::splat(CLOSE));
    // A child Ui: `ui.put` would move this Ui's cursor to just below the ✕
    // and the next card would start inside this one.
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(close).id_salt(("toast_close", &toast.message, &toast.detail)));
    let clicked = child.add(crate::widgets::IconButton::new(icons::X, crate::i18n::t("common.dismiss")).size(CLOSE, 14.0)).clicked();
    ui.set_opacity(before);
    (clicked || acted.is_some()).then(|| ((toast.message.clone(), toast.detail.clone()), acted))
}

/// Strip over the content column when the connection is down — only once
/// it stayed down a moment (the web's `BANNER_DELAY_MS`): coming back from
/// sleep or a blip reconnects in a second, and a red flash would look like
/// a failure when nothing is wrong.
/// One pulsing placeholder bar (web `bg-[#2b2d31] rounded animate-pulse`).
pub fn skeleton_bar(ui: &mut egui::Ui, w: f32, h: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w.min(ui.available_width()), h), egui::Sense::hover());
    skeleton_rect(ui, rect, 4);
}

/// The pulsing placeholder in `rect`: what stands where something is still coming.
pub fn skeleton_rect(ui: &egui::Ui, rect: egui::Rect, radius: u8) {
    skeleton_fill(ui, rect, radius, crate::theme::pal().surface);
}

/// [`skeleton_rect`] in `color` (what stays dark in any theme passes its own).
pub fn skeleton_fill(ui: &egui::Ui, rect: egui::Rect, radius: u8, color: egui::Color32) {
    let t = ui.ctx().input(|i| i.time) as f32;
    // animate-pulse: opacity 1 → 0.5 → 1 over 2 s.
    let a = 0.75 + 0.25 * (t * std::f32::consts::PI).cos();
    ui.painter().rect_filled(rect, radius, color.gamma_multiply(a));
    crate::widgets::repaint_in(ui.ctx(), std::time::Duration::from_millis(50));
}

/// The room kept for a picture or GIF whose size isn't known before it arrives (16:9, at
/// most 384 px wide): about what most turn out to be, so the chat moves little when they do.
pub fn media_room(ui: &egui::Ui) -> egui::Vec2 {
    let w = 384.0_f32.min(ui.available_width());
    egui::vec2(w, (w * 9.0 / 16.0).round())
}

/// Screenshots: `DISSONANCE_SKELETON_DEMO=1` keeps every picture, GIF and video "still coming".
pub fn skeleton_demo() -> bool {
    crate::shot::Shot::active() && std::env::var_os("DISSONANCE_SKELETON_DEMO").is_some()
}

/// Whether `img` is still coming (being fetched or decoded), asked for at `size`.
pub fn image_pending(ui: &egui::Ui, img: &egui::Image<'_>, size: egui::Vec2) -> bool {
    skeleton_demo() || matches!(img.load_for_size(ui.ctx(), size), Ok(egui::load::TexturePoll::Pending { .. }))
}

/// Adds `img`. While it is still coming, a pulsing placeholder of `room` stands in its
/// place instead of egui's small spinner: the picture is decoded off the frame
/// (`image_loader`), so it arrives a moment after the message, and without the room kept
/// the chat jumped as each one came in.
pub fn image_or_skeleton(ui: &mut egui::Ui, img: egui::Image<'_>, room: egui::Vec2, radius: u8) -> egui::Response {
    let uri = img.uri().map(str::to_owned);
    let resp = if image_pending(ui, &img, room) {
        let (rect, resp) = ui.allocate_exact_size(room, egui::Sense::hover());
        skeleton_rect(ui, rect, radius);
        resp
    } else if image_failed(ui, &img, room) {
        // egui's own is a line of red text: a card saying so instead.
        let (rect, resp) = ui.allocate_exact_size(room.min(egui::vec2(384.0, 216.0)).max(egui::vec2(160.0, 90.0)), egui::Sense::hover());
        broken_image(ui, rect, radius);
        resp
    } else {
        ui.add(img)
    };
    // Under the memory budget: forgotten once long unseen, loaded again when back on screen.
    if let Some(uri) = uri {
        crate::image_budget::touch(ui.ctx(), &uri, resp.rect);
    }
    resp
}

/// Paints `img` in `rect`, or the pulsing placeholder while it is still coming.
pub fn paint_or_skeleton(ui: &egui::Ui, img: egui::Image<'_>, rect: egui::Rect, radius: u8) {
    if let Some(uri) = img.uri() {
        crate::image_budget::touch(ui.ctx(), uri, rect);
    }
    if image_pending(ui, &img, rect.size()) {
        skeleton_rect(ui, rect, radius);
    } else if image_failed(ui, &img, rect.size()) {
        broken_image(ui, rect, radius);
    } else {
        img.paint_at(ui, rect);
    }
}

/// Whether `img` couldn't be loaded (gone from the server, not a picture, no connection).
pub fn image_failed(ui: &egui::Ui, img: &egui::Image<'_>, size: egui::Vec2) -> bool {
    img.load_for_size(ui.ctx(), size).is_err()
}

/// What stands where a picture couldn't be loaded: the crossed-out picture, and below it
/// "Couldn't load the image" when there is room for it.
pub fn broken_image(ui: &egui::Ui, rect: egui::Rect, radius: u8) {
    let p = crate::theme::pal();
    let painter = ui.painter();
    painter.rect_filled(rect, radius, p.surface);
    painter.rect_stroke(rect, radius, egui::Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
    let text = rect.width() >= 140.0 && rect.height() >= 72.0;
    let icon_size = (rect.height() * 0.3).clamp(12.0, 32.0);
    let icon_at = if text { rect.center() - egui::vec2(0.0, 12.0) } else { rect.center() };
    painter.text(icon_at, egui::Align2::CENTER_CENTER, crate::icons::IMAGE_OFF, egui::FontId::proportional(icon_size), p.text_faint);
    if text {
        let galley = painter.layout(
            crate::i18n::t("chat.imageFailed").to_string(),
            egui::FontId::proportional(12.0),
            p.text_muted,
            rect.width() - 16.0,
        );
        let at = egui::pos2(rect.center().x - galley.size().x / 2.0, icon_at.y + icon_size / 2.0 + 6.0);
        painter.galley(at, galley, p.text_muted);
    }
}

/// The web's loading skeleton: a short title bar over two 32 px rows.
pub fn skeleton_rows(ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.y = 12.0;
    skeleton_bar(ui, 80.0, 16.0);
    skeleton_bar(ui, f32::INFINITY, 32.0);
    skeleton_bar(ui, f32::INFINITY, 32.0);
}

/// `text` at `center`, turned by `angle` radians around its middle.
fn spun_glyph(ui: &egui::Ui, center: egui::Pos2, text: &str, size: f32, color: egui::Color32, angle: f32) {
    let g = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(size), color);
    let half = g.size() / 2.0;
    let rot = egui::emath::Rot2::from_angle(angle);
    let pos = center - rot * half;
    ui.painter().add(egui::epaint::TextShape::new(pos, g, color).with_angle(angle));
}

pub fn connection_banner(app: &mut DissonanceApp, ui: &mut egui::Ui) {
    use dissonance_core::ConnState;
    const BANNER_DELAY: std::time::Duration = std::time::Duration::from_secs(3);
    let conn = app.store.conn();
    if matches!(conn, ConnState::Online) {
        app.conn_down_since = None;
        return;
    }
    let since = *app.conn_down_since.get_or_insert_with(std::time::Instant::now);
    if since.elapsed() < BANNER_DELAY {
        ui.ctx().request_repaint_after(BANNER_DELAY - since.elapsed());
        return;
    }
    // The fixed phrase, like the web's banner; the raw cause only on hover.
    let (text, detail, retry) = match conn {
        ConnState::Online => unreachable!(),
        ConnState::Connecting => (crate::i18n::t("conn.connecting").to_string(), None, false),
        ConnState::Reloading(_) => (crate::i18n::t("conn.lost").to_string(), None, true),
        ConnState::Failed(why) => (crate::i18n::t("conn.lost").to_string(), Some(why), true),
        ConnState::Offline => (crate::i18n::t("conn.offline").to_string(), None, true),
    };
    let red = crate::theme::pal().red;
    Frame::NONE.fill(red).inner_margin(egui::Margin::symmetric(16, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            // AlertTriangle 15 px with `animate-bounce` (up a quarter, 1 s), for the first two
            // bounces after the banner shows, then still: animating it for as long as the
            // app is offline kept the window at 30 frames a second (and the CPU busy).
            let (r, _) = ui.allocate_exact_size(egui::vec2(15.0, 16.0), egui::Sense::hover());
            let t = since.elapsed().saturating_sub(BANNER_DELAY).as_secs_f32();
            let lift = if t < 2.0 { 3.75 * (t * std::f32::consts::PI).sin().abs() } else { 0.0 };
            ui.painter().text(r.center() - egui::vec2(0.0, lift), egui::Align2::CENTER_CENTER, icons::TRIANGLE_ALERT, egui::FontId::proportional(15.0), egui::Color32::WHITE);
            if t < 2.0 {
                crate::widgets::repaint_in(ui.ctx(), std::time::Duration::from_millis(33));
            }
            let label = ui.label(RichText::new(text).font(theme::strong_font(12.0)).color(egui::Color32::WHITE));
            if let Some(why) = detail {
                label.tip(why);
            }
            if retry {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if retry_button(ui).clicked() {
                        let _ = app.cmd_tx.send(dissonance_core::Cmd::Reconnect);
                    }
                });
            }
        });
    });
}

/// The banner's "Try now" (web `conn.retryNow`): a darkened pill, px-2.5
/// py-1, with a spinning 12 px RefreshCw 6 px before the 11 px label.
fn retry_button(ui: &mut egui::Ui) -> egui::Response {
    let text = crate::i18n::t("conn.retryNow");
    let galley = ui.painter().layout_no_wrap(text.into(), theme::strong_font(11.0), egui::Color32::WHITE);
    let size = egui::vec2(10.0 + 12.0 + 6.0 + galley.size().x + 10.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let bg = if resp.hovered() { 76 } else { 51 }; // black/30 : black/20
    ui.painter().rect_filled(rect, crate::theme::cr(4), egui::Color32::from_black_alpha(bg));
    // animate-spin: a turn a second.
    let angle = (ui.ctx().input(|i| i.time) as f32 * std::f32::consts::TAU) % std::f32::consts::TAU;
    spun_glyph(ui, egui::pos2(rect.left() + 10.0 + 6.0, rect.center().y), icons::REFRESH_CW, 12.0, egui::Color32::WHITE, angle);
    ui.painter().galley(egui::pos2(rect.left() + 10.0 + 12.0 + 6.0, rect.center().y - galley.size().y / 2.0), galley, egui::Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_toast_eases_in_stays_and_fades_out() {
        use std::time::{Duration, Instant};
        let born = Instant::now();
        let until = born + Duration::from_secs(4);
        let at = |ms: u64| toast_presence(born, until, born + Duration::from_millis(ms));
        assert_eq!(at(0), 0.0);
        assert!(at(90) > 0.3 && at(90) < 0.7, "half way in");
        assert_eq!(at(1000), 1.0);
        assert_eq!(at(3700), 1.0, "still whole a moment before its way out");
        assert!(at(3900) > 0.2 && at(3900) < 0.6, "on its way out");
        assert_eq!(at(4000), 0.0);
        assert_eq!(at(9000), 0.0, "past its time");
        // A life shorter than coming in and going out together: never more than what both allow.
        let short = born + Duration::from_millis(200);
        assert!(toast_presence(born, short, born + Duration::from_millis(100)) < 0.6);
    }

    #[test]
    fn times_parse_with_and_without_offset() {
        assert!(parse_time(&Some("2026-10-31T12:00:00Z".into())).is_some());
        assert!(parse_time(&Some("2026-10-31T12:00:00".into())).is_some());
        assert!(parse_time(&Some("2026-10-31T12:00:00.123456Z".into())).is_some());
        assert!(parse_time(&Some("nope".into())).is_none());
    }

    #[test]
    fn sizes_are_human() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(2048), "2.0 KB");
    }
}
