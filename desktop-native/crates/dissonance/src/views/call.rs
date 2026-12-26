//! The joined call: stage (participant tiles, cameras, screen shares),
//! controls, in-call chat and file drops, per-user volume, E2EE dialog.

use crate::widgets::Tip as _;
use crate::app::{DissonanceApp, DrawTool};
use dissonance_core::models::{DrawPoint, Stroke as DrawStroke, FADE_OUT_MS};
use crate::widgets::{self, Avatar, Btn, IconButton, Kind, Tone};
use crate::i18n::{t, tf};
use crate::{icons, theme};
use dissonance_core::media::{ShareKind, ShareSource, TileKind, VideoTile};
use dissonance_core::store::{SeatCrypto, ShareState, VoiceLink, VoiceSeat};
use dissonance_core::cast::CastLink;
use dissonance_core::Cmd;
use egui::{
    Align, Align2, Color32, Context, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};

pub fn stage(app: &mut DissonanceApp, ui: &mut Ui) {
    let Some(session) = app.store.voice_session() else { return };
    let p = theme::pal();
    let title = app.store.channel_title(&session.channel_id).unwrap_or_else(|| t("call.voiceChannel").into());
    // Something on the big stage: its controls float over it (web
    // `stageOverlay`) instead of the bar.
    let spotlight = app.focused_tile.is_some();
    if !spotlight {
        app.stage_fullscreen = false;
    }
    if app.stage_fullscreen && app.draw_tool == DrawTool::Off && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.stage_fullscreen = false;
    }

    if !app.stage_fullscreen {
    egui::TopBottomPanel::top("call_header")
        .exact_height(48.0)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(p.column).inner_margin(Margin::symmetric(20, 0)))
        .show_inside(ui, |ui| {
            // Full width: max_rect stops at the frame's margin.
            let r = ui.max_rect().expand2(Vec2::new(20.0, 0.0));
            ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0_f32, p.line));
            ui.horizontal_centered(|ui| {
                let (bars, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                super::sidebar::paint_voice_bars(ui, bars, p.green);
                ui.add_space(2.0);
                super::markdown::line(ui, title.trim_start_matches(['#', ' ']), theme::strong_font(15.0), p.text, (ui.available_width() - 160.0).max(40.0)).show(ui, p.text);
                // A call with a friend: "Calling…" or its clock instead of the room's size.
                let friend_call = dissonance_core::dm_call::conversation_of(&session.channel_id).map(str::to_string);
                if let Some(conversation_id) = &friend_call {
                    if let Some((text, color)) = super::dm_call::stage_status(app, conversation_id) {
                        ui.add_space(4.0);
                        ui.label(RichText::new(text).font(theme::strong_font(12.0)).color(color));
                        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
                    }
                }
                let people = app.store.voice_seats(&session.channel_id).len().max(app.store.voice_members().len());
                if people > 0 && friend_call.is_none() {
                    let since = app.store.voice_room_since(&session.channel_id);
                    let at = ui.cursor().left_center() + Vec2::new(0.0, ui.available_height() / 2.0);
                    let chip = super::sidebar::room_chip(ui, egui::pos2(at.x, ui.max_rect().center().y), Align2::LEFT_CENTER, since, people);
                    ui.allocate_exact_size(Vec2::new(chip.width(), 20.0), Sense::hover());
                }
                let state = match session.link {
                    _ if session.connecting => Some((t("call.connecting"), p.text_faint)),
                    VoiceLink::Reconnecting => Some((t("call.reconnecting"), p.yellow)),
                    VoiceLink::Rejoining { .. } => Some((t("call.rejoining"), p.yellow)),
                    _ => None,
                };
                if let Some((text, color)) = state {
                    ui.label(RichText::new(text).font(theme::strong_font(12.0)).color(color));
                }
                if session.encrypted {
                    let hint = if dissonance_core::dm_call::conversation_of(&session.channel_id).is_some() { "call.e2eeConversationHint" } else { "call.e2eeHint" };
                    pill(ui, &format!("{} {}", icons::LOCK, t("call.e2ee")), p.surface, p.green).tip(t(hint));
                }
                lives_selector(app, ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // The control bar is hidden while connecting; this is the
                    // only way out of a join that hangs.
                    if session.connecting
                        && ui.add(IconButton::new(icons::PHONE_OFF, t("common.cancel")).size(32.0, 18.0).tone(Tone::Danger)).clicked()
                    {
                        let _ = app.cmd_tx.send(Cmd::VoiceLeave);
                    }
                    // The connection's quality where the web shows the ping.
                    let me = app.store.me().map(|m| m.id).unwrap_or_default();
                    let mine = app.store.voice_members().into_iter().find(|s| s.user_id == me);
                    if let Some((icon, color, tip)) = mine.and_then(|s| widgets::quality_icon(s.quality)) {
                        ui.label(RichText::new(icon).size(16.0).color(color)).tip(tip);
                    }
                    let unread = app.store.call_chat_unread();
                    let tone = if app.call_chat_open { Tone::Active } else { Tone::Normal };
                    let r = ui.add(IconButton::new(icons::MESSAGE_SQUARE, t("call.chat")).size(32.0, 18.0).tone(tone));
                    if unread > 0 && !app.call_chat_open {
                        widgets::paint_badge(ui, r.rect.right_top() + Vec2::new(2.0, 2.0), unread as u64, Align2::CENTER_CENTER);
                    }
                    if r.clicked() {
                        app.call_chat_open = !app.call_chat_open;
                    }
                });
            });
        });
    }

    if !session.connecting && !spotlight {
        egui::TopBottomPanel::bottom("call_controls")
            .exact_height(74.0)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(p.column))
            .show_inside(ui, |ui| {
                let r = ui.max_rect();
                ui.painter().hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0_f32, p.line));
                controls(app, ui, &session);
            });
    }

    if app.call_chat_open && !app.stage_fullscreen {
        egui::SidePanel::right("call_chat")
            .exact_width(320.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(p.panel_bg).inner_margin(Margin::same(12)))
            .show_inside(ui, |ui| call_chat(app, ui));
    }

    let stage_frame = if spotlight { Frame::NONE.fill(Color32::BLACK) } else { Frame::NONE.inner_margin(Margin::same(16)) };
    egui::CentralPanel::default()
        .frame(stage_frame)
        .show_inside(ui, |ui| {
            if let VoiceLink::Rejoining { attempt } = session.link {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() / 3.0);
                    ui.spinner();
                    ui.label(RichText::new(t("call.connectionLost")).font(theme::strong_font(18.0)));
                    ui.label(theme::muted(tf("call.rejoiningAttempt", &[("n", &attempt.to_string())])));
                    ui.add_space(8.0);
                    if ui.add(Btn::secondary(t("call.stopTrying")).small()).clicked() {
                        let _ = app.cmd_tx.send(Cmd::VoiceLeave);
                    }
                });
                return;
            }
            tiles(app, ui, &session);
        });
}

/// Painted at a fixed height: the header row stretches framed children to
/// its full 48 px.
/// "LIVES" and one key per live on screen (web header selector): shown
/// when several people share, or when the only live isn't the one on the
/// stage (a camera has the focus), to put a live there. The single live's
/// name is drawn over the picture instead (the stage's name chip).
fn lives_selector(app: &mut DissonanceApp, ui: &mut Ui) {
    let lives: Vec<(String, String)> = app
        .store
        .video
        .tiles()
        .into_iter()
        .filter(|t| t.kind == TileKind::Screen)
        .map(|t| (t.id, t.display_name))
        .collect();
    let focused = app.focused_tile.clone();
    let on_stage = |id: &str| focused.as_deref() == Some(id) && !app.stage_grid;
    if lives.is_empty() || (lives.len() == 1 && on_stage(&lives[0].0)) {
        return;
    }
    let p = theme::pal();
    let faint = theme::text_faint();
    let label = ui.fonts(|f| f.layout_no_wrap(t("call.livesLabel").to_uppercase(), theme::strong_font(10.0), faint));
    let font = theme::strong_font(12.0);
    let focus_tag = ui.fonts(|f| f.layout_no_wrap(t("call.focusTag").to_string(), FontId::proportional(10.0), Color32::WHITE));
    // Each key: Tv 11 + 4 + name (≤ 90) + (4 + "focus") + 8 + 8.
    let keys: Vec<(String, String, std::sync::Arc<egui::Galley>, bool, f32)> = lives
        .into_iter()
        .map(|(id, name)| {
            let selected = on_stage(&id);
            let g = widgets::elided(ui, &name, font.clone(), Color32::WHITE, 90.0);
            let w = 8.0 + 11.0 + 4.0 + g.size().x + if selected { 4.0 + focus_tag.size().x } else { 0.0 } + 8.0;
            (id, name, g, selected, w)
        })
        .collect();
    let width = 2.0 + 6.0 + label.size().x + 6.0 + keys.iter().map(|k| k.4 + 4.0).sum::<f32>() - 4.0 + 2.0;
    ui.add_space(8.0);
    let (bx, _) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::hover());
    ui.painter().rect(bx, crate::theme::cr(8), p.rail_bg, Stroke::new(1.0_f32, p.surface), StrokeKind::Inside);
    ui.painter().galley(egui::pos2(bx.left() + 8.0, bx.center().y - label.size().y / 2.0), label.clone(), faint);
    let mut x = bx.left() + 8.0 + label.size().x + 6.0;
    for (id, name, g, selected, w) in keys {
        let r = Rect::from_min_size(egui::pos2(x, bx.top() + 3.0), Vec2::new(w, 20.0));
        x += w + 4.0;
        let resp = ui
            .interact(r, ui.id().with(("live_key", &id)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .tip(tf("call.focusOn", &[("name", &name)]));
        let (bg, fg) = if selected {
            (Some(p.accent), crate::theme::pal().accent_text)
        } else if resp.hovered() {
            (Some(p.surface), p.text)
        } else {
            (None, faint)
        };
        if let Some(bg) = bg {
            ui.painter().rect_filled(r, crate::theme::cr(4), bg);
        }
        let tv = if selected { crate::theme::pal().red } else { fg };
        ui.painter().text(egui::pos2(r.left() + 8.0 + 5.5, r.center().y), Align2::CENTER_CENTER, icons::TV, FontId::proportional(11.0), tv);
        let gx = r.left() + 8.0 + 11.0 + 4.0;
        ui.painter().galley_with_override_text_color(egui::pos2(gx, r.center().y - g.size().y / 2.0), g.clone(), fg);
        if selected {
            ui.painter().galley_with_override_text_color(egui::pos2(gx + g.size().x + 4.0, r.center().y - focus_tag.size().y / 2.0), focus_tag.clone(), Color32::WHITE.gamma_multiply(0.8));
        }
        if resp.clicked() {
            app.focused_tile = Some(id);
            app.stage_grid = false;
        }
    }
}

fn pill(ui: &mut Ui, text: &str, bg: Color32, fg: Color32) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), theme::strong_font(11.0), fg);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + 16.0, 20.0), Sense::hover());
    ui.painter().rect_filled(rect, crate::theme::cr(10), bg);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    resp
}

// ---------------------------------------------------------------------------
// Tiles
// ---------------------------------------------------------------------------

enum Tile<'a> {
    Person { seat: VoiceSeat, camera: Option<&'a VideoTile> },
    Screen(&'a VideoTile),
    /// Someone's live I'm not receiving (not watched, or its picture is on
    /// the way): web `LiveGridTile`.
    Live { seat: VoiceSeat, watching: bool },
}

impl Tile<'_> {
    fn id(&self) -> String {
        match self {
            Tile::Person { seat, .. } => format!("person:{}", seat.user_id),
            Tile::Screen(t) => t.id.clone(),
            Tile::Live { seat, .. } => format!("live:{}", seat.user_id),
        }
    }
}

