//! The admin BI ("Painel (BI)") on `GET /api/admin/analytics/v2` (docs/analytics.md), the same
//! screen as the web's `BiDashboard`: one row of filters (server, period) above everything, KPIs
//! compared with the period right before, activity per day with that period beside it, the
//! weekday × hour heatmap, rankings, who is online.
//!
//! Charts follow the dataviz rules: one y-axis, 2px lines, the brand as the one data color and the
//! previous period in neutral gray, a one-hue ramp for the heatmap, values in text colors, a hover
//! tooltip on every mark and the same numbers as a table or in words.

use crate::widgets::Tip as _;
use chrono::{Datelike, Duration as Days, NaiveDate, TimeZone, Utc};
use dissonance_core::cmd::AnalyticsFilters;
use dissonance_core::models::{Analytics, AnalyticsServer, DailyPoint, Kpi, RankRow};
use dissonance_core::Cmd;
use egui::{epaint::Mesh, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense, Shape, Stroke, Ui, Vec2};
use std::time::{Duration, Instant};

use crate::app::DissonanceApp;
use crate::i18n::{t, tf, tn, DateStyle};
use crate::widgets::{Avatar, IconButton};
use crate::{icons, theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Days7,
    Days30,
    Days90,
    Month,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metric {
    Messages,
    ActiveUsers,
    VoiceMinutes,
    VoiceUsers,
    NewMembers,
    DirectMessages,
}

/// What the BI shows and the state of its controls.
pub struct BiState {
    pub preset: Preset,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub server: Option<AnalyticsServer>,
    pub server_query: String,
    /// When the query was last typed (the search waits for a pause) and what was last asked.
    pub query_edited: Option<Instant>,
    pub servers_found: Vec<AnalyticsServer>,
    pub custom_from: String,
    pub custom_to: String,
    pub metric: Metric,
    pub as_table: bool,
    /// The heatmap shows time in voice instead of messages.
    pub heat_voice: bool,
}

impl Default for BiState {
    fn default() -> Self {
        let (from, to) = preset_range(Preset::Days30, today());
        Self {
            preset: Preset::Days30,
            from,
            to,
            server: None,
            server_query: String::new(),
            query_edited: None,
            servers_found: Vec::new(),
            custom_from: from.to_string(),
            custom_to: to.to_string(),
            metric: Metric::Messages,
            as_table: false,
            heat_voice: false,
        }
    }
}

impl BiState {
    pub fn filters(&self) -> AnalyticsFilters {
        AnalyticsFilters { from: self.from.to_string(), to: self.to.to_string(), server_id: self.server.as_ref().map(|s| s.id.clone()) }
    }
}

/// Today in America/Sao_Paulo, the time zone of the server's aggregates (UTC−3 all year: Brazil
/// has had no daylight saving time since 2019).
pub fn today() -> NaiveDate {
    (Utc::now() - Days::hours(3)).date_naive()
}

pub fn preset_range(preset: Preset, today: NaiveDate) -> (NaiveDate, NaiveDate) {
    match preset {
        Preset::Days7 => (today - Days::days(6), today),
        Preset::Days30 | Preset::Custom => (today - Days::days(29), today),
        Preset::Days90 => (today - Days::days(89), today),
        Preset::Month => (today.with_day(1).unwrap_or(today), today),
    }
}

/// A typed-in period, put in order and kept within a year (the server's limit).
pub fn clamp_range(a: NaiveDate, b: NaiveDate) -> (NaiveDate, NaiveDate) {
    let (from, to) = if a <= b { (a, b) } else { (b, a) };
    if (to - from).num_days() + 1 > 366 { (to - Days::days(365), to) } else { (from, to) }
}

#[derive(Debug, PartialEq)]
pub enum Change {
    Up(i64),
    Down(i64),
    Same,
    New,
    None,
}

/// How `kpi.value` moved from `kpi.previous`, in whole percent.
pub fn change(kpi: &Kpi) -> Change {
    if kpi.previous == 0.0 {
        return if kpi.value == 0.0 { Change::None } else { Change::New };
    }
    let pct = ((kpi.value - kpi.previous) / kpi.previous * 100.0).round() as i64;
    match pct {
        0 => Change::Same,
        p if p > 0 => Change::Up(p),
        p => Change::Down(-p),
    }
}

/// "2 h 05 min" for minutes in voice.
pub fn minutes(m: u64) -> String {
    if m < 60 {
        return format!("{m} min");
    }
    let (h, rest) = (m / 60, m % 60);
    if rest == 0 { format!("{h} h") } else { format!("{h} h {rest:02} min") }
}

/// 1.2k / 3.4M for axis ticks.
fn compact(n: f64) -> String {
    let trim = |v: f64| if v >= 100.0 { format!("{v:.0}") } else { format!("{v:.1}").trim_end_matches(".0").to_string() };
    if n >= 1e6 {
        format!("{}M", trim(n / 1e6))
    } else if n >= 1e3 {
        format!("{}k", trim(n / 1e3))
    } else {
        format!("{n:.0}")
    }
}

/// `color` mixed into `base` by `amount` (0..1): the light end of a one-hue ramp.
pub fn mix(base: Color32, color: Color32, amount: f32) -> Color32 {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * amount).round() as u8;
    Color32::from_rgb(m(base.r(), color.r()), m(base.g(), color.g()), m(base.b(), color.b()))
}

fn day_label(iso: &str) -> String {
    NaiveDate::parse_from_str(iso, "%Y-%m-%d")
        .ok()
        .and_then(|d| Utc.from_utc_datetime(&d.and_hms_opt(12, 0, 0)?).into())
        .map(|d: chrono::DateTime<Utc>| crate::i18n::date(&d, DateStyle::DayMonthNumeric))
        .unwrap_or_else(|| iso.to_string())
}

