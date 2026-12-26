//! Calls between two friends from their direct conversation (`dissonance_core::dm_call`, web
//! `components/dm/IncomingCall.tsx` and `DmCallStage.tsx`): the call keys of the conversation's
//! header, the card of a friend calling, the bar to go (back) into a call, and the follow-up of
//! my own calls. The call itself shows on the call stage (`views::call`), in its own room.

use std::time::{Duration, Instant};

use dissonance_core::dm_call::{self, DmCall};
use dissonance_core::Cmd;
use egui::{Align, Align2, Context, Frame, Layout, Margin, RichText, Stroke, Ui, Vec2};

use crate::app::{DissonanceApp, ToastKind};
use crate::i18n::t;
use crate::icons;
use crate::theme;
use crate::widgets::{Avatar, Btn, IconButton, Tone};

/// Silence between two rings (a ringtone plays whole each time), and between my call's beeps.
const RING_GAP: Duration = Duration::from_millis(1200);
const CALLING_GAP: Duration = Duration::from_millis(2000);

/// What the calls keep between frames.
#[derive(Default)]
pub struct CallUi {
    /// When the ring (or my call's beep) plays next.
    next_cue: Option<Instant>,
    /// The call I am in, to hear it end (the other side hung up).
    in_call: Option<String>,
    /// The call I am making and waiting in: when it goes away unanswered, I leave its room.
    waiting: Option<String>,
}

/// The conversation of the call I am in (or joining), if the voice session is one.
pub fn my_call(app: &DissonanceApp) -> Option<String> {
    app.store.voice_session().and_then(|s| dm_call::conversation_of(&s.channel_id).map(str::to_string))
}

fn me(app: &DissonanceApp) -> String {
    app.store.me().map(|m| m.id).unwrap_or_default()
}

/// Calls (or answers) the friend of `conversation_id`, and shows the call.
pub fn call(app: &mut DissonanceApp, conversation_id: &str, video: bool, answer: bool) {
    let _ = app.cmd_tx.send(Cmd::CallFriend { conversation_id: conversation_id.to_string(), video, answer });
    app.call_view = true;
}

/// The conversation header's keys (web order: voice, then video): only between two people.
/// The header is laid out right to left, so the video key goes in first.
pub fn header_keys(app: &mut DissonanceApp, ui: &mut Ui, conversation_id: &str) {
    let here = my_call(app).as_deref() == Some(conversation_id);
    let enabled = !here;
    if ui.add_enabled(enabled, IconButton::new(icons::VIDEO, t("dmPage.videoCall")).size(32.0, 18.0)).clicked() {
        call(app, conversation_id, true, false);
    }
    if ui.add_enabled(enabled, IconButton::new(icons::PHONE, t("dmPage.voiceCall")).size(32.0, 18.0)).clicked() {
        call(app, conversation_id, false, false);
    }
}

/// Above the conversation's messages: a call goes on without me (I hung up, or answered on
/// another device) → "Join call"; I am in it but looking at the messages → back to it.
pub fn banner(app: &mut DissonanceApp, ui: &mut Ui, conversation_id: &str) {
    let Some(call) = app.store.dm_call(conversation_id) else { return };
    let here = my_call(app).as_deref() == Some(conversation_id);
    if call.state != "active" && !here {
        return;
    }
    let p = theme::pal();
    Frame::NONE.fill(p.green.gamma_multiply(0.12)).inner_margin(Margin::symmetric(16, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(icons::PHONE_CALL).size(15.0).color(p.green));
            let text = if call.state == "ringing" { t("dmCall.calling") } else { t("dmCall.ongoing") };
            ui.label(RichText::new(text).font(theme::strong_font(13.0)).color(p.text));
            if let Some(since) = call.answered_at.as_deref() {
                ui.label(RichText::new(dm_call::clock(seconds_since(since))).size(12.0).color(p.green));
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if here { t("call.backToCall") } else { t("dmCall.rejoin") };
                if ui.add(Btn::primary(label).small()).clicked() {
                    if here {
                        app.call_view = true;
                    } else {
                        self::call(app, conversation_id, false, false);
                    }
                }
            });
        });
    });
}

/// Seconds from an ISO time to now (0 when it can't be read).
pub fn seconds_since(iso: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(iso).map(|at| (chrono::Utc::now() - at.with_timezone(&chrono::Utc)).num_seconds()).unwrap_or(0)
}

/// What the call stage's header says for a call with a friend: "Calling…", or its clock.
pub fn stage_status(app: &DissonanceApp, conversation_id: &str) -> Option<(String, egui::Color32)> {
    let p = theme::pal();
    let call = app.store.dm_call(conversation_id)?;
    if call.state == "ringing" {
        return Some((t("dmCall.calling").to_string(), p.text_faint));
    }
    call.answered_at.as_deref().map(|since| (dm_call::clock(seconds_since(since)), p.green))
}

