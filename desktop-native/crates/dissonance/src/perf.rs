//! `DISSONANCE_PERF=1`: every two seconds, one log line with how the frames
//! went (CPU time of the UI thread per frame, average and worst) and what the
//! pictures cost (decoded images in the loader's cache, textures on the GPU).
//! For measuring a change on a screen full of messages; off, it costs nothing.

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

struct Stats {
    /// Who asked for the frames (egui's file:line of each repaint request).
    causes: std::collections::HashMap<String, u32>,
    frames: u32,
    total_ms: f32,
    max_ms: f32,
    since: Instant,
}

static STATS: Mutex<Option<Stats>> = Mutex::new(None);

/// Core events that woke the window, by kind (`background.rs`), since the last log line.
static EVENTS: Mutex<Option<std::collections::HashMap<String, u32>>> = Mutex::new(None);

/// Counts a core event that will wake the window (only with `DISSONANCE_PERF`).
pub fn event(ev: &dissonance_core::CoreEvent) {
    if !on() {
        return;
    }
    let name = format!("{ev:?}");
    let name = name.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("?").to_string();
    let mut guard = EVENTS.lock().unwrap_or_else(|e| e.into_inner());
    *guard.get_or_insert_with(Default::default).entry(name).or_default() += 1;
}

pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("DISSONANCE_PERF").is_some())
}

/// Call once per frame, first thing: `frame.info().cpu_usage` is the frame before.
pub fn tick(ctx: &egui::Context, frame: &eframe::Frame) {
    if !on() {
        return;
    }
    let cpu_ms = frame.info().cpu_usage.unwrap_or(0.0) * 1000.0;
    let mut guard = STATS.lock().unwrap_or_else(|e| e.into_inner());
    let s = guard.get_or_insert_with(|| Stats { causes: Default::default(), frames: 0, total_ms: 0.0, max_ms: 0.0, since: Instant::now() });
    s.frames += 1;
    for cause in ctx.repaint_causes() {
        *s.causes.entry(format!("{}:{}", cause.file, cause.line)).or_default() += 1;
    }
    s.total_ms += cpu_ms;
    s.max_ms = s.max_ms.max(cpu_ms);
    if s.since.elapsed() < Duration::from_secs(2) {
        return;
    }
    let images: usize = ctx.loaders().image.lock().iter().map(|l| l.byte_size()).sum();
    let (textures, texture_bytes) = {
        let manager = ctx.tex_manager();
        let manager = manager.read();
        let all = manager.allocated();
        (all.len(), all.map(|(_, m)| m.size[0] * m.size[1] * m.bytes_per_pixel).sum::<usize>())
    };
    tracing::info!(
        "perf: {} quadros em {:.1} s, cpu média {:.2} ms, pior {:.1} ms, imagens decodificadas {:.0} MB, texturas {} ({:.0} MB)",
        s.frames,
        s.since.elapsed().as_secs_f32(),
        s.total_ms / s.frames.max(1) as f32,
        s.max_ms,
        images as f32 / 1e6,
        textures,
        texture_bytes as f32 / 1e6
    );
    let mut causes: Vec<_> = s.causes.iter().collect();
    causes.sort_by(|a, b| b.1.cmp(a.1));
    let top: Vec<String> = causes.iter().take(12).map(|(c, n)| format!("{c} ×{n}")).collect();
    tracing::info!("perf: quem pediu quadros: {}", top.join(", "));
    if let Some(events) = EVENTS.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let mut events: Vec<_> = events.into_iter().collect();
        events.sort_by(|a, b| b.1.cmp(&a.1));
        let list: Vec<String> = events.iter().take(8).map(|(k, n)| format!("{k} ×{n}")).collect();
        tracing::info!("perf: eventos que acordaram a janela: {}", list.join(", "));
    }
    *s = Stats { causes: Default::default(), frames: 0, total_ms: 0.0, max_ms: 0.0, since: Instant::now() };
}
