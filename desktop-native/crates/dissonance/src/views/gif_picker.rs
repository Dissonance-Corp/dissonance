//! The composer's GIF picker (the web's `GifPicker.tsx`). Three sources in
//! tabs: the synced favorites (with "upload your own"), the server's GIF
//! provider (KLIPY or GIPHY — only when the admin set a key) and the GIFs
//! already posted in this server. A click sends the GIF; the pencil stages
//! it with a caption; the star keeps it in the favorites.

use crate::widgets::Tip as _;
use crate::app::DissonanceApp;
use crate::i18n::t;
use crate::{icons, theme};
use dissonance_core::models::Gif;
use dissonance_core::Cmd;
use egui::{Align2, Color32, FontId, Frame, Margin, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::time::{Duration, Instant};

const WIDTH: f32 = 440.0;
const GRID_H: f32 = 340.0;
const GAP: f32 = 6.0;
/// Searches wait for the typing to pause.
const DEBOUNCE: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Favorites,
    Trending,
    Server,
}

/// What lives between frames while the picker is open.
#[derive(Default)]
pub struct GifPickerState {
    pub search: String,
    typed_at: Option<Instant>,
    /// The query the lists below were asked for.
    sent: Option<String>,
    tab: Option<Tab>,
    staged: Option<Gif>,
    caption: String,
    /// Just staged: the caption field takes the keyboard next frame.
    focus_caption: bool,
    /// Status and favorites asked for this time the picker opened.
    primed: bool,
    /// The panel is showing (the composer's GIF key toggles it).
    pub open: bool,
}

impl GifPickerState {
    /// Not composing a caption (Esc then closes the panel, not the stage).
    pub fn staged_none(&self) -> bool {
        self.staged.is_none()
    }
}

/// The text that goes in the message: the caption, then the GIF's link.
pub fn gif_message(url: &str, caption: &str) -> String {
    let text = caption.trim();
    if text.is_empty() {
        url.to_string()
    } else {
        format!("{text}\n{url}")
    }
}

