//! Video in its own windows: any camera or live of the call can go to a
//! separate always-on-top window (one per video), to keep watching it over
//! other apps or on another monitor. The call shows a placeholder where the
//! video was, with a button to bring it back; closing the window does the
//! same. A window closes by itself when its video ends (the person stops
//! sharing, turns the camera off, or you leave the call).

use crate::app::DissonanceApp;
use crate::i18n::{t, tf};
use dissonance_core::media::{TileKind, VideoTile};
use egui::{Color32, Context, Sense, ViewportBuilder, ViewportCommand, ViewportId, WindowLevel};

/// Call once per frame (any page).
pub fn show(app: &mut DissonanceApp, ctx: &Context) {
    if app.detached.is_empty() {
        return;
    }
    // Some platforms (and the screenshot mode) can't open more windows.
    if ctx.embed_viewports() || app.store.voice_session().is_none() {
        app.detached.clear();
        return;
    }
    let tiles = app.store.video.tiles();
    app.detached.retain(|id| tiles.iter().any(|t| &t.id == id));
    if app.detached.is_empty() {
        return;
    }
    super::call::sync_video_textures(app, ctx, &tiles);
    crate::widgets::repaint_in(ctx, std::time::Duration::from_millis(33));
    let room = app
        .store
        .voice_session()
        .and_then(|s| app.store.channel_title(&s.channel_id))
        .map(|r| r.trim_start_matches(['#', ' ']).to_string())
        .unwrap_or_default();

    let mut closed = Vec::new();
    for id in app.detached.clone() {
        let Some(tile) = tiles.iter().find(|t| t.id == id) else { continue };
        if window(app, ctx, tile, &room) {
            closed.push(id);
        }
    }
    app.detached.retain(|id| !closed.contains(id));
}

/// What the window and its placeholder are called: "Ana" for a camera,
/// "Ana's screen" for a live.
pub fn title_of(tile: &VideoTile) -> String {
    let name = if tile.display_name.is_empty() { t("friends.user").to_string() } else { tile.display_name.clone() };
    match tile.kind {
        TileKind::Screen => tf("call.screenOf", &[("name", &name)]),
        TileKind::Camera => name,
    }
}

/// One video's window; true once it was closed.
fn window(app: &mut DissonanceApp, ctx: &Context, tile: &VideoTile, room: &str) -> bool {
    let name = title_of(tile);
    let title = if room.is_empty() { name } else { format!("{name} — {room}") };
    // The video's own shape (16:9 until its first frame), lives wider.
    let width: f32 = match tile.kind {
        TileKind::Screen => 640.0,
        TileKind::Camera => 480.0,
    };
    // Fixed once the video's shape is known: egui resizes the window whenever the builder's size
    // changes, which undid the person's resize each time the live's resolution shifted.
    let size = if tile.width > 0 && tile.height > 0 {
        let aspect = tile.height as f32 / tile.width as f32;
        ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(egui::Id::new(("detached_size", &tile.id)), || [width, (width * aspect).round()]))
    } else {
        [width, (width * 9.0 / 16.0).round()]
    };
    let builder = ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(size)
        .with_min_inner_size([200.0, 120.0])
        .with_window_level(WindowLevel::AlwaysOnTop);
    let mut close = false;
    let mut back = false;
    ctx.show_viewport_immediate(ViewportId::from_hash_of(("detached", &tile.id)), builder, |ctx, _| {
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::BLACK)).show(ctx, |ui| {
            let rect = ui.max_rect();
            app.tile_shown(ui.ctx(), &tile.id, tile.local, rect.height());
            let fill = app.detached_fill.contains(&tile.id);
            let mut img = rect;
            if let Some((_, tex)) = app.video_textures.get(&tile.id).cloned() {
                let [w, h] = tex.size();
                if w > 0 && h > 0 {
                    let aspect = w as f32 / h as f32;
                    img = if fill {
                        super::call::paint_cover(ui, &tex, rect, aspect)
                    } else {
                        let img = super::call::fit(rect, aspect);
                        egui::Image::new((tex.id(), img.size())).fit_to_exact_size(img.size()).paint_at(ui, img);
                        img
                    };
                }
            }
            // Double-click: full screen and back, like a video player.
            let resp = ui.interact(rect, ui.id().with("detached_video"), Sense::click());
            if resp.double_clicked() {
                let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
            }
            if tile.kind == TileKind::Screen {
                // A live's drawings show here too, and can be drawn here.
                if app.draw_visible {
                    super::call::paint_strokes(app, ui, img, &tile.user_id);
                }
                super::call::annotate(app, ui, rect, img, &tile.user_id, tile.local);
                if !tile.local {
                    resp.context_menu(|ui| super::person_menu::live_menu(app, ui, &tile.user_id, &tile.display_name));
                }
            }
            back = controls(app, ui, ctx, rect, tile);
        });
        crate::emoji_text::paint_pictures(ctx);
        if ctx.input(|i| i.viewport().close_requested()) {
            close = true;
        }
    });
    if back {
        // Back on the stage, big.
        app.focused_tile = Some(tile.id.clone());
        app.stage_grid = false;
        close = true;
    }
    close
}

