//! Soundboard: the button in the call controls, its panel of sound pads,
//! and the "add a sound" dialog with a trimmer (the web's `Soundboard.tsx`
//! and `AddSoundDialog.tsx`).

use crate::widgets::Tip as _;
use crate::app::{DissonanceApp, ToastKind};
use crate::widgets::{self, Btn, IconButton, Tone};
use crate::i18n::{t, tf, tn};
use crate::{icons, theme};
use dissonance_core::models::{permissions as perm, Sound};
use dissonance_core::soundboard::{MAX_SOUND_SECONDS, MAX_SOURCE_SECONDS, MIN_SOUND_SECONDS};
use dissonance_core::Cmd;
use egui::{Align, Align2, Context, CornerRadius, FontId, Layout, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// My own minimum gap between plays (the web's `SOUNDBOARD_COOLDOWN_MS`).
pub const COOLDOWN: Duration = dissonance_core::soundboard::COOLDOWN;
/// Biggest source file the dialog reads (the web's limit).
const MAX_SOURCE_BYTES: u64 = 20 * 1024 * 1024;
const RATE: f32 = dissonance_core::audio::RATE as f32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    All,
    Popular,
    Recent,
    Mine,
}

/// State of the "add a sound" dialog.
pub struct AddSound {
    pub server_id: String,
    pub file_name: String,
    /// Decoding in the background: `Ok(samples)` or what went wrong.
    loading: Option<std::sync::mpsc::Receiver<Result<Vec<i16>, String>>>,
    samples: Option<Arc<Vec<i16>>>,
    peaks: Vec<f32>,
    /// Selection in seconds.
    start: f32,
    end: f32,
    pub name: String,
    emoji: String,
    /// 0..=100.
    volume: f32,
    pub saving: bool,
    pub error: Option<String>,
    /// The emoji picker under the emoji key is open.
    emoji_open: bool,
    /// What a drag on the waveform holds.
    grip: Option<Grip>,
}

/// A drag on the waveform: an edge of the stretch, or all of it (held at
/// this many seconds from its start).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Grip {
    Start,
    End,
    Move(f32),
}

impl AddSound {
    pub(crate) fn new(server_id: &str) -> Self {
        Self {
            server_id: server_id.to_string(),
            file_name: String::new(),
            loading: None,
            samples: None,
            peaks: Vec::new(),
            start: 0.0,
            end: 0.0,
            name: String::new(),
            emoji: String::new(),
            volume: 100.0,
            saving: false,
            error: None,
            emoji_open: false,
            grip: None,
        }
    }

    fn set_samples(&mut self, samples: Vec<i16>) {
        // Drawn relative to the loudest moment, so quiet recordings still
        // show their shape.
        let peaks = dissonance_core::soundboard::peaks(&samples, 140);
        let top = peaks.iter().copied().fold(0.0_f32, f32::max).max(0.01);
        self.peaks = peaks.into_iter().map(|p| p / top).collect();
        self.samples = Some(Arc::new(samples));
        self.start = 0.0;
        self.end = self.duration().min(MAX_SOUND_SECONDS);
    }

    fn duration(&self) -> f32 {
        self.samples.as_ref().map_or(0.0, |s| s.len() as f32 / RATE)
    }

    fn selection(&self) -> Option<Vec<i16>> {
        let s = self.samples.as_ref()?;
        let from = ((self.start * RATE) as usize).min(s.len());
        let to = ((self.end * RATE) as usize).clamp(from, s.len());
        Some(s[from..to].to_vec())
    }

    /// Keeps the selection inside the file, between the min and max length.
    fn clamp(&mut self, moved_start: bool) {
        let total = self.duration();
        self.start = self.start.clamp(0.0, (total - MIN_SOUND_SECONDS).max(0.0));
        self.end = self.end.clamp(self.start.min(total), total);
        let len = self.end - self.start;
        if len > MAX_SOUND_SECONDS {
            if moved_start {
                self.end = self.start + MAX_SOUND_SECONDS;
            } else {
                self.start = self.end - MAX_SOUND_SECONDS;
            }
        } else if len < MIN_SOUND_SECONDS.min(total) {
            if moved_start {
                self.end = (self.start + MIN_SOUND_SECONDS).min(total);
            } else {
                self.start = (self.end - MIN_SOUND_SECONDS).max(0.0);
            }
        }
    }
}

/// The server the current call belongs to.
fn call_server(app: &DissonanceApp) -> Option<String> {
    call_server_of(&app.store)
}

/// The server the call of `store` belongs to (none outside a call, or in a DM's call).
pub fn call_server_of(store: &dissonance_core::Store) -> Option<String> {
    store.server_of_channel(&store.voice_session()?.channel_id)
}

/// What a sound has that its pad marks: a place on the sound wheel given by hand, and a
/// key of its own.
#[derive(Default)]
struct Marks {
    pinned: bool,
    key: Option<dissonance_core::keys::Binding>,
}

/// The sound whose key is being chosen (the dialog of the pad's menu).
pub struct SoundKeyEdit {
    pub server_id: String,
    pub sound_id: String,
    pub name: String,
}

/// Puts a sound on the sound wheel, or takes it off, and saves that.
fn toggle_wheel(app: &mut DissonanceApp, server_id: &str, sound_id: &str) {
    let mut cfg = app.game_overlay.wheel_config();
    if !cfg.toggle_pin(server_id, sound_id) {
        app.toast(ToastKind::Warning, t("overlay.wheel.full"));
        return;
    }
    app.game_overlay.set_wheel_config(cfg.clone());
    dissonance_core::config::update(|c| c.sound_wheel = cfg);
}

