//! Floating live (the web's `FloatingLive`): while someone else shares
//! their screen in the call you're in and you're looking at anything but
//! the call, their live stays on top of the window. Hovering shows the
//! controls (who, which room, close, back to the call, people, pop out);
//! drag it anywhere, it stays inside the window. A click on the live goes
//! back to it in the call. The live's sound already plays through the call.
//!
//! "Pop out" is the browser's picture-in-picture: the live in its own
//! always-on-top window (`views::detached`), so it stays visible over
//! other apps.

use crate::widgets::Tip as _;
use crate::app::DissonanceApp;
use crate::{icons, theme};
use dissonance_core::media::{TileKind, VideoTile};
use egui::epaint::{Mesh, Shadow, Vertex, WHITE_UV};
use egui::{Align2, Color32, Context, CornerRadius, CursorIcon, FontId, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

/// The web's `rounded-xl`.
const RADIUS: f32 = 12.0;
/// `top-4 right-4`, and the gap kept to the window's edges.
const MARGIN: f32 = 16.0;

/// Call once per frame (any page): draws the floating live and the
/// pop-out window when they apply.
pub fn show(app: &mut DissonanceApp, ctx: &Context) {
    let session = app.store.voice_session();
    let tiles = app.store.video.tiles();
    // Only other people's lives: our own screen would show inside itself.
    let sharer = session
        .as_ref()
        .filter(|s| !s.connecting)
        .and_then(|_| tiles.iter().find(|t| t.kind == TileKind::Screen && !t.local))
        .cloned();
    // A closed live stays closed only until that person stops sharing.
    if app.live_dismissed.is_some() && app.live_dismissed.as_deref() != sharer.as_ref().map(|t| t.user_id.as_str()) {
        app.live_dismissed = None;
    }
    let (Some(session), Some(sharer)) = (session, sharer) else {
        return;
    };
    let floating = !app.call_view && !app.detached.contains(&sharer.id) && app.live_dismissed.as_deref() != Some(&sharer.user_id);
    if !floating {
        return;
    }
    super::call::sync_video_textures(app, ctx, &tiles);
    crate::widgets::repaint_in(ctx, std::time::Duration::from_millis(33));
    let room = app
        .store
        .channel_title(&session.channel_id)
        .map(|t| t.trim_start_matches(['#', ' ']).to_string())
        .unwrap_or_default();
    floating_box(app, ctx, &sharer, &room);
}

/// Size of the box: `w-72 md:w-[28rem]`, 16:9, never wider than the window
/// minus 1rem.
fn box_size(screen: Rect) -> Vec2 {
    let w: f32 = if screen.width() >= 768.0 { 448.0 } else { 288.0 };
    let w = w.min(screen.width() - 16.0).max(160.0);
    Vec2::new(w, w * 9.0 / 16.0)
}

/// Where the box may go: the window below our own title bar.
fn area(ctx: &Context) -> Rect {
    let mut r = ctx.screen_rect();
    if crate::titlebar::enabled() {
        r.min.y += crate::titlebar::HEIGHT;
    }
    r
}

/// Top-left of a box of `size` kept fully inside `area` (the web's
/// `clampPosition`); a box larger than the area sticks to its top-left.
pub fn clamp_position(pos: Pos2, size: Vec2, area: Rect) -> Pos2 {
    let max_x = (area.right() - size.x).max(area.left());
    let max_y = (area.bottom() - size.y).max(area.top());
    Pos2::new(pos.x.clamp(area.left(), max_x), pos.y.clamp(area.top(), max_y))
}

fn floating_box(app: &mut DissonanceApp, ctx: &Context, sharer: &VideoTile, room: &str) {
    let bounds = area(ctx);
    let size = box_size(bounds);
    let default = Pos2::new(bounds.right() - MARGIN - size.x, bounds.top() + MARGIN);
    // A smaller window must not leave a dragged live outside it.
    let pos = clamp_position(app.live_pos.unwrap_or(default), size, bounds);
    if app.live_pos.is_some() {
        app.live_pos = Some(pos);
    }

    egui::Area::new(Id::new("floating_live"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            // Allocated, so the area knows its size (hover and hits on its layer).
            let (rect, drag) = ui.allocate_exact_size(size, Sense::click_and_drag());
            // Right-click: the person's menu, the live's sound first.
            drag.context_menu(|ui| super::person_menu::live_menu(app, ui, &sharer.user_id, &sharer.display_name));
            if drag.dragged() {
                let to = app.live_pos.unwrap_or(default) + drag.drag_delta();
                app.live_pos = Some(clamp_position(to, size, bounds));
            }
            // A click on the live itself (not on its keys, drawn on top): back to it.
            if drag.clicked() {
                back_to_live(app, sharer);
            }
            if drag.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            } else if drag.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
            let painter = ui.painter();
            // shadow-2xl, black, the live, then the border on top.
            painter.add(
                Shadow { offset: [0, 20], blur: 40, spread: 0, color: Color32::from_black_alpha(90) }
                    .as_shape(rect, CornerRadius::same(RADIUS as u8)),
            );
            painter.rect_filled(rect, CornerRadius::same(RADIUS as u8), Color32::BLACK);
            paint_video(app, ui, sharer, rect, RADIUS);
            painter.rect_stroke(rect, CornerRadius::same(RADIUS as u8), Stroke::new(1.0_f32, crate::theme::pal().surface), StrokeKind::Inside);

            // Controls fade in on hover (and while dragging).
            let hot = ui.rect_contains_pointer(rect) || drag.dragged();
            let t = ui.ctx().animate_bool_with_time(Id::new("floating_live_controls"), hot, 0.15);
            if t <= 0.0 {
                return;
            }
            let fade = |c: Color32| c.gamma_multiply(t);
            let shade = Color32::from_black_alpha(204);
            // Top: who, which room, close.
            let top = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 44.0));
            gradient(painter, top, fade(shade), Color32::TRANSPARENT, RADIUS, true);
            let close = Rect::from_min_size(Pos2::new(rect.right() - 8.0 - 28.0, rect.top() + 8.0), Vec2::splat(28.0));
            let text_w = close.left() - 8.0 - (rect.left() + 8.0);
            let name = if sharer.display_name.is_empty() { crate::i18n::t("friends.user") } else { &sharer.display_name };
            text(ui, Pos2::new(rect.left() + 8.0, rect.top() + 8.0), name, theme::strong_font(12.0), fade(Color32::WHITE), text_w);
            text(ui, Pos2::new(rect.left() + 8.0, rect.top() + 24.0), room, FontId::proportional(11.0), fade(crate::theme::dark_pal().text_muted), text_w);
            if key(ui, close, icons::X, crate::i18n::t("call.closeLive"), t) {
                app.live_dismissed = Some(sharer.user_id.clone());
            }
            // Bottom: back to the call, people in it, pop out.
            let bottom = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 44.0), rect.max);
            gradient(painter, bottom, Color32::TRANSPARENT, fade(shade), RADIUS, false);
            let y = rect.bottom() - 8.0 - 28.0;
            let back = Rect::from_min_size(Pos2::new(rect.left() + 8.0, y), Vec2::splat(28.0));
            if key(ui, back, icons::ARROW_LEFT, crate::i18n::t("call.backToCall"), t) {
                back_to_live(app, sharer);
            }
            let people = app.store.voice_members().len();
            people_chip(ui, Pos2::new(back.right() + 6.0, y), people, t);
            // Only where the platform can open another window.
            if !ui.ctx().embed_viewports() {
                let pop = Rect::from_min_size(Pos2::new(rect.right() - 8.0 - 28.0, y), Vec2::splat(28.0));
                if key(ui, pop, icons::PICTURE_IN_PICTURE_2, crate::i18n::t("call.pipAria"), t) {
                    app.detached.push(sharer.id.clone());
                }
            }
        });
}

