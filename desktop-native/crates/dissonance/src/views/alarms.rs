//! The alarm clock: the list and a new one (its key in the rail), and what shows while
//! one rings. The clock itself is `dissonance_core::alarms`.

use std::sync::OnceLock;
use std::time::Duration;

use chrono::{DateTime, Local, TimeZone, Timelike};
use dissonance_core::alarms::{self, Alarm, Alarms, DAILY, SNOOZE_MIN, WEEKDAYS};
use egui::{Align, Align2, Color32, Context, CursorIcon, FontId, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};

use crate::app::{DissonanceApp, ToastKind};
use crate::i18n::{self, t, tf, DateStyle};
use crate::overlay_card::Card;
use crate::widgets::{self, Btn, IconButton};
use crate::{icons, theme};

const W: f32 = 440.0;
static CLOCK: OnceLock<Alarms> = OnceLock::new();

/// The running clock (none before `main` starts it).
pub fn clock() -> Option<&'static Alarms> {
    CLOCK.get()
}

pub fn set_clock(alarms: Alarms) {
    let _ = CLOCK.set(alarms);
}

pub struct AlarmsUi {
    open: bool,
    /// The new one is a timer.
    timer: bool,
    /// The time of the new alarm, and how long the new timer is.
    at: (u32, u32),
    after: (u32, u32),
    label: String,
    days: u8,
    /// How many digits were typed in the number in focus.
    typed: u8,
    /// Just opened, for this many frames more (the window takes some to be there): the hours
    /// take the keyboard, to type the time at once.
    fresh: u8,
}

impl Default for AlarmsUi {
    fn default() -> Self {
        let next = Local::now() + chrono::Duration::hours(1);
        Self { open: false, timer: false, at: (next.hour(), 0), after: (0, 10), label: String::new(), days: 0, typed: 0, fresh: 4 }
    }
}

impl AlarmsUi {
    pub fn is_open(&self) -> bool {
        self.open
    }
}

/// The next to ring.
pub fn next() -> Option<Alarm> {
    clock()?.list().into_iter().filter(|a| a.on).min_by_key(|a| a.at)
}

pub fn open(app: &mut DissonanceApp) {
    // Screenshots of the timer's side.
    let timer = crate::shot::Shot::active() && std::env::var("DISSONANCE_SCREEN").is_ok_and(|s| s == "alarms:timer");
    app.alarms = AlarmsUi { open: true, timer, ..Default::default() };
}

/// What an alarm is called.
pub fn name(alarm: &Alarm) -> String {
    match (alarm.label.as_str(), alarm.timer) {
        ("", true) => t("alarm.timer").to_string(),
        ("", false) => t("alarm.title").to_string(),
        (label, _) => label.to_string(),
    }
}

/// The card over the screen while it rings.
pub fn card(alarm: &Alarm) -> Card {
    Card { icon: icons::ALARM_CLOCK, title: format!("{} · {}", alarm.time(), name(alarm)), text: t("alarm.openToStop").to_string() }
}

/// What to tell when one was missed, or came due while nothing could ring.
pub fn missed_text(alarm: &Alarm, late: bool) -> String {
    tf(if late { "alarm.late" } else { "alarm.missed" }, &[("name", &name(alarm)), ("time", &alarm.time())])
}

pub fn dialog(app: &mut DissonanceApp, ctx: &Context) {
    if let Some(clock) = clock().filter(|_| app.alarms.open) {
        manager(app, ctx, clock);
    }
}

fn manager(app: &mut DissonanceApp, ctx: &Context, clock: &Alarms) {
    let p = theme::pal();
    let now = Local::now();
    let list = clock.list();
    let mut close = false;
    let m = egui::Modal::new(egui::Id::new("alarms"))
        .frame(Frame::NONE.fill(p.column).corner_radius(theme::cr(18)).stroke(Stroke::new(1.0_f32, p.border)).inner_margin(Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(W);
            ui.horizontal(|ui| {
                tile(ui, icons::ALARM_CLOCK, p.accent, 40.0);
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.set_width(W - 100.0);
                    ui.label(RichText::new(t("alarm.title")).font(theme::strong_font(17.0)).color(p.text));
                    crate::widgets::cut_label(ui, egui::Label::new(RichText::new(t("alarm.hint")).size(12.0).color(p.text_muted)).truncate());
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    close |= ui.add(IconButton::new(icons::X, t("common.close")).size(28.0, 15.0)).clicked();
                });
            });
            ui.add_space(14.0);
            new_one(app, ui, clock, now);
            ui.add_space(14.0);
            widgets::hline(ui);
            ui.add_space(14.0);
            if list.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(t("alarm.none")).size(13.0).color(p.text_faint));
                });
            }
            // What the rest of the window leaves.
            let room = (ctx.screen_rect().height() - 500.0).clamp(76.0, 290.0);
            ScrollArea::vertical().max_height(room).min_scrolled_height(room).show(ui, |ui| {
                for alarm in &list {
                    row(ui, clock, alarm, now);
                    ui.add_space(6.0);
                }
            });
        });
    if list.iter().any(|a| a.timer) {
        ctx.request_repaint_after(Duration::from_millis(500));
    }
    if close || m.should_close() {
        app.alarms.open = false;
    }
}

