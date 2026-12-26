//! Stickers (the web's `StickerPicker.tsx` and sticker messages): a
//! message that is exactly `<sticker:id>` shows the sticker big; the
//! composer's sticker key lists the stickers of every server the user is
//! in, by server, and sends one on its own.

use crate::widgets::Tip as _;
use crate::app::DissonanceApp;
use crate::i18n::{t, tf};
use crate::{icons, theme};
use dissonance_core::models::Sticker;
use egui::{Align2, FontId, Frame, Margin, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2};

/// Shown size of a sticker in a message (Discord's 160 px).
pub const SIZE: f32 = 160.0;
const WIDTH: f32 = 420.0;
const COLS: usize = 4;

/// The sticker id when the whole message is one sticker.
pub fn sticker_of(content: &str) -> Option<&str> {
    let id = content.trim().strip_prefix("<sticker:")?.strip_suffix('>')?;
    let ok = id.len() == 36
        && id.chars().enumerate().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { c == '-' } else { c.is_ascii_hexdigit() });
    ok.then_some(id)
}

pub fn url(id: &str) -> String {
    crate::emoji::server_url(&format!("/api/stickers/{id}"))
}

/// A sticker message: big, its name on hover; a note once it's removed.
pub fn message(app: &DissonanceApp, ui: &mut Ui, id: &str) {
    let p = theme::pal();
    let src = url(id);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(SIZE), Sense::hover());
    let removed = matches!(egui::Image::new(src.as_str()).load_for_size(ui.ctx(), rect.size()), Err(_));
    if removed {
        let note = Rect::from_min_size(rect.min, Vec2::new(150.0, 34.0));
        ui.painter().rect_stroke(note, crate::theme::cr(8), Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
        ui.painter().text(note.center(), Align2::CENTER_CENTER, t("sticker.removed"), FontId::proportional(12.0), p.text_faint);
        return;
    }
    super::paint_or_skeleton(ui, egui::Image::new(src.as_str()), rect, 8);
    // The name when it's one of mine; a stranger's sticker just says so.
    let tip = app
        .store
        .usable_stickers()
        .into_iter()
        .find(|s| s.id == id)
        .map(|s| match s.description.filter(|d| !d.trim().is_empty()) {
            Some(d) => format!("{} — {d}", s.name),
            None => s.name,
        })
        .unwrap_or_else(|| t("sticker.one").into());
    resp.tip(tip);
}

/// The picker's state between frames.
#[derive(Default)]
pub struct StickerPickerState {
    pub open: bool,
    pub search: String,
    hovered: Option<Sticker>,
}

/// The composer's sticker key; returns the token to send when one is picked.
pub fn key(app: &mut DissonanceApp, ui: &mut Ui, button: &egui::Response) -> Option<String> {
    if button.clicked() {
        // Open in another box (chat / thread): this click opens it here instead.
        let open = !app.sticker_picker.open || app.sticker_slot != app.composer_slot;
        app.sticker_picker = StickerPickerState { open, ..Default::default() };
        app.sticker_slot = app.composer_slot;
        if open {
            let _ = app.cmd_tx.send(dissonance_core::Cmd::LoadUsableStickers);
        }
    }
    if !app.sticker_picker.open || app.sticker_slot != app.composer_slot {
        return None;
    }
    let p = theme::pal();
    let screen = ui.ctx().screen_rect();
    let anchor = egui::pos2(button.rect.right().min(screen.right() - 8.0), button.rect.top() - 8.0);
    let mut picked = None;
    let area = egui::Area::new(egui::Id::new("sticker_picker_area"))
        .order(egui::Order::Foreground)
        .pivot(Align2::RIGHT_BOTTOM)
        .fixed_pos(anchor)
        .constrain(true)
        .show(ui.ctx(), |ui| {
            Frame::NONE
                .fill(p.main_bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(crate::theme::cr(12))
                .inner_margin(Margin::same(12))
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| picked = panel(app, ui));
        });
    if picked.is_some() {
        app.sticker_picker.open = false;
        return picked;
    }
    let outside = ui.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer() && !button.contains_pointer();
    if outside || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.sticker_picker.open = false;
    }
    None
}

