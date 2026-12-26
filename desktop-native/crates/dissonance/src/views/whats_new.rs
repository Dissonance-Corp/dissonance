//! "Novidades": what changed since this person last looked, once after an update, and again
//! from the profile menu (web `components/WhatsNew.tsx`, same releases and words). The
//! releases are the web's `lib/whatsNew.json`, baked in: a new one shows up with the update
//! that brings it. How to add one: docs/whats-new.md.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use egui::{Align, Align2, Color32, Context, FontId, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};

use crate::app::DissonanceApp;
use crate::i18n::{self, t};
use crate::widgets::{Btn, Tip as _};
use crate::{icons, theme};

const W: f32 = 480.0;
/// Someone away for long sees the latest ones, not everything.
const MAX_SHOWN: usize = 3;
const LIST: &str = include_str!("../../../../../frontend/src/lib/whatsNew.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    New,
    Fix,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
struct Item {
    key: String,
    kind: Kind,
    on: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Release {
    id: u32,
    /// YYYY-MM-DD.
    date: String,
    items: Vec<Item>,
}

fn releases() -> &'static [Release] {
    static ALL: OnceLock<Vec<Release>> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(LIST).expect("whatsNew.json"))
}

fn latest(all: &[Release]) -> u32 {
    all.iter().map(|r| r.id).max().unwrap_or(0)
}

/// The releases after `seen` that have something for this app, newest first.
fn unseen(all: &[Release], seen: u32) -> Vec<Release> {
    let mut list: Vec<Release> = all
        .iter()
        .filter(|r| r.id > seen)
        .map(|r| Release { items: r.items.iter().filter(|i| i.on.iter().any(|p| p == "desktop")).cloned().collect(), ..r.clone() })
        .filter(|r| !r.items.is_empty())
        .collect();
    list.sort_by_key(|r| std::cmp::Reverse(r.id));
    list.truncate(MAX_SHOWN);
    list
}

#[derive(Default)]
pub struct WhatsNewUi {
    /// The releases on screen; empty when it is closed.
    shown: Vec<Release>,
    /// Whose they are, to be marked seen when it closes (none when opened from the menu).
    user: Option<String>,
    /// The account it was already decided for, this run.
    checked: Option<String>,
    since: Option<Instant>,
}

impl WhatsNewUi {
    pub fn is_open(&self) -> bool {
        !self.shown.is_empty()
    }
}

/// The latest ones again (the profile menu).
pub fn open(app: &mut DissonanceApp) {
    app.whats_new.shown = unseen(releases(), 0);
    app.whats_new.user = None;
}

fn mark_seen(user: &str) {
    let user = user.to_string();
    dissonance_core::config::update(|c| {
        c.news_seen.insert(user, latest(releases()));
    });
}

/// Opens by itself, once, if something is unseen: a moment after the app is on screen, not
/// over a call nor another dialog's place (the tour, the settings).
pub fn maybe_open(app: &mut DissonanceApp) {
    let Some(me) = app.store.me().map(|m| m.id) else { return };
    if app.whats_new.checked.as_deref() == Some(me.as_str()) {
        return;
    }
    if app.tour.open || app.call_view || app.store.voice_session().is_some() {
        app.whats_new.since = None;
        return;
    }
    // Before the tour's own moment (900 ms), which marks it seen.
    if app.whats_new.since.get_or_insert_with(Instant::now).elapsed() < Duration::from_millis(600) {
        return;
    }
    app.whats_new.checked = Some(me.clone());
    if crate::shot::Shot::active() {
        // Screenshots: only when asked for, and never marked seen.
        if std::env::var("DISSONANCE_SCREEN").is_ok_and(|s| s == "whats-new") {
            open(app);
        }
        return;
    }
    let cfg = dissonance_core::config::Config::load();
    let seen = cfg.news_seen.get(&me).copied();
    // New here: the tour shows the app as it is now, so nothing is news to them.
    if seen.is_none() && !cfg.tour_seen.contains(&me) {
        mark_seen(&me);
        return;
    }
    app.whats_new.shown = unseen(releases(), seen.unwrap_or(0));
    app.whats_new.user = Some(me);
}

