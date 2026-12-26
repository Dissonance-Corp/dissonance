//! The art of the Pixel art theme (`design/themes/pixel.json`, `style: "pixel"`; also any
//! custom theme with that style): small stars over the backgrounds and a night landscape under
//! the channel list, drawn from the same PNGs as the web (`design/themes/pixel/make_art.py`),
//! enlarged without smoothing. Nothing people send is ever pixelated.

use egui::{Color32, Rect, TextureHandle, TextureOptions, Ui, Vec2};

const STARS: &[u8] = include_bytes!("../../../../design/themes/pixel/stars.png");
const LANDSCAPE: &[u8] = include_bytes!("../../../../design/themes/pixel/landscape.png");
/// The stars' tile on screen (the web's `background-size: 384px`).
const STAR_TILE: f32 = 384.0;

fn texture(ui: &Ui, name: &'static str, bytes: &'static [u8], repeat: bool) -> Option<TextureHandle> {
    let id = egui::Id::new(("pixel_art", name));
    if let Some(t) = ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(t);
    }
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    let options = TextureOptions {
        wrap_mode: if repeat { egui::TextureWrapMode::Repeat } else { egui::TextureWrapMode::ClampToEdge },
        ..TextureOptions::NEAREST
    };
    let t = ui.ctx().load_texture(format!("pixel-art-{name}"), color, options);
    ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

/// Stars over `rect` (a background), in the pixel style only.
pub fn stars(ui: &Ui, rect: Rect) {
    if !crate::theme::pal().pixel {
        return;
    }
    let Some(t) = texture(ui, "stars", STARS, true) else { return };
    // The tile repeats from the window's corner, so neighbouring areas line up.
    let uv = Rect::from_min_max((rect.min.to_vec2() / STAR_TILE).to_pos2(), (rect.max.to_vec2() / STAR_TILE).to_pos2());
    ui.painter().with_clip_rect(rect).image(t.id(), rect, uv, Color32::WHITE);
}

/// The night landscape at the bottom of `rect` (the channel column), as wide as it.
pub fn landscape(ui: &Ui, rect: Rect) {
    if !crate::theme::pal().pixel {
        return;
    }
    let Some(t) = texture(ui, "landscape", LANDSCAPE, false) else { return };
    let [w, h] = t.size();
    let height = rect.width() * h as f32 / w as f32;
    let at = Rect::from_min_size(egui::pos2(rect.left(), rect.bottom() - height), Vec2::new(rect.width(), height));
    ui.painter().with_clip_rect(rect).image(t.id(), at, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
}

// ---------------------------------------------------------------------------
// The fantasy style (design/themes/fortress.json): painted backgrounds
// ---------------------------------------------------------------------------

const FORTRESS: &[u8] = include_bytes!("../../../../design/themes/fortress/chat.webp");
const BANNER: &[u8] = include_bytes!("../../../../design/themes/fortress/sidebar.webp");

fn smooth_texture(ui: &Ui, name: &'static str, bytes: &'static [u8]) -> Option<TextureHandle> {
    let id = egui::Id::new(("fantasy_art", name));
    if let Some(t) = ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(t);
    }
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    let t = ui.ctx().load_texture(format!("fantasy-art-{name}"), color, TextureOptions::LINEAR);
    ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

/// The fortress behind the chat (covering `rect`), darkened on the messages' side so they read
/// (web: the same gradient over `chat.webp`).
pub fn fortress(ui: &Ui, rect: Rect) {
    if !crate::theme::pal().fantasy {
        return;
    }
    let Some(t) = smooth_texture(ui, "chat", FORTRESS) else { return };
    let [w, h] = t.size();
    // `cover`: fill the rect, cropping what overflows.
    let scale = (rect.width() / w as f32).max(rect.height() / h as f32);
    let size = Vec2::new(w as f32 * scale, h as f32 * scale);
    let at = Rect::from_center_size(rect.center(), size);
    let painter = ui.painter().with_clip_rect(rect);
    painter.image(t.id(), at, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
    // Left to right: 94% → 82% (40%) → 40% (75%) → 25%.
    let bg = crate::theme::pal().main_bg;
    let stops = [(0.0, 0.94), (0.4, 0.82), (0.75, 0.4), (1.0, 0.25)];
    let mut mesh = egui::Mesh::default();
    for (i, (x, a)) in stops.iter().enumerate() {
        let px = rect.left() + rect.width() * x;
        let c = Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), (a * 255.0) as u8);
        mesh.colored_vertex(egui::pos2(px, rect.top()), c);
        mesh.colored_vertex(egui::pos2(px, rect.bottom()), c);
        if i > 0 {
            let k = (i * 2) as u32;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k, k + 1);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// The banner at the bottom of `rect` (the channel column), as wide as it.
pub fn banner(ui: &Ui, rect: Rect) {
    if !crate::theme::pal().fantasy {
        return;
    }
    let Some(t) = smooth_texture(ui, "sidebar", BANNER) else { return };
    let [w, h] = t.size();
    let height = rect.width() * h as f32 / w as f32;
    let at = Rect::from_min_size(egui::pos2(rect.left(), rect.bottom() - height), Vec2::new(rect.width(), height));
    ui.painter().with_clip_rect(rect).image(t.id(), at, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
}