/// Soundboard toggle. `round` = call-stage style, else the wide sidebar
/// button. Its icon (web `SoundboardIcon`) beats while hovered or open.
pub fn button(app: &mut DissonanceApp, ui: &mut Ui, round: bool) {
    let popup = ui.make_persistent_id(("soundboard", round));
    let open = ui.memory(|m| m.is_popup_open(popup));
    let tone = if open { Tone::Active } else { Tone::Normal };
    let resp = if round {
        ui.add(IconButton::new("", t("sound.title")).key().tone(tone))
    } else {
        ui.add(super::user_panel::wide("", t("sound.title"), tone))
    };
    let p = theme::pal();
    let color = if open {
        p.accent_text
    } else if resp.hovered() {
        p.text
    } else {
        p.text_muted
    };
    paint_icon(ui, resp.rect.center(), 22.0, color, resp.hovered() || open, resp.id);
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    if crate::shot::Shot::active() {
        screenshot_scene(app, ui, popup, round);
    }
    if !ui.memory(|m| m.is_popup_open(popup)) {
        return;
    }
    // Above the call bar's key, left-aligned with it (web `side="top"
    // align="start"`); from the sidebar beside the sidebar, bottom-aligned
    // with the button: above it, it covered the voice panel and the user bar.
    let (pivot, at) = if round {
        (Align2::LEFT_BOTTOM, egui::pos2(resp.rect.left(), resp.rect.top() - 10.0))
    } else {
        (Align2::LEFT_BOTTOM, egui::pos2(ui.clip_rect().right() + 8.0, resp.rect.bottom()))
    };
    // The panel is the theme's, also when its key sits over a live (`theme::fixed_dark`).
    let area = theme::themed(|| {
        let p = theme::pal();
        egui::Area::new(popup.with("area")).order(egui::Order::Foreground).pivot(pivot).fixed_pos(at).constrain(true).show(ui.ctx(), |ui| {
            egui::Frame::NONE
                .fill(p.rail_bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(crate::theme::cr(16))
                .shadow(egui::Shadow { offset: [0, 20], blur: 60, spread: 0, color: egui::Color32::from_black_alpha(150) })
                .show(ui, |ui| {
                    ui.set_width(PANEL_W);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    panel(app, ui);
                });
        })
    });
    let outside = ui.input(|i| {
        i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|pos| !area.response.rect.contains(pos) && !resp.rect.contains(pos))
    });
    // A click inside a menu or popup that came from the panel (a pad's
    // context menu) isn't "outside".
    let in_menu = ui.ctx().memory(|m| m.any_popup_open()) && ui.ctx().is_pointer_over_area() && !area.response.contains_pointer();
    if (outside && !in_menu) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui.memory_mut(|m| m.close_popup());
    }
}

/// The panel's width (web `w-[min(94vw,26rem)]`).
const PANEL_W: f32 = 416.0;

/// The soundboard icon (web `SoundboardIcon`): seven bars of a voice track,
/// still at rest; while `active` they beat, and ease back when it stops.
pub fn paint_icon(ui: &Ui, center: egui::Pos2, size: f32, color: egui::Color32, active: bool, id: egui::Id) {
    // (left edge in a 120 box, resting height, animation offset in s)
    const BARS: [(f32, f32, f32); 7] =
        [(14.4, 0.3, -0.2), (28.1, 0.85, -0.6), (41.8, 0.5, -1.0), (55.5, 1.0, -1.4), (69.2, 0.4, -1.8), (82.9, 0.7, -2.2), (96.6, 0.2, -2.6)];
    let k = ui.ctx().animate_bool_with_time(id.with("beat"), active, 0.7);
    let time = ui.input(|i| i.time) as f32;
    let unit = size / 120.0;
    let left = center.x - size / 2.0;
    for (x, rest, delay) in BARS {
        // 1.4 s from 14% to full and back (an ease-in-out, like the CSS).
        let phase = ((time - delay) / 1.4).rem_euclid(1.0);
        let beat = 0.14 + 0.86 * (0.5 - 0.5 * (phase * std::f32::consts::TAU).cos());
        let scale = rest + (beat - rest) * k;
        let h = (92.0 * scale * unit).max(9.0 * unit);
        let bar = Rect::from_center_size(egui::pos2(left + (x + 4.5) * unit, center.y), Vec2::new(9.0 * unit, h));
        ui.painter().rect_filled(bar, CornerRadius::same((4.5 * unit).round() as u8), color);
    }
    if k > 0.0 {
        ui.ctx().request_repaint();
    }
}