fn tiles(app: &mut DissonanceApp, ui: &mut Ui, session: &dissonance_core::store::VoiceSession) {
    let video = app.store.video.tiles();
    sync_video_textures(app, ui.ctx(), &video);
    // Someone else's video moves at 30 frames a second, the window in front or not (it
    // may be watched on another screen); my own camera or share, only a preview, slows
    // down behind a game.
    if video.iter().any(|t| !t.local) {
        crate::widgets::repaint_in(ui.ctx(), std::time::Duration::from_millis(33));
    } else if !video.is_empty() {
        crate::widgets::repaint_ambient(ui.ctx(), std::time::Duration::from_millis(33));
    }
    let members = app.store.voice_members();
    let speaking = app.store.voice_speaking();

    let mut all: Vec<Tile> = Vec::new();
    for t in video.iter().filter(|t| t.kind == TileKind::Screen) {
        all.push(Tile::Screen(t));
    }
    // Lives come in only when watched (web): the others are a card with "Watch".
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    for seat in members.iter().filter(|s| s.screen_share && s.user_id != me) {
        if !video.iter().any(|t| t.kind == TileKind::Screen && t.user_id == seat.user_id) {
            all.push(Tile::Live { seat: seat.clone(), watching: app.store.watching(&seat.user_id) });
        }
    }
    for seat in members {
        let camera = video.iter().find(|t| t.kind == TileKind::Camera && t.user_id == seat.user_id);
        all.push(Tile::Person { seat, camera });
    }
    if all.is_empty() {
        ui.centered_and_justified(|ui| ui.spinner());
        return;
    }

    // Focus: clicked tile, else a remote screen share takes the stage
    // (unless the grid was chosen; a new live takes it back, like the web).
    let lives = all.iter().filter(|t| matches!(t, Tile::Screen(v) if !v.local)).count();
    if lives > app.stage_lives {
        app.stage_grid = false;
    }
    app.stage_lives = lives;
    // A live asked for takes the stage once it comes in; dropped when they stop sharing.
    if let Some(uid) = app.focus_live.clone() {
        if let Some(t) = all.iter().find(|t| matches!(t, Tile::Screen(v) if v.user_id == uid)) {
            app.focused_tile = Some(t.id());
            app.stage_grid = false;
            app.focus_live = None;
        } else if !all.iter().any(|t| matches!(t, Tile::Live { seat, .. } if seat.user_id == uid)) {
            app.focus_live = None;
        }
    }
    if let Some(f) = &app.focused_tile {
        if !all.iter().any(|t| &t.id() == f) {
            app.focused_tile = None;
        }
    }
    if app.focused_tile.is_none() && !app.stage_grid {
        // A live on the TV keeps the stage (its notice says where it went).
        let cast = app.store.cast();
        let on_tv = cast.casting_sharer();
        app.focused_tile = all.iter().find_map(|t| match t {
            Tile::Screen(v) if !v.local => Some(t.id()),
            _ => None,
        });
        if app.focused_tile.is_none() {
            app.focused_tile = all.iter().find_map(|t| match t {
                Tile::Live { seat, .. } if on_tv == Some(seat.user_id.as_str()) => Some(t.id()),
                _ => None,
            });
        }
    }
    // Alone there's no stage to give.
    if all.len() <= 1 {
        app.focused_tile = None;
    }
    // The live on the stage keeps its last seconds for "Clipar" (`replay`).
    let stage_live = app.focused_tile.as_ref().and_then(|f| all.iter().find(|t| &t.id() == f)).and_then(|t| match t {
        Tile::Screen(v) if !v.local => Some(v.user_id.clone()),
        _ => None,
    });
    dissonance_core::replay::show(stage_live.as_deref());
    // Watching two or more lives, only the one on the stage is heard; with none on the
    // stage (the grid, a camera in focus) the one heard last keeps playing.
    dissonance_core::audio::focus_live(stage_live.as_deref());

    let mut clicked = None;
    let avail = ui.available_rect_before_wrap();
    // Read once: a click on "others" this frame must not lay out (and click) twice.
    let others = app.stage_others;
    match app.focused_tile.clone() {
        Some(focus) if !others => {
            // Exclusive (web default): the picture alone, edge to edge.
            if let Some(t) = all.iter().find(|t| t.id() == focus) {
                if draw_tile(app, ui, t, avail, &speaking, true) {
                    clicked = Some(t.id());
                }
                stage_overlay(app, ui, avail, t, session);
            }
        }
        Some(focus) => {
            // Spotlight + strip on the right.
            let strip_w = 240.0_f32.min(avail.width() * 0.3);
            let main = Rect::from_min_max(avail.min, egui::pos2(avail.right() - strip_w - 12.0, avail.bottom()));
            let strip = Rect::from_min_max(egui::pos2(main.right() + 12.0, avail.top()), avail.max);
            if let Some(t) = all.iter().find(|t| t.id() == focus) {
                if draw_tile(app, ui, t, main, &speaking, true) {
                    clicked = Some(t.id());
                }
            }
            let mut strip_ui = ui.new_child(UiBuilder::new().max_rect(strip));
            ScrollArea::vertical().show(&mut strip_ui, |ui| {
                for t in all.iter().filter(|t| t.id() != focus) {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(strip_w, strip_w * 9.0 / 16.0), Sense::hover());
                    if draw_tile(app, ui, t, r, &speaking, false) {
                        clicked = Some(t.id());
                    }
                    ui.add_space(10.0);
                }
            });
        }
        _ => {
            let n = all.len();
            let cols = match n {
                1 => 1,
                2..=4 => 2,
                _ if avail.width() > 1100.0 => 4,
                _ => 3,
            };
            let max_w = match n {
                1 => 720.0,
                2 => 960.0,
                3 | 4 => 1000.0,
                _ => f32::INFINITY,
            };
            let rows = n.div_ceil(cols);
            let gap = 12.0;
            let mut w = ((avail.width().min(max_w) - gap * (cols as f32 - 1.0)) / cols as f32).max(80.0);
            let mut h = w * 9.0 / 16.0;
            // Shrink to fit the height too.
            let total_h = rows as f32 * h + gap * (rows as f32 - 1.0);
            if total_h > avail.height() {
                h = ((avail.height() - gap * (rows as f32 - 1.0)) / rows as f32).max(60.0);
                w = h * 16.0 / 9.0;
            }
            let grid_h = rows as f32 * h + gap * (rows as f32 - 1.0);
            let top = avail.top() + ((avail.height() - grid_h) / 2.0).max(0.0);
            for (i, t) in all.iter().enumerate() {
                let row = i / cols;
                let in_row = if row == rows - 1 { n - row * cols } else { cols };
                let row_w = in_row as f32 * w + gap * (in_row as f32 - 1.0);
                let left = avail.center().x - row_w / 2.0 + (i % cols) as f32 * (w + gap);
                let r = Rect::from_min_size(egui::pos2(left, top + row as f32 * (h + gap)), Vec2::new(w, h));
                if draw_tile(app, ui, t, r, &speaking, false) {
                    clicked = Some(t.id());
                }
            }
        }
    }
    // Strip with the others: drawn after the strip, over the big picture.
    if let (Some(focus), true) = (app.focused_tile.clone(), others) {
        let strip_w = 240.0_f32.min(avail.width() * 0.3);
        let main = Rect::from_min_max(avail.min, egui::pos2(avail.right() - strip_w - 12.0, avail.bottom()));
        if let Some(t) = all.iter().find(|t| t.id() == focus) {
            stage_overlay(app, ui, main, t, session);
        }
    }
    if let Some(id) = clicked {
        if app.focused_tile.as_deref() == Some(&id) {
            // A double click on the big picture: back to the grid (web `shrinkStage`).
            shrink_stage(app);
        } else {
            app.focused_tile = Some(id);
            app.stage_grid = false;
        }
    }
}

/// The controls over the big picture are up (pointer moved lately, or on one).
fn stage_awake(app: &DissonanceApp) -> bool {
    app.stage_awake_until.is_some_and(|u| std::time::Instant::now() < u) || app.stage_on_controls
}

/// The big picture goes back into the grid with the others.
fn shrink_stage(app: &mut DissonanceApp) {
    app.focused_tile = None;
    app.stage_grid = true;
    app.stage_fullscreen = false;
}

/// Glass behind the controls over the picture (web `GLASS`).
pub(crate) fn glass(painter: &egui::Painter, r: Rect, radius: u8) {
    painter.add(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(102) }.as_shape(r, CornerRadius::same(radius)));
    painter.rect(r, CornerRadius::same(radius), crate::theme::alpha(crate::theme::pal().overlay, 199), Stroke::new(1.0_f32, Color32::from_white_alpha(20)), StrokeKind::Inside);
}

/// A corner key over the picture (web `CORNER_KEY`): 32 px glass, 16 px
/// icon, an optional label; accent when on.
pub(crate) fn corner_key(ui: &mut Ui, right: f32, top: f32, icon: &str, label: Option<&str>, tip: &str, on: bool, icon_color: Option<Color32>) -> (egui::Response, Rect) {
    let p = theme::pal();
    let g = label.map(|l| ui.painter().layout_no_wrap(l.to_string(), theme::strong_font(12.0), Color32::WHITE));
    let w = match &g {
        Some(g) => 12.0 + 16.0 + 6.0 + g.size().x + 12.0,
        None => 32.0,
    };
    let r = Rect::from_min_size(egui::pos2(right - w, top), Vec2::new(w, 32.0));
    let resp = ui.interact(r, ui.id().with(("corner_key", icon)), Sense::click());
    let hot = resp.hovered();
    if on {
        ui.painter().rect_filled(r, crate::theme::cr(10), p.accent);
    } else {
        glass(ui.painter(), r, 10);
        if hot {
            ui.painter().rect_filled(r, crate::theme::cr(10), crate::theme::alpha(crate::theme::pal().surface, 230));
        }
    }
    // On dark glass in any theme (web `data-fixed-dark`): a light theme's text can't be seen there.
    let fg = if on || hot { Color32::WHITE } else { crate::theme::dark_pal().text_normal };
    match g {
        Some(g) => {
            ui.painter().text(egui::pos2(r.left() + 12.0 + 8.0, r.center().y), Align2::CENTER_CENTER, icon, FontId::proportional(15.0), icon_color.unwrap_or(fg));
            let gh = g.size().y;
            ui.painter().galley(egui::pos2(r.left() + 12.0 + 16.0 + 6.0, r.center().y - gh / 2.0), g, fg);
        }
        None => {
            ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), icon_color.unwrap_or(fg));
        }
    }
    (resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip), r)
}

/// Who's on a picture (web stage chip): glass, photo, name, "you", and the
/// LIVE tag (or a muted mic), at the top left of `area`.
pub(crate) fn name_chip(app: &mut DissonanceApp, ui: &mut Ui, stage: Rect, user_id: &str, name: &str, live: bool, mine: bool, muted: bool) {
    // On dark glass in any theme.
    let p = theme::dark_pal();
    let chip_name = widgets::elided(ui, name, theme::strong_font(12.0), p.text, stage.width() * 0.4 - 80.0);
    let you = mine.then(|| ui.painter().layout_no_wrap(t("call.youTag").to_string(), theme::strong_font(11.0), p.text_faint));
    let tag = live.then(|| ui.painter().layout_no_wrap(t("sidebar.live").to_uppercase(), theme::strong_font(9.5), Color32::WHITE));
    let mut w = 4.0 + 20.0 + 8.0 + chip_name.size().x + 10.0;
    if let Some(y) = &you {
        w += y.size().x + 8.0;
    }
    if let Some(g) = &tag {
        w += g.size().x + 12.0 + 8.0;
    } else if muted {
        w += 13.0 + 8.0;
    }
    let chip = Rect::from_min_size(stage.min + Vec2::new(12.0, 12.0), Vec2::new(w, 30.0));
    glass(ui.painter(), chip, 10);
    let photo = Rect::from_min_size(egui::pos2(chip.left() + 4.0, chip.center().y - 10.0), Vec2::splat(20.0));
    let url = super::media_url(app, app.store.presence_entry(user_id).and_then(|e| e.avatar_url).as_deref());
    Avatar::new(name, user_id, 20.0).url(url).square().paint_at(ui, photo);
    let mut x = photo.right() + 8.0;
    let nh = chip_name.size().y;
    let nw = chip_name.size().x;
    ui.painter().galley(egui::pos2(x, chip.center().y - nh / 2.0), chip_name, p.text);
    x += nw + 8.0;
    if let Some(y) = you {
        let yh = y.size().y;
        let yw = y.size().x;
        ui.painter().galley(egui::pos2(x, chip.center().y - yh / 2.0), y, p.text_faint);
        x += yw + 8.0;
    }
    if let Some(g) = tag {
        let r = Rect::from_min_size(egui::pos2(x, chip.center().y - 8.5), Vec2::new(g.size().x + 12.0, 17.0));
        ui.painter().rect_filled(r, crate::theme::cr(4), crate::theme::pal().red);
        ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
    } else if muted {
        ui.painter().text(egui::pos2(x + 6.5, chip.center().y), Align2::CENTER_CENTER, icons::MIC_OFF, FontId::proportional(13.0), crate::theme::pal().red);
    }

}

