//! The calendar (web `pages/CalendarPage.tsx`): what the date polls I voted on (and the ones I
//! made) scheduled, and the events made in it, mine and the ones I'm invited to. The next event
//! on top with its countdown, the month with its events, and the list by day; a day picked in
//! the month shows only that day, and a new event can be made on it (web `CreateEventModal`).
//! Also the words of its notices (toasts and the system's notifications) and its key's badge.

use crate::widgets::Tip as _;
use std::time::{Duration, Instant};

use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use dissonance_core::calendar::{self, CalendarEvent, InvitedServer, Person, Phase, Relative};
use dissonance_core::store::Selection;
use dissonance_core::{CalendarNoticeKind, Cmd};
use egui::{Align, Align2, CornerRadius, FontId, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};

use crate::app::{DissonanceApp, ToastAction, ToastKind};
use crate::i18n::{date, t, tf, tn, DateStyle};
use crate::icons;
use crate::theme;
use crate::widgets::{Avatar, Btn, Kind};

/// What the calendar keeps between frames.
#[derive(Default)]
pub struct CalendarUi {
    /// Open, and where the app was when it opened: going anywhere else closes it.
    open_from: Option<(Selection, Option<String>)>,
    /// The month on show (year, month).
    month: Option<(i32, u32)>,
    selected: Option<NaiveDate>,
    /// An event to show (a notice's key): its day, highlighted for a moment.
    linked: Option<(String, Instant)>,
    /// The event whose "Cancel for everyone" waits for a yes.
    confirm_cancel: Option<String>,
    /// The "Anteriores" tab (else "Próximos").
    past_tab: bool,
    /// When I last opened it (what came after is new).
    seen: Option<DateTime<Utc>>,
    seen_loaded: bool,
    /// The new-event form, while it's open.
    pub create: Option<EventDraft>,
    /// Its date-and-time picker, while open.
    picker: Option<super::polls::Picker>,
}

/// The new-event form (web `CreateEventModal`): a name, when, what it's about, who's invited.
#[derive(Clone, Default)]
pub struct EventDraft {
    title: String,
    at: Option<NaiveDateTime>,
    description: String,
    /// The search for people to invite, and the one the list on show answers.
    query: String,
    asked: Option<String>,
    typed_at: Option<Instant>,
    people: Vec<Person>,
    searched: bool,
    picked: Vec<Person>,
    /// The servers I can invite whole, and the one picked (all of it is invited).
    servers: Vec<InvitedServer>,
    server: Option<String>,
    error: Option<String>,
    busy: bool,
    focused: bool,
}

const MAX_INVITEES: usize = 50;

impl CalendarUi {
    pub fn is_open(&self) -> bool {
        self.open_from.is_some()
    }

    /// Screenshot runs: `DISSONANCE_SCREEN=calendar[:<event id>]` starts on the calendar
    /// (on that event).
    pub fn from_screen() -> Self {
        let screen = std::env::var("DISSONANCE_SCREEN").unwrap_or_default();
        let Some(rest) = screen.strip_prefix("calendar") else { return Self::default() };
        let linked = rest.strip_prefix(':').map(|id| (id.to_string(), Instant::now()));
        Self { open_from: Some((Selection::Home, None)), linked, seen_loaded: true, ..Default::default() }
    }
}

fn seen(app: &mut DissonanceApp) -> Option<DateTime<Utc>> {
    if !app.calendar.seen_loaded {
        app.calendar.seen_loaded = true;
        app.calendar.seen = dissonance_core::config::Config::load().layout.calendar_seen.as_deref().and_then(calendar::parse);
    }
    app.calendar.seen
}

fn mark_seen(app: &mut DissonanceApp) {
    let now = Utc::now();
    app.calendar.seen = Some(now);
    app.calendar.seen_loaded = true;
    let stamp = now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    dissonance_core::config::update(|c| c.layout.calendar_seen = Some(stamp));
}

/// Opens the calendar (on an event, when given).
pub fn open(app: &mut DissonanceApp, event: Option<String>) {
    let here = (app.store.selection(), super::active_key(app));
    app.calendar.open_from = Some(here);
    app.call_view = false;
    app.calendar.confirm_cancel = None;
    if let Some(id) = event {
        if let Some(e) = app.store.calendar_event(&id) {
            app.calendar.selected = e.day();
            app.calendar.month = e.day().map(|d| (d.year(), d.month()));
            if e.phase(Utc::now()) == Phase::Past {
                app.calendar.past_tab = true;
            }
        }
        app.calendar.linked = Some((id, Instant::now()));
    }
    mark_seen(app);
}

pub fn close(app: &mut DissonanceApp) {
    if app.calendar.open_from.take().is_some() {
        mark_seen(app);
    }
}

/// Every frame, before the main view is chosen: going to a chat or a server closes it.
pub fn follow_navigation(app: &mut DissonanceApp) {
    if let Some(from) = &app.calendar.open_from {
        if *from != (app.store.selection(), super::active_key(app)) {
            close(app);
        }
    }
}

/// The badge on the calendar's key: what's new since I last opened it.
pub fn news(app: &mut DissonanceApp) -> u64 {
    if app.calendar.is_open() {
        return 0;
    }
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    let seen = seen(app);
    calendar::news_count(&app.store.calendar_events(), &me, seen) as u64
}

// ---------------------------------------------------------------------------
// Words
// ---------------------------------------------------------------------------

fn local(at: DateTime<Utc>) -> DateTime<Local> {
    at.with_timezone(&Local)
}

/// "sáb. 21/11 · 20:00"
pub fn when(at: DateTime<Utc>) -> String {
    let l = local(at);
    format!("{} {} · {}", date(&l, DateStyle::WeekdayShort), date(&l, DateStyle::DayMonthNumeric), l.format("%H:%M"))
}

/// The same for a moment typed in a form (this computer's time).
pub fn when_local(at: &NaiveDateTime) -> String {
    Local.from_local_datetime(at).earliest().map(|l| when(l.with_timezone(&Utc))).unwrap_or_default()
}

fn event_when(e: &CalendarEvent) -> String {
    e.starts().map(when).unwrap_or_else(|| e.option_text.clone())
}

fn relative_text(r: Relative) -> String {
    match r {
        Relative::Minutes(n) => tf("calendar.rel.minutes", &[("n", &n.to_string())]),
        Relative::Hours(n) => tf("calendar.rel.hours", &[("n", &n.to_string())]),
        Relative::Tomorrow => t("calendar.rel.tomorrow").to_string(),
        Relative::Days(n) => tn("calendar.rel.days", n, &[]),
        Relative::DaysAgo(n) => tn("calendar.rel.daysAgo", n, &[]),
        Relative::Weeks(n) => tn("calendar.rel.weeks", n, &[]),
        Relative::WeeksAgo(n) => tn("calendar.rel.weeksAgo", n, &[]),
        Relative::EarlierToday => t("calendar.rel.earlierToday").to_string(),
    }
}

/// What a notice says (toast and system notification): (title, body).
pub fn notice_text(kind: CalendarNoticeKind, e: &CalendarEvent, by: Option<&str>) -> (String, String) {
    let name = by.map(str::to_string).unwrap_or_else(|| t("notif.aFriend").to_string());
    let title = &e.title;
    match kind {
        CalendarNoticeKind::Added => (tf("calendar.notice.added", &[("title", title)]), event_when(e)),
        CalendarNoticeKind::Invited => (tf("calendar.notice.invited", &[("name", &name), ("title", title)]), event_when(e)),
        CalendarNoticeKind::Accepted => (tf("calendar.notice.accepted", &[("name", &name)]), format!("{title} · {}", event_when(e))),
        CalendarNoticeKind::Refused => (tf("calendar.notice.refused", &[("name", &name)]), format!("{title} · {}", event_when(e))),
        CalendarNoticeKind::AcceptFailed => (t("calendar.error.accept").to_string(), title.clone()),
        CalendarNoticeKind::Declined => (tf("calendar.notice.declined", &[("name", &name)]), format!("{title} · {}", event_when(e))),
        CalendarNoticeKind::Back => (tf("calendar.notice.back", &[("name", &name)]), format!("{title} · {}", event_when(e))),
        CalendarNoticeKind::Canceled => (tf("calendar.notice.canceled", &[("name", &name), ("title", title)]), event_when(e)),
        CalendarNoticeKind::Tomorrow => (tf("calendar.notice.tomorrow", &[("title", title)]), event_when(e)),
        CalendarNoticeKind::Soon => (tf("calendar.notice.soon", &[("title", title)]), event_when(e)),
        CalendarNoticeKind::Failed => (t("calendar.error.decline").to_string(), title.clone()),
    }
}

