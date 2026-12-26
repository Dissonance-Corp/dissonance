//! The card under the rail + sidebar: voice connection (while in a call)
//! and you (avatar, status, mic/deafen/settings).

use crate::widgets::Tip as _;
use dissonance_core::models::{DrawPolicy, DRAW_FADES};
use crate::app::DissonanceApp;
use crate::widgets::{self, Avatar, Tone};
use crate::{icons, theme};
use crate::i18n::{t, tf};
use dissonance_core::config::{LiveHint, LiveQuality, LiveSettings};
use dissonance_core::media::{ShareKind, ShareSource};
use dissonance_core::store::{ShareAudio, VoiceLink};
use dissonance_core::Cmd;
use egui::{Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText, Sense, Stroke, Ui, Vec2};

pub fn card(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    Frame::NONE
        .fill(p.rail_bg)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(crate::theme::cr(16))
        .shadow(ui.visuals().popup_shadow)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            if app.store.voice_session().is_some() {
                voice_block(app, ui);
                widgets::hline(ui);
            }
            user_bar(app, ui);
        });
}

/// The call panel (web `VoiceControlsBar`): the live strip while you
/// stream, then a mixing-desk status ("LIVE" with a glowing LED and the
/// signal) over your voice's moving strip, the room "in" the server, and
/// the actions.
fn voice_block(app: &mut DissonanceApp, ui: &mut Ui) {
    let Some(session) = app.store.voice_session() else { return };
    let p = theme::pal();
    if session.screen_share == dissonance_core::store::ShareState::On {
        live_strip(app, ui);
    }

    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
    if app.store.audio_config().show_voice_wave && !session.connecting {
        voice_wave(app, ui, rect, session.muted || session.deafened);
    }
    let inner = rect.shrink2(Vec2::new(10.0, 0.0));
    // Hang up (web `voice-hang-up`): discreet grey, red only on hover, a
    // handset laid down (Phone turned 135°).
    let leave = Rect::from_center_size(egui::pos2(inner.right() - 16.0, inner.center().y), Vec2::splat(32.0));
    let leave_resp = ui.interact(leave, ui.id().with("panel_leave"), Sense::click());
    let (bg, fg) = if leave_resp.hovered() { (p.red, Color32::WHITE) } else { (theme::shade(p.rail_bg, 1.1), p.text_muted) };
    ui.painter().rect_filled(leave, crate::theme::cr(8), bg);
    let handset = ui.fonts(|f| f.layout_no_wrap(icons::PHONE.to_string(), FontId::proportional(16.0), fg));
    let angle = 135f32.to_radians();
    let half = handset.size() / 2.0;
    // TextShape turns around its top-left corner: place it so the glyph's
    // middle lands on the key's.
    let turned = egui::emath::Rot2::from_angle(angle) * half;
    ui.painter().add(egui::epaint::TextShape::new(leave.center() - turned, handset, fg).with_angle(angle));
    if leave_resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("sidebar.disconnect")).clicked() {
        let _ = app.cmd_tx.send(Cmd::VoiceLeave);
    }

    let text_rect = Rect::from_min_max(egui::pos2(inner.left() + 4.0, inner.top()), egui::pos2(leave.left() - 8.0, inner.bottom()));
    let text_resp = ui.interact(text_rect, ui.id().with("panel_room"), Sense::click());
    let (led, label) = match session.link {
        _ if session.connecting => (p.yellow, t("voicePanel.connecting").to_string()),
        VoiceLink::Reconnecting => (p.yellow, t("voicePanel.reconnecting").to_string()),
        VoiceLink::Rejoining { attempt } => (p.yellow, tf("voicePanel.rejoining", &[("n", &attempt.to_string())])),
        _ => (p.green, t("sidebar.live").to_string()),
    };
    let top = text_rect.top() + 16.0;
    let dot = egui::pos2(text_rect.left() + 4.0, top);
    if led == p.green {
        ui.painter().circle_filled(dot, 7.0, led.gamma_multiply(0.18));
    }
    ui.painter().circle_filled(dot, 4.0, led);
    // Letter-spaced like the web's tracking-[0.1em].
    let mut x = dot.x + 10.0;
    for ch in label.chars() {
        let g = ui.fonts(|f| f.layout_no_wrap(ch.to_string(), theme::strong_font(12.0), led));
        ui.painter().galley(egui::pos2(x, top - g.size().y / 2.0), g.clone(), led);
        x += g.size().x + 1.2;
    }
    if !session.connecting {
        ping(ui, egui::pos2(x + 6.0, top), session.rtt_ms);
    }
    let channel = app.store.channel_title(&session.channel_id).unwrap_or_else(|| t("serverSettings.channels.voice").into());
    let channel = channel.trim_start_matches(['#', ' ']).to_string();
    let server = app
        .store
        .servers()
        .into_iter()
        .find(|s| app.store.server_detail(&s.id).is_some_and(|d| d.channels.iter().any(|c| c.id == session.channel_id)))
        .map(|s| s.name);
    // Channel 15 px, "in <server>" 12 px, on one baseline (egui lines
    // mixed sizes up by their bottoms, which drops the small text).
    let lock = if session.encrypted { format!("{} ", icons::LOCK) } else { String::new() };
    // Both with their emoji as pictures.
    let name = super::markdown::line(ui, &format!("{lock}{channel}"), theme::strong_font(15.0), p.text, text_rect.width());
    let name_pos = egui::pos2(text_rect.left(), top + 12.0);
    let baseline = name_pos.y + first_baseline(&name.galley);
    let name_w = name.size().x;
    name.paint(ui, name_pos, p.text);
    if let Some(server) = server {
        let room = text_rect.width() - name_w;
        if room > 24.0 {
            let small = super::markdown::line(ui, &format!(" {}", tf("voicePanel.inServer", &[("server", &server)])), theme::strong_font(12.0), p.text_faint, room);
            let y = baseline - first_baseline(&small.galley);
            small.paint(ui, egui::pos2(name_pos.x + name_w, y), p.text_faint);
        }
    }
    if text_resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("sidebar.openCall")).clicked() {
        app.call_view = true;
    }

    if !session.connecting && session.share.is_none() && session.screen_share == dissonance_core::store::ShareState::Off && session.can_video {
        game_share_card(app, ui);
    }

    if !session.connecting {
        Frame::NONE.inner_margin(Margin { left: 10, right: 10, top: 0, bottom: 10 }).show(ui, |ui| {
            let video = session.can_video;
            // A call with a friend has no (server) soundboard.
            let sounds = dissonance_core::dm_call::conversation_of(&session.channel_id).is_none();
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.columns(if video { 3 } else { 1 } + usize::from(sounds), |cols| {
                let mut i = 0;
                if video {
                    cols[0].vertical_centered_justified(|ui| super::call::camera_button(app, ui, session.camera, false));
                    cols[1].vertical_centered_justified(|ui| super::call::share_button(app, ui, session.screen_share, false));
                    i = 2;
                }
                if sounds {
                    cols[i].vertical_centered_justified(|ui| super::soundboard::button(app, ui, false));
                    i += 1;
                }
                cols[i].vertical_centered_justified(|ui| {
                    let tone = if app.call_view { Tone::Active } else { Tone::Normal };
                    if ui.add(wide(icons::USERS, t("voicePanel.showCall"), tone)).clicked() {
                        app.call_view = !app.call_view;
                    }
                });
            });
        });
    }
}

