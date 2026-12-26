//! The overlay's notices: small cards over the game for what would otherwise need a look
//! at the app.
//!
//! - What the desktop notifications tell (a message that notifies me, a friend request,
//!   a nudge, a reminder): a system notification rarely shows over a game.
//! - Someone joined or left the call I am in.
//! - Someone played a soundboard sound.
//!
//! Each stays a few seconds and fades; at most [`MAX`] show at once, the oldest giving
//! way. They are one more window of the overlay (`game_overlay.rs`), click-through like
//! the call's, and they follow the overlay's "when to show": a notice that comes while
//! they may not show is dropped, not kept for later.
//!
//! This file is what doesn't depend on the system: the notices themselves, noticing who
//! came and went and who played what, and the drawing.

// Following the call and timing the notices is only asked for by the overlay's thread
// (and the tests); elsewhere only the drawing is used, by the interactive mode's file.
#![cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]

use std::collections::HashMap;
use std::time::{Duration, Instant};

use dissonance_core::config::{OverlayConfig, OverlaySize};
use dissonance_core::store::VoiceSeat;
use egui::{Align2, FontId, Rect, Stroke, StrokeKind, Ui, Vec2};

use crate::i18n::{t, tf};
use crate::widgets::{self, Avatar};
use crate::{icons, theme};

/// The window's title: how the overlay's thread finds it.
pub const TITLE: &str = "Dissonance overlay notices";
/// Notices shown at once.
pub const MAX: usize = 4;
/// How long a notice takes to come in and to go out.
const FADE_IN: Duration = Duration::from_millis(160);
const FADE_OUT: Duration = Duration::from_millis(450);
/// Between cards, and around them inside the window.
const GAP: f32 = 6.0;
const OUTSET: f32 = 3.0;

/// What a notice is about: it decides the picture beside the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A notification (a message, a friend request, a nudge, a reminder).
    Notice,
    Joined,
    Left,
    Sound,
}

/// One notice.
#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub kind: Kind,
    /// The first line: who, or the notification's title.
    pub title: String,
    /// What happened, or the message. A notification may take two lines.
    pub text: String,
    /// The person it is about, for their photo: (id, photo address already absolute).
    pub person: Option<(String, Option<String>)>,
    pub born: Instant,
}

impl Toast {
    /// A notification, as the system one would say it.
    pub fn notice(title: &str, body: &str) -> Self {
        // One paragraph: a message's line breaks would waste the two lines there are.
        let text = body.split_whitespace().collect::<Vec<_>>().join(" ");
        Self { kind: Kind::Notice, title: title.trim().to_string(), text, person: None, born: Instant::now() }
    }

    /// Someone of the call did something (`kind`), in words (`text`).
    pub fn person(kind: Kind, id: &str, name: &str, photo: Option<String>, text: String) -> Self {
        Self { kind, title: name.to_string(), text, person: Some((id.to_string(), photo)), born: Instant::now() }
    }

    /// How solid it is `age` after it came, staying `life`: in, there, out, gone (0).
    pub fn opacity(age: Duration, life: Duration) -> f32 {
        if age >= life {
            0.0
        } else if age < FADE_IN {
            age.as_secs_f32() / FADE_IN.as_secs_f32()
        } else if life - age < FADE_OUT {
            (life - age).as_secs_f32() / FADE_OUT.as_secs_f32()
        } else {
            1.0
        }
    }

    /// Whether it is coming in or going out at `age` (and has to be painted again soon).
    pub fn fading(age: Duration, life: Duration) -> bool {
        age < FADE_IN || (age < life && life - age < FADE_OUT)
    }

    fn lines(&self) -> usize {
        if self.kind == Kind::Notice { 2 } else { 1 }
    }
}

/// Adds `new` to the notices showing and drops those whose time is over. Only the
/// newest [`MAX`] stay: a burst pushes the oldest out rather than piling up.
pub fn settle(stack: &mut Vec<Toast>, new: Vec<Toast>, life: Duration, now: Instant) {
    stack.extend(new);
    stack.retain(|t| now.saturating_duration_since(t.born) < life);
    if stack.len() > MAX {
        stack.drain(..stack.len() - MAX);
    }
}

/// Someone came to the call or left it.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// (user id, name)
    Joined(String, String),
    Left(String, String),
}

/// Follows a call's people from one look to the next.
#[derive(Debug, Default)]
pub struct CallWatch {
    /// The call being followed and who was in it at the last look (id, name).
    seen: Option<(String, Vec<(String, String)>)>,
    /// The sound plays already told: who, and when theirs started.
    plays: HashMap<String, Instant>,
}

