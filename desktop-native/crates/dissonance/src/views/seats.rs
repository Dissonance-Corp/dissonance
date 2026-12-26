//! The seats part of the server's Plan page (docs/hosting-plans.md): who pays for seats,
//! and, for whoever may buy, the form that leads to the payment provider's page. Shown only
//! where the instance charges for hosting. The web's twin is
//! `frontend/src/components/settings/SeatsSettings.tsx`.
//!
//! The payment happens in the browser, so this app can't see it end: while a checkout is
//! open it asks the server when its window comes back to the front, and when the person
//! says they paid. Being told by a browser proves nothing; the server asks the provider.

use crate::app::{Confirm, DissonanceApp, ToastKind};
use crate::i18n::{t, tf, tn, DateStyle};
use crate::widgets::{self, Btn, IconButton, Kind};
use crate::{icons, theme};
use dissonance_core::billing::{self, Billing, Subscription, Until};
use dissonance_core::models::ServerDetail;
use dissonance_core::{Cmd, CoreEvent};
use egui::{Align, Align2, FontId, Frame, Layout, RichText, Sense, Stroke, Ui, Vec2};
use std::time::{Duration, Instant};

/// For how long after a checkout opens the app asks about it on its own, each time its
/// window comes back to the front. After that only the person's own "check" asks.
const AUTO_CHECK_FOR: Duration = Duration::from_secs(30 * 60);

/// A checkout opened in the browser and not confirmed yet.
pub struct Waiting {
    /// Who started it: it is theirs alone.
    pub user_id: String,
    pub server_id: String,
    pub subscription_id: String,
    /// The provider's page, to open it again.
    pub url: String,
    pub since: Instant,
    /// The server is being asked about it.
    pub checking: bool,
}

/// The buy form of the Plan page, and the checkout it led to.
#[derive(Default)]
pub struct SeatsForm {
    /// The server the form's choices are for (they start over on another one).
    pub server_id: String,
    pub cycle: String,
    /// Kept as typed, so the field can be emptied on the way to another number.
    pub typed: String,
    /// A checkout was asked for and not answered yet.
    pub starting: bool,
    pub waiting: Option<Waiting>,
}

fn short_date(iso: &str) -> String {
    super::parse_time(&Some(iso.to_string())).map(|at| crate::i18n::date(&at, DateStyle::Medium)).unwrap_or_default()
}

fn money(cents: u64, currency: &str) -> String {
    billing::format_money(cents, currency, crate::i18n::current())
}

/// "R$ 14,70 per month": what is charged each cycle.
fn per_cycle(cycle: &str, amount: &str) -> String {
    tf(if cycle == "yearly" { "billing.total.yearly" } else { "billing.total.monthly" }, &[("amount", amount)])
}

/// The small uppercase title of a card (web `CARD_TITLE`).
fn card_title(text: &str) -> RichText {
    RichText::new(text.to_uppercase()).font(theme::strong_font(11.0)).color(theme::pal().text_faint)
}

/// Another account signed in here doesn't see, or ask about, a checkout it didn't start.
fn forget_anothers(app: &mut DissonanceApp) {
    let me = app.store.me().map(|me| me.id);
    if app.seats.waiting.as_ref().is_some_and(|w| Some(&w.user_id) != me.as_ref()) {
        app.seats.waiting = None;
    }
}

pub fn section(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, plan_name: &str) {
    let Some(billing) = app.store.billing(&detail.id) else { return };
    forget_anothers(app);

    // A rehearsal (BILLING=test): said before anything is bought.
    if billing.test_mode {
        warning_note(ui, t("billing.testMode"));
    }
    // Every member takes a seat: with fewer, the paid plan waits.
    if billing.seats_short > 0 {
        warning_note(ui, &tf("billing.seats.short", &[("missing", &billing.seats_short.to_string())]));
    }

    paying(app, ui, detail, &billing);
    if app.seats.waiting.as_ref().is_some_and(|w| w.server_id == detail.id) {
        waiting(app, ui);
    }
    if billing.can_buy {
        buy(app, ui, detail, &billing);
    } else if billing.selling && plan_name != "legacy" {
        // A legacy server has nothing to buy. Elsewhere a member waits for the owner to make
        // the server a paid one, and a guest from another instance can't buy at all.
        let why = t(if billing.owner_starts { "billing.buy.ownerStarts" } else { "billing.buy.guest" });
        ui.add(egui::Label::new(RichText::new(why).size(12.0).color(theme::pal().text_faint)).wrap_mode(egui::TextWrapMode::Wrap));
        ui.add_space(14.0);
    }
}

