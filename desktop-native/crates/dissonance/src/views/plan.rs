//! The "Plan" section of the server settings (docs/hosting-plans.md): which hosting plan the
//! server is on, what it uses of each limit, and what else the plan limits. Only on an
//! instance that charges for hosting; every member can read it. The web's twin is
//! `frontend/src/components/settings/PlanSettings.tsx`.

use crate::app::DissonanceApp;
use crate::i18n::{t, tf};
use crate::theme;
use dissonance_core::models::ServerDetail;
use dissonance_core::plans::{ServerPlan, UsageRow};
use egui::{Align2, FontId, Frame, Margin, Rect, RichText, Sense, Stroke, Ui, Vec2};

/// The section's color (web `PLAN_COLOR`).
pub fn color() -> egui::Color32 {
    theme::pal().link
}

/// A count with its thousands apart, as the app's language writes them: "10,000" in
/// English, "10.000" in Portuguese (the web's `toLocaleString`).
fn grouped(n: u64) -> String {
    let separator = match crate::i18n::current() {
        "pt-BR" | "es" | "de" => '.',
        "ru" => '\u{a0}',
        _ => ',',
    };
    group_with(n, separator)
}

fn group_with(n: u64, separator: char) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(separator);
        }
        out.push(c);
    }
    out
}

/// The plan's name in the person's language ("Free", "Trial", "Paid", "Legacy").
pub fn name(plan: &str) -> &'static str {
    match plan {
        "free" => t("plan.name.free"),
        "trial" => t("plan.name.trial"),
        "paid" => t("plan.name.paid"),
        _ => t("plan.name.legacy"),
    }
}

pub fn page(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail) {
    let p = theme::pal();
    let loaded = app.store.plan(&detail.id);
    // The server's own `plan` until the details arrive.
    let plan_name = loaded.as_ref().map(|l| l.plan.clone()).or_else(|| detail.plan.clone()).unwrap_or_default();

    super::frame::card(ui, |ui| {
        let label = name(&plan_name).to_uppercase();
        let galley = ui.painter().layout_no_wrap(label, theme::strong_font(12.0), color());
        let (r, _) = ui.allocate_exact_size(Vec2::new(galley.size().x + 16.0, 24.0), Sense::hover());
        ui.painter().rect_filled(r, theme::cr(6), color().gamma_multiply(0.15));
        ui.painter().galley(egui::pos2(r.left() + 8.0, r.center().y - galley.size().y / 2.0), galley, color());
        let seats = loaded.as_ref().map_or(0, |l| l.seats).to_string();
        let sub = match plan_name.as_str() {
            "free" => t("plan.sub.free").to_string(),
            // Until when, and how many members it takes ("…" while the details load).
            "trial" => {
                let date = loaded
                    .as_ref()
                    .and_then(|l| super::parse_time(&l.trial_ends_at))
                    .map(|at| crate::i18n::date(&at, crate::i18n::DateStyle::Medium))
                    .unwrap_or_else(|| "…".into());
                let max = loaded
                    .as_ref()
                    .and_then(|l| l.usage_rows().first().and_then(|row| row.max))
                    .map_or_else(|| "…".to_string(), |max| max.to_string());
                tf("plan.sub.trial", &[("date", &date), ("max", &max)])
            }
            "paid" => tf("plan.sub.paid", &[("seats", &seats)]),
            _ => t("plan.sub.legacy").to_string(),
        };
        ui.add(egui::Label::new(RichText::new(sub).size(14.0).color(p.text_normal)).wrap_mode(egui::TextWrapMode::Wrap));
    });

    // Who pays for seats, and buying them (nothing where the instance sells nothing).
    super::seats::section(app, ui, detail, &plan_name);

    let Some(plan) = loaded else {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| ui.spinner());
        return;
    };

    usage(ui, &plan);
    notes(ui, &plan);
    ui.add(egui::Label::new(RichText::new(t("plan.kept")).size(12.0).color(p.text_faint)).wrap_mode(egui::TextWrapMode::Wrap));
}