/// A notice from the core, as a toast with its key.
pub fn on_notice(app: &mut DissonanceApp, kind: CalendarNoticeKind, e: &CalendarEvent, by: Option<&str>) {
    let (title, body) = notice_text(kind, e, by);
    let (tone, action) = match kind {
        CalendarNoticeKind::Added | CalendarNoticeKind::Back | CalendarNoticeKind::Accepted => (ToastKind::Success, Some(ToastAction::OpenCalendar(e.id.clone()))),
        CalendarNoticeKind::Invited => (ToastKind::Info, Some(ToastAction::OpenCalendar(e.id.clone()))),
        CalendarNoticeKind::Declined | CalendarNoticeKind::Refused => (ToastKind::Warning, Some(ToastAction::OpenCalendar(e.id.clone()))),
        CalendarNoticeKind::Canceled => (ToastKind::Warning, None),
        CalendarNoticeKind::Tomorrow | CalendarNoticeKind::Soon => (ToastKind::Info, Some(ToastAction::OpenCalendar(e.id.clone()))),
        CalendarNoticeKind::Failed | CalendarNoticeKind::AcceptFailed => (ToastKind::Error, None),
    };
    match action {
        Some(a) => app.toast_action(tone, title, body, t("calendar.notice.see"), a),
        None => app.toast_detail(tone, title, body),
    }
}

// ---------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------

pub fn page(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    let now = Utc::now();
    let events = app.store.calendar_events();
    let upcoming = events.iter().filter(|e| e.phase(now) != Phase::Past).count();
    // The countdowns follow the clock.
    ui.ctx().request_repaint_after(Duration::from_secs(30));

    egui::TopBottomPanel::top("calendar_header")
        .exact_height(48.0)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(p.column).inner_margin(Margin::symmetric(16, 0)))
        .show_inside(ui, |ui| {
            let r = ui.max_rect().expand2(Vec2::new(16.0, 0.0));
            ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0_f32, p.line));
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new(icons::CALENDAR_DAYS).size(20.0).color(p.text_faint));
                ui.label(RichText::new(t("calendar.title")).font(theme::strong_font(14.0)).color(p.text));
                if upcoming > 0 {
                    ui.label(RichText::new(format!("· {}", tn("calendar.upcomingCount", upcoming as i64, &[]))).size(12.0).color(p.text_faint));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(Btn::primary(&format!("{}  {}", icons::CALENDAR_PLUS, t("calendar.new"))).small()).clicked() {
                        let day = app.calendar.selected;
                        open_create(app, day);
                    }
                });
            });
        });

    ScrollArea::vertical().id_salt("calendar_page").auto_shrink([false, false]).show(ui, |ui| {
        // The web's `max-w-5xl` with p-6: a small month on the side, the agenda beside it.
        let full = ui.available_width();
        let width = (full - 48.0).min(1024.0 - 48.0);
        ui.add_space(24.0);
        ui.horizontal_top(|ui| {
            ui.add_space(((full - width) / 2.0).max(24.0));
            if width >= 820.0 {
                let side = 320.0;
                ui.allocate_ui_with_layout(Vec2::new(side, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(side);
                    month(app, ui, &events, now);
                });
                ui.add_space(32.0);
                let rest = width - side - 32.0;
                // How it works comes after the agenda, in its column.
                ui.allocate_ui_with_layout(Vec2::new(rest, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(rest);
                    agenda(app, ui, &events, now);
                    hint(ui);
                });
            } else {
                // Narrow: the month, the agenda, how it works at the end.
                ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width);
                    month(app, ui, &events, now);
                    ui.add_space(20.0);
                    agenda(app, ui, &events, now);
                    hint(ui);
                });
            }
        });
        ui.add_space(24.0);
    });
}

/// "Como funciona", under the agenda (web `HowItWorks`): what the calendar does, a line each,
/// in two columns when there's room.
fn hint(ui: &mut Ui) {
    let p = theme::pal();
    let tips = [
        (icons::CALENDAR_PLUS, "calendar.how.create"),
        (icons::USERS, "calendar.how.invite"),
        (icons::VOTE, "calendar.how.polls"),
        (icons::BELL_RING, "calendar.how.remind"),
    ];
    ui.add_space(16.0);
    Frame::NONE
        .fill(p.surface.gamma_multiply(0.6))
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(crate::theme::cr(16))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new(icons::CALENDAR_CHECK).size(14.0).color(p.accent));
                ui.label(RichText::new(t("calendar.how.title").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_muted));
            });
            ui.add_space(12.0);
            let tip = |ui: &mut Ui, icon: &str, key: &'static str| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                    ui.painter().rect_filled(r, crate::theme::cr(8), p.accent.gamma_multiply(0.15));
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(13.0), p.accent);
                    ui.vertical(|ui| {
                        ui.add_space(3.0);
                        ui.add(egui::Label::new(RichText::new(t(key)).size(12.0).line_height(Some(18.0)).color(p.text_faint)).wrap());
                    });
                });
            };
            let gap = 24.0;
            if ui.available_width() >= 480.0 {
                let col = (ui.available_width() - gap) / 2.0;
                for (i, pair) in tips.chunks(2).enumerate() {
                    if i > 0 {
                        ui.add_space(10.0);
                    }
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for &(icon, key) in pair {
                            ui.allocate_ui_with_layout(Vec2::new(col, 0.0), Layout::top_down(Align::Min), |ui| {
                                ui.set_width(col);
                                tip(ui, icon, key);
                            });
                        }
                    });
                }
            } else {
                for (i, &(icon, key)) in tips.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(10.0);
                    }
                    tip(ui, icon, key);
                }
            }
        });
}

fn first_upper(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn hhmm(e: &CalendarEvent) -> String {
    e.starts().map(|a| local(a).format("%H:%M").to_string()).unwrap_or_default()
}

/// The month, small (web `Month`): a day's dots are its events, its tip their names; picking
/// a day shows only that day.
fn month(app: &mut DissonanceApp, ui: &mut Ui, events: &[CalendarEvent], now: DateTime<Utc>) {
    let p = theme::pal();
    let today = local(now).date_naive();
    let (year, month) = app.calendar.month.unwrap_or((today.year(), today.month()));
    let first = calendar::first_weekday(crate::i18n::current());
    let days = calendar::month_grid(year, month, first);
    let mut by_day: std::collections::HashMap<NaiveDate, Vec<&CalendarEvent>> = std::collections::HashMap::new();
    for e in events {
        if let Some(d) = e.day() {
            by_day.entry(d).or_default().push(e);
        }
    }
    let noon = |d: NaiveDate| Local.from_local_datetime(&d.and_hms_opt(12, 0, 0).unwrap_or_default()).earliest();

    Frame::NONE
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(crate::theme::cr(16))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                let title = noon(NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(today)).map(|d| first_upper(&date(&d, DateStyle::MonthYearLong))).unwrap_or_default();
                ui.label(RichText::new(title).font(theme::strong_font(14.0)).color(p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let step = |delta: i32| {
                        let m = month as i32 - 1 + delta;
                        (year + m.div_euclid(12), m.rem_euclid(12) as u32 + 1)
                    };
                    if ui.add(crate::widgets::IconButton::new(icons::CHEVRON_RIGHT, t("calendar.nextMonth")).size(28.0, 16.0)).clicked() {
                        app.calendar.month = Some(step(1));
                    }
                    if ui.add(crate::widgets::IconButton::new(icons::CHEVRON_LEFT, t("calendar.prevMonth")).size(28.0, 16.0)).clicked() {
                        app.calendar.month = Some(step(-1));
                    }
                    let today_resp = ui.add(egui::Label::new(RichText::new(t("calendar.today")).font(theme::strong_font(12.0)).color(p.text_muted)).sense(Sense::click()));
                    if today_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        app.calendar.month = None;
                        app.calendar.selected = None;
                    }
                    ui.add_space(6.0);
                });
            });
            ui.add_space(6.0);
            let cell_w = ui.available_width() / 7.0;
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.horizontal(|ui| {
                for d in days.iter().take(7) {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(cell_w, 22.0), Sense::hover());
                    let name: String = noon(*d).map(|l| date(&l, DateStyle::WeekdayShort)).unwrap_or_default().trim_end_matches('.').chars().take(1).collect();
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, name.to_uppercase(), theme::strong_font(10.0), p.text_faint);
                }
            });
            for week in days.chunks(7) {
                ui.horizontal(|ui| {
                    for d in week {
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(cell_w, 44.0), Sense::click());
                        let list = by_day.get(d).cloned().unwrap_or_default();
                        let selected = app.calendar.selected == Some(*d);
                        let outside = d.month() != month;
                        let fade = |c: egui::Color32| if outside { c.gamma_multiply(0.4) } else { c };
                        if resp.hovered() {
                            ui.painter().rect_filled(r.shrink(1.0), crate::theme::cr(8), p.hover_bg);
                        }
                        let num_at = egui::pos2(r.center().x, r.top() + 18.0);
                        if selected {
                            ui.painter().circle_filled(num_at, 14.0, fade(p.accent));
                        } else if *d == today {
                            ui.painter().circle_stroke(num_at, 13.0, Stroke::new(2.0_f32, p.accent));
                        }
                        let (font, color) = if selected {
                            (theme::strong_font(12.0), p.accent_text)
                        } else if *d == today {
                            (theme::strong_font(12.0), p.accent)
                        } else if !list.is_empty() {
                            (theme::strong_font(12.0), fade(p.text))
                        } else if *d < today {
                            (FontId::proportional(12.0), fade(p.text_faint))
                        } else {
                            (FontId::proportional(12.0), fade(p.text_muted))
                        };
                        ui.painter().text(num_at, Align2::CENTER_CENTER, d.day().to_string(), font, color);
                        let dots = list.len().min(3);
                        for (i, e) in list.iter().take(3).enumerate() {
                            let x = r.center().x + (i as f32 - (dots as f32 - 1.0) / 2.0) * 5.0;
                            let c = if e.phase(now) == Phase::Past { p.text_faint } else { p.accent };
                            ui.painter().circle_filled(egui::pos2(x, r.top() + 37.0), 2.0, fade(c));
                        }
                        let label = noon(*d).map(|l| date(&l, DateStyle::Long)).unwrap_or_default();
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let resp = if list.is_empty() {
                            resp.tip(label)
                        } else {
                            let names: Vec<String> = list.iter().map(|e| format!("{}  {}", hhmm(e), e.title)).collect();
                            resp.tip(format!("{label}\n{}", names.join("\n")))
                        };
                        if resp.clicked() {
                            app.calendar.selected = if selected { None } else { Some(*d) };
                            app.calendar.confirm_cancel = None;
                        }
                        // Double click: a new event on that day.
                        if resp.double_clicked() {
                            app.calendar.selected = Some(*d);
                            open_create(app, Some(*d));
                        }
                    }
                });
            }
        });
}

