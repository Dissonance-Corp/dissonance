//! "Stream": the Electron app's picker (`desktop/screen-picker.html`)
//! — Screens / Windows tabs with counts, thumbnails in a grid (accent ring
//! and ✓ on the chosen one, double-click streams it), and a bottom bar with
//! the sound switch, Cancel and Stream. Native adds quality and frame rate
//! there, and keeps a window's own sound (WASAPI per-process loopback;
//! Electron can only send a whole screen's). Also used to switch what a
//! running share shows. Where the OS has its own picker (Wayland, macOS)
//! this isn't shown.

use crate::widgets::Tip as _;
use crate::app::DissonanceApp;
use crate::i18n::t;
use crate::widgets;
use crate::{icons, theme};
use dissonance_core::config::{LiveQuality, LiveSettings};
use dissonance_core::media::{ShareKind, ShareSource, Thumbnail};
use dissonance_core::Cmd;
use egui::{Align2, Color32, Context, CornerRadius, FontId, Frame, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, Weak};

type Thumbs = HashMap<usize, Option<Thumbnail>>;

/// Locks past a poisoned mutex (a panicking grab must not kill the picker).
fn lock(m: &Mutex<Thumbs>) -> MutexGuard<'_, Thumbs> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Thumbnail width grabbed per source (cards are ~200–240 px wide).
const THUMB_W: u32 = 320;
/// The Electron grid: `minmax(200px, 1fr)` with 14 px gaps.
const CARD_MIN_W: f32 = 200.0;
const GAP: f32 = 14.0;
/// Side padding of every band (header, tabs, list, bar): `18px`.
const PAD: f32 = 18.0;

pub struct SharePicker {
    sources: Vec<ShareSource>,
    selected: Option<usize>,
    /// Tab shown: screens or windows.
    tab: ShareKind,
    /// A share is running: picking switches what it shows.
    switching: bool,
    /// Filled by the worker as it grabs them (index in `sources`; None =
    /// couldn't be captured, e.g. a minimized window).
    thumbs: Arc<Mutex<Thumbs>>,
    textures: HashMap<usize, egui::TextureHandle>,
}

/// Opens the picker: lists sources now, grabs their thumbnails in the
/// background (one at a time; the list fills in as they come).
pub fn open(app: &mut DissonanceApp, ctx: &Context, switching: bool) {
    let sources = dissonance_core::media::list_share_sources();
    let thumbs: Arc<Mutex<Thumbs>> = Arc::default();
    let weak: Weak<Mutex<Thumbs>> = Arc::downgrade(&thumbs);
    let list = sources.clone();
    let ctx = ctx.clone();
    let spawned = std::thread::Builder::new().name("share-thumbs".into()).spawn(move || {
        for (i, source) in list.iter().enumerate() {
            // Picker closed: stop grabbing.
            if weak.strong_count() == 0 {
                return;
            }
            let thumb = dissonance_core::media::share_thumbnail(source, THUMB_W);
            let Some(map) = weak.upgrade() else { return };
            lock(&map).insert(i, thumb);
            ctx.request_repaint();
        }
    });
    if let Err(e) = spawned {
        tracing::warn!("thumbnail thread failed to start: {e}");
    }
    // Opens on Windows when there's no screen to list.
    let tab = if sources.iter().any(|s| s.kind == ShareKind::Screen) { ShareKind::Screen } else { ShareKind::Window };
    app.share_picker = Some(SharePicker { sources, selected: None, tab, switching, thumbs, textures: HashMap::new() });
}

