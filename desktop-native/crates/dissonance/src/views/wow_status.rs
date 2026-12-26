//! WoW Forever's status in the rail (web `components/wow/WowStatusRailButton`): only with
//! Settings > Games > "status do WoW Forever" on. The key is the game's icon with a dot for
//! whether its servers are up; a click shows each ruleset beside the rail.

use crate::app::DissonanceApp;
use crate::i18n::{t, tf};
use crate::{icons, theme};
use dissonance_core::models::WowForeverStatus;
use dissonance_core::store::Store;
use dissonance_core::Cmd;
use egui::{Align, Color32, Frame, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};

/// Width of the panel (web `w-72`).
const WIDTH: f32 = 288.0;

/// Colour of each status: the same as presence (web `WOW_STATUS_COLOR`).
pub fn color(kind: &str) -> Color32 {
    match kind {
        "online" => Color32::from_rgb(0x35, 0xC9, 0x8A),
        "degraded" => Color32::from_rgb(0xF4, 0xB9, 0x42),
        "offline" => Color32::from_rgb(0xF2, 0x3F, 0x43),
        _ => Color32::from_rgb(0x85, 0x8B, 0x98),
    }
}

pub fn label(kind: &str) -> &'static str {
    match kind {
        "online" => t("wowStatus.online"),
        "offline" => t("wowStatus.offline"),
        "degraded" => t("wowStatus.degraded"),
        _ => t("wowStatus.unknown"),
    }
}

fn headline(kind: &str) -> &'static str {
    match kind {
        "online" => t("wowStatus.headline.online"),
        "offline" => t("wowStatus.headline.offline"),
        "degraded" => t("wowStatus.headline.degraded"),
        _ => t("wowStatus.headline.unknown"),
    }
}

/// The last status (asking again every two minutes) and its kind.
pub fn current(app: &DissonanceApp, ui: &Ui) -> (Option<std::sync::Arc<WowForeverStatus>>, &'static str) {
    if app.store.wow_status_due() {
        let _ = app.cmd_tx.send(Cmd::LoadWowStatus);
    }
    ui.ctx().request_repaint_after(Store::WOW_STATUS_EVERY);
    let status = app.store.wow_status();
    let kind = status.as_deref().map(|s| WowForeverStatus::kind(&s.status)).unwrap_or("unknown");
    (status, kind)
}

/// The panel beside the rail while `open`; a click outside it (but not on the key) or Esc closes it.
pub fn panel(app: &mut DissonanceApp, ui: &Ui, key: Rect, status: Option<&WowForeverStatus>, kind: &str, open: &mut bool) {
    if !*open {
        return;
    }
    let p = theme::pal();
    let ctx = ui.ctx().clone();
    let mut close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let mut hide = false;
    let area = egui::Area::new(egui::Id::new("wow_status_panel"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(ui.max_rect().right() + 10.0, key.top()))
        .constrain(true)
        .show(&ctx, |ui| {
            Frame::NONE
                .fill(p.surface)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(theme::cr(12))
                .shadow(ui.visuals().popup_shadow)
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(WIDTH - 32.0);
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                    // Icon; the name with the status pill on its right, the headline under them.
                    ui.horizontal(|ui| {
                        let (icon, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                        egui::Image::new(super::game_card::wow_badge()).paint_at(ui, icon);
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(t("wowStatus.title")).font(theme::strong_font(14.0)).color(p.text));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| status_pill(ui, kind));
                            });
                            ui.add(egui::Label::new(RichText::new(headline(kind)).size(12.0).color(p.text_muted)).wrap());
                        });
                    });

                    if let Some(s) = status.filter(|s| !s.rulesets.is_empty()) {
                        ui.add_space(14.0);
                        ui.label(RichText::new(t("wowStatus.rulesets").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
                        ui.add_space(6.0);
                        for r in &s.rulesets {
                            let rk = WowForeverStatus::kind(&r.status);
                            Frame::NONE
                                .fill(p.rail_bg.gamma_multiply(0.6))
                                .corner_radius(theme::cr(6))
                                .inner_margin(Margin::symmetric(8, 6))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&r.name).size(13.0).color(p.text));
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(RichText::new(label(rk)).font(theme::strong_font(12.0)).color(p.text_muted));
                                            let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                            ui.painter().circle_filled(dot.center(), 4.0, color(rk));
                                        });
                                    });
                                });
                            ui.add_space(2.0);
                        }
                    }

                    ui.add_space(12.0);
                    let tracker = status.map(|s| s.tracker().to_string()).unwrap_or_else(|| WowForeverStatus::TRACKER.to_string());
                    let link = ui
                        .add(egui::Label::new(RichText::new(format!("{}  {}", icons::EXTERNAL_LINK, t("wowStatus.official"))).font(theme::strong_font(12.0)).color(p.link)).sense(Sense::click()))
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if link.clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(tracker));
                    }

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let checked = status.and_then(|s| s.checked_at.as_deref()).and_then(|c| chrono::DateTime::parse_from_rfc3339(c).ok());
                        let note = match checked {
                            Some(at) => tf("wowStatus.checked", &[("time", &at.with_timezone(&chrono::Local).format("%H:%M").to_string())]),
                            None => t("wowStatus.source").to_string(),
                        };
                        ui.label(RichText::new(note).size(11.0).color(p.text_faint));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let r = ui.add(egui::Label::new(RichText::new(t("wowStatus.hide")).font(theme::strong_font(11.0)).color(p.text_faint)).sense(Sense::click()));
                            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                hide = true;
                            }
                        });
                    });
                });
        });

    if ctx.input(|i| i.pointer.any_pressed()) {
        if let Some(pos) = ctx.pointer_interact_pos() {
            if !area.response.rect.contains(pos) && !key.contains(pos) {
                close = true;
            }
        }
    }
    if hide {
        let _ = app.cmd_tx.send(Cmd::SetShowWowStatus { value: false });
        if let Some(mut me) = app.store.me() {
            me.show_wow_status = false;
            app.store.set_me(me);
        }
        close = true;
    }
    if close {
        *open = false;
    }
}

