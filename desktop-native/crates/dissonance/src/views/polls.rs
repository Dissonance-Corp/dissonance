//! Polls: the card (in messages and polls channels), the polls channel
//! view, the create dialog and the details dialog.

use crate::widgets::Tip as _;
use crate::app::{DissonanceApp, PollDraft, PollFilter};
use crate::widgets::{self, Avatar, IconButton, Tone};
use crate::i18n::{t, tf, tn};
use crate::{icons, theme};
use dissonance_core::models::{Channel, Poll};
use dissonance_core::Cmd;
use egui::{Align, Align2, Color32, Context, FontId, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn status_pill(ui: &mut Ui, closed: bool) {
    let p = theme::pal();
    let (text, color) = if closed { (t("poll.closed"), p.text_faint) } else { (t("poll.open"), p.green) };
    Frame::NONE.fill(color.gamma_multiply(0.18)).corner_radius(crate::theme::cr(8)).inner_margin(Margin::symmetric(8, 2)).show(ui, |ui| {
        ui.label(RichText::new(text).font(theme::strong_font(10.0)).color(color));
    });
}

/// What an option says about time: none, a moment, or the moment the poll scheduled.
#[derive(Clone, Copy, PartialEq)]
enum Moment {
    None,
    Some,
    Won,
}

fn moment_of(poll: &dissonance_core::models::Poll, o: &dissonance_core::models::PollOption) -> Moment {
    match (&o.starts_at, &poll.event) {
        (None, _) => Moment::None,
        (Some(_), Some(e)) if e.option_id.as_deref() == Some(o.id.as_str()) => Moment::Won,
        _ => Moment::Some,
    }
}

/// One option row with its share bar; true when clicked.
#[allow(clippy::too_many_arguments)]
fn option_row(ui: &mut Ui, text: &str, moment: Moment, votes: usize, total: usize, voted: bool, suggestion: bool, enabled: bool, big: bool) -> bool {
    let p = theme::pal();
    let pct = if total == 0 { 0.0 } else { votes as f32 / total as f32 };
    let resp = Frame::NONE
        .fill(if voted { p.accent.gamma_multiply(0.12) } else { p.main_bg })
        .stroke(Stroke::new(1.0_f32, if voted { p.accent.gamma_multiply(0.6) } else { p.border.gamma_multiply(0.4) }))
        .corner_radius(crate::theme::cr(12))
        .inner_margin(Margin::same(if big { 12 } else { 10 }))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (c, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                if voted {
                    ui.painter().circle_filled(c.center(), 7.0, p.accent);
                    ui.painter().text(c.center(), Align2::CENTER_CENTER, icons::CHECK, FontId::proportional(10.0), Color32::WHITE);
                } else {
                    ui.painter().circle_stroke(c.center(), 7.0, Stroke::new(1.5_f32, p.text_faint));
                }
                // A moment: it can go into calendars (green on the one that did).
                match moment {
                    Moment::Some => {
                        ui.label(RichText::new(icons::CALENDAR_CLOCK).size(13.0).color(p.text_faint)).tip(t("poll.moment"));
                    }
                    Moment::Won => {
                        ui.label(RichText::new(icons::CALENDAR_CHECK).size(13.0).color(p.green)).tip(t("poll.momentWon"));
                    }
                    Moment::None => {}
                }
                ui.label(RichText::new(text).size(if big { 14.0 } else { 13.0 }).color(p.text));
                if suggestion {
                    Frame::NONE.fill(p.input_bg).corner_radius(crate::theme::cr(4)).inner_margin(Margin::symmetric(6, 1)).show(ui, |ui| {
                        ui.label(RichText::new(t("poll.suggestionTag")).size(10.0).color(p.text_muted));
                    });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let count = tn("poll.votes", votes as i64, &[]);
                    let s = if big { format!("{count} ({:.0}%)", pct * 100.0) } else { count };
                    ui.label(RichText::new(s).size(11.0).color(p.text_faint));
                });
            });
            ui.add_space(6.0);
            let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), if big { 8.0 } else { 6.0 }), Sense::hover());
            ui.painter().rect_filled(bar, crate::theme::cr(3), p.panel_bg);
            let fill = bar.with_max_x(bar.left() + bar.width() * pct);
            if pct > 0.0 {
                ui.painter().rect_filled(fill, crate::theme::cr(3), p.accent);
            }
        })
        .response;
    let resp = resp.interact(if enabled { Sense::click() } else { Sense::hover() });
    let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
    enabled && resp.clicked()
}

/// A date poll that ended: what it scheduled ("Marcado: sáb. 21/11 · 20:00"), with a key to
/// the calendar (web `PollEventBanner`).
fn event_banner(app: &mut DissonanceApp, ui: &mut Ui, e: &dissonance_core::models::PollEvent) {
    let p = theme::pal();
    let when = dissonance_core::calendar::parse(&e.starts_at).map(crate::views::calendar::when).unwrap_or_default();
    Frame::NONE
        .fill(p.green.gamma_multiply(0.1))
        .stroke(Stroke::new(1.0_f32, p.green.gamma_multiply(0.3)))
        .corner_radius(crate::theme::cr(12))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(icons::CALENDAR_CHECK).size(16.0).color(p.green));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(RichText::new(tf("poll.scheduled", &[("when", &when)])).font(theme::strong_font(12.0)).color(p.text));
                    ui.label(RichText::new(t("poll.scheduledHint")).size(11.0).color(p.text_faint));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let b = egui::Button::new(RichText::new(format!("{}  {}", t("poll.seeInCalendar"), icons::CHEVRON_RIGHT)).font(theme::strong_font(12.0)).color(p.green)).frame(false);
                    if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        app.poll_open = None;
                        crate::views::calendar::open(app, Some(e.id.clone()));
                    }
                });
            });
        });
}