/// An icon on a rounded square of its color.
fn tile(ui: &mut Ui, icon: &str, color: Color32, side: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    ui.painter().rect_filled(r, theme::cr(12), color.gamma_multiply(0.18));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(side * 0.48), color);
}

/// The weekdays' names, Monday first.
fn weekdays() -> Vec<String> {
    // 2024-01-01 was a Monday.
    (1..=7).filter_map(|d| Local.with_ymd_and_hms(2024, 1, d, 12, 0, 0).earliest()).map(|d| i18n::date(&d, DateStyle::WeekdayShort)).collect()
}

fn days_text(days: u8) -> String {
    match days {
        0 => t("alarm.once").to_string(),
        DAILY => t("alarm.daily").to_string(),
        WEEKDAYS => t("alarm.weekdays").to_string(),
        _ => weekdays().into_iter().enumerate().filter(|(i, _)| days & (1 << i) != 0).map(|(_, d)| d).collect::<Vec<_>>().join(", "),
    }
}

/// "3 h 20 min": how long, to the minute (what is left of one counts whole).
fn length(ms: i64) -> String {
    let minutes = (ms + 59_999).max(0) / 60_000;
    let (d, h, m) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    match (d, h) {
        (0, 0) => tf("alarm.minutes", &[("n", &m.to_string())]),
        (0, _) => tf("alarm.hours", &[("h", &h.to_string()), ("m", &m.to_string())]),
        _ => tf("alarm.days", &[("d", &d.to_string()), ("h", &h.to_string())]),
    }
}

/// "4:32", "1:04:32": what is left of a timer.
fn countdown(ms: i64) -> String {
    let s = (ms + 999).max(0) / 1000;
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

fn row(ui: &mut Ui, clock: &Alarms, alarm: &Alarm, now: DateTime<Local>) {
    let p = theme::pal();
    let left = alarm.at - now.timestamp_millis();
    let color = if alarm.on { p.text } else { p.text_faint };
    let shown = Frame::NONE.fill(p.main_bg).corner_radius(theme::cr(14)).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            tile(ui, if alarm.timer { icons::TIMER } else { icons::ALARM_CLOCK }, if alarm.on { p.accent } else { p.text_faint }, 38.0);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.set_width(W - 168.0);
                let big = if alarm.timer { countdown(left) } else { alarm.time() };
                ui.label(RichText::new(big).font(theme::title_font(22.0)).color(color));
                let mut about = Vec::new();
                if !alarm.label.is_empty() {
                    about.push(alarm.label.clone());
                }
                about.push(if alarm.timer { alarm.time() } else { days_text(alarm.days) });
                if alarm.on && !alarm.timer {
                    about.push(tf("alarm.in", &[("time", &length(left))]));
                }
                crate::widgets::cut_label(ui, egui::Label::new(RichText::new(about.join(" · ")).size(12.0).color(p.text_muted)).truncate());
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(IconButton::new(icons::TRASH_2, t("alarm.remove")).size(30.0, 15.0)).clicked() {
                    clock.remove(alarm.id);
                }
                let mut on = alarm.on;
                if !alarm.timer && widgets::toggle(ui, &mut on).changed() {
                    clock.set_on(alarm.id, on);
                }
            });
        });
    });
    // How much of a timer went by.
    if alarm.timer && alarm.since > 0 && alarm.at > alarm.since {
        let part = 1.0 - (left as f32 / (alarm.at - alarm.since) as f32).clamp(0.0, 1.0);
        let r = shown.response.rect;
        let track = Rect::from_min_max(egui::pos2(r.left() + 14.0, r.bottom() - 4.0), egui::pos2(r.right() - 14.0, r.bottom() - 2.0));
        ui.painter().rect_filled(track, theme::cr(1), p.border);
        ui.painter().rect_filled(Rect::from_min_size(track.min, Vec2::new(track.width() * part, track.height())), theme::cr(1), p.accent);
    }
}

