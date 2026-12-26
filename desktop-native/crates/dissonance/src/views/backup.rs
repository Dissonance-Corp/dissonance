//! The backup of encrypted messages (docs/e2ee.md §15; the web's `BackupSettings` and
//! `BackupDialogs`): the card in Settings › Sessions, the recovery key shown once, and
//! what the app asks by itself, once per account on this machine: the offer to turn the
//! backup on after an encrypted conversation was on screen, and, when the account has a
//! backup this device cannot read yet, the recovery key.

use crate::app::{Confirm, DissonanceApp};
use crate::i18n::{t, tf};
use crate::widgets::{Btn, Kind};
use crate::{icons, theme};
use dissonance_core::e2ee::BackupState;
use dissonance_core::Cmd;
use egui::{Align, Context, FontId, Frame, Layout, Margin, RichText, Stroke, Ui, Vec2};

/// What the screens keep between frames.
#[derive(Default)]
pub struct BackupUi {
    /// The recovery key on screen (and whether it replaced another), and the "I saved
    /// it" box.
    pub key: Option<(String, bool)>,
    pub saved: bool,
    /// What the person is typing as the recovery key.
    pub typed: String,
    /// The status was asked for in this session.
    requested: bool,
    /// An encrypted conversation was on screen.
    pub seen_encrypted: bool,
    /// Prompts answered in this run (the config remembers them across runs).
    answered: Vec<&'static str>,
}

const OFFERED: &str = "offered";
const ASKED: &str = "asked";

fn prompted(user: &str, what: &str) -> bool {
    dissonance_core::config::Config::load().backup_prompted.iter().any(|p| *p == format!("{what}:{user}"))
}

fn answer(app: &mut DissonanceApp, what: &'static str) {
    app.backup.answered.push(what);
    if let Some(me) = app.store.me() {
        let entry = format!("{what}:{}", me.id);
        dissonance_core::config::update(|c| {
            if !c.backup_prompted.contains(&entry) {
                c.backup_prompted.push(entry);
            }
        });
    }
}

/// Asks where the backup stands, once per session (the screens then follow the store).
fn request(app: &mut DissonanceApp) {
    if !app.backup.requested && app.store.e2ee_ready() {
        app.backup.requested = true;
        let _ = app.cmd_tx.send(Cmd::LoadBackup);
    }
}

fn size(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    if bytes >= MB {
        let mb = (bytes as f64 / MB as f64 * 10.0).round() / 10.0;
        format!("{} MB", if mb.fract() == 0.0 { format!("{mb:.0}") } else { format!("{mb:.1}") })
    } else if bytes >= 1024 {
        format!("{} KB", (bytes as f64 / 1024.0).round() as u64)
    } else {
        format!("{bytes} B")
    }
}

fn outline_danger(ui: &mut Ui, text: &str, enabled: bool) -> bool {
    let p = theme::pal();
    let b = egui::Button::new(RichText::new(text).font(theme::strong_font(13.0)).color(p.red))
        .fill(egui::Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0_f32, p.red.gamma_multiply(0.6)))
        .corner_radius(8)
        .min_size(Vec2::new(0.0, 32.0));
    ui.add_enabled(enabled, b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Where the recovery key is typed, with "Restore", and `extra` at the far left (a link,
/// web `mr-auto`) or right next to it (a button).
fn restore_form(app: &mut DissonanceApp, ui: &mut Ui, busy: bool, error: Option<&str>, extra_left: bool, extra: impl FnOnce(&mut DissonanceApp, &mut Ui)) {
    let p = theme::pal();
    ui.label(RichText::new(t("e2ee.backup.keyLabel").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_muted));
    ui.add(
        egui::TextEdit::singleline(&mut app.backup.typed)
            .hint_text(RichText::new(t("e2ee.backup.keyPlaceholder")).color(p.text_faint))
            .font(FontId::monospace(14.0))
            .desired_width(f32::INFINITY)
            .margin(Margin::symmetric(10, 9))
            .background_color(p.field),
    );
    if let Some(error) = error {
        ui.label(RichText::new(error).size(13.0).color(p.text_danger));
    }
    ui.add_space(4.0);
    let mut extra = Some(extra);
    ui.horizontal(|ui| {
        if extra_left {
            if let Some(extra) = extra.take() {
                extra(app, ui);
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let ready = !busy && !app.backup.typed.trim().is_empty();
            if ui.add(Btn::primary(t("e2ee.backup.restore")).enabled(ready)).clicked() {
                let _ = app.cmd_tx.send(Cmd::OpenBackup { recovery_key: app.backup.typed.trim().to_string() });
            }
            if let Some(extra) = extra.take() {
                extra(app, ui);
            }
        });
    });
}

/// A key at the right of the row and the text in the room it leaves, wrapping there (web:
/// `flex justify-between` with a `min-w-0` text column and a `shrink-0` key). Returns the key.
fn text_beside_key(ui: &mut Ui, key: impl FnOnce(&mut Ui) -> egui::Response, text: impl FnOnce(&mut Ui)) -> egui::Response {
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        let key = key(ui);
        ui.add_space(8.0);
        ui.with_layout(Layout::top_down(Align::Min), text);
        key
    })
    .inner
}