/// The card, as a chat message or a polls-channel entry. Clicking the
/// body opens the details; clicking an option votes.
pub fn card(app: &mut DissonanceApp, ui: &mut Ui, poll_id: &str, fallback_title: &str) {
    let p = theme::pal();
    let Some(poll) = app.store.poll(poll_id) else {
        if app.polls_failed.contains(poll_id) {
            let resp = Frame::NONE
                .fill(p.panel_bg)
                .corner_radius(crate::theme::cr(16))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_max_width(512.0);
                    ui.label(RichText::new(tf("poll.unavailableTitle", &[("title", &fallback_title)])).color(p.text_muted));
                    ui.label(theme::faint(t("poll.retryHint")));
                })
                .response
                .interact(Sense::click());
            if resp.clicked() {
                app.polls_failed.remove(poll_id);
                app.polls_requested.remove(poll_id);
            }
            return;
        }
        if app.polls_requested.insert(poll_id.to_string()) {
            let _ = app.cmd_tx.send(Cmd::LoadPoll { poll_id: poll_id.to_string() });
        }
        Frame::NONE.fill(p.panel_bg).corner_radius(crate::theme::cr(16)).inner_margin(Margin::same(16)).show(ui, |ui| {
            ui.set_max_width(512.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(tf("poll.titled", &[("title", &fallback_title)])).color(p.text_muted));
            });
        });
        return;
    };
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    let closed = poll.is_closed_at(&now_rfc3339());
    let total = poll.total_votes();
    let mut open_details = false;
    let mut vote: Option<String> = None;
    Frame::NONE
        .fill(p.panel_bg)
        .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.6)))
        .corner_radius(crate::theme::cr(16))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width().min(512.0));
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                ui.painter().rect_filled(r, crate::theme::cr(8), p.accent.gamma_multiply(0.2));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::CHART_COLUMN, FontId::proportional(18.0), p.accent);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let title_resp = crate::widgets::cut_label(ui, egui::Label::new(RichText::new(&poll.title).font(theme::strong_font(15.0)).color(p.text)).truncate().sense(Sense::click()));
                    if title_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        open_details = true;
                    }
                    ui.label(theme::faint(format!("{} · {}", tf("poll.by", &[("name", &poll.author_name)]), tn("poll.votes", poll.voters() as i64, &[]))));
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| status_pill(ui, closed));
            });
            ui.add_space(10.0);
            for o in poll.options.iter().take(4) {
                let voted = o.votes.iter().any(|v| v == &me);
                if option_row(ui, &o.text, moment_of(&poll, o), o.votes.len(), total, voted, o.is_community_suggestion, !closed, false) {
                    vote = Some(o.id.clone());
                }
                ui.add_space(6.0);
            }
            if poll.options.len() > 4 {
                ui.add_space(0.0); // web: the first four only, the rest in the details
            }
            if let Some(e) = &poll.event {
                event_banner(app, ui, e);
                ui.add_space(10.0);
            }
            ui.add_space(4.0);
            widgets::hline(ui);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if poll.allow_comments {
                    let n = poll.comments.len();
                    let label = if n == 0 { t("poll.discussion").to_string() } else { tn("poll.comments", n as i64, &[]) };
                    if ui.add(egui::Button::new(RichText::new(format!("{}  {label}", icons::MESSAGE_SQUARE)).size(12.0)).fill(p.surface).corner_radius(crate::theme::cr(6))).clicked() {
                        open_details = true;
                    }
                } else {
                    ui.label(RichText::new(t("poll.commentsOff")).size(11.0).color(p.text_faint));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let b = ui.add(egui::Button::new(RichText::new(format!("{}  {}", t("poll.openPoll"), icons::CHEVRON_RIGHT)).font(theme::strong_font(12.0)).color(p.accent)).frame(false));
                    if b.clicked() {
                        open_details = true;
                    }
                });
            });
        });
    if let Some(option_id) = vote {
        let _ = app.cmd_tx.send(Cmd::VotePoll { poll_id: poll.id.clone(), option_id });
    }
    if open_details {
        app.poll_open = Some(poll.id.clone());
    }
}

/// A channel of type "polls": filter pills + cards.
pub fn channel_view(app: &mut DissonanceApp, ui: &mut Ui, channel: &Channel) {
    let p = theme::pal();
    if app.polls_loaded_for.as_deref() != Some(channel.id.as_str()) {
        app.polls_loaded_for = Some(channel.id.clone());
        let _ = app.cmd_tx.send(Cmd::LoadPolls { channel_id: channel.id.clone() });
    }
    egui::TopBottomPanel::top("polls_header")
        .exact_height(48.0)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(p.column).inner_margin(Margin::symmetric(16, 0)))
        .show_inside(ui, |ui| {
            // Full width: max_rect stops at the frame's margin.
            let r = ui.max_rect().expand2(egui::Vec2::new(16.0, 0.0));
            ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0_f32, p.line));
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new(icons::CHART_COLUMN).size(20.0).color(p.accent));
                ui.label(RichText::new(&channel.name).font(theme::strong_font(14.0)).color(p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let b = egui::Button::new(RichText::new(format!("{}  {}", icons::PLUS, t("poll.new"))).font(theme::strong_font(12.0)).color(p.accent_text))
                        .fill(p.accent)
                        .corner_radius(crate::theme::cr(8))
                        .min_size(Vec2::new(0.0, 30.0));
                    if ui.add(b).clicked() {
                        app.poll_create = Some(PollDraft::new("channel", &channel.id, false));
                    }
                });
            });
        });
    egui::CentralPanel::default().frame(Frame::NONE).show_inside(ui, |ui| {
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            Frame::NONE.inner_margin(Margin { left: 16, right: 16, top: 12, bottom: 16 }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (f, label) in [(PollFilter::Open, t("poll.filter.open")), (PollFilter::Closed, t("poll.filter.closed")), (PollFilter::All, t("poll.filter.all"))] {
                        let active = app.poll_filter == f;
                        let b = egui::Button::new(RichText::new(label).font(theme::strong_font(12.0)).color(if active { p.text } else { p.text_faint }))
                            .fill(if active { p.input_bg } else { Color32::TRANSPARENT })
                            .corner_radius(crate::theme::cr(12));
                        if ui.add(b).clicked() {
                            app.poll_filter = f;
                        }
                    }
                });
                ui.add_space(12.0);
                let now = now_rfc3339();
                let polls: Vec<Poll> = app
                    .store
                    .channel_polls(&channel.id)
                    .into_iter()
                    .filter(|poll| match app.poll_filter {
                        PollFilter::Open => !poll.is_closed_at(&now),
                        PollFilter::Closed => poll.is_closed_at(&now),
                        PollFilter::All => true,
                    })
                    .collect();
                if polls.is_empty() {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        let text = match app.poll_filter {
                            PollFilter::Open => t("poll.empty.open"),
                            PollFilter::Closed => t("poll.empty.closed"),
                            PollFilter::All => t("poll.empty.all"),
                        };
                        ui.label(theme::muted(text));
                        if app.poll_filter == PollFilter::All
                            && ui.add(egui::Button::new(RichText::new(t("poll.createFirst")).color(p.accent)).frame(false)).clicked()
                        {
                            app.poll_create = Some(PollDraft::new("channel", &channel.id, false));
                        }
                    });
                }
                for poll in &polls {
                    card(app, ui, &poll.id, &poll.title);
                    ui.add_space(12.0);
                }
            });
        });
    });
}

