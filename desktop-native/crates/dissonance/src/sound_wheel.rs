//! The sound wheel: the soundboard without opening the app.
//!
//! During a call, holding the wheel's key shows the soundboard's sounds in a ring over
//! whatever is in front (a game). Moving the mouse towards one picks it, letting the key
//! go plays it to the call; letting go in the middle plays nothing. The number keys play
//! the sound in that place at once.
//!
//! The ring is one more window of the overlay (`game_overlay.rs`): click-through and never
//! focused, so the game keeps the keyboard and the mouse. That is also its limit: the game
//! still gets the mouse's movement (the camera turns while a sound is picked). The mouse
//! itself may be captured and hidden by the game, so the wheel doesn't use the pointer's
//! position: it adds up the mouse's raw movement since the key went down ([`Pointer`]).
//!
//! This file is what doesn't depend on the system: which sounds go on the wheel, how the
//! movement picks one, and the drawing. The window and the mouse are in `game_overlay::win`.

use dissonance_core::config::{OverlaySize, WheelConfig, WheelFill};
use dissonance_core::models::Sound;
use egui::{Align2, Color32, FontId, Pos2, Rect, Stroke, Ui, Vec2};

use crate::i18n::{t, tf};
use crate::{theme, widgets};

/// The window's title: how the overlay's thread finds it.
pub const TITLE: &str = "Dissonance sound wheel";

/// One place on the wheel.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Slot {
    pub sound_id: String,
    pub name: String,
    pub emoji: Option<String>,
}

impl Slot {
    fn of(s: &Sound) -> Self {
        Self { sound_id: s.id.clone(), name: s.name.clone(), emoji: s.emoji.clone().filter(|e| !e.trim().is_empty()) }
    }
}

/// The sounds on the wheel of `server_id`, first place first: the pinned ones in their
/// order (those that still exist), then the rest chosen by `cfg.fill`, up to `cfg.slots`.
///
/// The ranking only decides *which* of the rest are on the wheel; they sit by name. A
/// sound's place is what the hand learns, and a ranking that also ordered them would move
/// sounds around with every play (the server's own list is no better: it comes sorted
/// by plays).
pub fn slots(sounds: &[Sound], cfg: &WheelConfig, server_id: &str) -> Vec<Slot> {
    let max = (cfg.slots as usize).clamp(1, WheelConfig::MAX_SLOTS);
    let pins = cfg.pins(server_id);
    let mut out: Vec<Slot> = pins.iter().filter_map(|id| sounds.iter().find(|s| &s.id == id)).map(Slot::of).take(max).collect();
    let by_name = |a: &&Sound, b: &&Sound| (a.name.to_lowercase(), &a.id).cmp(&(b.name.to_lowercase(), &b.id));
    let mut rest: Vec<&Sound> = sounds.iter().filter(|s| !pins.contains(&s.id)).collect();
    // By name first, and the sorts below are stable: sounds that tie in the ranking are
    // taken by name, whatever order the list came in.
    rest.sort_by(by_name);
    match cfg.fill {
        WheelFill::Mine => rest.sort_by(|a, b| (b.my_plays, b.plays).cmp(&(a.my_plays, a.plays))),
        WheelFill::Popular => rest.sort_by(|a, b| b.plays.cmp(&a.plays)),
        WheelFill::Recent => rest.sort_by(|a, b| (b.my_last_played_at.as_deref(), b.plays).cmp(&(a.my_last_played_at.as_deref(), a.plays))),
        WheelFill::Pinned => rest.clear(),
    }
    rest.truncate(max - out.len());
    rest.sort_by(by_name);
    out.extend(rest.into_iter().map(Slot::of));
    out
}

/// Where the mouse went since the wheel opened, in the mouse's own counts.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pointer {
    x: f32,
    y: f32,
}

impl Pointer {
    /// Closer to the middle than this, nothing is picked (letting go cancels).
    pub const DEAD: f32 = 60.0;
    /// The furthest it goes: past it, moving on changes only the direction, so coming
    /// back to another sound never takes more than twice this.
    pub const REACH: f32 = 220.0;