fn day_title(d: NaiveDate, today: NaiveDate) -> String {
    let l = Local.from_local_datetime(&d.and_hms_opt(12, 0, 0).unwrap_or_default()).earliest();
    let long = l.map(|l| date(&l, DateStyle::DayMonth)).unwrap_or_default();
    if d == today {
        format!("{} · {long}", t("calendar.todayLabel"))
    } else if d == today.succ_opt().unwrap_or(today) {
        format!("{} · {long}", t("calendar.tomorrowLabel"))
    } else {
        long
    }
}

fn agenda(app: &mut DissonanceApp, ui: &mut Ui, events: &[CalendarEvent], now: DateTime<Utc>) {
    let p = theme::pal();
    let today = local(now).date_naive();
    ui.spacing_mut().item_spacing.y = 8.0;
    if !app.store.calendar_loaded() {
        for h in [176.0, 128.0] {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
            super::skeleton_rect(ui, r, 16);
        }
        return;
    }
    if let Some(day) = app.calendar.selected {
        // The day picked in the month: a chip with its × and a way back.
        ui.horizontal(|ui| {
            let text = first_upper(&day_title(day, today));
            let galley = ui.painter().layout_no_wrap(text, theme::strong_font(12.0), p.accent);
            let (r, _) = ui.allocate_exact_size(Vec2::new(galley.size().x + 12.0 + 26.0, 26.0), Sense::hover());
            ui.painter().rect_filled(r, crate::theme::cr(255), p.accent.gamma_multiply(0.15));
            ui.painter().galley(egui::pos2(r.left() + 12.0, r.center().y - galley.size().y / 2.0), galley, p.accent);
            let x = egui::Rect::from_center_size(egui::pos2(r.right() - 13.0, r.center().y), Vec2::splat(20.0));
            let xr = ui.interact(x, ui.id().with("calendar_day_clear"), Sense::click());
            if xr.hovered() {
                ui.painter().circle_filled(x.center(), 10.0, p.accent.gamma_multiply(0.2));
            }
            ui.painter().text(x.center(), Align2::CENTER_CENTER, icons::X, FontId::proportional(12.0), p.accent);
            if xr.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("calendar.allUpcoming")).clicked() {
                app.calendar.selected = None;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.link(RichText::new(t("calendar.allUpcoming")).size(12.0).strong().color(p.accent)).clicked() {
                    app.calendar.selected = None;
                }
            });
        });
        ui.add_space(4.0);
        let list: Vec<&CalendarEvent> = events.iter().filter(|e| e.day() == Some(day)).collect();
        if list.is_empty() {
            Frame::NONE.stroke(Stroke::new(1.0_f32, p.border_subtle)).corner_radius(crate::theme::cr(16)).inner_margin(Margin::same(28)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| ui.label(RichText::new(t("calendar.emptyDay")).size(13.0).color(p.text_faint)));
            });
        } else {
            rows(app, ui, &list, now);
        }
        if day >= today {
            ui.add_space(4.0);
            if new_on_day(ui).clicked() {
                open_create(app, Some(day));
            }
        }
        return;
    }
    if events.is_empty() {
        Frame::NONE.stroke(Stroke::new(1.0_f32, p.border_subtle)).corner_radius(crate::theme::cr(16)).inner_margin(Margin::same(28)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                ui.painter().rect_filled(r, crate::theme::cr(16), p.accent.gamma_multiply(0.15));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::CALENDAR_DAYS, FontId::proportional(24.0), p.accent);
                ui.add_space(8.0);
                ui.label(RichText::new(t("calendar.emptyTitle")).font(theme::strong_font(15.0)).color(p.text));
                ui.add(egui::Label::new(RichText::new(t("calendar.emptyBody")).size(13.0).color(p.text_faint)).wrap());
                ui.add_space(12.0);
                if ui.add(Btn::primary(&format!("{}  {}", icons::CALENDAR_PLUS, t("calendar.new")))).clicked() {
                    open_create(app, None);
                }
            });
        });
        return;
    }

    let ahead: Vec<&CalendarEvent> = events.iter().filter(|e| e.phase(now) != Phase::Past).collect();
    let past: Vec<&CalendarEvent> = events.iter().rev().filter(|e| e.phase(now) == Phase::Past).collect();
    tabs(app, ui, ahead.len(), past.len());
    ui.add_space(8.0);

    if app.calendar.past_tab {
        if past.is_empty() {
            ui.label(RichText::new(t("calendar.nothingPast")).size(13.0).color(p.text_faint));
        }
        day_groups(app, ui, &past, now, today);
        return;
    }
    let next = calendar::next(events, now).cloned();
    if let Some(e) = &next {
        next_card(app, ui, e, now);
        ui.add_space(12.0);
    } else {
        ui.label(RichText::new(t("calendar.nothingAhead")).size(13.0).color(p.text_faint));
    }
    let rest: Vec<&CalendarEvent> = ahead.into_iter().filter(|e| Some(&e.id) != next.as_ref().map(|n| &n.id)).collect();
    day_groups(app, ui, &rest, now, today);
}

/// "Próximos 8 | Anteriores 2" (web: a segmented control with counts).
fn tabs(app: &mut DissonanceApp, ui: &mut Ui, ahead: usize, past: usize) {
    let p = theme::pal();
    Frame::NONE
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(crate::theme::cr(12))
        .inner_margin(Margin::same(4))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.horizontal(|ui| {
                for (is_past, label, count) in [(false, t("calendar.tabUpcoming"), ahead), (true, t("calendar.tabPast"), past)] {
                    let on = app.calendar.past_tab == is_past;
                    let text = ui.painter().layout_no_wrap(label.to_string(), theme::strong_font(12.0), if on { p.text } else { p.text_faint });
                    let num = ui.painter().layout_no_wrap(count.to_string(), theme::strong_font(10.0), if on { p.accent_text } else { p.text_muted });
                    let badge_w = (num.size().x + 10.0).max(20.0);
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(12.0 + text.size().x + 6.0 + badge_w + 12.0, 32.0), Sense::click());
                    if on {
                        ui.painter().rect_filled(r, crate::theme::cr(8), p.hover_bg);
                    }
                    let fg = if on || resp.hovered() { p.text } else { p.text_faint };
                    ui.painter().galley(egui::pos2(r.left() + 12.0, r.center().y - text.size().y / 2.0), text, fg);
                    let b = egui::Rect::from_min_size(egui::pos2(r.right() - 12.0 - badge_w, r.center().y - 10.0), Vec2::new(badge_w, 20.0));
                    ui.painter().rect_filled(b, crate::theme::cr(255), if on { p.accent } else { p.hover_bg });
                    ui.painter().galley(b.center() - num.size() / 2.0, num, if on { p.accent_text } else { p.text_muted });
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        app.calendar.past_tab = is_past;
                        app.calendar.confirm_cancel = None;
                    }
                }
            });
        });
}

