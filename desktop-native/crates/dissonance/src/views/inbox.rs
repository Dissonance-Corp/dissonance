//! The inbox (web `components/inbox/InboxPanel.tsx`): a key on the rail between Home and the
//! calendar, with the unread count, opens a panel beside the rail. Mentions, replies,
//! reminders, calendar notices, friend requests and nudges, newest first ("Tudo" or only
//! mentions and replies); a click goes there and marks it read. On top, when there is one, the
//! app's own update (`crate::updater`), which only the desktop app has.
//!
//! Drawn from the rail while the home instance is active: the inbox is home's (`crate::federation`).

use crate::app::{DissonanceApp, FriendsTab};
use crate::i18n::{t, tf};
use crate::widgets::{Avatar, Tip as _};
use crate::{icons, theme};
use dissonance_core::inbox::{Inbox, InboxItem, InboxTab, Target};
use dissonance_core::Cmd;
use egui::text::LayoutJob;
use egui::{Align2, Color32, CursorIcon, FontId, Frame, Margin, Pos2, Rect, Sense, Stroke, TextFormat, Ui, Vec2};
use std::time::Instant;

/// Web `w-[26rem]`.
const WIDTH: f32 = 416.0;
/// Web `max-h-[min(36rem,80vh)]`.
const MAX_HEIGHT: f32 = 576.0;
const AVATAR: f32 = 40.0;

#[derive(Default)]
pub struct InboxUi {
    pub open: bool,
    /// Screenshot runs: the tab to start on.
    start_tab: Option<InboxTab>,
    /// The last item a next page was asked after (once each).
    more_after: Option<String>,
}

impl InboxUi {
    /// Screenshot runs: `DISSONANCE_SCREEN=inbox[:mentions]` starts with it open.
    pub fn from_screen() -> Self {
        let screen = std::env::var("DISSONANCE_SCREEN").unwrap_or_default();
        match screen.as_str() {
            "inbox" => Self { open: true, start_tab: Some(InboxTab::All), ..Default::default() },
            "inbox:mentions" => Self { open: true, start_tab: Some(InboxTab::Mentions), ..Default::default() },
            _ => Self::default(),
        }
    }
}

/// The rail's key: opens or closes the panel (fresh on every opening, like the web).
pub fn toggle(app: &mut DissonanceApp) {
    app.inbox.open = !app.inbox.open;
    if app.inbox.open {
        let tab = app.store.inbox().tab;
        let _ = app.cmd_tx.send(Cmd::InboxLoad { tab, more: false });
    }
}

/// The panel beside the key at `key`. True when a click in it went somewhere (the rail then
/// shows home).
pub fn panel(app: &mut DissonanceApp, ui: &Ui, key: Rect) -> bool {
    if let Some(tab) = app.inbox.start_tab.take() {
        let _ = app.cmd_tx.send(Cmd::InboxLoad { tab, more: false });
    }
    if !app.inbox.open {
        return false;
    }
    let p = theme::pal();
    let ctx = ui.ctx().clone();
    let inbox = app.store.inbox();
    let mut close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let mut opened: Option<InboxItem> = None;
    let mut update = false;

    let height = MAX_HEIGHT.min(ctx.screen_rect().height() * 0.8);
    let area = egui::Area::new(egui::Id::new("inbox_panel"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(ui.max_rect().right() + 10.0, key.top()))
        .constrain(true)
        .show(&ctx, |ui| {
            Frame::NONE
                .fill(p.surface)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(theme::cr(12))
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    ui.set_width(WIDTH);
                    ui.set_max_height(height);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    header(app, ui, &inbox);
                    tabs(app, ui, &inbox);
                    egui::ScrollArea::vertical()
                        .id_salt("inbox_list")
                        .auto_shrink([false, true])
                        .max_height(height - 100.0)
                        .show(ui, |ui| {
                            Frame::NONE.inner_margin(Margin::same(8)).show(ui, |ui| {
                                ui.set_width(WIDTH - 16.0);
                                ui.spacing_mut().item_spacing.y = 0.0;
                                if inbox.tab == InboxTab::All && update_row(app, ui) {
                                    update = true;
                                }
                                body(app, ui, &inbox, &mut opened);
                            });
                            // Near the end: the next page.
                            let clip = ui.clip_rect();
                            let last = inbox.items.last().map(|i| i.id.clone());
                            if inbox.has_more && !inbox.loading && ui.min_rect().bottom() - clip.bottom() < 120.0 && app.inbox.more_after != last {
                                app.inbox.more_after = last;
                                let _ = app.cmd_tx.send(Cmd::InboxLoad { tab: inbox.tab, more: true });
                            }
                        });
                });
        });

    // A click outside (but not on the key, which toggles it) closes it.
    if ctx.input(|i| i.pointer.any_pressed()) {
        if let Some(pos) = ctx.pointer_interact_pos() {
            if !area.response.rect.contains(pos) && !key.contains(pos) {
                close = true;
            }
        }
    }
    if update {
        app.updater.install();
        close = true;
    }
    let went = opened.is_some();
    if let Some(item) = opened {
        open(app, &item);
        close = true;
    }
    if close {
        app.inbox.open = false;
    }
    went
}

