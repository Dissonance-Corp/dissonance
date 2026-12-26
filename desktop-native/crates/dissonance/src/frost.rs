//! The art of the Geleira theme (`design/themes/frost.json`, `style: "frost"`; also any custom
//! theme with that style), from the same images as the web (`design/themes/frost/make_art.py`,
//! drawn at twice their size on screen): slate behind the columns, a stone slab behind the chat,
//! steel frames on the text boxes, shields on the rail, spiked rings around avatars, the logo over the
//! chat's header, gems where the columns meet and ivy on the member list. Everything here does
//! nothing unless the palette is frost. People's pictures are never changed, only framed.

use egui::{pos2, Color32, Context, Painter, Pos2, Rect, TextureHandle, TextureOptions, Ui, Vec2};

const STONE: &[u8] = include_bytes!("../../../../design/themes/frost/stone.webp");
const SLAB: &[u8] = include_bytes!("../../../../design/themes/frost/slab.webp");
const BAND: &[u8] = include_bytes!("../../../../design/themes/frost/band.png");
const ICICLES: &[u8] = include_bytes!("../../../../design/themes/frost/icicles.png");
const FRAME: &[u8] = include_bytes!("../../../../design/themes/frost/frame.png");
const RING: &[u8] = include_bytes!("../../../../design/themes/frost/ring.png");
const GEM: &[u8] = include_bytes!("../../../../design/themes/frost/gem.png");
const SHIELD: &[u8] = include_bytes!("../../../../design/themes/frost/shield.png");
const SHIELD_ON: &[u8] = include_bytes!("../../../../design/themes/frost/shield-on.png");
const ICEBOX: &[u8] = include_bytes!("../../../../design/themes/frost/icebox.png");
const LOGO: &[u8] = include_bytes!("../../../../design/themes/frost/logo.png");
const IVY: &[u8] = include_bytes!("../../../../design/themes/frost/ivy.png");

const FULL: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

/// The palette is frost.
pub fn on() -> bool {
    crate::theme::pal().frost
}

fn tex(ctx: &Context, name: &'static str, bytes: &'static [u8], repeat: bool) -> Option<TextureHandle> {
    let id = egui::Id::new(("frost_art", name));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(t);
    }
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    let options = if repeat { TextureOptions::LINEAR_REPEAT } else { TextureOptions::LINEAR };
    let t = ctx.load_texture(format!("frost-art-{name}"), color, options);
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

/// Dark slate over `rect` (the rail, the columns, a header), darkened by `shade` (0..1).
pub fn stone(ui: &Ui, rect: Rect, shade: f32) {
    if !on() {
        return;
    }
    let Some(t) = tex(ui.ctx(), "stone", STONE, true) else { return };
    let painter = ui.painter().with_clip_rect(rect);
    tiled(&painter, &t, rect, Vec2::splat(512.0), Pos2::ZERO, Color32::WHITE);
    painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(6, 12, 18, (shade * 255.0) as u8));
}

/// The stone slab behind the chat (`cover`), with a gem on each side where the columns meet.
pub fn slab(ui: &Ui, rect: Rect) {
    if !on() {
        return;
    }
    let Some(t) = tex(ui.ctx(), "slab", SLAB, false) else { return };
    let [w, h] = t.size();
    let scale = (rect.width() / w as f32).max(rect.height() / h as f32);
    let at = Rect::from_center_size(rect.center(), Vec2::new(w as f32 * scale, h as f32 * scale));
    let painter = ui.painter().with_clip_rect(rect);
    painter.image(t.id(), at, FULL, Color32::WHITE);
}

/// The gems on the chat's sides, over everything in it.
pub fn gems(ctx: &Context, rect: Rect) {
    if !on() {
        return;
    }
    let Some(t) = tex(ctx, "gem", GEM, false) else { return };
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("frost_gems")));
    for x in [rect.left() + 13.0, rect.right() - 13.0] {
        painter.image(t.id(), Rect::from_center_size(pos2(x, rect.center().y), Vec2::splat(30.0)), FULL, Color32::WHITE);
    }
}

/// The sunk, nearly black field of a text box (Warcraft III's chat box), as a shape to lay
/// under it once its size is known.
pub fn field_shape(rect: Rect) -> Option<egui::Shape> {
    if !on() {
        return None;
    }
    // Darker at the top, where the frame's shadow falls.
    let mut mesh = egui::Mesh::default();
    let (top, bottom) = (Color32::from_rgb(0x03, 0x05, 0x07), Color32::from_rgb(0x0B, 0x0F, 0x14));
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    Some(egui::Shape::mesh(mesh))
}

/// The studded iron band under the message box, `y` its top, across `x`.
pub fn band(ui: &Ui, x: egui::Rangef, y: f32) {
    if !on() {
        return;
    }
    let Some(t) = tex(ui.ctx(), "band", BAND, true) else { return };
    let r = Rect::from_min_max(pos2(x.min, y), pos2(x.max, y + 22.0));
    tiled(ui.painter(), &t, r, Vec2::new(64.0, 22.0), r.min, Color32::WHITE);
}

/// A 9-slice of `t` (its edges `slice` of its size) around `rect`, the edges `border` points.
fn nine(painter: &Painter, t: &TextureHandle, rect: Rect, border: f32, slice: f32) {
    let xs = [rect.left(), rect.left() + border, rect.right() - border, rect.right()];
    let ys = [rect.top(), rect.top() + border, rect.bottom() - border, rect.bottom()];
    let us = [0.0, slice, 1.0 - slice, 1.0];
    for j in 0..3 {
        for i in 0..3 {
            if i == 1 && j == 1 {
                continue; // the middle stays clear
            }
            let r = Rect::from_min_max(pos2(xs[i], ys[j]), pos2(xs[i + 1], ys[j + 1]));
            let uv = Rect::from_min_max(pos2(us[i], us[j]), pos2(us[i + 1], us[j + 1]));
            painter.image(t.id(), r, uv, Color32::WHITE);
        }
    }
}

