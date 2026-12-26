//! Discord-style emoji picker (composer, "Add reaction"): search by name,
//! shortcode or keyword; a rail of categories (recently used first); the
//! grid of Twemoji; a skin-tone choice; and the hovered emoji's name and
//! `:shortcode:` at the bottom. Recents and the skin tone are kept on this
//! machine (`config.emoji`).

use crate::widgets::Tip as _;
use crate::app::DissonanceApp;
use crate::emoji::{self, Emoji};
use crate::i18n::{t, tf};
use crate::{icons, theme};
use egui::{Align2, Color32, FontId, Frame, Margin, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2};

/// Rail + gap + 9 cells + the scroll bar.
const WIDTH: f32 = RAIL_W + 6.0 + COLS as f32 * CELL + 10.0;
/// Room for the rail's ten keys (recent, server emoji, eight categories).
const GRID_H: f32 = 340.0;
const COLS: usize = 9;
const CELL: f32 = 38.0;
const RAIL_W: f32 = 44.0;
const MAX_RECENT: usize = 27;
/// Each category's rail icon (an emoji of it, like Discord's grey glyphs).
const RAIL: [(&str, &str); 8] = [
    ("people", "😀"),
    ("nature", "🐶"),
    ("food", "🍔"),
    ("activities", "⚽"),
    ("travel", "🚗"),
    ("objects", "💡"),
    ("symbols", "❤️"),
    ("flags", "🏁"),
];

/// Picker state that lives between frames (one picker open at a time).
#[derive(Default)]
pub struct PickerState {
    pub search: String,
    /// Scroll the grid to this category next frame.
    jump: Option<String>,
    skins_open: bool,
}

/// Draws the picker; returns the emoji picked (skin tone applied), already
/// added to the recents.
pub fn picker(app: &mut DissonanceApp, ui: &mut Ui) -> Option<String> {
    picker_with(app, ui, true)
}

/// The picker without the servers' own emoji (a sound's emoji is a plain
/// one: the server keeps up to 16 characters of it).
pub fn picker_standard(app: &mut DissonanceApp, ui: &mut Ui) -> Option<String> {
    picker_with(app, ui, false)
}