// ---------------------------------------------------------------------------
// Create dialog
// ---------------------------------------------------------------------------

/// Quick options ("Today at 19:00"…), in the app's language.
/// The quick moments under the options: real ones (today, tomorrow, the coming Saturday and
/// Sunday), still ahead. (label, moment)
pub(crate) fn preset_options() -> Vec<(String, chrono::NaiveDateTime)> {
    let now = chrono::Local::now().naive_local();
    [
        ("poll.today", day_at(0, 19), "19:00"),
        ("poll.tomorrow", day_at(1, 20), "20:00"),
        ("poll.saturday", next_weekday(6, 18), "18:00"),
        ("poll.saturday", next_weekday(6, 20), "20:00"),
        ("poll.sunday", next_weekday(0, 16), "16:00"),
    ]
    .into_iter()
    .filter(|(_, at, _)| *at > now)
    .map(|(day, at, time)| (tf("poll.at", &[("date", t(day)), ("time", time)]), at))
    .collect()
}

/// Today (or `days` later) at `hour`:00, here.
fn day_at(days: i64, hour: u32) -> chrono::NaiveDateTime {
    let day = chrono::Local::now().date_naive() + chrono::Duration::days(days);
    day.and_hms_opt(hour, 0, 0).unwrap_or_default()
}

/// The coming `weekday` (0 = Sunday) at `hour`:00: today if it's still ahead.
fn next_weekday(weekday: u32, hour: u32) -> chrono::NaiveDateTime {
    use chrono::Datelike;
    let now = chrono::Local::now().naive_local();
    let ahead = (weekday + 7 - now.weekday().num_days_from_sunday()) % 7;
    let at = (now.date() + chrono::Duration::days(ahead as i64)).and_hms_opt(hour, 0, 0).unwrap_or_default();
    if at <= now { at + chrono::Duration::days(7) } else { at }
}

/// An option for a moment: the text reads it ("Sábado, 21/11 às 18:00").
pub(crate) fn moment_choice(at: chrono::NaiveDateTime) -> crate::app::PollChoice {
    crate::app::PollChoice { text: option_text(&at), at: Some(at) }
}

/// The usual weekend for a new poll: the coming Saturday at 18:00 and 20:00, and the Sunday after it at 16:00.
pub(crate) fn weekend_options() -> Vec<crate::app::PollChoice> {
    let saturday = next_weekday(6, 18);
    let sunday = (saturday.date() + chrono::Duration::days(1)).and_hms_opt(16, 0, 0).unwrap_or_default();
    vec![moment_choice(saturday), moment_choice(next_weekday(6, 20)), moment_choice(sunday)]
}

/// The first moment among the options (with a text), if any.
fn first_moment(d: &PollDraft) -> Option<chrono::NaiveDateTime> {
    d.options.iter().filter(|o| !o.text.trim().is_empty()).filter_map(|o| o.at).min()
}

/// A date poll closes an hour before its first moment (not sooner than in 10 minutes), or the
/// winner would already be over when it ends.
fn close_before(first: chrono::NaiveDateTime) -> chrono::NaiveDateTime {
    let soonest = chrono::Local::now().naive_local() + chrono::Duration::minutes(10);
    (first - chrono::Duration::hours(1)).max(soonest)
}

/// The end follows the first date while it wasn't chosen by hand.
fn follow_first_moment(d: &mut PollDraft) {
    if d.expires_touched {
        return;
    }
    if let (Some(first), Some(end)) = (first_moment(d), end_of(d)) {
        if end.naive_local() >= first {
            d.expires_custom = Some(close_before(first));
        }
    }
}

/// The web modal is `max-w-lg` (512 px) with 24 px padding.
pub(crate) const DIALOG_CONTENT_W: f32 = 464.0;

/// Uppercase label over a group (web: 12 px bold, `#B5BAC3`).
pub(crate) fn section(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(theme::strong_font(12.0)).color(theme::text_muted()));
    ui.add_space(6.0);
}

/// Space between groups (the web form's `space-y-5`, a little tighter so
/// the dialog fits an 800 px window without scrolling).
pub(crate) fn gap(ui: &mut Ui) {
    ui.add_space(16.0);
}

/// Full-width line with room around it (the web's `border-t …/40`).
pub(crate) fn rule(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0_f32, theme::pal().border.gamma_multiply(0.4)));
}

pub(crate) fn input(ui: &mut Ui, value: &mut String, hint: &str) -> egui::Response {
    let p = theme::pal();
    let mut resp = None;
    let frame = Frame::NONE
        .fill(p.input_bg)
        .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.7)))
        .corner_radius(crate::theme::cr(12))
        .inner_margin(Margin::symmetric(16, 9))
        .show(ui, |ui| {
            resp = Some(ui.add(
                egui::TextEdit::singleline(value)
                    .frame(false)
                    .hint_text(RichText::new(hint).color(p.text_faint))
                    .desired_width(f32::INFINITY),
            ));
        });
    let resp = resp.expect("input added");
    if resp.has_focus() {
        ui.painter().rect_stroke(frame.response.rect, crate::theme::cr(12), Stroke::new(1.0_f32, p.accent), egui::StrokeKind::Inside);
    }
    resp
}

