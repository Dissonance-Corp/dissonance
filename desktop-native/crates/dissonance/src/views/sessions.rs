//! Settings › Sessions (the web's `SessionsSettings`): where the
//! account is signed in. This device first, then the others with when they
//! were last used, each with "Sign out"; and "Sign out of all others" (asks
//! first). The server describes each device; no IP or place is shown.

use crate::app::{Confirm, DissonanceApp};
use crate::i18n::{t, tf, time_ago};
use crate::{icons, theme};
use dissonance_core::models::UserSession;
use dissonance_core::Cmd;
use egui::{Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};

/// What the tab keeps between frames.
#[derive(Default)]
pub struct SessionsUi {
    /// `None` until loaded; `Some(None)`: the load failed.
    pub list: Option<Option<Vec<UserSession>>>,
    requested: bool,
}

impl SessionsUi {
    /// Asks again next time the tab shows (after signing something out, or reopening).
    pub fn refresh(&mut self) {
        self.requested = false;
    }
}

/// "Chrome · Windows", "Dissonance 0.8.4 · Linux", or "Unknown device".
pub fn device_label(s: &UserSession) -> String {
    let parts: Vec<&str> = [s.name.as_deref(), s.os.as_deref()].into_iter().flatten().filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        t("sessions.unknownDevice").to_string()
    } else {
        parts.join(" · ")
    }
}

fn icon(kind: &str) -> &'static str {
    match kind {
        "desktop" => icons::MONITOR,
        "mobile" => icons::SMARTPHONE,
        "browser" => icons::GLOBE,
        _ => icons::CIRCLE_HELP,
    }
}

fn when(s: &UserSession) -> String {
    let parse = |v: &Option<String>| v.as_deref().and_then(|d| chrono::DateTime::parse_from_rfc3339(&normalize(d)).ok());
    let text = if s.current {
        t("sessions.activeNow").to_string()
    } else if let Some(seen) = parse(&s.last_seen_at) {
        tf("sessions.lastSeen", &[("time", &time_ago(&seen))])
    } else if let Some(created) = parse(&s.created_at) {
        tf("sessions.signedIn", &[("time", &time_ago(&created))])
    } else {
        String::new()
    };
    match s.kind.as_str() {
        "desktop" => format!("{} · {text}", t("sessions.kind.desktop")),
        "mobile" => format!("{} · {text}", t("sessions.kind.mobile")),
        _ => text,
    }
}

/// The server sends UTC without a zone ("2026-11-11T10:00:00Z" or "…T10:00:00").
fn normalize(d: &str) -> String {
    if d.ends_with('Z') || d.contains('+') {
        d.to_string()
    } else {
        format!("{d}Z")
    }
}

pub fn page(app: &mut DissonanceApp, ui: &mut Ui) {
    if !app.sessions.requested {
        app.sessions.requested = true;
        let _ = app.cmd_tx.send(Cmd::LoadSessions);
    }
    let p = theme::pal();
    let Some(loaded) = app.sessions.list.clone() else {
        ui.label(RichText::new(t("common.loading")).size(13.0).color(p.text_muted));
        return;
    };
    let Some(list) = loaded else {
        ui.label(RichText::new(t("sessions.loadFailed")).size(13.0).color(p.red));
        return;
    };
    let current: Vec<&UserSession> = list.iter().filter(|s| s.current).collect();
    let others: Vec<&UserSession> = list.iter().filter(|s| !s.current).collect();
    let mut sign_out: Option<(String, String)> = None;

    let heading = |ui: &mut Ui, text: &str| {
        ui.label(RichText::new(text.to_uppercase()).font(theme::strong_font(11.0)).color(p.text_muted));
    };

    if let Some(s) = current.first() {
        heading(ui, t("sessions.thisDevice"));
        ui.add_space(6.0);
        list_card(ui, &[s], &mut sign_out);
        ui.add_space(22.0);
    }

    ui.horizontal(|ui| {
        heading(ui, t("sessions.otherDevices"));
        if !others.is_empty() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let b = egui::Button::new(RichText::new(t("sessions.signOutOthers")).font(theme::strong_font(13.0)).color(p.red))
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::new(1.0_f32, p.red.gamma_multiply(0.6)))
                    .corner_radius(crate::theme::cr(8))
                    .min_size(Vec2::new(0.0, 32.0));
                if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    app.confirm = Some(Confirm::SignOutOtherSessions(others.len()));
                }
            });
        }
    });
    ui.add_space(6.0);
    if others.is_empty() {
        super::frame::card(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(8.0);
                ui.label(RichText::new(t("sessions.noOthers")).size(13.0).color(p.text_muted));
                ui.add_space(8.0);
            });
        });
    } else {
        list_card(ui, &others, &mut sign_out);
    }

    if let Some((id, name)) = sign_out {
        let _ = app.cmd_tx.send(Cmd::SignOutSession { id, name });
    }

    // End-to-end encryption: the backup of encrypted messages (docs/e2ee.md §15).
    if app.store.e2ee_ready() && app.store.backup().status.is_some() {
        ui.add_space(22.0);
        heading(ui, t("e2ee.settings.section"));
        ui.add_space(6.0);
    }
    super::backup::card(app, ui);
}

/// Rows in one card, divided by lines (web `divide-y`).
fn list_card(ui: &mut Ui, rows: &[&UserSession], sign_out: &mut Option<(String, String)>) {
    let p = theme::pal();
    Frame::NONE.fill(p.column).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(crate::theme::cr(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, s) in rows.iter().enumerate() {
            if i > 0 {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::ZERO, p.line);
            }
            Frame::NONE.inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 20.0, p.main_bg);
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon(&s.kind), FontId::proportional(20.0), p.text_muted);
                    let button_w = if s.current { 0.0 } else { 90.0 };
                    ui.allocate_ui(Vec2::new(ui.available_width() - button_w, 40.0), |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.add_space(2.0);
                            crate::widgets::cut_label(ui, egui::Label::new(RichText::new(device_label(s)).font(theme::strong_font(14.0)).color(p.text)).truncate());
                            let color = if s.current { p.green } else { p.text_faint };
                            crate::widgets::cut_label(ui, egui::Label::new(RichText::new(when(s)).size(12.0).color(color)).truncate());
                        });
                    });
                    if !s.current {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let label = format!("{}  {}", icons::LOG_OUT, t("sessions.signOut"));
                            let b = egui::Button::new(RichText::new(label).font(theme::strong_font(13.0)).color(p.text)).fill(p.surface).corner_radius(crate::theme::cr(8)).min_size(Vec2::new(0.0, 32.0));
                            if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *sign_out = Some((s.id.clone(), device_label(s)));
                            }
                        });
                    }
                });
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(name: Option<&str>, os: Option<&str>) -> UserSession {
        UserSession { id: "s".into(), kind: "browser".into(), name: name.map(Into::into), os: os.map(Into::into), created_at: None, last_seen_at: None, current: false }
    }

    #[test]
    fn devices_are_named_like_the_web() {
        // The text is read twice (here and in `device_label`): no language change in between.
        let _turn = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(device_label(&session(Some("Chrome"), Some("Windows"))), "Chrome · Windows");
        assert_eq!(device_label(&session(None, Some("Linux"))), "Linux");
        assert_eq!(device_label(&session(None, None)), t("sessions.unknownDevice"));
        assert_eq!(normalize("2026-11-11T10:00:00Z"), "2026-11-11T10:00:00Z");
        assert_eq!(normalize("2026-11-11T10:00:00"), "2026-11-11T10:00:00Z");
    }
}
