//! "Clipar" (web `LiveClip.tsx`): the last 30 s of the live on the stage, kept by
//! `dissonance_core::replay`, written to a file and offered to save or to send
//! in one of the server's text channels.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, Align, Color32, Frame, Layout, Margin, RichText, Stroke, Vec2};
use std::sync::Mutex;

use crate::app::{DissonanceApp, ToastKind};
use crate::i18n::{t, tf};
use crate::{icons, theme, widgets};
use dissonance_core::Cmd;

/// A clip being written (off the UI thread).
pub struct ClipJob {
    pub name: String,
    pub result: Arc<Mutex<Option<Result<(PathBuf, u32), String>>>>,
}

/// A clip ready on disk, shown in its window.
pub struct ClipReady {
    pub path: PathBuf,
    pub seconds: u32,
    pub name: String,
    /// The chosen text channel (index in the list), the server's "geral" first.
    pub channel: usize,
}

/// "clipe-ana-2026-11-13-2104.webm" (web `clipFileName`).
pub fn clip_file_name(name: &str) -> String {
    let mut who = String::new();
    for c in name.to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            who.push(c);
        } else if !who.ends_with('-') {
            who.push('-');
        }
    }
    let who: String = who.trim_matches('-').chars().take(32).collect();
    let who = if who.is_empty() { "live".to_string() } else { who };
    format!("clipe-{who}-{}.webm", chrono::Local::now().format("%Y-%m-%d-%H%M"))
}

/// Starts writing the clip of `user_id`'s live (whose name is `name`).
pub fn start(app: &mut DissonanceApp, user_id: &str, name: &str) {
    if app.clip_job.is_some() {
        return;
    }
    let Some(rec) = dissonance_core::replay::active_for(user_id) else { return };
    if rec.seconds() == 0 {
        app.toast(ToastKind::Info, t("call.clipEmpty"));
        return;
    }
    let result = Arc::new(Mutex::new(None));
    let out = std::env::temp_dir().join(clip_file_name(name));
    let slot = result.clone();
    std::thread::spawn(move || {
        let r = rec.clip(&out).map(|s| (out, s)).map_err(|e| e.to_string());
        if let Ok(mut g) = slot.lock() {
            *g = Some(r);
        }
    });
    app.clip_job = Some(ClipJob { name: name.to_string(), result });
}

/// The text channels of the call's server (else of the server on screen): where the clip can go.
fn text_channels(app: &DissonanceApp) -> Vec<(String, String)> {
    let voice = app.store.voice_session().map(|s| s.channel_id);
    let server = match voice {
        Some(voice) => app.store.servers().iter().filter_map(|s| app.store.server_detail(&s.id)).find(|d| d.channels.iter().any(|c| c.id == voice)),
        None => match app.store.selection() {
            dissonance_core::store::Selection::Server(id) => app.store.server_detail(&id),
            dissonance_core::store::Selection::Home => None,
        },
    };
    let Some(server) = server else { return Vec::new() };
    let mut text: Vec<_> = server.channels.iter().filter(|c| c.channel_type == "text").collect();
    text.sort_by_key(|c| (!c.is_default, c.position));
    text.into_iter().map(|c| (c.id.clone(), c.name.clone())).collect()
}