fn check_row(ui: &mut Ui, label: &str, on: &mut bool) {
    let p = theme::pal();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let (c, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
        if *on {
            ui.painter().circle_filled(c.center(), 10.0, p.accent);
            ui.painter().text(c.center(), Align2::CENTER_CENTER, icons::CHECK, FontId::proportional(12.0), Color32::WHITE);
        } else {
            ui.painter().circle_filled(c.center(), 10.0, p.input_bg);
            ui.painter().circle_stroke(c.center(), 9.5, Stroke::new(1.0_f32, p.border));
        }
        let l = ui.add(egui::Label::new(RichText::new(label).size(12.0).color(p.text)).sense(Sense::click()));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() || l.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *on = !*on;
        }
    });
    ui.add_space(2.0);
}

/// Small rounded pill (suggestions, deadlines).
fn chip(ui: &mut Ui, text: &str, active: bool) -> egui::Response {
    let p = theme::pal();
    ui.add(
        egui::Button::new(RichText::new(text).size(11.0).color(if active { p.accent_text } else { p.text_muted }))
            .fill(if active { p.accent } else { p.input_bg })
            .stroke(Stroke::new(1.0_f32, if active { p.accent } else { p.border }))
            .corner_radius(crate::theme::cr(255)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// "+ Add option": dashed outline, centered label.
fn add_option_button(ui: &mut Ui) -> egui::Response {
    let p = theme::pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
    let hot = resp.hovered();
    let painter = ui.painter();
    painter.rect_filled(rect, crate::theme::cr(12), if hot { p.input_bg } else { p.input_bg.gamma_multiply(0.6) });
    let border = Stroke::new(1.0_f32, if hot { p.accent } else { p.border });
    painter.extend(egui::Shape::dashed_line(&rounded_outline(rect.shrink(0.5), 12.0), border, 5.0, 4.0));
    let galley = painter.layout_no_wrap(format!("{}  {}", icons::PLUS, t("poll.addOption")), theme::strong_font(12.0), if hot { p.text } else { p.text_muted });
    painter.galley(rect.center() - galley.size() / 2.0, galley, p.text);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The outline of a rounded rectangle as a closed polyline (for dashing).
fn rounded_outline(r: egui::Rect, radius: f32) -> Vec<egui::Pos2> {
    use std::f32::consts::FRAC_PI_2;
    let rad = radius.min(r.width() / 2.0).min(r.height() / 2.0);
    // Corner centers, clockwise from top-left, with each arc's start angle.
    let corners = [
        (egui::pos2(r.left() + rad, r.top() + rad), 2.0 * FRAC_PI_2),
        (egui::pos2(r.right() - rad, r.top() + rad), 3.0 * FRAC_PI_2),
        (egui::pos2(r.right() - rad, r.bottom() - rad), 0.0),
        (egui::pos2(r.left() + rad, r.bottom() - rad), FRAC_PI_2),
    ];
    let mut points = Vec::with_capacity(4 * 9 + 1);
    for (c, start) in corners {
        for i in 0..=8 {
            let a = start + FRAC_PI_2 * i as f32 / 8.0;
            points.push(c + rad * egui::vec2(a.cos(), a.sin()));
        }
    }
    points.push(points[0]);
    points
}

/// What's missing before the poll can be created, in the web's words.
fn draft_problem(d: &PollDraft) -> Option<&'static str> {
    if d.title.trim().is_empty() {
        Some(t("poll.needTitle"))
    } else if d.options.iter().filter(|o| !o.text.trim().is_empty()).count() < 2 {
        Some(t("poll.needOptions"))
    } else {
        None
    }
}

pub fn create_dialog(app: &mut DissonanceApp, ctx: &Context) {
    let Some(mut d) = app.poll_create.clone() else { return };
    let p = theme::pal();
    let mut close = false;
    let m = egui::Modal::new(egui::Id::new("poll_create"))
        .frame(Frame::NONE.fill(p.main_bg).corner_radius(crate::theme::cr(16)).stroke(Stroke::new(1.0_f32, p.border)).inner_margin(Margin::same(24)))
        .show(ctx, |ui| {
            ui.set_width(DIALOG_CONTENT_W);
            ui.set_max_height(ctx.screen_rect().height() * 0.9 - 48.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (r, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                ui.painter().rect_filled(r, crate::theme::cr(8), p.accent.gamma_multiply(0.2));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::CHART_COLUMN, FontId::proportional(18.0), p.accent);
                ui.label(RichText::new(t("poll.new")).font(theme::strong_font(18.0)).color(p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(IconButton::new(icons::X, t("common.close")).size(30.0, 18.0)).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(12.0);
            rule(ui);
            ui.add_space(14.0);
            ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                if let Some(e) = &d.error {
                    Frame::NONE
                        .fill(p.red.gamma_multiply(0.1))
                        .stroke(Stroke::new(1.0_f32, p.red.gamma_multiply(0.3)))
                        .corner_radius(crate::theme::cr(12))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(format!("{}  {e}", icons::CIRCLE_ALERT)).size(12.0).strong().color(p.red));
                        });
                    gap(ui);
                }

                section(ui, t("poll.titleLabel"));
                let title = input(ui, &mut d.title, &tf("poll.titlePlaceholder", &[("example", t("poll.sampleTitle"))]));
                // Focus the title once, when the dialog opens (web: autoFocus).
                if !d.title_focused {
                    title.request_focus();
                    d.title_focused = true;
                }
                gap(ui);

                ui.horizontal(|ui| {
                    section(ui, t("poll.optionsLabel"));
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        ui.label(RichText::new(t("poll.optionsHintShort")).size(11.0).color(p.text_faint));
                    });
                });
                follow_first_moment(&mut d);
                let mut remove: Option<usize> = None;
                let removable = d.options.len() > 2;
                for i in 0..d.options.len() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let at = d.options[i].at;
                        let clock = clock_key(ui, at);
                        if clock.clicked() {
                            use chrono::TimeZone;
                            let start = at.and_then(|a| chrono::Local.from_local_datetime(&a).earliest());
                            app.poll_picker = Some(Picker::new(PickTarget::Option(i), start, clock.rect.left_bottom()));
                        }
                        ui.scope(|ui| {
                            ui.set_max_width(ui.available_width() - if removable { 40.0 } else { 0.0 });
                            // Rewording keeps the moment: only the clock changes it.
                            input(ui, &mut d.options[i].text, &tf("poll.optionPlaceholder", &[("n", &(i + 1).to_string()), ("example", &tf("poll.at", &[("date", t("poll.saturday")), ("time", "18:00")]))]));
                        });
                        if removable && ui.add(IconButton::new(icons::X, t("poll.removeOption")).size(32.0, 15.0)).clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    d.options.remove(i);
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                    for (label, at) in preset_options() {
                        if chip(ui, &format!("+ {label}"), false).clicked() {
                            // Fills the first empty option, else appends.
                            let choice = moment_choice(at);
                            match d.options.iter().position(|o| o.text.trim().is_empty()) {
                                Some(i) => d.options[i] = choice,
                                None if d.options.len() < 10 => d.options.push(choice),
                                None => {}
                            }
                        }
                    }
                });
                // What the dates are for.
                if first_moment(&d).is_some() {
                    ui.add_space(8.0);
                    Frame::NONE.fill(p.accent.gamma_multiply(0.1)).corner_radius(crate::theme::cr(12)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.label(RichText::new(icons::CALENDAR_CHECK).size(14.0).color(p.accent));
                            ui.label(RichText::new(t("poll.calendarHint")).size(11.0).color(p.text_muted));
                        });
                    });
                }
                if d.options.len() < 10 {
                    ui.add_space(8.0);
                    if add_option_button(ui).clicked() {
                        d.options.push(Default::default());
                    }
                }
                ui.add_space(12.0);
                rule(ui);
                ui.add_space(12.0);

                section(ui, t("poll.settings"));
                check_row(ui, t("poll.allowSuggestions"), &mut d.allow_suggestions);
                check_row(ui, t("poll.multiple"), &mut d.multiple_choice);
                check_row(ui, t("poll.allowComments"), &mut d.allow_comments);
                ui.add_space(6.0);
                ui.label(RichText::new(t("poll.closeIn")).size(12.0).strong().color(p.text_faint));
                ui.add_space(6.0);
                let field = end_field(ui, end_of(&d));
                if field.clicked() {
                    app.poll_picker = Some(Picker::new(PickTarget::End, end_of(&d), field.rect.left_bottom()));
                }
                // Closing after the first date: the winner would be over already.
                if let (Some(first), Some(end)) = (first_moment(&d), end_of(&d)) {
                    if end.naive_local() >= first {
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let when = crate::views::calendar::when_local(&first);
                            ui.label(RichText::new(format!("{}  {}", icons::CIRCLE_ALERT, tf("poll.closesAfterFirst", &[("when", &when)]))).size(11.0).color(p.yellow));
                            if ui.link(RichText::new(t("poll.closeBeforeFirst")).size(11.0).strong().color(p.yellow)).clicked() {
                                d.expires_custom = Some(close_before(first));
                                d.expires_touched = true;
                            }
                        });
                    }
                }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                    for (label, hours) in [
                        (t("poll.noDeadline").to_string(), None),
                        (tn("poll.hours", 24, &[]), Some(24)),
                        (tn("poll.days", 3, &[]), Some(72)),
                        (tn("poll.days", 7, &[]), Some(168)),
                        (tn("poll.days", 14, &[]), Some(336)),
                        (tn("poll.months", 1, &[]), Some(720)),
                    ] {
                        if chip(ui, &label, d.expires_custom.is_none() && d.expires_hours == hours).clicked() {
                            d.expires_hours = hours;
                            d.expires_custom = None;
                            d.expires_touched = true;
                        }
                    }
                });
                ui.add_space(20.0);

                // Always clickable, like the web: a click on an incomplete
                // draft says what's missing instead of doing nothing.
                let label = t(if d.busy { "poll.creating" } else { "chat.createPoll" });
                let b = egui::Button::new(RichText::new(label).font(theme::strong_font(14.0)).color(p.accent_text))
                    .fill(p.accent)
                    .corner_radius(crate::theme::cr(255))
                    .min_size(Vec2::new(ui.available_width(), 44.0));
                let w = ui.available_width();
                let clicked = ui
                    .with_layout(Layout::top_down(Align::Center), |ui| {
                        ui.set_width(w);
                        ui.add_enabled(!d.busy, b).on_hover_cursor(egui::CursorIcon::PointingHand)
                    })
                    .inner
                    .clicked();
                if clicked {
                    match draft_problem(&d) {
                        Some(problem) => d.error = Some(problem.to_string()),
                        None => {
                            d.busy = true;
                            d.error = None;
                            let expires_at = end_of(&d).map(|at| at.with_timezone(&chrono::Utc).to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
                            let _ = app.cmd_tx.send(Cmd::CreatePoll {
                                scope: d.scope.clone(),
                                channel_id: d.channel_id.clone(),
                                title: d.title.trim().to_string(),
                                options: d
                                    .options
                                    .iter()
                                    .filter(|o| !o.text.trim().is_empty())
                                    .map(|o| {
                                        use chrono::TimeZone;
                                        let at = o.at.and_then(|a| chrono::Local.from_local_datetime(&a).earliest()).map(|a| a.with_timezone(&chrono::Utc).to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
                                        (o.text.trim().to_string(), at)
                                    })
                                    .collect(),
                                allow_suggestions: d.allow_suggestions,
                                multiple_choice: d.multiple_choice,
                                allow_comments: d.allow_comments,
                                expires_at,
                                announce: d.announce,
                            });
                        }
                    }
                }
            });
        });
    if let Some(mut picker) = app.poll_picker.take() {
        let (keep, picked) = picker_popup(ctx, &mut picker);
        if let Some(at) = picked {
            match picker.target {
                PickTarget::End => {
                    d.expires_custom = Some(at);
                    d.expires_touched = true;
                }
                // Web `formatDatetimeToText`: "Saturday, 31/10 at 18:00", and the moment itself.
                PickTarget::Event => {}
                PickTarget::Option(i) => {
                    if let Some(opt) = d.options.get_mut(i) {
                        *opt = moment_choice(at);
                    }
                }
            }
        }
        if keep {
            app.poll_picker = Some(picker);
        }
    }
    if close || m.should_close() {
        app.poll_create = None;
        app.poll_picker = None;
    } else if app.poll_create.is_some() {
        app.poll_create = Some(d);
    }
}

