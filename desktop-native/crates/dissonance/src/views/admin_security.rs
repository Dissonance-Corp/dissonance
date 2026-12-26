//! Admin "Ataques" tab (web `components/admin/AdminSecurity`, backend `Dissonance.Security`):
//! what the server refused in the last hour, minute by minute, the addresses causing the most
//! trouble, how the server is doing, and blocking an address. Asked again every 10 seconds
//! while the tab is open.

use std::time::{Duration, Instant};

use dissonance_core::models::{SecurityMinute, SecurityOverview};
use dissonance_core::Cmd;
use egui::{Align, Color32, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};

use crate::app::DissonanceApp;
use crate::i18n::{t, tf};
use crate::widgets::{self, Btn, Kind};
use crate::{icons, theme};

/// How often the tab asks again.
const EVERY: Duration = Duration::from_secs(10);

/// How long a block may last (minutes); None is until unblocked (backend `block_durations/0`).
pub const DURATIONS: [Option<u32>; 4] = [Some(60), Some(1440), Some(10_080), None];

/// The block being written in the dialog.
#[derive(Debug, Clone, Default)]
pub struct BlockDraft {
    pub ip: String,
    pub minutes: Option<u32>,
    pub reason: String,
}

impl BlockDraft {
    pub fn new(ip: &str) -> Self {
        Self { ip: ip.to_string(), minutes: Some(1440), reason: String::new() }
    }
}

/// The refusals and failures of a minute together (web `badOf`).
pub fn bad(m: &SecurityMinute) -> u64 {
    m.throttled + m.login_failed + m.blocked + m.refused + m.socket_refused
}

/// The text for a block's error code from the server, or the server's own text.
pub fn block_error(message: &str) -> String {
    match message {
        "own_ip" => t("admin.security.error.own_ip").to_string(),
        "private_ip" => t("admin.security.error.private_ip").to_string(),
        "invalid_ip" => t("admin.security.error.invalid_ip").to_string(),
        other => other.to_string(),
    }
}

fn duration_label(minutes: Option<u32>) -> &'static str {
    match minutes {
        Some(60) => t("admin.security.duration.60"),
        Some(1440) => t("admin.security.duration.1440"),
        Some(10_080) => t("admin.security.duration.10080"),
        _ => t("admin.security.duration.forever"),
    }
}

pub fn tab(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    if app.admin_security_at.is_none_or(|at| at.elapsed() >= EVERY) {
        app.admin_security_at = Some(Instant::now());
        let _ = app.cmd_tx.send(Cmd::LoadAdminSecurity);
    }
    ui.ctx().request_repaint_after(EVERY);

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 200.0).max(200.0));
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(t("admin.security.title")).font(theme::strong_font(20.0)).color(p.text));
            ui.add(egui::Label::new(RichText::new(t("admin.security.hint")).size(12.0).color(p.text_faint)).wrap());
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if ui.add(Btn::secondary(t("admin.security.blockManual")).small()).clicked() {
                app.admin_block = Some(BlockDraft::new(""));
            }
        });
    });

    let Some(data) = app.admin_security.clone() else {
        ui.add(egui::Spinner::new());
        return;
    };

    status(ui, &data.status);
    last_five(ui, &data.minutes);

    card(ui, |ui| {
        ui.label(RichText::new(t("admin.security.chart")).font(theme::strong_font(13.0)).color(p.text));
        ui.add_space(8.0);
        bars(ui, &data.minutes, |m| m.requests, t("admin.security.legend.requests"), p.accent);
        ui.add_space(8.0);
        bars(ui, &data.minutes, bad, t("admin.security.legend.bad"), p.red);
    });

    top_ips(app, ui, &data);
    blocks(app, ui, &data);
    server(ui, &data);

    if app.admin_block.is_some() {
        dialog(app, ui.ctx());
    }
}

fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let p = theme::pal();
    Frame::NONE
        .fill(p.panel_bg)
        .corner_radius(crate::theme::cr(8))
        .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4)))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::strong_font(13.0)).color(theme::pal().text));
}

fn status(ui: &mut Ui, status: &str) {
    let p = theme::pal();
    let (icon, color, title, hint) = match status {
        "attack" => (icons::SHIELD_ALERT, p.red, t("admin.security.status.attack"), t("admin.security.status.attackHint")),
        "watch" => (icons::SHIELD_ALERT, p.yellow, t("admin.security.status.watch"), t("admin.security.status.watchHint")),
        _ => (icons::SHIELD_CHECK, p.green, t("admin.security.status.calm"), t("admin.security.status.calmHint")),
    };
    Frame::NONE
        .fill(color.gamma_multiply(0.12))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.45)))
        .corner_radius(crate::theme::cr(8))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.label(RichText::new(icon).size(22.0).color(color));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(title).font(theme::strong_font(14.0)).color(color));
                    ui.add(egui::Label::new(RichText::new(hint).size(12.0).color(p.text_muted)).wrap());
                });
            });
        });
}