/// Web: the inbox icon, "Caixa de entrada", and "marcar tudo como lido" on the right.
fn header(app: &mut DissonanceApp, ui: &mut Ui, inbox: &Inbox) {
    let p = theme::pal();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(WIDTH, 52.0), Sense::hover());
    let painter = ui.painter();
    let mid = rect.top() + 28.0;
    painter.text(Pos2::new(rect.left() + 16.0, mid), Align2::LEFT_CENTER, icons::INBOX, FontId::proportional(18.0), p.accent);
    painter.text(Pos2::new(rect.left() + 42.0, mid), Align2::LEFT_CENTER, t("inbox.title"), theme::strong_font(16.0), p.text);

    let button = Rect::from_center_size(Pos2::new(rect.right() - 28.0, mid), Vec2::splat(32.0));
    let enabled = inbox.unread > 0;
    let resp = ui.interact(button, ui.id().with("inbox_read_all"), if enabled { Sense::click() } else { Sense::hover() });
    if enabled && resp.hovered() {
        ui.painter().rect_filled(button, theme::cr(8), p.hover_bg);
    }
    let color = if !enabled {
        p.text_muted.gamma_multiply(0.4)
    } else if resp.hovered() {
        p.text
    } else {
        p.text_muted
    };
    ui.painter().text(button.center(), Align2::CENTER_CENTER, icons::CHECK_CHECK, FontId::proportional(18.0), color);
    let resp = resp.tip(t("inbox.markAllRead"));
    if enabled && resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        let _ = app.cmd_tx.send(Cmd::InboxRead { ids: None });
    }
    line(ui);
}

/// Web: "Tudo" and "Menções" as small pills.
fn tabs(app: &mut DissonanceApp, ui: &mut Ui, inbox: &Inbox) {
    let p = theme::pal();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(WIDTH, 44.0), Sense::hover());
    let mut x = rect.left() + 12.0;
    for (tab, key) in [(InboxTab::All, "inbox.tab.all"), (InboxTab::Mentions, "inbox.tab.mentions")] {
        let font = theme::strong_font(14.0);
        let galley = ui.painter().layout_no_wrap(t(key).to_string(), font, p.text);
        let pill = Rect::from_min_size(Pos2::new(x, rect.center().y - 14.0), Vec2::new(galley.size().x + 20.0, 28.0));
        let resp = ui.interact(pill, ui.id().with(("inbox_tab", key)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let on = inbox.tab == tab;
        if on || resp.hovered() {
            ui.painter().rect_filled(pill, theme::cr(6), if on { p.hover_bg } else { p.hover_bg.gamma_multiply(0.6) });
        }
        let color = if on || resp.hovered() { p.text } else { p.text_muted };
        ui.painter().galley_with_override_text_color(Pos2::new(pill.left() + 10.0, pill.center().y - galley.size().y / 2.0), galley, color);
        if resp.clicked() && !on {
            let _ = app.cmd_tx.send(Cmd::InboxLoad { tab, more: false });
        }
        x = pill.right() + 4.0;
    }
    line(ui);
}

fn line(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(WIDTH, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::pal().border);
}

/// The list, or what to say instead of it.
fn body(app: &mut DissonanceApp, ui: &mut Ui, inbox: &Inbox, opened: &mut Option<InboxItem>) {
    let p = theme::pal();
    if inbox.items.is_empty() {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 160.0), Sense::hover());
        let painter = ui.painter();
        let c = rect.center();
        if !inbox.loaded && inbox.loading {
            painter.text(c, Align2::CENTER_CENTER, t("common.loading"), FontId::proportional(12.0), p.text_faint);
        } else if inbox.failed {
            painter.text(c, Align2::CENTER_CENTER, t("inbox.loadFailed"), FontId::proportional(12.0), p.text_faint);
        } else {
            painter.text(Pos2::new(c.x, c.y - 36.0), Align2::CENTER_CENTER, icons::INBOX, FontId::proportional(36.0), p.text_faint.gamma_multiply(0.6));
            painter.text(Pos2::new(c.x, c.y + 4.0), Align2::CENTER_CENTER, t("inbox.emptyTitle"), theme::strong_font(14.0), p.text);
            let hint = if inbox.tab == InboxTab::Mentions { t("inbox.emptyMentions") } else { t("inbox.empty") };
            let galley = painter.layout(hint.to_string(), FontId::proportional(12.0), p.text_faint, rect.width() - 48.0);
            let at = Pos2::new(c.x - galley.size().x / 2.0, c.y + 18.0);
            painter.galley(at, galley, p.text_faint);
        }
        return;
    }
    for item in &inbox.items {
        match row(app, ui, item) {
            RowAction::Open => *opened = Some(item.clone()),
            RowAction::Remove => {
                let _ = app.cmd_tx.send(Cmd::InboxRemove { id: item.id.clone() });
            }
            RowAction::None => {}
        }
    }
    if inbox.loading && inbox.loaded {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::hover());
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, t("common.loading"), FontId::proportional(12.0), p.text_faint);
    }
}