/// When voting closes: a picked date, else now plus the preset.
fn end_of(d: &PollDraft) -> Option<chrono::DateTime<chrono::Local>> {
    use chrono::TimeZone;
    match d.expires_custom {
        Some(at) => chrono::Local.from_local_datetime(&at).earliest(),
        None => d.expires_hours.map(|h| chrono::Local::now() + chrono::Duration::hours(h as i64)),
    }
}

/// "Sábado, 31/10 às 18:00" (web `formatDatetimeToText`).
fn option_text(at: &chrono::NaiveDateTime) -> String {
    use crate::i18n::{date, DateStyle};
    use chrono::TimeZone;
    let Some(local) = chrono::Local.from_local_datetime(at).earliest() else { return String::new() };
    let weekday = date(&local, DateStyle::Weekday);
    let mut chars = weekday.chars();
    let weekday: String = chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default();
    let day = date(&local, DateStyle::DayMonthNumeric);
    tf("poll.at", &[("date", &format!("{weekday}, {day}")), ("time", &local.format("%H:%M").to_string())])
}

/// What the picker fills: the end of the vote, an option's text, or (the calendar's form)
/// when a new event starts.
#[derive(Clone, Copy, PartialEq)]
pub enum PickTarget {
    End,
    Option(usize),
    Event,
}