fn panel(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    let Some(server_id) = call_server(app) else {
        egui::Frame::NONE.inner_margin(egui::Margin::same(16)).show(ui, |ui| ui.label(theme::muted(t("sound.joinToUse"))));
        return;
    };
    if app.sounds_requested.insert(server_id.clone()) {
        let _ = app.cmd_tx.send(Cmd::LoadSounds { server_id: server_id.clone() });
    }
    let loaded = app.store.sounds(&server_id);
    let failed = loaded.is_none() && app.sounds_failed.contains(&server_id);
    let (sounds, limit) = loaded.clone().unwrap_or_default();
    let perms = app.store.my_permissions(&server_id);
    let can_manage = perm::has(perms, perm::MANAGE_SOUNDS);
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    let server_name = app.store.servers().into_iter().find(|s| s.id == server_id).map(|s| s.name).unwrap_or_default();
    let line = p.border.gamma_multiply(0.6);
    let accent = crate::theme::pal().accent;

    // Header, with a purple glow in its top right corner behind it.
    let glow = ui.painter().add(egui::Shape::Noop);
    let top = ui.cursor().min;
    let header = egui::Frame::NONE.inner_margin(egui::Margin { left: 16, right: 16, top: 16, bottom: 12 }).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (r, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
            ui.painter().add(egui::Shadow { offset: [0, 0], blur: 18, spread: 0, color: accent.gamma_multiply(0.45) }.as_shape(r, crate::theme::cr(8)));
            let (a, b) = (accent, crate::theme::pal().accent);
            ui.painter().add(super::game_card::wash(r, crate::theme::cr(8), |x, y| a.lerp_to_gamma(b, (x + y) / 2.0)));
            paint_icon(ui, r.center(), 18.0, egui::Color32::WHITE, false, ui.id().with("sb_header_icon"));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new(t("sound.title")).font(theme::strong_font(14.0)).color(p.text));
                let count = if loaded.is_some() {
                    tf("sound.count", &[("n", &sounds.len().to_string()), ("limit", &limit.to_string())])
                } else {
                    t("sound.sounds").to_string()
                };
                ui.label(RichText::new(format!("{count} · {server_name}")).size(11.0).color(p.text_faint));
            });
            if can_manage {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let full = limit > 0 && sounds.len() >= limit;
                    let enabled = !full && loaded.is_some();
                    let resp = new_button(ui, enabled);
                    let resp = if full { resp.tip(t("sound.full")) } else { resp };
                    if resp.clicked() && enabled {
                        app.add_sound = Some(AddSound::new(&server_id));
                        ui.memory_mut(|m| m.close_popup());
                    }
                });
            }
        });
        ui.add_space(12.0);
        widgets::text_field(ui, &mut app.sound_query, t("sound.search"), Some(icons::SEARCH));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (tab, icon, label) in [
                (Tab::All, icons::MUSIC, t("sound.tab.all")),
                (Tab::Popular, icons::FLAME, t("sound.tab.popular")),
                (Tab::Recent, icons::HISTORY, t("sound.tab.recent")),
                (Tab::Mine, icons::USER, t("sound.tab.mine")),
            ] {
                if filter_pill(ui, icon, label, app.sound_tab == tab).clicked() {
                    app.sound_tab = tab;
                }
            }
        });
    });
    let head = header.response.rect;
    ui.painter().hline(head.x_range(), head.bottom(), Stroke::new(1.0_f32, line));
    // The glow (web: a 160 px purple blur off the top right corner), as a
    // mesh that keeps to the panel's rounded corner.
    let area = Rect::from_min_max(top, egui::pos2(top.x + PANEL_W, head.bottom())).shrink(1.0);
    let (cx, cy) = (area.width() - 40.0, 16.0);
    let (w, h) = (area.width(), area.height());
    ui.painter().set(
        glow,
        super::game_card::wash(area, CornerRadius { nw: 15, ne: 15, sw: 0, se: 0 }, |x, y| {
            let d = ((x * w - cx).powi(2) + (y * h - cy).powi(2)).sqrt();
            let k = (1.0 - (d - 30.0) / 120.0).clamp(0.0, 1.0);
            accent.gamma_multiply(0.2 * k * k)
        }),
    );

    let q = app.sound_query.trim().to_lowercase();
    let mut list: Vec<&Sound> = sounds.iter().filter(|s| q.is_empty() || s.name.to_lowercase().contains(&q)).collect();
    match app.sound_tab {
        Tab::All => {}
        Tab::Popular => {
            list.retain(|s| s.plays > 0);
            list.sort_by(|a, b| b.plays.cmp(&a.plays));
        }
        Tab::Recent => {
            list.retain(|s| s.my_last_played_at.is_some());
            list.sort_by(|a, b| b.my_last_played_at.cmp(&a.my_last_played_at));
        }
        Tab::Mine => list.retain(|s| s.uploaded_by_id.as_deref() == Some(me.as_str())),
    }

    // Pads.
    egui::Frame::NONE.inner_margin(egui::Margin::same(12)).show(ui, |ui| {
        ui.set_width(PANEL_W - 24.0);
        if failed {
            ui.add_space(28.0);
            ui.vertical_centered(|ui| {
                ui.label(theme::muted(t("sound.loadFailed")));
                if ui.add(Btn::secondary(t("common.tryAgain")).small()).clicked() {
                    app.sounds_failed.remove(&server_id);
                    let _ = app.cmd_tx.send(Cmd::LoadSounds { server_id: server_id.clone() });
                }
            });
            ui.add_space(28.0);
        } else if loaded.is_none() {
            ui.add_space(28.0);
            ui.vertical_centered(|ui| {
                ui.spinner();
                ui.label(theme::muted(t("sound.loading")));
            });
            ui.add_space(28.0);
        } else if list.is_empty() {
            let searching = !q.is_empty();
            let text = match (searching, app.sound_tab) {
                (true, _) => t("sound.empty.search"),
                (false, Tab::Popular) => t("sound.empty.popular"),
                (false, Tab::Recent) => t("sound.empty.recent"),
                (false, Tab::Mine) => t("sound.empty.mine"),
                (false, Tab::All) => t("sound.empty.all"),
            };
            let offer_add = can_manage && !searching && matches!(app.sound_tab, Tab::All | Tab::Mine);
            if empty_state(ui, text, offer_add) {
                app.add_sound = Some(AddSound::new(&server_id));
                ui.memory_mut(|m| m.close_popup());
            }
        } else {
            let popular = app.sound_tab == Tab::Popular;
            ScrollArea::vertical().max_height(340.0).auto_shrink([false, true]).show(ui, |ui| {
                let cols = 4;
                let gap = 8.0;
                let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
                ui.spacing_mut().item_spacing = Vec2::splat(gap);
                // Read once for the whole grid: which sounds are on the wheel, which have a key.
                let pins = app.game_overlay.wheel_config().pins(&server_id).to_vec();
                let keys = app.store.audio_config().sound_keys.get(&server_id).cloned().unwrap_or_default();
                for row in list.chunks(cols) {
                    ui.horizontal(|ui| {
                        for s in row {
                            let marks = Marks { pinned: pins.contains(&s.id), key: keys.iter().find(|k| k.sound_id == s.id).map(|k| k.key.clone()) };
                            pad(app, ui, &server_id, s, w, can_manage, popular, marks);
                        }
                    });
                }
            });
        }
    });

    // Footer: my volume for everyone's sounds.
    let r = ui.cursor().min;
    ui.painter().hline(r.x..=r.x + PANEL_W, r.y, Stroke::new(1.0_f32, line));
    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
        let mut cfg = app.store.audio_config();
        let mut pct = cfg.soundboard_volume * 100.0;
        let r = widgets::volume_pill(ui, "soundboard_volume", &mut pct, 100.0, PANEL_W - 32.0).tip(t("sound.myVolume"));
        if r.changed() {
            cfg.soundboard_volume = pct / 100.0;
            app.store.set_audio_config(cfg.clone());
        }
        if r.drag_stopped() || (r.changed() && !r.dragged()) {
            let _ = app.cmd_tx.send(Cmd::SetAudioConfig { config: cfg });
        }
    });
}

/// "+ New" in the header (web: 32 px purple).
fn new_button(ui: &mut Ui, enabled: bool) -> egui::Response {
    let p = theme::pal();
    let g = ui.painter().layout_no_wrap(t("sound.new").to_string(), theme::strong_font(12.0), egui::Color32::WHITE);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(12.0 + 14.0 + 6.0 + g.size().x + 12.0, 32.0), Sense::click());
    let fill = if resp.hovered() && enabled { p.accent_hover } else { p.accent };
    let alpha = if enabled { 1.0 } else { 0.4 };
    ui.painter().rect_filled(r, crate::theme::cr(8), fill.gamma_multiply(alpha));
    let white = egui::Color32::WHITE.gamma_multiply(alpha);
    ui.painter().text(egui::pos2(r.left() + 12.0 + 7.0, r.center().y), Align2::CENTER_CENTER, icons::PLUS, FontId::proportional(14.0), white);
    ui.painter().galley(egui::pos2(r.left() + 12.0 + 14.0 + 6.0, r.center().y - g.size().y / 2.0), g, white);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// A filter in the header: a 28 px pill with an icon (web `role="tab"`).
