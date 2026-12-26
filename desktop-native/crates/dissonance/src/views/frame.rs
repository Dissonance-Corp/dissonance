//! The frame both settings screens share (web `SettingsRail` and
//! `SettingsPage`): a 72 px icon rail drawn like the server list, and pages
//! with a colored header strip (icon tile, title, summary) over a centered
//! column of cards.

use crate::widgets::Tip as _;
use crate::{icons, theme};
use egui::{Align2, Color32, Context, CornerRadius, FontId, Frame, Margin, Rect, ScrollArea, Sense, Stroke, Ui, Vec2};

/// Widest the content column gets.
pub const COLUMN: f32 = 1100.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KeyTone {
    Normal,
    /// Accent tint (admin panel).
    Brand,
    /// Red glyph, red on hover (sign out, delete).
    Danger,
}

/// The rail on the left: `add` lays out keys top to bottom; `bottom` the
/// ones pinned to the end (sign out, close).
pub fn rail(ctx: &Context, id: &str, add: impl FnOnce(&mut Ui), bottom: impl FnOnce(&mut Ui)) {
    let p = theme::pal();
    egui::SidePanel::left(id.to_owned())
        .exact_width(72.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(p.rail))
        .show(ctx, |ui| {
            let r = ui.max_rect();
            ui.painter().vline(r.right() - 0.5, r.y_range(), Stroke::new(1.0_f32, p.line));
            ui.spacing_mut().item_spacing.y = 8.0;
            egui::TopBottomPanel::bottom(format!("{id}_bottom"))
                .show_separator_line(false)
                .frame(Frame::NONE.inner_margin(Margin { left: 0, right: 0, top: 8, bottom: 12 }))
                .show_inside(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    bottom(ui);
                });
            ScrollArea::vertical()
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.add_space(12.0);
                    add(ui);
                });
        });
}

/// One 48 px key with the server list's pill on the left (tall when
/// active) and ring around the active one.
pub fn rail_key(ui: &mut Ui, icon: &str, label: &str, active: bool, tone: KeyTone) -> egui::Response {
    let p = theme::pal();
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::hover());
    let rect = Rect::from_center_size(row.center(), Vec2::splat(48.0));
    let resp = ui.interact(rect, ui.id().with(("rail_key", label)), Sense::click());
    let hot = resp.hovered();
    let pill_h = if active { 40.0 } else if hot { 20.0 } else { 0.0 };
    let pill_h = ui.ctx().animate_value_with_time(resp.id.with("pill"), pill_h, 0.15);
    if pill_h > 0.5 {
        let pill = Rect::from_min_size(egui::pos2(row.left(), row.center().y - pill_h / 2.0), Vec2::new(4.0, pill_h));
        ui.painter().rect_filled(pill, CornerRadius { nw: 0, sw: 0, ne: 4, se: 4 }, p.text);
    }
    let (bg, fg) = if active {
        (p.accent, p.accent_text)
    } else {
        match (tone, hot) {
            (KeyTone::Normal, false) => (p.surface, p.text_muted),
            (KeyTone::Normal, true) | (KeyTone::Brand, true) => (p.accent, p.accent_text),
            (KeyTone::Brand, false) => (p.accent.gamma_multiply(0.15), p.accent),
            (KeyTone::Danger, false) => (p.surface, p.red),
            (KeyTone::Danger, true) => (p.red, Color32::WHITE),
        }
    };
    if active {
        ui.painter().rect_stroke(rect.expand(3.0), crate::theme::cr(13), Stroke::new(2.0_f32, p.accent), egui::StrokeKind::Middle);
    }
    ui.painter().rect_filled(rect, crate::theme::cr(10), bg);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(21.0), fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(label)
}

/// The short line under the first key.
pub fn rail_divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
    ui.painter().rect_filled(Rect::from_center_size(rect.center(), Vec2::new(32.0, 2.0)), crate::theme::cr(1), theme::line());
}

/// The close key (X), with Esc as its tip.
pub fn close_key(ui: &mut Ui) -> egui::Response {
    rail_key(ui, icons::X, crate::i18n::t("common.closeEsc"), false, KeyTone::Normal)
}

/// Margin each side of the centered column in a page `full` wide.
pub fn side(full: f32) -> f32 {
    ((full - COLUMN) / 2.0).max(40.0)
}

