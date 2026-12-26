//! "Time out" for one member (the web's `TimeoutDialog`), from the person
//! menu (Moderation ›) and the moderator view: a length from 60 s to a week,
//! and "Remove timeout" while one is running. Until it ends they read but
//! can't send, react, vote or join calls; it ends on its own.

use crate::app::DissonanceApp;
use crate::i18n::{t, tf};
use crate::{icons, theme};
use dissonance_core::models::active_timeout;
use dissonance_core::Cmd;
use egui::{Align2, Color32, Context, Frame, Margin, RichText, Sense, Stroke, Vec2};

/// The lengths the server accepts, in seconds.
pub const TIMEOUT_OPTIONS: [u64; 6] = [60, 300, 600, 3600, 86_400, 604_800];

/// Moderation's color (the theme's `moderation`).
fn orange() -> Color32 {
    crate::theme::pal().moderation
}
const W: f32 = 384.0;

/// "60 s", "5 min", "1 h", "1 day", "1 week" (web `timeoutLabel`).
pub fn label(seconds: u64) -> String {
    match seconds {
        s if s >= 604_800 => t("moderation.timeout.oneWeek").to_string(),
        s if s >= 86_400 => t("moderation.timeout.oneDay").to_string(),
        s if s >= 3600 => tf("channel.slowmodeHours", &[("n", &(s / 3600).to_string())]),
        s if s > 60 => tf("channel.slowmodeMinutes", &[("n", &(s / 60).to_string())]),
        s => tf("channel.slowmodeSeconds", &[("n", &s.to_string())]),
    }
}

/// When a timeout ends, in local time: "14:32" today, else "12/11 14:32".
pub fn end_label(end: chrono::DateTime<chrono::Utc>) -> String {
    let local = end.with_timezone(&chrono::Local);
    if local.date_naive() == chrono::Local::now().date_naive() {
        local.format("%H:%M").to_string()
    } else {
        local.format("%d/%m %H:%M").to_string()
    }
}

/// The open dialog: whom, and the length picked.
#[derive(Clone)]
pub struct TimeoutDraft {
    server_id: String,
    user_id: String,
    name: String,
    seconds: u64,
}

pub fn open(app: &mut DissonanceApp, server_id: &str, user_id: &str, name: &str) {
    app.timeout_draft = Some(TimeoutDraft {
        server_id: server_id.to_string(),
        user_id: user_id.to_string(),
        name: name.to_string(),
        seconds: 600,
    });
}

/// The member's running timeout in that server, if any.
pub fn running(app: &DissonanceApp, server_id: &str, user_id: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    let detail = app.store.server_detail(server_id)?;
    let m = detail.members.iter().find(|m| m.user_id == user_id)?;
    active_timeout(m.timed_out_until.as_deref())
}

pub fn dialog(app: &mut DissonanceApp, ctx: &Context) {
    let Some(mut d) = app.timeout_draft.take() else { return };
    let p = theme::pal();
    let running = running(app, &d.server_id, &d.user_id);
    let mut send: Option<u64> = None;
    let mut close = false;

    let m = egui::Modal::new(egui::Id::new("timeout_dialog"))
        .frame(Frame::NONE.fill(p.column).corner_radius(crate::theme::cr(14)).stroke(Stroke::new(1.0_f32, p.border)).inner_margin(Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(W - 40.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(icons::CLOCK).size(17.0).color(orange()));
                ui.label(RichText::new(tf("moderation.timeout.title", &[("name", &d.name)])).font(theme::strong_font(16.0)).color(p.text));
            });
            ui.add_space(8.0);
            ui.add(egui::Label::new(RichText::new(t("moderation.timeout.body")).size(13.0).color(p.text_muted)).wrap());

            // A running one: until when, and lift it.
            if let Some(end) = running {
                ui.add_space(14.0);
                Frame::NONE
                    .fill(orange().gamma_multiply(0.1))
                    .stroke(Stroke::new(1.0_f32, orange().gamma_multiply(0.3)))
                    .corner_radius(crate::theme::cr(8))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tf("moderation.timeout.until", &[("time", &end_label(end))])).font(theme::strong_font(13.0)).color(p.text));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let b = egui::Button::new(RichText::new(t("moderation.timeout.lift")).font(theme::strong_font(12.0)).color(p.text))
                                    .fill(p.surface)
                                    .corner_radius(crate::theme::cr(6))
                                    .min_size(Vec2::new(0.0, 30.0));
                                if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    send = Some(0);
                                }
                            });
                        });
                    });
            }

            ui.add_space(16.0);
            let heading = t(if running.is_some() { "moderation.timeout.changeLength" } else { "moderation.timeout.length" });
            ui.label(RichText::new(heading.to_uppercase()).font(theme::strong_font(10.0)).color(p.text_faint));
            ui.add_space(8.0);
            // Three per row, like the web's chips.
            let gap = 6.0;
            let w = (ui.available_width() - 2.0 * gap) / 3.0;
            for row in TIMEOUT_OPTIONS.chunks(3) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for &s in row {
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::click());
                        let on = d.seconds == s;
                        let fill = if on { orange() } else if resp.hovered() { p.input_bg } else { p.surface };
                        ui.painter().rect_filled(r, crate::theme::cr(8), fill);
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, label(s), theme::strong_font(13.0), if on { Color32::WHITE } else { p.text });
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            d.seconds = s;
                        }
                    }
                });
                ui.add_space(gap);
            }

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let b = egui::Button::new(RichText::new(t("moderation.timeout.action")).font(theme::strong_font(14.0)).color(Color32::WHITE))
                        .fill(orange())
                        .corner_radius(crate::theme::cr(8))
                        .min_size(Vec2::new(120.0, 36.0));
                    if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        send = Some(d.seconds);
                    }
                    if ui.add(egui::Button::new(t("common.cancel")).frame(false).min_size(Vec2::new(0.0, 36.0))).clicked() {
                        close = true;
                    }
                });
            });
        });

    if let Some(seconds) = send {
        // Opened from assisted moderation's queue: the flag records the decision.
        if seconds > 0 {
            super::automod::after(app, &d.server_id, &d.user_id, "timeout");
        }
        let _ = app.cmd_tx.send(Cmd::TimeoutMember {
            server_id: d.server_id.clone(),
            user_id: d.user_id.clone(),
            name: d.name.clone(),
            seconds,
            label: label(seconds),
        });
        return;
    }
    if close || m.should_close() {
        app.automod_after = None;
        return;
    }
    app.timeout_draft = Some(d);
}