/// Short weekday names, Monday first (Jan 5, 2026 was a Monday).
fn weekdays() -> Vec<String> {
    (0..7)
        .map(|i| crate::i18n::date(&Utc.with_ymd_and_hms(2026, 1, 5 + i, 12, 0, 0).unwrap(), DateStyle::WeekdayShort))
        .collect()
}

/// Averages and records of one daily series (web `periodStats`): the mean per day (days with zero
/// included), the day with the most (the first on a tie) and the weekday (1 = Monday) with the
/// highest mean. No peak nor weekday when every day is zero.
#[derive(Debug, PartialEq)]
pub struct PeriodStats {
    pub average: f64,
    pub peak: Option<(String, u64)>,
    pub best_weekday: Option<(u32, f64)>,
}

pub fn period_stats(points: &[(String, u64)]) -> PeriodStats {
    if points.is_empty() {
        return PeriodStats { average: 0.0, peak: None, best_weekday: None };
    }
    let total: u64 = points.iter().map(|(_, v)| v).sum();
    let mut peak: Option<(String, u64)> = None;
    let mut by_weekday = [(0u64, 0u32); 7];
    for (date, v) in points {
        if *v > 0 && peak.as_ref().is_none_or(|(_, best)| v > best) {
            peak = Some((date.clone(), *v));
        }
        if let Ok(d) = NaiveDate::parse_from_str(date, "%Y-%m-%d") {
            let w = d.weekday().number_from_monday() as usize - 1;
            by_weekday[w].0 += v;
            by_weekday[w].1 += 1;
        }
    }
    let mut best_weekday: Option<(u32, f64)> = None;
    for (i, (sum, days)) in by_weekday.iter().enumerate() {
        if *days == 0 {
            continue;
        }
        let avg = *sum as f64 / *days as f64;
        if avg > 0.0 && best_weekday.is_none_or(|(_, best)| avg > best) {
            best_weekday = Some((i as u32 + 1, avg));
        }
    }
    PeriodStats { average: total as f64 / points.len() as f64, peak, best_weekday }
}

/// The tip of a chart, painted at once beside the pointer. egui's tooltips wait for the pointer to
/// rest and hide while it moves: on a chart, where it is always moving, they never showed.
fn chart_tip(ui: &Ui, pointer: Pos2, text: &str) {
    let p = theme::pal();
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("bi_chart_tip")));
    let galley = painter.layout(text.to_string(), theme::strong_font(12.0), p.text, 280.0);
    let pad = Vec2::new(10.0, 6.0);
    let size = galley.size() + 2.0 * pad;
    let screen = ui.ctx().screen_rect();
    // Below and right of the pointer; flipped where it would leave the window.
    let mut at = pointer + Vec2::new(14.0, 16.0);
    if at.x + size.x > screen.right() - 4.0 {
        at.x = pointer.x - 14.0 - size.x;
    }
    if at.y + size.y > screen.bottom() - 4.0 {
        at.y = pointer.y - 12.0 - size.y;
    }
    let rect = Rect::from_min_size(at, size);
    painter.add(egui::Shadow { offset: [0, 6], blur: 14, spread: 0, color: Color32::from_black_alpha(if p.light { 36 } else { 110 }) }.as_shape(rect, crate::theme::cr(6)));
    painter.rect(rect, crate::theme::cr(6), p.rail, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
    painter.galley(rect.min + pad, galley, p.text);
}

// ---------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------

pub fn dashboard(app: &mut DissonanceApp, ui: &mut Ui, a: Option<&Analytics>) {
    let p = theme::pal();
    search_when_typing_pauses(app);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(t("admin.tab.dashboard")).font(theme::strong_font(20.0)).color(p.text));
            ui.label(RichText::new(t("analytics.bi.subtitle")).size(12.0).color(p.text_faint));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let tip = match app.admin_loaded_at {
                Some(at) => {
                    let when = chrono::Local::now() - chrono::Duration::from_std(at.elapsed()).unwrap_or_default();
                    tf("analytics.updatedAt", &[("time", &when.format("%H:%M").to_string())])
                }
                None => t("analytics.refreshNow").to_string(),
            };
            if ui.add(IconButton::new(icons::REFRESH_CW, &tip).size(30.0, 16.0)).clicked() {
                app.admin_loaded_at = None;
            }
            if app.admin_loading {
                ui.spinner();
            }
        });
    });
    filters(app, ui);

    let Some(a) = a else {
        if app.admin_error.is_none() {
            ui.label(theme::muted(t("analytics.loading")));
        }
        return;
    };
    let platform = a.server.is_none();
    if let Some(from) = a.rolled_up_from.as_deref().filter(|f| a.period.from.as_str() < *f) {
        ui.label(RichText::new(tf("analytics.bi.historyPending", &[("date", &day_label(from))])).size(12.0).color(p.text_muted));
    }

    kpis(ui, a, platform);
    let wide = ui.available_width() > 900.0;
    if wide {
        let total = ui.available_width();
        let gap = 12.0;
        let main_w = (total - gap) * 2.0 / 3.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.vertical(|ui| {
                ui.set_width(main_w);
                daily(app, ui, a, platform);
                heatmap(app, ui, a);
            });
            ui.vertical(|ui| {
                ui.set_width(total - main_w - gap);
                online(app, ui, a);
                voice_channels(ui, a, platform);
                voice_people(ui, a);
            });
        });
    } else {
        daily(app, ui, a, platform);
        online(app, ui, a);
        heatmap(app, ui, a);
        voice_channels(ui, a, platform);
        voice_people(ui, a);
    }

    let channel_rows: Vec<Row> = a
        .top_channels
        .iter()
        .map(|c| Row { label: if c.deleted { t("analytics.bi.deleted").to_string() } else { format!("#{}", c.name) }, sub: if platform { c.server.clone() } else { String::new() }, value: c.messages, shown: c.messages.to_string() })
        .collect();
    let people_rows: Vec<Row> = a
        .top_users
        .iter()
        .map(|u| Row { label: name_or_deleted(u), sub: tf("analytics.bi.activeDays", &[("n", &u.active_days.to_string())]), value: u.messages, shown: u.messages.to_string() })
        .collect();
    let server_rows: Vec<Row> = a
        .top_servers
        .iter()
        .map(|s| Row {
            label: name_or_deleted(s),
            sub: format!("{}: {} · {}", t("analytics.bi.kpi.activeUsers"), s.active_users, tf("analytics.bi.membersCount", &[("n", &s.members.to_string())])),
            value: s.messages,
            shown: s.messages.to_string(),
        })
        .collect();
    let game_rows: Vec<Row> = a
        .top_games
        .iter()
        .map(|g| Row { label: g.name.clone(), sub: tn("analytics.players", g.players as i64, &[]), value: g.total_seconds, shown: tf("game.hours", &[("h", &format!("{:.0}", g.total_seconds as f64 / 3600.0))]) })
        .collect();
    ui.columns(2, |c| {
        ranking(&mut c[0], t("analytics.topChannels"), &channel_rows, None);
        ranking(&mut c[1], t("analytics.topPeople"), &people_rows, None);
    });
    ui.columns(2, |c| {
        if platform {
            ranking(&mut c[0], t("analytics.topServers"), &server_rows, None);
            ranking(&mut c[1], t("analytics.topGames"), &game_rows, Some(t("analytics.noGames")));
        } else {
            ranking(&mut c[0], t("analytics.topGames"), &game_rows, Some(t("analytics.noGames")));
        }
    });
    totals(ui, a);
    ui.label(RichText::new(t("analytics.bi.note")).size(11.0).color(p.text_faint));
}