/// A game is running and nobody sees it yet (web `GameShareCard`):
/// "Playing <game>" in one row, with "Stream" to share its window at once
/// and a key to wave it away (until another game starts).
fn game_share_card(app: &mut DissonanceApp, ui: &mut Ui) {
    // Screenshots: `DISSONANCE_GAME=<name>` stands for a running game.
    let shot_game = std::env::var("DISSONANCE_GAME").ok().filter(|_| crate::shot::Shot::active());
    let Some(game) = shot_game.or_else(|| app.store.game()) else {
        app.game_share_dismissed = None;
        return;
    };
    if app.game_share_dismissed.as_deref() == Some(game.as_str()) {
        return;
    }
    let p = theme::pal();
    // The web tints the card with its icon's colour; purple without one.
    let accent = crate::theme::pal().accent;
    let (outer, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 50.0 + 8.0), Sense::hover());
    let card = Rect::from_min_max(egui::pos2(outer.left() + 10.0, outer.top()), egui::pos2(outer.right() - 10.0, outer.bottom() - 8.0));
    let radius = crate::theme::cr(13);
    let base = theme::shade(p.rail_bg, 1.1);
    let tint = accent.gamma_multiply(0.13);
    // linear-gradient(90deg, accent 13%, #1E1F23 75%)
    ui.painter().add(super::game_card::wash(card, radius, |x, _| {
        let k = (x / 0.75).min(1.0);
        let over = tint.gamma_multiply(1.0 - k);
        let a = over.a() as f32 / 255.0;
        Color32::from_rgb(
            (base.r() as f32 * (1.0 - a) + over.r() as f32) as u8,
            (base.g() as f32 * (1.0 - a) + over.g() as f32) as u8,
            (base.b() as f32 * (1.0 - a) + over.b() as f32) as u8,
        )
    }));
    ui.painter().rect_stroke(card, radius, Stroke::new(1.0_f32, accent.gamma_multiply(0.33)), egui::StrokeKind::Inside);

    // Icon: the WoW: Forever one for WoW, else a gamepad.
    let icon = Rect::from_min_size(egui::pos2(card.left() + 9.0, card.center().y - 17.0), Vec2::splat(34.0));
    ui.painter().rect_stroke(icon, crate::theme::cr(9), Stroke::new(1.5_f32, accent.gamma_multiply(0.6)), egui::StrokeKind::Outside);
    if super::game_card::is_wow(&game) {
        egui::Image::new(super::game_card::wow_badge()).corner_radius(crate::theme::cr(9)).paint_at(ui, icon);
    } else {
        ui.painter().rect_filled(icon, crate::theme::cr(9), p.surface);
        ui.painter().text(icon.center(), Align2::CENTER_CENTER, icons::GAMEPAD_2, FontId::proportional(18.0), accent);
    }

    // Dismiss, then "Stream", from the right.
    let close = Rect::from_center_size(egui::pos2(card.right() - 6.0 - 10.0, card.center().y), Vec2::splat(20.0));
    let close_resp = ui.interact(close, ui.id().with("game_share_dismiss"), Sense::click());
    let close_color = if close_resp.hovered() { p.text } else { p.text_faint };
    ui.painter().text(close.center(), Align2::CENTER_CENTER, icons::X, FontId::proportional(13.0), close_color);
    if close_resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("call.dismissSuggestion")).clicked() {
        app.game_share_dismissed = Some(game.clone());
    }
    let label = ui.fonts(|f| f.layout_no_wrap(t("call.stream").to_string(), theme::strong_font(12.0), Color32::WHITE));
    let bw = 10.0 + 15.0 + 6.0 + label.size().x + 10.0;
    let stream = Rect::from_min_size(egui::pos2(close.left() - 4.0 - bw, card.center().y - 15.0), Vec2::new(bw, 30.0));
    let stream_resp = ui.interact(stream, ui.id().with("game_share_stream"), Sense::click());
    let fill = if stream_resp.hovered() { crate::theme::pal().accent_hover } else { accent };
    ui.painter().rect_filled(stream, crate::theme::cr(10), fill);
    ui.painter().text(egui::pos2(stream.left() + 10.0 + 7.5, stream.center().y), Align2::CENTER_CENTER, icons::SCREEN_SHARE, FontId::proportional(15.0), Color32::WHITE);
    ui.painter().galley(egui::pos2(stream.left() + 10.0 + 15.0 + 6.0, stream.center().y - label.size().y / 2.0), label, Color32::WHITE);
    let stream_tip = tf("call.streamGame", &[("game", &game)]);
    if stream_resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(stream_tip).clicked() {
        stream_game(app, ui.ctx(), &game);
    }

    // "PLAYING" over the name.
    let text_left = icon.right() + 10.0;
    let room = (stream.left() - 8.0 - text_left).max(20.0);
    let mut x = text_left;
    let caps = t("call.playingLabel").to_uppercase();
    for ch in caps.chars() {
        let g = ui.fonts(|f| f.layout_no_wrap(ch.to_string(), theme::strong_font(9.5), accent));
        ui.painter().galley(egui::pos2(x, card.center().y - 14.0), g.clone(), accent);
        x += g.size().x + 1.0;
    }
    let name = widgets::elided(ui, &game, theme::strong_font(13.0), p.text, room);
    ui.painter().galley(egui::pos2(text_left, card.center().y - 1.0), name, p.text);
}