/// The events by day: the day's title (and how far it is), then its rows in one card.
fn day_groups(app: &mut DissonanceApp, ui: &mut Ui, list: &[&CalendarEvent], now: DateTime<Utc>, today: NaiveDate) {
    let p = theme::pal();
    let mut i = 0;
    while i < list.len() {
        let day = list[i].day();
        let n = list[i..].iter().take_while(|e| e.day() == day).count();
        if let Some(d) = day {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                ui.label(RichText::new(day_title(d, today).to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
                if let Some(r) = calendar::day_distance(d, today) {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(4.0);
                        ui.label(RichText::new(relative_text(r)).font(theme::strong_font(11.0)).color(p.text_faint));
                    });
                }
            });
        }
        rows(app, ui, &list[i..i + n], now);
        i += n;
    }
}

fn pill_w(ui: &Ui, text: &str) -> f32 {
    ui.painter().layout_no_wrap(text.to_string(), theme::strong_font(10.0), egui::Color32::WHITE).size().x + 16.0
}

/// A pill painted at `left`, centered on `y`; returns its width.
fn paint_pill(ui: &Ui, left: f32, y: f32, text: &str, fill: egui::Color32, color: egui::Color32, dot: Option<egui::Color32>) -> f32 {
    let galley = ui.painter().layout_no_wrap(text.to_string(), theme::strong_font(10.0), color);
    let extra = if dot.is_some() { 10.0 } else { 0.0 };
    let r = egui::Rect::from_min_size(egui::pos2(left, y - 9.0), Vec2::new(galley.size().x + 16.0 + extra, 18.0));
    ui.painter().rect_filled(r, crate::theme::cr(255), fill);
    if let Some(c) = dot {
        ui.painter().circle_filled(egui::pos2(r.left() + 10.0, y), 3.0, c);
    }
    ui.painter().galley(egui::pos2(r.left() + 8.0 + extra, y - galley.size().y / 2.0), galley, color);
    r.width()
}

/// A day's events in one card, one row each (web `EventRow`).
fn rows(app: &mut DissonanceApp, ui: &mut Ui, list: &[&CalendarEvent], now: DateTime<Utc>) {
    let p = theme::pal();
    Frame::NONE
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(crate::theme::cr(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, e) in list.iter().enumerate() {
                if i > 0 {
                    let y = ui.cursor().top();
                    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0_f32, p.line));
                }
                row(app, ui, e, now, i == 0, i + 1 == list.len());
            }
        });
}

/// One event: the time, what and where, who's going. The row opens its poll; leaving it (or
/// calling it off, mine) is the small key at its end, shown on hover.
fn row(app: &mut DissonanceApp, ui: &mut Ui, e: &CalendarEvent, now: DateTime<Utc>, first: bool, last: bool) {
    let p = theme::pal();
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    let mine = e.author_id == me;
    let invite = e.invited(&me);
    let own = e.is_own();
    let phase = e.phase(now);
    let notes = if mine { answers(e) } else { Vec::new() };
    let highlight = app.calendar.linked.as_ref().is_some_and(|(id, at)| *id == e.id && at.elapsed() < Duration::from_secs(4));
    let place = place(app, e);
    let h = 60.0 + 16.0 * notes.len() as f32;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
    let radius = CornerRadius { nw: if first { 16 } else { 0 }, ne: if first { 16 } else { 0 }, sw: if last { 16 } else { 0 }, se: if last { 16 } else { 0 } };
    let hovered = ui.rect_contains_pointer(rect);
    if highlight {
        ui.painter().rect_filled(rect, radius, p.accent.gamma_multiply(0.1));
        ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())), crate::theme::cr(0), p.accent);
        ui.ctx().request_repaint_after(Duration::from_millis(200));
        if app.calendar.linked.as_ref().is_some_and(|(_, at)| at.elapsed() < Duration::from_millis(300)) {
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
    } else if hovered {
        ui.painter().rect_filled(rect, radius, p.hover_bg.gamma_multiply(0.5));
    }
    let past = phase == Phase::Past;
    let x = rect.left() + 16.0;
    let line1 = rect.top() + 21.0;
    ui.painter().text(egui::pos2(x, rect.top() + 30.0), Align2::LEFT_CENTER, hhmm(e), theme::strong_font(14.0), if past { p.text_faint } else { p.text });

    // Right side: the people going, then the key to leave (upcoming only); an invite has its
    // answers there instead.
    let can_leave = phase == Phase::Upcoming && !invite;
    let answer = (phase == Phase::Upcoming && invite).then(|| invite_keys(ui, rect));
    let key = match &answer {
        Some((refuse, _)) => egui::Rect::from_min_max(egui::pos2(refuse.left() - 8.0, rect.top() + 14.0), egui::pos2(refuse.left() - 8.0, rect.top() + 46.0)),
        None => egui::Rect::from_center_size(egui::pos2(rect.right() - 24.0, rect.top() + 30.0), Vec2::splat(32.0)),
    };
    let going: Vec<_> = e.going().collect();
    let shown = going.len().min(3);
    let extra = going.len().saturating_sub(3);
    let stack_w = if shown == 0 { 0.0 } else { 24.0 + (shown as f32 - 1.0) * 18.0 + if extra > 0 { 18.0 } else { 0.0 } };
    let stack_right = key.left() - 8.0;
    let wide = rect.width() >= 420.0;
    let text_left = x + 60.0;
    let text_right = if wide { stack_right - stack_w - 12.0 } else { stack_right - 8.0 };
    if wide {
        let bg = p.surface;
        let mut ax = stack_right - stack_w;
        for a in going.iter().take(3) {
            let r = egui::Rect::from_min_size(egui::pos2(ax, rect.top() + 18.0), Vec2::splat(24.0));
            ui.painter().circle_filled(r.center(), 14.0, bg);
            let name = a.name.clone().unwrap_or_default();
            Avatar::new(&name, &a.id, 24.0).circle().url(super::media_url(app, a.avatar_url.as_deref())).paint_at(ui, r);
            ax += 18.0;
        }
        if extra > 0 {
            let c = egui::pos2(ax + 12.0, rect.top() + 30.0);
            ui.painter().circle_filled(c, 14.0, bg);
            ui.painter().circle_filled(c, 12.0, p.hover_bg);
            ui.painter().text(c, Align2::CENTER_CENTER, format!("+{extra}"), theme::strong_font(10.0), p.text_muted);
        }
    }

    // Title, then its badges as room allows.
    let title_color = if past { p.text_muted } else { p.text };
    let live_w = if phase == Phase::Now { pill_w(ui, t("calendar.happening")) + 10.0 + 8.0 } else { 0.0 };
    let owner = owner_pill(e, mine, invite);
    let yours_w = owner.map(|(text, _)| pill_w(ui, text) + 8.0 + if invite { 12.0 } else { 0.0 }).unwrap_or(0.0);
    let title_max = (text_right - text_left - live_w - yours_w).max(40.0);
    let title = crate::widgets::elided(ui, &e.title, theme::strong_font(14.0), title_color, title_max);
    let tw = title.size().x;
    ui.painter().galley(egui::pos2(text_left, line1 - title.size().y / 2.0), title, title_color);
    let mut bx = text_left + tw + 8.0;
    if phase == Phase::Now {
        bx += paint_pill(ui, bx, line1, t("calendar.happening"), p.green.gamma_multiply(0.15), p.green, Some(p.green)) + 6.0;
    }
    if let Some((text, accent)) = owner {
        if bx + yours_w <= text_right + 8.0 {
            let (fill, color) = if accent { (p.accent.gamma_multiply(0.15), p.accent) } else { (p.hover_bg, p.text_muted) };
            let text = if invite { format!("{}  {text}", icons::MAIL) } else { text.to_string() };
            paint_pill(ui, bx, line1, &text, fill, color, None);
        }
    }
    let icon = place_icon(e);
    let place_g = crate::widgets::elided(ui, &format!("{icon} {place}"), FontId::proportional(12.0), p.text_faint, text_right - text_left);
    ui.painter().galley(egui::pos2(text_left, rect.top() + 33.0), place_g, p.text_faint);
    for (i, (icon, text, color)) in notes.iter().enumerate() {
        let g = crate::widgets::elided(ui, &format!("{icon}  {text}"), FontId::proportional(12.0), *color, text_right - text_left);
        ui.painter().galley(egui::pos2(text_left, rect.top() + 51.0 + 16.0 * i as f32), g, *color);
    }
    if !wide {
        ui.painter().text(egui::pos2(stack_right, rect.top() + 30.0), Align2::RIGHT_CENTER, tn("calendar.going", going.len() as i64, &[]), theme::strong_font(11.0), p.text_faint);
    }

    // The row opens the poll; the key (painted on top) leaves.
    let leave = if mine { t("calendar.cancel") } else { t("calendar.decline") };
    let confirming = app.calendar.confirm_cancel.as_deref() == Some(&e.id);
    let mut on_key = false;
    if can_leave && !confirming && (hovered || highlight) {
        let kr = ui.interact(key, ui.id().with(("calendar_leave", &e.id)), Sense::click());
        on_key = kr.hovered();
        if on_key {
            ui.painter().rect_filled(key, crate::theme::cr(8), p.red.gamma_multiply(0.12));
        }
        ui.painter().text(key.center(), Align2::CENTER_CENTER, icons::CALENDAR_X, FontId::proportional(16.0), if on_key { p.red } else { p.text_faint });
        if kr.on_hover_cursor(egui::CursorIcon::PointingHand).tip(leave).clicked() {
            if mine {
                app.calendar.confirm_cancel = Some(e.id.clone());
            } else {
                decline(app, e);
            }
        }
    }
    if let Some((refuse, accept_r)) = answer {
        let (refused, accepted) = paint_invite_keys(ui, e, refuse, accept_r);
        on_key = on_key || ui.rect_contains_pointer(refuse) || ui.rect_contains_pointer(accept_r);
        if accepted {
            accept(app, e);
        } else if refused {
            decline(app, e);
        }
    }
    if !on_key {
        // The row opens the poll; an event made in the calendar has none (its description is the tip).
        if own {
            if let Some(d) = e.description.as_deref().filter(|d| !d.is_empty()) {
                resp.tip(d);
            }
        } else {
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("calendar.openPoll"));
            if resp.clicked() {
                open_poll(app, e);
                return;
            }
        }
    }
    if confirming {
        ui.horizontal(|ui| {
            ui.add_space(76.0);
            cancel_confirm(app, ui, e);
        });
        ui.add_space(12.0);
    }
}