/// Called every frame: picks up a finished clip and shows its window.
pub fn clip_dialog(app: &mut DissonanceApp, ctx: &egui::Context) {
    if let Some(job) = &app.clip_job {
        let done = job.result.lock().ok().and_then(|mut r| r.take());
        match done {
            Some(Ok((path, seconds))) => {
                let name = job.name.clone();
                app.clip_job = None;
                app.clip_ready = Some(ClipReady { path, seconds, name, channel: 0 });
            }
            Some(Err(e)) => {
                tracing::warn!("clip failed: {e}");
                app.clip_job = None;
                app.toast(ToastKind::Error, t("call.clipFailed"));
            }
            None => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
        }
    }
    let Some(clip) = app.clip_ready.as_ref() else { return };
    let channels = text_channels(app);
    let (path, seconds, name, mut chosen) = (clip.path.clone(), clip.seconds, clip.name.clone(), clip.channel.min(channels.len().saturating_sub(1)));
    let p = theme::pal();
    let mut close = false;
    let mut send = false;
    let mut save = false;
    let m = egui::Modal::new(egui::Id::new("live_clip"))
        .frame(Frame::NONE.fill(p.surface).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(crate::theme::cr(16)).inner_margin(Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(440.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new(icons::CLAPPERBOARD).size(17.0).color(p.accent));
                ui.label(RichText::new(tf("call.clipTitle", &[("name", &name)])).font(theme::strong_font(16.0)).color(p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(tf("call.clipSeconds", &[("seconds", &seconds.to_string())])).size(12.0).color(p.text_muted));
                });
            });
            ui.add_space(6.0);
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let file = format!("{} · {}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), dissonance_core::uploads::format_bytes(size));
            ui.label(RichText::new(file).size(12.0).color(p.text_faint));
            ui.add_space(16.0);

            ui.label(RichText::new(t("call.clipSendTo").to_uppercase()).font(theme::strong_font(10.0)).color(p.text_muted));
            ui.add_space(6.0);
            let labels: Vec<widgets::Choice> =
                channels.iter().enumerate().map(|(i, (_, n))| widgets::Choice { icon: None, label: format!("#{n}"), current: i == chosen }).collect();
            let current = labels.get(chosen).map(|c| c.label.clone()).unwrap_or_default();
            if let Some(i) = widgets::dropdown(ui, "clip_channel", ui.available_width(), 36.0, None, &current, &labels, !channels.is_empty()) {
                chosen = i;
            }
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let button = |text: String, fill: Color32, fg: Color32| {
                        egui::Button::new(RichText::new(text).font(theme::strong_font(12.0)).color(fg)).fill(fill).stroke(Stroke::NONE).corner_radius(crate::theme::cr(12)).min_size(Vec2::new(0.0, 32.0))
                    };
                    let send_label = format!("{}  {}", icons::SEND, t("call.clipSend"));
                    if ui.add_enabled(!channels.is_empty(), button(send_label, p.accent, crate::theme::pal().accent_text)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        send = true;
                    }
                    let save_label = format!("{}  {}", icons::DOWNLOAD, t("call.clipSave"));
                    if ui.add(button(save_label, p.input_bg, p.text)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        save = true;
                    }
                    if ui.add(button(t("common.close").to_string(), Color32::TRANSPARENT, p.text_muted)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        close = true;
                    }
                });
            });
        });
    if let Some(c) = app.clip_ready.as_mut() {
        c.channel = chosen;
    }
    if save {
        let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if let Some(dest) = rfd::FileDialog::new().set_file_name(&file).add_filter("WebM", &["webm"]).save_file() {
            match std::fs::copy(&path, &dest) {
                Ok(_) => app.toast(ToastKind::Success, tf("call.clipSaved", &[("file", &dest.display().to_string())])),
                Err(e) => app.toast(ToastKind::Error, format!("{} ({e})", t("call.clipFailed"))),
            }
        }
    }
    if send {
        if let Some((id, channel_name)) = channels.get(chosen).cloned() {
            let text = tf("call.clipMessage", &[("name", &name)]);
            let _ = app.cmd_tx.send(Cmd::SendClip { channel_id: id, channel_name, path: path.clone(), text });
            // The core deletes the file once sent.
            app.clip_ready = None;
            return;
        }
    }
    if close || m.should_close() {
        let _ = std::fs::remove_file(&path);
        app.clip_ready = None;
    }
}

/// Screenshots: `DISSONANCE_CLIP=<file>:<name>` starts with that clip's window open.
pub fn screenshot_clip() -> Option<ClipReady> {
    let spec = std::env::var("DISSONANCE_CLIP").ok()?;
    let (path, name) = spec.rsplit_once(':').unwrap_or((spec.as_str(), "Bruno"));
    Some(ClipReady { path: PathBuf::from(path), seconds: 30, name: name.to_string(), channel: 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_file_after_who_was_live() {
        let n = clip_file_name("Ána Lúcia ✨");
        assert!(n.starts_with("clipe-ana-lucia-") && n.ends_with(".webm"), "{n}");
        assert!(clip_file_name("✨").starts_with("clipe-live-"));
    }
}