/// "Stream" on the game card: that game's window right away when we can
/// find it (Windows), else the usual picker.
fn stream_game(app: &mut DissonanceApp, ctx: &egui::Context, game: &str) {
    if dissonance_core::media::picker_only() {
        let source = ShareSource { kind: ShareKind::SystemPicker, id: 0, title: t("share.screen").into() };
        let _ = app.cmd_tx.send(Cmd::VoiceScreenShare { source: Some(source) });
        return;
    }
    match dissonance_core::games::game_window(game) {
        Some((id, title)) => {
            let source = ShareSource { kind: ShareKind::Window, id, title };
            let _ = app.cmd_tx.send(Cmd::VoiceScreenShare { source: Some(source) });
        }
        None => super::share_picker::open(app, ctx, false),
    }
}

/// Baseline of a galley's first row, from its top.
fn first_baseline(g: &egui::Galley) -> f32 {
    g.rows.first().and_then(|r| r.glyphs.first()).map_or(g.size().y * 0.8, |gl| gl.pos.y)
}

/// The web's `VoicePing`: four signal bars coloured by the round-trip time,
/// then the number ("42 ms", or "Measuring…").
fn ping(ui: &Ui, left_center: egui::Pos2, rtt_ms: Option<u32>) {
    let p = theme::pal();
    let (lit, color) = match rtt_ms {
        Some(ms) if ms < 100 => (3, p.green),
        Some(ms) if ms < 200 => (2, p.yellow),
        Some(_) => (1, p.red),
        None => (0, p.text_faint),
    };
    let bottom = left_center.y + 6.0;
    for (i, h) in [4.0_f32, 6.5, 9.0, 12.0].into_iter().enumerate() {
        let x = left_center.x + i as f32 * 4.3;
        let bar = Rect::from_min_max(egui::pos2(x, bottom - h), egui::pos2(x + 3.0, bottom));
        ui.painter().rect_filled(bar, crate::theme::cr(1), if i < lit { color } else { p.border });
    }
    let text = match rtt_ms {
        Some(0) => "<1 ms".into(),
        Some(ms) => format!("{ms} ms"),
        None => t("voicePanel.measuring").into(),
    };
    ui.painter().text(
        egui::pos2(left_center.x + 16.0 + 4.0, left_center.y),
        Align2::LEFT_CENTER,
        text,
        theme::strong_font(12.0),
        p.text_muted,
    );
}

