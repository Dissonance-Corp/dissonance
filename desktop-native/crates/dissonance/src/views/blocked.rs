//! Settings › Blocked (the web's `BlockedSettings`): who I blocked,
//! with Unblock. Unblocking doesn't bring a friendship back.

use crate::app::DissonanceApp;
use crate::i18n::{t, tf, time_ago};
use crate::theme;
use crate::widgets::Avatar;
use dissonance_core::Cmd;
use egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};

pub fn page(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    let list = app.store.blocks();
    if list.is_empty() {
        super::frame::card(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(8.0);
                ui.label(RichText::new(t("blocked.none")).size(13.0).color(p.text_muted));
                ui.add_space(8.0);
            });
        });
        return;
    }
    let mut unblock: Option<(String, String)> = None;
    Frame::NONE.fill(p.column).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(crate::theme::cr(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, b) in list.iter().enumerate() {
            if i > 0 {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::ZERO, p.line);
            }
            Frame::NONE.inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.add(Avatar::new(&b.display_name, &b.user_id, 40.0).url(super::media_url(app, b.avatar_url.as_deref())));
                    ui.allocate_ui(Vec2::new(ui.available_width() - 120.0, 40.0), |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.add_space(2.0);
                            crate::widgets::cut_label(ui, egui::Label::new(RichText::new(&b.display_name).font(theme::strong_font(14.0)).color(p.text)).truncate());
                            let since = b
                                .blocked_at
                                .as_deref()
                                .and_then(|d| chrono::DateTime::parse_from_rfc3339(&if d.ends_with('Z') { d.to_string() } else { format!("{d}Z") }).ok())
                                .map(|d| tf("blocked.since", &[("time", &time_ago(&d))]))
                                .unwrap_or_default();
                            let line = match &b.username {
                                Some(u) => format!("@{u} · {since}"),
                                None => since,
                            };
                            crate::widgets::cut_label(ui, egui::Label::new(RichText::new(line).size(12.0).color(p.text_faint)).truncate());
                        });
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let b_btn = egui::Button::new(RichText::new(t("block.undo")).font(theme::strong_font(13.0)).color(p.text)).fill(p.surface).corner_radius(crate::theme::cr(8)).min_size(Vec2::new(0.0, 32.0));
                        if ui.add(b_btn).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            unblock = Some((b.user_id.clone(), b.display_name.clone()));
                        }
                    });
                });
            });
        }
    });
    if let Some((user_id, name)) = unblock {
        let _ = app.cmd_tx.send(Cmd::SetBlocked { user_id, name, blocked: false });
    }
}
