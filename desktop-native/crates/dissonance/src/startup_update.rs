//! The update screen at launch (Windows, like Discord's): a small window with the animated logo
//! and a bar, shown before the app's window. It looks for a newer version; when there is one it
//! downloads it (or uses the copy the background updater already fetched), runs the installer
//! silently once this process is gone, and the installer starts the new version. No update, no
//! answer, or any error: the window closes and the app opens as usual.
//!
//! eframe can run more than one window in a row on one event loop (`run_and_return`), so this is
//! its own short `run_native` before the app's.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dissonance_core::update;
use eframe::egui::{
    self, epaint::Mesh, Align2, Color32, ColorImage, CornerRadius, FontId, Pos2, Rect, Shape, TextureHandle, TextureOptions, Vec2,
};

use crate::i18n::{t, tf};

/// How long the check may take before the app opens anyway (a slow or absent server).
const CHECK_TIMEOUT: Duration = Duration::from_secs(6);
/// The window stays at least this long, so a quick "nothing new" doesn't flash.
const MIN_SHOWN: Duration = Duration::from_millis(900);

#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    Checking,
    Downloading { percent: u8 },
    Installing { version: String },
    /// Open the app (up to date, or the update could not be had now).
    Done,
}

/// What `main` does after the window closed.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    OpenApp,
    /// The installer runs once this process exits: quit without opening the app.
    Quit,
}

/// Should the update screen run? Windows release builds only (the installer is a Windows one);
/// `DISSONANCE_SPLASH_DEMO` shows it anywhere, with made-up progress, to look at it.
pub fn wanted() -> bool {
    demo().is_some() || (cfg!(windows) && crate::build_info::CHANNEL != "dev")
}

/// `DISSONANCE_SPLASH_DEMO=checking|downloading|installing`.
fn demo() -> Option<String> {
    std::env::var("DISSONANCE_SPLASH_DEMO").ok().filter(|v| !v.is_empty())
}

