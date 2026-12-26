//! Full-window image viewer for image attachments (the web's preview dialog in
//! `MessageItem.tsx`): dark backdrop, the image fitted to the window, its file
//! name and a link to the original below. Click outside or Esc closes it.
//!
//! Zoom (the web's `ZoomableImage` does the same): the wheel zooms in and out around the pointer, a drag moves
//! the zoomed picture, and a double click goes from fitted to 3× there and back.

use crate::app::DissonanceApp;
use crate::theme;
use egui::{Color32, Context, FontId, Frame, Layout, Pos2, Rect, RichText, Sense, Vec2};

/// How far in the picture can go, from its fitted size.
const MAX_ZOOM: f32 = 8.0;
/// Where a double click takes a fitted picture.
const DOUBLE_CLICK_ZOOM: f32 = 3.0;

/// The image being shown.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageView {
    /// Absolute URL (already resolved against the server).
    pub url: String,
    pub filename: String,
    /// 1 = fitted to the window.
    pub zoom: f32,
    /// The point of the picture (0–1 on each side) in the middle of the view.
    pub center: Pos2,
}

pub fn open(app: &mut DissonanceApp, url: String, filename: String) {
    app.image_view = Some(ImageView { url, filename, zoom: 1.0, center: Pos2::new(0.5, 0.5) });
}

/// A picture of `natural` size fitted to `max`, keeping its shape: a large one is shrunk
/// and a small one enlarged, so it always takes the room the window has (web `fit`).
fn fit(natural: Vec2, max: Vec2) -> Vec2 {
    natural * (max.x / natural.x).min(max.y / natural.y)
}

/// The part of the picture shown (its UV rect) and the size it takes on screen, for a
/// picture `fitted` at zoom 1 and at most `max` on screen.
fn visible(fitted: Vec2, max: Vec2, zoom: f32, center: Pos2) -> (Rect, Vec2) {
    let content = fitted * zoom;
    let shown = content.min(max);
    let size = Vec2::new(shown.x / content.x, shown.y / content.y);
    (Rect::from_center_size(clamp_center(center, size), size), shown)
}

/// Keeps a view of `size` (in UV) inside the picture.
fn clamp_center(center: Pos2, size: Vec2) -> Pos2 {
    let half = size / 2.0;
    Pos2::new(center.x.clamp(half.x, 1.0 - half.x), center.y.clamp(half.y, 1.0 - half.y))
}

/// Zooms by `factor` keeping the picture's point under `at` (0–1 across the shown rect) still.
fn zoom_at(v: &mut ImageView, fitted: Vec2, max: Vec2, factor: f32, at: Vec2) {
    let (uv, _) = visible(fitted, max, v.zoom, v.center);
    let point = uv.min + uv.size() * at;
    v.zoom = (v.zoom * factor).clamp(1.0, MAX_ZOOM);
    let (new_uv, _) = visible(fitted, max, v.zoom, v.center);
    // The same point under the pointer: the view's corner moves with it.
    let min = point - new_uv.size() * at;
    v.center = clamp_center(min + new_uv.size() / 2.0, new_uv.size());
}