pub fn dialog(app: &mut DissonanceApp, ctx: &Context) {
    if !app.whats_new.is_open() {
        return;
    }
    let p = theme::pal();
    let shown = app.whats_new.shown.clone();
    let mut close = false;
    let tall = (ctx.screen_rect().height() * 0.88 - 170.0).max(160.0);
    // Web: `bg-black/70` behind, `shadow-[0_0_0_1px_#2B2D33,0_24px_60px_rgba(0,0,0,.5)]`; the ring
    // is that fixed color in every theme (in light it melts into the dimmed backdrop).
    let m = egui::Modal::new(egui::Id::new("whats_new"))
        .backdrop_color(Color32::from_black_alpha(178))
        .frame(
            Frame::NONE
                .fill(p.column)
                .corner_radius(theme::cr(18))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x2B, 0x2D, 0x33)))
                .shadow(egui::Shadow { offset: [0, 24], blur: 60, spread: 0, color: Color32::from_black_alpha(128) }),
        )
        .show(ctx, |ui| {
            ui.set_width(W);
            ui.spacing_mut().item_spacing.y = 0.0;
            let glow = ui.painter().add(egui::Shape::Noop);
            let header = Frame::NONE.inner_margin(Margin::same(16)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                    ui.painter().rect_filled(r, theme::cr(12), p.accent.gamma_multiply(0.2));
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::SPARKLES, FontId::proportional(20.0), p.accent);
                    ui.vertical(|ui| {
                        ui.set_width(W - 32.0 - 52.0 - 40.0);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(t("whatsNew.title")).font(theme::black_font(16.0)).line_height(Some(20.0)).color(p.text));
                        ui.label(RichText::new(t("whatsNew.subtitle")).size(12.0).line_height(Some(16.0)).color(p.text_faint));
                    });
                    close |= close_key(ui).clicked();
                });
            });
            ui.painter().set(glow, header_glow(header.response.rect, theme::cr(18).nw.into(), p.accent));
            line(ui);
            ScrollArea::vertical().max_height(tall).show(ui, |ui| {
                Frame::NONE.inner_margin(Margin::same(16)).show(ui, |ui| {
                    ui.set_width(W - 32.0);
                    for (i, release) in shown.iter().enumerate() {
                        if i > 0 {
                            ui.add_space(20.0);
                        }
                        notes(ui, release, shown.len() > 1);
                    }
                });
            });
            line(ui);
            Frame::NONE.inner_margin(Margin::same(16)).show(ui, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    close |= ui.add(Btn::primary(t("whatsNew.done")).large()).clicked();
                    // Where to find it again (web `text-[12px] leading-snug text-text-muted`).
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let hint = RichText::new(t("whatsNew.reopenHint")).size(12.0).line_height(Some(16.5)).color(p.text_faint);
                        ui.add(egui::Label::new(hint).wrap());
                    });
                });
            });
        });
    if close || m.should_close() {
        app.whats_new.shown.clear();
        if let Some(user) = app.whats_new.user.take() {
            mark_seen(&user);
        }
    }
}

fn line(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(W, 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, theme::pal().line);
}

/// The header's glow: the accent at 20% in the top left corner, fading out (web
/// `radial-gradient(120% 140% at 0% 0%, #7667F533, transparent 60%)`). A strip from the
/// dialog's rounded corner out to the gradient's edge, so nothing shows past the corner.
fn header_glow(rect: egui::Rect, corner: f32, accent: Color32) -> egui::Shape {
    let (rx, ry) = (rect.width() * 1.2 * 0.6, rect.height() * 1.4 * 0.6);
    let mut mesh = egui::Mesh::default();
    let steps = 24;
    for i in 0..=steps {
        let a = std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32;
        let (s, c) = a.sin_cos();
        let inner = rect.left_top() + Vec2::new(corner - corner * s, corner - corner * c);
        let outer = rect.left_top() + Vec2::new(rx * c, ry * s);
        mesh.colored_vertex(inner, accent.gamma_multiply(0.2));
        mesh.colored_vertex(outer, Color32::TRANSPARENT);
        if i > 0 {
            let k = 2 * i as u32;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k + 1, k);
        }
    }
    egui::Shape::mesh(mesh)
}