/// A number to turn: its arrows, the wheel, the keyboard's arrows and digits. Gives whether a
/// second digit, or ":", was typed (the next number's turn).
fn dial(ui: &mut Ui, id: &str, value: &mut u32, max: u32, typed: &mut u8, focus: bool) -> bool {
    let p = theme::pal();
    let (area, _) = ui.allocate_exact_size(Vec2::new(92.0, 104.0), Sense::hover());
    let mut by = 0i32;
    for (icon, up) in [(icons::CHEVRON_UP, true), (icons::CHEVRON_DOWN, false)] {
        let y = if up { area.top() + 11.0 } else { area.bottom() - 11.0 };
        let r = Rect::from_center_size(egui::pos2(area.center().x, y), Vec2::new(56.0, 22.0));
        let arrow = ui.interact(r, ui.id().with((id, up)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if arrow.hovered() {
            ui.painter().rect_filled(r, theme::cr(8), p.hover_bg);
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), if arrow.hovered() { p.text } else { p.text_muted });
        if arrow.clicked() {
            by += if up { 1 } else { -1 };
        }
    }
    let face = Rect::from_center_size(area.center(), Vec2::new(92.0, 56.0));
    let number = ui.interact(face, ui.id().with(id), Sense::click()).on_hover_cursor(CursorIcon::Text);
    if number.clicked() || focus {
        number.request_focus();
        *typed = 0;
    }
    let mut full = false;
    if number.has_focus() {
        ui.memory_mut(|m| m.set_focus_lock_filter(number.id, egui::EventFilter { vertical_arrows: true, ..Default::default() }));
        ui.input(|i| {
            for e in &i.events {
                match e {
                    egui::Event::Text(text) => {
                        full |= text.contains(':');
                        for d in text.chars().filter_map(|c| c.to_digit(10)) {
                            let both = *value * 10 + d;
                            *value = if *typed > 0 && both < max { both } else { d };
                            *typed += 1;
                            full |= *typed > 1;
                        }
                    }
                    egui::Event::Key { key: egui::Key::Backspace | egui::Key::Delete, pressed: true, .. } => {
                        *value = 0;
                        *typed = 0;
                    }
                    egui::Event::Key { key: egui::Key::ArrowUp, pressed: true, .. } => by += 1,
                    egui::Event::Key { key: egui::Key::ArrowDown, pressed: true, .. } => by -= 1,
                    _ => {}
                }
            }
        });
    }
    if number.lost_focus() {
        *typed = 0;
    }
    if ui.rect_contains_pointer(area) {
        // One step for each notch of the wheel.
        by += ui.input(|i| i.events.iter().map(|e| if let egui::Event::MouseWheel { delta, .. } = e { delta.y.signum() as i32 * i32::from(delta.y != 0.0) } else { 0 }).sum::<i32>());
    }
    *value = (*value as i32 + by).rem_euclid(max as i32) as u32;
    let edge = if number.has_focus() { p.accent } else { p.border };
    ui.painter().rect(face, theme::cr(12), p.rail_bg, Stroke::new(if number.has_focus() { 2.0_f32 } else { 1.0 }, edge), egui::StrokeKind::Inside);
    ui.painter().text(face.center(), Align2::CENTER_CENTER, format!("{value:02}"), theme::title_font(34.0), p.text);
    full
}

/// Hours and minutes to type or turn, in the middle of the row. `focus`: the hours take the
/// keyboard.
fn dials(ui: &mut Ui, (h, m): &mut (u32, u32), typed: &mut u8, focus: bool) {
    let p = theme::pal();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space((ui.available_width() - 92.0 * 2.0 - 28.0) / 2.0);
        let next = dial(ui, "hours", h, 24, typed, focus);
        let (r, _) = ui.allocate_exact_size(Vec2::new(28.0, 104.0), Sense::hover());
        ui.painter().text(r.center(), Align2::CENTER_CENTER, ":", theme::title_font(30.0), p.text_muted);
        dial(ui, "minutes", m, 60, typed, next);
    });
}