/// The date-and-time picker (the browser's `datetime-local` on the web):
/// a month of days and the hour and minute.
#[derive(Clone)]
pub struct Picker {
    pub target: PickTarget,
    /// First day of the month on show.
    month: chrono::NaiveDate,
    at: chrono::NaiveDateTime,
    anchor: egui::Pos2,
}

impl Picker {
    pub fn new(target: PickTarget, start: Option<chrono::DateTime<chrono::Local>>, anchor: egui::Pos2) -> Self {
        use chrono::{Datelike, Timelike};
        let at = start.map(|s| s.naive_local()).unwrap_or_else(|| {
            // A round hour ahead.
            let now = chrono::Local::now().naive_local() + chrono::Duration::hours(1);
            now.with_minute(0).and_then(|n| n.with_second(0)).unwrap_or(now)
        });
        let month = at.date().with_day(1).unwrap_or(at.date());
        Self { target, month, at, anchor }
    }
}

/// The picker under its key. Returns (still open, the date-time when one
/// was picked this frame).
pub(crate) fn picker_popup(ctx: &egui::Context, pk: &mut Picker) -> (bool, Option<chrono::NaiveDateTime>) {
    use chrono::{Datelike, Duration, NaiveDate, Timelike};
    use crate::i18n::{date, DateStyle};
    let p = theme::pal();
    let mut picked = None;
    let mut done = false;
    let local = |d: NaiveDate| {
        use chrono::TimeZone;
        chrono::Local.from_local_datetime(&d.and_hms_opt(12, 0, 0).unwrap_or_default()).earliest()
    };
    let area = egui::Area::new(egui::Id::new("poll_picker"))
        .order(egui::Order::Foreground)
        .fixed_pos(pk.anchor + Vec2::new(0.0, 6.0))
        .constrain(true)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(p.column)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(crate::theme::cr(12))
                .inner_margin(Margin::same(12))
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    const CELL: f32 = 34.0;
                    ui.set_width(CELL * 7.0);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    // Month and its arrows.
                    ui.horizontal(|ui| {
                        let title = local(pk.month).map(|d| date(&d, DateStyle::MonthYear)).unwrap_or_default();
                        ui.label(RichText::new(title).font(theme::strong_font(13.0)).color(p.text));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if ui.add(IconButton::new(icons::CHEVRON_RIGHT, "").size(26.0, 15.0)).clicked() {
                                pk.month = (pk.month + Duration::days(32)).with_day(1).unwrap_or(pk.month);
                            }
                            if ui.add(IconButton::new(icons::CHEVRON_LEFT, "").size(26.0, 15.0)).clicked() {
                                pk.month = (pk.month - Duration::days(1)).with_day(1).unwrap_or(pk.month);
                            }
                        });
                    });
                    ui.add_space(8.0);
                    // Weekdays (Sunday first) in the app's language.
                    ui.horizontal(|ui| {
                        for i in 0..7 {
                            let day = NaiveDate::from_ymd_opt(2023, 1, 1).unwrap_or_default() + Duration::days(i);
                            let name = local(day).map(|d| date(&d, DateStyle::WeekdayShort)).unwrap_or_default();
                            let (r, _) = ui.allocate_exact_size(Vec2::new(CELL, 20.0), Sense::hover());
                            let name: String = name.trim_end_matches('.').chars().take(3).collect();
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, name, FontId::proportional(11.0), p.text_faint);
                        }
                    });
                    // Six weeks from the Sunday on or before the 1st.
                    let first = pk.month - Duration::days(pk.month.weekday().num_days_from_sunday() as i64);
                    let today = chrono::Local::now().date_naive();
                    for week in 0..6 {
                        ui.horizontal(|ui| {
                            for dow in 0..7 {
                                let day = first + Duration::days(week * 7 + dow);
                                let (r, resp) = ui.allocate_exact_size(Vec2::splat(CELL), Sense::click());
                                let chosen = day == pk.at.date();
                                let inside = day.month() == pk.month.month();
                                let cell = r.shrink(2.0);
                                if chosen {
                                    ui.painter().rect_filled(cell, crate::theme::cr(8), p.accent);
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(cell, crate::theme::cr(8), p.hover_bg);
                                }
                                if day == today && !chosen {
                                    ui.painter().rect_stroke(cell, crate::theme::cr(8), Stroke::new(1.0_f32, p.accent), egui::StrokeKind::Inside);
                                }
                                let color = if chosen { p.accent_text } else if inside { p.text } else { p.text_faint.gamma_multiply(0.6) };
                                ui.painter().text(r.center(), Align2::CENTER_CENTER, day.day().to_string(), FontId::proportional(12.0), color);
                                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    pk.at = day.and_time(pk.at.time());
                                    if !inside {
                                        pk.month = day.with_day(1).unwrap_or(day);
                                    }
                                    picked = Some(pk.at);
                                }
                            }
                        });
                    }
                    ui.add_space(8.0);
                    // The time: hour and minute.
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(RichText::new(icons::CLOCK).size(14.0).color(p.text_faint));
                        let (mut h, mut m) = (pk.at.hour(), pk.at.minute());
                        let hr = ui.add(egui::DragValue::new(&mut h).range(0..=23).custom_formatter(|v, _| format!("{v:02}")));
                        ui.label(RichText::new(":").color(p.text_muted));
                        let mr = ui.add(egui::DragValue::new(&mut m).range(0..=59).speed(0.5).custom_formatter(|v, _| format!("{v:02}")));
                        if hr.changed() || mr.changed() {
                            if let Some(t) = chrono::NaiveTime::from_hms_opt(h, m, 0) {
                                pk.at = pk.at.date().and_time(t);
                                picked = Some(pk.at);
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let ok = egui::Button::new(RichText::new(t("common.done")).font(theme::strong_font(12.0)).color(p.accent_text))
                                .fill(p.accent)
                                .corner_radius(crate::theme::cr(8));
                            if ui.add(ok).clicked() {
                                picked = Some(pk.at);
                                done = true;
                            }
                        });
                    });
                });
        });
    // Closes on Esc, Done, or a click outside (the click that opened it was
    // pressed before the picker existed).
    let outside = ctx.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer();
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    (!(done || esc || outside), picked)
}