fn panel(app: &mut DissonanceApp, ui: &mut Ui) -> Option<String> {
    let p = theme::pal();
    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing = Vec2::new(0.0, 8.0);

    Frame::NONE.fill(p.rail).corner_radius(crate::theme::cr(8)).stroke(Stroke::new(1.0_f32, p.line)).inner_margin(Margin::symmetric(10, 0)).show(ui, |ui| {
        ui.set_width(WIDTH - 20.0);
        ui.set_height(36.0);
        ui.horizontal_centered(|ui| {
            ui.label(egui::RichText::new(icons::SEARCH).size(14.0).color(p.text_faint));
            let edit = ui.add(
                egui::TextEdit::singleline(&mut app.sticker_picker.search)
                    .frame(false)
                    .font(FontId::proportional(13.0))
                    .hint_text(t("sticker.search"))
                    .desired_width(f32::INFINITY),
            );
            if !edit.has_focus() && ui.memory(|m| m.focused().is_none()) {
                edit.request_focus();
            }
        });
    });

    let q = app.sticker_picker.search.trim().to_lowercase();
    let all = app.store.usable_stickers();
    let matches = |s: &Sticker| {
        q.is_empty()
            || s.name.to_lowercase().contains(&q)
            || s.emoji.as_deref().is_some_and(|e| e.contains(q.as_str()))
            || s.description.as_deref().is_some_and(|d| d.to_lowercase().contains(&q))
    };
    // By server, in the API's order (servers by name, stickers by name).
    let mut sections: Vec<(String, Vec<Sticker>)> = Vec::new();
    for s in all.into_iter().filter(|s| matches(s)) {
        match sections.last_mut() {
            Some((_, list)) if list[0].server_id == s.server_id => list.push(s),
            _ => sections.push((s.server_name.clone().unwrap_or_else(|| t("settings.about.server").into()), vec![s])),
        }
    }

    let mut picked = None;
    let mut hovered = None;
    ScrollArea::vertical().max_height(320.0).min_scrolled_height(320.0).auto_shrink([false, false]).show(ui, |ui| {
        if sections.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.set_max_width(WIDTH - 60.0);
                ui.label(theme::faint(if q.is_empty() {
                    t("sticker.empty")
                } else {
                    t("sticker.none")
                }));
            });
            return;
        }
        let cell = (ui.available_width() - 4.0 * (COLS as f32 - 1.0)) / COLS as f32;
        for (server, list) in &sections {
            ui.label(egui::RichText::new(server.to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
            for row in list.chunks(COLS) {
                let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), cell), Sense::hover());
                for (i, s) in row.iter().enumerate() {
                    let r = Rect::from_min_size(Pos2::new(line.left() + i as f32 * (cell + 4.0), line.top()), Vec2::splat(cell));
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let resp = ui.interact(r, ui.id().with(("sticker_cell", &s.id)), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(r, crate::theme::cr(8), p.hover_bg);
                        hovered = Some(s.clone());
                    }
                    super::paint_or_skeleton(ui, egui::Image::new(url(&s.id)), r.shrink(6.0), 6);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        picked = Some(s.token.clone());
                    }
                }
            }
            ui.add_space(4.0);
        }
    });
    if hovered.is_some() {
        app.sticker_picker.hovered = hovered;
    }

    // Footer: the sticker in focus.
    let (bar, _) = ui.allocate_exact_size(Vec2::new(WIDTH, 44.0), Sense::hover());
    ui.painter().rect_filled(bar, crate::theme::cr(8), p.rail);
    match &app.sticker_picker.hovered {
        Some(s) => {
            egui::Image::new(url(&s.id)).paint_at(ui, Rect::from_center_size(Pos2::new(bar.left() + 24.0, bar.center().y), Vec2::splat(30.0)));
            let title = format!("{}{}", s.emoji.as_deref().map(|e| format!("{e} ")).unwrap_or_default(), s.name);
            let sub = s.description.clone().filter(|d| !d.trim().is_empty()).unwrap_or_else(|| tf("emoji.fromServer", &[("server", s.server_name.as_deref().unwrap_or(t("sticker.aServer")))]));
            let name = crate::widgets::elided(ui, &title, theme::strong_font(13.0), p.text, WIDTH - 60.0);
            ui.painter().galley(Pos2::new(bar.left() + 46.0, bar.top() + 6.0), name, p.text);
            let d = crate::widgets::elided(ui, &sub, FontId::proportional(11.0), p.text_faint, WIDTH - 60.0);
            ui.painter().galley(Pos2::new(bar.left() + 46.0, bar.top() + 24.0), d, p.text_faint);
        }
        None => {
            ui.painter().text(Pos2::new(bar.left() + 12.0, bar.center().y), Align2::LEFT_CENTER, t("sticker.pick"), FontId::proportional(12.0), p.text_faint);
        }
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_message_tokens_only() {
        let id = "ca71b1e1-768e-4e5a-8a66-8dde81289e38";
        assert_eq!(sticker_of(&format!("<sticker:{id}>")), Some(id));
        assert_eq!(sticker_of(&format!("  <sticker:{id}>\n")), Some(id));
        assert_eq!(sticker_of(&format!("look <sticker:{id}>")), None);
        assert_eq!(sticker_of("<sticker:not-a-uuid>"), None);
    }
}
