//! A video attachment played in the chat (web `VideoPlayer`, a
//! `<video controls>` of at most 512×380).
//!
//! Before it plays the card is a dark box with a play mark: the app only
//! downloads the file on the click. Then the frames decoded by the core
//! (`dissonance_core::player`) are drawn in it, with a bar of controls over
//! the bottom while the pointer is on the picture or the video is paused.
//! "Expand" shows the same video over the whole window.

use crate::widgets::Tip as _;
use super::chat::{pause_mark, play_mark, range_bar, set_media_volume, toggle_media_mute};
use crate::app::DissonanceApp;
use crate::i18n::t;
use crate::{icons, theme};
use dissonance_core::models::Attachment;
use dissonance_core::player::{format_time, PlayerState};
use dissonance_core::Cmd;
use egui::{Align, Align2, Color32, Context, CornerRadius, FontId, Frame, Layout, Rect, RichText, Sense, Ui, UiBuilder, Vec2};

/// The web's box: `max-w-[min(512px,100%)] max-h-[380px]`.
const MAX: Vec2 = Vec2::new(512.0, 380.0);
/// A tall video still gets a box this wide, so the controls fit.
const MIN_WIDTH: f32 = 300.0;
const BAR_HEIGHT: f32 = 40.0;

/// Width over height of the video at `url`, once it has played here (16:9 until then).
fn aspect_of(ui: &Ui, url: &str) -> f32 {
    ui.data(|d| d.get_temp::<f32>(egui::Id::new(("chat_video_aspect", url)))).unwrap_or(16.0 / 9.0)
}

/// The player's state when it is this video, open and with frames to show.
fn showing(app: &DissonanceApp, url: &str) -> Option<PlayerState> {
    app.store.player.state().filter(|s| s.url == url && s.video && !s.loading && !s.failed)
}

/// Uploads the frame to show (when it changed) and returns its texture.
fn texture(app: &mut DissonanceApp, ctx: &Context) -> Option<egui::TextureHandle> {
    let pic = app.store.player.picture()?;
    if pic.rgba.len() != (pic.width * pic.height * 4) as usize {
        return None;
    }
    if let Some((seq, tex)) = &app.chat_video {
        if *seq == pic.seq {
            return Some(tex.clone());
        }
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([pic.width as usize, pic.height as usize], &pic.rgba);
    let opts = egui::TextureOptions::LINEAR;
    match app.chat_video.as_mut() {
        Some((seq, tex)) => {
            tex.set(image, opts);
            *seq = pic.seq;
        }
        None => app.chat_video = Some((pic.seq, ctx.load_texture("chat-video", image, opts))),
    }
    app.chat_video.as_ref().map(|(_, tex)| tex.clone())
}

/// The card in a message.
pub fn card(app: &mut DissonanceApp, ui: &mut Ui, a: &Attachment, url: &str) {
    let aspect = aspect_of(ui, url);
    let max_w = MAX.x.min(ui.available_width());
    let w = max_w.min(MAX.y * aspect);
    let size = Vec2::new(w.max(MIN_WIDTH.min(max_w)), w / aspect);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    surface(app, ui, rect, a, url, false);
}

/// The expanded video, over everything (drawn last by `ui::paint`). Also
/// lets go of the texture when no video is open.
pub fn modal(app: &mut DissonanceApp, ctx: &Context) {
    if app.chat_video.is_some() && app.store.player.picture().is_none() {
        app.chat_video = None;
    }
    let Some((url, a)) = app.video_expanded.clone() else { return };
    if showing(app, &url).is_none() {
        app.video_expanded = None;
        return;
    }
    let screen = ctx.screen_rect();
    let m = egui::Modal::new(egui::Id::new("video_expanded")).frame(Frame::NONE).backdrop_color(Color32::from_black_alpha(230)).show(ctx, |ui| {
        let aspect = aspect_of(ui, &url);
        let room = Vec2::new((screen.width() - 32.0).max(64.0), (screen.height() - 64.0).max(64.0));
        let w = room.x.min(room.y * aspect);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, w / aspect), Sense::hover());
        surface(app, ui, rect, &a, &url, true);
        // Space plays and pauses, as in the browser's player.
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space)) {
            toggle(app, &url);
        }
    });
    if m.should_close() {
        app.video_expanded = None;
    }
}

fn toggle(app: &DissonanceApp, url: &str) {
    match showing(app, url) {
        Some(s) if s.playing => app.store.player.pause(),
        Some(_) => app.store.player.play(),
        None => {}
    }
}