/// The call, with this live in focus.
fn back_to_live(app: &mut DissonanceApp, sharer: &VideoTile) {
    app.call_view = true;
    app.focused_tile = Some(sharer.id.clone());
}

/// The live's latest frame, fitted (letterboxed) in `rect`.
fn paint_video(app: &mut DissonanceApp, ui: &Ui, sharer: &VideoTile, rect: Rect, radius: f32) {
    app.tile_shown(ui.ctx(), &sharer.id, sharer.local, rect.height());
    let Some((_, tex)) = app.video_textures.get(&sharer.id) else { return };
    let [w, h] = tex.size();
    if w == 0 || h == 0 {
        return;
    }
    let r = super::call::fit(rect, w as f32 / h as f32);
    egui::Image::new((tex.id(), r.size())).fit_to_exact_size(r.size()).corner_radius(CornerRadius::same(radius as u8)).paint_at(ui, r);
}

/// One line of text, cut with "…" to `max_w`.
fn text(ui: &Ui, at: Pos2, s: &str, font: FontId, color: Color32, max_w: f32) {
    let mut job = egui::text::LayoutJob::single_section(s.to_owned(), egui::TextFormat::simple(font, color));
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(10.0));
    let galley = ui.fonts(|f| f.layout_job(job));
    ui.painter().galley(at, galley, color);
}