enum RowAction {
    None,
    Open,
    Remove,
}

/// What a row says (web `itemText`): its title line, the line under it, and the server.
pub fn text(item: &InboxItem) -> (String, String, Option<String>) {
    let d = &item.data;
    let someone = || t("notif.someone").to_string();
    let attachment = |preview: &Option<String>| preview.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| t("inbox.attachment").to_string());
    match item.kind.as_str() {
        "mention" | "reply" => {
            let key = if item.kind == "reply" {
                "inbox.reply"
            } else if d.everyone {
                "inbox.mentionEveryone"
            } else {
                "inbox.mention"
            };
            let name = d.author_name.clone().unwrap_or_else(someone);
            let channel = d.channel_name.clone().unwrap_or_else(|| t("notif.channel").to_string());
            (tf(key, &[("name", &name), ("channel", &channel)]), attachment(&d.preview), d.server_name.clone())
        }
        "reminder" => {
            let title = match &d.author_name {
                Some(name) => tf("inbox.reminderFrom", &[("name", name)]),
                None => t("notif.reminderTitle").to_string(),
            };
            (title, attachment(&d.preview), None)
        }
        "calendar" => {
            let key = match d.notice.as_deref().unwrap_or("added") {
                "invited" => "calendar.notice.invited",
                "canceled" => "calendar.notice.canceled",
                "tomorrow" => "calendar.notice.tomorrow",
                "soon" => "calendar.notice.soon",
                "accepted" => "calendar.notice.accepted",
                "refused" => "calendar.notice.refused",
                "back" => "calendar.notice.back",
                "declined" => "calendar.notice.declined",
                _ => "calendar.notice.added",
            };
            let title = d.title.clone().unwrap_or_default();
            let by = d.by.clone().unwrap_or_else(|| t("notif.aFriend").to_string());
            let when = d.starts_at.as_deref().and_then(dissonance_core::calendar::parse).map(super::calendar::when).unwrap_or_default();
            (tf(key, &[("name", &by), ("title", &title)]), format!("{title} · {when}"), d.server_name.clone())
        }
        // About a server's hosting plan (docs/hosting-plans.md): which notice, and the server.
        "billing" => {
            let (title, body) = match d.notice.as_deref().unwrap_or_default() {
                "payment_failed" => ("inbox.billing.paymentFailed", "inbox.billing.paymentFailedBody"),
                "trial_ending" => ("inbox.billing.trialEnding", "inbox.billing.trialEndingBody"),
                "supporter_ended" => ("inbox.billing.supporterEnded", "inbox.billing.supporterEndedBody"),
                "seats_kept" => ("inbox.billing.seatsKept", "inbox.billing.seatsKeptBody"),
                // One this app doesn't know yet reads as the plainest.
                _ => ("inbox.billing.backToFree", "inbox.billing.backToFreeBody"),
            };
            let server = d.server_name.clone().unwrap_or_else(|| t("notif.server").to_string());
            // Who pays or paid (supporters), and how many seats: only some notices name them.
            let name = d.name.clone().unwrap_or_else(|| t("billing.someone").to_string());
            let seats = d.seats.unwrap_or(0).to_string();
            let about = [("server", server.as_str()), ("name", name.as_str()), ("seats", seats.as_str())];
            (tf(title, &about), tf(body, &about), None)
        }
        kind => {
            let name = d.from_name.clone().unwrap_or_else(someone);
            let key = match kind {
                "friend_request" => "notif.friendRequestFrom",
                "friend_accepted" => "inbox.friendAccepted",
                _ => "notif.nudged",
            };
            (tf(key, &[("name", &name)]), String::new(), None)
        }
    }
}