/// A yellow note across the page (the web's `role="note"` paragraphs).
fn warning_note(ui: &mut Ui, text: &str) {
    let yellow = theme::pal().text_warning;
    Frame::NONE
        .fill(yellow.gamma_multiply(0.06))
        .stroke(Stroke::new(1.0_f32, yellow.gamma_multiply(0.35)))
        .corner_radius(theme::cr(8))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(text).font(theme::strong_font(12.0)).color(yellow)).wrap_mode(egui::TextWrapMode::Wrap));
        });
    ui.add_space(14.0);
}

/// Who pays for seats: one row each, with the key that stops a renewal of mine.
fn paying(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, billing: &Billing) {
    let p = theme::pal();
    Frame::NONE.fill(p.column).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(theme::cr(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        let (head, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::hover());
        let y = head.top() + 20.0;
        ui.painter().text(egui::pos2(head.left() + 16.0, y), Align2::LEFT_CENTER, t("billing.seats.title").to_uppercase(), theme::strong_font(11.0), p.text_faint);
        let paid = tf("billing.seats.paid", &[("seats", &billing.seats.to_string())]);
        ui.painter().text(egui::pos2(head.right() - 16.0, y), Align2::RIGHT_CENTER, paid, theme::strong_font(12.0), p.text_muted);

        let mut any = false;
        for subscription in billing.paying() {
            any = true;
            subscription_row(app, ui, detail, subscription);
        }
        if !any {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 60.0), Sense::hover());
            ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, p.line));
            ui.painter().text(r.center(), Align2::CENTER_CENTER, t("billing.seats.none"), FontId::proportional(14.0), p.text_faint);
        }
    });
    ui.add_space(14.0);
}

fn status_label(status: &str) -> &'static str {
    match status {
        "active" => t("billing.status.active"),
        "cancelled" => t("billing.status.cancelled"),
        _ => t("billing.status.ended"),
    }
}

fn subscription_row(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, s: &Subscription) {
    let p = theme::pal();
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 60.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, p.line));
    let date = s.paid_until.as_deref().map(short_date).unwrap_or_default();

    // The right side first, so the texts know where to stop: the key that stops the
    // renewal (mine, while it renews), and the status before it.
    let mut right = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(16.0, 0.0))).layout(Layout::right_to_left(Align::Center)));
    right.spacing_mut().item_spacing.x = 12.0;
    if s.can_cancel() && right.add(Btn::new(t("billing.cancel.button"), Kind::DangerText)).clicked() {
        app.confirm = Some(Confirm::CancelRenewal(detail.id.clone(), s.id.clone(), date.clone()));
    }
    let active = s.status == "active";
    let (chip_bg, chip_fg) = if active { (p.text_success.gamma_multiply(0.15), p.text_success) } else { (p.rail, p.text_faint) };
    let galley = right.painter().layout_no_wrap(status_label(&s.status).to_uppercase(), theme::strong_font(11.0), chip_fg);
    let (chip, _) = right.allocate_exact_size(Vec2::new(galley.size().x + 12.0, 20.0), Sense::hover());
    right.painter().rect_filled(chip, theme::cr(4), chip_bg);
    right.painter().galley(egui::pos2(chip.left() + 6.0, chip.center().y - galley.size().y / 2.0), galley, chip_fg);

    let left = r.left() + 16.0;
    let max_w = (chip.left() - 12.0 - left).max(40.0);
    let who = if s.mine { t("billing.you").to_string() } else { s.payer_name.clone().unwrap_or_else(|| t("billing.someone").to_string()) };
    let mut sub = format!("{} · {}", tn("billing.seatCount", s.seats as i64, &[]), per_cycle(&s.cycle, &money(s.amount_cents, &s.currency)));
    match s.until() {
        Some((Until::Renews, _)) => sub.push_str(&format!(" · {}", tf("billing.paidUntil", &[("date", &date)]))),
        Some((Until::SeatsLast, _)) => sub.push_str(&format!(" · {}", tf("billing.seatsUntil", &[("date", &date)]))),
        None => {}
    }
    // A supporter's seats carry a tag after the name (web `billing.supporter`).
    let tag = s.supporter.then(|| ui.painter().layout_no_wrap(t("billing.supporter").to_uppercase(), theme::strong_font(10.0), p.text_brand));
    let tag_w = tag.as_ref().map_or(0.0, |g| g.size().x + 12.0 + 6.0);
    let who = widgets::elided(ui, &who, theme::strong_font(14.0), p.text, (max_w - tag_w).max(40.0));
    let who_w = who.size().x;
    ui.painter().galley(egui::pos2(left, r.top() + 22.0 - who.size().y / 2.0), who, p.text);
    if let Some(tag) = tag {
        let chip = egui::Rect::from_min_size(egui::pos2(left + who_w + 6.0, r.top() + 22.0 - 8.0), Vec2::new(tag.size().x + 12.0, 16.0));
        ui.painter().rect_filled(chip, theme::cr(4), p.accent.gamma_multiply(0.15));
        ui.painter().galley(egui::pos2(chip.left() + 6.0, chip.center().y - tag.size().y / 2.0), tag, p.text_brand);
    }
    let sub = widgets::elided(ui, &sub, FontId::proportional(12.0), p.text_faint, max_w);
    ui.painter().galley(egui::pos2(left, r.top() + 41.0 - sub.size().y / 2.0), sub, p.text_faint);
}

