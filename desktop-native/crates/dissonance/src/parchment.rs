//! The art of the Pergaminho theme (`design/themes/parchment.json`, `style: "parchment"`; also
//! any custom theme with that style), from the same images as the web
//! (`design/themes/parchment/make_art.py`, drawn at twice their size on screen): old folded paper
//! behind the chat, vellum behind the columns, dark leather on the rail with the servers on gold
//! medallions, gold frames with a gem on each corner, a gold-and-iron trim under the headers,
//! buttons in the accent with the game's gloss and a gold rim and avatars in gold rings.
//! Everything here does nothing unless the palette is parchment. People's pictures are never
//! changed, only framed.

use egui::{pos2, Color32, Context, Painter, Pos2, Rect, TextureHandle, TextureOptions, Ui, Vec2};

const SHEET: &[u8] = include_bytes!("../../../../design/themes/parchment/parchment.webp");
const VELLUM: &[u8] = include_bytes!("../../../../design/themes/parchment/vellum.webp");
const LEATHER: &[u8] = include_bytes!("../../../../design/themes/parchment/leather.webp");
const FRAME: &[u8] = include_bytes!("../../../../design/themes/parchment/frame.png");
const TRIM: &[u8] = include_bytes!("../../../../design/themes/parchment/trim.png");
const BUTTON: &[u8] = include_bytes!("../../../../design/themes/parchment/button.png");
const MEDALLION: &[u8] = include_bytes!("../../../../design/themes/parchment/medallion.png");
const MEDALLION_ON: &[u8] = include_bytes!("../../../../design/themes/parchment/medallion-on.png");
const RING: &[u8] = include_bytes!("../../../../design/themes/parchment/ring.png");

const FULL: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

/// Gold for marks on the leather (a server's initials, the rail's icons).
pub const GOLD: Color32 = Color32::from_rgb(0xE6, 0xC4, 0x7A);
/// The lit gold of what is selected or hovered on the leather.
pub const GOLD_LIT: Color32 = Color32::from_rgb(0xFF, 0xD1, 0x00);

/// The palette is parchment.
pub fn on() -> bool {
    crate::theme::pal().parchment
}

fn tex(ctx: &Context, name: &'static str, bytes: &'static [u8], repeat: bool) -> Option<TextureHandle> {
    let id = egui::Id::new(("parchment_art", name));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(t);
    }
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    let options = if repeat { TextureOptions::LINEAR_REPEAT } else { TextureOptions::LINEAR };
    let t = ctx.load_texture(format!("parchment-art-{name}"), color, options);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

/// `t` repeated over `rect` in tiles of `tile` points, anchored at `origin` (so neighbouring
/// areas line up).
fn tiled(painter: &Painter, t: &TextureHandle, rect: Rect, tile: Vec2, origin: Pos2, tint: Color32) {
    let a = (rect.min - origin) / tile;
    let b = (rect.max - origin) / tile;
    painter.image(t.id(), rect, Rect::from_min_max(pos2(a.x, a.y), pos2(b.x, b.y)), tint);
}

/// Vellum over `rect` (the channel column, the member list, a header), darkened by `shade`
/// (0..1).
pub fn vellum(ui: &Ui, rect: Rect, shade: f32) {
    if !on() {
        return;
    }
    let Some(t) = tex(ui.ctx(), "vellum", VELLUM, true) else { return };
    let painter = ui.painter().with_clip_rect(rect);
    tiled(&painter, &t, rect, Vec2::splat(256.0), Pos2::ZERO, Color32::WHITE);
    if shade > 0.0 {
        painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(90, 55, 20, (shade * 255.0) as u8));
    }
}

/// Dark leather over `rect` (the server rail), with its gold edge on the right.
pub fn leather(ui: &Ui, rect: Rect) {
    if !on() {
        return;
    }
    let Some(t) = tex(ui.ctx(), "leather", LEATHER, true) else { return };
    let painter = ui.painter().with_clip_rect(rect);
    tiled(&painter, &t, rect, Vec2::splat(256.0), Pos2::ZERO, Color32::WHITE);
    // Web: `border-right: 3px solid #0B0705; box-shadow: inset -2px 0 0 #8C6A2E`.
    painter.vline(rect.right() - 1.5, rect.y_range(), egui::Stroke::new(3.0_f32, Color32::from_rgb(0x0B, 0x07, 0x05)));
    painter.vline(rect.right() - 4.0, rect.y_range(), egui::Stroke::new(2.0_f32, Color32::from_rgb(0x8C, 0x6A, 0x2E)));
}