fn decline(app: &mut DissonanceApp, e: &CalendarEvent) {
    let _ = app.cmd_tx.send(Cmd::CalendarGoing { event_id: e.id.clone(), attend: false });
    let author = e.author_name.clone().unwrap_or_default();
    app.toast_action(
        ToastKind::Info,
        tf("calendar.declined", &[("title", &e.title)]),
        tf("calendar.declinedHint", &[("name", &author)]),
        t("calendar.undo"),
        ToastAction::Rejoin(e.id.clone()),
    );
}

/// "Avisar 3 pessoas? [Cancelar para todos] [Voltar]".
fn cancel_confirm(app: &mut DissonanceApp, ui: &mut Ui, e: &CalendarEvent) {
    let p = theme::pal();
    ui.spacing_mut().item_spacing.x = 8.0;
    let others = e.going().count().saturating_sub(1) as i64;
    ui.label(RichText::new(tn("calendar.cancelConfirm", others, &[])).size(12.0).color(p.text_muted));
    if ui.add(Btn::new(t("calendar.cancelYes"), Kind::Danger).small()).clicked() {
        let _ = app.cmd_tx.send(Cmd::CalendarCancel { event_id: e.id.clone() });
        app.calendar.confirm_cancel = None;
    }
    if ui.add(Btn::secondary(t("common.back")).small()).clicked() {
        app.calendar.confirm_cancel = None;
    }
}

/// The next event, on top (web `NextCard`): when it starts in big letters, who's going and
/// the poll's key.
fn next_card(app: &mut DissonanceApp, ui: &mut Ui, e: &CalendarEvent, now: DateTime<Utc>) {
    let p = theme::pal();
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    let mine = e.author_id == me;
    let invite = e.invited(&me);
    let own = e.is_own();
    let phase = e.phase(now);
    let starts = e.starts().map(local);
    let highlight = app.calendar.linked.as_ref().is_some_and(|(id, at)| *id == e.id && at.elapsed() < Duration::from_secs(4));
    let place = place(app, e);
    let resp = Frame::NONE
        .fill(p.accent.gamma_multiply(0.1))
        .stroke(Stroke::new(if highlight { 2.0_f32 } else { 1.0_f32 }, if highlight { p.accent } else { p.accent.gamma_multiply(0.45) }))
        .corner_radius(crate::theme::cr(16))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            // "PRÓXIMO" and when it starts.
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("calendar.next").to_uppercase()).font(theme::strong_font(11.0)).color(p.accent));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| match phase {
                    Phase::Now => {
                        let w = pill_w(ui, t("calendar.happening")) + 10.0;
                        let (r, _) = ui.allocate_exact_size(Vec2::new(w, 18.0), Sense::hover());
                        paint_pill(ui, r.left(), r.center().y, t("calendar.happening"), p.green.gamma_multiply(0.15), p.green, Some(p.green));
                    }
                    _ => {
                        if let Some(r) = e.starts().and_then(|s| calendar::relative(s, now)) {
                            let text = first_upper(&tf("calendar.startsIn", &[("when", &relative_text(r))]));
                            ui.label(RichText::new(text).font(theme::strong_font(12.0)).color(p.accent));
                        }
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let (r, _) = ui.allocate_exact_size(Vec2::new(64.0, 76.0), Sense::hover());
                ui.painter().rect_filled(r, crate::theme::cr(12), p.accent);
                if let Some(l) = starts {
                    let soft = p.accent_text.gamma_multiply(0.8);
                    let wd = date(&l, DateStyle::WeekdayShort).trim_end_matches('.').to_uppercase();
                    ui.painter().text(egui::pos2(r.center().x, r.top() + 14.0), Align2::CENTER_CENTER, wd, theme::strong_font(10.0), soft);
                    ui.painter().text(egui::pos2(r.center().x, r.top() + 37.0), Align2::CENTER_CENTER, l.day().to_string(), theme::strong_font(24.0), p.accent_text);
                    ui.painter().text(egui::pos2(r.center().x, r.top() + 61.0), Align2::CENTER_CENTER, l.format("%H:%M").to_string(), theme::strong_font(11.0), soft);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&e.title).font(theme::strong_font(18.0)).color(p.text));
                        if let Some((text, accent)) = owner_pill(e, mine, invite) {
                            let text = if invite { format!("{}  {text}", icons::MAIL) } else { text.to_string() };
                            let w = pill_w(ui, &text);
                            let (r, _) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::hover());
                            let (fill, color) = if accent { (p.accent.gamma_multiply(0.15), p.accent) } else { (p.hover_bg, p.text_muted) };
                            paint_pill(ui, r.left(), r.center().y, &text, fill, color, None);
                        }
                    });
                    if let Some(l) = starts {
                        ui.label(RichText::new(format!("{} · {}", first_upper(&date(&l, DateStyle::DayMonth)), l.format("%H:%M"))).size(13.0).color(p.text_muted));
                    }
                    let icon = place_icon(e);
                    crate::widgets::cut_label(ui, egui::Label::new(RichText::new(format!("{icon} {place}")).size(12.0).color(p.text_faint)).truncate());
                    if let Some(d) = e.description.as_deref().filter(|d| own && !d.is_empty()) {
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(RichText::new(d).size(13.0).color(p.text_muted)).wrap());
                    }
                });
            });
            if mine {
                for (icon, text, color) in answers(e) {
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(format!("{icon}  {text}")).size(12.0).color(color)).wrap());
                }
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                // Who is going.
                ui.spacing_mut().item_spacing.x = -6.0;
                let going: Vec<_> = e.going().collect();
                for a in going.iter().take(4) {
                    let name = a.name.clone().unwrap_or_default();
                    let url = super::media_url(app, a.avatar_url.as_deref());
                    ui.add(Avatar::new(&name, &a.id, 24.0).circle().url(url)).tip(&name);
                }
                if going.len() > 4 {
                    ui.add_space(10.0);
                    ui.label(RichText::new(format!("+{}", going.len() - 4)).size(11.0).strong().color(p.text_muted));
                }
                ui.add_space(16.0);
                ui.label(RichText::new(tn("calendar.going", going.len() as i64, &[])).size(12.0).strong().color(p.text_muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if !own && ui.add(Btn::primary(&format!("{}  {}", icons::CHART_COLUMN, t("calendar.openPoll")))).clicked() {
                        open_poll(app, e);
                        return;
                    }
                    if invite && phase == Phase::Upcoming {
                        // Right to left: "Aceitar" first, then "Recusar".
                        if ui.add(Btn::primary(&format!("{}  {}", icons::CHECK, t("calendar.accept"))).small()).clicked() {
                            accept(app, e);
                        }
                        if ui.add(Btn::new(&format!("{}  {}", icons::X, t("calendar.refuse")), Kind::DangerText).small()).clicked() {
                            decline(app, e);
                        }
                        return;
                    }
                    let confirming = app.calendar.confirm_cancel.as_deref() == Some(&e.id);
                    if phase == Phase::Upcoming && !confirming {
                        let leave = if mine { t("calendar.cancel") } else { t("calendar.decline") };
                        if ui.add(Btn::new(&format!("{}  {}", icons::CALENDAR_X, leave), Kind::DangerText).small()).clicked() {
                            if mine {
                                app.calendar.confirm_cancel = Some(e.id.clone());
                            } else {
                                decline(app, e);
                            }
                        }
                    }
                });
            });
            if app.calendar.confirm_cancel.as_deref() == Some(&e.id) {
                ui.add_space(8.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Right to left: the keys first, the question last.
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let others = e.going().count().saturating_sub(1) as i64;
                    if ui.add(Btn::secondary(t("common.back")).small()).clicked() {
                        app.calendar.confirm_cancel = None;
                    }
                    if ui.add(Btn::new(t("calendar.cancelYes"), Kind::Danger).small()).clicked() {
                        let _ = app.cmd_tx.send(Cmd::CalendarCancel { event_id: e.id.clone() });
                        app.calendar.confirm_cancel = None;
                    }
                    ui.label(RichText::new(tn("calendar.cancelConfirm", others, &[])).size(12.0).color(p.text_muted));
                });
            }
        });
    if highlight && app.calendar.linked.as_ref().is_some_and(|(_, at)| at.elapsed() < Duration::from_millis(300)) {
        resp.response.scroll_to_me(Some(Align::Center));
    }
    if highlight {
        ui.ctx().request_repaint_after(Duration::from_millis(200));
    }
}