/// A page: the scrolling area with the header strip across the full width
/// and `body` in the centered column below.
pub fn page(ui: &mut Ui, icon: &str, color: Color32, title: &str, subtitle: &str, body: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let full = ui.available_width();
        let side = side(full);
        header(ui, full, side, icon, color, title, subtitle);
        Frame::NONE
            .inner_margin(Margin { left: side as i8, right: side as i8, top: 24, bottom: 112 })
            .show(ui, |ui| {
                ui.set_width((full - 2.0 * side).max(200.0));
                ui.spacing_mut().item_spacing.y = 8.0;
                body(ui);
            });
    });
}

fn header(ui: &mut Ui, full: f32, side: f32, icon: &str, color: Color32, title: &str, subtitle: &str) {
    let p = theme::pal();
    let h = if subtitle.is_empty() { 84.0 } else { 92.0 };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(full, h), Sense::hover());
    // 120° gradient from the section color (16%) to clear at 70%.
    let tint = color.gamma_multiply(0.16);
    let mid = rect.left() + rect.width() * 0.7;
    let mut mesh = egui::Mesh::default();
    // The slanted edge approximates the web's 120° angle.
    mesh.colored_vertex(rect.left_top(), tint);
    mesh.colored_vertex(egui::pos2(mid + rect.height() * 0.58, rect.top()), Color32::TRANSPARENT);
    mesh.colored_vertex(egui::pos2(mid, rect.bottom()), Color32::TRANSPARENT);
    mesh.colored_vertex(rect.left_bottom(), tint);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0_f32, p.line));
    let tile = Rect::from_min_size(egui::pos2(rect.left() + side, rect.center().y - 22.0), Vec2::splat(44.0));
    ui.painter().rect_filled(tile, crate::theme::cr(12), color.gamma_multiply(0.15));
    ui.painter().text(tile.center(), Align2::CENTER_CENTER, icon, FontId::proportional(22.0), color);
    let x = tile.right() + 14.0;
    let max_w = rect.right() - side - x;
    let t = crate::widgets::elided(ui, title, theme::strong_font(20.0), p.text, max_w);
    if subtitle.is_empty() {
        ui.painter().galley(egui::pos2(x, rect.center().y - t.size().y / 2.0), t, p.text);
    } else {
        let s = crate::widgets::elided(ui, subtitle, FontId::proportional(14.0), p.text_muted, max_w);
        let top = rect.center().y - (t.size().y + 2.0 + s.size().y) / 2.0;
        ui.painter().galley(egui::pos2(x, top), t.clone(), p.text);
        ui.painter().galley(egui::pos2(x, top + t.size().y + 2.0), s, p.text_muted);
    }
}

/// A settings card (web `SETTINGS_CARD` + `p-4`): column fill, line border,
/// radius 12, 16 px in, 14 px to the next card (`gap-3.5`).
pub fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let p = theme::pal();
    Frame::NONE
        .fill(p.column)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(crate::theme::cr(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            add(ui);
        });
    ui.add_space(14.0);
}

/// Hex color of the web, as the palette doesn't carry the section colors.
pub fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

// ---------------------------------------------------------------------------
// Profile pages ("My account", "Server profile"): a cover, a big photo half
// over it, the name edited in the title, and the save bar.
// ---------------------------------------------------------------------------

/// Height of a profile cover (web `SETTINGS_COVER`).
pub const COVER: f32 = 192.0;

/// A 135° gradient over `rect` (`mid` is the color halfway).
pub fn gradient_rect(ui: &Ui, rect: Rect, from: Color32, mid: Color32, to: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), from);
    mesh.colored_vertex(rect.right_top(), mid);
    mesh.colored_vertex(rect.right_bottom(), to);
    mesh.colored_vertex(rect.left_bottom(), mid);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// A round swatch with a 135° gradient.