/// Your voice as bars scrolling behind the panel (the web's `VoiceWave`,
/// fed here by the mic level history: the core exposes no spectrum).
/// Muted or deafened it rests, like the web's: the level is read before the
/// mic is silenced, so it would move while nothing leaves the computer.
fn voice_wave(app: &DissonanceApp, ui: &mut Ui, rect: Rect, closed: bool) {
    const BAR: f32 = 3.0;
    const GAP: f32 = 5.0;
    const REST: f32 = 0.08;
    let p = theme::pal();
    let count = ((rect.width() + GAP) / (BAR + GAP)).floor().max(1.0) as usize;
    let id = ui.id().with("voice_wave");
    let level = if closed { 0.0 } else { app.store.audio_level.get().clamp(0.0, 1.0) };
    let target = REST + (1.0 - REST) * level.powf(0.8);
    let mut bars: Vec<f32> = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let now = ui.input(|i| i.time);
    let last: f64 = ui.data(|d| d.get_temp(id.with("t"))).unwrap_or(0.0);
    // A new bar every 60 ms scrolls in from the right; the newest eases in.
    if bars.len() != count {
        bars = vec![REST; count];
    }
    if now - last > 0.06 {
        bars.remove(0);
        bars.push(REST);
        ui.data_mut(|d| d.insert_temp(id.with("t"), now));
    }
    if let Some(b) = bars.last_mut() {
        *b += (target - *b) * if target > *b { 0.6 } else { 0.18 };
    }
    let offset = (rect.width() - (count as f32 * (BAR + GAP) - GAP)) / 2.0;
    let painter = ui.painter_at(rect);
    for (i, h) in bars.iter().enumerate() {
        let alpha = ((h - REST) / 0.12).clamp(0.0, 1.0);
        if alpha <= 0.0 {
            continue;
        }
        let bar_h = (h * rect.height() * 0.9).max(BAR);
        let r = Rect::from_min_size(
            egui::pos2(rect.left() + offset + i as f32 * (BAR + GAP), rect.center().y - bar_h / 2.0),
            Vec2::new(BAR, bar_h),
        );
        painter.rect_filled(r, crate::theme::cr(2), p.accent.gamma_multiply(0.3 * alpha));
    }
    ui.data_mut(|d| d.insert_temp(id, bars));
    crate::widgets::repaint_ambient(ui.ctx(), std::time::Duration::from_millis(33));
}

/// While you stream (web `LiveStrip`): red strip with the elapsed time,
/// what's shared, its quality and sound, and the stream menu (quality,
/// frame rate, optimise for, screen sound, switch source, stop).
fn live_strip(app: &mut DissonanceApp, ui: &mut Ui) {
    let Some(share) = app.store.voice_session().and_then(|s| s.share) else { return };
    let p = theme::pal();
    let live = app.store.live_settings();
    let secs = ((chrono::Utc::now().timestamp_millis() - share.since_ms).max(0) / 1000) as u64;
    let elapsed = if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius { nw: 15, ne: 15, sw: 0, se: 0 }, p.red.gamma_multiply(0.15));
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0_f32, p.red.gamma_multiply(0.35)));
    let dot = egui::pos2(rect.left() + 18.0, rect.center().y);
    ui.painter().circle_filled(dot, 8.0, p.red.gamma_multiply(0.25));
    ui.painter().circle_filled(dot, 5.0, p.red);
    let mut job = egui::text::LayoutJob::default();
    job.append(&format!("{}  ", t("sidebar.live")), 0.0, egui::TextFormat::simple(theme::strong_font(12.0), p.red));
    job.append(&elapsed, 0.0, egui::TextFormat::simple(theme::strong_font(12.0), p.text));
    let g = ui.fonts(|f| f.layout_job(job));
    ui.painter().galley(egui::pos2(dot.x + 14.0, rect.top() + 8.0), g, p.text);

    // "Screen · 1080p · 30 fps" and whether its sound goes along.
    let surface = match share.source.kind {
        ShareKind::Window => t("share.window"),
        ShareKind::Screen | ShareKind::SystemPicker => t("share.screen"),
    };
    let what = format!("{surface} · {} · {} fps", crate::views::share_picker::quality_label(live.quality), live.fps());
    let g = widgets::elided(ui, &what, FontId::proportional(11.0), p.text_muted, rect.width() - 100.0);
    let sub_y = rect.top() + 25.0;
    ui.painter().galley(egui::pos2(dot.x + 14.0, sub_y), g.clone(), p.text_muted);
    let (icon, color, tip) = match share.audio {
        ShareAudio::On => (icons::VOLUME_2, p.text_muted, t("share.withSound")),
        ShareAudio::Off => (icons::VOLUME_X, p.red, t("share.withoutSound")),
        ShareAudio::Unavailable => (icons::VOLUME_X, p.red, t("share.soundUnavailable")),
    };
    let ic = Rect::from_center_size(egui::pos2(dot.x + 14.0 + g.size().x + 12.0, sub_y + g.size().y / 2.0), Vec2::splat(14.0));
    ui.painter().text(ic.center(), Align2::CENTER_CENTER, icon, FontId::proportional(12.0), color);
    ui.interact(ic, ui.id().with("live_audio_mark"), Sense::hover()).tip(tip);

    // Stream menu.
    let btn = Rect::from_center_size(egui::pos2(rect.right() - 22.0, rect.center().y), Vec2::splat(30.0));
    let resp = ui.interact(btn, ui.id().with("live_options"), Sense::click());
    let popup = ui.make_persistent_id("live_options_popup");
    let open = ui.memory(|m| m.is_popup_open(popup));
    // Web `LiveStrip`: Settings2, light grey, white on hover, accent while open.
    let color = if open {
        p.accent
    } else if resp.hovered() {
        Color32::WHITE
    } else {
        crate::theme::pal().text_normal
    };
    ui.painter().text(btn.center(), Align2::CENTER_CENTER, icons::SETTINGS_2, FontId::proportional(18.0), color);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("share.options"));
    if crate::shot::Shot::active() {
        // `share-options:` scene: open the menu once the share is up.
        static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if std::env::var("DISSONANCE_SCREEN").is_ok_and(|v| v.starts_with("share-options:"))
            && !DONE.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            ui.memory_mut(|m| m.open_popup(popup));
        }
    }
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    live_options_popup(app, ui, popup, &resp);
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
}