/// Draws the picker; returns the message to send when one was picked.
pub fn picker(app: &mut DissonanceApp, ui: &mut Ui) -> Option<String> {
    let p = theme::pal();
    let server_id = match app.store.selection() {
        dissonance_core::store::Selection::Server(id) => Some(id),
        _ => None,
    };
    let gifs = app.store.gifs();
    if !app.gif_picker.primed {
        app.gif_picker.primed = true;
        let _ = app.cmd_tx.send(Cmd::LoadGifStatus);
        let _ = app.cmd_tx.send(Cmd::LoadGifFavorites);
    }
    let provider = gifs.provider.clone().flatten();
    let tab = app.gif_picker.tab.unwrap_or(if provider.is_some() { Tab::Trending } else { Tab::Favorites });
    let tab = if tab == Tab::Server && server_id.is_none() { Tab::Favorites } else { tab };

    // The debounced query, and the requests it implies for the tab shown.
    let typed_long_enough = app.gif_picker.typed_at.is_none_or(|t| t.elapsed() >= DEBOUNCE);
    if !typed_long_enough {
        ui.ctx().request_repaint_after(DEBOUNCE);
    }
    let query = app.gif_picker.search.trim().to_string();
    if typed_long_enough {
        match tab {
            Tab::Trending if provider.is_some() && (gifs.browse_query != query || (gifs.browse.is_empty() && !gifs.browse_loading && gifs.browse_error.is_none() && app.gif_picker.sent.as_deref() != Some(query.as_str()))) => {
                app.gif_picker.sent = Some(query.clone());
                let _ = app.cmd_tx.send(Cmd::GifBrowse { query: query.clone(), next: None });
            }
            Tab::Server => {
                let sid = server_id.clone().unwrap_or_default();
                if gifs.server_key != (sid.clone(), query.clone()) {
                    let _ = app.cmd_tx.send(Cmd::LoadServerGifs { server_id: sid, query: query.clone() });
                }
            }
            _ => {}
        }
    }

    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing = Vec2::new(0.0, 8.0);

    // -- search -----------------------------------------------------------
    let placeholder = match tab {
        // KLIPY asks for its name as the search placeholder.
        Tab::Trending if provider.as_deref() == Some("klipy") => "Search KLIPY",
        Tab::Trending => t("gif.search"),
        Tab::Server => t("gif.searchServer"),
        Tab::Favorites => t("gif.searchFavorites"),
    };
    Frame::NONE.fill(p.rail).corner_radius(crate::theme::cr(8)).stroke(Stroke::new(1.0_f32, p.line)).inner_margin(Margin::symmetric(10, 0)).show(ui, |ui| {
        ui.set_width(WIDTH - 20.0);
        ui.set_height(36.0);
        ui.horizontal_centered(|ui| {
            ui.label(egui::RichText::new(icons::SEARCH).size(14.0).color(p.text_faint));
            let edit = ui.add(
                egui::TextEdit::singleline(&mut app.gif_picker.search)
                    .frame(false)
                    .font(FontId::proportional(13.0))
                    .hint_text(placeholder)
                    .desired_width(f32::INFINITY),
            );
            if edit.changed() {
                app.gif_picker.typed_at = Some(Instant::now());
            }
            if app.gif_picker.staged.is_none() && !edit.has_focus() && ui.memory(|m| m.focused().is_none()) {
                edit.request_focus();
            }
        });
    });

    // -- tabs ---------------------------------------------------------------
    let mut tabs = vec![(Tab::Favorites, icons::STAR, t("gif.tab.favorites"))];
    if provider.is_some() {
        tabs.push((Tab::Trending, icons::FLAME, t(if query.is_empty() { "gif.tab.trending" } else { "gif.tab.search" })));
    }
    if server_id.is_some() {
        tabs.push((Tab::Server, icons::SERVER, t("gif.tab.server")));
    }
    if tabs.len() > 1 {
        let (bar, _) = ui.allocate_exact_size(Vec2::new(WIDTH, 34.0), Sense::hover());
        ui.painter().rect_filled(bar, crate::theme::cr(8), p.rail);
        let w = (bar.width() - 8.0) / tabs.len() as f32;
        for (i, (id, icon, label)) in tabs.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(bar.left() + 4.0 + i as f32 * w, bar.top() + 4.0), Vec2::new(w, 26.0));
            let resp = ui.interact(r, ui.id().with(("gif_tab", i)), Sense::click());
            let on = *id == tab;
            let fill = if on { p.accent } else if resp.hovered() { p.hover_bg } else { Color32::TRANSPARENT };
            ui.painter().rect_filled(r, crate::theme::cr(6), fill);
            let color = if on { Color32::WHITE } else { p.text_muted };
            let text = format!("{icon}  {label}");
            ui.painter().text(r.center(), Align2::CENTER_CENTER, text, theme::strong_font(12.0), color);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                app.gif_picker.tab = Some(*id);
            }
        }
    }

    // -- the grid -------------------------------------------------------------
    let favorites: std::collections::HashMap<String, String> =
        gifs.favorites.iter().filter_map(|f| f.id.clone().map(|id| (f.url.clone(), id))).collect();
    let (items, loading, error): (Vec<Gif>, bool, Option<String>) = match tab {
        Tab::Favorites => {
            let q = query.to_lowercase();
            let list = gifs.favorites.iter().filter(|f| q.is_empty() || f.title.to_lowercase().contains(&q)).cloned().collect();
            (list, !gifs.favorites_loaded, None)
        }
        Tab::Trending => (gifs.browse.clone(), gifs.browse_loading && gifs.browse.is_empty(), gifs.browse_error.clone()),
        Tab::Server => (gifs.server.clone(), gifs.server_loading && gifs.server.is_empty(), None),
    };

    let mut picked: Option<(Gif, bool)> = None; // (gif, wants caption)
    let mut toggle_fav: Option<Gif> = None;
    let mut load_more = false;
    let scroll = ScrollArea::vertical().max_height(GRID_H).min_scrolled_height(GRID_H).auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(GAP);
        if tab == Tab::Favorites && query.is_empty() && upload_tile(ui) {
            if let Some(files) = rfd::FileDialog::new().add_filter("animated image", &["gif", "webp"]).pick_files() {
                for path in files {
                    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "gif.gif".into());
                    match std::fs::read(&path) {
                        Ok(bytes) => {
                            let _ = app.cmd_tx.send(Cmd::UploadGifFavorite { file_name, bytes });
                        }
                        Err(e) => app.toast(crate::app::ToastKind::Error, crate::i18n::tf("app.readFileFailed", &[("file", &file_name), ("error", &e.to_string())])),
                    }
                }
            }
        }
        if loading {
            ui.add_space(60.0);
            ui.vertical_centered(|ui| ui.spinner());
            return;
        }
        if let Some(e) = &error {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| ui.label(theme::faint(e)));
            return;
        }
        if items.is_empty() {
            let text = if !query.is_empty() {
                t("gif.empty.search")
            } else {
                match tab {
                    Tab::Favorites => t("gif.empty.favorites"),
                    Tab::Server => t("gif.empty.server"),
                    Tab::Trending => t("gif.empty.trending"),
                }
            };
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.set_max_width(WIDTH - 60.0);
                ui.label(theme::faint(text));
            });
            return;
        }
        // Two-column masonry: each tile goes to the shorter column.
        let col_w = (ui.available_width() - GAP) / 2.0;
        let top = ui.cursor().min;
        let mut heights = [0.0f32; 2];
        for gif in &items {
            let col = if heights[0] <= heights[1] { 0 } else { 1 };
            let h = col_w * aspect(ui, gif);
            let r = Rect::from_min_size(Pos2::new(top.x + col as f32 * (col_w + GAP), top.y + heights[col]), Vec2::new(col_w, h));
            heights[col] += h + GAP;
            if !ui.is_rect_visible(r) {
                continue;
            }
            let fav = favorites.contains_key(&gif.url);
            match tile(ui, gif, r, fav) {
                TileAction::Send => picked = Some((gif.clone(), false)),
                TileAction::Caption => picked = Some((gif.clone(), true)),
                TileAction::Favorite => toggle_fav = Some(gif.clone()),
                TileAction::None => {}
            }
        }
        let total = heights[0].max(heights[1]);
        ui.allocate_space(Vec2::new(ui.available_width(), total));
        if tab == Tab::Trending && gifs.browse_loading {
            ui.vertical_centered(|ui| ui.spinner());
        }
    });
    // Infinite scroll: near the bottom, ask for the next page.
    if tab == Tab::Trending && gifs.browse_next.is_some() && !gifs.browse_loading {
        let bottom = scroll.state.offset.y + scroll.inner_rect.height();
        if bottom > scroll.content_size.y - 300.0 {
            load_more = true;
        }
    }
    if load_more {
        let _ = app.cmd_tx.send(Cmd::GifBrowse { query: gifs.browse_query.clone(), next: gifs.browse_next.clone() });
    }

    if let Some(gif) = toggle_fav {
        match favorites.get(&gif.url) {
            Some(id) => {
                let _ = app.cmd_tx.send(Cmd::RemoveGifFavorite { id: id.clone() });
            }
            None => {
                let _ = app.cmd_tx.send(Cmd::AddGifFavorite { gif });
            }
        }
    }

    let mut send: Option<String> = None;
    match picked {
        Some((gif, true)) => {
            app.gif_picker.staged = Some(gif);
            app.gif_picker.caption.clear();
            app.gif_picker.focus_caption = true;
        }
        Some((gif, false)) => send = Some(gif.url),
        None => {}
    }

    // -- footer: the caption stage, or the provider's attribution -----------
    if let Some(staged) = app.gif_picker.staged.clone() {
        let mut go = false;
        let mut cancel = false;
        Frame::NONE.fill(p.rail).corner_radius(crate::theme::cr(8)).stroke(Stroke::new(1.0_f32, p.accent.gamma_multiply(0.6))).inner_margin(Margin::same(6)).show(ui, |ui| {
            ui.set_width(WIDTH - 12.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (thumb, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                egui::Image::new(staged.preview.as_str()).corner_radius(crate::theme::cr(4)).paint_at(ui, thumb);
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut app.gif_picker.caption)
                        .frame(false)
                        .font(FontId::proportional(13.0))
                        .char_limit(500)
                        .hint_text(t("gif.captionPlaceholder"))
                        .desired_width(WIDTH - 12.0 - 40.0 - 8.0 - 28.0 - 8.0 - 84.0 - 8.0),
                );
                if app.gif_picker.focus_caption || (!edit.has_focus() && ui.memory(|m| m.focused().is_none())) {
                    edit.request_focus();
                    app.gif_picker.focus_caption = false;
                }
                if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    go = true;
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancel = true;
                }
                if ui.add(crate::widgets::IconButton::new(icons::X, t("common.cancel")).size(28.0, 14.0)).clicked() {
                    cancel = true;
                }
                let label = format!("{}  Send", icons::SEND);
                if ui.add(crate::widgets::Btn::primary(&label).small()).clicked() {
                    go = true;
                }
            });
        });
        if go {
            send = Some(gif_message(&staged.url, &app.gif_picker.caption));
        }
        if cancel {
            app.gif_picker.staged = None;
        }
    } else if tab == Tab::Trending {
        if let Some(name) = provider.as_deref() {
            let text = format!("POWERED BY {}", name.to_uppercase());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(text).font(theme::strong_font(10.0)).color(p.text_faint.gamma_multiply(0.7)));
            });
        }
    }

    send
}