fn filter_pill(ui: &mut Ui, icon: &str, label: &str, on: bool) -> egui::Response {
    let p = theme::pal();
    let font = theme::strong_font(11.0);
    let g = ui.painter().layout_no_wrap(label.to_string(), font, egui::Color32::WHITE);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(10.0 + 13.0 + 6.0 + g.size().x + 10.0, 28.0), Sense::click());
    let (border, fill, fg) = if on {
        (p.accent, p.accent.gamma_multiply(0.15), p.text)
    } else if resp.hovered() {
        (p.hover_bg, egui::Color32::TRANSPARENT, p.text)
    } else {
        (p.border.gamma_multiply(0.6), egui::Color32::TRANSPARENT, p.text_muted)
    };
    ui.painter().rect(r, crate::theme::cr(14), fill, Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
    ui.painter().text(egui::pos2(r.left() + 10.0 + 6.5, r.center().y), Align2::CENTER_CENTER, icon, FontId::proportional(13.0), fg);
    // The label was laid out in white: paint it in the pill's color (in a light theme it couldn't be read).
    ui.painter().galley_with_override_text_color(egui::pos2(r.left() + 10.0 + 13.0 + 6.0, r.center().y - g.size().y / 2.0), g, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Nothing to show (web `EmptyState`): 🎛️, the reason, and "Add a sound"
/// where adding makes sense. True when that was clicked.
fn empty_state(ui: &mut Ui, text: &str, offer_add: bool) -> bool {
    let p = theme::pal();
    let mut clicked = false;
    ui.add_space(20.0);
    ui.vertical_centered(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
        super::emoji_picker::paint(ui, r.shrink(2.0), "🎛️");
        ui.add_space(8.0);
        ui.label(RichText::new(text).size(14.0).color(p.text_muted));
        if offer_add {
            ui.add_space(12.0);
            let label = t("sound.addSound");
            let g = ui.painter().layout_no_wrap(label.to_string(), theme::strong_font(12.0), egui::Color32::WHITE);
            let (r, resp) = ui.allocate_exact_size(Vec2::new(12.0 + 14.0 + 6.0 + g.size().x + 12.0, 32.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r, crate::theme::cr(8), p.accent.gamma_multiply(0.15));
            }
            dashed_rect(ui, r, Stroke::new(1.0_f32, p.accent));
            let fg = crate::theme::pal().text_brand;
            ui.painter().text(egui::pos2(r.left() + 12.0 + 7.0, r.center().y), Align2::CENTER_CENTER, icons::PLUS, FontId::proportional(14.0), fg);
            ui.painter().galley(egui::pos2(r.left() + 32.0, r.center().y - g.size().y / 2.0), g, fg);
            clicked = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
        }
    });
    ui.add_space(20.0);
    clicked
}

/// One sound (web `SoundPad`): a square with a dark gradient, the emoji
/// and the name; it lifts with a purple edge on hover. A bar along the
/// bottom while it plays; listen-alone and remove keys on hover.
#[allow(clippy::too_many_arguments)]
fn pad(app: &mut DissonanceApp, ui: &mut Ui, server_id: &str, s: &Sound, w: f32, can_manage: bool, popular: bool, marks: Marks) {
    let p = theme::pal();
    let (slot, resp) = ui.allocate_exact_size(Vec2::splat(w), Sense::click());
    let hovered = ui.rect_contains_pointer(slot);
    let lift = ui.ctx().animate_bool_with_time(resp.id.with("lift"), hovered, 0.15);
    let pressed = resp.is_pointer_button_down_on();
    let rect = if pressed { slot.shrink(w * 0.025) } else { slot.translate(Vec2::new(0.0, -2.0 * lift)) };
    let radius = crate::theme::cr(12);
    let painter = ui.painter();
    if lift > 0.0 {
        let glow = p.accent.gamma_multiply(0.5 * lift);
        painter.add(egui::Shadow { offset: [0, 6], blur: 20, spread: 0, color: glow }.as_shape(rect, radius));
    }
    let (from, to) = (theme::shade(p.surface, 0.85), theme::shade(p.rail_bg, 0.85));
    painter.add(super::game_card::wash(rect, radius, |_, y| from.lerp_to_gamma(to, y)));
    let edge = if hovered { p.accent } else { p.border.gamma_multiply(0.6) };
    painter.rect_stroke(rect, radius, Stroke::new(1.0_f32, edge), egui::StrokeKind::Inside);

    // The emoji's Twemoji picture (the waveform icon when there's none),
    // the name under it.
    let emoji_c = egui::pos2(rect.center().x, rect.center().y - 9.0);
    match s.emoji.as_deref().map(str::trim).filter(|e| crate::emoji::image_for(e).is_some()) {
        Some(e) => super::emoji_picker::paint(ui, Rect::from_center_size(emoji_c, Vec2::splat(26.0)), e),
        None => paint_icon(ui, emoji_c, 24.0, p.text_muted, false, resp.id),
    }
    let name_color = crate::theme::pal().text_normal;
    let label = crate::widgets::elided(ui, &s.name, theme::strong_font(11.0), name_color, rect.width() - 8.0);
    ui.painter().galley(egui::pos2(rect.center().x - label.size().x / 2.0, rect.center().y + 8.0), label, name_color);

    // "N×" on Popular.
    if popular && s.plays > 0 {
        let yellow = crate::theme::pal().yellow;
        let g = ui.painter().layout_no_wrap(format!("{}×", s.plays), theme::strong_font(9.0), yellow);
        let r = Rect::from_min_size(rect.left_top() + Vec2::splat(6.0), g.size() + Vec2::new(12.0, 2.0));
        ui.painter().rect_filled(r, crate::theme::cr(8), yellow.gamma_multiply(0.15));
        ui.painter().galley(r.center() - g.size() / 2.0, g, yellow);
    }
    // On the sound wheel by hand: a pin in the bottom left corner.
    let wheel = crate::game_overlay::supported();
    let pinned = wheel && marks.pinned;
    if pinned {
        ui.painter().text(rect.left_bottom() + Vec2::new(7.0, -7.0), Align2::LEFT_BOTTOM, icons::PIN, FontId::proportional(11.0), p.accent);
    }
    // Its own key, where keys are seen outside the window: in the bottom right corner.
    let keys = dissonance_core::keys::global();
    if let Some(key) = marks.key.as_ref().filter(|_| keys) {
        let g = ui.painter().layout_no_wrap(super::keybind::label(key), theme::strong_font(9.0), p.text_muted);
        if g.size().x + 12.0 < rect.width() - 20.0 {
            let r = Rect::from_min_size(rect.right_bottom() - g.size() - Vec2::new(12.0, 8.0), g.size() + Vec2::new(8.0, 2.0));
            ui.painter().rect_filled(r, crate::theme::cr(4), crate::theme::alpha(p.overlay, 200));
            ui.painter().galley(r.center() - g.size() / 2.0, g, p.text_muted);
        }
    }
    // Playing here: a bar that fills with the sound's time.
    if let Some(done) = app.store.sound_progress(&s.id) {
        let bar = Rect::from_min_size(egui::pos2(rect.left(), rect.bottom() - 3.0), Vec2::new(rect.width() * done.clamp(0.0, 1.0), 3.0));
        ui.painter().rect_filled(bar, crate::theme::cr(1), p.accent);
    }

    // Hover keys, top right: listen alone, remove.
    let mut keys_used = false;
    if hovered {
        let mut x = rect.right() - 4.0;
        let keys: &[(&str, bool)] = if can_manage { &[(icons::TRASH_2, true), (icons::HEADPHONES, false)] } else { &[(icons::HEADPHONES, false)] };
        for &(icon, danger) in keys {
            let r = Rect::from_min_size(egui::pos2(x - 20.0, rect.top() + 4.0), Vec2::splat(20.0));
            x -= 22.0;
            let tip = if danger { tf("sound.removeNamed", &[("name", &s.name)]) } else { tf("sound.hearLocal", &[("name", &s.name)]) };
            let key = ui.interact(r, resp.id.with(icon), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip);
            let (bg, fg) = match (key.hovered(), danger) {
                (true, true) => (p.red, egui::Color32::WHITE),
                (true, false) => (p.accent, crate::theme::pal().accent_text),
                _ => (crate::theme::alpha(crate::theme::pal().overlay, 230), p.text_muted),
            };
            ui.painter().rect_filled(r, crate::theme::cr(6), bg);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(11.0), fg);
            if key.clicked() {
                keys_used = true;
                if danger {
                    let _ = app.cmd_tx.send(Cmd::DeleteSound { server_id: server_id.to_string(), sound_id: s.id.clone() });
                } else {
                    let _ = app.cmd_tx.send(Cmd::PreviewSound { url: s.url.clone(), volume: s.volume });
                }
            }
        }
    }

    let tip = tn("sound.played", s.plays as i64, &[("name", &s.name)]);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip);
    if resp.clicked() && !keys_used {
        fire(app, server_id, s);
    }
    resp.context_menu(|ui| {
        if ui.add(widgets::MenuItem::new(t("sound.playToCall")).icon(icons::PLAY)).clicked() {
            fire(app, server_id, s);
            ui.close_menu();
        }
        if ui.add(widgets::MenuItem::new(t("sound.hearMe")).icon(icons::HEADPHONES)).clicked() {
            let _ = app.cmd_tx.send(Cmd::PreviewSound { url: s.url.clone(), volume: s.volume });
            ui.close_menu();
        }
        if wheel {
            let label = t(if pinned { "overlay.wheel.unpin" } else { "overlay.wheel.pin" });
            if ui.add(widgets::MenuItem::new(label).icon(icons::PIN)).clicked() {
                toggle_wheel(app, server_id, &s.id);
                ui.close_menu();
            }
        }
        if keys && ui.add(widgets::MenuItem::new(t("sound.key.menu")).icon(icons::ZAP)).clicked() {
            app.sound_key = Some(SoundKeyEdit { server_id: server_id.to_string(), sound_id: s.id.clone(), name: s.name.clone() });
            ui.close_menu();
        }
        if can_manage {
            widgets::menu_separator(ui);
            if ui.add(widgets::MenuItem::new(t("call.remove")).icon(icons::TRASH_2).danger()).clicked() {
                let _ = app.cmd_tx.send(Cmd::DeleteSound { server_id: server_id.to_string(), sound_id: s.id.clone() });
                ui.close_menu();
            }
        }
    });
}