fn picker_with(app: &mut DissonanceApp, ui: &mut Ui, with_custom: bool) -> Option<String> {
    let p = theme::pal();
    let mut picked: Option<String> = None;
    let mut hovered: Option<Cell> = None;
    // Custom emoji of every server I'm in, by server (server names first).
    let custom = if with_custom { app.store.usable_emojis() } else { Vec::new() };
    let mut by_server: Vec<(String, Vec<dissonance_core::models::CustomEmoji>)> = Vec::new();
    for e in &custom {
        let name = e.server_name.clone().unwrap_or_else(|| t("settings.about.server").into());
        match by_server.iter_mut().find(|(n, list)| *n == name && list[0].server_id == e.server_id) {
            Some((_, list)) => list.push(e.clone()),
            None => by_server.push((name, vec![e.clone()])),
        }
    }
    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing = Vec2::ZERO;

    // Search + skin tone.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let w = WIDTH - 8.0 - 36.0;
        Frame::NONE.fill(p.rail).corner_radius(crate::theme::cr(8)).stroke(Stroke::new(1.0_f32, p.line)).inner_margin(Margin::symmetric(10, 0)).show(ui, |ui| {
            ui.set_width(w - 20.0);
            ui.set_height(36.0);
            ui.horizontal_centered(|ui| {
                ui.label(egui::RichText::new(icons::SEARCH).size(14.0).color(p.text_faint));
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut app.emoji_picker.search)
                        .frame(false)
                        .font(FontId::proportional(13.0))
                        .hint_text(t("emoji.search"))
                        .desired_width(f32::INFINITY),
                );
                if !edit.has_focus() && app.emoji_picker.search.is_empty() && ui.memory(|m| m.focused().is_none()) {
                    edit.request_focus();
                }
            });
        });
        let (r, resp) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
        if resp.hovered() || app.emoji_picker.skins_open {
            ui.painter().rect_filled(r, crate::theme::cr(8), p.surface);
        }
        paint(ui, Rect::from_center_size(r.center(), Vec2::splat(22.0)), hand(app.emoji_skin));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("emoji.skinTone")).clicked() {
            app.emoji_picker.skins_open = !app.emoji_picker.skins_open;
        }
    });
    if app.emoji_picker.skins_open {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for skin in 0..=5u8 {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
                if skin == app.emoji_skin {
                    ui.painter().rect_stroke(r, crate::theme::cr(8), Stroke::new(2.0_f32, p.accent), StrokeKind::Inside);
                } else if resp.hovered() {
                    ui.painter().rect_filled(r, crate::theme::cr(8), p.surface);
                }
                paint(ui, Rect::from_center_size(r.center(), Vec2::splat(22.0)), hand(skin));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    app.emoji_skin = skin;
                    app.emoji_picker.skins_open = false;
                    dissonance_core::config::update(|c| c.emoji.skin = skin);
                }
            }
        });
    }
    ui.add_space(8.0);

    // Rail + grid.
    let skin = app.emoji_skin;
    let searching = !app.emoji_picker.search.trim().is_empty();
    ui.horizontal_top(|ui| {
        // Category rail.
        let (rail, _) = ui.allocate_exact_size(Vec2::new(RAIL_W, GRID_H), Sense::hover());
        ui.painter().rect_filled(rail, crate::theme::cr(8), p.column);
        let mut y = rail.top() + 6.0;
        let recent_icon = icons::CLOCK;
        let mut items: Vec<(String, Option<&str>)> = vec![("recent".to_string(), None)];
        if !by_server.is_empty() {
            items.push(("custom".to_string(), None));
        }
        items.extend(RAIL.iter().map(|(id, e)| (id.to_string(), Some(*e))));
        for (id, e) in items {
            let r = Rect::from_min_size(Pos2::new(rail.left() + 6.0, y), Vec2::splat(32.0));
            let resp = ui.interact(r, ui.id().with(("emoji_rail", &id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.hovered() {
                ui.painter().rect_filled(r, crate::theme::cr(8), p.surface);
            }
            let inner = Rect::from_center_size(r.center(), Vec2::splat(20.0));
            match e {
                Some(e) => paint_dim(ui, inner, e, if resp.hovered() { 1.0 } else { 0.55 }),
                None => {
                    let icon = if id == "custom" { icons::SMILE_PLUS } else { recent_icon };
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(18.0), if resp.hovered() { p.text } else { p.text_faint });
                }
            }
            let tip = match id.as_str() {
                "recent" => t("emoji.recent").to_string(),
                "custom" => t("emoji.serverEmoji").to_string(),
                other => emoji::categories().iter().find(|c| c.id == other).map(|c| category_label(&c.id, &c.name)).unwrap_or_default(),
            };
            if resp.tip(tip).clicked() {
                app.emoji_picker.search.clear();
                app.emoji_picker.jump = Some(id);
            }
            y += 33.0;
        }
        ui.add_space(6.0);

        // Grid.
        let jump = if searching { None } else { app.emoji_picker.jump.take() };
        let grid_w = COLS as f32 * CELL + 10.0;
        ui.allocate_ui_with_layout(Vec2::new(grid_w, GRID_H), egui::Layout::top_down(egui::Align::Min), |ui| {
        // Top-down inside: the row this sits in is left-to-right.
        ScrollArea::vertical().id_salt("emoji_grid").max_height(GRID_H).min_scrolled_height(GRID_H).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(COLS as f32 * CELL);
            if searching {
                let needle = app.emoji_picker.search.trim().trim_matches(':').to_lowercase();
                let mine: Vec<Cell> = custom.iter().filter(|e| e.name.to_lowercase().contains(&needle)).map(Cell::custom).collect();
                let found = emoji::search(&app.emoji_picker.search);
                if found.is_empty() && mine.is_empty() {
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| ui.label(theme::faint(t("emoji.none"))));
                }
                let cells = mine.into_iter().chain(found.iter().map(|e| Cell::std(e, e.with_skin(skin))));
                grid(ui, "search", cells, &mut picked, &mut hovered);
                return;
            }
            // Recents: standard ones, and custom ones still usable.
            let recent: Vec<Cell> = app
                .emoji_recent
                .iter()
                .filter_map(|t| match custom.iter().find(|e| &e.token == t) {
                    Some(e) => Some(Cell::custom(e)),
                    None if emoji::custom_token(t).is_some() => None,
                    None => emoji::lookup(t).map(|e| Cell::std(e, t)),
                })
                .collect();
            if !recent.is_empty() {
                let head = heading(ui, t("emoji.recent"));
                if jump.as_deref() == Some("recent") {
                    ui.scroll_to_rect(head, Some(egui::Align::Min));
                }
                grid(ui, "recent", recent.into_iter(), &mut picked, &mut hovered);
            }
            for (i, (server, list)) in by_server.iter().enumerate() {
                let head = heading(ui, server);
                if i == 0 && jump.as_deref() == Some("custom") {
                    ui.scroll_to_rect(head, Some(egui::Align::Min));
                }
                grid(ui, server, list.iter().map(Cell::custom), &mut picked, &mut hovered);
            }
            for cat in emoji::categories() {
                let head = heading(ui, &category_label(&cat.id, &cat.name));
                if jump.as_deref() == Some(cat.id.as_str()) {
                    ui.scroll_to_rect(head, Some(egui::Align::Min));
                }
                grid(ui, &cat.id, cat.emojis.iter().map(|e| Cell::std(e, e.with_skin(skin))), &mut picked, &mut hovered);
            }
        });
        });
    });

    // Footer: what's under the pointer.
    ui.add_space(8.0);
    let (bar, _) = ui.allocate_exact_size(Vec2::new(WIDTH, 40.0), Sense::hover());
    ui.painter().rect_filled(bar, crate::theme::cr(8), p.column);
    match hovered {
        Some(c) => {
            paint(ui, Rect::from_center_size(Pos2::new(bar.left() + 24.0, bar.center().y), Vec2::splat(26.0)), &c.text);
            let name = crate::widgets::elided(ui, &c.title, theme::strong_font(13.0), p.text, WIDTH - 60.0);
            let code = crate::widgets::elided(ui, &c.sub, FontId::proportional(11.0), p.text_faint, WIDTH - 60.0);
            let top = bar.center().y - (name.size().y + code.size().y) / 2.0;
            let name_h = name.size().y;
            ui.painter().galley(Pos2::new(bar.left() + 46.0, top), name, p.text);
            ui.painter().galley(Pos2::new(bar.left() + 46.0, top + name_h), code, p.text_faint);
        }
        None => {
            ui.painter().text(Pos2::new(bar.left() + 14.0, bar.center().y), Align2::LEFT_CENTER, t("emoji.pick"), FontId::proportional(12.0), p.text_faint);
        }
    }

    if let Some(e) = &picked {
        remember(app, e);
    }
    picked
}