/// A checkout is open in the browser: what to do there, and the keys to ask about it, to
/// open its page again and to put the notice away.
fn waiting(app: &mut DissonanceApp, ui: &mut Ui) {
    let Some(w) = app.seats.waiting.as_ref() else { return };
    let (checking, server_id, subscription_id, url) = (w.checking, w.server_id.clone(), w.subscription_id.clone(), w.url.clone());
    let p = theme::pal();
    let (mut check, mut reopen, mut dismiss) = (false, false, false);
    super::frame::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(card_title(t("billing.wait.title")));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                dismiss = ui.add(IconButton::new(icons::X, t("common.close")).size(24.0, 14.0)).clicked();
            });
        });
        ui.add(egui::Label::new(RichText::new(t("billing.wait.body")).size(14.0).color(p.text_normal)).wrap_mode(egui::TextWrapMode::Wrap));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            check = ui.add(Btn::primary(t("billing.wait.check")).enabled(!checking)).clicked();
            reopen = ui.add(Btn::secondary(t("billing.wait.reopen"))).clicked();
            if checking {
                ui.spinner();
            }
        });
    });
    if dismiss {
        app.seats.waiting = None;
    } else if check {
        ask(app, &server_id, &subscription_id, false);
    } else if reopen {
        open(app, &url);
    }
}

