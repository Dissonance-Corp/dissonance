//! Safety numbers of an encrypted conversation (docs/e2ee.md §6): for each other person, the
//! 60 digits the two of them compare, in person or over another channel, and the way to
//! say they matched. Opened from the lock in the conversation's header.

use crate::app::DissonanceApp;
use crate::i18n::{t, tf};
use crate::icons;
use crate::theme;
use crate::widgets::IconButton;
use dissonance_core::e2ee::Trust;
use dissonance_core::Cmd;
use egui::{Align, Color32, Context, FontId, Frame, Layout, Margin, RichText, Stroke, Vec2};

pub fn open(app: &mut DissonanceApp, conversation_id: &str) {
    app.safety_view = Some(conversation_id.to_string());
    let _ = app.cmd_tx.send(Cmd::LoadSafetyNumbers { conversation_id: conversation_id.to_string() });
}

/// The 60 digits in 12 groups of 5, three lines of four: how they are read aloud.
pub fn grouped(digits: &str) -> Vec<String> {
    let groups: Vec<&str> = digits.as_bytes().chunks(5).filter_map(|c| std::str::from_utf8(c).ok()).collect();
    groups.chunks(4).map(|line| line.join("  ")).collect()
}

pub fn modal(app: &mut DissonanceApp, ctx: &Context) {
    let Some(conversation_id) = app.safety_view.clone() else { return };
    let p = theme::pal();
    let names: Vec<(String, String)> = app
        .store
        .dms()
        .into_iter()
        .find(|c| c.id == conversation_id)
        .map(|c| c.members.into_iter().map(|m| (m.id, m.display_name)).collect())
        .unwrap_or_default();
    let entries = app.store.safety_numbers(&conversation_id);
    let mut close = false;
    let m = egui::Modal::new(egui::Id::new("safety_numbers")).frame(super::dialogs::dialog_frame()).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}  {}", icons::SHIELD_CHECK, t("e2ee.safety.title"))).font(theme::strong_font(18.0)).color(p.text));
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if ui.add(IconButton::new(icons::X, t("common.close")).size(32.0, 16.0)).clicked() {
                    close = true;
                }
            });
        });
        ui.add_space(6.0);
        ui.label(RichText::new(t("e2ee.safety.body")).size(13.0).color(p.text_muted));
        ui.add_space(14.0);

        let Some(entries) = entries else {
            ui.label(RichText::new(t("common.loading")).size(13.0).color(p.text_faint));
            return;
        };
        for entry in entries {
            let name = names.iter().find(|(id, _)| *id == entry.user).map(|(_, n)| n.clone()).unwrap_or_else(|| t("chat.unknownUser").to_string());
            Frame::NONE.fill(p.main_bg).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(crate::theme::cr(10)).inner_margin(Margin::same(14)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&name).font(theme::strong_font(14.0)).color(p.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (glyph, text, color) = match entry.trust {
                            Trust::Verified => (icons::SHIELD_CHECK, t("e2ee.safety.verified"), p.green),
                            Trust::Changed => (icons::SHIELD_ALERT, t("e2ee.safety.changed"), p.yellow),
                            Trust::Unverified => (icons::SHIELD, t("e2ee.safety.unverified"), p.text_faint),
                        };
                        ui.label(RichText::new(format!("{glyph}  {text}")).size(12.0).color(color));
                    });
                });
                ui.add_space(8.0);
                let Some(digits) = &entry.digits else {
                    ui.label(RichText::new(t("e2ee.safety.unavailable")).size(12.0).color(p.text_faint));
                    return;
                };
                let covers = tf(if entry.account { "e2ee.safety.accountKey" } else { "e2ee.safety.devices" }, &[("name", &name)]);
                ui.label(RichText::new(covers).size(12.0).color(p.text_muted));
                ui.add_space(4.0);
                for line in grouped(digits) {
                    ui.label(RichText::new(line).font(FontId::monospace(18.0)).color(p.text));
                }
                ui.add_space(10.0);
                let (label, verified) = match entry.trust {
                    Trust::Verified => (t("e2ee.safety.unverify").to_string(), false),
                    _ => (t("e2ee.safety.verify").to_string(), true),
                };
                let button = egui::Button::new(RichText::new(label).font(theme::strong_font(13.0)).color(if verified { p.accent_text } else { p.text }))
                    .fill(if verified { p.accent } else { Color32::TRANSPARENT })
                    .stroke(Stroke::new(1.0_f32, if verified { p.accent } else { p.border }))
                    .corner_radius(crate::theme::cr(8))
                    .min_size(Vec2::new(0.0, 34.0));
                if ui.add(button).clicked() {
                    let _ = app.cmd_tx.send(Cmd::VerifySafetyNumber { conversation_id: conversation_id.clone(), user: entry.user.clone(), verified });
                }
            });
            ui.add_space(10.0);
        }
    });
    if close || m.should_close() {
        app.safety_view = None;
    }
}

#[cfg(test)]
mod tests {
    use super::grouped;

    #[test]
    fn the_number_reads_in_three_lines_of_four_groups() {
        let digits: String = (0..60).map(|i| char::from(b'0' + (i % 10) as u8)).collect();
        let lines = grouped(&digits);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "01234  56789  01234  56789");
        assert!(lines.iter().all(|l| l.split("  ").count() == 4));
    }
}