fn name_or_deleted(r: &RankRow) -> String {
    if r.deleted || r.name.is_empty() { t("analytics.bi.deleted").to_string() } else { r.name.clone() }
}

fn card(ui: &mut Ui, title: &str, hint: Option<&str>, add: impl FnOnce(&mut Ui)) {
    let p = theme::pal();
    Frame::NONE
        .fill(p.panel_bg)
        .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4)))
        .corner_radius(crate::theme::cr(8))
        .inner_margin(Margin::same(16))
        .outer_margin(Margin { bottom: 12, ..Margin::ZERO })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(RichText::new(title.to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
            if let Some(hint) = hint {
                ui.label(RichText::new(hint).size(12.0).color(p.text_faint));
            }
            add(ui);
        });
}

// ---------------------------------------------------------------------------
// Filters
// ---------------------------------------------------------------------------

fn reload(app: &mut DissonanceApp) {
    app.admin_loaded_at = None;
}

fn search_when_typing_pauses(app: &mut DissonanceApp) {
    if app.admin_bi.query_edited.is_some_and(|at| at.elapsed() > Duration::from_millis(250)) {
        app.admin_bi.query_edited = None;
        let _ = app.cmd_tx.send(Cmd::SearchAnalyticsServers { query: app.admin_bi.server_query.trim().to_string() });
    }
}

fn filters(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        // Server: a search, not a list of every server (there may be thousands).
        let name = app.admin_bi.server.as_ref().map(|s| s.name.clone()).unwrap_or_else(|| t("analytics.bi.allServers").to_string());
        let button = egui::Button::new(RichText::new(format!("{}  {name}  {}", icons::SERVER, icons::CHEVRON_DOWN)).size(12.5).color(p.text))
            .fill(p.main_bg)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(crate::theme::cr(6))
            .min_size(Vec2::new(0.0, 28.0));
        let resp = ui.add(button).tip(t("analytics.bi.server"));
        let popup = ui.make_persistent_id("bi_server_filter");
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
            // The most active servers before anything is typed.
            let _ = app.cmd_tx.send(Cmd::SearchAnalyticsServers { query: app.admin_bi.server_query.trim().to_string() });
        }
        egui::popup::popup_below_widget(ui, popup, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
            ui.set_width(280.0);
            let edit = ui.add(egui::TextEdit::singleline(&mut app.admin_bi.server_query).hint_text(t("analytics.bi.searchServer")).desired_width(f32::INFINITY));
            edit.request_focus();
            if edit.changed() {
                app.admin_bi.query_edited = Some(Instant::now());
                ui.ctx().request_repaint_after(Duration::from_millis(260));
            }
            let mut picked: Option<Option<AnalyticsServer>> = None;
            ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                if ui.selectable_label(app.admin_bi.server.is_none(), t("analytics.bi.allServers")).clicked() {
                    picked = Some(None);
                }
                for s in &app.admin_bi.servers_found {
                    let selected = app.admin_bi.server.as_ref().is_some_and(|x| x.id == s.id);
                    if ui.selectable_label(selected, &s.name).clicked() {
                        picked = Some(Some(s.clone()));
                    }
                }
                if app.admin_bi.servers_found.is_empty() && !app.admin_bi.server_query.trim().is_empty() {
                    ui.label(theme::muted(t("analytics.bi.noServerFound")));
                }
            });
            if let Some(choice) = picked {
                app.admin_bi.server = choice;
                ui.memory_mut(|m| m.close_popup());
                reload(app);
            }
        });

        // Period: the usual ranges in one click, or two dates.
        Frame::NONE.fill(p.main_bg).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(crate::theme::cr(6)).inner_margin(Margin::same(2)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                for (preset, key) in [
                    (Preset::Days7, "analytics.bi.preset.7d"),
                    (Preset::Days30, "analytics.bi.preset.30d"),
                    (Preset::Days90, "analytics.bi.preset.90d"),
                    (Preset::Month, "analytics.bi.preset.month"),
                    (Preset::Custom, "analytics.bi.preset.custom"),
                ] {
                    let active = app.admin_bi.preset == preset;
                    let b = egui::Button::new(RichText::new(t(key)).font(theme::strong_font(12.0)).color(if active { p.accent_text } else { p.text_muted }))
                        .fill(if active { p.accent } else { Color32::TRANSPARENT })
                        .corner_radius(crate::theme::cr(5))
                        .min_size(Vec2::new(0.0, 24.0));
                    if ui.add(b).clicked() && !active {
                        app.admin_bi.preset = preset;
                        if preset != Preset::Custom {
                            let (from, to) = preset_range(preset, today());
                            app.admin_bi.from = from;
                            app.admin_bi.to = to;
                            reload(app);
                        }
                        app.admin_bi.custom_from = app.admin_bi.from.to_string();
                        app.admin_bi.custom_to = app.admin_bi.to.to_string();
                    }
                }
            });
        });
        if app.admin_bi.preset == Preset::Custom {
            ui.label(RichText::new(t("analytics.bi.from")).size(12.0).color(p.text_muted));
            let a = ui.add(egui::TextEdit::singleline(&mut app.admin_bi.custom_from).desired_width(90.0).hint_text("2026-10-01"));
            ui.label(RichText::new(t("analytics.bi.to")).size(12.0).color(p.text_muted));
            let b = ui.add(egui::TextEdit::singleline(&mut app.admin_bi.custom_to).desired_width(90.0).hint_text("2026-10-31"));
            if a.changed() || b.changed() {
                let parse = |s: &str| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok();
                if let (Some(from), Some(to)) = (parse(&app.admin_bi.custom_from), parse(&app.admin_bi.custom_to)) {
                    let (from, to) = clamp_range(from, to.min(today()));
                    if (from, to) != (app.admin_bi.from, app.admin_bi.to) {
                        app.admin_bi.from = from;
                        app.admin_bi.to = to;
                        reload(app);
                    }
                }
            }
        }
    });
}