fn buy(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, billing: &Billing) {
    let Some(first) = billing.prices.first() else { return };
    // The form starts over on another server, and when the price it chose is gone.
    if app.seats.server_id != detail.id || billing.price(&app.seats.cycle).is_none() {
        app.seats.server_id = detail.id.clone();
        app.seats.cycle = first.cycle.clone();
        app.seats.typed = billing.min_seats.to_string();
        app.seats.starting = false;
    }
    let p = theme::pal();
    // The owner buys; anyone else helps pay, as a supporter, and it unlocks nothing for them.
    let owner = app.store.me().is_some_and(|me| detail.owner_id.as_deref() == Some(me.id.as_str()));
    let cycle = app.seats.cycle.clone();
    let Some(price) = billing.price(&cycle).cloned() else { return };
    let seats = billing::seats_typed(&app.seats.typed, billing.min_seats, billing.max_seats);
    let busy = app.seats.starting;
    let mut submit = false;
    let mut read_terms = false;

    super::frame::card(ui, |ui| {
        ui.label(card_title(t(if owner { "billing.buy.title" } else { "billing.support.title" })));
        let hint = tf(if owner { "billing.buy.hint" } else { "billing.support.hint" }, &[("min", &billing.min_seats.to_string())]);
        ui.add(egui::Label::new(RichText::new(hint).size(14.0).color(p.text_normal)).wrap_mode(egui::TextWrapMode::Wrap));

        // One tile per cycle on sale; the chosen one in the accent.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let w = ((ui.available_width() - 8.0) / 2.0).floor();
            for option in &billing.prices {
                let chosen = option.cycle == cycle;
                let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 58.0), Sense::click());
                let border = if chosen { p.accent } else if resp.hovered() { p.border } else { p.line };
                let fill = if chosen { p.accent.gamma_multiply(0.10) } else { p.rail };
                ui.painter().rect(r, theme::cr(8), fill, Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
                let yearly = option.cycle == "yearly";
                let name = t(if yearly { "billing.cycle.yearly" } else { "billing.cycle.monthly" });
                let each = tf(if yearly { "billing.perSeat.yearly" } else { "billing.perSeat.monthly" }, &[("amount", &money(option.amount_cents, &option.currency))]);
                ui.painter().text(egui::pos2(r.left() + 12.0, r.top() + 21.0), Align2::LEFT_CENTER, name, theme::strong_font(14.0), p.text);
                let each = widgets::elided(ui, &each, FontId::proportional(12.0), p.text_faint, r.width() - 24.0);
                ui.painter().galley(egui::pos2(r.left() + 12.0, r.top() + 39.0 - each.size().y / 2.0), each, p.text_faint);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    app.seats.cycle = option.cycle.clone();
                }
            }
        });

        ui.add_space(2.0);
        ui.label(RichText::new(t("billing.buy.seatsLabel")).font(theme::strong_font(12.0)).color(p.text_faint));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            let field = super::server_settings::field_in_row_marked(ui, 112.0, &mut app.seats.typed, "", seats.is_none());
            if field.changed() {
                // Seats are whole numbers: anything else typed or pasted is dropped.
                app.seats.typed.retain(|c| c.is_ascii_digit());
                app.seats.typed.truncate(7);
            }
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = t(if busy { "billing.buy.opening" } else { "billing.buy.continue" });
                let clicked = ui.add(Btn::primary(label).enabled(seats.is_some() && !busy)).clicked();
                submit = (clicked || enter) && seats.is_some() && !busy;
                // What is left of the row: how many seats, and what they cost each cycle.
                if let Some(seats) = seats {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let mut job = egui::text::LayoutJob::default();
                        let count = format!("{} · ", tn("billing.seatCount", seats as i64, &[]));
                        job.append(&count, 0.0, egui::TextFormat::simple(FontId::proportional(14.0), p.text_muted));
                        let total = per_cycle(&cycle, &money(price.amount_cents.saturating_mul(seats), &price.currency));
                        job.append(&total, 0.0, egui::TextFormat::simple(theme::strong_font(14.0), p.text));
                        crate::widgets::cut_label(ui, egui::Label::new(job).truncate());
                    });
                }
            });
        });
        ui.add(egui::Label::new(RichText::new(t("billing.buy.providerNote")).size(12.0).color(p.text_faint)).wrap_mode(egui::TextWrapMode::Wrap));
        // What is being agreed to, where the instance publishes it.
        if billing.terms_link().is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new(t("billing.terms.note")).size(12.0).color(p.text_faint));
                let link = ui.add(egui::Label::new(RichText::new(t("billing.terms.link")).font(theme::strong_font(12.0)).color(p.text_brand)).sense(Sense::click()));
                if link.hovered() {
                    ui.painter().hline(link.rect.x_range(), link.rect.bottom() - 1.0, Stroke::new(1.0_f32, p.text_brand));
                }
                read_terms = link.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
            });
        }
    });
    if read_terms {
        if let Some(url) = billing.terms_link() {
            open(app, url);
        }
    }

    if let (true, Some(seats)) = (submit, seats) {
        app.seats.starting = true;
        let _ = app.cmd_tx.send(Cmd::StartCheckout { server_id: detail.id.clone(), cycle, seats });
    }
}