/// Screenshot runs: `soundboard:<server>/<voice channel>` opens the panel once
/// the call is up; `add-sound:…` opens the dialog, preloaded with the file in
/// `DISSONANCE_SCREEN_FILE` when set (the trimmer needs a decoded file).
fn screenshot_scene(app: &mut DissonanceApp, ui: &mut Ui, popup: egui::Id, round: bool) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DONE: AtomicBool = AtomicBool::new(false);
    let ready = app.store.voice_session().is_some_and(|s| !s.connecting);
    if !ready || DONE.load(Ordering::Relaxed) {
        return;
    }
    let screen = std::env::var("DISSONANCE_SCREEN").unwrap_or_default();
    // `soundboard-sidebar:` opens the sidebar button's panel; every other
    // scene drives the call-stage button.
    if screen.starts_with("soundboard-sidebar:") != !round {
        return;
    }
    if screen.starts_with("soundboard:") || screen.starts_with("soundboard-sidebar:") {
        DONE.store(true, Ordering::Relaxed);
        ui.memory_mut(|m| m.open_popup(popup));
    } else if let Some(sound) = screen.strip_prefix("soundboard-play:").and_then(|r| r.split('/').nth(2)) {
        // Like a real click: a moment after joining, not on the first frame.
        static CONNECTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        if CONNECTED.get_or_init(Instant::now).elapsed() < Duration::from_secs(3) {
            return;
        }
        let Some(server) = call_server(app) else { return };
        // The play needs the list loaded (it looks the sound up).
        if app.store.sounds(&server).is_none() {
            if app.sounds_requested.insert(server.clone()) {
                let _ = app.cmd_tx.send(Cmd::LoadSounds { server_id: server });
            }
            return;
        }
        DONE.store(true, Ordering::Relaxed);
        ui.memory_mut(|m| m.open_popup(popup));
        let _ = app.cmd_tx.send(Cmd::PlaySound { server_id: server, sound_id: sound.to_string() });
    } else if screen.starts_with("add-sound:") {
        let Some(server) = call_server(app) else { return };
        DONE.store(true, Ordering::Relaxed);
        let mut d = AddSound::new(&server);
        if let Some(path) = std::env::var_os("DISSONANCE_SCREEN_FILE").map(std::path::PathBuf::from) {
            d.file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            d.name = "Trilha longa".into();
            d.emoji = "🎵".into();
            match std::fs::read(&path).map_err(anyhow::Error::from).and_then(|b| {
                dissonance_core::soundboard::decode_up_to(b, MAX_SOURCE_SECONDS * dissonance_core::audio::RATE as usize)
            }) {
                Ok(samples) => {
                    d.set_samples(samples);
                    // Show a stretch from the middle, like a user would pick.
                    d.start = 6.0_f32.min((d.duration() - MAX_SOUND_SECONDS).max(0.0));
                    d.end = d.start + MAX_SOUND_SECONDS;
                    d.clamp(true);
                }
                Err(e) => d.error = Some(format!("screenshot file: {e}")),
            }
        }
        app.add_sound = Some(d);
    }
}

/// Plays `s` to the call, at most once per [`COOLDOWN`].
fn fire(app: &mut DissonanceApp, server_id: &str, s: &Sound) {
    if app.sound_last_fire.is_some_and(|t| t.elapsed() < COOLDOWN) {
        return;
    }
    if app.store.voice_session().is_some_and(|v| v.deafened) {
        app.toast(ToastKind::Warning, t("sound.deafenedWarn"));
    }
    app.sound_last_fire = Some(Instant::now());
    let _ = app.cmd_tx.send(Cmd::PlaySound { server_id: server_id.to_string(), sound_id: s.id.clone() });
}

// ---------------------------------------------------------------------------
// A sound's own key
// ---------------------------------------------------------------------------