pub fn dialog(app: &mut DissonanceApp, ctx: &Context) {
    // Screenshot runs: `DISSONANCE_OPEN=share-picker` (with `call:`) opens it
    // once the call is up.
    if crate::shot::Shot::active() && std::env::var("DISSONANCE_OPEN").is_ok_and(|v| v == "share-picker") {
        static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if app.store.voice_session().is_some_and(|s| !s.connecting) && !DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
            open(app, ctx, false);
        }
    }
    let Some(mut picker) = app.share_picker.take() else { return };
    let p = theme::pal();
    // New thumbnails → textures.
    let ready: Vec<(usize, Option<Thumbnail>)> =
        lock(&picker.thumbs).iter().filter(|(i, _)| !picker.textures.contains_key(i)).map(|(i, t)| (*i, t.clone())).collect();
    for (i, thumb) in ready {
        if let Some(t) = thumb {
            let image = egui::ColorImage::from_rgba_unmultiplied([t.width as usize, t.height as usize], &t.rgba);
            let tex = ctx.load_texture(format!("share_thumb:{i}"), image, egui::TextureOptions::LINEAR);
            picker.textures.insert(i, tex);
        }
    }

    let mut close = false;
    let mut share: Option<ShareSource> = None;
    let width = (ctx.screen_rect().width() - 80.0).clamp(560.0, 760.0);
    let m = egui::Modal::new(egui::Id::new("share_picker"))
        .frame(Frame::NONE.fill(p.column).corner_radius(crate::theme::cr(16)).stroke(Stroke::new(1.0_f32, p.border)))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if header(ui, picker.switching) {
                close = true;
            }
            tabs(ui, &mut picker);

            // The chosen tab's grid.
            let list_h = (ctx.screen_rect().height() * 0.85 - 190.0).max(180.0);
            ScrollArea::vertical().max_height(list_h).auto_shrink([false, true]).show(ui, |ui| {
                Frame::NONE.inner_margin(egui::Margin { left: PAD as i8, right: PAD as i8, top: 14, bottom: 16 }).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let group: Vec<usize> = (0..picker.sources.len()).filter(|i| picker.sources[*i].kind == picker.tab).collect();
                    if group.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(28.0);
                            let what = t(if picker.tab == ShareKind::Screen { "picker.noScreen" } else { "picker.noWindow" });
                            ui.label(theme::faint(what));
                            ui.add_space(28.0);
                        });
                    } else if let Some(i) = grid(ui, &mut picker, &group) {
                        share = Some(picker.sources[i].clone());
                    }
                });
            });

            match footer(app, ui, &picker) {
                Some(FooterAction::Cancel) => close = true,
                Some(FooterAction::Stream) => share = picker.selected.map(|i| picker.sources[i].clone()),
                None => {}
            }
            // Enter streams what's selected.
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let Some(i) = picker.selected {
                    share = Some(picker.sources[i].clone());
                }
            }
        });
    if m.should_close() {
        close = true;
    }
    if let Some(source) = share {
        let _ = app.cmd_tx.send(Cmd::VoiceScreenShare { source: Some(source) });
        close = true;
    }
    if !close {
        app.share_picker = Some(picker);
    }
}

/// Icon key, title and subtitle, close (`padding: 16px 18px 12px`). True
/// when closed.
fn header(ui: &mut Ui, switching: bool) -> bool {
    let p = theme::pal();
    let (band, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 66.0), Sense::hover());
    let key = Rect::from_min_size(Pos2::new(band.left() + PAD, band.top() + 16.0), Vec2::splat(38.0));
    ui.painter().rect_filled(key, crate::theme::cr(11), p.accent.gamma_multiply(0.15));
    ui.painter().text(key.center(), Align2::CENTER_CENTER, icons::SCREEN_SHARE, FontId::proportional(19.0), p.accent);
    let x = key.right() + 12.0;
    let title = if switching { t("picker.switchTitle") } else { t("share.stream") };
    ui.painter().text(Pos2::new(x, key.center().y - 9.0), Align2::LEFT_CENTER, title, theme::strong_font(16.0), p.text);
    ui.painter().text(Pos2::new(x, key.center().y + 10.0), Align2::LEFT_CENTER, t("picker.choose"), FontId::proportional(12.5), p.text_faint);
    // Painted, not `put`: `put` would move the layout cursor back up here.
    let close = Rect::from_min_size(Pos2::new(band.right() - PAD - 30.0, key.center().y - 15.0), Vec2::splat(30.0));
    let resp = ui.interact(close, ui.id().with("share_close"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("common.close"));
    if resp.hovered() {
        ui.painter().rect_filled(close, crate::theme::cr(8), p.surface);
    }
    ui.painter().text(close.center(), Align2::CENTER_CENTER, icons::X, FontId::proportional(16.0), if resp.hovered() { p.text } else { p.text_faint });
    resp.clicked()
}