/// The option's clock (web: 36 px, rounded-xl, accent at 20% with an
/// accent/40 line, solid accent on hover). Solid too when the option is a moment.
fn clock_key(ui: &mut Ui, at: Option<chrono::NaiveDateTime>) -> egui::Response {
    let p = theme::pal();
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
    let hot = resp.hovered() || at.is_some();
    ui.painter().rect(
        r,
        crate::theme::cr(12),
        if hot { p.accent } else { p.accent.gamma_multiply(0.2) },
        Stroke::new(1.0_f32, p.accent.gamma_multiply(0.4)),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::CLOCK, FontId::proportional(16.0), if hot { p.accent_text } else { p.accent });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("poll.pickOptionDate"))
}

/// The end field (web: rounded-xl, a 36 px accent Calendar key, the date
/// "31/10/2026 at 18:00" over "Click to change when voting closes", a chevron).
fn end_field(ui: &mut Ui, end: Option<chrono::DateTime<chrono::Local>>) -> egui::Response {
    use crate::i18n::{date, DateStyle};
    let p = theme::pal();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
    let hot = resp.hovered();
    ui.painter().rect(r, crate::theme::cr(12), p.panel_bg, Stroke::new(1.0_f32, if hot { p.accent } else { p.border.gamma_multiply(0.7) }), egui::StrokeKind::Inside);
    let key = egui::Rect::from_min_size(egui::pos2(r.left() + 10.0, r.center().y - 18.0), Vec2::splat(36.0));
    ui.painter().rect_filled(key, crate::theme::cr(8), if hot { p.accent_hover } else { p.accent });
    ui.painter().text(key.center(), Align2::CENTER_CENTER, icons::CALENDAR, FontId::proportional(17.0), p.accent_text);
    let text = match end {
        Some(at) => tf("poll.at", &[("date", &date(&at, DateStyle::Numeric)), ("time", &at.format("%H:%M").to_string())]),
        None => t("poll.pickDate").to_string(),
    };
    let x = key.right() + 12.0;
    ui.painter().text(egui::pos2(x, r.center().y - 7.0), Align2::LEFT_CENTER, text, theme::strong_font(12.0), p.text);
    ui.painter().text(egui::pos2(x, r.center().y + 9.0), Align2::LEFT_CENTER, t("poll.changeEnd"), FontId::proportional(10.0), p.text_faint);
    ui.painter().text(egui::pos2(r.right() - 14.0, r.center().y), Align2::CENTER_CENTER, icons::CHEVRON_DOWN, FontId::proportional(16.0), if hot { p.text } else { p.text_faint });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("poll.openPicker"))
}

// ---------------------------------------------------------------------------
// Details dialog
// ---------------------------------------------------------------------------