/// Every control over the big picture while the pointer moves on it (web
/// `stage-controls`): who's on it (top left), the corner keys (top right),
/// the live's sound (bottom left) and the call keys (bottom middle). They
/// fade 2.5 s after the pointer stops, unless it rests on one of them.
fn stage_overlay(app: &mut DissonanceApp, ui: &mut Ui, stage: Rect, tile: &Tile, session: &dissonance_core::store::VoiceSession) {
    use std::time::{Duration, Instant};
    let now = Instant::now();
    let inside = ui.rect_contains_pointer(stage);
    let moved = ui.input(|i| i.pointer.delta() != Vec2::ZERO || i.pointer.any_pressed());
    if inside && moved {
        app.stage_awake_until = Some(now + Duration::from_millis(2500));
    }
    // A menu or panel opened from one of the keys (the soundboard, the TVs, the cameras)
    // covers the picture where the pointer is, so the pointer is no longer "on the
    // picture". The controls stay while it is open (web `has-[[data-state=open]]`):
    // going away, they took the menu with them, and it came back and went as the
    // pointer moved (it flickered).
    let menu_open = ui.ctx().memory(|m| m.any_popup_open()) || ui.ctx().is_context_menu_open();
    let awake = app.stage_awake_until.is_some_and(|u| now < u) || app.stage_on_controls || menu_open;
    let shown = ui.ctx().animate_bool_with_time(ui.id().with("stage_controls"), (inside || menu_open) && awake, 0.2);
    if let Some(u) = app.stage_awake_until.filter(|u| now < *u) {
        ui.ctx().request_repaint_after(u - now);
    }
    if inside && !awake {
        // Web `cursor-none` while the controls are away.
        ui.ctx().set_cursor_icon(egui::CursorIcon::None);
    }
    if shown <= 0.0 {
        app.stage_on_controls = false;
        return;
    }
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    let (user_id, name, live, muted) = match tile {
        Tile::Person { seat, .. } => (seat.user_id.clone(), seat.display_name.clone(), false, seat.muted),
        Tile::Screen(v) => (v.user_id.clone(), v.display_name.clone(), true, false),
        Tile::Live { seat, .. } => (seat.user_id.clone(), seat.display_name.clone(), true, false),
    };
    let mine = user_id == me;
    let remote_live = live && !mine && matches!(tile, Tile::Screen(_));
    let mut over_controls = false;
    let mut scope = ui.new_child(UiBuilder::new().max_rect(stage));
    scope.set_opacity(shown);
    let ui = &mut scope;

    // Who's on the stage.
    name_chip(app, ui, stage, &user_id, &name, live, mine, muted);

    // Corner keys, right to left: full screen, shrink, others, fit, draw, stop watching.
    let top = stage.top() + 12.0;
    let mut right = stage.right() - 12.0;
    let place = |ui: &mut Ui, right: &mut f32, icon: &str, label: Option<&str>, tip: &str, on: bool, color: Option<Color32>| {
        let (resp, r) = corner_key(ui, *right, top, icon, label, tip, on, color);
        *right = r.left() - 6.0;
        resp
    };
    let (icon, tip) = if app.stage_fullscreen { (icons::MINIMIZE_2, t("call.exitFullscreen")) } else { (icons::MAXIMIZE_2, t("call.fullscreen")) };
    let full = place(ui, &mut right, icon, None, tip, false, None);
    let shrink = place(ui, &mut right, icons::SHRINK, None, t("call.shrinkTip"), false, None);
    let others_tip = t(if app.stage_others { "call.hideOthers" } else { "call.showOthersSide" });
    let others = place(ui, &mut right, icons::LAYOUT_GRID, None, others_tip, app.stage_others, None);
    let fit_tip = t(if app.stage_fill { "call.fitTitle" } else { "call.fillTitle" });
    let fill = place(ui, &mut right, icons::SCALING, None, fit_tip, false, None);
    let drawing_here = app.draw_tool != DrawTool::Off && app.draw_target.as_deref() == Some(user_id.as_str());
    // Nobody may draw on this live: no "Draw" key.
    let may_draw = app.store.draw_policy(&user_id) != dissonance_core::models::DrawPolicy::Off;
    let draw = (live && may_draw).then(|| {
        let resp = place(ui, &mut right, icons::PENCIL_LINE, Some(t("call.draw")), t("call.drawTip"), drawing_here, None);
        app.draw_key_at = Some((user_id.clone(), resp.rect));
        resp
    });
    // Kept by `replay` once its first pictures arrived.
    let clip = (remote_live && dissonance_core::replay::active_for(&user_id).is_some())
        .then(|| place(ui, &mut right, icons::CLAPPERBOARD, Some(t("call.clip")), t("call.clipTip"), app.clip_job.is_some(), None));
    // "Pedir controle": only for a live whose app can be controlled (its option is on).
    let control = (remote_live && super::remote::controllable(app, &user_id)).then(|| {
        // Someone else controls already: the key says so, dimmed, and asks nothing.
        if let Some(name) = super::remote::taken_by(app, &user_id).filter(|_| super::remote::asked(app, &user_id) == dissonance_core::remote_control::Asked::Idle) {
            let tip = tf("control.occupiedTip", &[("name", &name)]);
            let resp = place(ui, &mut right, icons::MOUSE_POINTER_CLICK, Some(t("control.occupied")), &tip, false, None);
            ui.painter().rect_filled(resp.rect, crate::theme::cr(10), Color32::from_black_alpha(120));
            return resp.on_hover_cursor(egui::CursorIcon::NotAllowed);
        }
        let (key, on) = super::remote::key_label(app, &user_id);
        place(ui, &mut right, icons::MOUSE_POINTER_CLICK, Some(t(key)), t("control.requestTip"), on, None)
    });
    let stop = remote_live.then(|| place(ui, &mut right, icons::EYE_OFF, Some(t("watch.stop")), t("watch.stop"), false, Some(crate::theme::pal().text_danger)));
    for r in [&full, &shrink, &others, &fill].into_iter().chain(draw.iter()).chain(clip.iter()).chain(control.iter()).chain(stop.iter()) {
        over_controls |= r.hovered();
    }
    if full.clicked() {
        app.stage_fullscreen = !app.stage_fullscreen;
    }
    if shrink.clicked() {
        shrink_stage(app);
    }
    if others.clicked() {
        app.stage_others = !app.stage_others;
    }
    if fill.clicked() {
        app.stage_fill = !app.stage_fill;
    }
    if draw.as_ref().is_some_and(|r| r.clicked()) {
        toggle_pen(app, &user_id);
    }
    if control.as_ref().is_some_and(|r| r.clicked()) {
        super::remote::toggle_request(app, &user_id);
    }
    if clip.as_ref().is_some_and(|r| r.clicked()) {
        super::clip::start(app, &user_id, &name);
    }
    if stop.as_ref().is_some_and(|r| r.clicked()) {
        let _ = app.cmd_tx.send(Cmd::WatchLive { user_id: user_id.clone(), watch: false });
        app.focused_tile = None;
    }

    // The live's own sound, bottom left (viewers only).
    if remote_live {
        let boxed = Rect::from_min_size(egui::pos2(stage.left() + 12.0, stage.bottom() - 12.0 - 44.0), Vec2::new(176.0, 44.0));
        glass(ui.painter(), boxed, 12);
        over_controls |= ui.rect_contains_pointer(boxed);
        ui.scope_builder(UiBuilder::new().max_rect(boxed.shrink(6.0)), |ui| {
            theme::fixed_dark(|| super::person_menu::stream_volume_pill(app, ui, &user_id, boxed.width() - 12.0));
        });
    }

    // The call keys, bottom middle, the same as the bar.
    let watched = remote_live.then(|| user_id.clone());
    let keys_w = keys_width(session, watched.is_some(), cast_offered(app, session)) + 12.0;
    let group = Rect::from_center_size(egui::pos2(stage.center().x, stage.bottom() - 12.0 - 28.0), Vec2::new(keys_w, 56.0));
    glass(ui.painter(), group, 15);
    over_controls |= ui.rect_contains_pointer(group);
    let mut keys_ui = ui.new_child(UiBuilder::new().max_rect(group.shrink(6.0)).layout(Layout::left_to_right(Align::Center)));
    keys_ui.spacing_mut().item_spacing.x = 6.0;
    // On dark glass: the keys keep the dark palette in any theme (their menus don't).
    theme::fixed_dark(|| call_keys(app, &mut keys_ui, session, watched));

    app.stage_on_controls = over_controls;
}

/// Watch `user_id`'s live: receive it and give it the stage (web
/// `startWatching`).
fn start_watching(app: &mut DissonanceApp, user_id: &str) {
    let _ = app.cmd_tx.send(Cmd::WatchLive { user_id: user_id.to_string(), watch: true });
    // The stage goes to this live once its picture arrives, even when another live is
    // there already (the one on the stage stays until then).
    app.focus_live = Some(user_id.to_string());
}

/// The call, with `user_id`'s live (one I already receive) on the stage.
fn focus_from_list(app: &mut DissonanceApp, user_id: &str) {
    app.call_view = true;
    app.focus_live = Some(user_id.to_string());
}

/// Watch a live from the channel list (web `handleWatchLive`): join that
/// room first when I'm not in it, then watch and open the call.
pub fn watch_from_list(app: &mut DissonanceApp, channel_id: &str, user_id: &str) {
    if app.store.voice_session().is_none_or(|s| s.channel_id != channel_id) {
        let _ = app.cmd_tx.send(Cmd::VoiceJoin { channel_id: channel_id.to_string() });
        app.open_call_view();
    } else {
        app.call_view = true;
    }
    start_watching(app, user_id);
}

/// The card over someone's live in the channel list, while the pointer is
/// on their row or on the card (and a moment after: web 180 ms).
#[derive(Clone)]
pub struct LiveCard {
    pub user_id: String,
    pub name: String,
    pub channel_id: String,
    /// Its left edge's middle (10 px right of the row).
    pub anchor: egui::Pos2,
    pub until: std::time::Instant,
}

/// What a click in the live's card does.
enum CardAction {
    Watch,
    Stop,
    Focus,
}

/// The card itself (web `LiveHoverCard`, 276 px): the live (when I'm
/// receiving it) or its picture, the glass tag, the caption, and Watch /
/// Stop watching ("Your live" on mine; "You join the room's call" when I'm
/// not in it).
pub fn live_card(app: &mut DissonanceApp, ctx: &Context) {
    let Some(card) = app.live_card.clone() else { return };
    let now = std::time::Instant::now();
    let p = theme::pal();
    const W: f32 = 276.0;
    const H: f32 = 230.0;
    let screen = ctx.screen_rect();
    let top = (card.anchor.y - H / 2.0).clamp(screen.top() + 8.0, screen.bottom() - H - 8.0);
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    let is_self = card.user_id == me;
    let watching = app.store.watching(&card.user_id);
    let in_call = app.store.voice_session().is_some_and(|s| s.channel_id == card.channel_id);
    let video = app.store.video.tiles().into_iter().find(|t| t.kind == TileKind::Screen && t.user_id == card.user_id);
    let live_tex = video.as_ref().and_then(|v| app.video_textures.get(&v.id).map(|(_, t)| (t.clone(), v.width, v.height)));
    let thumb = if live_tex.is_none() { app.live_thumbnail(ctx, &card.channel_id, &card.user_id) } else { None };
    let mut action = None;
    let area = egui::Area::new(egui::Id::new("live_hover_card"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(card.anchor.x, top))
        .show(ctx, |ui| {
            Frame::NONE
                .fill(p.rail)
                .stroke(Stroke::new(1.0_f32, p.surface))
                .corner_radius(crate::theme::cr(16))
                .shadow(egui::Shadow { offset: [0, 18], blur: 44, spread: 0, color: Color32::from_black_alpha(153) })
                .show(ui, |ui| {
                    ui.set_width(W);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    // A click on the picture watches the live, or puts it on the stage.
                    let (pic, pic_resp) = ui.allocate_exact_size(Vec2::new(W, W * 9.0 / 16.0), Sense::click());
                    let pic_resp = pic_resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("call.liveClickToFocus"));
                    if pic_resp.clicked() {
                        action = Some(if is_self || watching { CardAction::Focus } else { CardAction::Watch });
                    }
                    let top_round = CornerRadius { nw: 16, ne: 16, sw: 0, se: 0 };
                    ui.painter().rect_filled(pic, top_round, Color32::BLACK);
                    match (&live_tex, &thumb) {
                        (Some((tex, w, h)), _) => {
                            let img = fit(pic, *w as f32 / (*h).max(1) as f32);
                            egui::Image::new((tex.id(), img.size())).fit_to_exact_size(img.size()).paint_at(ui, img);
                        }
                        (None, Some(tex)) => {
                            egui::Image::new((tex.id(), pic.size())).fit_to_exact_size(pic.size()).corner_radius(top_round).paint_at(ui, pic);
                        }
                        _ => {}
                    }
                    glass_tag(ui, pic.min + Vec2::new(10.0, 10.0));
                    let caption = Rect::from_min_max(egui::pos2(pic.left(), pic.bottom() - 60.0), pic.max);
                    ui.painter().add(super::game_card::wash(caption, CornerRadius::ZERO, |_, y| Color32::from_black_alpha((y * 0.9 * 255.0) as u8)));
                    let photo = Rect::from_min_size(egui::pos2(pic.left() + 12.0, pic.bottom() - 10.0 - 28.0), Vec2::splat(28.0));
                    ui.painter().rect_stroke(photo.expand(2.0), crate::theme::cr(10), Stroke::new(2.0_f32, p.red), StrokeKind::Middle);
                    let url = super::media_url(app, app.store.presence_entry(&card.user_id).and_then(|e| e.avatar_url).as_deref());
                    widgets::Avatar::new(&card.name, &card.user_id, 28.0).url(url).square().paint_at(ui, photo);
                    let x = photo.right() + 10.0;
                    let game = app.store.presence_entry(&card.user_id).and_then(|e| e.game).map(|g| g.game);
                    let sub = game.unwrap_or_else(|| t("watch.streamingNow").to_string());
                    let name = widgets::elided(ui, &card.name, theme::strong_font(13.5), p.text, pic.right() - 12.0 - x);
                    let sub = widgets::elided(ui, &sub, FontId::proportional(11.0), p.text_muted, pic.right() - 12.0 - x);
                    let sub_h = sub.size().y;
                    ui.painter().galley(egui::pos2(x, photo.bottom() - sub_h - name.size().y + 2.0), name, p.text);
                    ui.painter().galley(egui::pos2(x, photo.bottom() - sub_h + 2.0), sub, p.text_muted);
                    Frame::NONE.inner_margin(Margin::same(10)).show(ui, |ui| {
                        ui.set_width(W - 20.0);
                        if is_self {
                            ui.vertical_centered(|ui| {
                                ui.add_space(6.0);
                                ui.label(RichText::new(t("watch.yours")).font(theme::strong_font(12.0)).color(p.text_muted));
                                ui.add_space(6.0);
                            });
                        } else if watching {
                            if card_button(ui, icons::EYE_OFF, t("watch.stop"), p.surface, p.input_bg, p.text).clicked() {
                                action = Some(CardAction::Stop);
                            }
                        } else {
                            if card_button(ui, icons::MONITOR_PLAY, t("watch.start"), p.accent, p.accent_hover, p.accent_text).clicked() {
                                action = Some(CardAction::Watch);
                            }
                            if !in_call {
                                ui.add_space(6.0);
                                ui.vertical_centered(|ui| ui.label(RichText::new(t("watch.joinsCall")).size(10.5).color(p.text_faint)));
                            }
                        }
                    });
                });
        });
    match action {
        Some(CardAction::Watch) => {
            app.live_card = None;
            watch_from_list(app, &card.channel_id, &card.user_id);
            return;
        }
        Some(CardAction::Focus) => {
            app.live_card = None;
            focus_from_list(app, &card.user_id);
            return;
        }
        Some(CardAction::Stop) => {
            let _ = app.cmd_tx.send(Cmd::WatchLive { user_id: card.user_id.clone(), watch: false });
            app.live_card = None;
            return;
        }
        None => {}
    }
    if area.response.contains_pointer() {
        if let Some(c) = app.live_card.as_mut() {
            c.until = now + std::time::Duration::from_millis(180);
        }
    } else if now >= card.until {
        app.live_card = None;
    } else {
        ctx.request_repaint_after(card.until - now);
    }
}