    /// The mouse moved by (`dx`, `dy`), right and down positive.
    #[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))] // only the overlay's thread follows the mouse
    pub fn push(&mut self, dx: f32, dy: f32) {
        self.x += dx;
        self.y += dy;
        let len = self.x.hypot(self.y);
        if len > Self::REACH {
            self.x *= Self::REACH / len;
            self.y *= Self::REACH / len;
        }
    }

    /// Back to the middle.
    #[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Pointing at the middle of place `slot` of `n`, as far as it goes.
    pub fn at_slot(slot: usize, n: usize) -> Self {
        let a = angle_of(slot, n);
        Self { x: a.sin() * Self::REACH, y: -a.cos() * Self::REACH }
    }

    /// Which of `n` places it points at (the first is at the top, then clockwise), or
    /// none while it is still near the middle.
    pub fn selected(&self, n: usize) -> Option<usize> {
        if n == 0 || self.x.hypot(self.y) < Self::DEAD {
            return None;
        }
        // From the top, clockwise: 0 at (0, -1), a quarter turn at (1, 0).
        let angle = self.x.atan2(-self.y).rem_euclid(std::f32::consts::TAU);
        let step = std::f32::consts::TAU / n as f32;
        Some(((angle / step).round() as usize) % n)
    }

    /// Where it is between the middle (0, 0) and its reach (length 1).
    pub fn unit(&self) -> (f32, f32) {
        (self.x / Self::REACH, self.y / Self::REACH)
    }
}

/// The angle of place `slot` of `n`, from the top, clockwise.
fn angle_of(slot: usize, n: usize) -> f32 {
    std::f32::consts::TAU * slot as f32 / n.max(1) as f32
}

/// What the wheel shows now.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    pub slots: Vec<Slot>,
    pub selected: Option<usize>,
    /// [`Pointer::unit`].
    pub pointer: (f32, f32),
    /// The places show their number (the number keys play them).
    pub numbers: bool,
}

/// The smallest ring that is drawn at all.
const MIN_RADIUS: f32 = 60.0;

/// The wheel's side, in points.
pub fn side(size: OverlaySize) -> f32 {
    match size {
        OverlaySize::Small => 320.0,
        OverlaySize::Medium => 380.0,
        OverlaySize::Large => 460.0,
    }
}

/// A piece of a ring around `c`, between two radii and two angles (from the top,
/// clockwise): a filled mesh, and its outline as a thin line of the same color, which is
/// what smooths the edge (a mesh alone is drawn with hard pixels).
fn ring_piece(c: Pos2, inner: f32, outer: f32, from: f32, to: f32, color: Color32) -> Vec<egui::Shape> {
    // About one piece every 5 px of the outer edge.
    let pieces = (((to - from).abs() * outer / 5.0).ceil() as usize).clamp(4, 160);
    let mut mesh = egui::Mesh::default();
    let (mut inside, mut outside) = (Vec::with_capacity(pieces + 1), Vec::with_capacity(pieces + 1));
    for k in 0..=pieces {
        let (sin, cos) = (from + (to - from) * k as f32 / pieces as f32).sin_cos();
        let (a, b) = (Pos2::new(c.x + sin * inner, c.y - cos * inner), Pos2::new(c.x + sin * outer, c.y - cos * outer));
        mesh.colored_vertex(a, color);
        mesh.colored_vertex(b, color);
        if k > 0 {
            let i = k as u32 * 2;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i + 1, i);
        }
        inside.push(a);
        outside.push(b);
    }
    outside.extend(inside.into_iter().rev());
    vec![egui::Shape::mesh(mesh), egui::Shape::closed_line(outside, Stroke::new(1.0_f32, color))]
}

/// Made-up sounds to look at: the settings' preview and the demo.
pub fn sample(cfg: &WheelConfig) -> Vec<Slot> {
    const EMOJI: [&str; WheelConfig::MAX_SLOTS] = ["🎺", "😂", "👏", "🥁", "🔔", "💥", "🎉", "🐔"];
    let n = (cfg.slots as usize).clamp(1, WheelConfig::MAX_SLOTS);
    (0..n).map(|i| Slot { sound_id: format!("sample-{i}"), name: tf("overlay.wheel.sample", &[("n", &(i + 1).to_string())]), emoji: Some(EMOJI[i].to_string()) }).collect()
}

