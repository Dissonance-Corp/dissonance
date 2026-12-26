//! Our own title bar on Windows (the Electron app's `DesktopTitleBar.tsx`):
//! the Dissonance colour with macOS-style red, yellow and green buttons at the
//! left and the name in the middle. macOS and Linux keep the native bar.
//!
//! The window is created without decorations (`main.rs`). The bar reserves
//! its height with a top panel and draws itself in a layer above dialogs, so
//! a dialog's backdrop stops below it and the window can still be moved, as
//! in the web app. Windows gives undecorated windows no resize borders, so
//! the window edges are handled here too.
//!
//! `DISSONANCE_TITLEBAR=custom` turns it on anywhere (to review it on Linux).

use crate::widgets::Tip as _;
use crate::theme;
use egui::{
    Align2, Color32, Context, CursorIcon, Id, Order, Pos2, Rect, ResizeDirection, Sense, Stroke, Vec2,
    ViewportCommand,
};

/// Height of the bar (the web's `TITLE_BAR_HEIGHT`).
pub const HEIGHT: f32 = 32.0;
/// Grab zone along the window edges for resizing.
const EDGE: f32 = 5.0;

/// Whether the app draws its own bar (and so opens without decorations).
pub fn enabled() -> bool {
    cfg!(target_os = "windows") || std::env::var("DISSONANCE_TITLEBAR").is_ok_and(|v| v == "custom")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Close,
    Minimize,
    ToggleMaximize,
}

/// (action, label, colour) left to right, as in the web app.
const BUTTONS: [(Action, &str, Color32); 3] = [
    (Action::Close, "Close", Color32::from_rgb(0xff, 0x5f, 0x57)),
    (Action::Minimize, "Minimize", Color32::from_rgb(0xfe, 0xbc, 0x2e)),
    (Action::ToggleMaximize, "Maximize", Color32::from_rgb(0x28, 0xc8, 0x40)),
];

/// Call first thing every frame, before any other panel.
pub fn show(ctx: &Context) {
    if !enabled() {
        return;
    }
    let (maximized, fullscreen, focused) =
        ctx.input(|i| (i.viewport().maximized == Some(true), i.viewport().fullscreen == Some(true), i.viewport().focused != Some(false)));
    if fullscreen {
        return;
    }
    if !maximized {
        resize_edges(ctx);
    }
    // Reserves the space: every panel added after this starts below the bar.
    egui::TopBottomPanel::top("titlebar_space")
        .exact_height(HEIGHT)
        .frame(egui::Frame::NONE)
        .show_separator_line(false)
        .show(ctx, |_| {});

    let p = theme::pal();
    let screen = ctx.screen_rect();
    let bar = Rect::from_min_size(screen.min, Vec2::new(screen.width(), HEIGHT));
    egui::Area::new(Id::new("titlebar"))
        .order(Order::Tooltip)
        .fixed_pos(bar.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_rect(bar, Sense::click_and_drag());
            let painter = ui.painter();
            painter.rect_filled(bar, crate::theme::cr(0), p.panel_bg);
            painter.hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0_f32, p.border_subtle));
            painter.text(bar.center(), Align2::CENTER_CENTER, "Dissonance", theme::strong_font(12.0), p.text_muted);

            // Buttons: 13 px dots, 8 px apart, 14 px in from the left.
            let group = Rect::from_min_size(Pos2::new(bar.left() + 14.0 - 4.0, bar.top()), Vec2::new(3.0 * 13.0 + 2.0 * 8.0 + 8.0, HEIGHT));
            let group_hovered = ui.rect_contains_pointer(group);
            let mut clicked = None;
            for (i, (action, label, color)) in BUTTONS.iter().enumerate() {
                let center = Pos2::new(bar.left() + 14.0 + 6.5 + i as f32 * 21.0, bar.center().y);
                let hit = Rect::from_center_size(center, Vec2::splat(18.0));
                let label = if *action == Action::ToggleMaximize && maximized { "Restore" } else { label };
                let tip = crate::i18n::t(match label {
                    "Close" => "common.close",
                    "Minimize" => "window.minimize",
                    "Restore" => "window.restore",
                    _ => "window.maximize",
                });
                let b = ui.interact(hit, Id::new(("titlebar_button", i)), Sense::click()).tip(tip);
                // Grey dots in an unfocused window, coloured again on hover (web CSS).
                let fill = if focused || group_hovered { *color } else { p.hover_bg };
                ui.painter().circle_filled(center, 6.5, fill);
                if group_hovered {
                    glyph(ui.painter(), center, *action);
                }
                if b.clicked() {
                    clicked = Some(*action);
                }
            }

            match clicked {
                Some(Action::Close) => ctx.send_viewport_cmd(ViewportCommand::Close),
                Some(Action::Minimize) => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                Some(Action::ToggleMaximize) => ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized)),
                None => {
                    if resp.double_clicked() && !group_hovered {
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                    } else if resp.drag_started_by(egui::PointerButton::Primary) && !group_hovered {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                }
            }
        });
}

/// The ×, − and □ shown inside the dots on hover (the web's 12×12 SVG paths).
fn glyph(painter: &egui::Painter, c: Pos2, action: Action) {
    let ink = Stroke::new(1.2_f32, Color32::from_black_alpha(153));
    // The web draws in a 12 px box, shown at 9 px: scale its coordinates.
    let at = |x: f32, y: f32| Pos2::new(c.x + (x - 6.0) * 0.75, c.y + (y - 6.0) * 0.75);
    match action {
        Action::Close => {
            painter.line_segment([at(3.2, 3.2), at(8.8, 8.8)], ink);
            painter.line_segment([at(8.8, 3.2), at(3.2, 8.8)], ink);
        }
        Action::Minimize => {
            painter.line_segment([at(2.8, 6.0), at(9.2, 6.0)], ink);
        }
        Action::ToggleMaximize => {
            painter.rect_stroke(Rect::from_two_pos(at(3.0, 3.0), at(9.0, 9.0)), 0.0, ink, egui::StrokeKind::Middle);
        }
    }
}

/// Resize from the window edges (undecorated windows have none on Windows).
fn resize_edges(ctx: &Context) {
    let screen = ctx.screen_rect();
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let (l, r) = (pos.x - screen.left() <= EDGE, screen.right() - pos.x <= EDGE);
    let (t, b) = (pos.y - screen.top() <= EDGE, screen.bottom() - pos.y <= EDGE);
    let dir = match (l, r, t, b) {
        (true, _, true, _) => ResizeDirection::NorthWest,
        (_, true, true, _) => ResizeDirection::NorthEast,
        (true, _, _, true) => ResizeDirection::SouthWest,
        (_, true, _, true) => ResizeDirection::SouthEast,
        (true, ..) => ResizeDirection::West,
        (_, true, ..) => ResizeDirection::East,
        (_, _, true, _) => ResizeDirection::North,
        (_, _, _, true) => ResizeDirection::South,
        _ => return,
    };
    ctx.set_cursor_icon(match dir {
        ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
        ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
    });
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn buttons_are_close_minimize_maximize_left_to_right() {
        let order: Vec<&str> = super::BUTTONS.iter().map(|(_, l, _)| *l).collect();
        assert_eq!(order, ["Close", "Minimize", "Maximize"]);
    }
}
