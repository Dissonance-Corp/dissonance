//! The overlay's interactive mode: the overlay opened for the mouse.
//!
//! The rest of the overlay never takes a click, so the game keeps the mouse. Pressing the
//! overlay's key during a call changes that for a while: a layer covers the screen in
//! use, takes the focus (the game lets go of the pointer when it loses it) and shows what
//! can be clicked without going back to the app:
//!
//! - the call's keys: microphone, sound, leaving the call;
//! - everyone in the call with their volume for me;
//! - a small text chat (`overlay_chat.rs`);
//! - the server's soundboard;
//! - the overlay's own pieces where they sit on the screen.
//!
//! All of it can be dragged elsewhere, and each card hidden.
//!
//! The key again, Esc or the "back" key closes it and hands the focus back to the game.
//! The layer can also be opened from Settings › Overlay, with no call, to arrange the
//! pieces.
//!
//! This file is what the layer draws; when it shows, where, and the focus are the
//! overlay's thread (`game_overlay::win`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use dissonance_core::config::{OverlayConfig, OverlayWho, PanelPiece};
use dissonance_core::models::Sound;
use dissonance_core::Cmd;
use egui::{Align, Color32, Context, FontId, Layout, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};

use crate::game_overlay::{self, Core, Host};
use crate::{overlay_chat, overlay_toasts};
use crate::i18n::t;
use crate::widgets::{self, Avatar, IconButton, Tone};
use crate::{icons, theme};

/// The window's title: how the overlay's thread finds it.
pub const TITLE: &str = "Dissonance overlay panel";

const CARD_H: f32 = 360.0;
const PEOPLE_W: f32 = 348.0;
const SOUNDS_W: f32 = 396.0;
const CHAT_W: f32 = 372.0;
const CHAT_H: f32 = 400.0;
/// The top of a card, held to drag it.
const HANDLE: f32 = 46.0;
const VOLUME_W: f32 = 150.0;
/// Sounds per row of the soundboard's card.
const COLUMNS: usize = 4;

/// The whole layer, in the overlay's panel window.
pub fn show(ctx: &Context, host: &Arc<Host>) {
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        host.close_panel();
    }
    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
        let screen = ui.max_rect();
        // A window still being made (or shrunk by the system): nothing fits.
        if screen.width() < 420.0 || screen.height() < 300.0 {
            return;
        }
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(140));
        let core = host.panel_core();
        let in_call = host.call_core().is_some();
        // The pieces first: the cards and the keys are drawn over them and get the
        // mouse where they overlap.
        call_piece(ui, host, screen);
        toast_piece(ui, host, screen);
        // The rest keeps to what the taskbar leaves, like the pieces.
        let area = host.panel_area(screen);
        hint(ui, area);
        let cards = host.effective().panel;
        let tall = |h: f32| h.min(area.height() - 2.0 * game_overlay::MARGIN).max(140.0);
        if !cards.sounds.hidden {
            let server = core.as_ref().filter(|_| in_call).and_then(|c| crate::views::soundboard::call_server_of(&c.store));
            // A call with a friend has no soundboard.
            if server.is_some() || !in_call {
                card(ui, host, PanelPiece::Sounds, area, Vec2::new(SOUNDS_W, tall(CARD_H)), |ui| match (&core, &server) {
                    (Some(core), Some(server)) => sounds(ui, core, server),
                    _ => placeholder(ui, t("sound.title")),
                });
            }
        }
        if !cards.people.hidden {
            card(ui, host, PanelPiece::People, area, Vec2::new(PEOPLE_W, tall(CARD_H)), |ui| match &core {
                Some(core) if in_call => people(ui, core),
                _ => placeholder(ui, t("overlay.panel.people")),
            });
        }
        if !cards.chat.hidden {
            card(ui, host, PanelPiece::Chat, area, Vec2::new(CHAT_W, tall(CHAT_H)), |ui| overlay_chat::show(ui, host, core.as_ref()));
        }
        dock(ui, host, area, core.as_ref().filter(|_| in_call));
    });
}