/// The card in Settings › Sessions, under end-to-end encryption.
pub fn card(app: &mut DissonanceApp, ui: &mut Ui) {
    request(app);
    let view = app.store.backup();
    let Some(status) = view.status else { return };
    let p = theme::pal();
    super::frame::card(ui, |ui| {
        let (glyph, color) = if status.state == BackupState::On { (icons::SHIELD_CHECK, p.text_success) } else { (icons::KEY_ROUND, p.text_muted) };
        // The title and what it does, wrapping in the room the "Ligar" key leaves (web: the
        // text column shrinks, the key keeps its size at the right).
        let text = |ui: &mut Ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(RichText::new(glyph).font(FontId::proportional(15.0)).color(color));
                ui.label(RichText::new(t("e2ee.backup.title")).font(theme::strong_font(14.0)).color(p.text));
            });
            let hint = match status.state {
                BackupState::On => tf("e2ee.backup.hint.on", &[("size", &size(status.bytes)), ("max", &size(status.max_bytes))]),
                BackupState::Locked => t("e2ee.backup.hint.locked").to_string(),
                BackupState::Off => t("e2ee.backup.hint.off").to_string(),
            };
            ui.add(egui::Label::new(RichText::new(hint).size(12.0).color(p.text_muted)).wrap());
            if status.state == BackupState::On && status.pending > 0 {
                ui.add(egui::Label::new(RichText::new(tf("e2ee.backup.uploading", &[("count", &status.pending.to_string())])).size(12.0).color(p.text_normal)).wrap());
            }
        };
        if status.state == BackupState::Off {
            let busy = view.busy;
            let key = text_beside_key(ui, |ui| ui.add(Btn::primary(t("e2ee.backup.turnOn")).enabled(!busy)), text);
            if key.clicked() {
                let _ = app.cmd_tx.send(Cmd::EnableBackup);
            }
        } else {
            ui.vertical(text);
        }
        match status.state {
            BackupState::On => {
                ui.horizontal(|ui| {
                    if ui.add(Btn::secondary(t("e2ee.backup.newKey")).enabled(!view.busy)).clicked() {
                        let _ = app.cmd_tx.send(Cmd::NewRecoveryKey);
                    }
                    if outline_danger(ui, t("e2ee.backup.turnOff"), !view.busy) {
                        app.confirm = Some(Confirm::DisableBackup);
                    }
                });
                if let Some(error) = &view.error {
                    ui.label(RichText::new(error).size(13.0).color(p.text_danger));
                }
            }
            BackupState::Locked => restore_form(app, ui, view.busy, view.error.as_deref(), true, |app, ui| {
                let link = egui::Label::new(RichText::new(t("e2ee.backup.lostKey")).font(theme::strong_font(12.0)).color(p.link)).sense(egui::Sense::click());
                if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    app.confirm = Some(Confirm::DisableBackup);
                }
            }),
            BackupState::Off => {
                if let Some(error) = &view.error {
                    ui.label(RichText::new(error).size(13.0).color(p.text_danger));
                }
            }
        }
    });
}

fn dialog(ctx: &Context, id: &str, glyph: &str, title: &str, body: &str, add: impl FnOnce(&mut Ui)) -> egui::ModalResponse<()> {
    let p = theme::pal();
    egui::Modal::new(egui::Id::new(id)).frame(super::dialogs::dialog_frame()).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(RichText::new(glyph).font(FontId::proportional(17.0)).color(p.text_brand));
            ui.label(RichText::new(title).font(theme::strong_font(17.0)).color(p.text));
        });
        ui.add_space(6.0);
        ui.label(RichText::new(body).size(13.5).color(p.text_normal));
        add(ui);
    })
}