/// The dialog of "Keyboard shortcut…": the key that plays this sound to the call, also
/// with another window in front (followed by `dissonance_core::keys`). The key is saved
/// as soon as it is chosen or cleared.
pub fn key_dialog(app: &mut DissonanceApp, ctx: &Context) {
    let Some(edit) = app.sound_key.take() else { return };
    let p = theme::pal();
    let mut audio = app.store.audio_config();
    let mut key = audio.sound_key(&edit.server_id, &edit.sound_id).cloned();
    let (mut close, mut changed) = (false, false);
    let m = egui::Modal::new(egui::Id::new("sound_key")).frame(super::dialogs::dialog_frame()).show(ctx, |ui| {
        ui.set_width(400.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.horizontal(|ui| {
            let title = tf("sound.key.title", &[("name", &edit.name)]);
            let room = ui.available_width() - 36.0;
            let g = crate::widgets::elided(ui, &title, theme::strong_font(16.0), p.text, room);
            let (r, _) = ui.allocate_exact_size(Vec2::new(room, g.size().y), Sense::hover());
            ui.painter().galley(r.left_top(), g, p.text);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(IconButton::new(icons::X, t("common.close")).size(28.0, 15.0)).clicked() {
                    close = true;
                }
            });
        });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            changed = super::keybind::field(app, ui, "sound_key", &mut key, true);
        });
        ui.add_space(10.0);
        ui.add(egui::Label::new(RichText::new(t("sound.key.hint")).size(12.0).color(p.text_faint)).wrap_mode(egui::TextWrapMode::Wrap));
        ui.add_space(16.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add(Btn::primary(t("common.done"))).clicked() {
                close = true;
            }
        });
    });
    if changed {
        if audio.set_sound_key(&edit.server_id, &edit.sound_id, &edit.name, key) {
            app.store.set_audio_config(audio.clone());
            let _ = app.cmd_tx.send(Cmd::SetAudioConfig { config: audio });
        } else {
            app.toast(ToastKind::Warning, t("sound.key.full"));
        }
    }
    if close || m.should_close() {
        // A capture left waiting would take the next key pressed anywhere in the app.
        if app.key_capture.as_ref().is_some_and(|c| c.field == "sound_key") {
            app.key_capture = None;
        }
    } else {
        app.sound_key = Some(edit);
    }
}

// ---------------------------------------------------------------------------
// Add a sound
// ---------------------------------------------------------------------------

pub fn add_dialog(app: &mut DissonanceApp, ctx: &Context) {
    let Some(mut d) = app.add_sound.take() else { return };
    let p = theme::pal();

    // Background decode finished?
    if let Some(rx) = &d.loading {
        match rx.try_recv() {
            Ok(Ok(samples)) => {
                d.loading = None;
                d.set_samples(samples);
            }
            Ok(Err(e)) => {
                d.loading = None;
                d.error = Some(e);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => crate::widgets::repaint_in(ctx, std::time::Duration::from_millis(50)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                d.loading = None;
                d.error = Some(t("common.readFileFailed").into());
            }
        }
    }

    let mut close = false;
    let in_call = app.store.voice_session().is_some_and(|s| !s.connecting);
    // Esc closes the emoji picker first, not the dialog.
    if d.emoji_open && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        d.emoji_open = false;
    }
    let m = egui::Modal::new(egui::Id::new("add_sound")).frame(super::dialogs::dialog_frame()).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("sound.new")).font(theme::strong_font(16.0)).color(p.text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(IconButton::new(icons::X, t("common.close")).size(28.0, 15.0)).clicked() {
                    close = true;
                }
            });
        });
        ui.add_space(14.0);

        if d.samples.is_none() {
            drop_zone(ui, &mut d, ctx);
        } else {
            trimmer(app, ui, &mut d, in_call, ctx);
        }

        if let Some(e) = &d.error {
            ui.add_space(8.0);
            ui.label(RichText::new(e).size(12.0).color(p.red));
        }

        if d.samples.is_some() {
            ui.add_space(16.0);
            let mut key = None;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.vertical(|ui| {
                    ui.set_width(72.0);
                    field_label(ui, t("sound.emoji"));
                    key = Some(emoji_key(ui, &d));
                });
                ui.vertical(|ui| {
                    field_label(ui, t("common.name"));
                    let id = egui::Id::new("add_sound_name");
                    super::frame::field_frame(ui, id, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut d.name)
                                .id(id)
                                .frame(false)
                                .char_limit(32)
                                .desired_width(f32::INFINITY)
                                .font(FontId::proportional(14.0))
                                .margin(egui::Margin::ZERO)
                                .hint_text(RichText::new(t("sound.nameHint")).color(p.text_faint)),
                        );
                    });
                });
            });
            if let Some(key) = key {
                if key.clicked() {
                    d.emoji_open = !d.emoji_open;
                    app.emoji_picker = Default::default();
                }
                if d.emoji_open {
                    emoji_popup(app, ctx, &mut d, &key);
                }
            }
            ui.add_space(16.0);
            field_label(ui, t("sound.volume"));
            let w = ui.available_width();
            widgets::volume_pill(ui, "add_sound_volume", &mut d.volume, 100.0, w);
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let ok = !d.name.trim().is_empty() && !d.saving && d.end - d.start >= MIN_SOUND_SECONDS - 0.01;
                    let label = t(if d.saving { "common.uploading" } else { "sound.addToBoard" });
                    if ui.add(Btn::primary(label).enabled(ok)).clicked() {
                        if let Some(sel) = d.selection() {
                            d.saving = true;
                            d.error = None;
                            let emoji = d.emoji.trim().to_string();
                            let _ = app.cmd_tx.send(Cmd::CreateSound {
                                server_id: d.server_id.clone(),
                                name: d.name.trim().to_string(),
                                emoji: (!emoji.is_empty()).then_some(emoji),
                                volume: d.volume / 100.0,
                                wav: dissonance_core::soundboard::encode_wav(&sel),
                            });
                        }
                    }
                    if link(ui, t("common.cancel"), p.text_muted).clicked() && !d.saving {
                        close = true;
                    }
                });
            });
        }
    });
    if (close || m.should_close()) && !d.saving {
        return; // dropped: dialog closed
    }
    app.add_sound = Some(d);
}

/// Opens the file picker and decodes the chosen file in the background.
fn pick_file(d: &mut AddSound, ctx: &Context) {
    let Some(path) = rfd::FileDialog::new().add_filter("audio", &["mp3", "ogg", "oga", "wav"]).pick_file() else { return };
    d.error = None;
    d.samples = None;
    d.peaks.clear();
    d.file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if d.name.trim().is_empty() {
        let stem = path.file_stem().map(|n| n.to_string_lossy().replace(['_', '-'], " ")).unwrap_or_default();
        d.name = stem.trim().chars().take(32).collect();
    }
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_SOURCE_BYTES) {
        d.error = Some(t("sound.tooBig").into());
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    d.loading = Some(rx);
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = std::fs::read(&path)
            .map_err(|e| tf("sound.readFileError", &[("error", &e.to_string())]))
            .and_then(|bytes| {
                dissonance_core::soundboard::decode_up_to(bytes, MAX_SOURCE_SECONDS * dissonance_core::audio::RATE as usize)
                    .map_err(|e| tf("sound.decodeError", &[("error", &e.to_string())]))
            });
        let _ = tx.send(result);
        ctx.request_repaint();
    });
}