/// Where the event's poll is: "#raid · Gaming Night", or the conversation's name; for an event
/// made in the calendar, who made it.
fn place(app: &DissonanceApp, e: &CalendarEvent) -> String {
    if e.is_own() {
        let me = app.store.me().map(|m| m.id).unwrap_or_default();
        let by = if e.author_id == me {
            t("calendar.createdByYou").to_string()
        } else {
            tf("calendar.createdBy", &[("name", e.author_name.as_deref().unwrap_or_default())])
        };
        return match &e.invited_server {
            Some(s) => format!("{by} · {}", tf("calendar.wholeServer", &[("name", &s.name)])),
            None => by,
        };
    }
    if e.scope == "channel" {
        return e.place().unwrap_or_else(|| t("calendar.someChannel").to_string());
    }
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    app.store
        .dms()
        .iter()
        .find(|c| c.id == e.channel_id)
        .map(|c| tf("calendar.inConversation", &[("name", &dissonance_core::group_dm::title(c, &me))]))
        .unwrap_or_else(|| t("calendar.someConversation").to_string())
}

fn open_poll(app: &mut DissonanceApp, e: &CalendarEvent) {
    match (&e.scope[..], &e.server_id) {
        ("channel", Some(server_id)) => {
            let _ = app.cmd_tx.send(Cmd::SelectServer { server_id: server_id.clone(), channel_id: Some(e.channel_id.clone()) });
        }
        _ => {
            let _ = app.cmd_tx.send(Cmd::SelectDm { conversation_id: e.channel_id.clone() });
        }
    }
    let _ = app.cmd_tx.send(Cmd::LoadPoll { poll_id: e.poll_id.clone() });
    app.poll_open = Some(e.poll_id.clone());
    close(app);
}

// ---------------------------------------------------------------------------
// Events made in the calendar: invites, and the new-event form
// ---------------------------------------------------------------------------

/// The icon before where an event is: a channel, a conversation, or the calendar itself.
fn place_icon(e: &CalendarEvent) -> &'static str {
    if e.is_own() {
        icons::CALENDAR_DAYS
    } else if e.scope == "channel" {
        icons::HASH
    } else {
        icons::MESSAGE_CIRCLE
    }
}

/// The pill after the title: "Convite" (accent) on an invite I haven't answered, "Seu evento" /
/// "Sua enquete" on mine.
fn owner_pill(e: &CalendarEvent, mine: bool, invite: bool) -> Option<(&'static str, bool)> {
    if invite {
        Some((t("calendar.invite"), true))
    } else if mine {
        Some((t(if e.is_own() { "calendar.yoursEvent" } else { "calendar.yours" }), false))
    } else {
        None
    }
}

/// Under one of my events: who hasn't answered yet, and who isn't going.
fn answers(e: &CalendarEvent) -> Vec<(&'static str, String, egui::Color32)> {
    let p = theme::pal();
    let waiting: Vec<String> = e.awaiting().filter_map(|a| a.name.clone()).collect();
    let out: Vec<String> = e.declined().filter_map(|a| a.name.clone()).collect();
    let mut lines = Vec::new();
    if !waiting.is_empty() {
        lines.push((icons::CLOCK, tf("calendar.waiting", &[("names", &waiting.join(", "))]), p.yellow));
    }
    if let (Some(server), n @ 1..) = (&e.invited_server, e.server_awaiting()) {
        lines.push((icons::CLOCK, tf("calendar.serverWaiting", &[("n", &n.to_string()), ("name", &server.name)]), p.yellow));
    }
    if !out.is_empty() {
        let key = if e.is_own() { "calendar.refusedBy" } else { "calendar.notGoing" };
        lines.push((icons::USER_X, tf(key, &[("names", &out.join(", "))]), p.red));
    }
    lines
}

/// Where a row's "Recusar" and "Aceitar" go, at its right end: (refuse, accept).
fn invite_keys(ui: &Ui, rect: egui::Rect) -> (egui::Rect, egui::Rect) {
    let w = |text: &str| ui.painter().layout_no_wrap(text.to_string(), theme::strong_font(12.0), egui::Color32::WHITE).size().x + 34.0;
    let y = rect.top() + 30.0;
    let accept_w = w(t("calendar.accept"));
    let refuse_w = w(t("calendar.refuse"));
    let accept = egui::Rect::from_min_size(egui::pos2(rect.right() - 12.0 - accept_w, y - 15.0), Vec2::new(accept_w, 30.0));
    let refuse = egui::Rect::from_min_size(egui::pos2(accept.left() - 6.0 - refuse_w, y - 15.0), Vec2::new(refuse_w, 30.0));
    (refuse, accept)
}

/// Paints a row's "Recusar" and "Aceitar" (web `InviteAnswer`); returns which was clicked.
fn paint_invite_keys(ui: &mut Ui, e: &CalendarEvent, refuse: egui::Rect, accept: egui::Rect) -> (bool, bool) {
    let p = theme::pal();
    let rr = ui.interact(refuse, ui.id().with(("calendar_refuse", &e.id)), Sense::click());
    let ar = ui.interact(accept, ui.id().with(("calendar_accept", &e.id)), Sense::click());
    if rr.hovered() {
        ui.painter().rect_filled(refuse, crate::theme::cr(8), p.red.gamma_multiply(0.12));
    }
    ui.painter().rect_filled(accept, crate::theme::cr(8), if ar.hovered() { p.accent_hover } else { p.accent });
    let font = theme::strong_font(12.0);
    ui.painter().text(refuse.center(), Align2::CENTER_CENTER, format!("{}  {}", icons::X, t("calendar.refuse")), font.clone(), p.red);
    ui.painter().text(accept.center(), Align2::CENTER_CENTER, format!("{}  {}", icons::CHECK, t("calendar.accept")), font, p.accent_text);
    (rr.on_hover_cursor(egui::CursorIcon::PointingHand).clicked(), ar.on_hover_cursor(egui::CursorIcon::PointingHand).clicked())
}

/// "Aceitar": in my calendar for good; the author is told.
fn accept(app: &mut DissonanceApp, e: &CalendarEvent) {
    let _ = app.cmd_tx.send(Cmd::CalendarAccept { event_id: e.id.clone() });
    app.toast(ToastKind::Success, tf("calendar.accepted", &[("title", &e.title)]));
}