/// The dialogs: the recovery key, and the two prompts. Over everything else.
pub fn modals(app: &mut DissonanceApp, ctx: &Context) {
    if !app.store.e2ee_ready() {
        return;
    }
    request(app);
    if let Some(key) = app.store.take_recovery_key() {
        app.backup.key = Some(key);
        app.backup.saved = false;
    }
    let p = theme::pal();

    // -- the recovery key, shown once -------------------------------------------------
    if let Some((key, replaced)) = app.backup.key.clone() {
        let mut done = false;
        dialog(ctx, "backup_key", icons::KEY_ROUND, t("e2ee.backup.key.title"), t("e2ee.backup.key.body"), |ui| {
            if replaced {
                ui.add_space(4.0);
                ui.label(RichText::new(t("e2ee.backup.key.replaced")).size(13.0).color(p.text_warning));
            }
            ui.add_space(12.0);
            Frame::NONE.fill(p.main_bg).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(8).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    // Seven groups, then six: two lines that read like the web's.
                    let groups: Vec<&str> = key.split(' ').collect();
                    for line in groups.chunks(7) {
                        ui.label(RichText::new(line.join(" ")).font(FontId::monospace(15.0)).color(p.text));
                    }
                });
            });
            ui.add_space(4.0);
            let copied_id = egui::Id::new("backup_key_copied");
            let copied = ui.data(|d| d.get_temp::<bool>(copied_id)).unwrap_or(false);
            let label = format!("{}  {}", if copied { icons::CHECK } else { icons::COPY }, if copied { t("e2ee.backup.key.copied") } else { t("common.copy") });
            let link = egui::Label::new(RichText::new(label).font(theme::strong_font(13.0)).color(p.link)).sense(egui::Sense::click());
            if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                ui.ctx().copy_text(key.clone());
                ui.data_mut(|d| d.insert_temp(copied_id, true));
            }
            ui.add_space(10.0);
            ui.checkbox(&mut app.backup.saved, RichText::new(t("e2ee.backup.key.saved")).size(13.5).color(p.text));
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if ui.add(Btn::primary(t("e2ee.backup.key.done")).enabled(app.backup.saved)).clicked() {
                    done = true;
                    ui.data_mut(|d| d.remove::<bool>(copied_id));
                }
            });
        });
        if done {
            app.backup.key = None;
        }
        // Nothing else is asked while the key is on screen.
        return;
    }

    let Some(me) = app.store.me().map(|m| m.id) else { return };
    let view = app.store.backup();
    let Some(status) = view.status else { return };
    let due = |app: &DissonanceApp, what: &'static str| !app.backup.answered.contains(&what) && !prompted(&me, what);

    // -- an account with a backup this device cannot read yet ----------------------------
    if status.state == BackupState::Locked && due(app, ASKED) {
        let mut later = false;
        let m = dialog(ctx, "backup_ask", icons::KEY_ROUND, t("e2ee.backup.restoreTitle"), t("e2ee.backup.hint.locked"), |ui| {
            ui.add_space(12.0);
            restore_form(app, ui, view.busy, view.error.as_deref(), false, |_, ui| {
                if ui.add(Btn::secondary(t("e2ee.backup.notNow"))).clicked() {
                    later = true;
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new(t("e2ee.backup.later")).size(12.0).color(p.text_muted));
        });
        if later || m.should_close() {
            answer(app, ASKED);
        }
        return;
    }
    // -- the offer, once an encrypted conversation was on screen -------------------------
    if status.state == BackupState::Off && app.backup.seen_encrypted && due(app, OFFERED) {
        let mut answered = false;
        let m = dialog(ctx, "backup_offer", icons::SHIELD_CHECK, t("e2ee.backup.offer.title"), t("e2ee.backup.offer.body"), |ui| {
            ui.add_space(8.0);
            ui.label(RichText::new(t("e2ee.backup.later")).size(12.0).color(p.text_muted));
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if ui.add(Btn::primary(t("e2ee.backup.turnOn")).enabled(!view.busy)).clicked() {
                    let _ = app.cmd_tx.send(Cmd::EnableBackup);
                    answered = true;
                }
                if ui.add(Btn::new(t("e2ee.backup.notNow"), Kind::Secondary)).clicked() {
                    answered = true;
                }
            });
        });
        if answered || m.should_close() {
            answer(app, OFFERED);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{size, text_beside_key};

    #[test]
    fn the_key_never_sits_on_the_text() {
        // A long hint in a narrow card: it wraps beside the key, never under it.
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(420.0, 400.0))),
            ..Default::default()
        };
        let (mut key, mut text) = (egui::Rect::NOTHING, egui::Rect::NOTHING);
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                key = text_beside_key(
                    ui,
                    |ui| ui.button("Ligar"),
                    |ui| {
                        let long = "Guarda suas mensagens criptografadas para que um aparelho ou navegador novo também possa lê-las, protegidas por uma chave de recuperação que só você tem.";
                        text = ui.add(egui::Label::new(long).wrap()).rect;
                    },
                )
                .rect;
            });
        });
        assert!(text.height() > 20.0, "the hint wraps: {text:?}");
        assert!(text.right() <= key.left(), "text {text:?} runs under the key {key:?}");
    }

    #[test]
    fn sizes_read_like_the_web() {
        assert_eq!(size(297), "297 B");
        assert_eq!(size(2048), "2 KB");
        assert_eq!(size(100 * 1024 * 1024), "100 MB");
        assert_eq!(size(1536 * 1024), "1.5 MB");
    }
}