/// Before a file: the dashed key that opens the file dialog.
fn drop_zone(ui: &mut Ui, d: &mut AddSound, ctx: &Context) {
    let p = theme::pal();
    let busy = d.loading.is_some();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 116.0), if busy { Sense::hover() } else { Sense::click() });
    let hot = resp.hovered() && !busy;
    if hot {
        ui.painter().rect_filled(r, crate::theme::cr(12), p.accent.gamma_multiply(0.05));
    }
    dashed_rect(ui, r.shrink(1.0), Stroke::new(2.0_f32, if hot { p.accent.gamma_multiply(0.7) } else { p.line }));
    let c = r.center();
    if busy {
        egui::Spinner::new().size(20.0).color(p.text_faint).paint_at(ui, Rect::from_center_size(c - Vec2::new(0.0, 22.0), Vec2::splat(20.0)));
    } else {
        ui.painter().text(c - Vec2::new(0.0, 22.0), Align2::CENTER_CENTER, icons::UPLOAD, FontId::proportional(22.0), p.text_faint);
    }
    let title = if busy { tf("sound.readingFile", &[("file", &d.file_name)]) } else { t("sound.chooseFile").to_string() };
    ui.painter().text(c + Vec2::new(0.0, 8.0), Align2::CENTER_CENTER, title, theme::strong_font(14.0), p.text);
    ui.painter().text(
        c + Vec2::new(0.0, 28.0),
        Align2::CENTER_CENTER,
        tf("sound.formatsHint", &[("s", &format!("{MAX_SOUND_SECONDS:.0}"))]),
        FontId::proportional(12.0),
        p.text_faint,
    );
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        pick_file(d, ctx);
    }
}

/// A dashed rounded-off frame (the web's `border-dashed`).
fn dashed_rect(ui: &Ui, r: Rect, stroke: Stroke) {
    let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    ui.painter().extend(egui::Shape::dashed_line(&pts, stroke, 6.0, 4.0));
}

/// The web's uppercase field label, 6 px over its field.
fn field_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(theme::strong_font(11.0)).color(theme::pal().text_muted));
    ui.add_space(6.0);
}

/// Text that acts as a link (underlined on hover).
fn link(ui: &mut Ui, text: &str, color: egui::Color32) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), theme::strong_font(13.0), color);
    let (r, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(20.0, 16.0), Sense::click());
    let hot = resp.hovered();
    let pos = r.center() - galley.size() / 2.0;
    let under = egui::pos2(pos.x, pos.y + galley.size().y);
    let w = galley.size().x;
    ui.painter().galley(pos, galley, color);
    if hot {
        ui.painter().hline(under.x..=under.x + w, under.y, Stroke::new(1.0_f32, color));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The sound's emoji (or a smile when there's none): opens the picker.
fn emoji_key(ui: &mut Ui, d: &AddSound) -> egui::Response {
    let p = theme::pal();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(72.0, 40.0), Sense::click());
    let edge = if d.emoji_open { p.accent } else if resp.hovered() { p.border } else { p.line };
    ui.painter().rect(r, crate::theme::cr(8), p.rail, Stroke::new(1.0_f32, edge), egui::StrokeKind::Inside);
    if d.emoji.trim().is_empty() {
        ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::SMILE, FontId::proportional(18.0), p.text_faint);
    } else {
        super::emoji_picker::paint(ui, Rect::from_center_size(r.center(), Vec2::splat(22.0)), d.emoji.trim());
    }
    let tip = if d.emoji.trim().is_empty() { t("sound.pickEmoji").to_string() } else { tf("sound.emojiOf", &[("emoji", d.emoji.trim())]) };
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip)
}

/// The emoji picker under the emoji key (standard emoji only), with a way
/// back to none. A pick, a click outside or Esc closes it.
fn emoji_popup(app: &mut DissonanceApp, ctx: &Context, d: &mut AddSound, key: &egui::Response) {
    let p = theme::pal();
    let screen = ctx.screen_rect();
    let size = Vec2::new(426.0, 500.0);
    let pos = egui::pos2(
        key.rect.left().clamp(screen.left() + 8.0, screen.right() - size.x - 8.0),
        (key.rect.bottom() + 6.0).min(screen.bottom() - size.y - 8.0).max(screen.top() + 8.0),
    );
    let area = egui::Area::new(egui::Id::new("add_sound_emoji")).order(egui::Order::Tooltip).fixed_pos(pos).show(ctx, |ui| {
        egui::Frame::NONE
            .fill(p.main_bg)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(crate::theme::cr(12))
            .inner_margin(egui::Margin::same(12))
            .shadow(ui.visuals().popup_shadow)
            .show(ui, |ui| {
                if let Some(e) = super::emoji_picker::picker_standard(app, ui) {
                    d.emoji = e;
                    d.emoji_open = false;
                }
                if !d.emoji.trim().is_empty() {
                    ui.add_space(8.0);
                    if ui.add(Btn::secondary(t("sound.noEmoji")).small()).clicked() {
                        d.emoji.clear();
                        d.emoji_open = false;
                    }
                }
            });
    });
    let outside = ctx.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer() && !key.contains_pointer();
    if outside {
        d.emoji_open = false;
    }
}

/// The file, the waveform with the kept stretch (drag its purple edges or
/// all of it; a click elsewhere moves it there), a preview and the length.
fn trimmer(app: &mut DissonanceApp, ui: &mut Ui, d: &mut AddSound, in_call: bool, ctx: &Context) {
    let p = theme::pal();
    let total = d.duration();
    egui::Frame::NONE
        .fill(p.rail)
        .stroke(Stroke::new(1.0_f32, p.line.gamma_multiply(0.6)))
        .corner_radius(crate::theme::cr(12))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.horizontal(|ui| {
                let mut change = false;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let accent_text = crate::theme::pal().text_brand;
                    let r = ui.add(egui::Label::new(RichText::new(t("sound.changeFile")).font(theme::strong_font(11.0)).color(accent_text)).sense(Sense::click()));
                    change = r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let w = ui.available_width() - 8.0;
                        let name = widgets::elided(ui, &format!("{} · {total:.1} s", d.file_name), theme::strong_font(12.0), p.text_muted, w);
                        ui.label(name);
                    });
                });
                if change && !d.saving {
                    pick_file(d, ctx);
                }
            });
            ui.add_space(10.0);
            waveform(ui, d);
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let label = format!("{}  {}", icons::PLAY, t("sound.preview"));
                let b = ui.add(Btn::primary(&label).small().enabled(in_call));
                let b = if in_call { b } else { b.tip(t("sound.joinToHear")) };
                if b.clicked() {
                    if let Some(sel) = d.selection() {
                        let _ = app.cmd_tx.send(Cmd::PreviewSamples { samples: Arc::new(sel), volume: d.volume / 100.0 });
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let len = d.end - d.start;
                    let full = len > MAX_SOUND_SECONDS - 0.05;
                    let len_color = if full { crate::theme::pal().yellow } else { p.text };
                    ui.label(RichText::new(format!("{len:.1}s")).font(theme::strong_font(11.0)).color(len_color));
                    ui.label(RichText::new(format!("{:.1} – {:.1} s", d.start, d.end)).size(11.0).color(p.text_muted));
                    ui.label(RichText::new(icons::SCISSORS).size(12.0).color(p.text_faint));
                });
            });
            if total > MAX_SOUND_SECONDS {
                ui.add_space(8.0);
                ui.label(RichText::new(tf("sound.dragHint", &[("s", &format!("{MAX_SOUND_SECONDS:.0}"))])).size(11.0).color(p.text_faint));
            }
        });
}