/// A piece of the overlay at its place on the screen, held by the mouse: the frame that
/// says "this can be dragged" and the dragging itself ([`dragged`]). Returns where the
/// piece is now, for its own drawing.
fn piece(ui: &mut Ui, host: &Arc<Host>, id: &str, area: Rect, size: Vec2, spot: (f32, f32), put: impl Fn(&mut OverlayConfig, (f32, f32))) -> Rect {
    let p = theme::pal();
    let at = game_overlay::place_in(area, size, spot, game_overlay::MARGIN);
    let id = ui.id().with(("overlay_piece", id));
    let resp = ui.interact(Rect::from_min_size(at, size).expand(6.0), id, Sense::drag());
    let spot = dragged(ui, host, &resp, area, size, spot, put);
    let rect = Rect::from_min_size(game_overlay::place_in(area, size, spot, game_overlay::MARGIN), size);
    let held = resp.hovered() || resp.dragged();
    let frame = rect.expand(6.0);
    ui.painter().rect_filled(frame, theme::cr(10), p.accent.gamma_multiply(if held { 0.16 } else { 0.07 }));
    ui.painter().rect_stroke(frame, theme::cr(10), Stroke::new(1.0_f32, p.accent.gamma_multiply(if held { 0.95 } else { 0.5 })), StrokeKind::Inside);
    rect
}