/// The card's full-width key (h-38, rounded 11, a 16 px icon, 13 px).
fn card_button(ui: &mut Ui, icon: &str, label: &str, fill: Color32, hover: Color32, fg: Color32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
    ui.painter().rect_filled(r, crate::theme::cr(11), if resp.hovered() { hover } else { fill });
    let g = ui.painter().layout_no_wrap(label.to_string(), theme::strong_font(13.0), fg);
    let w = 16.0 + 8.0 + g.size().x;
    let x = r.center().x - w / 2.0;
    ui.painter().text(egui::pos2(x + 8.0, r.center().y), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), fg);
    let gh = g.size().y;
    ui.painter().galley(egui::pos2(x + 24.0, r.center().y - gh / 2.0), g, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The glass "LIVE" tag (web `LiveGlassTag`) with its left-top at `at`.
fn glass_tag(ui: &Ui, at: egui::Pos2) {
    let p = theme::pal();
    let pink = crate::theme::pal().text_danger;
    let g = ui.painter().layout_no_wrap(t("sidebar.live").to_uppercase(), theme::strong_font(10.0), pink);
    let tag = Rect::from_min_size(at, Vec2::new(8.0 + 6.0 + 6.0 + g.size().x + 8.0, 22.0));
    ui.painter().rect(tag, crate::theme::cr(7), p.rail.gamma_multiply(0.6), Stroke::new(1.0_f32, Color32::from_white_alpha(31)), StrokeKind::Inside);
    ui.painter().circle_filled(egui::pos2(tag.left() + 8.0 + 3.0, tag.center().y), 3.0, p.red);
    let gh = g.size().y;
    ui.painter().galley(egui::pos2(tag.left() + 8.0 + 6.0 + 6.0, tag.center().y - gh / 2.0), g, pink);
}

/// A live in the grid that isn't coming in (web `LiveGridTile`): the dark
/// card, the glass "LIVE" tag, "Watch live" on frosted glass in the middle
/// (sized by the tile), and the caption: photo with a red ring, name, game.
/// While its picture is on the way after "Watch", a spinner instead.
/// True when the tile asks to be focused (never: it watches instead).
fn live_tile(app: &mut DissonanceApp, ui: &mut Ui, seat: &VoiceSeat, watching: bool, rect: Rect) -> bool {
    if app.store.casting_live(&seat.user_id) {
        cast_notice(app, ui, rect);
        return false;
    }
    let p = theme::pal();
    // The whole card (double-click watches) under the button: in egui the
    // later interaction wins the click, so this one goes first.
    let whole = ui.interact(rect, ui.id().with(("live_tile", &seat.user_id)), Sense::click());
    let painter = ui.painter_at(rect.expand(2.0));
    let radius = crate::theme::cr(16);
    painter.rect(rect, radius, p.rail, Stroke::new(1.0_f32, Color32::from_white_alpha(20)), StrokeKind::Inside);

    // Its still picture, a little dimmed (web `LiveThumbnail dim`).
    let channel = app.store.voice_session().map(|s| s.channel_id).unwrap_or_default();
    let picture = app.live_thumbnail(ui.ctx(), &channel, &seat.user_id);
    if let Some(tex) = &picture {
        egui::Image::new((tex.id(), rect.size())).fit_to_exact_size(rect.size()).corner_radius(radius).tint(Color32::from_gray(178)).paint_at(ui, rect);
    }
    glass_tag(ui, rect.min + Vec2::new(10.0, 10.0));

    // The caption: a fade to near black at the bottom.
    let caption = Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 56.0), rect.max);
    painter.add(super::game_card::wash(caption, CornerRadius { nw: 0, ne: 0, sw: 16, se: 16 }, |_, y| {
        Color32::from_black_alpha((y * 0.9 * 255.0) as u8)
    }));
    let photo = Rect::from_min_size(egui::pos2(rect.left() + 12.0, rect.bottom() - 10.0 - 24.0), Vec2::splat(24.0));
    painter.rect_stroke(photo.expand(2.0), crate::theme::cr(9), Stroke::new(2.0_f32, p.red), StrokeKind::Middle);
    let url = super::media_url(app, app.store.presence_entry(&seat.user_id).and_then(|e| e.avatar_url).as_deref());
    widgets::Avatar::new(&seat.display_name, &seat.user_id, 24.0).url(url).square().paint_at(ui, photo);
    let x = photo.right() + 8.0;
    let w = rect.right() - 12.0 - x;
    let game = app.store.presence_entry(&seat.user_id).and_then(|e| e.game).map(|g| g.game);
    let sub = game.unwrap_or_else(|| t("watch.streamingNow").to_string());
    let name = widgets::elided(ui, &seat.display_name, theme::strong_font(12.5), p.text, w);
    let sub = widgets::elided(ui, &sub, FontId::proportional(11.0), p.text_muted, w);
    let sub_h = sub.size().y;
    painter.galley(egui::pos2(x, photo.bottom() - sub_h - name.size().y + 2.0), name, p.text);
    painter.galley(egui::pos2(x, photo.bottom() - sub_h + 2.0), sub, p.text_muted);

    // The middle: the button, scaled like the web's container queries.
    let middle = Rect::from_min_max(egui::pos2(rect.left(), rect.top() + 28.0), egui::pos2(rect.right(), rect.bottom() - 44.0));
    if watching {
        ui.put(Rect::from_center_size(middle.center(), Vec2::splat(22.0)), egui::Spinner::new().size(22.0).color(p.text_muted));
        return false;
    }
    let (h, pad, size, round) = match rect.width() {
        w if w >= 352.0 => (40.0, 18.0, 13.0, 12),
        w if w >= 256.0 => (32.0, 12.0, 12.0, 9),
        _ => (28.0, 10.0, 11.0, 9),
    };
    let label = ui.painter().layout_no_wrap(t("watch.start").to_string(), theme::strong_font(size), Color32::WHITE);
    let icon_w = size + 3.0;
    let bw = pad + icon_w + 6.0 + label.size().x + pad;
    let hint = rect.width() >= 288.0 && picture.is_none();
    let center = middle.center() - Vec2::new(0.0, if hint { 10.0 } else { 0.0 });
    let button = Rect::from_center_size(center, Vec2::new(bw, h));
    let resp = ui.interact(button, ui.id().with(("watch_live", &seat.user_id)), Sense::click());
    let fill = Color32::from_white_alpha(if resp.hovered() { 64 } else { 38 });
    painter.add(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(115) }.as_shape(button, CornerRadius::same(round)));
    painter.rect(button, CornerRadius::same(round), fill, Stroke::new(1.0_f32, Color32::from_white_alpha(71)), StrokeKind::Inside);
    painter.text(egui::pos2(button.left() + pad + icon_w / 2.0, button.center().y), Align2::CENTER_CENTER, icons::MONITOR_PLAY, FontId::proportional(size + 3.0), Color32::WHITE);
    let label_h = label.size().y;
    painter.galley(egui::pos2(button.left() + pad + icon_w + 6.0, button.center().y - label_h / 2.0), label, Color32::WHITE);
    if hint {
        // Part of the web's "no picture yet" line (the still picture comes later).
        let mut text = t("watch.justStarted").to_string();
        if rect.width() >= 352.0 {
            text = format!("{text} · {}", t("watch.previewSoon"));
        }
        let g = widgets::elided(ui, &text, FontId::proportional(if rect.width() >= 352.0 { 11.0 } else { 10.5 }), p.text_muted, rect.width() - 24.0);
        painter.galley(egui::pos2(rect.center().x - g.size().x / 2.0, button.bottom() + 8.0), g, p.text_muted);
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tf("sidebar.watchLive", &[("name", &seat.display_name)]));
    if resp.clicked() || whole.double_clicked() {
        start_watching(app, &seat.user_id);
    }
    false
}

/// Paints `tex` covering `rect` (cropping the edges) and returns the whole
/// picture's rect, larger than `rect`, so drawings keep their place.
pub(crate) fn paint_cover(ui: &Ui, tex: &egui::TextureHandle, rect: Rect, aspect: f32) -> Rect {
    let full = if rect.width() / rect.height() > aspect {
        Rect::from_center_size(rect.center(), Vec2::new(rect.width(), rect.width() / aspect))
    } else {
        Rect::from_center_size(rect.center(), Vec2::new(rect.height() * aspect, rect.height()))
    };
    let uv = Rect::from_min_max(
        egui::pos2((rect.left() - full.left()) / full.width(), (rect.top() - full.top()) / full.height()),
        egui::pos2((rect.right() - full.left()) / full.width(), (rect.bottom() - full.top()) / full.height()),
    );
    egui::Image::new((tex.id(), rect.size())).uv(uv).fit_to_exact_size(rect.size()).paint_at(ui, rect);
    full
}

/// Largest rect of `aspect` centered in `r`.
pub(crate) fn fit(r: Rect, aspect: f32) -> Rect {
    let mut size = Vec2::new(r.width(), r.width() / aspect);
    if size.y > r.height() {
        size = Vec2::new(r.height() * aspect, r.height());
    }
    Rect::from_center_size(r.center(), size)
}