impl CallWatch {
    /// The call now (`channel`, none outside one) and its people: who came and who left
    /// since the last look, other than `me`. Entering a call, changing calls or leaving
    /// is not news about the people in it: only what changes while I am there.
    pub fn people(&mut self, channel: Option<&str>, me: &str, seats: &[VoiceSeat]) -> Vec<Change> {
        let Some(channel) = channel else {
            self.seen = None;
            return Vec::new();
        };
        // Without my own seat the list isn't the call as I am in it: it comes a moment
        // after joining, and it empties as I leave. Nothing to compare with, then.
        if !seats.iter().any(|s| s.user_id == me) {
            self.seen = Some((channel.to_string(), Vec::new()));
            return Vec::new();
        }
        let now: Vec<(String, String)> = seats.iter().map(|s| (s.user_id.clone(), s.display_name.clone())).collect();
        let mut changes = Vec::new();
        if let Some((_, before)) = self.seen.as_ref().filter(|(c, list)| c == channel && !list.is_empty()) {
            for seat in seats {
                if seat.user_id != me && !before.iter().any(|(id, _)| id == &seat.user_id) {
                    changes.push(Change::Joined(seat.user_id.clone(), seat.display_name.clone()));
                }
            }
            for (id, name) in before {
                if id != me && !now.iter().any(|(there, _)| there == id) {
                    changes.push(Change::Left(id.clone(), name.clone()));
                }
            }
        }
        self.seen = Some((channel.to_string(), now));
        changes
    }

    /// The sounds playing now (who, which, since when): those not told yet, other than
    /// `me`'s. Each play is told once; the same person playing again is a new one.
    pub fn sounds(&mut self, me: &str, plays: &[(String, Option<String>, Instant)]) -> Vec<(String, Option<String>)> {
        let mut new = Vec::new();
        for (user, sound, started) in plays {
            if self.plays.get(user) != Some(started) {
                self.plays.insert(user.clone(), *started);
                if user != me {
                    new.push((user.clone(), sound.clone()));
                }
            }
        }
        self.plays.retain(|user, _| plays.iter().any(|(u, _, _)| u == user));
        new
    }
}

/// The words of a change in the call, for its notice.
pub fn change_text(kind: Kind, sound: Option<&str>) -> String {
    match kind {
        Kind::Joined => t("overlay.toasts.joined").to_string(),
        Kind::Left => t("overlay.toasts.left").to_string(),
        Kind::Sound => match sound {
            Some(name) => tf("overlay.toasts.played", &[("sound", name)]),
            None => t("overlay.toasts.playedSome").to_string(),
        },
        Kind::Notice => String::new(),
    }
}

/// The sizes of a card, in points.
#[derive(Debug, Clone, Copy)]
struct Metrics {
    width: f32,
    photo: f32,
    title: f32,
    text: f32,
    pad: f32,
}

fn metrics(size: OverlaySize) -> Metrics {
    match size {
        OverlaySize::Small => Metrics { width: 260.0, photo: 28.0, title: 12.0, text: 11.5, pad: 8.0 },
        OverlaySize::Medium => Metrics { width: 300.0, photo: 32.0, title: 13.0, text: 12.5, pad: 10.0 },
        OverlaySize::Large => Metrics { width: 360.0, photo: 40.0, title: 15.0, text: 14.0, pad: 12.0 },
    }
}

/// A card's height: its title and one or two lines of text, or the photo if taller.
fn card_height(m: &Metrics, lines: usize) -> f32 {
    let text = m.title * 1.35 + lines as f32 * m.text * 1.35;
    (text.max(m.photo) + 2.0 * m.pad).round()
}

/// How big the window has to be for `toasts`, in points.
pub fn content_size(cfg: &OverlayConfig, toasts: &[Toast]) -> Vec2 {
    let m = metrics(cfg.size);
    let cards: f32 = toasts.iter().map(|t| card_height(&m, t.lines())).sum();
    let gaps = toasts.len().saturating_sub(1) as f32 * GAP;
    Vec2::new(m.width + 2.0 * OUTSET, cards + gaps + 2.0 * OUTSET)
}