/// The dragging of something at `spot` in `area`, held by `resp`: returns where it is now.
/// It snaps to the edges and the middle; `put` writes the new place into the settings, which
/// are saved when it is let go.
fn dragged(ui: &Ui, host: &Arc<Host>, resp: &egui::Response, area: Rect, size: Vec2, spot: (f32, f32), put: impl Fn(&mut OverlayConfig, (f32, f32))) -> (f32, f32) {
    let at = game_overlay::place_in(area, size, spot, game_overlay::MARGIN);
    // Where the mouse has taken it, before snapping: kept apart, or a snap would hold it.
    let raw = resp.id.with("raw");
    if resp.drag_started() {
        ui.data_mut(|d| d.insert_temp(raw, at));
    }
    let mut spot = spot;
    if resp.dragged() {
        let to = ui.data(|d| d.get_temp(raw)).unwrap_or(at) + resp.drag_delta();
        ui.data_mut(|d| d.insert_temp(raw, to));
        spot = game_overlay::snap(game_overlay::spot_at(area, size, to, game_overlay::MARGIN), area, size, game_overlay::MARGIN);
        // Into the saved settings (a demo's own changes are not for saving).
        let before = host.config();
        let mut saved = before;
        put(&mut saved, spot);
        if saved != before {
            host.set_config(saved);
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    if resp.drag_stopped() {
        let saved = host.config();
        dissonance_core::config::update(|c| c.overlay = saved);
    }
    spot
}

/// The call, where it sits on the screen, to be dragged elsewhere.
fn call_piece(ui: &mut Ui, host: &Arc<Host>, screen: Rect) {
    let cfg = host.effective();
    if !cfg.enabled {
        return;
    }
    // Everyone, even when only who speaks is shown: there has to be something to hold.
    let look = OverlayConfig { who: OverlayWho::Everyone, opacity: 1.0, ..cfg };
    let scene = host.scene_now(&look).filter(|s| !s.rows.is_empty()).unwrap_or_else(|| game_overlay::sample(None, OverlayWho::Everyone, false));
    let area = host.panel_area(screen);
    let rect = piece(ui, host, "call", area, game_overlay::content_size(&cfg, &scene), cfg.spot(), |c, spot| c.at = Some(spot));
    // The rows line up on the side it is on now, also while it is being dragged across.
    let look = OverlayConfig { at: host.effective().at, ..look };
    game_overlay::paint(ui, rect, &look, &scene);
}

/// The notices, where they show: two made-up ones to hold them by.
fn toast_piece(ui: &mut Ui, host: &Arc<Host>, screen: Rect) {
    let cfg = host.effective();
    if !cfg.toasts.enabled {
        return;
    }
    let toasts = [(overlay_toasts::sample(0), 1.0), (overlay_toasts::sample(1), 1.0)];
    let only: Vec<overlay_toasts::Toast> = toasts.iter().map(|(toast, _)| toast.clone()).collect();
    let area = host.panel_area(screen);
    let rect = piece(ui, host, "toasts", area, overlay_toasts::content_size(&cfg, &only), cfg.toasts.spot(), |c, spot| c.toasts.at = Some(spot));
    overlay_toasts::paint(ui, rect, &OverlayConfig { opacity: 1.0, ..cfg }, &toasts);
}

/// What the layer is and how to leave it, at the bottom.
fn hint(ui: &Ui, screen: Rect) {
    let p = theme::pal();
    let g = ui.painter().layout_no_wrap(t("overlay.panel.hint").to_string(), FontId::proportional(13.0), p.text_muted);
    let r = Rect::from_center_size(egui::pos2(screen.center().x, screen.bottom() - 40.0), g.size() + Vec2::new(32.0, 16.0));
    ui.painter().rect_filled(r, theme::cr(10), p.rail_bg.gamma_multiply(0.94));
    ui.painter().galley(r.center() - g.size() / 2.0, g, p.text_muted);
}

/// The app's popup look, for a card and the keys. Clicks on it stay on it.
fn surface(ui: &mut Ui, rect: Rect, held: bool) {
    let p = theme::pal();
    ui.painter().add(egui::Shadow { offset: [0, 16], blur: 48, spread: 0, color: Color32::from_black_alpha(140) }.as_shape(rect, theme::cr(16)));
    ui.painter().rect_filled(rect, theme::cr(16), p.rail_bg);
    ui.painter().rect_stroke(rect, theme::cr(16), Stroke::new(1.0_f32, if held { p.accent } else { p.border }), StrokeKind::Inside);
}

/// Dots that say "held here".
fn grip(ui: &Ui, center: egui::Pos2, color: Color32) {
    for x in [-3.0, 3.0] {
        for y in [-6.0, 0.0, 6.0] {
            ui.painter().circle_filled(center + Vec2::new(x, y), 1.4, color);
        }
    }
}

/// A card of the layer, dragged by its top.
fn card(ui: &mut Ui, host: &Arc<Host>, which: PanelPiece, area: Rect, size: Vec2, add: impl FnOnce(&mut Ui)) {
    let p = theme::pal();
    let spot = host.effective().panel.spot(which);
    let at = game_overlay::place_in(area, size, spot, game_overlay::MARGIN);
    let id = ui.id().with(("overlay_card", which));
    // Under everything on the card, so a click beside its keys stays on it.
    ui.interact(Rect::from_min_size(at, size), id.with("sink"), Sense::click_and_drag());
    let handle = ui.interact(Rect::from_min_size(at, Vec2::new(size.x, HANDLE)), id, Sense::drag());
    let spot = dragged(ui, host, &handle, area, size, spot, |c, spot| c.panel.card_mut(which).at = Some(spot));
    let rect = Rect::from_min_size(game_overlay::place_in(area, size, spot, game_overlay::MARGIN), size);
    surface(ui, rect, handle.dragged());
    grip(ui, egui::pos2(rect.right() - 24.0, rect.top() + 27.0), if handle.hovered() || handle.dragged() { p.text } else { p.text_faint });
    let mut inner = ui.new_child(UiBuilder::new().id_salt(("overlay_card_in", which)).max_rect(rect.shrink(16.0)).layout(Layout::top_down(Align::Min)));
    inner.shrink_clip_rect(rect.shrink(6.0));
    add(&mut inner);
}

/// A card with nothing to show yet: it can still be put in its place.
fn placeholder(ui: &mut Ui, name: &str) {
    let p = theme::pal();
    ui.label(RichText::new(name).font(theme::strong_font(14.0)).color(p.text));
    ui.add_space(10.0);
    ui.label(RichText::new(t("overlay.panel.inCall")).size(13.0).color(p.text_muted));
}

/// Where the call is: its channel and server, or the person.
fn call_name(core: &Core) -> Option<String> {
    let channel = core.store.voice_session()?.channel_id;
    if let Some(id) = dissonance_core::dm_call::conversation_of(&channel) {
        return core.store.dms().into_iter().find(|c| c.id == id).map(|c| c.recipient.display_name.clone());
    }
    let server = core.store.server_detail(&core.store.server_of_channel(&channel)?)?;
    let room = server.channels.iter().find(|c| c.id == channel)?;
    Some(format!("{}  ·  {}", room.name, server.name))
}

/// The call's keys, which cards show, and the way back. Dragged by anything that isn't a key.
fn dock(ui: &mut Ui, host: &Arc<Host>, area: Rect, core: Option<&Core>) {
    let p = theme::pal();
    let call = core.and_then(|c| c.store.voice_session().map(|s| (c, s)));
    let (key, gap, pad, bar, hold) = (44.0, 8.0, 10.0, 17.0, 14.0);
    let groups: &[usize] = if call.is_some() { &[3, 3, 2] } else { &[3, 2] };
    let keys = groups.iter().sum::<usize>() as f32;
    let bars = (groups.len() - 1) as f32;
    let label = call.as_ref().and_then(|(c, _)| call_name(c));
    let foot = if label.is_some() { 22.0 } else { 0.0 };
    let w = hold + gap + keys * key + (keys - 1.0 + bars) * gap + bars * (bar - gap) + 2.0 * pad;
    let size = Vec2::new(w, key + 2.0 * pad + foot);
    let spot = host.effective().panel.spot(PanelPiece::Keys);
    let at = game_overlay::place_in(area, size, spot, game_overlay::MARGIN);
    let handle = ui.interact(Rect::from_min_size(at, size), ui.id().with("overlay_dock"), Sense::click_and_drag());
    let spot = dragged(ui, host, &handle, area, size, spot, |c, spot| c.panel.keys.at = Some(spot));
    let rect = Rect::from_min_size(game_overlay::place_in(area, size, spot, game_overlay::MARGIN), size);
    surface(ui, rect, handle.dragged());
    let strip = Rect::from_min_size(rect.min + Vec2::splat(pad), Vec2::new(rect.width() - 2.0 * pad, key));
    let mut row = ui.new_child(UiBuilder::new().id_salt("overlay_dock_keys").max_rect(strip).layout(Layout::left_to_right(Align::Center)));
    row.spacing_mut().item_spacing.x = gap;
    let (held, _) = row.allocate_exact_size(Vec2::new(hold, key), Sense::hover());
    grip(&row, held.center(), if handle.hovered() || handle.dragged() { p.text } else { p.text_faint });
    let line = |row: &mut Ui| {
        let (line, _) = row.allocate_exact_size(Vec2::new(bar - gap, 28.0), Sense::hover());
        row.painter().vline(line.center().x, line.y_range(), Stroke::new(1.0_f32, p.border));
    };
    if let Some((core, s)) = &call {
        if s.can_speak {
            let (icon, tone, tip) = if s.muted { (icons::MIC_OFF, Tone::Danger, t("userbar.unmute")) } else { (icons::MIC, Tone::Normal, t("userbar.mute")) };
            if row.add(IconButton::new(icon, tip).key().tone(tone)).clicked() {
                let _ = core.cmd_tx.send(Cmd::VoiceMute { muted: !s.muted });
            }
        } else {
            row.add_enabled(false, IconButton::new(icons::MIC_OFF, t("call.listenOnly")).key());
        }
        let (icon, tone, tip) =
            if s.deafened { (icons::HEADPHONE_OFF, Tone::Danger, t("userbar.undeafen")) } else { (icons::HEADPHONES, Tone::Normal, t("userbar.deafen")) };
        if row.add(IconButton::new(icon, tip).key().tone(tone)).clicked() {
            let _ = core.cmd_tx.send(Cmd::VoiceDeafen { deafened: !s.deafened });
        }
        if row.add(IconButton::new(icons::PHONE_OFF, t("sidebar.disconnect")).key().tone(Tone::Danger)).clicked() {
            let _ = core.cmd_tx.send(Cmd::VoiceLeave);
            host.close_panel();
        }
        line(&mut row);
    }
    // Which cards show.
    let shown = host.effective().panel;
    for (which, icon, name) in [
        (PanelPiece::People, icons::USERS, t("overlay.panel.people")),
        (PanelPiece::Chat, icons::MESSAGE_SQUARE, t("overlay.chat.title")),
        (PanelPiece::Sounds, icons::MUSIC, t("sound.title")),
    ] {
        let hidden = shown.card(which).hidden;
        if row.add(IconButton::new(icon, name).key().tone(if hidden { Tone::Normal } else { Tone::Active })).clicked() {
            change(host, |c| c.panel.card_mut(which).hidden = !hidden);
        }
    }
    line(&mut row);
    if row.add(IconButton::new(icons::ROTATE_CCW, t("overlay.panel.reset")).key()).clicked() {
        change(host, |c| c.panel.reset());
    }
    if row.add(IconButton::new(icons::X, t("overlay.panel.back")).key()).clicked() {
        host.close_panel();
    }
    if let Some(label) = label {
        let y = strip.bottom() + pad / 2.0 + foot / 2.0;
        let g = widgets::elided(ui, &label, FontId::proportional(12.0), p.text_muted, strip.width() - 40.0);
        let left = rect.center().x - (g.size().x + 14.0) / 2.0;
        ui.painter().circle_filled(egui::pos2(left + 4.0, y), 4.0, p.green);
        ui.painter().galley(egui::pos2(left + 14.0, y - g.size().y / 2.0), g, p.text_muted);
    }
}

/// Changes the overlay's settings and saves them.
fn change(host: &Arc<Host>, f: impl FnOnce(&mut OverlayConfig)) {
    let mut cfg = host.config();
    f(&mut cfg);
    host.set_config(cfg);
    let saved = host.config();
    dissonance_core::config::update(|c| c.overlay = saved);
}

/// A card's title with a count beside it.
fn title(ui: &mut Ui, text: &str, count: usize) {
    let p = theme::pal();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(RichText::new(text).font(theme::strong_font(14.0)).color(p.text));
        ui.label(RichText::new(count.to_string()).size(12.0).color(p.text_faint));
    });
    ui.add_space(10.0);
}