/// The web's control buttons: 28 px, `rounded-lg`, `bg-black/60`
/// (`/80` on hover), 16 px glyph. `t` is the fade.
fn key(ui: &Ui, r: Rect, icon: &str, tip: &str, t: f32) -> bool {
    let resp = ui
        .interact(r, Id::new(("floating_live_key", icon)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .tip(tip);
    let alpha = if resp.hovered() { 0.8 } else { 0.6 };
    ui.painter().rect_filled(r, crate::theme::cr(8), Color32::from_black_alpha((alpha * 255.0) as u8).gamma_multiply(t));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), crate::theme::dark_pal().text.gamma_multiply(t));
    resp.clicked()
}

/// `Users` + count in a 28 px black/60 chip ("people in the call").
fn people_chip(ui: &Ui, at: Pos2, n: usize, t: f32) {
    let painter = ui.painter();
    let icon = painter.layout_no_wrap(icons::USERS.to_owned(), FontId::proportional(14.0), Color32::WHITE);
    let count = painter.layout_no_wrap(n.to_string(), theme::strong_font(12.0), Color32::WHITE);
    let w = 8.0 + icon.size().x + 4.0 + count.size().x + 8.0;
    let r = Rect::from_min_size(at, Vec2::new(w, 28.0));
    painter.rect_filled(r, crate::theme::cr(8), Color32::from_black_alpha(153).gamma_multiply(t));
    let white = Color32::WHITE.gamma_multiply(t);
    painter.galley_with_override_text_color(Pos2::new(r.left() + 8.0, r.center().y - icon.size().y / 2.0), icon.clone(), white);
    painter.galley_with_override_text_color(
        Pos2::new(r.left() + 8.0 + icon.size().x + 4.0, r.center().y - count.size().y / 2.0),
        count,
        white,
    );
    ui.interact(r, Id::new("floating_live_people"), Sense::hover()).tip(crate::i18n::t("call.peopleInCall"));
}

/// Vertical gradient from `from` (top) to `to` (bottom) over `rect`, whose
/// top (or bottom) corners follow the box's `radius`.
fn gradient(painter: &egui::Painter, rect: Rect, from: Color32, to: Color32, radius: f32, round_top: bool) {
    // Rows: one per pixel through the rounded corner, then the rest.
    let mut ys: Vec<f32> = (0..=radius as usize).map(|i| i as f32).collect();
    if rect.height() > radius {
        ys.push(rect.height());
    }
    // How far in the corner's arc is at `dy` from the rounded edge.
    let inset = |y: f32| {
        let dy = if round_top { y } else { rect.height() - y };
        if dy >= radius {
            0.0
        } else {
            radius - (radius * radius - (radius - dy) * (radius - dy)).max(0.0).sqrt()
        }
    };
    let color = |y: f32| lerp_color(from, to, y / rect.height());
    let mut mesh = Mesh::default();
    for pair in ys.windows(2) {
        let (y0, y1) = (pair[0], pair[1]);
        // The narrower of the two rows, so nothing pokes past the arc.
        let i = inset(y0).max(inset(y1));
        let base = mesh.vertices.len() as u32;
        for (x, y) in [(rect.left() + i, y0), (rect.right() - i, y0), (rect.right() - i, y1), (rect.left() + i, y1)] {
            mesh.vertices.push(Vertex { pos: Pos2::new(x, rect.top() + y), uv: WHITE_UV, color: color(y) });
        }
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    painter.add(mesh);
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()), mix(a.a(), b.a()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0))
    }

    #[test]
    fn stays_inside_the_window() {
        let size = Vec2::new(448.0, 252.0);
        assert_eq!(clamp_position(Pos2::new(-50.0, -10.0), size, area()), Pos2::ZERO);
        assert_eq!(clamp_position(Pos2::new(900.0, 600.0), size, area()), Pos2::new(552.0, 448.0));
        assert_eq!(clamp_position(Pos2::new(100.0, 100.0), size, area()), Pos2::new(100.0, 100.0));
    }

    #[test]
    fn larger_than_the_window_sticks_to_the_top_left() {
        let a = Rect::from_min_size(Pos2::new(0.0, 32.0), Vec2::new(300.0, 200.0));
        assert_eq!(clamp_position(Pos2::new(40.0, 80.0), Vec2::new(448.0, 252.0), a), Pos2::new(0.0, 32.0));
    }
}