/// Draws `toasts` (each with how solid it is now) down from the top of `area`.
pub fn paint(ui: &mut Ui, area: Rect, cfg: &OverlayConfig, toasts: &[(Toast, f32)]) {
    let m = metrics(cfg.size);
    let p = theme::pal();
    let mut y = area.top() + OUTSET;
    for (toast, solid) in toasts {
        let h = card_height(&m, toast.lines());
        let card = Rect::from_min_size(egui::pos2(area.left() + OUTSET, y), Vec2::new((area.width() - 2.0 * OUTSET).min(m.width), h));
        y += h + GAP;
        if card.width() < m.photo + 4.0 * m.pad {
            continue;
        }
        ui.scope(|ui| {
            ui.set_opacity((cfg.opacity * solid).clamp(0.0, 1.0));
            ui.painter().rect_filled(card, theme::cr(12), p.rail_bg.gamma_multiply(0.96));
            ui.painter().rect_stroke(card, theme::cr(12), Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
            // The picture: the person's photo, or what kind of notice it is.
            let photo = Rect::from_min_size(egui::pos2(card.left() + m.pad, card.center().y - m.photo / 2.0), Vec2::splat(m.photo));
            match &toast.person {
                Some((id, url)) => Avatar::new(&toast.title, id, m.photo).url(url.clone()).sound(toast.kind == Kind::Sound).paint_at(ui, photo),
                None => {
                    ui.painter().rect_filled(photo, theme::cr(8), p.accent.gamma_multiply(0.18));
                    ui.painter().text(photo.center(), Align2::CENTER_CENTER, icons::BELL, FontId::proportional(m.photo * 0.5), p.accent);
                }
            }
            // A small mark of what happened, on the photo's corner.
            let mark = match toast.kind {
                Kind::Joined => Some((icons::LOG_IN, p.green)),
                Kind::Left => Some((icons::LOG_OUT, p.text_faint)),
                Kind::Sound => Some((icons::VOLUME_2, p.accent)),
                Kind::Notice => None,
            };
            let x = photo.right() + m.pad;
            let room = (card.right() - m.pad - x).max(10.0);
            let title = widgets::elided(ui, &toast.title, theme::strong_font(m.title), p.text, room - if mark.is_some() { m.title + 6.0 } else { 0.0 });
            // The text: one line, or up to two for a notification, cut with "…".
            let mut job = egui::text::LayoutJob::simple(toast.text.clone(), FontId::proportional(m.text), p.text_muted, room);
            job.wrap = egui::text::TextWrapping { max_width: room, max_rows: toast.lines(), break_anywhere: false, overflow_character: Some('…') };
            let text = ui.fonts(|f| f.layout_job(job));
            let block = title.size().y + 2.0 + text.size().y;
            let top = card.center().y - block / 2.0;
            if let Some((icon, color)) = mark {
                ui.painter().text(egui::pos2(card.right() - m.pad, top + title.size().y / 2.0), Align2::RIGHT_CENTER, icon, FontId::proportional(m.title), color);
            }
            let title_h = title.size().y;
            ui.painter().galley(egui::pos2(x, top), title, p.text);
            ui.painter().galley(egui::pos2(x, top + title_h + 2.0), text, p.text_muted);
        });
    }
}

/// Made-up notices to look at: the interactive mode's piece and the demo. `n` picks one.
pub fn sample(n: usize) -> Toast {
    match n % 3 {
        0 => Toast::person(Kind::Joined, "sample-b", t("overlay.sampleB"), None, change_text(Kind::Joined, None)),
        1 => Toast::notice(&format!("{} · #{}", t("overlay.sampleC"), t("overlay.toasts.sampleChannel")), t("overlay.toasts.sampleMessage")),
        _ => Toast::person(Kind::Sound, "sample-d", t("overlay.sampleD"), None, change_text(Kind::Sound, Some(&tf("overlay.wheel.sample", &[("n", "3")])))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seat(id: &str) -> VoiceSeat {
        VoiceSeat {
            user_id: id.into(),
            display_name: id.to_uppercase(),
            muted: false,
            deafened: false,
            video: false,
            screen_share: false,
            quality: Default::default(),
            crypto: Default::default(),
            controllable: false,
            controlled_by: None,
        }
    }

    fn seats(ids: &[&str]) -> Vec<VoiceSeat> {
        ids.iter().map(|id| seat(id)).collect()
    }

    #[test]
    fn people_coming_and_going_are_told_and_my_own_moves_are_not() {
        let mut w = CallWatch::default();
        assert!(w.people(None, "me", &[]).is_empty());
        // I enter a call with two people in it: nobody "joined".
        assert!(w.people(Some("room"), "me", &seats(&["me", "ana", "bruno"])).is_empty());
        assert!(w.people(Some("room"), "me", &seats(&["me", "ana", "bruno"])).is_empty(), "nothing changed");
        // Carla comes, Ana goes.
        let changes = w.people(Some("room"), "me", &seats(&["me", "bruno", "carla"]));
        assert_eq!(changes, vec![Change::Joined("carla".into(), "CARLA".into()), Change::Left("ana".into(), "ANA".into())]);
        // Another call: its people are not news, and neither are the old one's.
        assert!(w.people(Some("other"), "me", &seats(&["me", "dani"])).is_empty());
        // I leave: the people I leave behind didn't "leave".
        assert!(w.people(None, "me", &[]).is_empty());
        assert!(w.people(Some("other"), "me", &seats(&["me", "dani"])).is_empty(), "back in: a fresh start");
    }

    #[test]
    fn the_list_arriving_late_or_emptying_as_i_leave_is_not_news() {
        let mut w = CallWatch::default();
        // Just joined: the room's list is still empty, then fills in.
        assert!(w.people(Some("room"), "me", &[]).is_empty());
        assert!(w.people(Some("room"), "me", &seats(&["me", "ana"])).is_empty());
        // Leaving: my seat goes with everyone's before the call is gone.
        assert!(w.people(Some("room"), "me", &seats(&["ana"])).is_empty(), "I was the one who left");
        assert!(w.people(Some("room"), "me", &[]).is_empty());
    }

    #[test]
    fn each_sound_is_told_once_and_mine_never() {
        let mut w = CallWatch::default();
        let (first, second) = (Instant::now(), Instant::now() + Duration::from_secs(2));
        let play = |user: &str, at: Instant| (user.to_string(), Some("boom".to_string()), at);
        assert_eq!(w.sounds("me", &[play("ana", first), play("me", first)]), vec![("ana".to_string(), Some("boom".to_string()))]);
        assert!(w.sounds("me", &[play("ana", first), play("me", first)]).is_empty(), "still the same plays");
        // Ana plays again while the first still sounds here: a new one.
        assert_eq!(w.sounds("me", &[play("ana", second)]).len(), 1);
        // Over, and later the same sound again: told again.
        assert!(w.sounds("me", &[]).is_empty());
        assert_eq!(w.sounds("me", &[play("ana", second)]).len(), 1);
    }

    #[test]
    fn a_notice_comes_in_stays_and_fades_out() {
        let life = Duration::from_secs(5);
        let at = |ms: u64| Toast::opacity(Duration::from_millis(ms), life);
        assert_eq!(at(0), 0.0);
        assert!(at(80) > 0.3 && at(80) < 0.7, "half way in");
        assert_eq!(at(1000), 1.0);
        assert!(at(4800) > 0.2 && at(4800) < 0.7, "on its way out");
        assert_eq!(at(5000), 0.0);
        assert_eq!(at(9000), 0.0);
        assert!(Toast::fading(Duration::from_millis(50), life) && Toast::fading(Duration::from_millis(4800), life));
        assert!(!Toast::fading(Duration::from_millis(1000), life) && !Toast::fading(Duration::from_millis(6000), life));
    }

    #[test]
    fn only_the_newest_few_show_and_each_leaves_when_its_time_is_over() {
        let life = Duration::from_secs(5);
        let start = Instant::now();
        let born = |secs: u64, name: &str| Toast { born: start + Duration::from_secs(secs), ..Toast::notice(name, "text") };
        let mut stack = Vec::new();
        settle(&mut stack, (0..6).map(|i| born(0, &i.to_string())).collect(), life, start);
        let titles = |s: &[Toast]| s.iter().map(|t| t.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&stack), ["2", "3", "4", "5"], "a burst: the oldest give way");
        settle(&mut stack, vec![born(3, "late")], life, start + Duration::from_secs(3));
        assert_eq!(titles(&stack), ["3", "4", "5", "late"]);
        // Five seconds after the first ones: only the late one is left, then none.
        settle(&mut stack, Vec::new(), life, start + Duration::from_secs(5));
        assert_eq!(titles(&stack), ["late"]);
        settle(&mut stack, Vec::new(), life, start + Duration::from_secs(8));
        assert!(stack.is_empty());
    }

    #[test]
    fn a_messages_line_breaks_are_folded_and_the_window_fits_its_cards() {
        let n = Toast::notice(" Ana · #geral ", "first line\n\n  second   line\n");
        assert_eq!((n.title.as_str(), n.text.as_str()), ("Ana · #geral", "first line second line"));
        let cfg = OverlayConfig::default();
        let one = content_size(&cfg, &[n.clone()]);
        let person = Toast::person(Kind::Joined, "b", "Bruno", None, "joined".into());
        let two = content_size(&cfg, &[n.clone(), person.clone()]);
        assert_eq!(one.x, two.x);
        assert!(two.y > one.y + 40.0, "one more card and the gap");
        // A notification has room for two lines of text; a call's notice is one line.
        assert!(content_size(&cfg, &[n]).y > content_size(&cfg, &[person]).y);
        assert_eq!(content_size(&cfg, &[]).y, 2.0 * OUTSET);
    }

    #[test]
    fn drawing_never_fails_whatever_the_size() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx, "en");
        let toasts: Vec<(Toast, f32)> = (0..3).map(|i| (sample(i), 0.5)).collect();
        for (w, h) in [(0.0, 0.0), (10.0, 300.0), (60.0, 20.0), (306.0, 200.0)] {
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    paint(ui, Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h)), &OverlayConfig::default(), &toasts);
                });
            });
        }
    }
}