/// A round (a day) or a pill (a length of time) to press.
fn chip(ui: &mut Ui, text: &str, on: bool, size: Vec2) -> bool {
    let p = theme::pal();
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let (bg, fg) = match (on, resp.hovered()) {
        (true, _) => (p.accent, p.accent_text),
        (false, true) => (p.hover_bg, p.text),
        (false, false) => (p.rail_bg, p.text_muted),
    };
    ui.painter().rect_filled(r, r.height() / 2.0, bg);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, theme::strong_font(12.0), fg);
    resp.clicked()
}

fn new_one(app: &mut DissonanceApp, ui: &mut Ui, clock: &Alarms, now: DateTime<Local>) {
    let p = theme::pal();
    let ask = &mut app.alarms;
    widgets::segmented(ui, &mut ask.timer, &[(false, t("alarm.title")), (true, t("alarm.timer"))]);
    ui.add_space(10.0);
    let fresh = ask.fresh > 0;
    if fresh {
        ask.fresh -= 1;
        ui.ctx().request_repaint();
    }
    if ask.timer {
        dials(ui, &mut ask.after, &mut ask.typed, fresh);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let w = (ui.available_width() - 6.0 * 4.0) / 5.0;
            for n in [5u32, 10, 15, 30, 60] {
                let its = (n / 60, n % 60);
                if chip(ui, &tf("alarm.minutes", &[("n", &n.to_string())]), ask.after == its, Vec2::new(w, 30.0)) {
                    ask.after = its;
                }
            }
        });
    } else {
        dials(ui, &mut ask.at, &mut ask.typed, fresh);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let names = weekdays();
            let side = 34.0;
            ui.spacing_mut().item_spacing.x = (ui.available_width() - side * names.len() as f32) / (names.len().max(2) - 1) as f32;
            for (i, name) in names.iter().enumerate() {
                let letter: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
                if chip(ui, &letter, ask.days & (1 << i) != 0, Vec2::splat(side)) {
                    ask.days ^= 1 << i;
                }
            }
        });
    }
    ui.add_space(10.0);
    let field = widgets::text_field(ui, &mut ask.label, t("alarm.label"), None);
    let mut add = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    ui.add_space(10.0);
    let (h, m) = ask.after;
    let after = Duration::from_secs(u64::from(h * 60 + m) * 60);
    let what = if ask.timer {
        (!after.is_zero()).then(|| tf("alarm.set", &[("time", &(now + after).format("%H:%M").to_string())]))
    } else {
        let left = alarms::next_at(ask.at.0, ask.at.1, ask.days, now).map(|at| length((at - now).num_milliseconds()));
        left.map(|left| format!("{} · {}", days_text(ask.days), tf("alarm.in", &[("time", &left)])))
    };
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = Btn::primary(t(if ask.timer { "alarm.start" } else { "alarm.add" })).enabled(what.is_some());
            add |= ui.add(button).clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                crate::widgets::cut_label(ui, egui::Label::new(RichText::new(what.as_deref().unwrap_or_default()).size(12.0).color(p.text_muted)).truncate());
            });
        });
    });
    if add && what.is_some() {
        let done = if ask.timer { clock.add_timer(after, &ask.label) } else { clock.add_at(ask.at.0, ask.at.1, ask.days, &ask.label) };
        match done {
            Some(alarm) => {
                ask.label.clear();
                ask.days = 0;
                app.toast(ToastKind::Success, tf("alarm.set", &[("time", &alarm.time())]));
            }
            None => app.toast(ToastKind::Error, t("alarm.tooMany")),
        }
    }
}