/// The video in `rect`: the placeholder, or the picture with its controls.
fn surface(app: &mut DissonanceApp, ui: &mut Ui, rect: Rect, a: &Attachment, url: &str, expanded: bool) {
    let radius = CornerRadius::same(if expanded { 6 } else { 8 });
    ui.painter().rect_filled(rect, radius, Color32::BLACK);
    let Some(st) = showing(app, url) else {
        return placeholder(app, ui, rect, a, url);
    };
    let resp = ui.interact(rect, ui.make_persistent_id(("chat_video", url, expanded)), Sense::click());
    if let Some(tex) = texture(app, ui.ctx()) {
        let size = tex.size_vec2();
        if size.y > 0.0 {
            ui.data_mut(|d| d.insert_temp(egui::Id::new(("chat_video_aspect", url)), size.x / size.y));
            let at = super::call::fit(rect, size.x / size.y);
            // Round corners only when the picture fills the box.
            let corners = if at.width() >= rect.width() - 1.0 { radius } else { CornerRadius::ZERO };
            egui::Image::new((tex.id(), at.size())).corner_radius(corners).paint_at(ui, at);
        }
    }
    if st.playing {
        // The next frame comes from another thread: ask for it.
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
    }

    // The controls: while the pointer is over the picture, or it is paused.
    let bar = Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - BAR_HEIGHT), rect.max);
    let seek_id = ("chat_video_seek", url, expanded);
    let volume_id = ("chat_video_volume", url, expanded);
    let dragging = ui.ctx().is_being_dragged(ui.make_persistent_id(seek_id)) || ui.ctx().is_being_dragged(ui.make_persistent_id(volume_id));
    let mut on_bar = false;
    if ui.rect_contains_pointer(rect) || !st.playing || dragging {
        // A shade under them, so they read over a bright picture.
        let shade = Rect::from_min_max(egui::pos2(rect.left(), bar.top() - 16.0), rect.max);
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(shade.left_top(), Color32::TRANSPARENT);
        mesh.colored_vertex(shade.right_top(), Color32::TRANSPARENT);
        mesh.colored_vertex(shade.right_bottom(), Color32::from_black_alpha(200));
        mesh.colored_vertex(shade.left_bottom(), Color32::from_black_alpha(200));
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        ui.painter().with_clip_rect(rect).add(egui::Shape::mesh(mesh));

        let mut bar_ui = ui.new_child(UiBuilder::new().max_rect(bar.shrink2(Vec2::new(8.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
        let ui = &mut bar_ui;
        ui.spacing_mut().item_spacing.x = 6.0;
        on_bar = ui.rect_contains_pointer(bar);

        let play = key(ui, "", t(if st.playing { "chat.player.pause" } else { "chat.player.play" }));
        if st.playing {
            pause_mark(ui.painter(), play.rect.center(), 14.0, Color32::WHITE);
        } else {
            play_mark(ui.painter(), play.rect.center() + Vec2::new(1.0, 0.0), 14.0, Color32::WHITE);
        }
        if play.clicked() {
            toggle(app, url);
        }
        let duration = st.duration.filter(|d| *d > 0.0);
        let mut clock = format_time(st.position);
        if let Some(d) = duration {
            clock = format!("{clock} / {}", format_time(d));
        }
        ui.label(RichText::new(clock).size(11.0).color(Color32::WHITE));

        // What goes on the right decides how long the seek bar is.
        let wide = rect.width() >= 420.0;
        let keys = if rect.width() >= 360.0 { 4.0 } else { 2.0 };
        let right = keys * (28.0 + 6.0) + if wide { 64.0 + 6.0 } else { 0.0 };
        let seek_w = (ui.available_width() - right).max(40.0);
        let frac = duration.map_or(0.0, |d| (st.position / d) as f32);
        if let Some(f) = range_bar(ui, seek_id, seek_w, frac, duration.is_some()).tip(t("chat.player.seek")).changed_to() {
            if let Some(d) = duration {
                app.store.player.seek(f as f64 * d);
            }
        }

        let cfg = app.store.audio_config();
        let muted = super::chat::media_muted(ui);
        let silent = muted || cfg.media_volume <= 0.0;
        if key(ui, if silent { icons::VOLUME_X } else { icons::VOLUME_2 }, t(if muted { "chat.player.unmute" } else { "chat.player.mute" })).clicked() {
            toggle_media_mute(app, ui);
        }
        if wide {
            let vol = range_bar(ui, volume_id, 64.0, if muted { 0.0 } else { cfg.media_volume }, true).tip(t("chat.player.volume"));
            set_media_volume(app, ui, &vol);
        }
        if keys > 2.0 {
            if key(ui, icons::EXTERNAL_LINK, t("chat.player.openVideo")).clicked() {
                app.store.player.pause();
                let _ = app.cmd_tx.send(Cmd::OpenVideo { url: url.to_string() });
            }
            if key(ui, icons::DOWNLOAD, t("settings.about.download")).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
        }
        if expanded {
            if key(ui, icons::MINIMIZE_2, t("chat.player.collapse")).clicked() {
                app.video_expanded = None;
            }
        } else if key(ui, icons::MAXIMIZE_2, t("chat.player.expand")).clicked() {
            app.video_expanded = Some((url.to_string(), a.clone()));
        }
    }
    // A click on the picture (not on the controls) plays and pauses.
    if resp.clicked() && !on_bar {
        toggle(app, url);
    }
}

/// A 28 px key of the control bar: a white glyph, lighter behind on hover.
fn key(ui: &mut Ui, icon: &str, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, crate::theme::cr(4), Color32::from_white_alpha(40));
    }
    if !icon.is_empty() {
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), Color32::WHITE);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip)
}

