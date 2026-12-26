//! Settings › My Account › two-factor sign-in (the web's
//! `TwoFactorSettings`).
//!
//! The card says whether it's on and how many backup codes are left. Turning
//! it on is a dialog in steps: the password again (accounts that only use
//! Google skip it: the setup is tried without one first), then the QR code
//! with the key to type by hand and a first code from the app, then the ten
//! backup codes — shown this once, to copy or save; that step closes only with
//! "I've saved them". Turning it off and new backup codes take a current code
//! (from the app, or a backup code).
//!
//! The sign-in step lives in `start.rs` and uses [`clean_code`] / [`code_complete`].

use crate::app::DissonanceApp;
use crate::i18n::{t, tn};
use crate::{icons, theme};
use dissonance_core::{Cmd, TwoFactorEvent};
use egui::{Align, Color32, Context, FontId, Frame, Layout, Margin, RichText, Stroke, Ui, Vec2};

const W: f32 = 400.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Flow {
    Enable,
    Disable,
    Codes,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    /// Waiting to know whether the account has a password.
    Checking,
    Password,
    Scan,
    Confirm,
    Backup,
}

struct Dialog {
    flow: Flow,
    step: Step,
    password: String,
    code: String,
    secret: String,
    qr: Option<Vec<u8>>,
    codes: Vec<String>,
    busy: bool,
    error: Option<String>,
    copied: Option<(&'static str, std::time::Instant)>,
}

/// What the card and its dialog keep between frames.
#[derive(Default)]
pub struct TwoFactorUi {
    /// `(on, backup codes left)` once loaded.
    status: Option<(bool, u32)>,
    requested: bool,
    dialog: Option<Dialog>,
}

/// What can be typed: six digits, or a backup code's letters, digits and dash.
pub fn clean_code(input: &str, allow_backup: bool) -> String {
    if allow_backup {
        input.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(9).collect()
    } else {
        input.chars().filter(|c| c.is_ascii_digit()).take(6).collect()
    }
}

/// Six digits, or a whole backup code (the dash optional).
pub fn code_complete(code: &str, allow_backup: bool) -> bool {
    if code.len() == 6 && code.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let plain: String = code.chars().filter(|c| *c != '-').collect();
    allow_backup && plain.len() == 8 && plain.chars().all(|c| c.is_ascii_alphanumeric()) && code.chars().filter(|c| *c == '-').count() <= 1
}

/// The key in groups of four, easier to type.
pub fn group_secret(secret: &str) -> String {
    secret.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join(" ")
}

/// The backup codes as a text file to keep.
fn codes_file(codes: &[String], account: &str) -> String {
    let mut s = format!("Dissonance — {account}\n\n");
    for c in codes {
        s.push_str(c);
        s.push('\n');
    }
    s
}

/// Whether two-factor is on, once the card has loaded it (fresher than `Me`).
pub fn known_on(app: &DissonanceApp) -> Option<bool> {
    app.two_factor.status.map(|s| s.0)
}

/// A core answer for the settings.
pub fn on_event(app: &mut DissonanceApp, ev: TwoFactorEvent) {
    let ui = &mut app.two_factor;
    match ev {
        TwoFactorEvent::Status { enabled, backup_codes_left } => ui.status = Some((enabled, backup_codes_left)),
        TwoFactorEvent::Setup { secret, qr_png } => {
            if let Some(d) = ui.dialog.as_mut() {
                d.busy = false;
                d.secret = secret;
                d.qr = Some(qr_png);
                d.step = Step::Scan;
                d.password.clear();
            }
        }
        TwoFactorEvent::NeedsPassword => {
            if let Some(d) = ui.dialog.as_mut() {
                d.busy = false;
                d.step = Step::Password;
            }
        }
        TwoFactorEvent::BackupCodes(codes) => {
            if let Some(d) = ui.dialog.as_mut() {
                d.busy = false;
                d.codes = codes;
                d.step = Step::Backup;
                d.code.clear();
                if d.flow == Flow::Enable {
                    app.toast(crate::app::ToastKind::Success, t("settings.twoFactor.turnedOn").to_string());
                }
            }
        }
        TwoFactorEvent::Disabled => {
            ui.dialog = None;
            app.toast(crate::app::ToastKind::Success, t("settings.twoFactor.turnedOff").to_string());
        }
        TwoFactorEvent::Failed { message } => {
            if let Some(d) = ui.dialog.as_mut() {
                d.busy = false;
                d.code.clear();
                // A first try without a password that failed otherwise: ask for it anyway.
                if d.step == Step::Checking {
                    d.step = Step::Password;
                }
                d.error = Some(message);
            }
        }
    }
}

/// The card, under "Nudges".
pub fn card(app: &mut DissonanceApp, ui: &mut Ui) {
    if !app.two_factor.requested {
        app.two_factor.requested = true;
        let _ = app.cmd_tx.send(Cmd::LoadTwoFactor);
    }
    let p = theme::pal();
    let status = app.two_factor.status;
    let enabled = status.is_some_and(|s| s.0);
    let mut open: Option<Flow> = None;
    super::frame::grid_card(ui, |ui| {
        ui.horizontal(|ui| {
            let buttons_w = if enabled { 290.0 } else { 110.0 };
            ui.allocate_ui(Vec2::new((ui.available_width() - buttons_w).max(120.0), 0.0), |ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t("settings.twoFactor.title")).font(theme::strong_font(14.0)).color(p.text));
                        if enabled {
                            badge(ui, &format!("{}  {}", icons::SHIELD_CHECK, t("settings.twoFactor.on")));
                        }
                    });
                    let hint = if enabled {
                        tn("settings.twoFactor.onHint", status.map_or(0, |s| s.1) as i64, &[])
                    } else {
                        t("settings.twoFactor.offHint").to_string()
                    };
                    ui.add(egui::Label::new(RichText::new(hint).size(12.0).color(p.text_faint)).wrap());
                });
            });
            if status.is_some() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if enabled {
                        if outline_button(ui, t("settings.twoFactor.turnOff"), p.red).clicked() {
                            open = Some(Flow::Disable);
                        }
                        if filled_button(ui, t("settings.twoFactor.newCodes"), p.surface, p.text).clicked() {
                            open = Some(Flow::Codes);
                        }
                    } else if filled_button(ui, t("settings.twoFactor.turnOn"), p.accent, crate::theme::pal().accent_text).clicked() {
                        open = Some(Flow::Enable);
                    }
                });
            }
        });
    });
    if let Some(flow) = open {
        let step = if flow == Flow::Enable { Step::Checking } else { Step::Confirm };
        app.two_factor.dialog = Some(Dialog {
            flow,
            step,
            password: String::new(),
            code: String::new(),
            secret: String::new(),
            qr: None,
            codes: Vec::new(),
            busy: flow == Flow::Enable,
            error: None,
            copied: None,
        });
        if flow == Flow::Enable {
            let _ = app.cmd_tx.send(Cmd::TwoFactorSetup { password: None });
        }
    }
}