/// Draws one tile; true when clicked.
fn draw_tile(app: &mut DissonanceApp, ui: &mut Ui, tile: &Tile, rect: Rect, speaking: &[String], big: bool) -> bool {
    if let Tile::Live { seat, watching } = tile {
        return live_tile(app, ui, seat, *watching, rect);
    }
    let p = theme::pal();
    let id = tile.id();
    let resp = ui.interact(rect, ui.id().with(("tile", &id)), Sense::click());
    let painter = ui.painter_at(rect.expand(4.0));
    // The big picture runs edge to edge under its own controls.
    let radius = if big { CornerRadius::ZERO } else { crate::theme::cr(14) };
    let me = app.store.me().map(|m| m.id);

    let (name, user_id, seat, video): (String, String, Option<&VoiceSeat>, Option<&VideoTile>) = match tile {
        Tile::Person { seat, camera } => (seat.display_name.clone(), seat.user_id.clone(), Some(seat), *camera),
        Tile::Screen(v) if v.local => (t("call.yourScreenPreview").to_string(), v.user_id.clone(), None, Some(*v)),
        Tile::Screen(v) => (tf("call.screenOf", &[("name", &v.display_name)]), v.user_id.clone(), None, Some(*v)),
        Tile::Live { .. } => unreachable!("drawn by live_tile"),
    };
    let is_me = me.as_deref() == Some(user_id.as_str());
    let talking = seat.is_some_and(|s| !s.muted && !s.deafened && speaking.contains(&s.user_id));
    let sounding = seat.is_some() && app.store.sound_playing_by(&user_id);

    // In its own window: the tile keeps the person's card and a way back.
    let detached = video.is_some_and(|v| app.detached.contains(&v.id));
    let tex = video
        .filter(|_| !detached)
        .and_then(|v| app.video_textures.get(&v.id).map(|(_, t)| (t.clone(), v.width, v.height)));
    let mut img_rect = rect;
    // Their photo on the card (no video): a click on it opens their profile.
    let mut face: Option<Rect> = None;
    if let Some(v) = video.filter(|_| !detached) {
        app.tile_shown(ui.ctx(), &v.id, v.local, rect.height());
    }
    match &tex {
        Some((tex, w, h)) => {
            painter.rect_filled(rect, radius, Color32::BLACK);
            let aspect = *w as f32 / (*h).max(1) as f32;
            if big && app.stage_fill {
                img_rect = paint_cover(ui, tex, rect, aspect);
            } else {
                let img = fit(rect, aspect);
                img_rect = img;
                egui::Image::new((tex.id(), img.size())).fit_to_exact_size(img.size()).corner_radius(radius).paint_at(ui, img);
            }
        }
        None => {
            // Dark card with a wash of the photo's main color (web
            // `useAvatarColor`); the letter avatar's color without a photo.
            let url = super::media_url(app, app.store.presence_entry(&user_id).and_then(|e| e.avatar_url).as_deref());
            let base = match &url {
                Some(u) => crate::avatar_color::of_photo(ui.ctx(), u).unwrap_or(crate::theme::pal().surface),
                None => widgets::avatar_color(&user_id),
            };
            painter.rect_filled(rect, radius, p.column);
            painter.rect_filled(rect, radius, base.gamma_multiply(0.18));
            let size = (rect.height() * 0.4).clamp(32.0, 96.0);
            let av = Rect::from_center_size(rect.center(), Vec2::splat(size));
            Avatar::new(&name, &user_id, size).url(url).square().sound(sounding).playing(talking).paint_at(ui, av);
            face = seat.is_some().then_some(av);
        }
    }
    if talking {
        // Purple border with a soft glow around it.
        ui.painter().rect_stroke(rect.expand(2.0), crate::theme::cr(16), Stroke::new(4.0_f32, p.accent.gamma_multiply(0.18)), StrokeKind::Outside);
        painter.rect_stroke(rect, radius, Stroke::new(2.0_f32, p.accent), StrokeKind::Inside);
    } else if !big {
        // The big picture has no frame (web: edge to edge).
        // Lives get a purple frame (web `border-[#7667F5]/70`).
        let edge = if matches!(tile, Tile::Screen(_)) {
            p.accent.gamma_multiply(0.7)
        } else if resp.hovered() {
            p.border
        } else {
            p.line
        };
        painter.rect_stroke(rect, radius, Stroke::new(2.0_f32, edge), StrokeKind::Inside);
    }

    // Name tag, bottom-left: name, "you", speaking bars, mic/deaf marks
    // (the big picture's is in its overlay).
    let tag_bg = crate::theme::alpha(crate::theme::pal().overlay, if big { 0 } else { 204 });
    let you = (is_me && seat.is_some()).then(|| ui.fonts(|f| f.layout_no_wrap(t("call.youTag").into(), theme::strong_font(11.0), p.text_faint)));
    let marks: Vec<&str> = seat
        .map(|s| {
            let mut v = Vec::new();
            if s.muted {
                v.push(icons::MIC_OFF);
            }
            if s.deafened {
                v.push(icons::HEADPHONE_OFF);
            }
            v
        })
        .unwrap_or_default();
    let extra = you.as_ref().map_or(0.0, |g| g.size().x + 8.0) + if talking { 21.0 } else { 0.0 } + marks.len() as f32 * 20.0;
    let g = widgets::elided(ui, &name, theme::strong_font(13.0), Color32::WHITE, (rect.width() - 44.0 - extra).max(20.0));
    let tag = Rect::from_min_size(rect.left_bottom() + Vec2::new(12.0, -12.0 - 28.0), Vec2::new(g.size().x + 20.0 + extra, 28.0));
    if !big {
    painter.rect_filled(tag, crate::theme::cr(7), tag_bg);
    let mut x = tag.left() + 10.0;
    painter.galley(egui::pos2(x, tag.center().y - g.size().y / 2.0), g.clone(), Color32::WHITE);
    x += g.size().x + 8.0;
    if let Some(you) = you {
        painter.galley(egui::pos2(x, tag.center().y - you.size().y / 2.0), you.clone(), p.text_faint);
        x += you.size().x + 8.0;
    }
    if talking {
        x = super::sidebar::speaking_bars(ui, x + 13.0, tag.center().y, p.accent) + 21.0;
    }
    for m in marks {
        painter.text(egui::pos2(x + 7.0, tag.center().y), Align2::CENTER_CENTER, m, FontId::proportional(14.0), crate::theme::pal().red);
        x += 20.0;
    }
    }

    // Hover keys (web `ParticipantTile`): Maximize at the top left puts a
    // video on the stage; Sliders at the top right sets a person's volume.
    let hovered = ui.rect_contains_pointer(rect);
    let mut focus_key = false;
    let mut badges_x = rect.left() + 10.0;
    if tex.is_some() && !big && hovered {
        let r = Rect::from_min_size(rect.left_top() + Vec2::splat(8.0), Vec2::splat(26.0));
        let key = ui
            .interact(r, resp.id.with("focus_key"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .tip(tf("call.focusOnVideo", &[("name", &name)]));
        painter.circle_filled(r.center(), 13.0, Color32::from_black_alpha(if key.hovered() { 204 } else { 153 }));
        painter.text(r.center(), Align2::CENTER_CENTER, icons::MAXIMIZE_2, FontId::proportional(14.0), Color32::WHITE);
        focus_key = key.clicked();
        badges_x += 32.0;
    }
    let volume_popup = ui.make_persistent_id(("tile_volume", &user_id));
    let volume_open = ui.memory(|m| m.is_popup_open(volume_popup));
    if let Some(s) = seat.filter(|_| !is_me && !big && (hovered || volume_open)) {
        let r = Rect::from_min_size(rect.right_top() + Vec2::new(-8.0 - 26.0, 8.0), Vec2::splat(26.0));
        let key = ui
            .interact(r, resp.id.with("volume_key"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .tip(t("call.adjustVolume"));
        painter.circle_filled(r.center(), 13.0, Color32::from_black_alpha(if key.hovered() || volume_open { 204 } else { 153 }));
        painter.text(r.center(), Align2::CENTER_CENTER, icons::SLIDERS_VERTICAL, FontId::proportional(14.0), Color32::WHITE);
        if key.clicked() {
            ui.memory_mut(|m| m.toggle_popup(volume_popup));
        }
        let user_id = s.user_id.clone();
        egui::popup::popup_below_widget(ui, volume_popup, &key, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
            ui.set_width(192.0);
            ui.label(RichText::new(t("call.userVolume")).font(theme::strong_font(12.0)).color(p.text));
            super::person_menu::user_volume_pill(app, ui, &user_id, 192.0);
        });
    }

    // Top-left: connection + encryption problems.
    if let Some(s) = seat {
        let mut x = badges_x;
        if let Some((icon, color, tip)) = widgets::quality_icon(s.quality) {
            let r = Rect::from_min_size(egui::pos2(x, rect.top() + 8.0), Vec2::splat(22.0));
            painter.rect_filled(r, crate::theme::cr(6), Color32::from_black_alpha(140));
            painter.text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(13.0), color);
            // Its own hover area, so the tip shows by the badge rather than
            // under the whole tile (hover-only: the tile still takes clicks).
            ui.interact(r, resp.id.with("quality"), Sense::hover()).tip(tip);
            x += 28.0;
        }
        let crypto = match s.crypto {
            SeatCrypto::KeyMismatch => Some((format!("{} {}", icons::TRIANGLE_ALERT, t("call.keyMismatch")), p.red)),
            SeatCrypto::Unencrypted => Some((format!("{} {}", icons::LOCK_OPEN, t("call.notEncrypting")), p.yellow)),
            SeatCrypto::Ok | SeatCrypto::Unknown => None,
        };
        if let Some((text, color)) = crypto {
            let g = ui.fonts(|f| f.layout_no_wrap(text, theme::strong_font(11.0), color));
            let r = Rect::from_min_size(egui::pos2(x, rect.top() + 8.0), g.size() + Vec2::new(12.0, 8.0));
            painter.rect_filled(r, crate::theme::cr(6), Color32::from_black_alpha(160));
            painter.galley(r.center() - g.size() / 2.0, g, color);
        }
    }
    if matches!(tile, Tile::Screen(v) if !v.local) && !big {
        let g = ui.fonts(|f| f.layout_no_wrap(t("sidebar.live").into(), theme::strong_font(10.0), Color32::WHITE));
        let r = Rect::from_min_size(rect.right_top() + Vec2::new(-g.size().x - 20.0, 8.0), g.size() + Vec2::new(12.0, 6.0));
        painter.rect_filled(r, crate::theme::cr(4), p.red);
        painter.galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
    }

    // Its own window: a key to send the video there (not our own screen,
    // which would show inside itself), a pill to bring it back.
    let mut popped = false;
    if let Some(v) = video.filter(|v| !(v.local && v.kind == TileKind::Screen)) {
        if detached {
            let label = format!("{}  {} · {}", icons::PICTURE_IN_PICTURE_2, t("call.inOtherWindow"), t("call.bringBack"));
            let g = ui.fonts(|f| f.layout_no_wrap(label, theme::strong_font(12.0), Color32::WHITE));
            // On the big picture the top belongs to its controls: under the photo instead.
            let y = if big { rect.center().y + 48.0 + 32.0 } else { rect.top() + 24.0 };
            let r = Rect::from_center_size(egui::pos2(rect.center().x, y), g.size() + Vec2::new(20.0, 12.0));
            let back = ui.interact(r, resp.id.with("bring_back"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            painter.rect_filled(r, crate::theme::cr(8), if back.hovered() { p.accent } else { Color32::from_black_alpha(170) });
            painter.galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
            if back.clicked() {
                app.detached.retain(|id| id != &v.id);
                popped = true;
            }
        } else if tex.is_some() && !ui.ctx().embed_viewports() && ui.rect_contains_pointer(rect) && (!big || stage_awake(app)) {
            let r = Rect::from_min_size(rect.right_bottom() - Vec2::splat(12.0 + 28.0), Vec2::splat(28.0));
            let key = ui
                .interact(r, resp.id.with("pop_out"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .tip(t("call.popOut"));
            painter.rect_filled(r, crate::theme::cr(8), Color32::from_black_alpha(if key.hovered() { 204 } else { 153 }));
            painter.text(r.center(), Align2::CENTER_CENTER, icons::PICTURE_IN_PICTURE_2, FontId::proportional(16.0), Color32::WHITE);
            if key.clicked() {
                app.detached.push(v.id.clone());
                popped = true;
            }
        }
    }

    // Drawing: strokes over any screen share, tools on the focused one.
    let mut drew = false;
    if let Tile::Screen(v) = tile {
        let target = v.user_id.clone();
        if app.draw_visible {
            paint_strokes(app, ui, img_rect, &target);
        }
        if big {
            // While they let me control, the picture takes my mouse and keyboard instead.
            drew = (!v.local && super::remote::capture(app, ui, img_rect, &target)) || annotate(app, ui, rect, img_rect, &target, v.local);
        }
    }
    // Someone's live: its sound above the name tag while hovered, and the
    // person's menu (the sound first) on right-click.
    if let (Tile::Screen(v), Some(_)) = (tile, &tex) {
        if !v.local && rect.height() >= 160.0 && !big {
            let room = rect.with_max_y(rect.bottom() - 28.0 - 8.0);
            live_volume_overlay(app, ui, rect, room, &v.user_id);
        }
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if let Some(s) = seat {
        if !is_me {
            resp.context_menu(|ui| super::person_menu::show(app, ui, &s.user_id, &s.display_name, None));
        }
    } else if let Tile::Screen(v) = tile {
        if !v.local {
            resp.context_menu(|ui| super::person_menu::live_menu(app, ui, &v.user_id, &v.display_name));
        }
    }
    // A click on their photo or their name tag opens their profile (web `ParticipantTile`).
    let on_profile = seat.is_some()
        && resp.clicked()
        && resp.interact_pointer_pos().is_some_and(|pos| face.is_some_and(|f| f.contains(pos)) || (!big && tag.contains(pos)));
    if on_profile && !drew && !popped {
        app.open_profile(&user_id);
        return false;
    }
    let pressed = if big { resp.double_clicked() } else { resp.clicked() };
    (pressed || focus_key) && !drew && !popped
}

/// The live's sound in a glass box at the bottom left of `room` (the web
/// stage's `VolumeSlider`), while the pointer is over `hover` (or the
/// slider is held).
pub(crate) fn live_volume_overlay(app: &mut DissonanceApp, ui: &mut Ui, hover: Rect, room: Rect, user_id: &str) {
    if !super::person_menu::is_live(app, user_id) {
        return;
    }
    let pill_id = ui.make_persistent_id(("volume_pill", ("stream_volume", user_id)));
    let held = ui.ctx().dragged_id() == Some(pill_id);
    let show = ui.rect_contains_pointer(hover) || held;
    let t = ui.ctx().animate_bool_with_time(ui.id().with(("live_volume", user_id)), show, 0.15);
    if t <= 0.0 {
        return;
    }
    let boxed = Rect::from_min_size(egui::pos2(room.left() + 12.0, room.bottom() - 12.0 - 44.0), Vec2::new(176.0, 44.0));
    ui.painter().rect_filled(boxed, crate::theme::cr(12), crate::theme::alpha(crate::theme::pal().overlay, (190.0 * t) as u8));
    ui.scope_builder(UiBuilder::new().max_rect(boxed.shrink(6.0)), |ui| {
        ui.set_opacity(t);
        super::person_menu::stream_volume_pill(app, ui, user_id, boxed.width() - 12.0);
    });
}

/// How long the name of whoever drew a stroke stays at its end (ms).
const NAME_MS: u64 = 2600;
/// How close (px) the eraser must pass to a stroke.
const ERASER_RADIUS: f32 = 10.0;

/// My own user id (= my LiveKit identity): the author of my strokes.
fn my_id(app: &DissonanceApp) -> String {
    app.store.me().map(|m| m.id).unwrap_or_default()
}

/// Draws the strokes over `img` (normalized → pixels). Laser ink fades; with
/// the eraser in hand, other people's ink dims (it isn't mine to erase); a
/// stroke from someone else shows their name at its end for a moment.
pub(crate) fn paint_strokes(app: &DissonanceApp, ui: &Ui, img: Rect, target: &str) {
    let now = dissonance_core::store::unix_ms();
    let painter = ui.painter_at(img);
    let mut animate = false;
    // Pen ink with a time set by the person sharing: wake up when the next one starts fading.
    let mut wake: Option<u64> = None;
    let strokes = app.store.drawings(target);
    let fade = app.store.draw_fade(target);
    let me = my_id(app);
    let erasing = app.draw_tool == DrawTool::Eraser && app.draw_target.as_deref() == Some(target);
    let current = (!app.draw_current.is_empty() && app.draw_target.as_deref() == Some(target)).then(|| DrawStroke {
        id: String::new(),
        points: app.draw_current.clone(),
        color: app.draw_color.clone(),
        width: if app.draw_tool == DrawTool::Laser { 4.0 } else { 3.0 },
        is_laser: app.draw_tool == DrawTool::Laser,
        created_at: now,
        author: me.clone(),
        live: false,
    });
    let at = |p: &DrawPoint| egui::pos2(img.left() + p.x * img.width(), img.top() + p.y * img.height());
    for s in strokes.iter().chain(current.iter()) {
        // Laser ink fades all along; pen ink over its last second, when it has a time.
        let mut alpha = s.opacity(fade, now);
        if let Some(life) = s.life_ms(fade) {
            let calm = if s.is_laser { 0 } else { life.saturating_sub(FADE_OUT_MS) };
            let age = now.saturating_sub(s.created_at);
            if age >= calm {
                animate = true;
            } else {
                wake = Some(wake.map_or(calm - age, |w| w.min(calm - age)));
            }
        }
        if erasing && s.author != me {
            alpha *= 0.3;
        }
        let color = theme::parse_hex(&s.color).unwrap_or(Color32::RED).gamma_multiply(alpha);
        let pts: Vec<egui::Pos2> = s.points.iter().map(at).collect();
        if pts.len() == 1 {
            painter.circle_filled(pts[0], s.width / 2.0, color);
            continue;
        }
        if s.is_laser {
            // Glow under the ink.
            painter.add(egui::Shape::line(pts.clone(), Stroke::new(s.width + 6.0, color.gamma_multiply(0.25))));
        }
        painter.add(egui::Shape::line(pts, Stroke::new(s.width, color)));
    }
    // Who drew it: a tag in the stroke's colour at its end.
    let members = app.store.voice_members();
    for s in &strokes {
        let age = now.saturating_sub(s.created_at);
        let Some(end) = s.points.last() else { continue };
        if s.author.is_empty() || s.author == me || age > NAME_MS {
            continue;
        }
        animate = true;
        let name = members
            .iter()
            .find(|m| m.user_id == s.author)
            .map(|m| m.display_name.as_str())
            .filter(|n| !n.is_empty())
            .unwrap_or(s.author.as_str());
        let alpha = ((NAME_MS - age) as f32 / 600.0).clamp(0.0, 1.0);
        let fill = theme::parse_hex(&s.color).unwrap_or(Color32::RED);
        let light = ["#FFFFFF", "#F4B942", "#35C98A", "#4FB8DC"].iter().any(|c| c.eq_ignore_ascii_case(&s.color));
        let text_color = if light { crate::theme::pal().rail } else { Color32::WHITE };
        let g = ui.painter().layout_no_wrap(name.to_string(), theme::strong_font(11.0), text_color);
        let w = g.size().x + 12.0;
        let p = at(end);
        let x = (p.x + 8.0).min(img.right() - w - 4.0);
        let y = (p.y - 22.0).max(img.top() + 4.0);
        let r = Rect::from_min_size(egui::pos2(x, y), Vec2::new(w, 18.0));
        painter.rect_filled(r, crate::theme::cr(9), fill.gamma_multiply(alpha));
        painter.galley_with_override_text_color(egui::pos2(r.left() + 6.0, r.center().y - g.size().y / 2.0), g, text_color.gamma_multiply(alpha));
    }
    if animate {
        crate::widgets::repaint_in(ui.ctx(), std::time::Duration::from_millis(33));
    } else if let Some(ms) = wake {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(ms));
    }
}

/// Ids of `me`'s pen strokes passing within `radius` px of `at`, the strokes
/// laid over `img` (between their points too).
pub(crate) fn ink_under(strokes: &[DrawStroke], me: &str, at: egui::Pos2, radius: f32, img: Rect) -> Vec<String> {
    let px = |p: &DrawPoint| egui::pos2(img.left() + p.x * img.width(), img.top() + p.y * img.height());
    strokes
        .iter()
        .filter(|s| s.author == me && !s.is_laser)
        .filter(|s| {
            let pts: Vec<egui::Pos2> = s.points.iter().map(px).collect();
            match pts.as_slice() {
                [] => false,
                [only] => only.distance(at) <= radius,
                _ => pts.windows(2).any(|w| distance_to_segment(at, w[0], w[1]) <= radius),
            }
        })
        .map(|s| s.id.clone())
        .collect()
}

fn distance_to_segment(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> f32 {
    let ab = b - a;
    let len = ab.length_sq();
    let t = if len == 0.0 { 0.0 } else { ((p - a).dot(ab) / len).clamp(0.0, 1.0) };
    p.distance(a + ab * t)
}

/// My pen strokes on `target`'s live, oldest first.
fn my_ink(app: &DissonanceApp, target: &str) -> Vec<String> {
    let me = my_id(app);
    app.store.drawings(target).into_iter().filter(|s| s.author == me && !s.is_laser).map(|s| s.id).collect()
}

/// Takes back my strokes `ids` on `target`'s live.
fn erase(app: &DissonanceApp, target: &str, ids: Vec<String>) {
    if !ids.is_empty() {
        let _ = app.cmd_tx.send(Cmd::VoiceDrawErase { target: target.to_string(), ids });
    }
}

/// The pen on `target`'s live (the laser where only the laser is allowed),
/// or put away when it's already there.
pub(crate) fn toggle_pen(app: &mut DissonanceApp, target: &str) {
    if app.draw_tool != DrawTool::Off && app.draw_target.as_deref() == Some(target) {
        app.draw_tool = DrawTool::Off;
        app.draw_current.clear();
    } else {
        app.draw_tool = match app.store.draw_policy(target) {
            dissonance_core::models::DrawPolicy::All => DrawTool::Pen,
            dissonance_core::models::DrawPolicy::Laser => DrawTool::Laser,
            dissonance_core::models::DrawPolicy::Off => return,
        };
        app.draw_target = Some(target.to_string());
        app.draw_current.clear();
    }
}

/// Drawing on `target`'s live in this picture (the stage or a window): the
/// tool counts here only when it's on this live; a tool taken here moves
/// to it. True when the pointer was used for drawing.
pub(crate) fn annotate(app: &mut DissonanceApp, ui: &mut Ui, tile: Rect, img: Rect, target: &str, local: bool) -> bool {
    let here = app.draw_target.as_deref() == Some(target);
    let saved = (!here).then_some(app.draw_tool);
    if !here {
        app.draw_tool = DrawTool::Off;
    }
    let used = annotate_here(app, ui, tile, img, target, local);
    if app.draw_tool != DrawTool::Off {
        app.draw_target = Some(target.to_string());
    } else if let Some(tool) = saved {
        // Nothing taken here: the other picture keeps its tool.
        app.draw_tool = tool;
    }
    used
}

/// A stroke the others see while I draw it.
#[derive(Debug, Clone)]
pub struct LiveStroke {
    pub target: String,
    pub id: String,
    /// How many of its points went out.
    pub sent: usize,
    pub at: std::time::Instant,
}

/// How often the new points of a stroke being drawn go out: about once a frame.
const LIVE_EVERY: std::time::Duration = std::time::Duration::from_millis(16);

fn new_stroke_id() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    format!("{}-{}", dissonance_core::store::unix_ms(), N.fetch_add(1, Ordering::Relaxed))
}

/// Sends the points of the stroke being drawn that haven't gone out yet, at most once a frame:
/// the others see it as it is drawn, not when the button goes up.
fn send_live(app: &mut DissonanceApp, target: &str) {
    if app.draw_current.is_empty() {
        return;
    }
    let live = match app.draw_live.take() {
        Some(l) if l.target == target => l,
        // A stroke left on another live (the tool moved): the others drop it.
        other => {
            if let Some(old) = other {
                let _ = app.cmd_tx.send(Cmd::VoiceDrawErase { target: old.target, ids: vec![old.id] });
            }
            LiveStroke { target: target.to_string(), id: new_stroke_id(), sent: 0, at: std::time::Instant::now() - LIVE_EVERY }
        }
    };
    let ready = live.sent < app.draw_current.len() && live.at.elapsed() >= LIVE_EVERY;
    if !ready {
        app.draw_live = Some(live);
        return;
    }
    let laser = app.draw_tool == DrawTool::Laser;
    let stroke = DrawStroke {
        id: live.id.clone(),
        points: app.draw_current[live.sent..].to_vec(),
        color: app.draw_color.clone(),
        width: if laser { 4.0 } else { 3.0 },
        is_laser: laser,
        created_at: dissonance_core::store::unix_ms(),
        author: String::new(),
        live: false,
    };
    let _ = app.cmd_tx.send(Cmd::VoiceDrawLive { target: target.to_string(), stroke, from: live.sent });
    app.draw_live = Some(LiveStroke { sent: app.draw_current.len(), at: std::time::Instant::now(), ..live });
}

/// The stroke being drawn was dropped (Esc, another tool, the pen put away): the others drop
/// what they saw of it.
fn drop_live(app: &mut DissonanceApp) {
    if app.draw_current.is_empty() {
        if let Some(old) = app.draw_live.take() {
            let _ = app.cmd_tx.send(Cmd::VoiceDrawErase { target: old.target, ids: vec![old.id] });
        }
    }
}

/// Toolbar + pointer capture on the focused share; true when the pointer
/// was used for drawing (so the tile doesn't treat it as a focus click).
fn annotate_here(app: &mut DissonanceApp, ui: &mut Ui, tile: Rect, img: Rect, target: &str, _local: bool) -> bool {
    // Shortcuts like the web: Ctrl+P pen, Ctrl+L laser, E eraser, Ctrl+Z
    // undo, Esc off. E and Ctrl+Z only while no text field is being typed in.
    let typing = ui.ctx().wants_keyboard_input();
    let mut undo = false;
    // Who may draw here, as the person sharing chose.
    let policy = app.store.draw_policy(target);
    let pen_ok = policy.allows(false);
    ui.ctx().input_mut(|i| {
        if pen_ok && i.consume_key(egui::Modifiers::COMMAND, egui::Key::P) {
            app.draw_tool = if app.draw_tool == DrawTool::Pen { DrawTool::Off } else { DrawTool::Pen };
        }
        if policy.allows(true) && i.consume_key(egui::Modifiers::COMMAND, egui::Key::L) {
            app.draw_tool = if app.draw_tool == DrawTool::Laser { DrawTool::Off } else { DrawTool::Laser };
        }
        if app.draw_tool != DrawTool::Off && !typing {
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z) {
                undo = true;
            }
            if pen_ok && i.consume_key(egui::Modifiers::NONE, egui::Key::E) {
                app.draw_tool = DrawTool::Eraser;
                app.draw_current.clear();
            }
        }
        if app.draw_tool != DrawTool::Off && i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
            app.draw_tool = DrawTool::Off;
            app.draw_current.clear();
        }
    });
    if undo {
        if let Some(last) = my_ink(app, target).pop() {
            erase(app, target, vec![last]);
        }
    }
    // The choice changed under a tool it no longer allows.
    match (policy, app.draw_tool) {
        (dissonance_core::models::DrawPolicy::Off, DrawTool::Pen | DrawTool::Laser | DrawTool::Eraser) => {
            app.draw_tool = DrawTool::Off;
            app.draw_current.clear();
        }
        (dissonance_core::models::DrawPolicy::Laser, DrawTool::Pen | DrawTool::Eraser) => {
            app.draw_tool = DrawTool::Laser;
            app.draw_current.clear();
        }
        _ => {}
    }

    drop_live(app);
    let mut used = false;
    if app.draw_tool == DrawTool::Eraser {
        // The eraser: a round tip; whatever of mine it passes over goes.
        let resp = ui.interact(img.intersect(tile), ui.id().with(("draw", target)), Sense::drag());
        if let Some(pos) = resp.hover_pos().or(resp.interact_pointer_pos()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
            let painter = ui.painter_at(img);
            painter.circle_filled(pos, ERASER_RADIUS, Color32::from_white_alpha(30));
            painter.circle_stroke(pos, ERASER_RADIUS, Stroke::new(3.0_f32, Color32::from_black_alpha(150)));
            painter.circle_stroke(pos, ERASER_RADIUS, Stroke::new(1.5_f32, Color32::WHITE));
        }
        if let Some(pos) = resp.interact_pointer_pos() {
            if resp.is_pointer_button_down_on() || resp.dragged() {
                let ids = ink_under(&app.store.drawings(target), &my_id(app), pos, ERASER_RADIUS, img);
                erase(app, target, ids);
                used = true;
            }
        }
    } else if app.draw_tool != DrawTool::Off {
        let resp = ui.interact(img.intersect(tile), ui.id().with(("draw", target)), Sense::drag());
        let resp = resp.on_hover_cursor(egui::CursorIcon::Crosshair);
        if let Some(pos) = resp.interact_pointer_pos() {
            if resp.drag_started() || resp.dragged() {
                let pt = DrawPoint {
                    x: ((pos.x - img.left()) / img.width()).clamp(0.0, 1.0),
                    y: ((pos.y - img.top()) / img.height()).clamp(0.0, 1.0),
                };
                if app.draw_current.last().is_none_or(|l| (l.x - pt.x).abs() > 0.002 || (l.y - pt.y).abs() > 0.002) {
                    app.draw_current.push(pt);
                }
                send_live(app, target);
                used = true;
            }
        }
        if resp.drag_stopped() && !app.draw_current.is_empty() {
            let laser = app.draw_tool == DrawTool::Laser;
            let id = app.draw_live.take().filter(|l| l.target == target).map_or_else(new_stroke_id, |l| l.id);
            let stroke = DrawStroke {
                id,
                points: std::mem::take(&mut app.draw_current),
                color: app.draw_color.clone(),
                width: if laser { 4.0 } else { 3.0 },
                is_laser: laser,
                created_at: dissonance_core::store::unix_ms(),
                author: String::new(),
                live: false,
            };
            let _ = app.cmd_tx.send(Cmd::VoiceDraw { target: target.to_string(), stroke });
            used = true;
        }
    }

    // Floating toolbar, top center of the tile, while a tool is in hand
    // (web `ScreenShareAnnotation`: the corner "Draw" key starts the pen).
    if app.draw_tool == DrawTool::Off {
        drop_live(app);
        return used;
    }
    draw_toolbar(app, ui, tile, target);
    drop_live(app);
    used
}

/// The web's drawing colors, so strokes look the same on both clients.
pub(crate) const DRAW_COLORS: [&str; 6] = ["#FF6B6E", "#F4B942", "#35C98A", "#7667F5", "#4FB8DC", "#FFFFFF"];

/// The drawing toolbar: Laser | Pen | Eraser, the colors, undo, erase mine,
/// show/hide, stop. It hangs under the corner keys, right-aligned, with a
/// caret on the "Draw" key it came from (two rows when the live is narrow).
fn draw_toolbar(app: &mut DissonanceApp, ui: &mut Ui, tile: Rect, target: &str) {
    let accent = crate::theme::pal().accent;
    let font = theme::strong_font(12.0);
    let tools = [
        (DrawTool::Laser, icons::SPARKLES, t("draw.laser"), t("draw.laserTip")),
        (DrawTool::Pen, icons::PENCIL, t("draw.pen"), t("draw.penTip")),
        (DrawTool::Eraser, icons::ERASER, t("draw.eraser"), t("draw.eraserTip")),
    ];
    let labels: Vec<_> = tools.iter().map(|(_, _, l, _)| ui.painter().layout_no_wrap(l.to_string(), font.clone(), Color32::WHITE)).collect();
    let tool_w: Vec<f32> = labels.iter().map(|g| 10.0 + 15.0 + 6.0 + g.size().x + 10.0).collect();
    let group_w = 2.0 + tool_w.iter().sum::<f32>() + 2.0;
    let divider = 9.0;
    let swatches_w = 6.0 + 6.0 * 14.0 + 5.0 * 7.0 + 6.0;
    let keys_w = 4.0 * 30.0 + 3.0 * 2.0;
    let tail_w = swatches_w + divider + keys_w;
    let one_row = 4.0 + group_w + divider + tail_w + 4.0;
    let fits = one_row <= tile.width() - 24.0;
    let (width, height) = if fits { (one_row, 38.0) } else { (4.0 + group_w.max(tail_w) + 4.0, 38.0 + 34.0) };

    // Under the "Draw" key when it's on this live; else where it would be:
    // under the row of corner keys (32 px high, 12 px from the top).
    let key = app.draw_key_at.as_ref().filter(|(who, r)| who == target && tile.contains(r.center())).map(|(_, r)| *r);
    let top = key.map_or(tile.top() + 12.0 + 32.0 + 10.0, |k| k.bottom() + 10.0);
    let bar = Rect::from_min_size(egui::pos2(tile.right() - 12.0 - width, top), Vec2::new(width, height));
    let fill = crate::theme::alpha(crate::theme::pal().overlay, 219);
    let painter = ui.painter().clone();
    painter.add(egui::Shadow { offset: [0, 10], blur: 28, spread: 0, color: Color32::from_black_alpha(115) }.as_shape(bar, crate::theme::cr(13)));
    if let Some(k) = key {
        // The caret, pointing up at the key.
        let x = k.center().x.clamp(bar.left() + 16.0, bar.right() - 16.0);
        painter.add(egui::Shape::convex_polygon(
            vec![egui::pos2(x, bar.top() - 7.0), egui::pos2(x + 8.0, bar.top() + 1.0), egui::pos2(x - 8.0, bar.top() + 1.0)],
            fill,
            Stroke::NONE,
        ));
    }
    painter.rect(bar, crate::theme::cr(13), fill, Stroke::new(1.0_f32, Color32::from_white_alpha(20)), StrokeKind::Inside);
    // Swallow clicks on the bar's gaps so they don't draw.
    let _ = ui.interact(bar, ui.id().with(("draw_bar", target)), Sense::click_and_drag());

    // Row 1 (or the only row): the tools, right-aligned when on their own.
    let mid = bar.top() + 19.0;
    let mut x = if fits { bar.left() + 4.0 } else { bar.right() - 4.0 - group_w };
    let group = Rect::from_min_size(egui::pos2(x, mid - 17.0), Vec2::new(group_w, 34.0));
    painter.rect_filled(group, crate::theme::cr(11), Color32::from_white_alpha(15));
    x += 2.0;
    let policy = app.store.draw_policy(target);
    for ((tool, icon, _, tip), (label, w)) in tools.iter().zip(labels.into_iter().zip(tool_w)) {
        let r = Rect::from_min_size(egui::pos2(x, mid - 15.0), Vec2::new(w, 30.0));
        // Pen and eraser are off where only the laser is allowed.
        let enabled = policy.allows(*tool == DrawTool::Laser);
        let resp = ui.interact(r, ui.id().with(("draw_tool", target, *tool as u8)), if enabled { Sense::click() } else { Sense::hover() });
        let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(*tip) } else { resp.tip(t("draw.onlyLaser")) };
        let on = app.draw_tool == *tool;
        if on {
            painter.rect_filled(r, crate::theme::cr(9), accent);
        } else if enabled && resp.hovered() {
            painter.rect_filled(r, crate::theme::cr(9), Color32::from_white_alpha(25));
        }
        let color = if on {
            Color32::WHITE
        } else if enabled {
            crate::theme::pal().text_normal
        } else {
            crate::theme::pal().text_normal.gamma_multiply(0.35)
        };
        painter.text(egui::pos2(r.left() + 10.0 + 7.5, mid), Align2::CENTER_CENTER, *icon, FontId::proportional(15.0), color);
        painter.galley_with_override_text_color(egui::pos2(r.left() + 10.0 + 15.0 + 6.0, mid - label.size().y / 2.0), label, color);
        if enabled && resp.clicked() {
            app.draw_tool = *tool;
            app.draw_current.clear();
        }
        x += w;
    }
    x += 2.0;
    let rule = |x: f32, mid: f32| painter.rect_filled(Rect::from_center_size(egui::pos2(x + divider / 2.0, mid), Vec2::new(1.0, 18.0)), 0, Color32::from_white_alpha(31));
    // Row 2 when narrow: the colours and keys, right-aligned.
    let (mut x, mid) = if fits {
        rule(x, mid);
        (x + divider, mid)
    } else {
        (bar.right() - 4.0 - tail_w, mid + 34.0)
    };
    x += 6.0;
    for hex in DRAW_COLORS {
        let c = theme::parse_hex(hex).unwrap_or(Color32::WHITE);
        let r = Rect::from_min_size(egui::pos2(x, mid - 7.0), Vec2::splat(14.0));
        let resp = ui
            .interact(r.expand(3.0), ui.id().with(("draw_color", target, hex)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .tip(tf("draw.colorOf", &[("color", hex)]));
        let radius = if resp.hovered() { 7.7 } else { 7.0 };
        painter.circle_filled(r.center(), radius, c);
        if app.draw_color.eq_ignore_ascii_case(hex) {
            painter.circle_stroke(r.center(), radius + 1.0, Stroke::new(2.0_f32, crate::theme::pal().rail));
            painter.circle_stroke(r.center(), radius + 3.0, Stroke::new(2.0_f32, c));
        } else {
            painter.circle_stroke(r.center(), radius - 0.5, Stroke::new(1.0_f32, Color32::from_black_alpha(64)));
        }
        if resp.clicked() {
            app.draw_color = hex.into();
            // A colour is for drawing: the eraser goes back to the pen.
            if app.draw_tool == DrawTool::Eraser {
                app.draw_tool = DrawTool::Pen;
            }
        }
        x += 14.0 + 7.0;
    }
    x += -7.0 + 6.0;
    rule(x, mid);
    x += divider;
    let mine = my_ink(app, target);
    let (eye, eye_tip) = if app.draw_visible { (icons::EYE, t("draw.hide")) } else { (icons::EYE_OFF, t("draw.show")) };
    let keys = [
        (icons::UNDO_2, t("draw.undoTip"), !mine.is_empty()),
        (icons::TRASH_2, t("draw.clearMine"), !mine.is_empty()),
        (eye, eye_tip, true),
        (icons::X, t("draw.stopTip"), true),
    ];
    for (i, (icon, tip, enabled)) in keys.into_iter().enumerate() {
        let r = Rect::from_min_size(egui::pos2(x, mid - 15.0), Vec2::splat(30.0));
        let resp = ui.interact(r, ui.id().with(("draw_key", target, i)), if enabled { Sense::click() } else { Sense::hover() }).tip(tip);
        let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
        let color = if !enabled {
            crate::theme::pal().text_muted.gamma_multiply(0.35)
        } else if resp.hovered() {
            painter.rect_filled(r, crate::theme::cr(9), Color32::from_white_alpha(25));
            crate::theme::pal().text
        } else {
            crate::theme::pal().text_muted
        };
        painter.text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(15.0), color);
        if enabled && resp.clicked() {
            match i {
                0 => erase(app, target, mine.last().cloned().into_iter().collect()),
                1 => erase(app, target, mine.clone()),
                2 => app.draw_visible = !app.draw_visible,
                _ => {
                    app.draw_tool = DrawTool::Off;
                    app.draw_current.clear();
                }
            }
        }
        x += 32.0;
    }
}

#[cfg(test)]
mod eraser_tests {
    use super::*;

    fn line(id: &str, author: &str, laser: bool) -> DrawStroke {
        DrawStroke {
            id: id.into(),
            points: vec![DrawPoint { x: 0.1, y: 0.5 }, DrawPoint { x: 0.9, y: 0.5 }],
            color: "#FF6B6E".into(),
            width: 3.0,
            is_laser: laser,
            created_at: 0,
            author: author.into(),
            live: false,
        }
    }

    #[test]
    fn the_eraser_takes_only_my_pen_strokes_near_the_tip() {
        let img = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(100.0, 100.0));
        let strokes = [line("a", "me", false), line("b", "bruno", false), line("l", "me", true)];
        // Halfway along the line, far from both of its points.
        assert_eq!(ink_under(&strokes, "me", egui::pos2(50.0, 55.0), 8.0, img), vec!["a".to_string()]);
        assert!(ink_under(&strokes, "me", egui::pos2(50.0, 70.0), 8.0, img).is_empty());
    }
}

/// Uploads changed frames; drops textures for tiles that went away.
pub(crate) fn sync_video_textures(app: &mut DissonanceApp, ctx: &Context, tiles: &[VideoTile]) {
    app.video_textures.retain(|id, _| tiles.iter().any(|t| &t.id == id));
    for tile in tiles {
        if tile.rgba.len() != (tile.width * tile.height * 4) as usize {
            continue;
        }
        if app.video_textures.get(&tile.id).is_some_and(|(seq, _)| *seq == tile.seq) {
            continue;
        }
        let image = egui::ColorImage::from_rgba_unmultiplied([tile.width as usize, tile.height as usize], &tile.rgba);
        let opts = egui::TextureOptions::LINEAR;
        match app.video_textures.get_mut(&tile.id) {
            Some((seq, tex)) => {
                tex.set(image, opts);
                *seq = tile.seq;
            }
            None => {
                let tex = ctx.load_texture(format!("video:{}", tile.id), image, opts);
                app.video_textures.insert(tile.id.clone(), (tile.seq, tex));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Controls
// ---------------------------------------------------------------------------

pub(crate) const ROUND: f32 = 44.0;

/// The bar under the stage: the keys grouped in a box, then "Leave".
fn controls(app: &mut DissonanceApp, ui: &mut Ui, s: &dissonance_core::store::VoiceSession) {
    let p = theme::pal();
    // Watching someone else's live on the stage: a way to stop, apart from
    // the call keys (web `stop-watching-key`).
    // While a TV plays it, the live is not received here: its notice is on the stage.
    let on_tv = app.store.cast().casting_sharer().map(str::to_string);
    let watched = app.focused_tile.as_ref().and_then(|f| {
        app.store.video.tiles().into_iter().find(|t| &t.id == f && t.kind == TileKind::Screen && !t.local).map(|t| t.user_id).or_else(|| {
            on_tv.filter(|u| f == &format!("live:{u}"))
        })
    });
    // No "Leave" here: on a computer you leave from the voice panel in the
    // sidebar (web: the bar's leave key is phone-only).
    let group_w = keys_width(s, watched.is_some(), cast_offered(app, s)) + 12.0;
    let area = ui.max_rect();
    let left = area.center().x - group_w / 2.0;
    let group = Rect::from_min_size(egui::pos2(left, area.center().y - 28.0), Vec2::new(group_w, 56.0));
    ui.painter().rect(group, crate::theme::cr(16), p.rail_bg, Stroke::new(1.0_f32, p.surface), StrokeKind::Inside);
    let mut keys_ui = ui.new_child(UiBuilder::new().max_rect(group.shrink(6.0)).layout(Layout::left_to_right(Align::Center)));
    keys_ui.spacing_mut().item_spacing.x = 6.0;
    call_keys(app, &mut keys_ui, s, watched);
}

/// Width of the call keys (mic, sound, camera, share, soundboard, and
/// "Cast to TV" and "Stop watching" after a line).
fn keys_width(s: &dissonance_core::store::VoiceSession, watched: bool, cast: bool) -> f32 {
    let after = if watched { 1.0 + if cast { 1.0 } else { 0.0 } } else { 0.0 };
    let keys = 3.0 + if s.can_video { 2.0 } else { 0.0 } + after;
    keys * ROUND + (keys - 1.0) * 6.0 + if watched { 7.0 } else { 0.0 }
}

/// The server offers Cast, and the call is not encrypted (the TV has no key).
fn cast_offered(app: &DissonanceApp, s: &dissonance_core::store::VoiceSession) -> bool {
    app.store.cast().app_id.is_some() && !app.store.has_e2ee_key(&s.channel_id)
}

/// The call keys, left to right (the bar's and the stage's).
fn call_keys(app: &mut DissonanceApp, ui: &mut Ui, s: &dissonance_core::store::VoiceSession, watched: Option<String>) {
    let p = theme::pal();
    if s.can_speak {
        // Push-to-talk: the key lights up while the mic is open, and says which key to hold.
        let talk_key = app.store.key_settings().talk.filter(|_| !s.muted);
        let hold = talk_key.as_ref().map(|k| tf("voice.pttHold", &[("key", &super::keybind::label(k))]));
        let (icon, tone, tip) = match &hold {
            _ if s.muted => (icons::MIC_OFF, Tone::Danger, t("userbar.unmute")),
            Some(hold) if dissonance_core::keys::talking() => (icons::MIC, Tone::Active, hold.as_str()),
            Some(hold) => (icons::MIC, Tone::Normal, hold.as_str()),
            None => (icons::MIC, Tone::Normal, t("userbar.mute")),
        };
        if hold.is_some() {
            // The key is followed on another thread: look again soon.
            crate::widgets::repaint_in(ui.ctx(), std::time::Duration::from_millis(50));
        }
        if ui.add(IconButton::new(icon, tip).key().tone(tone)).clicked() {
            let _ = app.cmd_tx.send(Cmd::VoiceMute { muted: !s.muted });
        }
    } else {
        ui.add_enabled(false, IconButton::new(icons::MIC_OFF, t("call.listenOnly")).key());
    }
    let (icon, tone, tip) =
        if s.deafened { (icons::HEADPHONE_OFF, Tone::Danger, t("userbar.undeafen")) } else { (icons::HEADPHONES, Tone::Normal, t("userbar.deafen")) };
    if ui.add(IconButton::new(icon, tip).key().tone(tone)).clicked() {
        let _ = app.cmd_tx.send(Cmd::VoiceDeafen { deafened: !s.deafened });
    }
    if s.can_video {
        camera_button(app, ui, s.camera, true);
        if s.screen_share == ShareState::On {
            live_key(app, ui);
        } else {
            share_button(app, ui, s.screen_share, true);
        }
    }
    if dissonance_core::dm_call::conversation_of(&s.channel_id).is_some() {
        // A call with a friend: no server soundboard; hanging up is one of the keys.
        if ui.add(IconButton::new(icons::PHONE_OFF, t("dmCall.hangUp")).key().tone(Tone::Danger)).clicked() {
            let _ = app.cmd_tx.send(Cmd::VoiceLeave);
            app.call_view = false;
        }
    } else {
        super::soundboard::button(app, ui, true);
    }
    if let Some(user_id) = watched {
        let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 28.0), Sense::hover());
        ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0_f32, p.border));
        if cast_offered(app, s) {
            cast_key(app, ui, &user_id);
        }
        if ui.add(IconButton::new(icons::EYE_OFF, t("watch.stop")).key().tone(Tone::Danger)).clicked() {
            let _ = app.cmd_tx.send(Cmd::WatchLive { user_id, watch: false });
            app.focused_tile = None;
        }
    }
}

/// Cast `sharer`'s live to a TV (web `screen-cast` key): a menu of the TVs
/// found on the network; while casting (or connecting), stops it.
fn cast_key(app: &mut DissonanceApp, ui: &mut Ui, sharer: &str) {
    let cast = app.store.cast();
    let connecting = matches!(cast.link, CastLink::Connecting { .. });
    let here = cast.casting_sharer() == Some(sharer);
    let device = cast.device_name().map(str::to_string).unwrap_or_else(|| t("screenCast.deviceFallback").to_string());
    let (tone, tip) = if connecting {
        (Tone::Active, tf("screenCast.connecting", &[("device", &device)]))
    } else if here {
        (Tone::Active, t("screenCast.stop").to_string())
    } else {
        (Tone::Normal, t("screenCast.start").to_string())
    };
    let resp = ui.add(IconButton::new(icons::CAST, &tip).key().tone(tone));
    let popup = ui.make_persistent_id("cast_menu");
    if resp.clicked() {
        if connecting || here {
            let _ = app.cmd_tx.send(Cmd::CastStop);
        } else {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
    }
    theme::themed(|| egui::popup::popup_above_or_below_widget(
        ui,
        popup,
        &resp,
        egui::AboveOrBelow::Above,
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_width(260.0);
            widgets::menu_heading(ui, t("screenCast.start"));
            if cast.devices.is_empty() {
                ui.add(egui::Label::new(theme::muted(t("screenCast.noDevices"))).wrap());
                // TVs show up while the menu is open.
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
            }
            for device in &cast.devices {
                if ui.add(widgets::MenuItem::new(&device.name).icon(icons::CAST)).clicked() {
                    let _ = app.cmd_tx.send(Cmd::CastStart { device_id: device.id.clone(), sharer_id: sharer.to_string() });
                }
            }
        },
    ));
}

/// Where the live's picture would be while a TV plays it: this app is not
/// receiving it, and says where it went and how to stop (web `ScreenCastNotice`).
fn cast_notice(app: &mut DissonanceApp, ui: &mut Ui, rect: Rect) {
    let p = theme::pal();
    let compact = rect.height() < 200.0;
    let (glyph, size, button_h, gap) = if compact { (20.0, 12.0, 26.0, 8.0) } else { (32.0, 14.0, 32.0, 12.0) };
    let painter = ui.painter_at(rect.expand(2.0));
    painter.rect(rect, crate::theme::cr(16), p.rail, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);

    let device = app.store.cast().device_name().map(str::to_string).unwrap_or_else(|| t("screenCast.deviceFallback").to_string());
    let mut job = egui::text::LayoutJob::simple(tf("screenCast.casting", &[("device", &device)]), theme::strong_font(size), p.text, (rect.width() - 48.0).clamp(80.0, 448.0));
    job.halign = Align::Center;
    let text = ui.painter().layout_job(job);
    let label = ui.painter().layout_no_wrap(t("screenCast.stop").to_string(), theme::strong_font(12.0), p.text);

    let total = glyph + gap + text.size().y + gap + button_h;
    let cx = rect.center().x;
    let mut y = rect.center().y - total / 2.0;
    painter.text(egui::pos2(cx, y + glyph / 2.0), Align2::CENTER_CENTER, icons::CAST, FontId::proportional(glyph), p.accent);
    y += glyph + gap;
    let text_h = text.size().y;
    painter.galley(egui::pos2(cx, y), text, p.text);
    y += text_h + gap;

    let button = Rect::from_center_size(egui::pos2(cx, y + button_h / 2.0), Vec2::new(label.size().x + 24.0, button_h));
    let resp = ui.interact(button, ui.id().with("cast_notice_stop"), Sense::click());
    let (fill, fg) = if resp.hovered() { (p.hover_bg, Color32::WHITE) } else { (p.surface, p.text) };
    painter.rect_filled(button, crate::theme::cr(10), fill);
    let label_size = label.size();
    painter.galley_with_override_text_color(button.center() - label_size / 2.0, label, fg);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        let _ = app.cmd_tx.send(Cmd::CastStop);
    }
}

/// While I'm live (web `live-options-key`): purple, not red, since it opens
/// the live's options rather than stopping anything.
fn live_key(app: &mut DissonanceApp, ui: &mut Ui) {
    let accent = crate::theme::pal().accent;
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(ROUND), Sense::click());
    let popup = ui.make_persistent_id("call_live_options");
    let open = ui.memory(|m| m.is_popup_open(popup));
    let (fill, fg) = if open {
        (accent, crate::theme::pal().accent_text)
    } else if resp.hovered() {
        (accent.gamma_multiply(0.3), Color32::WHITE)
    } else {
        (accent.gamma_multiply(0.2), crate::theme::pal().text_brand)
    };
    let ring = if open { Color32::TRANSPARENT } else { accent.gamma_multiply(0.6) };
    ui.painter().rect(r, crate::theme::cr(12), fill, Stroke::new(1.0_f32, ring), StrokeKind::Inside);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::MONITOR_COG, FontId::proportional(20.0), fg);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("share.options"));
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    theme::themed(|| super::user_panel::live_options_popup(app, ui, popup, &resp));
}