pub fn gradient_dot(ui: &Ui, c: egui::Pos2, r: f32, from: Color32, to: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(c, from.lerp_to_gamma(to, 0.5));
    let n = 32;
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let v = Vec2::angled(a) * r;
        // Position along the top-left → bottom-right diagonal, 0..1.
        let t = ((v.x + v.y) / (2.0 * std::f32::consts::SQRT_2 * r) + 0.5).clamp(0.0, 1.0);
        mesh.colored_vertex(c + v, from.lerp_to_gamma(to, t));
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// The dark pill on a cover's top-right corner: a label, then `content_w`
/// of controls laid out left to right by `add`.
pub fn cover_pill(ui: &mut Ui, cover: Rect, label: &str, content_w: f32, add: impl FnOnce(&mut Ui)) {
    let p = theme::pal();
    let galley = ui.painter().layout_no_wrap(label.to_owned(), theme::strong_font(12.0), Color32::WHITE);
    let w = 12.0 + galley.size().x + 8.0 + content_w + 6.0;
    let pill = Rect::from_min_size(egui::pos2(cover.right() - 20.0 - w, cover.top() + 16.0), Vec2::new(w, 36.0));
    ui.painter().rect_filled(pill, crate::theme::cr(12), p.rail.gamma_multiply(0.55));
    ui.painter().galley(egui::pos2(pill.left() + 12.0, pill.center().y - galley.size().y / 2.0), galley.clone(), Color32::WHITE);
    let inner = Rect::from_min_max(egui::pos2(pill.left() + 12.0 + galley.size().x + 8.0, pill.top()), egui::pos2(pill.right() - 6.0, pill.bottom()));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.spacing_mut().item_spacing.x = 6.0;
    add(&mut child);
}

/// One round swatch of a cover pill (24 px, white ring when chosen).
pub fn swatch(ui: &mut Ui, on: bool, paint: impl FnOnce(&Ui, egui::Pos2, f32)) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    let grow = if resp.hovered() && !on { 1.0 } else { 0.0 };
    paint(ui, rect.center(), 12.0 + grow);
    if on {
        ui.painter().circle_stroke(rect.center(), 15.0, Stroke::new(2.0_f32, Color32::WHITE));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The 112 px photo tile cut out of the page, half over the cover. `paint`
/// draws the picture into the given rect; hovering shows `icon` on a dark
/// veil. Returns the picture's rect and the tile's click response.
pub fn photo_tile(ui: &mut Ui, cover: Rect, side: f32, icon: &str, tip: &str, paint: impl FnOnce(&Ui, Rect)) -> (Rect, egui::Response) {
    let p = theme::pal();
    let tile = Rect::from_min_size(egui::pos2(cover.left() + side, cover.bottom() - 56.0), Vec2::splat(112.0));
    ui.painter().rect_filled(tile, crate::theme::cr(28), p.main_bg);
    let photo = tile.shrink(6.0);
    let resp = ui.interact(tile, ui.id().with("photo_tile"), Sense::click());
    paint(ui, photo);
    if resp.hovered() {
        ui.painter().rect_filled(photo, crate::theme::cr(25), Color32::from_black_alpha(128));
        ui.painter().text(photo.center(), Align2::CENTER_CENTER, icon, FontId::proportional(22.0), Color32::WHITE);
    }
    (photo, resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip))
}

/// The name edited right in the page title (28 px, border on hover and
/// focus, pencil after it), starting at `x` under the cover. Returns the
/// field's rect.
pub fn title_edit(ui: &mut Ui, x: f32, top: f32, max_w: f32, text: &mut String, max_chars: usize) -> Rect {
    let p = theme::pal();
    let font = theme::strong_font(28.0);
    let text_w = ui.painter().layout_no_wrap(text.clone(), font.clone(), p.text).size().x;
    let w = (text_w + 18.0).clamp(60.0, (max_w - 28.0).max(60.0));
    let edit = Rect::from_min_size(egui::pos2(x - 8.0, top), Vec2::new(w, 42.0));
    let id = ui.id().with("title_edit");
    let focused = ui.memory(|m| m.has_focus(id));
    if focused {
        ui.painter().rect(edit, crate::theme::cr(8), p.rail, Stroke::new(1.0_f32, p.accent), egui::StrokeKind::Inside);
    } else if ui.rect_contains_pointer(edit) {
        ui.painter().rect_stroke(edit, crate::theme::cr(8), Stroke::new(1.0_f32, p.surface), egui::StrokeKind::Inside);
    }
    ui.put(
        edit,
        egui::TextEdit::singleline(text)
            .id(id)
            .font(font)
            .text_color(p.text)
            .frame(false)
            .char_limit(max_chars)
            .margin(Margin::symmetric(8, 2))
            .desired_width(w - 16.0),
    );
    if !focused {
        ui.painter().text(egui::pos2(edit.right() + 4.0, edit.center().y), Align2::LEFT_CENTER, icons::PENCIL, FontId::proportional(16.0), p.text_faint);
    }
    edit
}

/// The floating "unsaved changes" bar over the bottom of `panel`. Returns
/// (reset, save) clicks.
pub fn save_bar(ui: &Ui, panel: Rect, saving: bool, can_save: bool) -> (bool, bool) {
    save_bar_saved(ui, panel, saving, false, can_save)
}

/// [`save_bar`] that can also say "Saved" (a check, for a moment after
/// saving, as the web's account page does).
pub fn save_bar_saved(ui: &Ui, panel: Rect, saving: bool, saved: bool, can_save: bool) -> (bool, bool) {
    let p = theme::pal();
    let mut out = (false, false);
    let w = (panel.width() - 128.0).min(700.0);
    egui::Area::new(egui::Id::new("settings_save_bar"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(panel.center().x - w / 2.0, panel.bottom() - 24.0 - 62.0))
        .show(ui.ctx(), |ui| {
            Frame::NONE
                .fill(p.rail)
                .stroke(Stroke::new(1.0_f32, p.surface))
                .corner_radius(crate::theme::cr(12))
                .inner_margin(Margin::same(14))
                .shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(110) })
                .show(ui, |ui| {
                    ui.set_width(w - 28.0);
                    ui.horizontal(|ui| {
                        // Just saved: say so instead of "unsaved".
                        let text = crate::i18n::t(if saved { "settings.account.saved" } else { "common.unsaved" });
                        ui.label(egui::RichText::new(text).size(14.0).color(p.text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let label = if saving {
                                crate::i18n::t("common.saving").to_string()
                            } else if saved {
                                format!("{}  {}", crate::icons::CHECK, crate::i18n::t("common.saved"))
                            } else {
                                crate::i18n::t("common.saveChanges").to_string()
                            };
                            let save = egui::Button::new(egui::RichText::new(label).font(theme::strong_font(14.0)).color(p.rail))
                                .fill(p.green)
                                .corner_radius(crate::theme::cr(8))
                                .min_size(Vec2::new(0.0, 32.0));
                            if ui.add_enabled(can_save && !saving && !saved, save).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                out.1 = true;
                            }
                            // Nothing to reset once saved.
                            if !saved {
                                let reset = ui.add(egui::Label::new(egui::RichText::new(crate::i18n::t("common.reset")).font(theme::strong_font(14.0)).color(p.text)).sense(Sense::click()));
                                if reset.hovered() {
                                    ui.painter().hline(reset.rect.x_range(), reset.rect.bottom(), Stroke::new(1.0_f32, p.text));
                                }
                                if reset.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    out.0 = true;
                                }
                            }
                        });
                    });
                });
        });
    out
}

/// A card of a profile grid (web `SETTINGS_CARD` with p-4), stacking its
/// content whatever the parent's layout.
pub fn grid_card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> egui::Response {
    let p = theme::pal();
    Frame::NONE
        .fill(p.column)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(crate::theme::cr(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), add);
        })
        .response
}

/// Card title and the hint under it (web `CARD_TITLE` / `CARD_HINT`).
pub fn card_title(ui: &mut Ui, title: &str, hint: &str) {
    ui.label(egui::RichText::new(title).font(theme::strong_font(14.0)).color(theme::text()));
    ui.add(egui::Label::new(egui::RichText::new(hint).size(12.0).color(theme::text_faint())).wrap_mode(egui::TextWrapMode::Wrap));
    ui.add_space(6.0);
}

/// The web's `FIELD` around a text edit: darkest fill, line border, accent
/// border while `id` has focus.
pub fn field_frame<R>(ui: &mut Ui, id: egui::Id, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = theme::pal();
    let focused = ui.memory(|m| m.has_focus(id));
    Frame::NONE
        .fill(p.rail)
        .stroke(Stroke::new(1.0_f32, if focused { p.accent } else { p.line }))
        .corner_radius(crate::theme::cr(8))
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, add)
        .inner
}