/// The ✕ on a dark square (web `size-7 rounded-lg bg-bg-primary`).
fn close_key(ui: &mut Ui) -> egui::Response {
    let p = theme::pal();
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    ui.painter().rect_filled(r, theme::cr(8), p.rail_bg);
    let fg = if resp.hovered() { p.text } else { p.text_muted };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::X, FontId::proportional(15.0), fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("common.close"))
}

/// The day in the app's language (noon: the same day in every time zone).
fn day(date: &str) -> String {
    match date.parse::<chrono::NaiveDate>().ok().and_then(|d| d.and_hms_opt(12, 0, 0)) {
        Some(at) => i18n::date(&at.and_utc(), i18n::DateStyle::Long),
        None => date.to_string(),
    }
}

/// One release: what is new, then what was fixed. The day only when there is more than one.
fn notes(ui: &mut Ui, release: &Release, dated: bool) {
    let p = theme::pal();
    if dated {
        ui.label(RichText::new(day(&release.date)).font(theme::bold_font(12.0)).line_height(Some(16.0)).color(p.text_muted));
        ui.add_space(8.0);
    }
    let mut first = true;
    for (kind, heading, icon, color) in
        [(Kind::New, t("whatsNew.new"), icons::SPARKLES, p.accent), (Kind::Fix, t("whatsNew.fixed"), icons::WRENCH, p.text_success)]
    {
        let items: Vec<&Item> = release.items.iter().filter(|i| i.kind == kind).collect();
        if items.is_empty() {
            continue;
        }
        if !std::mem::take(&mut first) {
            ui.add_space(8.0);
        }
        ui.label(RichText::new(heading.to_uppercase()).font(theme::extrabold_font(11.0)).extra_letter_spacing(0.275).line_height(Some(16.0)).color(color));
        ui.add_space(8.0);
        for item in items {
            entry(ui, release.id, item, icon, color);
            ui.add_space(8.0);
        }
    }
}

fn entry(ui: &mut Ui, id: u32, item: &Item, icon: &str, color: Color32) {
    let p = theme::pal();
    Frame::NONE.fill(p.rail_bg).corner_radius(theme::cr(12)).inner_margin(Margin::same(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.label(RichText::new(icon).size(16.0).color(color));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let text = |part: &str| i18n::lookup(&format!("whatsNew.{id}.{}.{part}", item.key)).unwrap_or_default();
                // Web `text-sm` (20 px lines), then `text-[13px] leading-snug text-text-muted`.
                ui.add(egui::Label::new(RichText::new(text("title")).font(theme::bold_font(14.0)).line_height(Some(20.0)).color(p.text)).wrap());
                ui.add(egui::Label::new(RichText::new(text("body")).size(13.0).line_height(Some(18.0)).color(p.text_faint)).wrap());
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_reads_and_every_item_has_its_texts() {
        let all = releases();
        assert!(all.windows(2).all(|w| w[0].id > w[1].id), "newest first, ids growing");
        for r in all {
            assert!(!r.items.is_empty() && r.date.parse::<chrono::NaiveDate>().is_ok());
            for i in &r.items {
                assert!(!i.on.is_empty() && i.on.iter().all(|p| p == "web" || p == "desktop"), "{}", i.key);
                for part in ["title", "body"] {
                    let key = format!("whatsNew.{}.{}.{part}", r.id, i.key);
                    assert!(i18n::lookup(&key).is_some(), "a text for {key}");
                }
            }
        }
    }

    #[test]
    fn only_what_came_after_and_is_for_this_app() {
        let release = |id: u32, on: &str| Release {
            id,
            date: "2026-11-24".into(),
            items: vec![Item { key: "x".into(), kind: Kind::New, on: vec![on.into()] }],
        };
        let all = [release(6, "desktop"), release(5, "web"), release(4, "desktop"), release(3, "desktop"), release(2, "desktop")];
        let ids = |seen| unseen(&all, seen).iter().map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(ids(3), [6, 4]);
        assert_eq!(ids(0), [6, 4, 3], "at most a few");
        assert!(ids(6).is_empty());
        assert_eq!(latest(&all), 6);
    }
}