/// The live's options (web `LiveOptions`): quality, frame rate, optimise
/// for, screen sound, switch source, stop. Opens above `anchor`.
pub(crate) fn live_options_popup(app: &mut DissonanceApp, ui: &mut Ui, popup: egui::Id, anchor: &egui::Response) {
    let Some(share) = app.store.voice_session().and_then(|s| s.share) else { return };
    let p = theme::pal();
    let live = app.store.live_settings();
    egui::popup::popup_above_or_below_widget(ui, popup, anchor, egui::AboveOrBelow::Above, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_width(268.0);
        let mut next = live;
        widgets::menu_heading(ui, t("share.stream"));
        ui.add_space(4.0);
        let field = |ui: &mut Ui, label: &str| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.label(RichText::new(label).font(theme::strong_font(12.0)).color(p.text));
            });
        };
        // A line of explanation under a choice. It wraps inside the card: in a row it
        // never did, and a long one ("Never": pen strokes stay…) made the whole card wider.
        let hint = |ui: &mut Ui, text: &str| {
            egui::Frame::NONE.inner_margin(egui::Margin::symmetric(8, 0)).show(ui, |ui| {
                // Not the menu's justified layout: it spreads a wrapped line's words edge to edge.
                ui.with_layout(Layout::top_down(Align::LEFT), |ui| ui.add(egui::Label::new(theme::faint(text)).wrap()));
            });
        };
        field(ui, t("share.quality"));
        let q: Vec<_> = LiveQuality::ALL.iter().map(|q| (*q, crate::views::share_picker::quality_label(*q))).collect();
        widgets::segmented(ui, &mut next.quality, &q);
        field(ui, t("share.fps"));
        let labels: Vec<String> = LiveSettings::FPS.iter().map(|f| format!("{f} fps")).collect();
        let fps: Vec<(u32, &str)> = LiveSettings::FPS.iter().zip(&labels).map(|(f, l)| (*f, l.as_str())).collect();
        widgets::segmented(ui, &mut next.fps, &fps);
        field(ui, t("share.optimiseFor"));
        widgets::segmented(ui, &mut next.hint, &[(LiveHint::Motion, t("share.motion")), (LiveHint::Detail, t("share.detail"))]);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label(RichText::new(icons::VOLUME_2).size(15.0).color(p.text_muted));
            ui.label(RichText::new(t("share.screenSound")).font(theme::strong_font(12.0)).color(p.text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.0);
                widgets::toggle(ui, &mut next.audio);
            });
        });
        if share.audio == ShareAudio::Unavailable {
            hint(ui, t("share.soundUnsupported"));
        }
        if next != live {
            let _ = app.cmd_tx.send(Cmd::SetLiveSettings { settings: next });
        }
        ui.add_space(6.0);
        if ui.add(widgets::MenuItem::new(t("share.switch")).icon(icons::MONITOR_UP)).clicked() {
            ui.memory_mut(|m| m.close_popup());
            super::call::switch_share_source(app, ui.ctx());
        }
        // Who may draw on this live, and clearing what's on it.
        ui.add_space(4.0);
        widgets::hline(ui);
        ui.add_space(4.0);
        widgets::menu_heading(ui, t("live.draw.section"));
        field(ui, t("live.draw.who"));
        let mut policy = app.store.my_live_policy();
        let options = [(DrawPolicy::All, t("live.draw.all")), (DrawPolicy::Laser, t("live.draw.laser")), (DrawPolicy::Off, t("live.draw.off"))];
        let mut fade = app.store.my_live_fade();
        if widgets::segmented(ui, &mut policy, &options) {
            let _ = app.cmd_tx.send(Cmd::SetLiveDrawPolicy { policy, fade });
        }
        hint(
            ui,
            t(match policy {
                DrawPolicy::All => "live.draw.allHint",
                DrawPolicy::Laser => "live.draw.laserHint",
                DrawPolicy::Off => "live.draw.offHint",
            }),
        );
        // Only the pen leaves ink that stays: with "laser only" or "nobody" there is nothing to time.
        if policy == DrawPolicy::All {
            field(ui, t("live.draw.fade"));
            let labels: Vec<String> = DRAW_FADES.iter().map(|f| fade_label(*f)).collect();
            let options: Vec<(u32, &str)> = DRAW_FADES.iter().copied().zip(labels.iter().map(String::as_str)).collect();
            if widgets::segmented(ui, &mut fade, &options) {
                let _ = app.cmd_tx.send(Cmd::SetLiveDrawPolicy { policy, fade });
            }
            hint(ui, &fade_hint(fade));
        }
        ui.add_space(2.0);
        if ui.add(widgets::MenuItem::new(t("draw.clear")).icon(icons::TRASH_2).danger()).clicked() {
            ui.memory_mut(|m| m.close_popup());
            if let Some(me) = app.store.me() {
                let _ = app.cmd_tx.send(Cmd::VoiceDrawClear { target: me.id });
            }
        }
        ui.add_space(4.0);
        widgets::hline(ui);
        ui.add_space(4.0);
        if ui.add(widgets::MenuItem::new(t("share.stop")).icon(icons::SCREEN_SHARE_OFF).danger()).clicked() {
            let _ = app.cmd_tx.send(Cmd::VoiceScreenShare { source: None });
            ui.memory_mut(|m| m.close_popup());
        }
    });
}

/// Full-width 36px button used in the voice block.
/// A time pen strokes may stay on a live, as the menus show it: "Never", "10 s", "1 min".
pub(crate) fn fade_label(fade: u32) -> String {
    match fade {
        0 => t("live.draw.fadeNever").to_string(),
        f if f < 60 => tf("live.draw.seconds", &[("n", &f.to_string())]),
        f => tf("live.draw.minutes", &[("n", &(f / 60).to_string())]),
    }
}

