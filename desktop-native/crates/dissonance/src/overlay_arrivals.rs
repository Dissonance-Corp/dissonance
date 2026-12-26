//! Who comes into the call, over the screen: "Bruno joined" in its top left corner, for a
//! few seconds.
//!
//! One more window of the overlay (`game_overlay.rs`), click-through like the call's. It
//! doesn't need the notices (`overlay_toasts.rs`) nor a game: it shows over any program
//! while in a call, but the app's own windows and where a rule leaves the notices out.
//! Settings > Voice turns it off.

#![cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))] // only the overlay's thread shows it

use std::time::Duration;

use dissonance_core::config::{OverlayConfig, OverlaySize};
use egui::{Rect, Stroke, StrokeKind, Ui, Vec2};

use crate::i18n::tf;
use crate::overlay_toasts::Toast;
use crate::{theme, widgets};

/// The window's title: how the overlay's thread finds it.
pub const TITLE: &str = "Dissonance overlay arrivals";
/// How long each stays.
pub const LIFE: Duration = Duration::from_millis(3500);
/// Where it sits ([`OverlayConfig::spot`]): the top left corner.
pub const SPOT: (f32, f32) = (0.0, 0.0);

const WIDTH: f32 = 320.0;
const PAD: f32 = 14.0;
const GAP: f32 = 6.0;
const OUTSET: f32 = 3.0;

/// A pill's height and its text's size, in points.
fn metrics(size: OverlaySize) -> (f32, f32) {
    match size {
        OverlaySize::Small => (28.0, 12.0),
        OverlaySize::Medium => (32.0, 13.0),
        OverlaySize::Large => (40.0, 15.0),
    }
}

/// How big the window has to be for `n` people, in points.
pub fn content_size(cfg: &OverlayConfig, n: usize) -> Vec2 {
    let gaps = n.saturating_sub(1) as f32 * GAP;
    Vec2::new(WIDTH + 2.0 * OUTSET, n as f32 * metrics(cfg.size).0 + gaps + 2.0 * OUTSET)
}

/// Draws who came in, oldest at the top, each as solid as told.
pub fn paint(ui: &mut Ui, area: Rect, cfg: &OverlayConfig, people: &[(Toast, f32)]) {
    let p = theme::pal();
    let (h, font) = metrics(cfg.size);
    let mut at = area.min + Vec2::splat(OUTSET);
    for (person, solid) in people {
        ui.scope(|ui| {
            ui.set_opacity((cfg.opacity * solid).clamp(0.0, 1.0));
            let text = tf("voiceToast.arrived", &[("name", &person.title)]);
            let text = widgets::elided(ui, &text, theme::strong_font(font), p.text, WIDTH - 2.0 * PAD);
            let pill = Rect::from_min_size(at, Vec2::new(text.size().x + 2.0 * PAD, h));
            ui.painter().rect_filled(pill, theme::cr(255), p.rail_bg.gamma_multiply(0.96));
            ui.painter().rect_stroke(pill, theme::cr(255), Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
            ui.painter().galley(egui::pos2(pill.left() + PAD, pill.center().y - text.size().y / 2.0), text, p.text);
        });
        at.y += h + GAP;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_grows_with_the_people() {
        let cfg = OverlayConfig::default();
        let (one, two) = (content_size(&cfg, 1), content_size(&cfg, 2));
        assert_eq!(one.x, two.x);
        assert_eq!(two.y - one.y, metrics(cfg.size).0 + GAP);
    }
}