/// Draws the wheel in the square `area`: a ring of places (the picked one in the accent
/// color), each with its emoji and name, and in the middle what letting go will do.
pub fn paint(ui: &mut Ui, area: Rect, scene: &Scene, opacity: f32) {
    let p = theme::pal();
    let n = scene.slots.len();
    let c = area.center();
    let outer = area.width().min(area.height()) / 2.0 - 4.0;
    let thick = outer * 0.47;
    let (mid, inner) = (outer - thick / 2.0, outer - thick);
    let at = |angle: f32, r: f32| Pos2::new(c.x + angle.sin() * r, c.y - angle.cos() * r);
    // Too small to hold anything (a window still being made): nothing is drawn.
    if outer < MIN_RADIUS {
        return;
    }
    ui.scope(|ui| {
        ui.set_opacity(opacity.clamp(0.3, 1.0));
        let painter = ui.painter();
        // The middle: what happens on letting go.
        painter.circle_filled(c, inner - 8.0, p.rail_bg.gamma_multiply(0.94));
        if n == 0 {
            // Nothing to pick: a whole, quiet ring and the reason.
            painter.extend(ring_piece(c, inner, outer, 0.0, std::f32::consts::TAU, p.rail_bg.gamma_multiply(0.6)));
            let g = widgets::elided(ui, t("overlay.wheel.empty"), FontId::proportional(13.0), p.text_muted, (inner - 16.0) * 2.0);
            ui.painter().galley(c - g.size() / 2.0, g, p.text_muted);
            return;
        }
        let step = std::f32::consts::TAU / n as f32;
        // The gap between places, as an angle at the ring's middle.
        let gap = if n > 1 { 3.0 / mid } else { 0.0 };
        for (i, slot) in scene.slots.iter().enumerate() {
            let on = scene.selected == Some(i);
            let a = angle_of(i, n);
            let fill = if on { p.accent } else { p.rail_bg.gamma_multiply(0.9) };
            ui.painter().extend(ring_piece(c, inner, outer, a - step / 2.0 + gap, a + step / 2.0 - gap, fill));
            let fg = if on { p.accent_text } else { p.text_normal };
            // Emoji over name, around the ring's middle.
            let spot = at(a, mid);
            let emoji_c = spot - Vec2::new(0.0, 9.0);
            match slot.emoji.as_deref().map(str::trim).filter(|e| crate::emoji::image_for(e).is_some()) {
                Some(e) => crate::views::emoji_picker::paint(ui, Rect::from_center_size(emoji_c, Vec2::splat(26.0)), e),
                None => crate::views::soundboard::paint_icon(ui, emoji_c, 22.0, if on { fg } else { p.text_muted }, false, ui.id().with(("wheel_icon", i))),
            }
            // As wide as the place is at its middle, less a margin.
            let room = if n > 1 { (2.0 * mid * (step / 2.0).sin() - 18.0).min(thick + 30.0).max(40.0) } else { thick + 30.0 };
            let name = widgets::elided(ui, &slot.name, theme::strong_font(11.0), fg, room);
            ui.painter().galley(Pos2::new(spot.x - name.size().x / 2.0, spot.y + 8.0), name, fg);
            if scene.numbers {
                // On the edge of the middle, like a clock's: inside the ring there is no
                // room left beside a long name.
                let color = if on { p.accent } else { p.text_faint };
                ui.painter().text(at(a, inner - 19.0), Align2::CENTER_CENTER, (i + 1).to_string(), theme::strong_font(10.0), color);
            }
        }
        // Where the mouse is, since the pointer itself may be hidden by the game.
        let (ux, uy) = scene.pointer;
        let reach = inner - 20.0;
        ui.painter().circle_filled(c + Vec2::new(ux, uy) * reach, 4.0, if scene.selected.is_some() { p.accent } else { p.text_faint });
        let (title, title_color, hint) = match scene.selected.and_then(|i| scene.slots.get(i)) {
            Some(slot) => (slot.name.as_str(), p.text, t("overlay.wheel.release")),
            None => (t("sound.title"), p.text_muted, t("overlay.wheel.pick")),
        };
        let width = (inner - 34.0) * 2.0;
        let title = widgets::elided(ui, title, theme::strong_font(14.0), title_color, width);
        let hint = widgets::elided(ui, hint, FontId::proportional(11.0), p.text_faint, width);
        ui.painter().galley(Pos2::new(c.x - title.size().x / 2.0, c.y - title.size().y - 1.0), title, title_color);
        ui.painter().galley(Pos2::new(c.x - hint.size().x / 2.0, c.y + 3.0), hint, p.text_faint);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(id: &str, plays: u64, my_plays: u64, last: Option<&str>) -> Sound {
        Sound {
            id: id.into(),
            name: id.to_uppercase(),
            emoji: None,
            url: format!("/uploads/{id}.ogg"),
            volume: 1.0,
            uploaded_by_id: None,
            plays,
            my_plays,
            my_last_played_at: last.map(str::to_string),
        }
    }

    fn ids(slots: &[Slot]) -> Vec<&str> {
        slots.iter().map(|s| s.sound_id.as_str()).collect()
    }

    fn board() -> Vec<Sound> {
        vec![
            sound("a", 5, 0, None),
            sound("b", 9, 2, Some("2026-11-20T10:00:00Z")),
            sound("c", 1, 7, Some("2026-11-22T10:00:00Z")),
            sound("d", 0, 0, None),
            sound("e", 3, 2, Some("2026-11-23T10:00:00Z")),
        ]
    }

    #[test]
    fn the_ranking_chooses_the_sounds_and_their_names_order_them() {
        // Two places: the two I play most are c (7) and b (2, more plays by everyone
        // than e's 2), sitting by name.
        let cfg = WheelConfig { slots: 2, ..Default::default() };
        assert_eq!(ids(&slots(&board(), &cfg, "s")), ["b", "c"]);
        let popular = WheelConfig { fill: WheelFill::Popular, ..cfg.clone() };
        assert_eq!(ids(&slots(&board(), &popular, "s")), ["a", "b"]);
        let recent = WheelConfig { fill: WheelFill::Recent, ..cfg.clone() };
        assert_eq!(ids(&slots(&board(), &recent, "s")), ["c", "e"]);
        // Four places hold a, b, c and e whichever of them I play more: a play that
        // changes the ranking among them moves nothing.
        let four = WheelConfig { slots: 4, ..Default::default() };
        assert_eq!(ids(&slots(&board(), &four, "s")), ["a", "b", "c", "e"]);
        let mut later = board();
        later[4].my_plays = 50;
        later[0].my_plays = 9;
        assert_eq!(ids(&slots(&later, &four, "s")), ["a", "b", "c", "e"]);
        // Nor does the order the server sends the list in (it sorts by plays).
        later.reverse();
        assert_eq!(ids(&slots(&later, &four, "s")), ["a", "b", "c", "e"]);
        assert_eq!(ids(&slots(&later, &cfg, "s")), ["a", "e"], "now a (9) and e (50) are the two I play most");
        // Nothing played yet anywhere: by name.
        let fresh = vec![sound("y", 0, 0, None), sound("x", 0, 0, None), sound("z", 0, 0, None)];
        assert_eq!(ids(&slots(&fresh, &cfg, "s")), ["x", "y"]);
        assert!(slots(&[], &cfg, "s").is_empty());
    }

    #[test]
    fn pinned_sounds_come_first_in_their_order_and_only_on_their_server() {
        let mut cfg = WheelConfig { slots: 4, ..Default::default() };
        cfg.toggle_pin("s", "d");
        cfg.toggle_pin("s", "gone");
        cfg.toggle_pin("s", "a");
        // "gone" was removed from the soundboard; the two places left go to the two I
        // play most of the others (c and b), without repeats.
        assert_eq!(ids(&slots(&board(), &cfg, "s")), ["d", "a", "b", "c"]);
        assert_eq!(ids(&slots(&board(), &cfg, "other")), ["a", "b", "c", "e"]);
        let only = WheelConfig { fill: WheelFill::Pinned, ..cfg.clone() };
        assert_eq!(ids(&slots(&board(), &only, "s")), ["d", "a"]);
        assert!(slots(&board(), &only, "other").is_empty());
        // More pinned than places: the first ones.
        let mut many = WheelConfig { slots: 4, ..Default::default() };
        for id in ["a", "b", "c", "d", "e"] {
            many.toggle_pin("s", id);
        }
        assert_eq!(ids(&slots(&board(), &many, "s")), ["a", "b", "c", "d"]);
    }

    #[test]
    fn the_mouse_picks_by_direction_and_nothing_near_the_middle() {
        let mut p = Pointer::default();
        assert_eq!(p.selected(8), None);
        p.push(0.0, -30.0);
        assert_eq!(p.selected(8), None, "still in the middle");
        p.push(0.0, -60.0);
        assert_eq!(p.selected(8), Some(0), "up is the first place");
        let dir = |dx: f32, dy: f32, n: usize| {
            let mut p = Pointer::default();
            p.push(dx, dy);
            p.selected(n)
        };
        // Clockwise from the top, with the screen's y going down.
        assert_eq!(dir(100.0, 0.0, 4), Some(1), "right");
        assert_eq!(dir(0.0, 100.0, 4), Some(2), "down");
        assert_eq!(dir(-100.0, 0.0, 4), Some(3), "left");
        assert_eq!(dir(100.0, -100.0, 8), Some(1), "up and right, of eight");
        assert_eq!(dir(-100.0, -100.0, 8), Some(7));
        // Just left of straight up still belongs to the first place.
        assert_eq!(dir(-10.0, -100.0, 8), Some(0));
        assert_eq!(dir(100.0, 0.0, 0), None, "an empty wheel picks nothing");
        assert_eq!(dir(100.0, 0.0, 1), Some(0));
    }

    #[test]
    fn the_mouse_stops_at_its_reach_so_coming_back_is_short() {
        let mut p = Pointer::default();
        p.push(5000.0, 0.0);
        assert!((p.unit().0 - 1.0).abs() < 1e-4 && p.unit().1 == 0.0);
        assert_eq!(p.selected(4), Some(1));
        // Twice the reach the other way is the opposite place, however far it had gone.
        p.push(-2.0 * Pointer::REACH, 0.0);
        assert_eq!(p.selected(4), Some(3));
        p.reset();
        assert_eq!(p.selected(4), None);
        // Each place's own middle picks that place.
        for n in [4, 6, 8] {
            for i in 0..n {
                assert_eq!(Pointer::at_slot(i, n).selected(n), Some(i), "{i} of {n}");
            }
        }
    }

    #[test]
    fn drawing_never_fails_whatever_the_size_or_the_number_of_sounds() {
        // A window being made, or shrunk by the system, can be a sliver: once that
        // panicked inside a clamp.
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx, "en");
        for side in [0.0, 1.0, 28.0, 120.0, 380.0] {
            for n in 0..=WheelConfig::MAX_SLOTS {
                let slots: Vec<Slot> = (0..n).map(|i| Slot { sound_id: i.to_string(), name: "a rather long sound name".into(), emoji: None }).collect();
                let pointer = Pointer::at_slot(0, n.max(1));
                let scene = Scene { selected: pointer.selected(n), pointer: pointer.unit(), slots, numbers: true };
                let _ = ctx.run(Default::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        paint(ui, Rect::from_min_size(Pos2::ZERO, Vec2::splat(side)), &scene, 0.9);
                    });
                });
            }
        }
    }

    #[test]
    fn a_sound_without_an_emoji_has_none_and_the_sizes_grow() {
        let mut s = sound("a", 0, 0, None);
        s.emoji = Some("  ".into());
        assert_eq!(Slot::of(&s).emoji, None);
        s.emoji = Some("🎺".into());
        assert_eq!(Slot::of(&s).emoji.as_deref(), Some("🎺"));
        assert!(side(OverlaySize::Small) < side(OverlaySize::Medium) && side(OverlaySize::Medium) < side(OverlaySize::Large));
    }
}