/// Everyone in the call: photo (ringed while speaking), name, and their volume for me.
fn people(ui: &mut Ui, core: &Core) {
    let p = theme::pal();
    let me = core.store.me().map(|m| m.id).unwrap_or_default();
    let seats = core.store.voice_members();
    let speaking = core.store.voice_speaking();
    let base = core.store.base_url();
    title(ui, t("overlay.panel.people"), seats.len());
    ScrollArea::vertical().id_salt("overlay_people").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        for seat in &seats {
            let mine = seat.user_id == me;
            let talks = speaking.contains(&seat.user_id) && !seat.muted && !seat.deafened;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (photo, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                let url = core.store.presence_entry(&seat.user_id).and_then(|e| e.avatar_url).filter(|u| !u.is_empty()).map(|u| widgets::resolve_url(base.as_deref(), &u));
                Avatar::new(&seat.display_name, &seat.user_id, 28.0).url(url).sound(talks).playing(talks).paint_at(ui, Rect::from_center_size(photo.center(), Vec2::splat(28.0)));
                // The name takes what the volume leaves; the marks sit at its end.
                let room = (ui.available_width() - if mine { 0.0 } else { VOLUME_W + 8.0 }).max(40.0);
                let (r, _) = ui.allocate_exact_size(Vec2::new(room, 32.0), Sense::hover());
                let mut right = r.right();
                for (on, icon, color) in [(seat.deafened, icons::HEADPHONE_OFF, p.red), (seat.muted, icons::MIC_OFF, p.text_faint)] {
                    if on {
                        ui.painter().text(egui::pos2(right, r.center().y), egui::Align2::RIGHT_CENTER, icon, FontId::proportional(14.0), color);
                        right -= 20.0;
                    }
                }
                if mine {
                    let tag = ui.painter().layout_no_wrap(t("call.youTag").to_string(), FontId::proportional(11.0), p.text_faint);
                    right -= tag.size().x;
                    ui.painter().galley(egui::pos2(right, r.center().y - tag.size().y / 2.0), tag, p.text_faint);
                    right -= 8.0;
                }
                let (color, font) = if talks { (p.text, theme::strong_font(13.0)) } else { (p.text_normal, FontId::proportional(13.0)) };
                let name = widgets::elided(ui, &seat.display_name, font, color, (right - r.left() - 4.0).max(10.0));
                ui.painter().galley(egui::pos2(r.left(), r.center().y - name.size().y / 2.0), name, color);
                if !mine {
                    volume(ui, core, &seat.user_id);
                }
            });
        }
    });
}