/// The line under that choice: what happens to pen strokes with `fade`.
pub(crate) fn fade_hint(fade: u32) -> String {
    if fade == 0 {
        t("live.draw.fadeNeverHint").to_string()
    } else {
        tf("live.draw.fadeHint", &[("time", &fade_label(fade))])
    }
}

pub fn wide<'a>(icon: &'a str, tip: &'a str, tone: Tone) -> impl egui::Widget + 'a {
    move |ui: &mut Ui| {
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 40.0), Sense::click());
        let p = theme::pal();
        let hovered = resp.hovered();
        let radius = crate::theme::cr(12);
        // Web `VoiceControlsBar`: grey keys, green camera, purple while
        // starting; "stop the live" is a red tint with a red ring.
        let (bg, fg) = match tone {
            Tone::Active => (if hovered { p.accent_hover } else { p.accent }, p.accent_text),
            Tone::Go => (if hovered { theme::shade(p.green, 0.88) } else { p.green }, egui::Color32::WHITE),
            Tone::Danger => (p.red.gamma_multiply(if hovered { 0.25 } else { 0.15 }), crate::theme::pal().text_danger),
            Tone::Normal | Tone::QuietDanger => (if hovered { p.input_bg } else { p.surface }, if hovered { p.text } else { p.text_muted }),
        };
        ui.painter().rect_filled(rect, radius, bg);
        if tone == Tone::Danger {
            ui.painter().rect_stroke(rect, radius, egui::Stroke::new(1.0_f32, p.red.gamma_multiply(0.6)), egui::StrokeKind::Inside);
        }
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(19.0), fg);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip)
    }
}

/// You (web `UserBar`): square photo with the status square, name and your
/// note (or game, or status), and the keys — mic, headphones, settings —
/// grouped on one fill. The left part opens the status menu.
fn user_bar(app: &mut DissonanceApp, ui: &mut Ui) {
    let Some(me) = app.store.me() else { return };
    let p = theme::pal();
    let session = app.store.voice_session();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
    let card = ui.max_rect();

    // Keys, right to left, on one rounded fill.
    let key = |ui: &mut Ui, at: Rect, icon: &str, tip: &str, alert: bool, enabled: bool| -> bool {
        let resp = ui.interact(at, ui.id().with(("me_key", tip)), if enabled { Sense::click() } else { Sense::hover() });
        let hot = enabled && resp.hovered();
        if hot {
            ui.painter().rect_filled(at, crate::theme::cr(9), theme::shade(p.hover_bg, 1.15));
        }
        let fg = if alert {
            p.red
        } else if !enabled {
            p.text_faint.gamma_multiply(0.6)
        } else if hot {
            p.text
        } else {
            p.text_muted
        };
        ui.painter().text(at.center(), Align2::CENTER_CENTER, icon, FontId::proportional(18.0), fg);
        let resp = resp.tip(tip);
        enabled && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    };
    let group = Rect::from_min_max(egui::pos2(rect.right() - 8.0 - (3.0 * 32.0 + 2.0 * 2.0 + 6.0), rect.center().y - 19.0), egui::pos2(rect.right() - 8.0, rect.center().y + 19.0));
    // A shade above the card (the web's keys sit on their own fill).
    ui.painter().rect_filled(group, crate::theme::cr(12), p.surface);
    let slot = |i: usize| Rect::from_min_size(egui::pos2(group.left() + 3.0 + i as f32 * 34.0, group.top() + 3.0), Vec2::splat(32.0));
    let (muted, deafened, can_speak) = session.as_ref().map_or((false, false, false), |s| (s.muted, s.deafened, s.can_speak));
    let in_call = session.is_some();
    // The tour: the mic and headphones, the gear, and me.
    super::tour::mark(ui, super::tour::Target::Voice, slot(0).union(slot(1)));
    super::tour::mark(ui, super::tour::Target::Settings, slot(2));
    let mic_tip = t(if !in_call { "userbar.joinFirst" } else if muted { "userbar.unmute" } else { "userbar.mute" });
    if key(ui, slot(0), if muted { icons::MIC_OFF } else { icons::MIC }, mic_tip, muted, in_call && can_speak) {
        let _ = app.cmd_tx.send(Cmd::VoiceMute { muted: !muted });
    }
    let deaf_tip = t(if !in_call { "userbar.joinFirst" } else if deafened { "userbar.undeafen" } else { "userbar.deafen" });
    if key(ui, slot(1), if deafened { icons::HEADPHONE_OFF } else { icons::HEADPHONES }, deaf_tip, deafened, in_call) {
        let _ = app.cmd_tx.send(Cmd::VoiceDeafen { deafened: !deafened });
    }
    if key(ui, slot(2), icons::SETTINGS, t("userbar.userSettings"), false, true) {
        app.settings_open = true;
    }

    // Photo + name + note: opens the status menu.
    let left = Rect::from_min_max(egui::pos2(rect.left() + 6.0, rect.center().y - 22.0), egui::pos2(group.left() - 6.0, rect.center().y + 22.0));
    let resp = ui.interact(left, ui.id().with("me_button"), Sense::click());
    super::tour::mark(ui, super::tour::Target::Me, left);
    let popup = ui.make_persistent_id("status_popup");
    let open = ui.memory(|m| m.is_popup_open(popup));
    if resp.hovered() || open {
        ui.painter().rect_filled(left, crate::theme::cr(12), p.hover_bg.gamma_multiply(0.5));
    }
    let av_rect = Rect::from_min_size(egui::pos2(left.left() + 4.0, left.center().y - 18.0), Vec2::splat(36.0));
    let url = super::media_url(app, me.avatar_url.as_deref());
    let status_s = super::status_of(app, &me.id).unwrap_or_else(|| me.status.clone());
    let status = Some(status_s.as_str());
    Avatar::new(&me.display_name, &me.id, 36.0)
        .url(url.clone())
        .status(widgets::status_color(status), if resp.hovered() || open { theme::shade(p.surface, 1.08) } else { p.surface })
        .mobile(super::is_mobile(app, &me.id))
        .paint_at(ui, av_rect);
    let chevron_x = left.right() - 10.0;
    let x = av_rect.right() + 10.0;
    let max_w = (chevron_x - 12.0 - x).max(10.0);
    let name = widgets::elided(ui, &me.display_name, theme::strong_font(14.0), p.text, max_w);
    let sub_text = match app.store.game().filter(|_| app.store.game_enabled()) {
        Some(game) => game.to_string(),
        None if !app.custom_status.is_empty() => app.custom_status.clone(),
        None => super::status_label(status).to_string(),
    };
    let sub = widgets::elided(ui, &sub_text, FontId::proportional(12.0), p.text_faint, max_w);
    let top = left.center().y - (name.size().y + sub.size().y) / 2.0;
    ui.painter().galley(egui::pos2(x, top), name.clone(), p.text);
    ui.painter().galley(egui::pos2(x, top + name.size().y), sub, p.text_faint);
    ui.painter().text(
        egui::pos2(chevron_x, left.center().y),
        Align2::CENTER_CENTER,
        if open { icons::CHEVRON_DOWN } else { icons::CHEVRON_UP },
        FontId::proportional(14.0),
        p.text_faint,
    );
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    // Screenshot runs: `DISSONANCE_OPEN=status` opens this menu once.
    if crate::shot::Shot::active() && std::env::var("DISSONANCE_OPEN").is_ok_and(|v| v == "status") {
        static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
            ui.memory_mut(|m| m.open_popup(popup));
        }
    }
    if ui.memory(|m| m.is_popup_open(popup)) {
        status_menu(app, ui, popup, card, &me, url, &status_s);
    } else if let Some(draft) = app.custom_status_draft.take() {
        save_custom_status(app, draft);
    }
}

