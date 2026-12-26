//! "Seu Dissonance num arquivo" (web `components/settings/ProfileFileSettings.tsx`): the card
//! in Settings › Appearance that saves the way the app is set up to a `.json`
//! (`dissonance_core::profile`) and brings one back, after saying what it will change. All on
//! this computer: nothing goes to the server.

use std::collections::BTreeMap;

use dissonance_core::cues;
use dissonance_core::profile::{self, Profile, ProfileError, ProfileTheme, Section, SoundFile};
use dissonance_core::Cmd;
use egui::{Align, Align2, Context, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};

use crate::app::{DissonanceApp, ToastKind};
use crate::i18n::{t, tf};
use crate::theme::{self, ThemeFile};
use crate::widgets::{Btn, IconButton};
use crate::icons;

/// The card at the end of Settings › Appearance.
pub fn card(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    ui.label(RichText::new(t("profileFile.title").to_uppercase()).font(theme::strong_font(12.0)).color(p.text_muted));
    ui.add_space(4.0);
    ui.add(egui::Label::new(RichText::new(t("profileFile.hint")).size(12.0).color(p.text_muted)).wrap());
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if ui.add(Btn::primary(&format!("{}  {}", icons::DOWNLOAD, t("profileFile.export")))).clicked() {
            export(app);
        }
        if ui.add(Btn::secondary(&format!("{}  {}", icons::UPLOAD, t("profileFile.import")))).clicked() {
            pick(app);
        }
    });
}

/// A custom theme the app knows, in the file's shape.
fn theme_of(f: &ThemeFile) -> Option<ProfileTheme> {
    let id = dissonance_core::themes::id_of(&f.id)?;
    Some(ProfileTheme {
        id: id.to_string(),
        name: f.name.clone(),
        description: f.description.clone(),
        base: f.base.clone().unwrap_or_else(|| "dark".into()),
        colors: f.colors.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        radius: f.radius.unwrap_or(8.0),
        font: f.font.clone(),
        style: f.style.clone(),
        source: f.source.and_then(|s| serde_json::to_value(s).ok()),
        overrides: f.overrides.clone(),
        author: f.author.clone().filter(|a| !a.is_empty()),
    })
}

fn export(app: &mut DissonanceApp) {
    // The settings as they are now (the store has what sliders haven't saved yet).
    let mut cfg = dissonance_core::config::Config::load();
    cfg.appearance = app.appearance.clone();
    cfg.audio = app.store.audio_config();
    cfg.live = app.store.live_settings();
    cfg.voice_quality = app.store.voice_quality();
    let themes = app.theme_lib.themes.iter().filter_map(theme_of).collect();
    // My sounds as the account keeps them, with my own files (downloaded at sign-in).
    let view = app.store.app_sounds();
    let sounds: BTreeMap<String, SoundFile> =
        view.sounds.iter().filter_map(|s| cues::own_file(&s.url).map(|bytes| (s.id.clone(), SoundFile::new(&s.name, &bytes)))).collect();
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let file = profile::export(&cfg, themes, view.settings, sounds, &now);
    let Ok(json) = serde_json::to_vec_pretty(&file) else { return };
    let name = format!("dissonance-{}.json", chrono::Local::now().format("%Y-%m-%d"));
    let Some(path) = rfd::FileDialog::new().set_file_name(&name).add_filter("JSON", &["json"]).save_file() else { return };
    match std::fs::write(&path, json) {
        Ok(()) => app.toast_detail(ToastKind::Success, t("profileFile.exported"), path.display().to_string()),
        Err(e) => app.toast_detail(ToastKind::Error, t("profileFile.exportFailed"), e.to_string()),
    }
}

fn pick(app: &mut DissonanceApp) {
    let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() else { return };
    let read = std::fs::metadata(&path)
        .ok()
        .filter(|m| m.len() <= profile::MAX_BYTES)
        .map(|_| std::fs::read(&path).map_err(|_| ProfileError::NotAProfile))
        .unwrap_or(Err(ProfileError::TooBig));
    match read.and_then(|bytes| profile::parse(&bytes)) {
        Ok(p) if !p.sections().is_empty() => app.profile_import = Some(p),
        Ok(_) | Err(ProfileError::NotAProfile) => app.toast_detail(ToastKind::Error, t("profileFile.importFailed"), t("profileFile.notAProfile")),
        Err(ProfileError::TooBig) => app.toast_detail(ToastKind::Error, t("profileFile.importFailed"), t("profileFile.tooBig")),
    }
}

/// What each part of a file changes, in the dialog's list.
fn section_line(p: &Profile, s: Section) -> String {
    match s {
        Section::Appearance => t("profileFile.section.appearance").to_string(),
        Section::Themes => tf("profileFile.section.themes", &[("count", &p.themes.len().to_string())]),
        Section::Sounds => tf("profileFile.section.sounds", &[("count", &p.sound_count().to_string())]),
        Section::Voice => t("profileFile.section.voice").to_string(),
        Section::Live => t("profileFile.section.live").to_string(),
        Section::Desktop => t("profileFile.section.desktop").to_string(),
    }
}