/// Someone's voice volume for me (0–200 %): heard at once, saved when let go. The same
/// as the pill of their menu in the app (`person_menu::user_volume_pill`).
fn volume(ui: &mut Ui, core: &Core, user_id: &str) {
    let mut cfg = core.store.audio_config();
    let mut pct = cfg.user_volumes.get(user_id).copied().unwrap_or(1.0) * 100.0;
    let resp = widgets::volume_pill_with(ui, ("overlay_volume", user_id), &mut pct, 200.0, VOLUME_W, widgets::PillIcon::Voice);
    if resp.changed() {
        let v = pct / 100.0;
        if (v - 1.0).abs() < 0.005 {
            cfg.user_volumes.remove(user_id);
        } else {
            cfg.user_volumes.insert(user_id.to_string(), v);
        }
        core.store.set_audio_config(cfg.clone());
        if !resp.dragged() {
            let _ = core.cmd_tx.send(Cmd::SetAudioConfig { config: cfg.clone() });
        }
    }
    if resp.drag_stopped() {
        let _ = core.cmd_tx.send(Cmd::SetAudioConfig { config: cfg });
    }
}

/// The server's soundboard: a click plays to the call, at the soundboard's pace.
fn sounds(ui: &mut Ui, core: &Core, server_id: &str) {
    let p = theme::pal();
    let loaded = core.store.sounds(server_id);
    if loaded.is_none() {
        // Not here yet: asked for, and again now and then while the layer is open.
        let asked = egui::Id::new(("overlay_sounds_asked", server_id));
        if ui.data(|d| d.get_temp::<Instant>(asked)).is_none_or(|at| at.elapsed() > Duration::from_secs(10)) {
            ui.data_mut(|d| d.insert_temp(asked, Instant::now()));
            let _ = core.cmd_tx.send(Cmd::LoadSounds { server_id: server_id.to_string() });
        }
    }
    let (mut list, _) = loaded.unwrap_or_default();
    // By name, like the wheel: the server's own order moves with every play.
    list.sort_by_key(|s| (s.name.to_lowercase(), s.id.clone()));
    title(ui, t("sound.title"), list.len());
    if list.is_empty() {
        ui.label(RichText::new(t("overlay.panel.noSounds")).size(13.0).color(p.text_muted));
        return;
    }
    let gap = 8.0;
    ScrollArea::vertical().id_salt("overlay_sounds").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        let side = ((ui.available_width() - gap * (COLUMNS as f32 - 1.0)) / COLUMNS as f32).floor();
        for row in list.chunks(COLUMNS) {
            ui.horizontal(|ui| {
                for s in row {
                    pad(ui, core, server_id, s, side);
                }
            });
        }
    });
}