/// While one rings: over every page (also signed out), until stopped.
pub fn ringing(ctx: &Context) {
    let Some(clock) = clock() else { return };
    let Some(alarm) = clock.ringing() else { return };
    let p = theme::pal();
    egui::Modal::new(egui::Id::new("alarm_ringing"))
        .frame(Frame::NONE.fill(p.column).corner_radius(theme::cr(20)).stroke(Stroke::new(1.0_f32, p.border)).inner_margin(Margin::same(24)))
        .show(ctx, |ui| {
            ui.set_width(300.0);
            ui.vertical_centered(|ui| {
                // Rings going out from the bell.
                let (r, _) = ui.allocate_exact_size(Vec2::splat(112.0), Sense::hover());
                let time = ui.input(|i| i.time) as f32;
                for n in 0..2 {
                    let part = (time * 0.7 + n as f32 * 0.5).fract();
                    let ring = Stroke::new(2.0_f32, p.accent.gamma_multiply((1.0 - part) * 0.5));
                    ui.painter().circle_stroke(r.center(), 32.0 + part * 23.0, ring);
                }
                ui.painter().circle_filled(r.center(), 32.0, p.accent);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::ALARM_CLOCK, FontId::proportional(30.0), p.accent_text);
                ui.add_space(6.0);
                ui.label(RichText::new(alarm.time()).font(theme::title_font(44.0)).color(p.text));
                ui.add(egui::Label::new(RichText::new(name(&alarm)).size(14.0).color(p.text_muted)).wrap());
                ui.add_space(18.0);
                if ui.add(Btn::primary(t("alarm.stop")).wide()).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    clock.stop();
                }
                ui.add_space(8.0);
                if ui.add(Btn::secondary(&tf("alarm.snooze", &[("n", &SNOOZE_MIN.to_string())])).wide()).clicked() {
                    clock.snooze(SNOOZE_MIN);
                }
            });
        });
    ctx.request_repaint_after(Duration::from_millis(33));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_left_of_a_timer() {
        assert_eq!([0, 1, 1_000, 272_000, 3_872_000, -5].map(countdown), ["0:00", "0:01", "0:01", "4:32", "1:04:32", "0:00"]);
    }

    /// The dials over a few frames: each with its events.
    fn turned(start: (u32, u32), frames: &[Vec<egui::Event>]) -> (u32, u32) {
        let ctx = Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let any = fonts.families[&egui::FontFamily::Proportional].clone();
        fonts.families.insert(egui::FontFamily::Name("strong".into()), any);
        ctx.set_fonts(fonts);
        let (mut value, mut typed) = (start, 0);
        for events in [vec![], vec![]].iter().chain(frames) {
            let input = egui::RawInput { events: events.clone(), screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(440.0, 300.0))), ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| dials(ui, &mut value, &mut typed, false));
            });
        }
        value
    }

    fn press(x: f32, y: f32) -> Vec<Vec<egui::Event>> {
        let pos = egui::pos2(x, y);
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        vec![vec![egui::Event::PointerMoved(pos)], vec![button(true)], vec![button(false)], vec![]]
    }

    #[test]
    fn the_time_is_turned_and_typed() {
        // The hours' number is in the middle of the first dial, its arrows above and below.
        let (hour, middle) = (440.0 / 2.0 - 14.0 - 46.0, 52.0);
        let text = |s: &str| vec![egui::Event::Text(s.into())];
        let typed = [press(hour, middle), vec![text("1"), text("7"), vec![], text("4"), text("5"), vec![]]].concat();
        assert_eq!(turned((20, 0), &typed), (17, 45));
        // "7:30", and a number cleared.
        assert_eq!(turned((20, 0), &[press(hour, middle), vec![text("7"), text(":"), vec![], text("3"), text("0"), vec![]]].concat()), (7, 30));
        let clear = egui::Event::Key { key: egui::Key::Backspace, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        assert_eq!(turned((20, 5), &[press(hour, middle), vec![vec![clear]]].concat()), (0, 5));
        // Not an hour: the second digit starts over.
        assert_eq!(turned((20, 0), &[press(hour, middle), vec![text("9"), text("9")]].concat()).0, 9);
        assert_eq!(turned((0, 10), &press(hour, 93.0)), (23, 10));
        assert_eq!(turned((23, 10), &press(hour, 11.0)), (0, 10));
        let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: Vec2::new(0.0, -1.0), modifiers: Default::default() };
        assert_eq!(turned((7, 10), &[vec![egui::Event::PointerMoved(egui::pos2(hour, middle))], vec![wheel], vec![]]), (6, 10));
    }

    #[test]
    fn the_days_by_name() {
        // The weekday names come from the current language, so take turns with the
        // other language tests and pin one — otherwise a parallel test flips the
        // global language mid-run and the names come out mixed.
        let _turn = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        crate::i18n::set_language("pt-BR");
        assert_eq!(days_text(WEEKDAYS), t("alarm.weekdays"));
        let names = weekdays();
        assert_eq!(names.len(), 7);
        assert_eq!(days_text(0b100_0001), format!("{}, {}", names[0], names[6]));
        crate::i18n::set_language("en");
    }
}