/// "+ Novo evento neste dia": dashed, under a day's events.
fn new_on_day(ui: &mut Ui) -> egui::Response {
    let p = theme::pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
    let hot = resp.hovered();
    if hot {
        ui.painter().rect_filled(rect, crate::theme::cr(16), p.surface);
    }
    let stroke = Stroke::new(1.0_f32, if hot { p.accent } else { p.border_subtle });
    ui.painter().rect_stroke(rect.shrink(0.5), crate::theme::cr(16), stroke, egui::StrokeKind::Inside);
    let text = format!("{}  {}", icons::PLUS, t("calendar.newOnDay"));
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, theme::strong_font(13.0), if hot { p.text } else { p.text_muted });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Opens the new-event form on `day` (20:00 there, or soon), with everyone I can invite listed.
pub fn open_create(app: &mut DissonanceApp, day: Option<NaiveDate>) {
    let at = calendar::default_start(day, Local::now().naive_local());
    app.calendar.create = Some(EventDraft { at: Some(at), asked: Some(String::new()), ..Default::default() });
    app.calendar.picker = None;
    let _ = app.cmd_tx.send(Cmd::CalendarPeople { query: String::new() });
    let _ = app.cmd_tx.send(Cmd::CalendarServers);
}

/// The servers I can invite whole, for the form that's open.
pub fn on_servers(app: &mut DissonanceApp, servers: Vec<InvitedServer>) {
    if let Some(d) = app.calendar.create.as_mut() {
        d.servers = servers;
    }
}

/// The people found for a search, if it's still the one typed.
pub fn on_people(app: &mut DissonanceApp, query: &str, people: Vec<Person>) {
    if let Some(d) = app.calendar.create.as_mut() {
        if d.query.trim() == query {
            d.people = people;
            d.searched = true;
        }
    }
}

/// The new event was made (it's in my calendar: its day shows, highlighted), or what was wrong.
pub fn on_created(app: &mut DissonanceApp, event: Option<CalendarEvent>, problem: Option<String>) {
    match event {
        Some(e) => {
            app.calendar.create = None;
            app.calendar.picker = None;
            app.calendar.selected = e.day();
            app.calendar.month = e.day().map(|d| (d.year(), d.month()));
            app.calendar.past_tab = false;
            app.calendar.linked = Some((e.id.clone(), Instant::now()));
            app.toast(ToastKind::Success, tf("calendar.created", &[("title", &e.title)]));
        }
        None => {
            if let Some(d) = app.calendar.create.as_mut() {
                d.busy = false;
                d.error = Some(problem_text(problem.as_deref().unwrap_or("failed")));
            }
        }
    }
}

/// What the server (or the form) refused, in words.
fn problem_text(code: &str) -> String {
    match code {
        "title" => t("calendar.form.needTitle").to_string(),
        "starts_at" => t("calendar.form.needFuture").to_string(),
        "description" => t("calendar.form.tooLong").to_string(),
        "invitees" => tf("calendar.form.tooMany", &[("max", &MAX_INVITEES.to_string())]),
        "not_invitable" => t("calendar.form.notInvitable").to_string(),
        _ => t("calendar.error.create").to_string(),
    }
}

/// A text box over a few lines, like the form's other fields.
fn text_area(ui: &mut Ui, value: &mut String, hint: &str) -> egui::Response {
    let p = theme::pal();
    let mut resp = None;
    let frame = Frame::NONE
        .fill(p.input_bg)
        .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.7)))
        .corner_radius(crate::theme::cr(12))
        .inner_margin(Margin::symmetric(16, 9))
        .show(ui, |ui| {
            resp = Some(ui.add(
                egui::TextEdit::multiline(value)
                    .frame(false)
                    .desired_rows(3)
                    .char_limit(1000)
                    .hint_text(RichText::new(hint).color(p.text_faint))
                    .desired_width(f32::INFINITY),
            ));
        });
    let resp = resp.expect("text area added");
    if resp.has_focus() {
        ui.painter().rect_stroke(frame.response.rect, crate::theme::cr(12), Stroke::new(1.0_f32, p.accent), egui::StrokeKind::Inside);
    }
    resp
}

/// When it starts (the poll form's date field: a calendar key, the moment, a chevron).
fn when_field(ui: &mut Ui, at: Option<NaiveDateTime>) -> egui::Response {
    let p = theme::pal();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
    let hot = resp.hovered();
    ui.painter().rect(r, crate::theme::cr(12), p.panel_bg, Stroke::new(1.0_f32, if hot { p.accent } else { p.border.gamma_multiply(0.7) }), egui::StrokeKind::Inside);
    let key = egui::Rect::from_min_size(egui::pos2(r.left() + 10.0, r.center().y - 18.0), Vec2::splat(36.0));
    ui.painter().rect_filled(key, crate::theme::cr(8), if hot { p.accent_hover } else { p.accent });
    ui.painter().text(key.center(), Align2::CENTER_CENTER, icons::CALENDAR, FontId::proportional(17.0), p.accent_text);
    let text = at.map(|a| first_upper(&when_local(&a))).unwrap_or_else(|| t("poll.pickDate").to_string());
    let x = key.right() + 12.0;
    ui.painter().text(egui::pos2(x, r.center().y - 7.0), Align2::LEFT_CENTER, text, theme::strong_font(12.0), p.text);
    ui.painter().text(egui::pos2(x, r.center().y + 9.0), Align2::LEFT_CENTER, t("poll.openPicker"), FontId::proportional(10.0), p.text_faint);
    ui.painter().text(egui::pos2(r.right() - 14.0, r.center().y), Align2::CENTER_CENTER, icons::CHEVRON_DOWN, FontId::proportional(16.0), if hot { p.text } else { p.text_faint });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Someone to invite: face, name, @username, "Amigo", and the box ticked when picked.
fn person_row(app: &DissonanceApp, ui: &mut Ui, person: &Person, on: bool, full: bool) -> bool {
    let p = theme::pal();
    let enabled = on || !full;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), if enabled { Sense::click() } else { Sense::hover() });
    let hot = enabled && resp.hovered();
    ui.painter().rect_filled(r, crate::theme::cr(12), if hot { p.hover_bg } else { p.input_bg });
    if on {
        ui.painter().rect_stroke(r, crate::theme::cr(12), Stroke::new(1.0_f32, p.accent), egui::StrokeKind::Inside);
    }
    let fade = |c: egui::Color32| if enabled { c } else { c.gamma_multiply(0.4) };
    let name = person.name();
    let face = egui::Rect::from_min_size(egui::pos2(r.left() + 12.0, r.center().y - 16.0), Vec2::splat(32.0));
    Avatar::new(&name, &person.id, 32.0).circle().url(super::media_url(app, person.avatar_url.as_deref())).paint_at(ui, face);
    let check = egui::Rect::from_center_size(egui::pos2(r.right() - 22.0, r.center().y), Vec2::splat(20.0));
    if on {
        ui.painter().rect_filled(check, crate::theme::cr(4), p.accent);
        ui.painter().text(check.center(), Align2::CENTER_CENTER, icons::CHECK, FontId::proportional(14.0), p.accent_text);
    } else {
        ui.painter().rect_stroke(check, crate::theme::cr(4), Stroke::new(1.0_f32, fade(p.border)), egui::StrokeKind::Inside);
    }
    let mut right = check.left() - 10.0;
    if person.friend {
        let w = pill_w(ui, t("calendar.form.friend"));
        right -= w;
        paint_pill(ui, right, r.center().y, t("calendar.form.friend"), p.hover_bg, fade(p.text_muted), None);
        right -= 8.0;
    }
    let x = face.right() + 12.0;
    let width = (right - x).max(20.0);
    let title = crate::widgets::elided(ui, &name, theme::strong_font(13.0), fade(p.text), width);
    match &person.username {
        Some(u) => {
            ui.painter().galley(egui::pos2(x, r.center().y - 2.0 - title.size().y), title, fade(p.text));
            let sub = crate::widgets::elided(ui, &format!("@{u}"), FontId::proportional(11.0), fade(p.text_faint), width);
            ui.painter().galley(egui::pos2(x, r.center().y + 1.0), sub, fade(p.text_faint));
        }
        None => {
            ui.painter().galley(egui::pos2(x, r.center().y - title.size().y / 2.0), title, fade(p.text));
        }
    }
    enabled && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// A server to invite whole: its icon, name, how many are in it, and a round tick when picked.