/// One sound: emoji over name, a bar along the bottom while it plays.
fn pad(ui: &mut Ui, core: &Core, server_id: &str, s: &Sound, side: f32) {
    let p = theme::pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    let hovered = resp.hovered();
    let rect = if resp.is_pointer_button_down_on() { rect.shrink(2.0) } else { rect };
    ui.painter().rect_filled(rect, theme::cr(12), if hovered { p.input_bg } else { p.surface });
    let edge = if hovered { p.accent } else { p.border.gamma_multiply(0.6) };
    ui.painter().rect_stroke(rect, theme::cr(12), Stroke::new(1.0_f32, edge), StrokeKind::Inside);
    let emoji_c = egui::pos2(rect.center().x, rect.center().y - 9.0);
    match s.emoji.as_deref().map(str::trim).filter(|e| crate::emoji::image_for(e).is_some()) {
        Some(e) => crate::views::emoji_picker::paint(ui, Rect::from_center_size(emoji_c, Vec2::splat(26.0)), e),
        None => crate::views::soundboard::paint_icon(ui, emoji_c, 24.0, p.text_muted, false, resp.id),
    }
    let name = widgets::elided(ui, &s.name, theme::strong_font(11.0), p.text_normal, rect.width() - 8.0);
    ui.painter().galley(egui::pos2(rect.center().x - name.size().x / 2.0, rect.center().y + 8.0), name, p.text_normal);
    if let Some(done) = core.store.sound_progress(&s.id) {
        let bar = Rect::from_min_size(egui::pos2(rect.left(), rect.bottom() - 3.0), Vec2::new(rect.width() * done.clamp(0.0, 1.0), 3.0));
        ui.painter().rect_filled(bar, theme::cr(1), p.accent);
    }
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        let fired = egui::Id::new("overlay_sound_fired");
        if ui.data(|d| d.get_temp::<Instant>(fired)).is_some_and(|at| at.elapsed() < crate::views::soundboard::COOLDOWN) {
            return;
        }
        ui.data_mut(|d| d.insert_temp(fired, Instant::now()));
        let _ = core.cmd_tx.send(Cmd::PlaySound { server_id: server_id.to_string(), sound_id: s.id.clone() });
    }
}