pub fn details_dialog(app: &mut DissonanceApp, ctx: &Context) {
    let Some(poll_id) = app.poll_open.clone() else { return };
    let Some(poll) = app.store.poll(&poll_id) else {
        // Opened from a link/screenshot before the poll was fetched.
        if app.polls_requested.insert(poll_id.clone()) {
            let _ = app.cmd_tx.send(Cmd::LoadPoll { poll_id });
        }
        return;
    };
    let p = theme::pal();
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    let mine = poll.author_id == me;
    let closed = poll.is_closed_at(&now_rfc3339());
    let total = poll.total_votes();
    // Unknown when the poll's server isn't loaded (opened from Home).
    let channel = app.store.channel_title(&poll.channel_id).unwrap_or_default();
    let by = if channel.is_empty() { tf("poll.by", &[("name", &poll.author_name)]) } else { format!("{channel} · {}", tf("poll.by", &[("name", &poll.author_name)])) };
    let stay = if channel.is_empty() { t("poll.stay").to_string() } else { tf("poll.stayIn", &[("channel", &channel)]) };
    let mut close = false;
    let m = egui::Modal::new(egui::Id::new("poll_details"))
        .frame(Frame::NONE.fill(p.surface).corner_radius(crate::theme::cr(16)).stroke(Stroke::new(1.0_f32, p.border)))
        .show(ctx, |ui| {
            ui.set_width(576.0);
            ui.set_max_height(ctx.screen_rect().height() * 0.92);
            Frame::NONE.inner_margin(Margin::same(20)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                    ui.painter().rect_filled(r, crate::theme::cr(8), p.accent.gamma_multiply(0.2));
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::CHART_COLUMN, FontId::proportional(20.0), p.accent);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        crate::widgets::cut_label(ui, egui::Label::new(RichText::new(&poll.title).font(theme::strong_font(17.0)).color(p.text)).truncate());
                        ui.label(theme::faint(&by));
                        ui.label(theme::faint(format!("{} · {}", tn("poll.options", poll.options.len() as i64, &[]), tn("poll.voted", poll.voters() as i64, &[]))));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if ui.add(IconButton::new(icons::X, t("common.close")).size(30.0, 16.0)).clicked() {
                            close = true;
                        }
                        if mine {
                            if ui.add(IconButton::new(icons::TRASH_2, t("poll.delete")).size(30.0, 16.0).tone(Tone::Danger)).clicked() {
                                let _ = app.cmd_tx.send(Cmd::DeletePoll { poll_id: poll.id.clone() });
                                close = true;
                            }
                            let (icon, tip) = if poll.closed { (icons::LOCK_OPEN, t("poll.reopen")) } else { (icons::LOCK, t("poll.closeVoting")) };
                            if ui.add(IconButton::new(icon, tip).size(30.0, 16.0)).clicked() {
                                let _ = app.cmd_tx.send(Cmd::SetPollClosed { poll_id: poll.id.clone(), closed: !poll.closed });
                            }
                        }
                        status_pill(ui, closed);
                    });
                });
            });
            widgets::hline(ui);
            ScrollArea::vertical().max_height(ctx.screen_rect().height() * 0.92 - 200.0).auto_shrink([false, true]).show(ui, |ui| {
                Frame::NONE.inner_margin(Margin::same(20)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if let Some(e) = &poll.event {
                        event_banner(app, ui, e);
                        ui.add_space(12.0);
                    }
                    for o in &poll.options {
                        let voted = o.votes.iter().any(|v| v == &me);
                        if option_row(ui, &o.text, moment_of(&poll, o), o.votes.len(), total, voted, o.is_community_suggestion, !closed, true) {
                            let _ = app.cmd_tx.send(Cmd::VotePoll { poll_id: poll.id.clone(), option_id: o.id.clone() });
                        }
                        ui.add_space(8.0);
                    }
                    if poll.allow_suggestions && !closed && poll.options.len() < 10 {
                        if app.poll_suggest.is_none() {
                            let b = egui::Button::new(RichText::new(format!("{}  {}", icons::PLUS, t("poll.suggest"))).size(12.0).color(p.text))
                                .fill(p.input_bg)
                                .corner_radius(crate::theme::cr(14));
                            if ui.add(b).clicked() {
                                app.poll_suggest = Some(String::new());
                            }
                        } else {
                            let mut text = app.poll_suggest.clone().unwrap_or_default();
                            let edit = input(ui, &mut text, t("poll.yourSuggestion"));
                            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            ui.horizontal(|ui| {
                                let ok = !text.trim().is_empty();
                                if (ui.add_enabled(ok, egui::Button::new(RichText::new(t("poll.addSuggestion")).color(p.accent_text)).fill(p.accent)).clicked() || (enter && ok)) && ok {
                                    let _ = app.cmd_tx.send(Cmd::SuggestPollOption { poll_id: poll.id.clone(), text: text.trim().to_string() });
                                    app.poll_suggest = None;
                                } else if ui.add(egui::Button::new(t("common.cancel")).frame(false)).clicked() {
                                    app.poll_suggest = None;
                                } else {
                                    app.poll_suggest = Some(text);
                                }
                            });
                        }
                    }
                    if poll.allow_comments {
                        ui.add_space(12.0);
                        widgets::hline(ui);
                        ui.add_space(8.0);
                        ui.label(RichText::new(tf("poll.discussionCount", &[("n", &poll.comments.len().to_string())])).font(theme::strong_font(13.0)).color(p.text));
                        ui.label(theme::faint(&stay));
                        ui.add_space(6.0);
                        if poll.comments.is_empty() {
                            ui.label(theme::muted(t("poll.noComments")));
                        }
                        for c in &poll.comments {
                            ui.horizontal_top(|ui| {
                                ui.add(Avatar::new(&c.author_name, &c.author_id, 28.0).url(super::media_url(app, c.author_avatar.as_deref())));
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&c.author_name).font(theme::strong_font(12.0)).color(p.text));
                                        ui.label(RichText::new(super::time_label(&c.inserted_at)).size(10.0).color(p.text_faint));
                                    });
                                    ui.add(egui::Label::new(RichText::new(&c.content).size(12.0).color(p.text_muted)).wrap_mode(egui::TextWrapMode::Wrap));
                                });
                            });
                            ui.add_space(6.0);
                        }
                    }
                });
            });
            if poll.allow_comments {
                widgets::hline(ui);
                Frame::NONE.inner_margin(Margin::symmetric(20, 12)).show(ui, |ui| {
                    Frame::NONE.fill(p.main_bg).corner_radius(crate::theme::cr(20)).inner_margin(Margin { left: 14, right: 6, top: 4, bottom: 4 }).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let edit = ui.add(
                                egui::TextEdit::singleline(&mut app.poll_comment)
                                    .frame(false)
                                    .hint_text(t("poll.commentPlaceholder"))
                                    .desired_width(ui.available_width() - 40.0),
                            );
                            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let ok = !app.poll_comment.trim().is_empty();
                            if (ui.add_enabled(ok, IconButton::new(icons::SEND, t("poll.sendComment")).size(28.0, 15.0).tone(Tone::Active).filled()).clicked() || (enter && ok)) && ok {
                                let _ = app.cmd_tx.send(Cmd::CommentPoll { poll_id: poll.id.clone(), text: app.poll_comment.trim().to_string() });
                                app.poll_comment.clear();
                                edit.request_focus();
                            }
                        });
                    });
                });
            }
        });
    if close || m.should_close() {
        app.poll_open = None;
        app.poll_suggest = None;
    }
}