/// The card before the video plays: its name and size, the play mark (a
/// spinner while the file comes), and the download key.
fn placeholder(app: &mut DissonanceApp, ui: &mut Ui, rect: Rect, a: &Attachment, url: &str) {
    let p = theme::pal();
    let st = app.store.player.state().filter(|s| s.url == url);
    let loading = st.as_ref().is_some_and(|s| s.loading) || app.store.player.opening_video().is_some_and(|u| u == url) || super::skeleton_demo();
    let failed = st.as_ref().is_some_and(|s| s.failed);
    let resp = ui.interact(rect, ui.make_persistent_id(("chat_video_start", url)), Sense::click());
    if loading {
        // The file is coming: the card pulses (dark in any theme, like the card itself).
        super::skeleton_fill(ui, rect, 8, theme::dark_pal().surface);
    }
    let painter = ui.painter();
    // Name and size, as on the file card, in white over the dark box.
    let name = a.filename.clone().unwrap_or_else(|| "video".into());
    let galley = painter.layout_no_wrap(name, theme::strong_font(12.0), Color32::WHITE);
    let text_pos = rect.min + Vec2::new(12.0, 10.0);
    let clip = Rect::from_min_max(rect.min, egui::pos2(rect.right() - 44.0, rect.bottom()));
    painter.with_clip_rect(clip).galley(text_pos, galley, Color32::WHITE);
    if let Some(size) = a.size {
        painter.text(text_pos + Vec2::new(0.0, 17.0), Align2::LEFT_TOP, super::human_size(size), FontId::proportional(11.0), Color32::from_gray(0xB5));
    }
    painter.text(rect.left_bottom() + Vec2::new(12.0, -10.0), Align2::LEFT_BOTTOM, icons::FILE_VIDEO, FontId::proportional(16.0), Color32::from_gray(0xB5));
    // The play mark (web link cards: a 48 px dark circle); none while the file comes.
    let c = rect.center();
    if !loading {
        painter.circle_filled(c, 24.0, if resp.hovered() { p.accent } else { Color32::from_gray(0x2E) });
        play_mark(ui.painter(), c + Vec2::new(2.0, 0.0), 22.0, Color32::WHITE);
    }
    if failed {
        ui.painter().text(c + Vec2::new(0.0, 38.0), Align2::CENTER_TOP, t("chat.player.failed"), FontId::proportional(11.0), p.red);
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("chat.player.play"));
    // Download, top right (the file card's key).
    let dl = Rect::from_min_size(egui::pos2(rect.right() - 38.0, rect.top() + 6.0), Vec2::splat(30.0));
    let dl_resp = ui.interact(dl, ui.make_persistent_id(("video_download", url)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("settings.about.download"));
    if dl_resp.hovered() {
        ui.painter().rect_filled(dl, crate::theme::cr(4), Color32::from_white_alpha(30));
    }
    ui.painter().text(dl.center(), Align2::CENTER_CENTER, icons::DOWNLOAD, FontId::proportional(18.0), Color32::WHITE);
    if dl_resp.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
    } else if resp.clicked() && !loading {
        let chat = app.store.active_topic_key().unwrap_or_default();
        let _ = app.cmd_tx.send(Cmd::PlayVideo { url: url.to_string(), chat });
    }
}