/// Screens / Windows with their counts, on a dark track (`.tabs`).
fn tabs(ui: &mut Ui, picker: &mut SharePicker) {
    let p = theme::pal();
    let (band, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 35.0), Sense::hover());
    let count = |kind| picker.sources.iter().filter(|s| s.kind == kind).count();
    let items = [(ShareKind::Screen, t("picker.screens"), count(ShareKind::Screen)), (ShareKind::Window, t("picker.windows"), count(ShareKind::Window))];
    let galleys: Vec<_> = items
        .iter()
        .map(|(_, label, n)| {
            let l = ui.painter().layout_no_wrap((*label).to_owned(), theme::strong_font(12.5), p.text);
            let c = ui.painter().layout_no_wrap(n.to_string(), theme::strong_font(11.0), p.text_faint);
            (l, c)
        })
        .collect();
    let widths: Vec<f32> = galleys.iter().map(|(l, c)| 12.0 + l.size().x + 6.0 + c.size().x + 12.0).collect();
    let track = Rect::from_min_size(Pos2::new(band.left() + PAD, band.top()), Vec2::new(widths.iter().sum::<f32>() + 6.0, 35.0));
    ui.painter().rect(track, crate::theme::cr(10), p.rail, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
    let mut x = track.left() + 3.0;
    for (((kind, _, _), (label, n)), w) in items.iter().zip(galleys).zip(widths) {
        let r = Rect::from_min_size(Pos2::new(x, track.top() + 3.0), Vec2::new(w, track.height() - 6.0));
        let id = if *kind == ShareKind::Screen { "share_tab_screens" } else { "share_tab_windows" };
        let resp = ui.interact(r, ui.id().with(id), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = picker.tab == *kind;
        if on {
            ui.painter().rect_filled(r, crate::theme::cr(8), p.surface);
        }
        let color = if on || resp.hovered() { p.text } else { p.text_faint };
        let ly = r.center().y - label.size().y / 2.0;
        ui.painter().galley_with_override_text_color(Pos2::new(r.left() + 12.0, ly), label.clone(), color);
        let cx = r.left() + 12.0 + label.size().x + 6.0;
        ui.painter().galley(Pos2::new(cx, r.center().y - n.size().y / 2.0), n, p.text_faint);
        if resp.clicked() && !on {
            picker.tab = *kind;
        }
        x += w;
    }
}

/// The tab's cards; returns a source double-clicked (stream it now).
fn grid(ui: &mut Ui, picker: &mut SharePicker, group: &[usize]) -> Option<usize> {
    let p = theme::pal();
    let w = ui.available_width();
    let cols = (((w + GAP) / (CARD_MIN_W + GAP)).floor() as usize).max(1);
    let card_w = (w - GAP * (cols as f32 - 1.0)) / cols as f32;
    let thumb_h = card_w * 9.0 / 16.0;
    let card_h = thumb_h + 8.0 + 18.0;
    let mut go = None;
    for (r, row) in group.chunks(cols).enumerate() {
        if r > 0 {
            ui.add_space(GAP);
        }
        let (line, _) = ui.allocate_exact_size(Vec2::new(w, card_h), Sense::hover());
        for (c, &i) in row.iter().enumerate() {
            let card = Rect::from_min_size(Pos2::new(line.left() + c as f32 * (card_w + GAP), line.top()), Vec2::new(card_w, card_h));
            let resp = ui
                .interact(card, ui.id().with(("share_card", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .tip_ui(|ui| {
                    // The full title, its emoji as pictures.
                    let color = ui.visuals().text_color();
                    super::markdown::line(ui, &picker.sources[i].title, FontId::proportional(13.0), color, 480.0).show(ui, color);
                });
            if resp.clicked() {
                picker.selected = Some(i);
            }
            if resp.double_clicked() {
                picker.selected = Some(i);
                go = Some(i);
            }
            let on = picker.selected == Some(i);
            let painter = ui.painter();
            // 16:9 preview on a dark tile, letterboxed; hairline border,
            // lighter on hover; the chosen one gets an accent ring 2 px out.
            let thumb = Rect::from_min_size(card.min, Vec2::new(card_w, thumb_h));
            painter.rect_filled(thumb, crate::theme::cr(10), p.rail);
            let icon = if picker.sources[i].kind == ShareKind::Window { icons::APP_WINDOW } else { icons::MONITOR };
            match picker.textures.get(&i) {
                Some(tex) => {
                    let [tw, th] = tex.size();
                    let r = super::call::fit(thumb, tw as f32 / th.max(1) as f32);
                    egui::Image::new((tex.id(), r.size())).corner_radius(crate::theme::cr(10)).paint_at(ui, r);
                }
                None => {
                    // Still coming, or this one can't be captured.
                    let loading = !lock(&picker.thumbs).contains_key(&i);
                    let color = if loading { p.text_faint.gamma_multiply(0.5) } else { p.text_faint };
                    painter.text(thumb.center(), Align2::CENTER_CENTER, icon, FontId::proportional(28.0), color);
                }
            }
            let edge = if resp.hovered() && !on { crate::theme::pal().border } else { p.surface };
            painter.rect_stroke(thumb, crate::theme::cr(10), Stroke::new(1.0_f32, edge), StrokeKind::Inside);
            if on {
                painter.rect_stroke(thumb.expand(3.0), crate::theme::cr(13), Stroke::new(2.0_f32, p.accent), StrokeKind::Middle);
                let badge = Rect::from_min_size(Pos2::new(thumb.right() - 7.0 - 22.0, thumb.top() + 7.0), Vec2::splat(22.0));
                painter.rect_filled(badge, crate::theme::cr(7), p.accent);
                painter.text(badge.center(), Align2::CENTER_CENTER, icons::CHECK, FontId::proportional(14.0), Color32::WHITE);
            }
            // Name under it.
            let y = thumb.bottom() + 8.0 + 9.0;
            painter.text(Pos2::new(card.left(), y), Align2::LEFT_CENTER, icon, FontId::proportional(14.0), p.text_faint);
            let name_color = crate::theme::pal().text_normal;
            let g = super::markdown::line(ui, &picker.sources[i].title, theme::strong_font(12.5), name_color, card_w - 21.0);
            g.paint(ui, Pos2::new(card.left() + 21.0, y - g.size().y / 2.0), name_color);
        }
    }
    go
}

enum FooterAction {
    Cancel,
    Stream,
}

/// Bottom bar (`footer`): the sound switch with what it will carry, then
/// (native) quality and frame rate, Cancel and Stream.
fn footer(app: &mut DissonanceApp, ui: &mut Ui, picker: &SharePicker) -> Option<FooterAction> {
    let p = theme::pal();
    let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 60.0), Sense::hover());
    // Bottom corners follow the dialog's.
    ui.painter().rect_filled(bar, CornerRadius { nw: 0, ne: 0, sw: 16, se: 16 }, p.main_bg);
    ui.painter().hline(bar.x_range(), bar.top() + 0.5, Stroke::new(1.0_f32, p.line));
    let y = bar.center().y;
    let mut live = app.store.live_settings();
    let before = live;
    let mut action = None;

    // Right to left: Stream, Cancel, frame rate, quality.
    let stream_label = t(if picker.switching { "picker.switch" } else { "call.stream" });
    let stream_text = ui.painter().layout_no_wrap(stream_label.to_owned(), theme::strong_font(13.0), Color32::WHITE);
    let stream_w = 16.0 + 15.0 + 7.0 + stream_text.size().x + 16.0;
    let stream = Rect::from_min_size(Pos2::new(bar.right() - PAD - stream_w, y - 18.0), Vec2::new(stream_w, 36.0));
    let enabled = picker.selected.is_some();
    let resp = ui.interact(stream, ui.id().with("share_stream"), if enabled { Sense::click() } else { Sense::hover() });
    let fill = if enabled && resp.hovered() { crate::theme::pal().accent_hover } else { p.accent };
    let fade = if enabled { 1.0 } else { 0.45 };
    ui.painter().rect_filled(stream, crate::theme::cr(10), fill.gamma_multiply(fade));
    let white = Color32::WHITE.gamma_multiply(fade);
    ui.painter().text(Pos2::new(stream.left() + 16.0 + 7.5, y), Align2::CENTER_CENTER, icons::SCREEN_SHARE, FontId::proportional(15.0), white);
    ui.painter().galley_with_override_text_color(Pos2::new(stream.left() + 16.0 + 15.0 + 7.0, y - stream_text.size().y / 2.0), stream_text, white);
    if enabled && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        action = Some(FooterAction::Stream);
    }

    let cancel_text = ui.painter().layout_no_wrap(t("common.cancel").to_owned(), theme::strong_font(13.0), p.text_muted);
    let cancel_w = cancel_text.size().x + 32.0;
    let cancel = Rect::from_min_size(Pos2::new(stream.left() - 12.0 - cancel_w, y - 18.0), Vec2::new(cancel_w, 36.0));
    let resp = ui.interact(cancel, ui.id().with("share_cancel"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().rect_filled(cancel, crate::theme::cr(10), if resp.hovered() { p.input_bg } else { p.surface });
    let color = if resp.hovered() { p.text } else { p.text_muted };
    ui.painter().galley_with_override_text_color(cancel.center() - cancel_text.size() / 2.0, cancel_text, color);
    if resp.clicked() {
        action = Some(FooterAction::Cancel);
    }

    let fps_r = Rect::from_min_size(Pos2::new(cancel.left() - 12.0 - 92.0, y - 18.0), Vec2::new(92.0, 36.0));
    let fps_choices: Vec<widgets::Choice> =
        LiveSettings::FPS.iter().map(|f| widgets::Choice { icon: None, label: format!("{f} fps"), current: live.fps == *f }).collect();
    let fps_label = format!("{} fps", live.fps);
    let picked = ui
        .allocate_new_ui(egui::UiBuilder::new().max_rect(fps_r), |ui| {
            widgets::dropdown(ui, "share_fps", 92.0, 36.0, None, &fps_label, &fps_choices, true)
        })
        .inner;
    if let Some(i) = picked {
        live.fps = LiveSettings::FPS[i];
    }
    let q_r = Rect::from_min_size(Pos2::new(fps_r.left() - 8.0 - 112.0, y - 18.0), Vec2::new(112.0, 36.0));
    let q_choices: Vec<widgets::Choice> =
        LiveQuality::ALL.iter().map(|q| widgets::Choice { icon: None, label: quality_label(*q).into(), current: live.quality == *q }).collect();
    let picked = ui
        .allocate_new_ui(egui::UiBuilder::new().max_rect(q_r), |ui| {
            widgets::dropdown(ui, "share_quality", 112.0, 36.0, None, quality_label(live.quality), &q_choices, true)
        })
        .inner;
    if let Some(i) = picked {
        live.quality = LiveQuality::ALL[i];
    }

    // Left: the sound switch (accent, `.switch`) and what it will carry.
    let can_audio = cfg!(target_os = "windows");
    let switch = Rect::from_min_size(Pos2::new(bar.left() + PAD, y - 10.0), Vec2::new(34.0, 20.0));
    let sense = if can_audio { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(switch.expand2(Vec2::new(0.0, 6.0)), ui.id().with("share_audio"), sense);
    if can_audio && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        live.audio = !live.audio;
    }
    let on = live.audio && can_audio;
    let anim = ui.ctx().animate_bool_with_time(ui.id().with("share_audio_anim"), on, 0.12);
    let track = if on { p.accent } else { crate::theme::pal().hover_bg };
    ui.painter().rect_filled(switch, crate::theme::cr(7), track.gamma_multiply(if can_audio { 1.0 } else { 0.45 }));
    let knob = Rect::from_min_size(Pos2::new(switch.left() + 2.0 + 14.0 * anim, switch.top() + 2.0), Vec2::splat(16.0));
    ui.painter().rect_filled(knob, crate::theme::cr(5), Color32::WHITE);
    let window = picker.selected.is_some_and(|i| picker.sources[i].kind == ShareKind::Window);
    let hint = t(if !can_audio {
        "picker.soundNo"
    } else if window {
        "picker.soundWindow"
    } else {
        "picker.soundSystem"
    });
    let tx = switch.right() + 10.0;
    let room = q_r.left() - 12.0 - tx;
    let title = widgets::elided(ui, t("picker.sound"), theme::strong_font(12.5), p.text, room);
    let sub = widgets::elided(ui, hint, FontId::proportional(11.0), p.text_faint, room);
    let top = y - (title.size().y + sub.size().y) / 2.0;
    let title_h = title.size().y;
    ui.painter().galley(Pos2::new(tx, top), title, p.text);
    ui.painter().galley(Pos2::new(tx, top + title_h), sub, p.text_faint);

    if live != before {
        let _ = app.cmd_tx.send(Cmd::SetLiveSettings { settings: live });
    }
    action
}

/// A live quality's name in the app's language ("720p", "1080p", "Original").
pub(crate) fn quality_label(q: LiveQuality) -> &'static str {
    match q {
        LiveQuality::P720 => "720p",
        LiveQuality::P1080 => "1080p",
        LiveQuality::Original => t("live.original"),
    }
}