/// Every frame: the card of a friend calling (with its ring), my own call's beep and its end,
/// and the camera of a video call once its room is up.
pub fn overlay(app: &mut DissonanceApp, ctx: &Context) {
    let me = me(app);
    let mine = my_call(app);
    let calls = app.store.dm_calls();
    let ringing = calls.iter().find(|c| c.rings_for(&me) && mine.as_deref() != Some(c.conversation_id.as_str())).cloned();
    let calling = calls.iter().find(|c| c.calling_from(&me) && mine.as_deref() == Some(c.conversation_id.as_str())).is_some();

    // The ring, or my call's beep, repeated (none in do-not-disturb).
    let gap = if ringing.is_some() { Some(RING_GAP) } else if calling { Some(CALLING_GAP) } else { None };
    match gap {
        Some(gap) => {
            if !app.store.do_not_disturb() && app.call_ui.next_cue.is_none_or(|at| Instant::now() >= at) {
                let event = if ringing.is_some() { dissonance_core::cues::SoundEvent::Ring } else { dissonance_core::cues::SoundEvent::Calling };
                let length = app.store.cue(event).unwrap_or_default();
                app.call_ui.next_cue = Some(Instant::now() + length + gap);
            }
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        None => app.call_ui.next_cue = None,
    }

    // A call I was in ended while I was still in its room (web `IncomingCall`).
    let active_here = mine.as_deref().filter(|id| calls.iter().any(|c| c.conversation_id == *id && c.state == "active"));
    match (app.call_ui.in_call.clone(), active_here) {
        (_, Some(id)) => app.call_ui.in_call = Some(id.to_string()),
        (Some(id), None) => {
            app.call_ui.in_call = None;
            if mine.as_deref() == Some(id.as_str()) && !calls.iter().any(|c| c.conversation_id == id) {
                app.store.cue(dissonance_core::cues::SoundEvent::CallEnded);
            }
        }
        (None, None) => {}
    }

    follow_my_call(app, mine.as_deref(), &calls);

    // A video call: the camera turns on once the room is up.
    if let (Some(conversation_id), Some(session)) = (mine.as_deref(), app.store.voice_session()) {
        if !session.connecting && app.store.take_dm_camera_on_join(conversation_id) && session.camera == dissonance_core::store::ShareState::Off {
            let _ = app.cmd_tx.send(Cmd::VoiceCamera { enabled: true, device: None });
        }
    }

    if let Some(call) = ringing {
        incoming_card(app, ctx, &call);
    }
}

/// My call stopped ringing without an answer (declined, nobody answered): out of its room,
/// with a word about why.
fn follow_my_call(app: &mut DissonanceApp, mine: Option<&str>, calls: &[DmCall]) {
    let waiting_here = mine.and_then(|id| calls.iter().find(|c| c.conversation_id == id));
    match (app.call_ui.waiting.clone(), waiting_here) {
        (_, Some(c)) if c.state == "ringing" => app.call_ui.waiting = Some(c.conversation_id.clone()),
        (Some(id), None) if mine == Some(id.as_str()) => {
            app.call_ui.waiting = None;
            let declined = app.store.dm_call_ended().is_some_and(|e| e.conversation_id == id && e.reason.as_deref() == Some("declined"));
            let _ = app.cmd_tx.send(Cmd::VoiceLeave);
            app.call_view = false;
            app.toast(ToastKind::Info, if declined { t("dmCall.declined") } else { t("dmCall.noAnswer") });
        }
        // Answered (or I left): nothing to follow.
        _ => app.call_ui.waiting = None,
    }
}

/// A friend calling: a card at the top of the window, over everything (web `IncomingCall`).
fn incoming_card(app: &mut DissonanceApp, ctx: &Context, call: &DmCall) {
    let p = theme::pal();
    let name = call.caller_name.clone().unwrap_or_else(|| t("chat.unknownUser").to_string());
    let kind = if call.video { t("dmCall.incomingVideo") } else { t("dmCall.incomingVoice") };
    let avatar = super::media_url(app, call.caller_avatar.as_deref());
    let width = 352.0_f32.min(ctx.screen_rect().width() - 32.0);
    egui::Area::new(egui::Id::new("incoming_call"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 16.0))
        .show(ctx, |ui| {
            Frame::NONE
                .fill(p.surface)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(crate::theme::cr(16))
                .inner_margin(Margin::same(16))
                .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(110) })
                .show(ui, |ui| {
                    ui.set_width(width - 32.0);
                    ui.horizontal(|ui| {
                        // A soft pulse behind the picture while it rings.
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(48.0), egui::Sense::hover());
                        let phase = (ui.input(|i| i.time) * 1.6).fract() as f32;
                        ui.painter().circle_filled(r.center(), 24.0 + phase * 8.0, p.green.gamma_multiply(0.35 * (1.0 - phase)));
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
                        child.add(Avatar::new(&name, &call.caller_id, 48.0).circle().url(avatar));
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.add_space(4.0);
                            ui.label(RichText::new(&name).font(theme::strong_font(15.0)).color(p.text));
                            ui.label(RichText::new(kind).size(12.0).color(p.text_faint));
                        });
                    });
                    ui.add_space(12.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if ui.add(IconButton::new(icons::PHONE, t("dmCall.answer")).size(44.0, 20.0).tone(Tone::Go)).clicked() {
                            open_and_call(app, &call.conversation_id, false);
                        }
                        if ui.add(IconButton::new(icons::VIDEO, t("dmCall.answerVideo")).key()).clicked() {
                            open_and_call(app, &call.conversation_id, true);
                        }
                        if ui.add(IconButton::new(icons::PHONE_OFF, t("dmCall.decline")).key().tone(Tone::Danger)).clicked() {
                            let _ = app.cmd_tx.send(Cmd::DeclineCall { conversation_id: call.conversation_id.clone() });
                        }
                    });
                });
        });
}

/// Answering: the conversation opens behind the call, and the call shows.
fn open_and_call(app: &mut DissonanceApp, conversation_id: &str, video: bool) {
    let _ = app.cmd_tx.send(Cmd::SelectDm { conversation_id: conversation_id.to_string() });
    call(app, conversation_id, video, true);
}