/// One tile: a label over a number.
fn tile(ui: &mut Ui, w: f32, label: &str, value: &str) {
    let p = theme::pal();
    Frame::NONE
        .fill(p.panel_bg)
        .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4)))
        .corner_radius(crate::theme::cr(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(w - 26.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.add(egui::Label::new(RichText::new(label).size(11.0).color(p.text_faint)).truncate());
                ui.label(RichText::new(value).font(theme::strong_font(17.0)).color(p.text));
            });
        });
}

fn tiles(ui: &mut Ui, items: &[(&str, String)]) {
    let gap = 8.0;
    let full = ui.available_width();
    let cols = if full < 520.0 { 2 } else { items.len() };
    let w = (full - gap * (cols as f32 - 1.0)) / cols as f32;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        for (label, value) in items {
            tile(ui, w, label, value);
        }
    });
}

fn last_five(ui: &mut Ui, minutes: &[SecurityMinute]) {
    let last = &minutes[minutes.len().saturating_sub(5)..];
    let sum = |f: fn(&SecurityMinute) -> u64| last.iter().map(f).sum::<u64>().to_string();
    tiles(
        ui,
        &[
            (t("admin.security.kind.throttled"), sum(|m| m.throttled)),
            (t("admin.security.kind.loginFailed"), sum(|m| m.login_failed)),
            (t("admin.security.kind.blocked"), sum(|m| m.blocked)),
            (t("admin.security.kind.refused"), sum(|m| m.refused)),
            (t("admin.security.kind.socketRefused"), sum(|m| m.socket_refused)),
        ],
    );
    ui.label(RichText::new(t("admin.security.last5")).size(11.0).color(theme::pal().text_faint));
}

/// One row of bars, a minute each, scaled to its own highest minute (web `MinuteBars`).
fn bars(ui: &mut Ui, minutes: &[SecurityMinute], value: impl Fn(&SecurityMinute) -> u64, label: &str, color: Color32) {
    let p = theme::pal();
    let values: Vec<u64> = minutes.iter().map(value).collect();
    let top = values.iter().copied().max().unwrap_or(0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(11.0).color(p.text_faint));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(top.to_string()).size(11.0).color(p.text_faint));
        });
    });
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::hover());
    let n = values.len().max(1) as f32;
    let w = r.width() / n;
    for (i, v) in values.iter().enumerate() {
        if *v == 0 {
            continue;
        }
        let h = (*v as f32 / top.max(1) as f32 * r.height()).max(1.5);
        let bar = egui::Rect::from_min_max(egui::pos2(r.left() + i as f32 * w + 0.5, r.bottom() - h), egui::pos2(r.left() + (i as f32 + 1.0) * w - 0.5, r.bottom()));
        let recent = i + 5 >= values.len();
        ui.painter().rect_filled(bar, 0.0, if recent { color } else { color.gamma_multiply(0.7) });
    }
}

fn top_ips(app: &mut DissonanceApp, ui: &mut Ui, data: &SecurityOverview) {
    let p = theme::pal();
    heading(ui, t("admin.security.top"));
    if data.top_ips.is_empty() {
        ui.label(RichText::new(t("admin.security.none")).size(12.0).color(p.text_faint));
        return;
    }
    let mut block = None;
    card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let full = ui.available_width();
        let widths = [full * 0.46, full * 0.18, full * 0.16, full * 0.2];
        // A cell: its width, text on the left (the address) or on the right (the rest).
        let cell = |ui: &mut Ui, i: usize, add: &mut dyn FnMut(&mut Ui)| {
            let layout = if i == 0 { Layout::left_to_right(Align::Center) } else { Layout::right_to_left(Align::Center) };
            ui.allocate_ui_with_layout(Vec2::new(widths[i], 28.0), layout, |ui| {
                ui.set_width(widths[i]);
                add(ui);
            });
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let heads = [t("admin.security.col.ip"), t("admin.security.col.requests"), t("admin.security.col.bad"), ""];
            for (i, h) in heads.into_iter().enumerate() {
                cell(ui, i, &mut |ui| {
                    ui.label(RichText::new(h.to_uppercase()).font(theme::strong_font(10.5)).color(p.text_faint));
                });
            }
        });
        for ip in &data.top_ips {
            widgets::hline(ui);
            let mine = ip.ip == data.my_ip;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                cell(ui, 0, &mut |ui| {
                    ui.label(RichText::new(&ip.ip).font(FontId::monospace(12.0)).color(p.text));
                    if mine {
                        ui.add_space(6.0);
                        ui.label(RichText::new(t("admin.security.you")).size(10.5).color(p.text_faint));
                    }
                });
                cell(ui, 1, &mut |ui| {
                    ui.label(RichText::new(ip.requests.to_string()).size(12.0).color(p.text_muted));
                });
                cell(ui, 2, &mut |ui| {
                    let color = if ip.bad > 0 { p.red } else { p.text_faint };
                    ui.label(RichText::new(ip.bad.to_string()).font(theme::strong_font(12.0)).color(color));
                });
                cell(ui, 3, &mut |ui| {
                    if ip.blocked {
                        ui.label(RichText::new(t("admin.security.blocked")).font(theme::strong_font(11.0)).color(p.red));
                    } else if !mine && ui.add(Btn::new(t("admin.security.block"), Kind::DangerText).small()).clicked() {
                        block = Some(ip.ip.clone());
                    }
                });
            });
        }
    });
    if let Some(ip) = block {
        app.admin_block = Some(BlockDraft::new(&ip));
    }
}