// ---------------------------------------------------------------------------
// KPIs
// ---------------------------------------------------------------------------

fn kpis(ui: &mut Ui, a: &Analytics, platform: bool) {
    let k = &a.kpis;
    let num = |v: f64| format!("{v:.0}");
    let mut tiles: Vec<(String, Kpi, String, String)> = vec![
        (t("analytics.bi.kpi.messages").into(), k.messages, num(k.messages.value), num(k.messages.previous)),
        (t("analytics.bi.kpi.activeUsers").into(), k.active_users, num(k.active_users.value), num(k.active_users.previous)),
        (t("analytics.bi.kpi.avgDailyActive").into(), k.avg_daily_active, format!("{:.1}", k.avg_daily_active.value), format!("{:.1}", k.avg_daily_active.previous)),
        (t(if platform { "analytics.bi.kpi.signups" } else { "analytics.bi.kpi.newMembers" }).into(), k.new_members, num(k.new_members.value), num(k.new_members.previous)),
        (t("analytics.bi.kpi.voiceTime").into(), k.voice_minutes, minutes(k.voice_minutes.value as u64), minutes(k.voice_minutes.previous as u64)),
        (t("analytics.bi.kpi.voiceUsers").into(), k.voice_users, num(k.voice_users.value), num(k.voice_users.previous)),
    ];
    if let (true, Some(dms)) = (platform, k.direct_messages) {
        tiles.push((t("analytics.bi.kpi.directMessages").into(), dms, num(dms.value), num(dms.previous)));
    }
    let cols = if ui.available_width() > 900.0 { 4 } else { 2 };
    for row in tiles.chunks(cols) {
        ui.columns(cols, |c| {
            for (i, (label, kpi, shown, previous)) in row.iter().enumerate() {
                kpi_tile(&mut c[i], label, kpi, shown, previous);
            }
        });
    }
}

/// The number, and how it moved: an arrow and words, never color alone.
fn kpi_tile(ui: &mut Ui, label: &str, kpi: &Kpi, shown: &str, previous: &str) {
    let p = theme::pal();
    let (icon, tone, text) = match change(kpi) {
        Change::Up(n) => (icons::ARROW_UP_RIGHT, p.text_success, tf("analytics.bi.change.up", &[("percent", &n.to_string())])),
        Change::Down(n) => (icons::ARROW_DOWN_RIGHT, p.red, tf("analytics.bi.change.down", &[("percent", &n.to_string())])),
        Change::Same => (icons::MINUS, p.text_faint, t("analytics.bi.change.same").to_string()),
        Change::New => (icons::MINUS, p.text_faint, t("analytics.bi.change.new").to_string()),
        Change::None => (icons::MINUS, p.text_faint, t("analytics.bi.change.none").to_string()),
    };
    Frame::NONE
        .fill(p.panel_bg)
        .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4)))
        .corner_radius(crate::theme::cr(8))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(RichText::new(label.to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
            ui.label(RichText::new(shown).font(theme::strong_font(24.0)).color(p.text));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new(icon).size(13.0).color(tone));
                ui.label(RichText::new(text).size(12.0).color(p.text_muted));
            })
            .response
            .tip(format!("{}: {previous}", t("analytics.bi.daily.previous")));
        });
}

// ---------------------------------------------------------------------------
// Activity per day
// ---------------------------------------------------------------------------

fn metric_value(m: Metric, d: &DailyPoint) -> u64 {
    match m {
        Metric::Messages => d.messages,
        Metric::ActiveUsers => d.active_users,
        Metric::VoiceMinutes => d.voice_minutes,
        Metric::VoiceUsers => d.voice_users,
        Metric::NewMembers => d.new_members,
        Metric::DirectMessages => d.direct_messages.unwrap_or(0),
    }
}