/// Web `StatusPill`: the status in its colour on a 15% wash of it.
fn status_pill(ui: &mut Ui, kind: &str) {
    let c = color(kind);
    Frame::NONE
        .fill(c.gamma_multiply(0.15))
        .corner_radius(theme::cr(99))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(label(kind).to_uppercase()).font(theme::strong_font(11.0)).color(c));
        });
}

/// "The servers are back" (web `WowBackDialog`): opened by `CoreEvent::WowServersBack`, with
/// the sound the core already played; Esc, a click outside or the button closes it.
pub fn back_popup(app: &mut DissonanceApp, ctx: &egui::Context) {
    if !app.wow_back {
        return;
    }
    let p = theme::pal();
    let status = app.store.wow_status();
    let mut close = false;
    let modal = egui::Modal::new(egui::Id::new("wow_back_popup")).frame(super::dialogs::dialog_frame()).show(ctx, |ui| {
        ui.set_width(360.0);
        ui.vertical_centered(|ui| {
            let (icon, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
            egui::Image::new(super::game_card::wow_badge()).paint_at(ui, icon);
            // The online dot at the icon's corner, as on the rail's key.
            let dot = icon.right_bottom() + Vec2::new(-6.0, -6.0);
            ui.painter().circle_filled(dot, 10.0, p.surface);
            ui.painter().circle_filled(dot, 7.0, color("online"));
            ui.add_space(14.0);
            ui.label(RichText::new(t("wowStatus.back.title")).font(theme::strong_font(18.0)).color(p.text));
            ui.add_space(6.0);
            ui.add(egui::Label::new(RichText::new(t("wowStatus.back.body")).size(13.0).color(p.text_muted)).wrap());
        });
        if let Some(s) = status.as_deref().filter(|s| !s.rulesets.is_empty()) {
            ui.add_space(14.0);
            for r in &s.rulesets {
                let rk = WowForeverStatus::kind(&r.status);
                Frame::NONE
                    .fill(p.rail_bg.gamma_multiply(0.6))
                    .corner_radius(theme::cr(6))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&r.name).size(13.0).color(p.text));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(label(rk)).font(theme::strong_font(12.0)).color(p.text_muted));
                                let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                ui.painter().circle_filled(dot.center(), 4.0, color(rk));
                            });
                        });
                    });
                ui.add_space(2.0);
            }
        }
        ui.add_space(18.0);
        if ui.add(crate::widgets::Btn::primary(t("wowStatus.back.ok")).wide()).clicked() {
            close = true;
        }
    });
    if close || modal.should_close() {
        app.wow_back = false;
    }
}