/// A bevelled steel frame (Warcraft III's chat box), its edges `border` points wide inside
/// `rect`.
pub fn frame(ui: &Ui, rect: Rect, border: f32) {
    if !on() {
        return;
    }
    let Some(t) = tex(ui.ctx(), "frame", FRAME, false) else { return };
    nine(ui.painter(), &t, rect, border, 0.25);
}

/// Snow and icicles hanging from `y` along `x` (under the chat's header), painted over
/// what is under it.
pub fn icicles(ctx: &Context, layer: &str, x: egui::Rangef, y: f32) {
    if !on() {
        return;
    }
    let Some(t) = tex(ctx, "icicles", ICICLES, true) else { return };
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new(("frost_icicles", layer.to_string()))));
    let r = Rect::from_min_max(pos2(x.min, y), pos2(x.max, y + 36.0));
    tiled(&painter, &t, r, Vec2::new(256.0, 36.0), pos2(x.min, y), Color32::WHITE);
}

/// The spiked iron ring around an avatar drawn in `avatar` (round).
pub fn ring(ui: &Ui, avatar: Rect) {
    if !on() {
        return;
    }
    let Some(t) = tex(ui.ctx(), "ring", RING, false) else { return };
    ui.painter().image(t.id(), avatar.expand(avatar.width() * 0.23), FULL, Color32::WHITE);
}

/// The steel shield behind a server on the rail (`tile` is its 48 px key): brass line, blue
/// enamel; `lit` (the selected one) has its enamel lit, `hovered` a glow.
pub fn shield(ui: &Ui, tile: Rect, lit: bool, hovered: bool) {
    if !on() {
        return;
    }
    let Some(t) = (if lit { tex(ui.ctx(), "shield-on", SHIELD_ON, false) } else { tex(ui.ctx(), "shield", SHIELD, false) }) else { return };
    let k = tile.width() / 48.0;
    // 52x59 here (the rail's keys are closer than the web's): its point stops short of the
    // next key.
    let r = Rect::from_min_size(tile.min - Vec2::new(2.0, 3.0) * k, Vec2::new(52.0, 59.0) * k);
    if hovered && !lit {
        glow(ui.painter(), r.shrink(9.0 * k));
    }
    ui.painter().image(t.id(), r, FULL, Color32::WHITE);
}

/// Where a server's picture goes on its shield: a round medallion on the enamel.
pub fn medallion(tile: Rect) -> Rect {
    Rect::from_center_size(tile.center(), Vec2::splat(30.0 * tile.width() / 48.0))
}

/// The brass rim of a picture's medallion.
pub fn medallion_rim(ui: &Ui, m: Rect) {
    if !on() {
        return;
    }
    ui.painter().circle_stroke(m.center(), m.width() / 2.0 + 0.75, egui::Stroke::new(1.5_f32, Color32::from_rgb(0xD9, 0xB2, 0x5C)));
    ui.painter().circle_stroke(m.center(), m.width() / 2.0 + 2.25, egui::Stroke::new(1.5_f32, Color32::from_rgb(0x0B, 0x11, 0x18)));
}

/// The square plaque behind the rail's actions (+, explore), of the shields' make.
pub fn icebox(ui: &Ui, tile: Rect, hovered: bool) {
    if !on() {
        return;
    }
    let Some(t) = tex(ui.ctx(), "icebox", ICEBOX, false) else { return };
    let k = tile.width() / 48.0;
    let r = Rect::from_min_size(tile.min - Vec2::splat(2.0 * k), Vec2::splat(52.0 * k));
    if hovered {
        glow(ui.painter(), r.shrink(9.0 * k));
    }
    ui.painter().image(t.id(), r, FULL, Color32::WHITE);
}

/// A soft blue light behind `r` (a hovered key).
fn glow(painter: &Painter, r: Rect) {
    for i in 0..5 {
        let a = 30 - i * 6;
        painter.rect_filled(r.expand(i as f32 * 2.0), 10.0 + i as f32 * 2.0, Color32::from_rgba_unmultiplied(90, 190, 255, a as u8));
    }
}

/// The logo over the chat's header (`header` is the bar): in its middle when there is room,
/// smaller and hanging under it otherwise, none when narrow (web: the same container rules).
pub fn logo(ctx: &Context, header: Rect) {
    if !on() || header.width() < 420.0 {
        return;
    }
    let Some(t) = tex(ctx, "logo", LOGO, false) else { return };
    let (w, top) = if header.width() >= 760.0 { (200.0, header.top() - 4.0) } else { (150.0, header.top() + 30.0) };
    let r = Rect::from_min_size(pos2(header.center().x - w / 2.0, top), Vec2::new(w, w * 0.46));
    ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("frost_logo"))).image(t.id(), r, FULL, Color32::WHITE);
}

/// Snowy ivy from the top-right corner of `panel` (the member list).
pub fn ivy(ui: &Ui, panel: Rect) {
    if !on() {
        return;
    }
    let Some(t) = tex(ui.ctx(), "ivy", IVY, false) else { return };
    let r = Rect::from_min_size(pos2(panel.right() - 260.0, panel.top()), Vec2::new(260.0, 200.0));
    ui.painter().with_clip_rect(panel).image(t.id(), r, FULL, Color32::WHITE);
}