/// Height / width of a GIF: its known size, else the loaded image's, else 3:4.
fn aspect(ui: &Ui, gif: &Gif) -> f32 {
    if let (Some(w), Some(h)) = (gif.width, gif.height) {
        if w > 0 {
            return (h as f32 / w as f32).clamp(0.4, 1.8);
        }
    }
    let poll = egui::Image::new(gif.preview.as_str()).load_for_size(ui.ctx(), Vec2::splat(200.0));
    // Loaded for its shape even off screen: under the memory budget like the tiles drawn.
    crate::image_budget::touch(ui.ctx(), &gif.preview, Rect::from_min_size(Pos2::ZERO, Vec2::splat(200.0)));
    match poll {
        Ok(egui::load::TexturePoll::Ready { texture }) if texture.size.x > 0.0 => (texture.size.y / texture.size.x).clamp(0.4, 1.8),
        _ => 0.75,
    }
}

enum TileAction {
    None,
    Send,
    Caption,
    Favorite,
}

/// One GIF: click sends; on hover the pencil (caption) and the star.
fn tile(ui: &mut Ui, gif: &Gif, r: Rect, favorite: bool) -> TileAction {
    let p = theme::pal();
    let resp = ui.interact(r, ui.id().with(("gif_tile", &gif.url)), Sense::click());
    ui.painter().rect_filled(r, crate::theme::cr(8), p.rail);
    super::paint_or_skeleton(ui, egui::Image::new(gif.preview.as_str()).corner_radius(crate::theme::cr(8)), r, 8);
    let hot = resp.hovered() || ui.rect_contains_pointer(r);
    let mut action = TileAction::None;
    if hot {
        ui.painter().rect_stroke(r, crate::theme::cr(8), Stroke::new(2.0_f32, p.accent), StrokeKind::Inside);
        let buttons = [(icons::PENCIL_LINE, t("gif.sendWithCaption"), 1), (icons::STAR, t(if favorite { "gif.unfavorite" } else { "gif.favorite" }), 0)];
        for (icon, tip, slot) in buttons {
            let b = Rect::from_min_size(Pos2::new(r.right() - 4.0 - 28.0 - slot as f32 * 32.0, r.top() + 4.0), Vec2::splat(28.0));
            let br = ui.interact(b, ui.id().with(("gif_tile_btn", &gif.url, slot)), Sense::click());
            let bg = if br.hovered() { 204 } else { 153 };
            ui.painter().rect_filled(b, crate::theme::cr(6), Color32::from_black_alpha(bg));
            let color = if slot == 0 && favorite { crate::theme::pal().yellow } else { Color32::WHITE };
            ui.painter().text(b.center(), Align2::CENTER_CENTER, icon, FontId::proportional(14.0), color);
            if br.tip(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                action = if slot == 0 { TileAction::Favorite } else { TileAction::Caption };
            }
        }
    } else if favorite {
        ui.painter().text(Pos2::new(r.left() + 10.0, r.top() + 10.0), Align2::CENTER_CENTER, icons::STAR, FontId::proportional(12.0), crate::theme::pal().text_warning);
    }
    if matches!(action, TileAction::None) && resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(gif_tip(gif)).clicked() {
        action = TileAction::Send;
    }
    action
}

fn gif_tip(gif: &Gif) -> String {
    match (&gif.author, gif.title.trim()) {
        (Some(a), "") => a.clone(),
        (Some(a), t) => format!("{a} · {t}"),
        (None, t) => t.to_string(),
    }
}

/// The favorites' first tile: upload your own animated image into them.
fn upload_tile(ui: &mut Ui) -> bool {
    let p = theme::pal();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
    let hot = resp.hovered();
    let color = if hot { p.accent.gamma_multiply(0.7) } else { p.line };
    let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    ui.painter().extend(egui::Shape::dashed_line(&pts, Stroke::new(2.0_f32, color), 6.0, 4.0));
    let text_color = if hot { p.text } else { p.text_muted };
    let text = format!("{}  {}", icons::IMAGE_PLUS, t("gif.uploadOwn"));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, theme::strong_font(12.0), text_color);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_goes_first() {
        assert_eq!(gif_message("https://x/a.gif", ""), "https://x/a.gif");
        assert_eq!(gif_message("https://x/a.gif", "  "), "https://x/a.gif");
        assert_eq!(gif_message("https://x/a.gif", " lol "), "lol\nhttps://x/a.gif");
    }
}