/// The waveform: bars (the kept ones lit), the stretch between two handles.
fn waveform(ui: &mut Ui, d: &mut AddSound) {
    let p = theme::pal();
    let total = d.duration().max(0.001);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 80.0), Sense::click_and_drag());
    let x_of = |t: f32| rect.left() + rect.width() * (t / total);
    let t_of = |x: f32| ((x - rect.left()) / rect.width() * total).clamp(0.0, total);
    let tenth = |t: f32| (t * 10.0).round() / 10.0;
    const GRAB: f32 = 10.0;
    let grip_at = |d: &AddSound, x: f32| {
        let (l, r) = (x_of(d.start), x_of(d.end));
        if (x - l).abs() <= GRAB && (x - l).abs() <= (x - r).abs() {
            Some(Grip::Start)
        } else if (x - r).abs() <= GRAB {
            Some(Grip::End)
        } else if x > l && x < r {
            Some(Grip::Move(t_of(x) - d.start))
        } else {
            None
        }
    };
    // Outside the stretch: it moves there (same length), centred.
    let jump = |d: &mut AddSound, x: f32| {
        let len = d.end - d.start;
        let s = (t_of(x) - len / 2.0).clamp(0.0, (total - len).max(0.0));
        d.start = s;
        d.end = s + len;
    };
    if resp.drag_started() {
        if let Some(pos) = resp.interact_pointer_pos() {
            d.grip = Some(grip_at(d, pos.x).unwrap_or_else(|| {
                jump(d, pos.x);
                Grip::Move(t_of(pos.x) - d.start)
            }));
        }
    }
    if let (true, Some(grip), Some(pos)) = (resp.dragged(), d.grip, resp.interact_pointer_pos()) {
        let t = t_of(pos.x);
        match grip {
            Grip::Start => {
                d.start = tenth(t.min(d.end - MIN_SOUND_SECONDS));
                d.clamp(true);
            }
            Grip::End => {
                d.end = tenth(t.max(d.start + MIN_SOUND_SECONDS));
                d.clamp(false);
            }
            Grip::Move(off) => {
                let len = d.end - d.start;
                let s = (t - off).clamp(0.0, (total - len).max(0.0));
                d.start = s;
                d.end = s + len;
            }
        }
    }
    if resp.drag_stopped() {
        d.grip = None;
    }
    if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos().filter(|pos| grip_at(d, pos.x).is_none()) {
            jump(d, pos.x);
        }
    }
    let cursor = match d.grip.or_else(|| resp.hover_pos().and_then(|pos| grip_at(d, pos.x))) {
        Some(Grip::Start | Grip::End) => egui::CursorIcon::ResizeHorizontal,
        Some(Grip::Move(_)) if d.grip.is_some() => egui::CursorIcon::Grabbing,
        Some(Grip::Move(_)) => egui::CursorIcon::Grab,
        None => egui::CursorIcon::PointingHand,
    };
    resp.on_hover_cursor(cursor);

    // Bars: about one per 4 px (2 px wide, 2 px apart), each the loudest
    // of the peaks it covers.
    let painter = ui.painter();
    let n = ((rect.width() + 2.0) / 4.0).floor().max(1.0) as usize;
    let bar_w = (rect.width() - 2.0 * (n as f32 - 1.0)) / n as f32;
    let (l, r) = (x_of(d.start), x_of(d.end));
    let kept = crate::theme::pal().text_brand;
    let dropped = p.text_faint.gamma_multiply(0.45);
    for i in 0..n {
        let from = i * d.peaks.len() / n;
        let to = ((i + 1) * d.peaks.len() / n).max(from + 1).min(d.peaks.len());
        let pk = d.peaks.get(from..to).map_or(0.0, |s| s.iter().copied().fold(0.0_f32, f32::max));
        let x = rect.left() + i as f32 * (bar_w + 2.0);
        let h = (pk * (rect.height() - 16.0)).max(3.0);
        let bar = Rect::from_min_size(egui::pos2(x, rect.center().y - h / 2.0), Vec2::new(bar_w, h));
        let inside = bar.center().x >= l && bar.center().x <= r;
        painter.rect_filled(bar, crate::theme::cr(1), if inside { kept } else { dropped });
    }
    // The stretch: tinted, purple top and bottom, a handle at each end.
    let sel = Rect::from_x_y_ranges(l..=r, rect.y_range());
    painter.rect_filled(sel, crate::theme::cr(6), p.accent.gamma_multiply(0.15));
    painter.hline(l..=r, rect.top() + 1.0, Stroke::new(2.0_f32, p.accent));
    painter.hline(l..=r, rect.bottom() - 1.0, Stroke::new(2.0_f32, p.accent));
    for x in [l, r] {
        let handle = Rect::from_center_size(egui::pos2(x, rect.center().y), Vec2::new(12.0, rect.height()));
        painter.rect_filled(handle, crate::theme::cr(6), p.accent);
        painter.rect_filled(Rect::from_center_size(handle.center(), Vec2::new(2.0, 20.0)), crate::theme::cr(1), egui::Color32::WHITE.gamma_multiply(0.8));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(secs: f32) -> AddSound {
        let mut d = AddSound::new("s");
        d.samples = Some(Arc::new(vec![0; (secs * RATE) as usize]));
        d
    }

    #[test]
    fn selection_stays_within_limits() {
        let mut d = draft(30.0);
        d.start = 5.0;
        d.end = 25.0;
        d.clamp(true);
        assert_eq!((d.start, d.end), (5.0, 5.0 + MAX_SOUND_SECONDS), "moving the start keeps it, trims the end");
        d.start = 5.0;
        d.end = 25.0;
        d.clamp(false);
        assert_eq!((d.start, d.end), (25.0 - MAX_SOUND_SECONDS, 25.0), "moving the end keeps it, trims the start");
        d.start = 10.0;
        d.end = 10.1;
        d.clamp(true);
        assert!((d.end - d.start - MIN_SOUND_SECONDS).abs() < 1e-4, "at least the minimum length");
        assert_eq!(d.selection().unwrap().len(), ((d.end * RATE) as usize) - ((d.start * RATE) as usize));
    }

    #[test]
    fn short_files_are_kept_whole() {
        let mut d = draft(2.0);
        d.start = 0.0;
        d.end = 5.0;
        d.clamp(false);
        assert_eq!((d.start, d.end), (0.0, 2.0));
    }
}
