//! A card in the bottom left corner of the screen: the alarm clock ringing.
//!
//! One more window of the overlay (`game_overlay.rs`), click-through, over any program but the
//! app's own windows (the alarm has its own there) and those a rule keeps the overlay off. It exists only while there is a card to show.

#![cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))] // only the overlay's thread shows it

use dissonance_core::config::OverlayConfig;
use egui::{Align2, FontId, Rect, Stroke, StrokeKind, Ui, Vec2};

use crate::{theme, widgets};

/// The window's title: how the overlay's thread finds it.
pub const TITLE: &str = "Dissonance overlay card";
/// Where it sits ([`OverlayConfig::spot`]): the bottom left corner.
pub const SPOT: (f32, f32) = (0.0, 1.0);
const SIZE: Vec2 = Vec2::new(320.0, 72.0);
const OUTSET: f32 = 3.0;

/// What the card says.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    /// A Lucide glyph.
    pub icon: &'static str,
    pub title: String,
    pub text: String,
}

/// How big the window has to be, in points.
pub fn size() -> Vec2 {
    SIZE + Vec2::splat(2.0 * OUTSET)
}

pub fn paint(ui: &mut Ui, area: Rect, cfg: &OverlayConfig, card: &Card) {
    let p = theme::pal();
    ui.set_opacity(cfg.opacity);
    let r = Rect::from_min_size(area.min + Vec2::splat(OUTSET), SIZE);
    ui.painter().rect_filled(r, theme::cr(14), p.rail_bg.gamma_multiply(0.97));
    ui.painter().rect_stroke(r, theme::cr(14), Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
    let tile = Rect::from_center_size(egui::pos2(r.left() + 34.0, r.center().y), Vec2::splat(40.0));
    ui.painter().rect_filled(tile, theme::cr(12), p.accent.gamma_multiply(0.2));
    ui.painter().text(tile.center(), Align2::CENTER_CENTER, card.icon, FontId::proportional(20.0), p.accent);
    let x = tile.right() + 12.0;
    let room = r.right() - 14.0 - x;
    let title = widgets::elided(ui, &card.title, theme::strong_font(14.0), p.text, room);
    // Two lines at most.
    let mut job = egui::text::LayoutJob::simple(card.text.clone(), FontId::proportional(12.0), p.text_muted, room);
    job.wrap.max_rows = 2;
    let text = ui.painter().layout_job(job);
    let top = r.center().y - (title.size().y + 2.0 + text.size().y) / 2.0;
    let under = top + title.size().y + 2.0;
    ui.painter().galley(egui::pos2(x, top), title, p.text);
    ui.painter().galley(egui::pos2(x, under), text, p.text_muted);
}