pub(super) fn save_custom_status(app: &mut DissonanceApp, draft: String) {
    let next = draft.trim().to_string();
    if next != app.custom_status {
        app.custom_status = next.clone();
        dissonance_core::config::update(|c| c.custom_status = next);
    }
}

/// The status menu (web `UserBar` popover): banner in your color, square
/// photo, name and email, your note (saved on Enter or when the menu
/// closes), the four statuses as 2×2 cards, and settings. As wide as the
/// card, sitting on top of it.
#[allow(clippy::too_many_arguments)]
fn status_menu(
    app: &mut DissonanceApp,
    ui: &mut Ui,
    popup: egui::Id,
    card: Rect,
    me: &dissonance_core::models::Me,
    url: Option<String>,
    status: &str,
) {
    let p = theme::pal();
    let width = card.width() + 2.0;
    let area = egui::Area::new(popup.with("area"))
        .order(egui::Order::Foreground)
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(egui::pos2(card.left() - 1.0, card.top() - 8.0))
        .show(ui.ctx(), |ui| {
            Frame::NONE
                .fill(p.rail_bg)
                .stroke(Stroke::new(1.0_f32, p.surface))
                .corner_radius(crate::theme::cr(16))
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    // Banner.
                    // Web `DEFAULT_BANNER`.
                    let banner = me.banner_color.as_deref().and_then(theme::parse_hex).unwrap_or(crate::theme::pal().accent);
                    let (b, _) = ui.allocate_exact_size(Vec2::new(width, 64.0), Sense::hover());
                    ui.painter().rect_filled(b, CornerRadius { nw: 16, ne: 16, sw: 0, se: 0 }, banner);
                    Frame::NONE.inner_margin(Margin { left: 14, right: 14, top: 0, bottom: 14 }).show(ui, |ui| {
                        // Photo over the banner's edge, then name and email.
                        let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::hover());
                        let photo = Rect::from_min_size(egui::pos2(row.left(), row.top() - 28.0), Vec2::splat(56.0));
                        ui.painter().rect_filled(photo.expand(4.0), crate::theme::cr(18), p.rail_bg);
                        Avatar::new(&me.display_name, &me.id, 56.0)
                            .url(url)
                            .status(widgets::status_color(Some(status)), p.rail_bg)
                            .mobile(super::is_mobile(app, &me.id))
                            .paint_at(ui, photo);
                        let x = photo.right() + 10.0;
                        let max_w = row.right() - x;
                        let name = widgets::elided(ui, &me.display_name, theme::strong_font(15.0), p.text, max_w);
                        let mail = widgets::elided(ui, &me.email, FontId::proportional(11.0), p.text_faint, max_w);
                        ui.painter().galley(egui::pos2(x, row.top() + 2.0), name, p.text);
                        ui.painter().galley(egui::pos2(x, row.top() + 21.0), mail, p.text_faint);
                        ui.add_space(12.0);

                        // The note.
                        let draft = app.custom_status_draft.get_or_insert_with(|| app.custom_status.clone());
                        let field = widgets::text_field(ui, draft, t("userbar.notePlaceholder"), Some(icons::SMILE));
                        if field.lost_focus() {
                            if let Some(d) = app.custom_status_draft.clone() {
                                save_custom_status(app, d);
                            }
                        }
                        ui.add_space(14.0);
                        ui.label(RichText::new(t("settings.account.status").to_uppercase()).font(theme::strong_font(10.0)).color(p.text_faint));
                        ui.add_space(8.0);

                        let choice = app.store.status_choice();
                        // 2×2 cards.
                        let options = [
                            ("online", icons::RADIO, t("userbar.desc.online")),
                            ("away", icons::MOON, t("userbar.desc.away")),
                            ("dnd", icons::BELL_OFF, t("userbar.desc.dnd")),
                            ("invisible", icons::EYE_OFF, t("userbar.desc.invisible")),
                        ];
                        let gap = 8.0;
                        let cw = (ui.available_width() - gap) / 2.0;
                        for row in options.chunks(2) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for (value, icon, desc) in row {
                                    let color = if *value == "invisible" { p.gray } else { widgets::status_color(Some(value)) };
                                    // The choice, not the live status (idle shows away on the avatar).
                                    let on = choice == *value;
                                    let (r, resp) = ui.allocate_exact_size(Vec2::new(cw, 86.0), Sense::click());
                                    let (fill, edge) = if on {
                                        (color.gamma_multiply(0.12), color)
                                    } else if resp.hovered() {
                                        (p.column, p.border)
                                    } else {
                                        (p.column, p.line)
                                    };
                                    ui.painter().rect(r, crate::theme::cr(12), fill, Stroke::new(1.5_f32, edge), egui::StrokeKind::Inside);
                                    let chip = Rect::from_min_size(r.min + Vec2::new(10.0, 10.0), Vec2::splat(28.0));
                                    ui.painter().rect_filled(chip, crate::theme::cr(8), color.gamma_multiply(if on { 0.3 } else { 0.18 }));
                                    ui.painter().text(chip.center(), Align2::CENTER_CENTER, *icon, FontId::proportional(15.0), color);
                                    let label = super::status_label(Some(value));
                                    ui.painter().text(egui::pos2(r.left() + 10.0, chip.bottom() + 12.0), Align2::LEFT_CENTER, label, theme::strong_font(12.0), p.text);
                                    let d = widgets::elided(ui, desc, FontId::proportional(10.0), p.text_faint, cw - 20.0);
                                    ui.painter().galley(egui::pos2(r.left() + 10.0, chip.bottom() + 21.0), d, p.text_faint);
                                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
                                        let _ = app.cmd_tx.send(Cmd::SetStatus { status: value.to_string() });
                                        app.store.set_status(value.to_string());
                                    }
                                }
                            });
                            ui.add_space(gap);
                        }
                        ui.add_space(4.0);
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
                        ui.painter().rect_filled(r, crate::theme::cr(9), if resp.hovered() { p.input_bg } else { p.surface });
                        ui.painter().text(egui::pos2(r.left() + 18.0, r.center().y), Align2::CENTER_CENTER, icons::SETTINGS, FontId::proportional(15.0), p.text_muted);
                        ui.painter().text(egui::pos2(r.left() + 34.0, r.center().y), Align2::LEFT_CENTER, t("userbar.profileSettings"), theme::strong_font(12.0), p.text);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            app.settings_open = true;
                            ui.memory_mut(|m| m.close_popup());
                        }
                        // The tour of the main parts, again: on the home screen, where they are.
                        ui.add_space(6.0);
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
                        ui.painter().rect_filled(r, crate::theme::cr(9), if resp.hovered() { p.input_bg } else { p.surface });
                        ui.painter().text(egui::pos2(r.left() + 18.0, r.center().y), Align2::CENTER_CENTER, icons::COMPASS, FontId::proportional(15.0), p.text_muted);
                        ui.painter().text(egui::pos2(r.left() + 34.0, r.center().y), Align2::LEFT_CENTER, t("tour.retake"), theme::strong_font(12.0), p.text);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            ui.memory_mut(|m| m.close_popup());
                            let _ = app.cmd_tx.send(dissonance_core::Cmd::SelectHome);
                            super::calendar::close(app);
                            app.call_view = false;
                            let me = app.store.me().map(|m| m.id).unwrap_or_default();
                            super::tour::start(app, &me);
                        }
                        ui.add_space(6.0);
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
                        ui.painter().rect_filled(r, crate::theme::cr(9), if resp.hovered() { p.input_bg } else { p.surface });
                        ui.painter().text(egui::pos2(r.left() + 18.0, r.center().y), Align2::CENTER_CENTER, icons::SPARKLES, FontId::proportional(15.0), p.text_muted);
                        ui.painter().text(egui::pos2(r.left() + 34.0, r.center().y), Align2::LEFT_CENTER, t("whatsNew.title"), theme::strong_font(12.0), p.text);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            ui.memory_mut(|m| m.close_popup());
                            super::whats_new::open(app);
                        }
                    });
                });
        });
    // Closes on a click elsewhere (but not on the button that toggles it).
    let outside = ui.input(|i| {
        i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|pos| !area.response.rect.contains(pos) && !card.contains(pos))
    });
    if outside || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui.memory_mut(|m| m.close_popup());
    }
}