fn badge(ui: &mut Ui, text: &str) {
    let p = theme::pal();
    Frame::NONE
        .fill(p.green.gamma_multiply(0.15))
        .corner_radius(crate::theme::cr(10))
        .inner_margin(Margin::symmetric(8, 1))
        .show(ui, |ui| ui.label(RichText::new(text).font(theme::strong_font(11.0)).color(p.green)));
}

fn filled_button(ui: &mut Ui, text: &str, fill: Color32, color: Color32) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).font(theme::strong_font(13.0)).color(color)).fill(fill).corner_radius(crate::theme::cr(8)).min_size(Vec2::new(0.0, 32.0));
    ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn outline_button(ui: &mut Ui, text: &str, color: Color32) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).font(theme::strong_font(13.0)).color(color))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.6)))
        .corner_radius(crate::theme::cr(8))
        .min_size(Vec2::new(0.0, 32.0));
    ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The open dialog, if any.
pub fn dialog(app: &mut DissonanceApp, ctx: &Context) {
    let Some(mut d) = app.two_factor.dialog.take() else { return };
    let p = theme::pal();
    let allow_backup = d.flow != Flow::Enable;
    let account = app.store.me().map(|m| m.username.clone().unwrap_or(m.display_name.clone())).unwrap_or_default();
    let mut close = false;
    let mut send: Option<Cmd> = None;

    let title = match (d.step, d.flow) {
        (Step::Backup, _) => t("settings.twoFactor.backupTitle"),
        (_, Flow::Enable) => t("settings.twoFactor.enableTitle"),
        (_, Flow::Disable) => t("settings.twoFactor.disableTitle"),
        (_, Flow::Codes) => t("settings.twoFactor.codesTitle"),
    };

    let m = egui::Modal::new(egui::Id::new("two_factor_dialog"))
        .frame(Frame::NONE.fill(p.column).corner_radius(crate::theme::cr(14)).stroke(Stroke::new(1.0_f32, p.border)).inner_margin(Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(W - 40.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(icons::SHIELD_CHECK).size(17.0).color(p.accent));
                ui.label(RichText::new(title).font(theme::strong_font(16.0)).color(p.text));
            });
            ui.add_space(10.0);
            let body = |ui: &mut Ui, text: &str| {
                ui.add(egui::Label::new(RichText::new(text).size(13.0).color(p.text_muted)).wrap());
            };
            let mut submit = false;

            match d.step {
                Step::Checking => {
                    ui.add(egui::Spinner::new().size(20.0).color(p.text_muted));
                }
                Step::Password => {
                    body(ui, t("settings.twoFactor.passwordHint"));
                    ui.add_space(8.0);
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut d.password)
                            .password(true)
                            .hint_text(t("settings.twoFactor.password"))
                            .desired_width(f32::INFINITY)
                            .margin(Margin::symmetric(10, 8)),
                    );
                    if !r.has_focus() && d.password.is_empty() && d.error.is_none() {
                        r.request_focus();
                    }
                    submit = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                }
                Step::Scan => {
                    body(ui, t("settings.twoFactor.scanHint"));
                    ui.add_space(10.0);
                    if let Some(png) = &d.qr {
                        // A 200 px white square in the middle (web `bg-white p-2`).
                        ui.horizontal(|ui| {
                            ui.add_space(((ui.available_width() - 200.0) / 2.0).max(0.0));
                            Frame::NONE.fill(Color32::WHITE).corner_radius(crate::theme::cr(8)).inner_margin(Margin::same(8)).show(ui, |ui| {
                                // The key in the address: a new setup is a new picture, never a cached one.
                                let uri = format!("bytes://two-factor-{}.png", d.secret);
                                ui.add(egui::Image::from_bytes(uri, png.clone()).fit_to_exact_size(Vec2::splat(184.0)).texture_options(egui::TextureOptions::NEAREST));
                            });
                        });
                    }
                    ui.add_space(10.0);
                    ui.label(RichText::new(t("settings.twoFactor.manualKey").to_uppercase()).font(theme::strong_font(10.0)).color(p.text_faint));
                    Frame::NONE.fill(p.input_bg).corner_radius(crate::theme::cr(8)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let w = ui.available_width() - 34.0;
                            ui.allocate_ui(Vec2::new(w, 0.0), |ui| {
                                ui.set_width(w);
                                ui.add(egui::Label::new(RichText::new(group_secret(&d.secret)).font(FontId::monospace(13.0)).color(p.text)).wrap());
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let copied = d.copied.is_some_and(|(w, at)| w == "secret" && at.elapsed().as_secs_f32() < 1.5);
                                let icon = if copied { icons::CHECK } else { icons::COPY };
                                if ui.add(crate::widgets::IconButton::new(icon, t("common.copy")).size(26.0, 15.0)).clicked() {
                                    ui.ctx().copy_text(d.secret.clone());
                                    d.copied = Some(("secret", std::time::Instant::now()));
                                }
                            });
                        });
                    });
                }
                Step::Confirm => {
                    body(ui, t(if d.flow == Flow::Disable { "settings.twoFactor.disableHint" } else { "settings.twoFactor.codesHint" }));
                }
                Step::Backup => {
                    body(ui, t("settings.twoFactor.backupHint"));
                    ui.add_space(8.0);
                    Frame::NONE.fill(p.input_bg).corner_radius(crate::theme::cr(8)).inner_margin(Margin::same(12)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 6.0; // web `gap-y-1.5`
                        let half = (ui.available_width() - 16.0) / 2.0;
                        for pair in d.codes.chunks(2) {
                            ui.horizontal(|ui| {
                                for c in pair {
                                    ui.allocate_ui_with_layout(Vec2::new(half, 20.0), Layout::top_down(Align::Center), |ui| {
                                        ui.label(RichText::new(c).font(FontId::monospace(14.0)).color(p.text));
                                    });
                                }
                            });
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let w = (ui.available_width() - 8.0) / 2.0;
                        let copied = d.copied.is_some_and(|(w, at)| w == "codes" && at.elapsed().as_secs_f32() < 1.5);
                        let copy_label = format!("{}  {}", if copied { icons::CHECK } else { icons::COPY }, t(if copied { "settings.twoFactor.copied" } else { "common.copy" }));
                        let b = egui::Button::new(RichText::new(copy_label).font(theme::strong_font(13.0)).color(p.text)).fill(p.surface).corner_radius(crate::theme::cr(8)).min_size(Vec2::new(w, 32.0));
                        if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            ui.ctx().copy_text(d.codes.join("\n"));
                            d.copied = Some(("codes", std::time::Instant::now()));
                        }
                        let save_label = format!("{}  {}", icons::DOWNLOAD, t("settings.twoFactor.download"));
                        let b = egui::Button::new(RichText::new(save_label).font(theme::strong_font(13.0)).color(p.text)).fill(p.surface).corner_radius(crate::theme::cr(8)).min_size(Vec2::new(w, 32.0));
                        if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            if let Some(path) = rfd::FileDialog::new().set_file_name("dissonance-backup-codes.txt").add_filter("text", &["txt"]).save_file() {
                                let _ = std::fs::write(path, codes_file(&d.codes, &account));
                            }
                        }
                    });
                    if d.copied.is_some() {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
                    }
                }
            }

            // The code field (scan and confirm).
            if matches!(d.step, Step::Scan | Step::Confirm) {
                ui.add_space(10.0);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut d.code)
                        .font(FontId::monospace(20.0))
                        .horizontal_align(Align::Center)
                        .hint_text("000000")
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(10, 8)),
                );
                d.code = clean_code(&d.code, allow_backup);
                if d.step == Step::Confirm && !r.has_focus() && d.code.is_empty() && d.error.is_none() {
                    r.request_focus();
                }
                submit |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if allow_backup {
                    ui.label(RichText::new(t("settings.twoFactor.backupAccepted")).size(12.0).color(p.text_faint));
                }
            }

            if let Some(e) = &d.error {
                ui.add_space(6.0);
                ui.label(RichText::new(format!("{}  {e}", icons::CIRCLE_ALERT)).size(13.0).color(p.red));
            }

            // Buttons.
            ui.add_space(14.0);
            let ready = match d.step {
                Step::Checking => false,
                Step::Password => !d.password.is_empty(),
                Step::Scan | Step::Confirm => code_complete(&d.code, allow_backup),
                Step::Backup => true,
            } && !d.busy;
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = match (d.step, d.flow) {
                        (Step::Checking | Step::Password, _) => t("common.next"),
                        (Step::Scan, _) => t("settings.twoFactor.turnOn"),
                        (Step::Backup, _) => t("settings.twoFactor.saved"),
                        (_, Flow::Disable) => t("settings.twoFactor.turnOff"),
                        _ => t("settings.twoFactor.newCodes"),
                    };
                    let danger = d.flow == Flow::Disable && d.step == Step::Confirm;
                    let fill = if danger { p.red } else { p.accent };
                    let b = egui::Button::new(RichText::new(label).font(theme::strong_font(14.0)).color(Color32::WHITE))
                        .fill(if ready { fill } else { fill.gamma_multiply(0.5) })
                        .corner_radius(crate::theme::cr(8))
                        .min_size(Vec2::new(110.0, 36.0));
                    if ui.add_enabled(ready, b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        submit = true;
                    }
                    if d.step != Step::Backup {
                        let c = egui::Button::new(RichText::new(t("common.cancel")).size(14.0).color(p.text)).frame(false);
                        if ui.add(c).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            close = true;
                        }
                    }
                    if d.busy {
                        ui.add(egui::Spinner::new().size(16.0).color(p.text_muted));
                    }
                });
            });

            if submit && ready {
                d.error = None;
                match d.step {
                    Step::Password => {
                        d.busy = true;
                        send = Some(Cmd::TwoFactorSetup { password: Some(d.password.clone()) });
                    }
                    Step::Scan => {
                        d.busy = true;
                        send = Some(Cmd::TwoFactorEnable { code: d.code.clone() });
                    }
                    Step::Confirm => {
                        d.busy = true;
                        let code = d.code.clone();
                        send = Some(if d.flow == Flow::Disable { Cmd::TwoFactorDisable { code } } else { Cmd::TwoFactorNewCodes { code } });
                    }
                    Step::Backup => close = true,
                    Step::Checking => {}
                }
            }
        });

    // The backup codes are shown once: Escape and clicking outside don't close them.
    if m.should_close() && d.step != Step::Backup {
        close = true;
    }
    if let Some(cmd) = send {
        let _ = app.cmd_tx.send(cmd);
    }
    // Closed: whatever was typed goes with it.
    if !close {
        app.two_factor.dialog = Some(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_rules_match_the_web() {
        assert_eq!(clean_code("12 34-56x7", false), "123456");
        assert_eq!(clean_code("AB2C-D3EF!", true), "ab2c-d3ef");
        assert!(code_complete("123456", false));
        assert!(!code_complete("ab2c-d3ef", false));
        assert!(code_complete("ab2cd3ef", true));
        assert!(code_complete("ab2c-d3ef", true));
        assert!(!code_complete("ab2c-d3", true));
        assert!(!code_complete("12345", true));
        assert_eq!(group_secret("JBSWY3DPEHPK3PXP"), "JBSW Y3DP EHPK 3PXP");
        assert_eq!(codes_file(&["a".into(), "b".into()], "ana"), "Dissonance — ana\n\na\nb\n");
    }
}