/// Camera toggle: off → device menu, starting → cancel, on → turn off.
/// `round` is the call-stage style, else the wide sidebar button.
pub fn camera_button(app: &mut DissonanceApp, ui: &mut Ui, state: ShareState, round: bool) {
    let (icon, tone, tip) = match state {
        ShareState::Off => (icons::VIDEO_OFF, Tone::Normal, t("call.cameraOn")),
        ShareState::Starting => (icons::VIDEO, Tone::Active, t("call.cameraOpening")),
        ShareState::On => (icons::VIDEO, Tone::Go, t("call.cameraOff")),
    };
    let resp = if round {
        ui.add(IconButton::new(icon, tip).key().tone(tone))
    } else {
        ui.add(super::user_panel::wide(icon, tip, tone))
    };
    let popup = ui.make_persistent_id(("camera_menu", round));
    if resp.clicked() {
        match state {
            ShareState::Off => {
                app.cameras = None;
                ui.memory_mut(|m| m.toggle_popup(popup));
            }
            _ => {
                let _ = app.cmd_tx.send(Cmd::VoiceCamera { enabled: false, device: None });
            }
        }
    }
    theme::themed(|| egui::popup::popup_above_or_below_widget(
        ui,
        popup,
        &resp,
        egui::AboveOrBelow::Above,
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_width(260.0);
            widgets::menu_heading(ui, t("settings.voice.camera"));
            let cams = app.cameras.get_or_insert_with(dissonance_core::media::list_cameras).clone();
            if cams.is_empty() {
                ui.label(theme::muted(t("call.noCamera")));
            }
            for cam in cams {
                if ui.add(widgets::MenuItem::new(&cam.name).icon(icons::VIDEO)).clicked() {
                    let _ = app.cmd_tx.send(Cmd::VoiceCamera { enabled: true, device: Some(cam) });
                }
            }
        },
    ));
}