fn server_row(app: &DissonanceApp, ui: &mut Ui, server: &InvitedServer, on: bool) -> bool {
    let p = theme::pal();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
    let hot = resp.hovered();
    ui.painter().rect_filled(r, crate::theme::cr(12), if hot { p.hover_bg } else { p.input_bg });
    if on {
        ui.painter().rect_stroke(r, crate::theme::cr(12), Stroke::new(1.0_f32, p.accent), egui::StrokeKind::Inside);
    }
    let face = egui::Rect::from_min_size(egui::pos2(r.left() + 12.0, r.center().y - 16.0), Vec2::splat(32.0));
    Avatar::new(&server.name, &server.id, 32.0).url(super::media_url(app, server.icon_url.as_deref())).paint_at(ui, face);
    let check = egui::Rect::from_center_size(egui::pos2(r.right() - 22.0, r.center().y), Vec2::splat(20.0));
    if on {
        ui.painter().circle_filled(check.center(), 10.0, p.accent);
        ui.painter().text(check.center(), Align2::CENTER_CENTER, icons::CHECK, FontId::proportional(14.0), p.accent_text);
    } else {
        ui.painter().circle_stroke(check.center(), 9.5, Stroke::new(1.0_f32, p.border));
    }
    let x = face.right() + 12.0;
    let width = (check.left() - 10.0 - x).max(20.0);
    let title = crate::widgets::elided(ui, &server.name, theme::strong_font(13.0), p.text, width);
    ui.painter().galley(egui::pos2(x, r.center().y - 2.0 - title.size().y), title, p.text);
    let members = format!("{}  {}", icons::USERS, tf("calendar.form.serverMembers", &[("n", &server.members.to_string())]));
    let sub = crate::widgets::elided(ui, &members, FontId::proportional(11.0), p.text_faint, width);
    ui.painter().galley(egui::pos2(x, r.center().y + 1.0), sub, p.text_faint);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// What's missing before the event can be made.
fn draft_problem(d: &EventDraft) -> Option<String> {
    if d.title.trim().is_empty() {
        return Some(problem_text("title"));
    }
    let ahead = d.at.and_then(|a| Local.from_local_datetime(&a).earliest()).is_some_and(|a| a > Local::now());
    (!ahead).then(|| problem_text("starts_at"))
}

/// The new-event form (web `CreateEventModal`).
pub fn create_dialog(app: &mut DissonanceApp, ctx: &egui::Context) {
    let Some(mut d) = app.calendar.create.take() else { return };
    let p = theme::pal();
    let mut close = false;
    // The search goes out a moment after the typing stops.
    let wanted = d.query.trim().to_string();
    if d.asked.as_deref() != Some(wanted.as_str()) {
        if d.typed_at.is_none_or(|at| at.elapsed() >= Duration::from_millis(250)) {
            let _ = app.cmd_tx.send(Cmd::CalendarPeople { query: wanted.clone() });
            d.asked = Some(wanted);
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
    let m = egui::Modal::new(egui::Id::new("calendar_create"))
        .frame(Frame::NONE.fill(p.main_bg).corner_radius(crate::theme::cr(16)).stroke(Stroke::new(1.0_f32, p.border)).inner_margin(Margin::same(24)))
        .show(ctx, |ui| {
            ui.set_width(super::polls::DIALOG_CONTENT_W);
            ui.set_max_height(ctx.screen_rect().height() * 0.9 - 48.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (r, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                ui.painter().rect_filled(r, crate::theme::cr(8), p.accent.gamma_multiply(0.2));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::CALENDAR_PLUS, FontId::proportional(18.0), p.accent);
                ui.label(RichText::new(t("calendar.form.heading")).font(theme::strong_font(18.0)).color(p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(crate::widgets::IconButton::new(icons::X, t("common.close")).size(30.0, 18.0)).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(12.0);
            super::polls::rule(ui);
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
                    super::polls::gap(ui);
                }

                super::polls::section(ui, t("calendar.form.title"));
                let title = super::polls::input(ui, &mut d.title, t("calendar.form.titlePlaceholder"));
                if d.title.chars().count() > 100 {
                    d.title = d.title.chars().take(100).collect();
                }
                if !d.focused {
                    title.request_focus();
                    d.focused = true;
                }
                super::polls::gap(ui);

                super::polls::section(ui, t("calendar.form.when"));
                let field = when_field(ui, d.at);
                if field.clicked() {
                    let start = d.at.and_then(|a| Local.from_local_datetime(&a).earliest());
                    app.calendar.picker = Some(super::polls::Picker::new(super::polls::PickTarget::Event, start, field.rect.left_bottom()));
                }
                super::polls::gap(ui);

                super::polls::section(ui, t("calendar.form.description"));
                text_area(ui, &mut d.description, t("calendar.form.descriptionPlaceholder"));
                super::polls::gap(ui);

                if !d.servers.is_empty() {
                    super::polls::section(ui, t("calendar.form.inviteServer"));
                    ui.add(egui::Label::new(RichText::new(t("calendar.form.inviteServerHint")).size(11.0).color(p.text_faint)).wrap());
                    ui.add_space(8.0);
                    ScrollArea::vertical().id_salt("calendar_servers").max_height(160.0).auto_shrink([false, true]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        let servers = d.servers.clone();
                        for server in &servers {
                            let on = d.server.as_deref() == Some(server.id.as_str());
                            if server_row(app, ui, server, on) {
                                d.server = if on { None } else { Some(server.id.clone()) };
                            }
                        }
                    });
                    super::polls::gap(ui);
                }

                ui.horizontal(|ui| {
                    super::polls::section(ui, t("calendar.form.invite"));
                    if !d.picked.is_empty() {
                        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                            ui.label(RichText::new(tf("calendar.form.invitedCount", &[("n", &d.picked.len().to_string())])).size(11.0).strong().color(p.text_faint));
                        });
                    }
                });
                ui.add(egui::Label::new(RichText::new(t("calendar.form.inviteHint")).size(11.0).color(p.text_faint)).wrap());
                ui.add_space(8.0);
                if !d.picked.is_empty() {
                    let mut remove = None;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                        for (i, person) in d.picked.iter().enumerate() {
                            let name = person.name();
                            let chip = egui::Button::new(RichText::new(format!("{name}  {}", icons::X)).size(12.0).strong().color(p.accent))
                                .fill(p.accent.gamma_multiply(0.15))
                                .stroke(Stroke::NONE)
                                .corner_radius(crate::theme::cr(255));
                            if ui.add(chip).on_hover_cursor(egui::CursorIcon::PointingHand).tip(tf("calendar.form.uninvite", &[("name", &name)])).clicked() {
                                remove = Some(i);
                            }
                        }
                    });
                    if let Some(i) = remove {
                        d.picked.remove(i);
                    }
                    ui.add_space(8.0);
                }
                let before = d.query.clone();
                super::polls::input(ui, &mut d.query, &format!("{}  {}", icons::SEARCH, t("calendar.form.search")));
                if d.query != before {
                    d.typed_at = Some(Instant::now());
                }
                ui.add_space(6.0);
                let full = d.picked.len() >= MAX_INVITEES;
                ScrollArea::vertical().id_salt("calendar_people").max_height(200.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if d.searched && d.people.is_empty() {
                        ui.add_space(12.0);
                        ui.vertical_centered(|ui| {
                            let key = if d.query.trim().is_empty() { "calendar.form.nobody" } else { "calendar.form.noneFound" };
                            ui.add(egui::Label::new(RichText::new(t(key)).size(12.0).color(p.text_faint)).wrap());
                        });
                        ui.add_space(12.0);
                    }
                    let people = d.people.clone();
                    for person in &people {
                        let on = d.picked.iter().any(|x| x.id == person.id);
                        if person_row(app, ui, person, on, full) {
                            if on {
                                d.picked.retain(|x| x.id != person.id);
                            } else {
                                d.picked.push(person.clone());
                            }
                        }
                    }
                });
                if full {
                    ui.add_space(4.0);
                    ui.label(RichText::new(problem_text("invitees")).size(11.0).color(p.yellow));
                }
                ui.add_space(20.0);

                let label = t(if d.busy { "calendar.form.creating" } else { "calendar.form.create" });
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
                        Some(problem) => d.error = Some(problem),
                        None => {
                            d.busy = true;
                            d.error = None;
                            let starts_at = d
                                .at
                                .and_then(|a| Local.from_local_datetime(&a).earliest())
                                .map(|a| a.with_timezone(&Utc).to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
                                .unwrap_or_default();
                            let description = Some(d.description.trim().to_string()).filter(|s| !s.is_empty());
                            let _ = app.cmd_tx.send(Cmd::CalendarCreate {
                                title: d.title.trim().to_string(),
                                starts_at,
                                description,
                                invitees: d.picked.iter().map(|x| x.id.clone()).collect(),
                                server: d.server.clone(),
                            });
                        }
                    }
                }
            });
        });
    if let Some(mut picker) = app.calendar.picker.take() {
        let (keep, picked) = super::polls::picker_popup(ctx, &mut picker);
        if let Some(at) = picked {
            d.at = Some(at);
        }
        if keep {
            app.calendar.picker = Some(picker);
        }
    }
    if close || (m.should_close() && app.calendar.picker.is_none()) {
        app.calendar.picker = None;
    } else {
        app.calendar.create = Some(d);
    }
}