fn blocks(app: &mut DissonanceApp, ui: &mut Ui, data: &SecurityOverview) {
    let p = theme::pal();
    heading(ui, t("admin.security.blocks"));
    if data.blocks.is_empty() {
        ui.label(RichText::new(t("admin.security.noBlocks")).size(12.0).color(p.text_faint));
        return;
    }
    card(ui, |ui| {
        for (i, b) in data.blocks.iter().enumerate() {
            if i > 0 {
                widgets::hline(ui);
            }
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_max_width((ui.available_width() - 140.0).max(120.0));
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(&b.ip).font(FontId::monospace(12.5)).color(p.text));
                    let mut about = match &b.until {
                        Some(until) => tf("admin.security.until", &[("when", &super::admin::log_when(Some(until)))]),
                        None => t("admin.security.forever").to_string(),
                    };
                    if let Some(by) = b.blocked_by.as_deref().filter(|s| !s.is_empty()) {
                        about.push_str(&format!(" · {}", tf("admin.security.by", &[("name", by)])));
                    }
                    if !b.reason.is_empty() {
                        about.push_str(&format!(" · {}", b.reason));
                    }
                    ui.add(egui::Label::new(RichText::new(about).size(11.5).color(p.text_faint)).wrap());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(Btn::secondary(t("admin.security.unblock")).small()).clicked() {
                        let _ = app.cmd_tx.send(Cmd::AdminUnblockIp { ip: b.ip.clone() });
                    }
                });
            });
        }
    });
}

fn server(ui: &mut Ui, data: &SecurityOverview) {
    let s = &data.server;
    ui.horizontal(|ui| {
        ui.label(RichText::new(icons::SERVER).size(14.0).color(theme::pal().text));
        heading(ui, t("admin.security.server"));
    });
    tiles(
        ui,
        &[
            (t("admin.security.server.online"), s.online.to_string()),
            (t("admin.security.server.memory"), format!("{} MB", s.memory_mb)),
            (t("admin.security.server.queue"), format!("{} / {}", s.run_queue, s.schedulers)),
            (t("admin.security.server.uptime"), tf("admin.security.hours", &[("n", &(s.uptime_seconds / 3600).to_string())])),
        ],
    );
}

fn dialog(app: &mut DissonanceApp, ctx: &egui::Context) {
    let p = theme::pal();
    let Some(mut draft) = app.admin_block.take() else { return };
    let mut close = false;
    let m = egui::Modal::new(egui::Id::new("admin_block_ip")).frame(super::dialogs::dialog_frame()).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.label(RichText::new(t("admin.security.blockManual")).font(theme::strong_font(20.0)).color(p.text));
        ui.add_space(8.0);
        let label = |ui: &mut Ui, text: &str| {
            ui.label(RichText::new(text.to_uppercase()).font(theme::strong_font(10.5)).color(p.text_faint));
        };
        label(ui, t("admin.security.ip"));
        widgets::text_field(ui, &mut draft.ip, "203.0.113.5", None);
        ui.add_space(6.0);
        label(ui, t("admin.security.for"));
        let options: Vec<(Option<u32>, &str)> = DURATIONS.iter().map(|d| (*d, duration_label(*d))).collect();
        widgets::segmented(ui, &mut draft.minutes, &options);
        ui.add_space(6.0);
        label(ui, t("admin.security.reason"));
        ui.add(egui::TextEdit::singleline(&mut draft.reason).char_limit(200).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
        ui.add_space(14.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let ready = !draft.ip.trim().is_empty();
            if ui.add(Btn::new(t("admin.security.block"), Kind::Danger).enabled(ready)).clicked() && ready {
                let _ = app.cmd_tx.send(Cmd::AdminBlockIp { ip: draft.ip.trim().to_string(), minutes: draft.minutes, reason: draft.reason.trim().to_string() });
                close = true;
            }
            if ui.add(Btn::secondary(t("common.cancel"))).clicked() {
                close = true;
            }
        });
    });
    if m.should_close() {
        close = true;
    }
    if !close {
        app.admin_block = Some(draft);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minute_adds_up_what_was_refused_and_errors_read_in_the_language() {
        // `t` reads the global language: take turns with the tests that switch it, or one of
        // them flips it between the two sides of the comparison (it failed the 0.27.0 build).
        let _turn = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let m = SecurityMinute { requests: 100, throttled: 2, login_failed: 3, blocked: 4, refused: 5, socket_refused: 6, ..Default::default() };
        assert_eq!(bad(&m), 20);
        assert_eq!(block_error("own_ip"), t("admin.security.error.own_ip"));
        assert_eq!(block_error("algo do servidor"), "algo do servidor");
        assert_eq!(DURATIONS.len(), 4);
    }
}