/// A category's name in the app's language (the data's own name otherwise).
fn category_label(id: &str, name: &str) -> String {
    crate::i18n::lookup(&format!("emoji.cat.{id}")).unwrap_or(name).to_string()
}

fn heading(ui: &mut Ui, text: &str) -> Rect {
    let p = theme::pal();
    let (r, _) = ui.allocate_exact_size(Vec2::new(COLS as f32 * CELL, 26.0), Sense::hover());
    ui.painter().text(Pos2::new(r.left() + 4.0, r.center().y + 2.0), Align2::LEFT_CENTER, text.to_uppercase(), theme::strong_font(11.0), p.text_faint);
    r
}

/// A grid cell: what it inserts and what the footer says about it.
#[derive(Clone)]
struct Cell {
    text: String,
    title: String,
    sub: String,
}

impl Cell {
    fn std(e: &Emoji, text: &str) -> Self {
        Self { text: text.to_string(), title: capitalize(&e.name), sub: e.shortcode() }
    }

    fn custom(e: &dissonance_core::models::CustomEmoji) -> Self {
        let sub = e.server_name.as_ref().map(|s| tf("emoji.fromServer", &[("server", s)])).unwrap_or_else(|| t("emoji.serverEmoji").into());
        Self { text: e.token.clone(), title: format!(":{}:", e.name), sub }
    }
}

/// Rows of cells; only the visible ones are painted (and so decoded).
/// `section` keeps ids apart when an emoji shows twice (recent and its
/// category).
fn grid(ui: &mut Ui, section: &str, items: impl Iterator<Item = Cell>, picked: &mut Option<String>, hovered: &mut Option<Cell>) {
    let p = theme::pal();
    let items: Vec<_> = items.collect();
    for row in items.chunks(COLS) {
        let (line, _) = ui.allocate_exact_size(Vec2::new(COLS as f32 * CELL, CELL), Sense::hover());
        if !ui.is_rect_visible(line) {
            continue;
        }
        for (c, cell) in row.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(line.left() + c as f32 * CELL, line.top()), Vec2::splat(CELL));
            let resp = ui.interact(r, ui.id().with(("emoji_cell", section, cell.text.as_str())), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r.shrink(2.0), crate::theme::cr(6), p.surface);
                *hovered = Some(cell.clone());
            }
            paint(ui, Rect::from_center_size(r.center(), Vec2::splat(28.0)), &cell.text);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *picked = Some(cell.text.clone());
            }
        }
    }
}

/// An emoji's Twemoji image in `r` (its text if there's no image).
pub fn paint(ui: &Ui, r: Rect, text: &str) {
    paint_dim(ui, r, text, 1.0);
}

fn paint_dim(ui: &Ui, r: Rect, text: &str, alpha: f32) {
    if let Some(c) = emoji::custom_token(text) {
        egui::Image::new(emoji::custom_url(&c.id))
            .tint(Color32::WHITE.gamma_multiply(alpha))
            .show_loading_spinner(false)
            .paint_at(ui, r);
        return;
    }
    match emoji::image_for(text) {
        Some(src) => {
            egui::Image::new(src).tint(Color32::WHITE.gamma_multiply(alpha)).paint_at(ui, r);
        }
        None => {
            ui.painter().text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(r.height() * 0.8), theme::text());
        }
    }
}

/// ✋ in skin tone `skin`.
fn hand(skin: u8) -> &'static str {
    ["✋", "✋🏻", "✋🏼", "✋🏽", "✋🏾", "✋🏿"][skin.min(5) as usize]
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// Puts `text` first in the recents and saves them.
fn remember(app: &mut DissonanceApp, text: &str) {
    app.emoji_recent.retain(|t| t != text);
    app.emoji_recent.insert(0, text.to_string());
    app.emoji_recent.truncate(MAX_RECENT);
    let recent = app.emoji_recent.clone();
    dissonance_core::config::update(|c| c.emoji.recent = recent);
}