fn metric_label(m: Metric, platform: bool) -> &'static str {
    match m {
        Metric::Messages => t("analytics.bi.kpi.messages"),
        Metric::ActiveUsers => t("analytics.bi.kpi.activeUsers"),
        Metric::VoiceMinutes => t("analytics.bi.kpi.voiceTime"),
        Metric::VoiceUsers => t("analytics.bi.kpi.voiceUsers"),
        Metric::NewMembers => t(if platform { "analytics.bi.kpi.signups" } else { "analytics.bi.kpi.newMembers" }),
        Metric::DirectMessages => t("analytics.bi.kpi.directMessages"),
    }
}

fn daily(app: &mut DissonanceApp, ui: &mut Ui, a: &Analytics, platform: bool) {
    let p = theme::pal();
    let mut metrics = vec![Metric::Messages, Metric::ActiveUsers, Metric::VoiceMinutes, Metric::VoiceUsers, Metric::NewMembers];
    if platform {
        metrics.push(Metric::DirectMessages);
    }
    if !metrics.contains(&app.admin_bi.metric) {
        app.admin_bi.metric = Metric::Messages;
    }
    let metric = app.admin_bi.metric;
    let fmt = |v: u64| if metric == Metric::VoiceMinutes { minutes(v) } else { v.to_string() };
    card(ui, t("analytics.bi.daily.title"), None, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for m in &metrics {
                let active = *m == metric;
                let b = egui::Button::new(RichText::new(metric_label(*m, platform)).font(theme::strong_font(12.0)).color(if active { p.accent_text } else { p.text_muted }))
                    .fill(if active { p.accent } else { p.main_bg })
                    .corner_radius(crate::theme::cr(6))
                    .min_size(Vec2::new(0.0, 26.0));
                if ui.add(b).clicked() {
                    app.admin_bi.metric = *m;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = t(if app.admin_bi.as_table { "analytics.bi.daily.showChart" } else { "analytics.bi.daily.showTable" });
                if ui.link(RichText::new(label).size(12.0).color(p.link)).clicked() {
                    app.admin_bi.as_table = !app.admin_bi.as_table;
                }
            });
        });
        let current: Vec<u64> = a.daily.iter().map(|d| metric_value(metric, d)).collect();
        let previous: Vec<u64> = a.previous_daily.iter().map(|d| metric_value(metric, d)).collect();
        stats_line(ui, a, &current, metric);
        if app.admin_bi.as_table {
            ScrollArea::vertical().id_salt("bi_daily_table").max_height(260.0).show(ui, |ui| {
                egui::Grid::new("bi_daily_grid").striped(true).num_columns(3).spacing([24.0, 6.0]).show(ui, |ui| {
                    for h in ["analytics.bi.daily.day", "analytics.bi.daily.current", "analytics.bi.daily.previous"] {
                        ui.label(RichText::new(t(h)).font(theme::strong_font(12.0)).color(p.text_faint));
                    }
                    ui.end_row();
                    for (i, d) in a.daily.iter().enumerate() {
                        ui.label(RichText::new(day_label(&d.date)).size(12.0).color(p.text_muted));
                        ui.label(RichText::new(fmt(current[i])).font(theme::strong_font(12.0)).color(p.text));
                        ui.label(RichText::new(previous.get(i).map(|v| fmt(*v)).unwrap_or_else(|| "—".into())).size(12.0).color(p.text_muted));
                        ui.end_row();
                    }
                });
            });
        } else {
            let labels: Vec<String> = a.daily.iter().map(|d| day_label(&d.date)).collect();
            let prev_labels: Vec<String> = a.previous_daily.iter().map(|d| day_label(&d.date)).collect();
            line_chart(ui, &current, &previous, &labels, &prev_labels, &fmt);
        }
    });
}