/// Screen share toggle: off → "Share your screen" picker, starting →
/// cancel, on → stop.
pub fn share_button(app: &mut DissonanceApp, ui: &mut Ui, state: ShareState, round: bool) {
    let (icon, tone, tip) = match state {
        ShareState::Off => (icons::SCREEN_SHARE, Tone::Normal, t("call.shareScreen")),
        ShareState::Starting => (icons::SCREEN_SHARE, Tone::Active, t("call.shareStartingCancel")),
        ShareState::On => (icons::SCREEN_SHARE_OFF, Tone::Danger, t("call.stopShare")),
    };
    let resp = if round {
        ui.add(IconButton::new(icon, tip).key().tone(tone))
    } else {
        ui.add(super::user_panel::wide(icon, tip, tone))
    };
    if resp.clicked() {
        match state {
            // Wayland/macOS: the OS dialog is the picker, open it directly
            // rather than a menu with a single "system picker" entry.
            ShareState::Off if dissonance_core::media::picker_only() => {
                let source = ShareSource { kind: ShareKind::SystemPicker, id: 0, title: t("share.screen").into() };
                let _ = app.cmd_tx.send(Cmd::VoiceScreenShare { source: Some(source) });
            }
            ShareState::Off => super::share_picker::open(app, ui.ctx(), false),
            _ => {
                let _ = app.cmd_tx.send(Cmd::VoiceScreenShare { source: None });
            }
        }
    }
}