/// The sheet of old paper behind the chat (`cover`).
pub fn sheet(ui: &Ui, rect: Rect) {
    if !on() {
        return;
    }
    let Some(t) = tex(ui.ctx(), "sheet", SHEET, false) else { return };
    let [w, h] = t.size();
    let scale = (rect.width() / w as f32).max(rect.height() / h as f32);
    let at = Rect::from_center_size(rect.center(), Vec2::new(w as f32 * scale, h as f32 * scale));
    let painter = ui.painter().with_clip_rect(rect);
    painter.image(t.id(), at, FULL, Color32::WHITE);
}

/// The gold-and-iron trim under a header, centred on `y`, across `x`; painted over what is
/// under it.
pub fn trim(ctx: &Context, layer: &str, x: egui::Rangef, y: f32) {
    if !on() {
        return;
    }
    let Some(t) = tex(ctx, "trim", TRIM, true) else { return };
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new(("parchment_trim", layer.to_string()))));
    let r = Rect::from_min_max(pos2(x.min, y - 6.0), pos2(x.max, y + 6.0));
    tiled(&painter, &t, r, Vec2::new(128.0, 12.0), pos2(x.min, y - 6.0), Color32::WHITE);
}

/// A 9-slice of `t` (its edges `slice` of its size) around `rect`, the edges `border` points;
/// `middle` also draws its middle.
fn nine(painter: &Painter, t: &TextureHandle, rect: Rect, border: f32, slice: f32, middle: bool, tint: Color32) {
    let xs = [rect.left(), rect.left() + border, rect.right() - border, rect.right()];
    let ys = [rect.top(), rect.top() + border, rect.bottom() - border, rect.bottom()];
    let us = [0.0, slice, 1.0 - slice, 1.0];
    for j in 0..3 {
        for i in 0..3 {
            if i == 1 && j == 1 && !middle {
                continue;
            }
            let r = Rect::from_min_max(pos2(xs[i], ys[j]), pos2(xs[i + 1], ys[j + 1]));
            let uv = Rect::from_min_max(pos2(us[i], us[j]), pos2(us[i + 1], us[j + 1]));
            painter.image(t.id(), r, uv, tint);
        }
    }
}

/// A gold frame with a gem on each corner, its edges `border` points wide inside `rect`.
pub fn frame(ui: &Ui, rect: Rect, border: f32) {
    if !on() {
        return;
    }
    let Some(t) = tex(ui.ctx(), "frame", FRAME, false) else { return };
    nine(ui.painter(), &t, rect, border, 0.25, false, Color32::WHITE);
}

/// A button in `fill` (the accent) with the game's gloss and a gold rim; `hovered` lit and
/// glowing.
pub fn button(painter: &Painter, ctx: &Context, rect: Rect, fill: Color32, hovered: bool) {
    let Some(t) = tex(ctx, "button", BUTTON, false) else {
        painter.rect_filled(rect, 4.0, fill);
        return;
    };
    if hovered {
        glow(painter, rect.shrink(2.0));
    }
    painter.rect_filled(rect.shrink(1.0), 4.0, fill);
    let tint = if hovered { Color32::from_rgb(255, 245, 225) } else { Color32::WHITE };
    nine(painter, &t, rect, 8.0, 0.25, true, tint);
}

/// The gold ring around an avatar drawn in `avatar` (round).
pub fn ring(ui: &Ui, avatar: Rect) {
    if !on() {
        return;
    }
    let Some(t) = tex(ui.ctx(), "ring", RING, false) else { return };
    ui.painter().image(t.id(), avatar.expand(avatar.width() * 0.14), FULL, Color32::WHITE);
}

/// The gold medallion behind a server or an action on the rail (`tile` is its 48 px key);
/// `lit` (the selected one) has its well lit red, `hovered` a glow.
pub fn medallion(ui: &Ui, tile: Rect, lit: bool, hovered: bool) {
    if !on() {
        return;
    }
    let Some(t) = (if lit { tex(ui.ctx(), "medallion-on", MEDALLION_ON, false) } else { tex(ui.ctx(), "medallion", MEDALLION, false) }) else { return };
    let k = tile.width() / 48.0;
    let r = Rect::from_center_size(tile.center(), Vec2::splat(56.0 * k));
    if hovered && !lit {
        glow(ui.painter(), r.shrink(8.0 * k));
    }
    ui.painter().image(t.id(), r, FULL, Color32::WHITE);
}

/// Where a server's picture goes on its medallion: round, in the well.
pub fn well(tile: Rect) -> Rect {
    Rect::from_center_size(tile.center(), Vec2::splat(38.0 * tile.width() / 48.0))
}

/// A soft gold light behind `r` (a hovered key).
fn glow(painter: &Painter, r: Rect) {
    for i in 0..5 {
        let a = 34 - i * 6;
        painter.rect_filled(r.expand(i as f32 * 2.0), r.width().min(r.height()) / 2.0 + i as f32 * 2.0, Color32::from_rgba_unmultiplied(255, 209, 0, a as u8));
    }
}