/// The current period as a line over a faint area, the period before as a gray line on top (day 1
/// with day 1), one y-axis, a crosshair tooltip with both values.
fn line_chart(ui: &mut Ui, values: &[u64], previous: &[u64], labels: &[String], prev_labels: &[String], fmt: &dyn Fn(u64) -> String) {
    let p = theme::pal();
    let series = p.accent;
    let gray = p.text_faint;
    // Legend (two series).
    ui.horizontal(|ui| {
        for (color, key) in [(series, "analytics.bi.daily.current"), (gray, "analytics.bi.daily.previous")] {
            let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 4.0), Sense::hover());
            ui.painter().rect_filled(r, crate::theme::cr(2), color);
            ui.label(RichText::new(t(key)).size(12.0).color(p.text_muted));
            ui.add_space(8.0);
        }
    });
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 220.0), Sense::hover());
    if values.is_empty() {
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, t("analytics.noData"), FontId::proportional(12.0), p.text_faint);
        return;
    }
    let plot = Rect::from_min_max(rect.min + Vec2::new(36.0, 8.0), rect.max - Vec2::new(8.0, 22.0));
    let max = values.iter().chain(previous).copied().max().unwrap_or(0).max(4) as f32;
    let grid = Stroke::new(1.0_f32, p.border.gamma_multiply(0.45));
    for i in 0..=4 {
        let y = plot.bottom() - plot.height() * i as f32 / 4.0;
        ui.painter().hline(plot.x_range(), y, grid);
        ui.painter().text(egui::pos2(plot.left() - 6.0, y), Align2::RIGHT_CENTER, compact((max * i as f32 / 4.0).round() as f64), FontId::proportional(10.0), p.text_faint);
    }
    let n = values.len().max(previous.len()).max(2);
    let x = |i: usize| plot.left() + plot.width() * i as f32 / (n - 1) as f32;
    let y = |v: u64| plot.bottom() - plot.height() * v as f32 / max;
    let points = |vs: &[u64]| -> Vec<Pos2> { vs.iter().enumerate().map(|(i, v)| egui::pos2(x(i), y(*v))).collect() };
    let cur = points(values);

    // Area under the current line: a strip of quads down to the baseline.
    let mut mesh = Mesh::default();
    let fill = mix(p.panel_bg, series, 0.14);
    for w in cur.windows(2) {
        let base = mesh.vertices.len() as u32;
        for pt in [w[0], w[1], egui::pos2(w[1].x, plot.bottom()), egui::pos2(w[0].x, plot.bottom())] {
            mesh.colored_vertex(pt, fill);
        }
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    ui.painter().add(Shape::mesh(mesh));
    ui.painter().add(Shape::line(cur.clone(), Stroke::new(2.0_f32, series)));
    // The period before on top: under the area it would hide wherever it runs lower.
    if !previous.is_empty() {
        ui.painter().add(Shape::line(points(previous), Stroke::new(2.0_f32, gray)));
    }

    // X labels, about six.
    let every = (values.len() / 6).max(1);
    for (i, l) in labels.iter().enumerate() {
        if i % every == 0 {
            ui.painter().text(egui::pos2(x(i), plot.bottom() + 5.0), Align2::CENTER_TOP, l, FontId::proportional(10.0), p.text_faint);
        }
    }

    // Crosshair and tooltip at the nearest day.
    if let Some(pos) = resp.hover_pos().filter(|pos| plot.expand(4.0).contains(*pos)) {
        let i = (((pos.x - plot.left()) / plot.width()) * (n - 1) as f32).round().clamp(0.0, (values.len() - 1) as f32) as usize;
        ui.painter().vline(x(i), plot.y_range(), Stroke::new(1.0_f32, p.text_faint));
        ui.painter().circle(cur[i], 4.0, series, Stroke::new(2.0_f32, p.panel_bg));
        let mut text = format!("{}: {}", labels.get(i).cloned().unwrap_or_default(), fmt(values[i]));
        if let Some(v) = previous.get(i) {
            text.push_str(&format!("\n{} ({}): {}", t("analytics.bi.daily.previous"), prev_labels.get(i).cloned().unwrap_or_default(), fmt(*v)));
        }
        chart_tip(ui, pos, &text);
    }
}

/// Averages and records of the series on the chart, in one line of words.
fn stats_line(ui: &mut Ui, a: &Analytics, values: &[u64], metric: Metric) {
    let p = theme::pal();
    let points: Vec<(String, u64)> = a.daily.iter().zip(values).map(|(d, v)| (d.date.clone(), *v)).collect();
    let s = period_stats(&points);
    // Minutes as "1 h 05 min"; counts with one decimal at most on an average.
    let fmt = |v: f64| {
        if metric == Metric::VoiceMinutes {
            minutes(v.round() as u64)
        } else {
            let r = (v * 10.0).round() / 10.0;
            if r.fract() == 0.0 { format!("{r:.0}") } else { format!("{r:.1}") }
        }
    };
    let names = weekdays();
    let mut parts = vec![tf("analytics.bi.stats.average", &[("value", &fmt(s.average))])];
    if let Some((day, v)) = &s.peak {
        parts.push(tf("analytics.bi.stats.peak", &[("value", &fmt(*v as f64)), ("day", &day_label(day))]));
    }
    if let Some((w, avg)) = s.best_weekday {
        parts.push(tf("analytics.bi.stats.bestWeekday", &[("weekday", &names[(w.clamp(1, 7) - 1) as usize]), ("value", &fmt(avg))]));
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 20.0;
        for part in parts {
            ui.label(RichText::new(part).size(12.0).color(p.text_muted));
        }
    });
}

// ---------------------------------------------------------------------------
// Heatmap
// ---------------------------------------------------------------------------