fn kind_icon(kind: &str) -> &'static str {
    match kind {
        "mention" => icons::AT_SIGN,
        "reply" => icons::REPLY,
        "reminder" => icons::ALARM_CLOCK,
        "calendar" => icons::CALENDAR_DAYS,
        "billing" => icons::GAUGE,
        "friend_request" => icons::USER_PLUS,
        "friend_accepted" => icons::USER_CHECK,
        _ => icons::HAND,
    }
}

/// Web `Row`: the face (with the kind's icon on its corner) or the kind's icon, the title
/// (bold while unread) and when, the server, two lines of the message; an unread dot that
/// turns into × on hover.
fn row(app: &DissonanceApp, ui: &mut Ui, item: &InboxItem) -> RowAction {
    let p = theme::pal();
    let (title, body, place) = text(item);
    let w = ui.available_width();
    let text_left = 10.0 + AVATAR + 12.0;
    let text_w = w - text_left - 36.0;

    let when = dissonance_core::calendar::parse(&item.created_at).map(|at| crate::i18n::time_ago(&at)).unwrap_or_default();
    let when_g = ui.painter().layout_no_wrap(when, FontId::proportional(11.0), p.text_faint);
    let title_font = if item.read { FontId::proportional(14.0) } else { theme::strong_font(14.0) };
    let title_color = if item.read { p.text_muted } else { p.text };
    let title_g = crate::widgets::elided(ui, &title, title_font, title_color, text_w - when_g.size().x - 8.0);
    let place_g = place.map(|s| crate::widgets::elided(ui, &s, theme::strong_font(11.0), p.text_faint, text_w));
    let body_g = (!body.is_empty()).then(|| {
        let mut job = LayoutJob::single_section(body.clone(), TextFormat::simple(FontId::proportional(12.0), p.text_muted));
        job.wrap.max_width = text_w;
        job.wrap.max_rows = 2;
        job.wrap.break_anywhere = false;
        job.wrap.overflow_character = Some('…');
        ui.fonts(|f| f.layout_job(job))
    });

    let mut text_h = title_g.size().y;
    if let Some(g) = &place_g {
        text_h += g.size().y;
    }
    if let Some(g) = &body_g {
        text_h += 2.0 + g.size().y;
    }
    let h = 20.0 + text_h.max(AVATAR);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let x_rect = Rect::from_min_size(Pos2::new(rect.right() - 34.0, rect.top() + 8.0), Vec2::splat(28.0));
    let hovered = resp.hovered() || ui.rect_contains_pointer(x_rect) && ui.rect_contains_pointer(rect);
    let x_resp = hovered.then(|| ui.interact(x_rect, ui.id().with(("inbox_x", &item.id)), Sense::click()));

    let painter = ui.painter();
    if hovered {
        painter.rect_filled(rect, theme::cr(8), p.hover_bg);
    }

    // The face, or the kind's icon on the accent.
    let face_rect = Rect::from_min_size(Pos2::new(rect.left() + 10.0, rect.top() + 12.0), Vec2::splat(AVATAR));
    let icon = kind_icon(&item.kind);
    match item.face() {
        Some((name, url, seed)) => {
            Avatar::new(name, seed, AVATAR).url(super::media_url(app, url)).square().paint_at(ui, face_rect);
            let c = Pos2::new(face_rect.right() - 6.0, face_rect.bottom() - 6.0);
            painter.circle(c, 10.0, p.accent, Stroke::new(2.0_f32, p.surface));
            painter.text(c, Align2::CENTER_CENTER, icon, FontId::proportional(11.0), Color32::WHITE);
        }
        None => {
            painter.rect_filled(face_rect, theme::cr(10), p.accent.gamma_multiply(0.15));
            painter.text(face_rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(20.0), p.accent);
        }
    }

    // Title and when, the server, the message.
    let x = rect.left() + text_left;
    let mut y = rect.top() + 10.0;
    let title_h = title_g.size().y;
    painter.galley(Pos2::new(x, y), title_g, title_color);
    painter.galley(Pos2::new(x + text_w - when_g.size().x, y + (title_h - when_g.size().y) / 2.0 + 1.0), when_g, p.text_faint);
    y += title_h;
    if let Some(g) = place_g {
        let gh = g.size().y;
        painter.galley(Pos2::new(x, y), g, p.text_faint);
        y += gh;
    }
    if let Some(g) = body_g {
        painter.galley(Pos2::new(x, y + 2.0), g, p.text_muted);
    }

    match &x_resp {
        Some(x_resp) => {
            if x_resp.hovered() {
                painter.rect_filled(x_rect, theme::cr(6), p.surface);
            }
            let color = if x_resp.hovered() { p.text } else { p.text_faint };
            painter.text(x_rect.center(), Align2::CENTER_CENTER, icons::X, FontId::proportional(14.0), color);
        }
        None if !item.read => {
            painter.circle_filled(Pos2::new(rect.right() - 16.0, rect.top() + 20.0), 4.0, p.accent);
        }
        None => {}
    }

    if let Some(x_resp) = x_resp {
        let x_resp = x_resp.tip(t("inbox.remove")).on_hover_cursor(CursorIcon::PointingHand);
        if x_resp.clicked() {
            return RowAction::Remove;
        }
    }
    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        return RowAction::Open;
    }
    RowAction::None
}

