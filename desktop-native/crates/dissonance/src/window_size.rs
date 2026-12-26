//! The main window's size while minimized and across runs.
//!
//! On Windows a minimized window is 0 × 0. eframe saves the window's size
//! every 30 s and on exit (`window.ron`): saved while minimized (the app quit
//! from the tray, an update restarting it), the next run opened as a tiny
//! window. And egui fits side panels to the window every frame, so the
//! channel column shrank to nothing and came back at its narrowest.

use eframe::egui;

/// eframe's key for the window's place and size in its storage.
const WINDOW_KEY: &str = "window";

/// The window's size when nothing usable was saved (as in `main.rs`).
const DEFAULT_SIZE: egui::Vec2 = egui::vec2(1280.0, 800.0);

/// Below this (points) it is not a window someone uses: the smallest is
/// 900 × 600, a zoomed-in app a bit less in points.
const USABLE: egui::Vec2 = egui::vec2(400.0, 300.0);

/// True while the window is shown at a usable size (not minimized, not 0 × 0).
pub fn usable(ctx: &egui::Context) -> bool {
    let screen = ctx.screen_rect().size();
    ctx.input(|i| {
        let v = i.viewport();
        v.minimized != Some(true) && v.inner_rect.is_none_or(|r| r.width() >= USABLE.x && r.height() >= USABLE.y)
    }) && screen.x >= USABLE.x
        && screen.y >= USABLE.y
}

/// Whether eframe's saved window (`WindowSettings` in RON) is one to open
/// again: not minimized (Windows puts a minimized window at -32000, 160 × 28)
/// and not tiny.
fn saved_usable(saved: &str) -> bool {
    let number = |key: &str, from: usize| -> Option<f32> {
        let at = saved[from..].find(key)? + from + key.len();
        let end = saved[at..].find([',', ')'])? + at;
        saved[at..end].trim().parse().ok()
    };
    let Some(size) = saved.find("inner_size_points:Some(") else { return false };
    let (Some(w), Some(h)) = (number("x:", size), number("y:", size)) else { return false };
    w >= USABLE.x && h >= USABLE.y && !saved.contains("-32000")
}

#[derive(Default)]
pub struct WindowGuard {
    /// What eframe saved the last time the window was usable.
    good: Option<String>,
    /// The last usable size seen in a frame, and whether it was maximized:
    /// what is saved when eframe never saved a usable one this run.
    seen: Option<(egui::Vec2, bool)>,
    /// The size it opened with was checked.
    checked: bool,
}

impl WindowGuard {
    /// Starts from what the last run saved, if it was usable.
    pub fn new(storage: Option<&dyn eframe::Storage>) -> Self {
        Self { good: storage.and_then(|s| s.get_string(WINDOW_KEY)).filter(|s| saved_usable(s)), ..Self::default() }
    }

    /// Every frame. Once the window shows, a tiny one (saved minimized by an
    /// older version) gets the default size, in the middle of its screen.
    pub fn frame(&mut self, ctx: &egui::Context) {
        if usable(ctx) {
            if let Some(inner) = ctx.input(|i| i.viewport().inner_rect) {
                self.seen = Some((inner.size(), ctx.input(|i| i.viewport().maximized == Some(true))));
            }
        }
        if self.checked {
            return;
        }
        let (minimized, inner, monitor) = ctx.input(|i| {
            let v = i.viewport();
            (v.minimized == Some(true), v.inner_rect, v.monitor_size)
        });
        let Some(inner) = inner.filter(|_| !minimized) else { return };
        self.checked = true;
        if inner.width() >= USABLE.x && inner.height() >= USABLE.y {
            return;
        }
        tracing::info!("window opened at {:?}: back to the default size", inner.size());
        let size = monitor.map_or(DEFAULT_SIZE, |m| DEFAULT_SIZE.min(m));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        if let Some(m) = monitor {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(((m - size) / 2.0).to_pos2()));
        }
    }

    /// After eframe wrote the window's size (`App::save` runs right after,
    /// also while minimized, when no frame runs): a minimized one is replaced
    /// by the last usable one.
    pub fn save(&mut self, storage: &mut dyn eframe::Storage) {
        match storage.get_string(WINDOW_KEY) {
            Some(now) if saved_usable(&now) => self.good = Some(now),
            _ => {
                // Without a place, the system puts the window where it likes.
                let seen = self.seen.map(|(size, maximized)| {
                    format!("(fullscreen:false,maximized:{maximized},inner_size_points:Some((x:{:.1},y:{:.1})))", size.x, size.y)
                });
                if let Some(good) = self.good.clone().or(seen) {
                    storage.set_string(WINDOW_KEY, good);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::saved_usable;

    #[test]
    fn a_minimized_window_is_not_kept() {
        let minimized = "(inner_position_pixels:Some((x:-32000.0,y:-32000.0)),outer_position_pixels:Some((x:-32000.0,y:-32000.0)),fullscreen:false,maximized:false,inner_size_points:Some((x:160.0,y:28.0)))";
        assert!(!saved_usable(minimized));
        let tiny = "(inner_position_pixels:Some((x:10.0,y:10.0)),fullscreen:false,maximized:false,inner_size_points:Some((x:160.0,y:64.0)))";
        assert!(!saved_usable(tiny));
        let normal = "(inner_position_pixels:Some((x:328.0,y:157.0)),outer_position_pixels:Some((x:320.0,y:126.0)),fullscreen:false,maximized:true,inner_size_points:Some((x:1280.0,y:800.0)))";
        assert!(saved_usable(normal));
        assert!(!saved_usable("()"));
    }
}