fn heatmap(app: &mut DissonanceApp, ui: &mut Ui, a: &Analytics) {
    let p = theme::pal();
    let voice = app.admin_bi.heat_voice;
    let hint = t(if voice { "analytics.bi.heatmap.voiceHint" } else { "analytics.bi.heatmap.hint" });
    card(ui, t("analytics.bi.heatmap.title"), Some(hint), |ui| {
        // Messages or time in voice: the same grid.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (v, key) in [(false, "analytics.bi.kpi.messages"), (true, "analytics.bi.kpi.voiceTime")] {
                let active = v == voice;
                let b = egui::Button::new(RichText::new(t(key)).font(theme::strong_font(12.0)).color(if active { p.accent_text } else { p.text_muted }))
                    .fill(if active { p.accent } else { p.main_bg })
                    .corner_radius(crate::theme::cr(6))
                    .min_size(Vec2::new(0.0, 26.0));
                if ui.add(b).clicked() {
                    app.admin_bi.heat_voice = v;
                }
            }
        });
        let cells: Vec<(u32, u32, u64)> = if voice {
            a.voice_heatmap.iter().map(|c| (c.weekday, c.hour, c.minutes)).collect()
        } else {
            a.heatmap.iter().map(|c| (c.weekday, c.hour, c.messages)).collect()
        };
        let shown = |v: u64| if voice { minutes(v) } else { format!("{v} {}", t("analytics.bi.kpi.messages").to_lowercase()) };
        if cells.iter().all(|c| c.2 == 0) {
            ui.label(theme::muted(t(if voice { "analytics.bi.heatmap.noVoice" } else { "analytics.noMessages" })));
            return;
        }
        let names = weekdays();
        let value = |w: u32, h: u32| cells.iter().find(|c| c.0 == w && c.1 == h).map(|c| c.2).unwrap_or(0);
        let max = cells.iter().map(|c| c.2).max().unwrap_or(1).max(1) as f32;
        // One hue, from almost the card's own color (nothing) to the brand (the busiest hour).
        let ramp = |v: u64| {
            let f = v as f32 / max;
            if f < 0.5 { mix(mix(p.panel_bg, p.accent, 0.08), mix(p.panel_bg, p.accent, 0.45), f * 2.0) } else { mix(mix(p.panel_bg, p.accent, 0.45), p.accent, (f - 0.5) * 2.0) }
        };
        let label_w = 36.0;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 7.0 * 26.0 + 18.0), Sense::hover());
        let cell_w = (rect.width() - label_w) / 24.0;
        let cell_h = 26.0;
        let mut hovered = None;
        for w in 1..=7u32 {
            let top = rect.top() + (w - 1) as f32 * cell_h;
            ui.painter().text(egui::pos2(rect.left() + label_w - 8.0, top + cell_h / 2.0), Align2::RIGHT_CENTER, &names[(w - 1) as usize], FontId::proportional(11.0), p.text_faint);
            for h in 0..24u32 {
                let cell = Rect::from_min_size(egui::pos2(rect.left() + label_w + h as f32 * cell_w, top), Vec2::new(cell_w, cell_h)).shrink(1.0);
                let v = value(w, h);
                ui.painter().rect_filled(cell, crate::theme::cr(3), ramp(v));
                if let Some(pos) = resp.hover_pos().filter(|pos| cell.contains(*pos)) {
                    ui.painter().rect_stroke(cell, crate::theme::cr(3), Stroke::new(1.0_f32, p.text), egui::StrokeKind::Inside);
                    hovered = Some((w, h, v, pos));
                }
            }
        }
        for h in (0..24).step_by(3) {
            ui.painter().text(egui::pos2(rect.left() + label_w + (h as f32 + 0.5) * cell_w, rect.top() + 7.0 * cell_h + 4.0), Align2::CENTER_TOP, format!("{h:02}"), FontId::proportional(10.0), p.text_faint);
        }
        if let Some((w, h, v, pos)) = hovered {
            chart_tip(ui, pos, &format!("{} {h:02}h: {}", names[(w - 1) as usize], shown(v)));
        }
        // Scale legend.
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("analytics.bi.heatmap.less")).size(11.0).color(p.text_faint));
            let (bar, _) = ui.allocate_exact_size(Vec2::new(120.0, 8.0), Sense::hover());
            for i in 0..24 {
                let seg = Rect::from_min_size(egui::pos2(bar.left() + bar.width() * i as f32 / 24.0, bar.top()), Vec2::new(bar.width() / 24.0 + 0.5, bar.height()));
                ui.painter().rect_filled(seg, CornerRadius::ZERO, ramp((max * i as f32 / 23.0) as u64));
            }
            ui.label(RichText::new(t("analytics.bi.heatmap.more")).size(11.0).color(p.text_faint));
        });
        if let Some(top) = cells.iter().filter(|c| c.2 > 0).max_by_key(|c| c.2) {
            let amount = if voice { minutes(top.2) } else { top.2.to_string() };
            let when = format!("{} {:02}h ({amount})", names[(top.0.clamp(1, 7) - 1) as usize], top.1);
            ui.label(RichText::new(tf("analytics.bi.heatmap.busiest", &[("when", &when)])).size(12.0).color(p.text_muted));
        }
    });
}

// ---------------------------------------------------------------------------
// Online, rankings, totals
// ---------------------------------------------------------------------------

fn online(app: &mut DissonanceApp, ui: &mut Ui, a: &Analytics) {
    let p = theme::pal();
    let hint = tf("analytics.inVoiceCount", &[("n", &a.online.in_voice.to_string())]);
    card(ui, &tf("analytics.onlineNowCount", &[("n", &a.online.total.to_string())]), Some(&hint), |ui| {
        ScrollArea::vertical().id_salt("bi_online").max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
            for u in &a.online.users {
                ui.horizontal(|ui| {
                    ui.add(Avatar::new(&u.display_name, &u.id, 24.0).url(super::media_url(app, u.avatar_url.as_deref())).status(crate::widgets::status_color(Some(&u.status)), p.panel_bg));
                    ui.label(RichText::new(&u.display_name).size(13.0).color(p.text));
                    if u.in_voice {
                        ui.label(RichText::new(icons::VOLUME_2).size(12.0).color(p.text_muted)).tip(t("analytics.inVoice"));
                    }
                });
            }
            if a.online.users.is_empty() {
                ui.label(theme::muted(t("analytics.nobodyOnline")));
            }
        });
    });
}

fn voice_channels(ui: &mut Ui, a: &Analytics, platform: bool) {
    let rows: Vec<Row> = a
        .top_voice_channels
        .iter()
        .map(|c| {
            let people = tf("analytics.bi.peopleCount", &[("n", &c.people.to_string())]);
            Row {
                label: name_or_deleted(c),
                sub: if platform && !c.server.is_empty() { format!("{} · {people}", c.server) } else { people },
                value: c.minutes,
                shown: minutes(c.minutes),
            }
        })
        .collect();
    ranking(ui, t("analytics.bi.topVoiceChannels"), &rows, None);
}

/// Who spent the most time in voice.
fn voice_people(ui: &mut Ui, a: &Analytics) {
    let rows: Vec<Row> = a
        .top_voice_users
        .iter()
        .map(|u| Row { label: name_or_deleted(u), sub: tf("analytics.bi.voiceDays", &[("n", &u.active_days.to_string())]), value: u.minutes, shown: minutes(u.minutes) })
        .collect();
    ranking(ui, t("analytics.bi.topVoiceUsers"), &rows, Some(t("analytics.bi.heatmap.noVoice")));
}

struct Row {
    label: String,
    sub: String,
    value: u64,
    shown: String,
}