pub fn run(base_url: String, rt: tokio::runtime::Handle) -> Outcome {
    let phase = Arc::new(Mutex::new(Phase::Checking));
    let quit = Arc::new(Mutex::new(false));

    match demo() {
        Some(kind) => {
            let state = phase.clone();
            rt.spawn(async move {
                let set = |p| *state.lock().unwrap() = p;
                match kind.as_str() {
                    "downloading" => loop {
                        for percent in (0..=100).step_by(2) {
                            set(Phase::Downloading { percent });
                            tokio::time::sleep(Duration::from_millis(60)).await;
                        }
                    },
                    "installing" => set(Phase::Installing { version: "0.9.5".into() }),
                    _ => {}
                }
            });
        }
        None => {
            let (state, quit) = (phase.clone(), quit.clone());
            rt.spawn(async move {
                let outcome = check_and_fetch(&base_url, &state).await;
                if let Some(installer) = outcome {
                    match crate::updater::run_installer_after_exit(&installer, true) {
                        Ok(()) => *quit.lock().unwrap() = true,
                        Err(e) => tracing::warn!("couldn't start the installer: {e}"),
                    }
                }
                // Installing: the window shows it for a moment, then closes and this process quits.
                if !*quit.lock().unwrap() {
                    *state.lock().unwrap() = Phase::Done;
                }
            });
        }
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([300.0, 340.0])
            .with_resizable(false)
            .with_decorations(false)
            .with_title("Dissonance")
            .with_app_id("dissonance")
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon-256.png")).expect("bundled icon")),
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    let language = crate::i18n::resolve(dissonance_core::config::Config::load().appearance.language.as_deref());
    let screenshot = demo().and(std::env::var_os("DISSONANCE_SCREENSHOT"));
    let window_phase = phase.clone();
    let window_quit = quit.clone();
    let result = eframe::run_native(
        "Dissonance",
        options,
        Box::new(move |cc| {
            crate::i18n::set_language(language);
            crate::theme::install_fonts(&cc.egui_ctx, language);
            let appearance = dissonance_core::config::Config::load().appearance;
            crate::theme::apply(&cc.egui_ctx, &crate::theme::ThemeLibrary::load(), &appearance);
            Ok(Box::new(Splash::new(&cc.egui_ctx, window_phase, window_quit, screenshot.map(Into::into))))
        }),
    );
    if let Err(e) = result {
        tracing::warn!("update screen failed: {e}");
    }
    if *quit.lock().unwrap() { Outcome::Quit } else { Outcome::OpenApp }
}

/// The newer version's installer, ready to run; `None` to open the app as it is.
async fn check_and_fetch(base: &str, phase: &Mutex<Phase>) -> Option<std::path::PathBuf> {
    let stable = crate::build_info::CHANNEL == "stable";
    let release = match tokio::time::timeout(CHECK_TIMEOUT, update::newer_than(base, crate::build_info::VERSION, stable)).await {
        Ok(Ok(Some(release))) => release,
        Ok(Ok(None)) => return None,
        Ok(Err(e)) => {
            tracing::warn!("startup update check failed: {e}");
            return None;
        }
        Err(_) => {
            tracing::warn!("startup update check timed out");
            return None;
        }
    };
    let dir = dissonance_core::config::data_dir().ok()?.join("updates");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(&release.asset.name);
    // The background updater of an earlier run may have it already.
    if !update::already_downloaded(&release.asset, &path) {
        *phase.lock().unwrap() = Phase::Downloading { percent: 0 };
        let result = update::download(&release.asset, &path, |p| {
            *phase.lock().unwrap() = Phase::Downloading { percent: (p * 100.0) as u8 };
        })
        .await;
        if let Err(e) = result {
            tracing::warn!("startup update download failed: {e}");
            return None;
        }
    }
    tracing::info!("installing {} at launch", release.version);
    *phase.lock().unwrap() = Phase::Installing { version: release.version };
    Some(path)
}

struct Splash {
    phase: Arc<Mutex<Phase>>,
    quit: Arc<Mutex<bool>>,
    started: Instant,
    tile: TextureHandle,
    /// When the window was told to close (it waits a beat on "installing").
    closing: Option<Instant>,
    screenshot: Option<std::path::PathBuf>,
    frames: u32,
}

impl Splash {
    fn new(ctx: &egui::Context, phase: Arc<Mutex<Phase>>, quit: Arc<Mutex<bool>>, screenshot: Option<std::path::PathBuf>) -> Self {
        Self {
            phase,
            quit,
            started: Instant::now(),
            tile: ctx.load_texture("splash_tile", tile_image(256), TextureOptions::LINEAR),
            closing: None,
            screenshot,
            frames: 0,
        }
    }
}

// The theme's colors (`crate::theme`, put on screen when the window opens): the update screen
// already looks like the app the person made theirs.
fn bg() -> Color32 {
    crate::theme::pal().rail
}
fn text() -> Color32 {
    crate::theme::pal().text
}
fn muted() -> Color32 {
    crate::theme::pal().text_faint
}
fn track() -> Color32 {
    crate::theme::pal().surface
}
fn brand() -> Color32 {
    crate::theme::pal().accent
}
fn lavender() -> Color32 {
    crate::theme::pal().text_brand
}

impl eframe::App for Splash {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(bg()).to_array()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let phase = self.phase.lock().unwrap().clone();
        let now = ctx.input(|i| i.time) as f32;
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(bg())).show(ctx, |ui| {
            let full = ui.max_rect();
            // Drag the frameless window by anywhere on it.
            let drag = ui.interact(full, ui.id().with("drag"), egui::Sense::drag());
            if drag.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            let painter = ui.painter();

            let logo = Rect::from_center_size(Pos2::new(full.center().x, full.top() + 120.0), Vec2::splat(112.0));
            // A slow breath on the tile, the glitch on the mark.
            let breath = 1.0 + 0.025 * (now * 2.2).sin();
            let tile = Rect::from_center_size(logo.center(), logo.size() * breath);
            painter.image(self.tile.id(), tile, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            paint_mark(painter, tile, glitch_offset(now));

            let status = match &phase {
                Phase::Checking => t("update.splash.checking").to_string(),
                Phase::Downloading { percent } => tf("update.splash.downloading", &[("percent", &percent.to_string())]),
                Phase::Installing { version } => tf("update.splash.installing", &[("version", version)]),
                Phase::Done => t("update.splash.starting").to_string(),
            };
            painter.text(Pos2::new(full.center().x, full.top() + 230.0), Align2::CENTER_CENTER, status, FontId::proportional(14.0), text());

            let bar = Rect::from_center_size(Pos2::new(full.center().x, full.top() + 262.0), Vec2::new(184.0, 6.0));
            painter.rect_filled(bar, crate::theme::cr(3), track());
            match &phase {
                Phase::Downloading { percent } => {
                    let w = bar.width() * (*percent as f32 / 100.0);
                    painter.rect_filled(Rect::from_min_size(bar.min, Vec2::new(w.max(6.0), bar.height())), crate::theme::cr(3), brand());
                }
                // Not measurable: a segment going back and forth.
                _ => {
                    let seg = 56.0;
                    let x = (now * 1.6).sin() * 0.5 + 0.5;
                    let left = bar.left() + (bar.width() - seg) * x;
                    painter.rect_filled(Rect::from_min_size(Pos2::new(left, bar.top()), Vec2::new(seg, bar.height())), crate::theme::cr(3), brand());
                }
            }
            painter.text(
                Pos2::new(full.center().x, full.bottom() - 22.0),
                Align2::CENTER_CENTER,
                format!("v{}", crate::build_info::VERSION),
                FontId::proportional(11.0),
                muted(),
            );
        });

        // Close once the check is over (installing: after showing it a moment, then quit).
        let done = matches!(phase, Phase::Done) || (matches!(phase, Phase::Installing { .. }) && *self.quit.lock().unwrap());
        if done && self.started.elapsed() >= MIN_SHOWN && self.screenshot.is_none() {
            let at = *self.closing.get_or_insert_with(Instant::now);
            let hold = if matches!(phase, Phase::Installing { .. }) { Duration::from_millis(700) } else { Duration::ZERO };
            if at.elapsed() >= hold {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        self.capture(ctx);
        crate::widgets::repaint_in(ctx, std::time::Duration::from_millis(16));
    }
}

impl Splash {
    /// `DISSONANCE_SPLASH_DEMO` + `DISSONANCE_SCREENSHOT=out.png`: one picture, then close.
    fn capture(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else { return };
        self.frames += 1;
        if self.frames == 40 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        let image = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = image {
            let [w, h] = img.size;
            let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                match buf.save(&path) {
                    Ok(()) => eprintln!("screenshot saved to {}", path.display()),
                    Err(e) => eprintln!("screenshot failed: {e}"),
                }
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// The middle slice's shift, in the logo's units: 7 at rest (the logo itself), with a short
/// stutter every second and a half, like a frame that skips.
pub fn glitch_offset(t: f32) -> f32 {
    let cycle = t % 1.5;
    if cycle > 0.24 {
        return 7.0;
    }
    // Three quick jumps, the same each time.
    match (cycle / 0.08) as u32 {
        0 => 13.0,
        1 => 1.0,
        _ => 10.0,
    }
}

/// The rounded purple tile with the brand gradient (the icon's, `design/logo/dissonance-icon.svg`).
fn tile_image(size: usize) -> ColorImage {
    let (a, b) = ([0x91u8, 0x84, 0xFF], [0x5Bu8, 0x4B, 0xE3]);
    let r = size as f32 * 0.22;
    let mut pixels = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            // Distance outside the rounded rect, for an antialiased edge.
            let dx = (r - fx).max(fx - (size as f32 - r)).max(0.0);
            let dy = (r - fy).max(fy - (size as f32 - r)).max(0.0);
            let outside = (dx * dx + dy * dy).sqrt() - r;
            let alpha = (0.5 - outside).clamp(0.0, 1.0);
            let tmix = (fx + fy) / (2.0 * size as f32);
            let c = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * tmix) as u8;
            pixels.push(Color32::from_rgba_unmultiplied(c(0), c(1), c(2), (alpha * 255.0) as u8));
        }
    }
    ColorImage { size: [size, size], pixels }
}

/// The D of the logo on `tile`, from the same numbers as the SVG (a 100-unit box, the mark drawn
/// at 1.08 around its centre), with the middle slice shifted by `offset` units.
fn paint_mark(painter: &egui::Painter, tile: Rect, offset: f32) {
    const S: f32 = 1.08;
    let (tx, ty) = (50.0 - 54.5 * S, 50.0 - 50.0 * S);
    let unit = tile.width() / 100.0;
    let at = |x: f32, y: f32, dx: f32| tile.min + Vec2::new((tx + S * (x + dx)) * unit, (ty + S * y) * unit);
    let band = |y0: f32, y1: f32| Rect::from_min_max(Pos2::new(tile.left(), tile.top() + (ty + S * y0) * unit), Pos2::new(tile.right(), tile.top() + (ty + S * y1) * unit));
    for (clip, dx, color) in [
        (band(0.0, 43.0), 0.0, Color32::WHITE),
        (band(43.0, 57.0), offset, lavender()),
        (band(57.0, 100.0), 0.0, Color32::WHITE),
    ] {
        let p = painter.with_clip_rect(clip);
        // Stem and the two short bars (convex pieces), then the bowl as a ring.
        for (x0, y0, x1, y1) in [(27.0, 24.0, 38.0, 76.0), (38.0, 24.0, 49.0, 35.0), (38.0, 65.0, 49.0, 76.0)] {
            p.rect_filled(Rect::from_min_max(at(x0, y0, dx), at(x1, y1, dx)), CornerRadius::ZERO, color);
        }
        p.add(Shape::mesh(ring(&at, dx, color)));
    }
}

/// The D's bowl: the right half of a ring around (49, 50), radii 15 to 26.
fn ring(at: &impl Fn(f32, f32, f32) -> Pos2, dx: f32, color: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    let steps = 48;
    for i in 0..=steps {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / steps as f32;
        let (s, c) = a.sin_cos();
        mesh.colored_vertex(at(49.0 + 26.0 * c, 50.0 + 26.0 * s, dx), color);
        mesh.colored_vertex(at(49.0 + 15.0 * c, 50.0 + 15.0 * s, dx), color);
        if i > 0 {
            let k = (i * 2) as u32;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k, k + 1);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slice_rests_where_the_logo_has_it_and_stutters_briefly() {
        assert_eq!(glitch_offset(0.5), 7.0);
        assert_eq!(glitch_offset(1.4), 7.0);
        assert_eq!(glitch_offset(0.02), 13.0);
        assert_eq!(glitch_offset(0.1), 1.0);
        assert_eq!(glitch_offset(1.5 + 0.18), 10.0);
    }

    #[test]
    fn the_tile_is_rounded_and_carries_the_gradient() {
        let img = tile_image(64);
        // Corners are transparent, the middle opaque.
        assert_eq!(img.pixels[0].a(), 0);
        assert_eq!(img.pixels[32 * 64 + 32].a(), 255);
        // Lighter at the top left than at the bottom right.
        let (tl, br) = (img.pixels[16 * 64 + 16], img.pixels[48 * 64 + 48]);
        assert!(tl.r() > br.r() && tl.g() > br.g());
    }
}