pub fn modal(app: &mut DissonanceApp, ctx: &Context) {
    let Some(mut view) = app.image_view.clone() else { return };
    let p = theme::pal();
    let screen = ctx.screen_rect();
    // Web: max-w-[calc(100%-2rem)] and max-h-[calc(100dvh-8rem)] (room for the footer).
    let max = Vec2::new((screen.width() - 32.0).max(64.0), (screen.height() - 128.0).max(64.0));
    let mut open_original = false;
    let mut favorite = false;
    let is_gif = {
        let path = view.url.split(['?', '#']).next().unwrap_or(&view.url).to_ascii_lowercase();
        path.ends_with(".gif") || view.url.contains("giphy.com/media")
    };
    let m = egui::Modal::new(egui::Id::new("image_viewer"))
        .frame(Frame::NONE)
        .backdrop_color(Color32::from_black_alpha(204))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            // At full size, under an address of its own (the chat's copy is decoded at the size it
            // is shown there). Also behind a signed link: a WebP there is most often a still picture.
            let address = crate::image_loader::full_size(&crate::image_loader::playable(&view.url));
            let img = egui::Image::new(address.as_str()).corner_radius(crate::theme::cr(6));
            let shown = match img.load_for_size(ui.ctx(), max) {
                Ok(egui::load::TexturePoll::Ready { texture }) if texture.size.x > 0.0 && texture.size.y > 0.0 => {
                    // Under the memory budget like the chat's pictures: forgotten once long unseen.
                    let kept = Rect::from_min_size(Pos2::ZERO, texture.size / ui.ctx().pixels_per_point());
                    crate::image_budget::touch(ui.ctx(), &address, kept);
                    let fitted = fit(texture.size, max);
                    let (uv, size) = visible(fitted, max, view.zoom, view.center);
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
                    img.uv(uv).paint_at(ui, rect);
                    let at = |pos: Option<Pos2>| pos.map_or(Vec2::splat(0.5), |p| ((p - rect.min) / rect.size()).clamp(Vec2::ZERO, Vec2::splat(1.0)));
                    if resp.hovered() {
                        // Wheel, and pinch / Ctrl+wheel.
                        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
                        let factor = (scroll * 0.002).exp() * pinch;
                        if (factor - 1.0).abs() > 1e-4 {
                            zoom_at(&mut view, fitted, max, factor, at(resp.hover_pos()));
                        }
                    }
                    if resp.double_clicked() {
                        let to = if view.zoom > 1.0 { 1.0 / view.zoom } else { DOUBLE_CLICK_ZOOM };
                        zoom_at(&mut view, fitted, max, to, at(resp.interact_pointer_pos()));
                    } else if resp.dragged() && view.zoom > 1.0 {
                        let content = fitted * view.zoom;
                        let d = resp.drag_delta();
                        view.center -= Vec2::new(d.x / content.x, d.y / content.y);
                        view.center = clamp_center(view.center, uv.size());
                    }
                    let cursor = if view.zoom <= 1.0 {
                        egui::CursorIcon::ZoomIn
                    } else if resp.dragged() {
                        egui::CursorIcon::Grabbing
                    } else {
                        egui::CursorIcon::Grab
                    };
                    resp.on_hover_cursor(cursor)
                }
                // Still coming (or failed): as before, egui's spinner or error.
                _ => ui.add(img.fit_to_original_size(1.0).max_size(max)),
            };
            // The footer spans the image (at least wide enough to be read).
            let width = shown.rect.width().max(260.0).min(max.x);
            ui.allocate_ui_with_layout(Vec2::new(width, 18.0), Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_width(width);
                let text = theme::pal().text;
                let link = p.accent.lerp_to_gamma(Color32::WHITE, 0.3);
                let link_w = ui.fonts(|f| f.layout_no_wrap(crate::i18n::t("chat.openOriginal").into(), FontId::proportional(12.0), link).size().x);
                // Left-aligned and truncated, leaving room for the link.
                let name_w = (ui.available_width() - link_w - 16.0).max(40.0);
                ui.scope(|ui| {
                    ui.set_max_width(name_w);
                    crate::widgets::cut_label(ui, egui::Label::new(RichText::new(&view.filename).size(12.0).color(text)).truncate());
                });
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = ui.add(egui::Label::new(RichText::new(crate::i18n::t("chat.openOriginal")).size(12.0).color(link)).sense(Sense::click()));
                    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.hovered() {
                        ui.painter().hline(r.rect.x_range(), r.rect.bottom(), egui::Stroke::new(1.0_f32, link));
                    }
                    if r.clicked() {
                        open_original = true;
                    }
                    // A GIF from a message: keep it in the picker's favorites.
                    if is_gif {
                        ui.add_space(14.0);
                        let label = format!("{}  {}", crate::icons::STAR, crate::i18n::t("msg.saveGifTip"));
                        let r = ui.add(egui::Label::new(RichText::new(label).size(12.0).color(link)).sense(Sense::click()));
                        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
                        if r.hovered() {
                            ui.painter().hline(r.rect.x_range(), r.rect.bottom(), egui::Stroke::new(1.0_f32, link));
                        }
                        if r.clicked() {
                            favorite = true;
                        }
                    }
                });
            });
        });
    if open_original {
        ctx.open_url(egui::OpenUrl::new_tab(&view.url));
    }
    if favorite {
        let gif = dissonance_core::models::Gif { url: view.url.clone(), preview: view.url.clone(), title: view.filename.clone(), ..Default::default() };
        let _ = app.cmd_tx.send(dissonance_core::Cmd::AddGifFavorite { gif });
        app.toast(crate::app::ToastKind::Success, crate::i18n::t("gif.saved"));
    }
    if m.should_close() {
        app.image_view = None;
    } else if let Some(open) = app.image_view.as_mut() {
        open.zoom = view.zoom;
        open.center = view.center;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> ImageView {
        ImageView { url: String::new(), filename: String::new(), zoom: 1.0, center: Pos2::new(0.5, 0.5) }
    }

    #[test]
    fn a_picture_is_fitted_to_the_window_whatever_its_size() {
        // A large one is shrunk, a small one enlarged; the tighter side decides.
        assert_eq!(fit(Vec2::new(2400.0, 1600.0), Vec2::new(1200.0, 1000.0)), Vec2::new(1200.0, 800.0));
        assert_eq!(fit(Vec2::new(300.0, 200.0), Vec2::new(1200.0, 1000.0)), Vec2::new(1200.0, 800.0));
        assert_eq!(fit(Vec2::new(100.0, 400.0), Vec2::new(1200.0, 1000.0)), Vec2::new(250.0, 1000.0));
    }

    #[test]
    fn fitted_shows_the_whole_picture() {
        let (uv, size) = visible(Vec2::new(400.0, 300.0), Vec2::new(1000.0, 800.0), 1.0, Pos2::new(0.5, 0.5));
        assert_eq!(uv, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
        assert_eq!(size, Vec2::new(400.0, 300.0));
    }

    #[test]
    fn zoomed_grows_up_to_the_window_then_crops() {
        let (uv, size) = visible(Vec2::new(400.0, 300.0), Vec2::new(1000.0, 800.0), 4.0, Pos2::new(0.5, 0.5));
        assert_eq!(size, Vec2::new(1000.0, 800.0));
        assert!((uv.width() - 1000.0 / 1600.0).abs() < 1e-5);
        assert!((uv.height() - 800.0 / 1200.0).abs() < 1e-5);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let (fitted, max) = (Vec2::new(800.0, 600.0), Vec2::new(800.0, 600.0));
        let mut v = fresh();
        let at = Vec2::new(0.25, 0.75);
        zoom_at(&mut v, fitted, max, 2.0, at);
        let (uv, _) = visible(fitted, max, v.zoom, v.center);
        let point = uv.min + uv.size() * at;
        assert!((point.x - 0.25).abs() < 1e-5 && (point.y - 0.75).abs() < 1e-5, "{point:?}");
    }

    #[test]
    fn zoom_stays_between_fitted_and_the_limit() {
        let (fitted, max) = (Vec2::new(800.0, 600.0), Vec2::new(800.0, 600.0));
        let mut v = fresh();
        zoom_at(&mut v, fitted, max, 0.5, Vec2::splat(0.5));
        assert_eq!(v.zoom, 1.0);
        zoom_at(&mut v, fitted, max, 100.0, Vec2::new(1.0, 1.0));
        assert_eq!(v.zoom, MAX_ZOOM);
        // In a corner, the view stays inside the picture.
        let (uv, _) = visible(fitted, max, v.zoom, v.center);
        assert!(uv.max.x <= 1.0 + 1e-5 && uv.max.y <= 1.0 + 1e-5);
    }
}