/// Ranking bars: text first, one color for every list (a bar is a magnitude, not an identity).
fn ranking(ui: &mut Ui, title: &str, rows: &[Row], empty: Option<&str>) {
    let p = theme::pal();
    card(ui, title, None, |ui| {
        if rows.is_empty() {
            ui.label(theme::muted(empty.unwrap_or(t("analytics.noData"))));
            return;
        }
        let max = rows.iter().map(|r| r.value).max().unwrap_or(1).max(1);
        for (i, r) in rows.iter().enumerate() {
            ui.horizontal(|ui| {
                // The value keeps its room on the right; the name and its line are cut with "…"
                // to fit what is left (they used to run under the value).
                let value_w = ui.painter().layout_no_wrap(r.shown.clone(), theme::strong_font(12.0), p.text).size().x;
                let room = (ui.available_width() - value_w - 12.0).max(40.0);
                ui.allocate_ui_with_layout(Vec2::new(room, 18.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_max_width(room);
                    crate::widgets::cut_label(ui, egui::Label::new(RichText::new(format!("{}. {}", i + 1, r.label)).size(13.0).color(p.text)).truncate());
                    if !r.sub.is_empty() {
                        crate::widgets::cut_label(ui, egui::Label::new(RichText::new(format!("· {}", r.sub)).size(12.0).color(p.text_faint)).truncate());
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(&r.shown).font(theme::strong_font(12.0)).color(p.text));
                });
            });
            let (track, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
            ui.painter().rect_filled(track, crate::theme::cr(3), p.main_bg);
            let w = track.width() * r.value as f32 / max as f32;
            ui.painter().rect_filled(track.with_max_x(track.left() + w), crate::theme::cr(3), p.accent);
        }
    });
}

fn totals(ui: &mut Ui, a: &Analytics) {
    let p = theme::pal();
    let tt = &a.totals;
    let mut parts = Vec::new();
    if let Some(n) = tt.users {
        parts.push(tf("analytics.bi.users", &[("n", &n.to_string())]));
    }
    if let Some(n) = tt.members {
        parts.push(tf("analytics.bi.membersCount", &[("n", &n.to_string())]));
    }
    if let Some(n) = tt.servers {
        parts.push(tf("analytics.bi.serversCount", &[("n", &n.to_string())]));
    }
    parts.push(tf("analytics.bi.channels", &[("text", &tt.text_channels.to_string()), ("voice", &tt.voice_channels.to_string())]));
    parts.push(tf("analytics.bi.storage", &[("files", &tt.storage.files.to_string()), ("size", &super::human_size(tt.storage.bytes))]));
    card(ui, t("analytics.bi.now"), None, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 24.0;
            for part in parts {
                ui.label(RichText::new(part).size(13.0).color(p.text));
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn presets_end_today() {
        let today = d("2026-11-13");
        assert_eq!(preset_range(Preset::Days7, today), (d("2026-11-07"), today));
        assert_eq!(preset_range(Preset::Days30, today), (d("2026-10-15"), today));
        assert_eq!(preset_range(Preset::Month, today), (d("2026-11-01"), today));
        assert_eq!((today - preset_range(Preset::Days90, today).0).num_days() + 1, 90);
    }

    #[test]
    fn a_typed_period_is_ordered_and_capped_at_a_year() {
        assert_eq!(clamp_range(d("2026-11-12"), d("2026-11-01")), (d("2026-11-01"), d("2026-11-12")));
        let (from, to) = clamp_range(d("2020-01-01"), d("2026-11-12"));
        assert_eq!((to - from).num_days() + 1, 366);
    }

    #[test]
    fn describes_the_change() {
        assert_eq!(change(&Kpi { value: 150.0, previous: 100.0 }), Change::Up(50));
        assert_eq!(change(&Kpi { value: 75.0, previous: 100.0 }), Change::Down(25));
        assert_eq!(change(&Kpi { value: 4.5, previous: 4.5 }), Change::Same);
        assert_eq!(change(&Kpi { value: 3.0, previous: 0.0 }), Change::New);
        assert_eq!(change(&Kpi { value: 0.0, previous: 0.0 }), Change::None);
    }

    #[test]
    fn finds_the_average_the_peak_and_the_best_weekday() {
        // 2026-03-09 was a Monday.
        let pts: Vec<(String, u64)> = [("2026-03-09", 2), ("2026-03-10", 8), ("2026-03-11", 0), ("2026-03-16", 4), ("2026-03-17", 6)]
            .iter()
            .map(|(d, v)| (d.to_string(), *v))
            .collect();
        let s = period_stats(&pts);
        assert_eq!(s.average, 4.0);
        assert_eq!(s.peak, Some(("2026-03-10".to_string(), 8)));
        // Tuesdays: (8 + 6) / 2 = 7; Mondays: (2 + 4) / 2 = 3.
        assert_eq!(s.best_weekday, Some((2, 7.0)));
        // Nothing happened: no peak nor weekday; a tie keeps the first day.
        assert_eq!(period_stats(&[("2026-03-09".into(), 0)]), PeriodStats { average: 0.0, peak: None, best_weekday: None });
        assert_eq!(period_stats(&[]).peak, None);
        assert_eq!(period_stats(&[("2026-03-09".into(), 5), ("2026-03-10".into(), 5)]).peak.unwrap().0, "2026-03-09");
    }

    #[test]
    fn writes_minutes_as_hours_and_minutes() {
        assert_eq!(minutes(45), "45 min");
        assert_eq!(minutes(120), "2 h");
        assert_eq!(minutes(125), "2 h 05 min");
    }

    #[test]
    fn shortens_axis_numbers_and_mixes_colors() {
        assert_eq!(compact(950.0), "950");
        assert_eq!(compact(1500.0), "1.5k");
        assert_eq!(compact(3_400_000.0), "3.4M");
        let (a, b) = (Color32::from_rgb(0, 0, 0), Color32::from_rgb(200, 100, 50));
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, 0.5), Color32::from_rgb(100, 50, 25));
    }
}