/// A bordered list with a small uppercase title, one row per item split by lines (the
/// invites list's frame).
fn list(ui: &mut Ui, title: &str, rows: impl FnOnce(&mut Ui)) {
    let p = theme::pal();
    Frame::NONE.fill(p.column).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(theme::cr(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        Frame::NONE.inner_margin(Margin { left: 16, right: 16, top: 12, bottom: 8 }).show(ui, |ui| {
            ui.label(RichText::new(title.to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
        });
        rows(ui);
    });
    ui.add_space(14.0);
}

fn usage(ui: &mut Ui, plan: &ServerPlan) {
    list(ui, t("plan.usage.title"), |ui| {
        for row in plan.usage_rows() {
            usage_row(ui, &row);
        }
    });
}

fn usage_label(key: &str) -> &'static str {
    match key {
        "members" => t("plan.usage.members"),
        "textChannels" => t("plan.usage.textChannels"),
        "voiceChannels" => t("plan.usage.voiceChannels"),
        "emojis" => t("plan.usage.emojis"),
        "stickers" => t("plan.usage.stickers"),
        _ => t("plan.usage.sounds"),
    }
}

/// One counted limit: its name, "7 of 20" on the right ("Full" beside it at the limit),
/// and a bar under them when the plan limits it.
fn usage_row(ui: &mut Ui, row: &UsageRow) {
    let p = theme::pal();
    let h = if row.max.is_some() { 58.0 } else { 44.0 };
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, p.line));
    let (left, right) = (r.left() + 16.0, r.right() - 16.0);
    let y = r.top() + 22.0;
    ui.painter().text(egui::pos2(left, y), Align2::LEFT_CENTER, usage_label(row.key), theme::strong_font(14.0), p.text);

    let used = row.used.to_string();
    let amount = match row.max {
        Some(max) => tf("plan.usage.of", &[("used", &used), ("max", &max.to_string())]),
        None => tf("plan.usage.noLimit", &[("used", &used)]),
    };
    let amount_rect = ui.painter().text(egui::pos2(right, y), Align2::RIGHT_CENTER, amount, FontId::proportional(14.0), p.text_muted);
    if row.full() {
        let galley = ui.painter().layout_no_wrap(t("plan.usage.full").to_uppercase(), theme::strong_font(11.0), p.text_danger);
        let chip = Rect::from_min_size(
            egui::pos2(amount_rect.left() - 8.0 - galley.size().x - 12.0, y - 9.0),
            Vec2::new(galley.size().x + 12.0, 18.0),
        );
        ui.painter().rect_filled(chip, theme::cr(4), p.text_danger.gamma_multiply(0.15));
        ui.painter().galley(egui::pos2(chip.left() + 6.0, chip.center().y - galley.size().y / 2.0), galley, p.text_danger);
    }

    if row.max.is_some() {
        let track = Rect::from_min_size(egui::pos2(left, r.top() + 40.0), Vec2::new(right - left, 6.0));
        ui.painter().rect_filled(track, theme::cr(3), p.rail);
        let fill = Rect::from_min_size(track.min, Vec2::new(track.width() * row.fraction(), 6.0));
        if fill.width() > 0.0 {
            ui.painter().rect_filled(fill, theme::cr(3), if row.full() { p.red } else { p.accent });
        }
    }
}

fn notes(ui: &mut Ui, plan: &ServerPlan) {
    let notes = plan.notes();
    if notes.is_empty() {
        return;
    }
    let p = theme::pal();
    list(ui, t("plan.also.title"), |ui| {
        for note in notes {
            let (key, max) = note.text();
            let text = match max {
                Some(max) => tf(key, &[("max", &grouped(max))]),
                None => t(key).to_string(),
            };
            let top = ui.cursor().top();
            ui.painter().hline(ui.max_rect().x_range(), top, Stroke::new(1.0_f32, p.line));
            Frame::NONE.inner_margin(Margin { left: 16, right: 16, top: 12, bottom: 12 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(RichText::new(text).size(14.0).color(p.text_normal)).wrap_mode(egui::TextWrapMode::Wrap));
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::group_with;

    #[test]
    fn thousands_are_set_apart() {
        assert_eq!(group_with(0, ','), "0");
        assert_eq!(group_with(20, ','), "20");
        assert_eq!(group_with(999, ','), "999");
        assert_eq!(group_with(1000, ','), "1,000");
        assert_eq!(group_with(10000, '.'), "10.000");
        assert_eq!(group_with(1234567, ','), "1,234,567");
    }
}