/// Opens the provider's page in the browser (screenshot runs open nothing).
fn open(app: &mut DissonanceApp, url: &str) {
    // Only a web address: what the server sends is not handed to the system as it is.
    if crate::shot::Shot::active() || !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    if let Err(e) = webbrowser::open(url) {
        app.toast(ToastKind::Error, tf("app.browserFailed", &[("error", &e.to_string())]));
    }
}

/// Asks the server about the open checkout.
fn ask(app: &mut DissonanceApp, server_id: &str, subscription_id: &str, quiet: bool) {
    if let Some(w) = app.seats.waiting.as_mut() {
        w.checking = true;
    }
    let _ = app.cmd_tx.send(Cmd::ConfirmPayment { server_id: server_id.to_string(), subscription_id: subscription_id.to_string(), quiet });
}

/// The window is at the front again: the person may be back from paying.
pub fn on_focus(app: &mut DissonanceApp) {
    forget_anothers(app);
    let Some(w) = app.seats.waiting.as_ref() else { return };
    if w.checking || w.since.elapsed() > AUTO_CHECK_FOR {
        return;
    }
    let (server_id, subscription_id) = (w.server_id.clone(), w.subscription_id.clone());
    ask(app, &server_id, &subscription_id, true);
}

/// What the server says about the checkout this app is waiting for. An unpaid one stays
/// open; any other answer ends the wait, and only seats that count are a payment.
fn answered(app: &mut DissonanceApp, subscription: &Subscription) {
    if subscription.pending() || app.seats.waiting.as_ref().is_none_or(|w| w.subscription_id != subscription.id) {
        return;
    }
    app.seats.waiting = None;
    // The form starts over: the server needs fewer seats now.
    app.seats.server_id.clear();
    if subscription.counts {
        app.toast_detail(ToastKind::Success, t("billing.return.confirmed"), tn("billing.seatCount", subscription.seats as i64, &[]));
    }
}

pub fn on_event(app: &mut DissonanceApp, event: &CoreEvent) {
    match event {
        CoreEvent::CheckoutStarted { server_id, subscription_id, url } => {
            app.seats.starting = false;
            app.seats.waiting = Some(Waiting {
                user_id: app.store.me().map(|me| me.id).unwrap_or_default(),
                server_id: server_id.clone(),
                subscription_id: subscription_id.clone(),
                url: url.clone(),
                since: Instant::now(),
                checking: false,
            });
            open(app, url);
        }
        CoreEvent::CheckoutFailed { message, .. } => {
            app.seats.starting = false;
            app.toast_detail(ToastKind::Error, t("billing.buy.failed"), message.clone());
        }
        CoreEvent::PaymentChecked { subscription_id, subscription, quiet, .. } => {
            let Some(w) = app.seats.waiting.as_mut().filter(|w| w.subscription_id == *subscription_id) else { return };
            w.checking = false;
            match subscription {
                Some(s) if !s.pending() => answered(app, s),
                // Asked by the app on its own: nothing to say while it is unpaid.
                _ if *quiet => {}
                Some(_) => app.toast_detail(ToastKind::Info, t("billing.return.pending"), t("billing.return.pendingBody")),
                None => app.toast_detail(ToastKind::Error, t("billing.return.failed"), t("billing.return.pendingBody")),
            }
        }
        // The provider may have told the server first: the page was read again.
        CoreEvent::BillingLoaded { server_id } => {
            let Some(w) = app.seats.waiting.as_ref().filter(|w| w.server_id == *server_id) else { return };
            let found = app.store.billing(server_id).and_then(|b| b.subscription(&w.subscription_id).cloned());
            if let Some(s) = found {
                answered(app, &s);
            }
        }
        CoreEvent::RenewalCancelled { paid_until, .. } => {
            let until = paid_until.as_deref().map(short_date).filter(|d| !d.is_empty());
            let detail = until.map(|date| tf("billing.seatsUntil", &[("date", &date)])).unwrap_or_default();
            app.toast_detail(ToastKind::Success, t("billing.cancel.done"), detail);
        }
        CoreEvent::RenewalCancelFailed { message, .. } => {
            app.toast_detail(ToastKind::Error, t("billing.cancel.failed"), message.clone());
        }
        _ => {}
    }
}