/// "Switch screen or window" while live: the OS picker where that's the
/// only way, else our picker in switch mode.
pub fn switch_share_source(app: &mut DissonanceApp, ctx: &Context) {
    if dissonance_core::media::picker_only() {
        let source = ShareSource { kind: ShareKind::SystemPicker, id: 0, title: t("share.screen").into() };
        let _ = app.cmd_tx.send(Cmd::VoiceScreenShare { source: Some(source) });
    } else {
        super::share_picker::open(app, ctx, true);
    }
}

// ---------------------------------------------------------------------------
// Call chat
// ---------------------------------------------------------------------------

fn call_chat(app: &mut DissonanceApp, ui: &mut Ui) {
    use dissonance_core::store::{CallChatBody, FileState};
    let p = theme::pal();
    app.store.mark_call_chat_read();
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("call.chat")).font(theme::strong_font(15.0)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add(IconButton::new(icons::X, t("common.close")).size(26.0, 15.0)).clicked() {
                app.call_chat_open = false;
            }
        });
    });
    ui.label(theme::faint(t("call.chatHint")));
    ui.add_space(8.0);

    egui::TopBottomPanel::bottom("call_chat_input")
        .show_separator_line(false)
        .frame(Frame::NONE)
        .show_inside(ui, |ui| {
            Frame::NONE
                .fill(p.surface)
                .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.5)))
                .corner_radius(crate::theme::cr(8))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui.add(IconButton::new(icons::PAPERCLIP, t("call.sendFile")).size(26.0, 15.0)).clicked() {
                            if let Some(path) = rfd::FileDialog::new().pick_file() {
                                let _ = app.cmd_tx.send(Cmd::VoiceSendFile { path });
                            }
                        }
                        let edit = ui.add(
                            egui::TextEdit::singleline(&mut app.call_chat_draft)
                                .frame(false)
                                .hint_text(t("call.messagePlaceholder"))
                                .desired_width(f32::INFINITY),
                        );
                        if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !app.call_chat_draft.trim().is_empty() {
                            let text = std::mem::take(&mut app.call_chat_draft);
                            let _ = app.cmd_tx.send(Cmd::VoiceChat { text });
                            edit.request_focus();
                        }
                    });
                });
        });

    ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
        for item in app.store.call_chat() {
            ui.add_space(6.0);
            let who = if item.mine { t("call.you").to_string() } else { item.display_name.clone() };
            ui.label(RichText::new(who).font(theme::strong_font(13.0)).color(if item.mine { p.accent } else { p.text }));
            match &item.body {
                CallChatBody::Text(t) => {
                    ui.add(egui::Label::new(RichText::new(t).color(p.text)).wrap_mode(egui::TextWrapMode::Wrap));
                }
                CallChatBody::File { name, size, progress, state } => {
                    Frame::NONE.fill(p.surface).corner_radius(crate::theme::cr(8)).inner_margin(Margin::same(8)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(icons::FILE).size(20.0).color(p.text_muted));
                            ui.vertical(|ui| {
                                crate::widgets::cut_label(ui, egui::Label::new(RichText::new(name).font(theme::strong_font(12.0)).color(p.link)).truncate());
                                if let Some(sz) = size {
                                    ui.label(RichText::new(super::human_size(*sz)).size(11.0).color(p.text_faint));
                                }
                            });
                        });
                        match state {
                            FileState::Sending | FileState::Receiving => {
                                ui.add(egui::ProgressBar::new(*progress).desired_height(6.0).fill(p.accent));
                            }
                            FileState::Sent => {
                                ui.label(theme::faint(t("call.fileSent")));
                            }
                            FileState::Received(path) => {
                                ui.horizontal(|ui| {
                                    if dissonance_core::room_data::safe_to_open(path) && ui.small_button(t("call.open")).clicked() {
                                        super::open_path(path);
                                    }
                                    if let Some(dir) = path.parent() {
                                        if ui.small_button(format!("{} {}", icons::FOLDER_OPEN, t("call.showInFolder"))).clicked() {
                                            super::open_path(dir);
                                        }
                                    }
                                });
                            }
                            FileState::Failed(e) => {
                                ui.label(RichText::new(tf("call.failed", &[("error", &e.to_string())])).small().color(p.red));
                            }
                        }
                    });
                }
            }
        }
    });
}

/// Per-channel E2EE passphrase dialog (opened from the channel's menu).
pub fn key_dialog(app: &mut DissonanceApp, ctx: &Context) {
    let Some((channel_id, name, mut draft)) = app.key_dialog.take() else { return };
    let has_key = app.store.has_e2ee_key(&channel_id);
    let p = theme::pal();
    let mut done = false;
    let modal = egui::Modal::new(egui::Id::new("e2ee_dialog"))
        .frame(Frame::NONE.fill(p.surface).corner_radius(crate::theme::cr(16)).inner_margin(Margin::same(24)).stroke(Stroke::new(1.0_f32, p.border)))
        .show(ctx, |ui| {
            ui.set_width(420.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(icons::LOCK).size(22.0).color(p.green));
                ui.label(RichText::new(tf("call.encryptTitle", &[("channel", name.trim_start_matches('#'))])).font(theme::strong_font(20.0)));
            });
            ui.add_space(8.0);
            ui.add(egui::Label::new(RichText::new(t("call.encryptBody")).color(p.text_muted)).wrap_mode(egui::TextWrapMode::Wrap));
            ui.add_space(12.0);
            ui.label(RichText::new(t("call.passphrase").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
            let edit = ui.add(
                egui::TextEdit::singleline(&mut draft)
                    .password(true)
                    .hint_text(t(if has_key { "call.newPassphrase" } else { "call.passphrase" }))
                    .margin(Margin::symmetric(10, 8))
                    .desired_width(f32::INFINITY),
            );
            edit.request_focus();
            if !draft.is_empty() && draft.chars().count() < 12 {
                ui.label(RichText::new(t("call.passphraseWeak")).small().color(p.yellow));
            }
            ui.add_space(4.0);
            ui.label(theme::faint(t("call.passphraseStored")));
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if has_key && ui.add(Btn::new(t("call.remove"), Kind::DangerText)).clicked() {
                    let _ = app.cmd_tx.send(Cmd::SetChannelKey { channel_id: channel_id.clone(), passphrase: None });
                    done = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let ok = !draft.trim().is_empty();
                    let save = egui::Button::new(RichText::new(t("common.save")).color(p.accent_text)).fill(p.accent).min_size(Vec2::new(90.0, 34.0));
                    if (ui.add_enabled(ok, save).clicked() || (enter && ok)) && !done {
                        let _ = app.cmd_tx.send(Cmd::SetChannelKey { channel_id: channel_id.clone(), passphrase: Some(draft.clone()) });
                        done = true;
                    }
                    if ui.add(Btn::secondary(t("common.cancel"))).clicked() {
                        done = true;
                    }
                });
            });
        });
    if !done && !modal.should_close() {
        app.key_dialog = Some((channel_id, name, draft));
    }
}