/// The window's controls over the video, like the stage's: who it is (top
/// left), Bring back, Draw (a live), Fit/Fill, Full screen and Stop
/// watching (top right), the live's sound (bottom left). They show while
/// the pointer moves on the window and fade 2.5 s after it stops (unless
/// it's on one of them). True when "Bring back" was clicked.
fn controls(app: &mut DissonanceApp, ui: &mut egui::Ui, ctx: &Context, rect: egui::Rect, tile: &VideoTile) -> bool {
    use crate::icons;
    use crate::views::call::{corner_key, glass, name_chip, toggle_pen};
    use std::time::{Duration, Instant};
    let now = Instant::now();
    let inside = ui.rect_contains_pointer(rect);
    if inside && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_pressed()) {
        app.detached_awake.insert(tile.id.clone(), now + Duration::from_millis(2500));
    }
    let on_controls = app.detached_on_controls.contains(&tile.id);
    let awake = app.detached_awake.get(&tile.id).is_some_and(|u| now < *u) || on_controls || ctx.is_context_menu_open();
    let shown = ctx.animate_bool_with_time(ui.id().with(("detached_controls", &tile.id)), inside && awake, 0.2);
    if let Some(u) = app.detached_awake.get(&tile.id).filter(|u| now < **u) {
        ctx.request_repaint_after(*u - now);
    }
    if inside && !awake {
        ctx.set_cursor_icon(egui::CursorIcon::None);
    }
    if shown <= 0.0 {
        app.detached_on_controls.remove(&tile.id);
        return false;
    }
    let mut scope = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    scope.set_opacity(shown);
    let ui = &mut scope;
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    let mine = tile.user_id == me;
    let live = tile.kind == TileKind::Screen;
    let remote_live = live && !tile.local;
    name_chip(app, ui, rect, &tile.user_id, &tile.display_name, live, mine, false);

    let top = rect.top() + 12.0;
    let mut right = rect.right() - 12.0;
    let mut hovered = false;
    let place = |ui: &mut egui::Ui, right: &mut f32, icon: &str, label: Option<&str>, tip: &str, on: bool, color: Option<Color32>| {
        let (resp, r) = corner_key(ui, *right, top, icon, label, tip, on, color);
        *right = r.left() - 6.0;
        resp
    };
    let full_now = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
    let (icon, tip) = if full_now { (icons::MINIMIZE_2, t("call.exitFullscreen")) } else { (icons::MAXIMIZE_2, t("call.fullscreen")) };
    let full = place(ui, &mut right, icon, None, tip, false, None);
    let filling = app.detached_fill.contains(&tile.id);
    let fill = place(ui, &mut right, icons::SCALING, None, t(if filling { "call.fitTitle" } else { "call.fillTitle" }), false, None);
    let drawing_here = app.draw_tool != crate::app::DrawTool::Off && app.draw_target.as_deref() == Some(tile.user_id.as_str());
    let may_draw = app.store.draw_policy(&tile.user_id) != dissonance_core::models::DrawPolicy::Off;
    let draw = (live && may_draw).then(|| {
        let resp = place(ui, &mut right, icons::PENCIL_LINE, Some(t("call.draw")), t("call.drawTip"), drawing_here, None);
        app.draw_key_at = Some((tile.user_id.clone(), resp.rect));
        resp
    });
    let back = place(ui, &mut right, icons::PICTURE_IN_PICTURE_2, Some(t("call.bringBack")), t("call.bringBack"), false, None);
    let stop = remote_live.then(|| place(ui, &mut right, icons::EYE_OFF, Some(t("watch.stop")), t("watch.stop"), false, Some(crate::theme::pal().text_danger)));
    for r in [&full, &fill, &back].into_iter().chain(draw.iter()).chain(stop.iter()) {
        hovered |= r.hovered();
    }
    if full.clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full_now));
    }
    if fill.clicked() {
        if filling {
            app.detached_fill.remove(&tile.id);
        } else {
            app.detached_fill.insert(tile.id.clone());
        }
    }
    if draw.as_ref().is_some_and(|r| r.clicked()) {
        toggle_pen(app, &tile.user_id);
    }
    if stop.as_ref().is_some_and(|r| r.clicked()) {
        // The live stops coming: the window closes with it.
        let _ = app.cmd_tx.send(dissonance_core::Cmd::WatchLive { user_id: tile.user_id.clone(), watch: false });
    }
    if remote_live {
        let boxed = egui::Rect::from_min_size(egui::pos2(rect.left() + 12.0, rect.bottom() - 12.0 - 44.0), egui::vec2(176.0, 44.0));
        glass(ui.painter(), boxed, 12);
        hovered |= ui.rect_contains_pointer(boxed);
        ui.scope_builder(egui::UiBuilder::new().max_rect(boxed.shrink(6.0)), |ui| {
            crate::theme::fixed_dark(|| super::person_menu::stream_volume_pill(app, ui, &tile.user_id, boxed.width() - 12.0));
        });
    }
    if hovered {
        app.detached_on_controls.insert(tile.id.clone());
    } else {
        app.detached_on_controls.remove(&tile.id);
    }
    back.clicked()
}