/// "Importar este perfil?": what the file changes, then [Importar] [Cancelar].
pub fn dialog(app: &mut DissonanceApp, ctx: &Context) {
    let Some(file) = app.profile_import.clone() else { return };
    let p = theme::pal();
    let (mut apply_it, mut close) = (false, false);
    let m = egui::Modal::new(egui::Id::new("profile_import"))
        .frame(Frame::NONE.fill(p.main_bg).corner_radius(theme::cr(16)).stroke(Stroke::new(1.0_f32, p.border)).inner_margin(Margin::same(24)))
        .show(ctx, |ui| {
            ui.set_width(420.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (r, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                ui.painter().rect_filled(r, theme::cr(8), p.accent.gamma_multiply(0.2));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::UPLOAD, FontId::proportional(17.0), p.accent);
                ui.label(RichText::new(t("profileFile.confirmTitle")).font(theme::strong_font(17.0)).color(p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(IconButton::new(icons::X, t("common.close")).size(30.0, 18.0)).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(10.0);
            if let Some(from) = file.app.as_deref() {
                let key = if from == "web" { "profileFile.fromWeb" } else { "profileFile.fromDesktop" };
                ui.label(RichText::new(t(key)).size(12.0).color(p.text_faint));
                ui.add_space(4.0);
            }
            ui.add(egui::Label::new(RichText::new(t("profileFile.confirmBody")).size(13.0).color(p.text_muted)).wrap());
            ui.add_space(8.0);
            for s in file.sections() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(RichText::new(icons::CHECK).size(13.0).color(p.accent));
                    ui.label(RichText::new(section_line(&file, s)).size(13.0).color(p.text));
                });
            }
            ui.add_space(16.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if ui.add(Btn::primary(t("profileFile.confirm"))).clicked() {
                    apply_it = true;
                }
                if ui.add(Btn::secondary(t("common.cancel"))).clicked() {
                    close = true;
                }
            });
        });
    if apply_it {
        app.profile_import = None;
        apply(app, ctx, &file);
    } else if close || m.should_close() {
        app.profile_import = None;
    }
}

/// Puts a file's settings, themes and sounds in place, now.
fn apply(app: &mut DissonanceApp, ctx: &Context, file: &Profile) {
    // Its themes, as files of mine like the community ones I use (an account's theme sync
    // doesn't take them away).
    for t in &file.themes {
        if t.id.is_empty() || t.name.is_empty() {
            continue;
        }
        let theme = ThemeFile {
            id: dissonance_core::themes::key(&t.id),
            name: t.name.clone(),
            base: Some(if t.base == "light" { "light".into() } else { "dark".into() }),
            extends: None,
            colors: t.colors.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            radius: Some(t.radius),
            description: t.description.clone(),
            font: t.font.clone(),
            style: t.style.clone(),
            source: t.source.clone().and_then(|s| serde_json::from_value(s).ok()),
            overrides: t.overrides.clone(),
            author: Some(t.author.clone().unwrap_or_default()),
            user: true,
        };
        if let Err(e) = theme.save() {
            tracing::warn!("profile theme not saved: {e}");
        }
    }
    if !file.themes.is_empty() {
        app.theme_lib = theme::ThemeLibrary::load();
    }

    // Its sounds go to the account: its own files up again, its settings following them. Any
    // that can't be used are told once that is done (`Cmd::ImportSounds`).
    if let Some(s) = &file.sounds {
        let _ = app.cmd_tx.send(Cmd::ImportSounds { sounds: s.clone() });
    }

    // The settings: the file's over what is set now.
    let mut cfg = dissonance_core::config::Config::load();
    cfg.appearance = app.appearance.clone();
    cfg.audio = app.store.audio_config();
    cfg.live = app.store.live_settings();
    cfg.voice_quality = app.store.voice_quality();
    let lib = &app.theme_lib;
    profile::apply(&mut cfg, file, |id| lib.get(id).is_some());
    app.set_appearance(ctx, cfg.appearance.clone());
    app.store.set_audio_config(cfg.audio.clone());
    let _ = app.cmd_tx.send(Cmd::SetAudioConfig { config: cfg.audio });
    app.store.set_live_settings(cfg.live);
    let _ = app.cmd_tx.send(Cmd::SetLiveSettings { settings: cfg.live });
    let _ = app.cmd_tx.send(Cmd::SetDrawDefaults { policy: cfg.live.draw_policy, fade: cfg.live.draw_fade, overlay: cfg.live.draw_overlay });
    let _ = app.cmd_tx.send(Cmd::SetVoiceQuality { quality: cfg.voice_quality });

    {
        app.toast(ToastKind::Success, t("profileFile.imported"));
    }
}