/// The app's own update, on top of "Tudo" while there is one (the rail's green key does the same).
fn update_row(app: &DissonanceApp, ui: &mut Ui) -> bool {
    use crate::updater::Status;
    let (title, hint) = match app.updater.status() {
        Status::Ready { version, .. } => (tf("inbox.updateReady", &[("version", &version)]), t("inbox.restartHint")),
        Status::Available(r) => (tf("inbox.updateAvailable", &[("version", &r.version)]), t("inbox.updateHint")),
        _ => return false,
    };
    let p = theme::pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::click());
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, theme::cr(8), p.hover_bg);
    }
    let face = Rect::from_min_size(Pos2::new(rect.left() + 10.0, rect.top() + 12.0), Vec2::splat(AVATAR));
    painter.rect_filled(face, theme::cr(10), p.green);
    painter.text(face.center(), Align2::CENTER_CENTER, icons::DOWNLOAD, FontId::proportional(20.0), Color32::WHITE);
    let x = rect.left() + 10.0 + AVATAR + 12.0;
    let w = rect.right() - 36.0 - x;
    let title_g = crate::widgets::elided(ui, &title, theme::strong_font(14.0), p.text, w);
    let hint_g = crate::widgets::elided(ui, hint, FontId::proportional(12.0), p.text_muted, w);
    let th = title_g.size().y;
    painter.galley(Pos2::new(x, rect.top() + 12.0), title_g, p.text);
    painter.galley(Pos2::new(x, rect.top() + 14.0 + th), hint_g, p.text_muted);
    painter.circle_filled(Pos2::new(rect.right() - 16.0, rect.top() + 20.0), 4.0, p.green);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Goes where the item leads and marks it read (web `open`).
fn open(app: &mut DissonanceApp, item: &InboxItem) {
    if !item.read {
        let _ = app.cmd_tx.send(Cmd::InboxRead { ids: Some(vec![item.id.clone()]) });
    }
    let highlight = |app: &mut DissonanceApp, message_id: Option<String>| {
        if let Some(id) = message_id {
            app.highlight_msg = Some((id, Instant::now()));
            app.highlight_scroll_pending = true;
        }
    };
    app.call_view = false;
    match item.target() {
        Target::Channel { server_id, channel_id, message_id } => {
            super::calendar::close(app);
            // Straight to the channel (not `OpenSearchHit`, whose nested command is the big one).
            let _ = app.cmd_tx.send(Cmd::SelectServer { server_id, channel_id: Some(channel_id) });
            highlight(app, message_id);
        }
        Target::Thread { server_id, thread_id, message_id } => {
            super::calendar::close(app);
            // The core opens it beside its channel.
            let _ = app.cmd_tx.send(Cmd::OpenSearchHit { server_id, channel_id: thread_id });
            highlight(app, message_id);
        }
        Target::Dm { conversation_id, message_id } => {
            super::calendar::close(app);
            let _ = app.cmd_tx.send(Cmd::SelectDm { conversation_id });
            highlight(app, message_id);
        }
        Target::Calendar { event_id } => super::calendar::open(app, Some(event_id)),
        Target::Server { server_id } => {
            super::calendar::close(app);
            let _ = app.cmd_tx.send(Cmd::SelectServer { server_id, channel_id: None });
        }
        Target::FriendRequests => {
            super::calendar::close(app);
            app.friends_tab = FriendsTab::Pending;
            let _ = app.cmd_tx.send(Cmd::SelectHome);
        }
        Target::Home => {
            super::calendar::close(app);
            let _ = app.cmd_tx.send(Cmd::SelectHome);
        }
    }
}
