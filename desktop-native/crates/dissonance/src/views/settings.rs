//! Full-screen user settings (replaces the app while open; Esc closes).

use crate::app::{Confirm, DissonanceApp, SettingsTab, ToastKind};
use crate::widgets::{self, Avatar, Btn, Kind, Tip as _};
use crate::{icons, theme};
use super::frame;
use crate::i18n::{t, tf};
use dissonance_core::Cmd;
use egui::{Align, Context, FontId, Frame, Layout, Margin, RichText, ScrollArea, Sense, Ui, Vec2};

pub fn page(app: &mut DissonanceApp, ctx: &Context) {
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        close(app);
        return;
    }
    let p = theme::pal();
    rail(app, ctx);
    egui::CentralPanel::default().frame(Frame::NONE.fill(p.main_bg)).show(ctx, |ui| {
        // "My account" is the profile card itself, without the header.
        if app.settings_tab == SettingsTab::Account {
            account(app, ui);
            return;
        }
        let (icon, color, title, sub) = meta(app.settings_tab);
        frame::page(ui, icon, color, title, sub, |ui| match app.settings_tab {
            SettingsTab::Account => {}
            SettingsTab::Appearance => appearance(app, ui),
            SettingsTab::Voice => voice(app, ui),
            SettingsTab::Sounds => sounds(app, ui),
            SettingsTab::Activity => activity(app, ui),
            SettingsTab::Overlay => overlay(app, ui),
            SettingsTab::Language => language(app, ui),
            SettingsTab::Sessions => super::sessions::page(app, ui),
            SettingsTab::Blocked => super::blocked::page(app, ui),
            SettingsTab::About => about(app, ui),
        });
    });
}

/// Icon, color, title and summary of each section (web `TABS`).
fn meta(tab: SettingsTab) -> (&'static str, egui::Color32, &'static str, &'static str) {
    match tab {
        SettingsTab::Account => (icons::USER, crate::theme::pal().accent, t("settings.tabs.account"), t("settings.account.subtitle")),
        SettingsTab::Appearance => (icons::PALETTE, crate::theme::pal().yellow, t("settings.tabs.appearance"), t("settings.appearance.subtitle")),
        SettingsTab::Voice => (icons::MIC, crate::theme::pal().green, t("settings.tabs.voice"), t("settings.voice.subtitle")),
        // Web `SOUNDS_COLOR`.
        SettingsTab::Sounds => (icons::VOLUME_2, frame::hex(0xEB459E), t("settings.tabs.sounds"), t("settings.sounds.subtitle")),
        SettingsTab::Activity => (icons::GAMEPAD_2, crate::theme::pal().link, t("settings.tabs.activity"), t("settings.activity.subtitle")),
        SettingsTab::Overlay => (icons::PICTURE_IN_PICTURE_2, frame::hex(0x1ABC9C), t("overlay.tab"), t("overlay.subtitle")),
        SettingsTab::Language => (icons::LANGUAGES, crate::theme::pal().text_brand, t("settings.tabs.language"), t("language.subtitle")),
        SettingsTab::Blocked => (icons::BAN, crate::theme::pal().red, t("settings.tabs.blocked"), t("blocked.subtitle")),
        SettingsTab::Sessions => (icons::MONITOR_SMARTPHONE, frame::hex(0xE67E22), t("settings.tabs.sessions"), t("sessions.subtitle")),
        SettingsTab::About => (icons::INFO, crate::theme::pal().text_faint, t("settings.tabs.about"), t("settings.about.subtitle")),
    }
}

pub(crate) fn close(app: &mut DissonanceApp) {
    stop_mic_test(app);
    // Reopening shows the sessions as they are then.
    app.sessions.refresh();
    app.settings_open = false;
    app.profile_draft = None;
}

fn stop_mic_test(app: &mut DissonanceApp) {
    if app.mic_testing {
        app.mic_testing = false;
        let _ = app.cmd_tx.send(Cmd::MicTest { on: false });
    }
}

/// The rail (web `SettingsRail`): "My account" apart, then the admin panel in the accent
/// (for the team), the sections; sign out and close at the end.
fn rail(app: &mut DissonanceApp, ctx: &Context) {
    use frame::KeyTone;
    let admin = app.store.me().is_some_and(|m| dissonance_core::platform_role::is_team(&m.role));
    let tabs = [
        SettingsTab::Account,
        SettingsTab::Appearance,
        SettingsTab::Voice,
        SettingsTab::Sounds,
        SettingsTab::Activity,
        SettingsTab::Overlay,
        SettingsTab::Language,
        SettingsTab::Blocked,
        SettingsTab::Sessions,
        SettingsTab::About,
    ];
    let mut pick = None;
    let mut sign_out = false;
    let mut leave = false;
    let mut admin_panel = false;
    frame::rail(
        ctx,
        "settings_rail",
        |ui| {
            for (i, tab) in tabs.iter().enumerate() {
                let (icon, _, label, _) = meta(*tab);
                if frame::rail_key(ui, icon, label, app.settings_tab == *tab, KeyTone::Normal).clicked() {
                    pick = Some(*tab);
                }
                if i == 0 {
                    frame::rail_divider(ui);
                    if admin && frame::rail_key(ui, icons::SHIELD, t("settings.admin"), false, KeyTone::Brand).clicked() {
                        admin_panel = true;
                    }
                }
            }
        },
        |ui| {
            if frame::rail_key(ui, icons::LOG_OUT, t("settings.signOut"), false, KeyTone::Danger).clicked() {
                sign_out = true;
            }
            if frame::close_key(ui).clicked() {
                leave = true;
            }
        },
    );
    if let Some(tab) = pick {
        if tab != SettingsTab::Voice {
            stop_mic_test(app);
        }
        app.settings_tab = tab;
    }
    if admin_panel {
        app.settings_open = false;
        app.admin_open = true;
    }
    if sign_out {
        // Ask first, over the settings (Cancel leaves them as they were); the dialog signs out.
        app.confirm = Some(Confirm::SignOut);
    } else if leave {
        close(app);
    }
}

// ---------------------------------------------------------------------------
// Building blocks
// ---------------------------------------------------------------------------

/// Rounded card around a group of settings.
fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    frame::card(ui, add);
}

/// A section label (web `text-xs font-extrabold uppercase text-[#858B98]`).
fn field_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(theme::strong_font(12.0)).color(theme::text_faint()));
}

fn hint(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(12.0).color(theme::text_faint())).wrap_mode(egui::TextWrapMode::Wrap));
}

fn text_field(ui: &mut Ui, value: &mut String, hint: &str) -> egui::Response {
    widgets::text_field(ui, value, hint, None)
}

fn primary(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(Btn::primary(text))
}

/// Live input level on a dark track (web: the meter above the fader).
fn level_meter(ui: &mut Ui, level: f32) {
    let p = theme::pal();
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.0), Sense::hover());
    ui.painter().rect_filled(r, crate::theme::cr(5), p.rail_bg);
    if level > 0.0 {
        let fill = egui::Rect::from_min_max(r.min, egui::pos2(r.left() + r.width() * level.clamp(0.0, 1.0), r.bottom()));
        let color = if level > 0.9 { p.red } else { p.green };
        ui.painter().with_clip_rect(fill).rect_filled(r, crate::theme::cr(5), color);
    }
}

/// A labelled key row: text (and hint) left, the key field right
/// (`keybind::field`). True when the key changed.
fn key_row(app: &mut DissonanceApp, ui: &mut Ui, label: &str, hint_text: &str, id: &'static str, binding: &mut Option<dissonance_core::keys::Binding>, with_modifiers: bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.set_max_width(ui.available_width() - 220.0);
            ui.label(RichText::new(label).font(theme::strong_font(14.0)).color(theme::text()));
            if !hint_text.is_empty() {
                hint(ui, hint_text);
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            changed = super::keybind::field(app, ui, id, binding, with_modifiers);
        });
    });
    changed
}

/// A labelled switch row: text (and hint) left, toggle right.
fn toggle_row(ui: &mut Ui, label: &str, hint_text: &str, on: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.set_max_width(ui.available_width() - 60.0);
            // Web `CARD_TITLE` over `CARD_HINT`.
            ui.label(RichText::new(label).font(theme::strong_font(14.0)).color(theme::text()));
            if !hint_text.is_empty() {
                hint(ui, hint_text);
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            changed = widgets::toggle(ui, on).changed();
        });
    });
    changed
}

// ---------------------------------------------------------------------------
// Sections
// ---------------------------------------------------------------------------

/// Colors of the banner (web `BANNER_COLORS`).
const BANNER_COLORS: [&str; 8] = ["#5865f2", "#eb459e", "#57f287", "#fee75c", "#ed4245", "#1e1f22", "#3ba55d", "#00a8fc"];
const BIO_MAX: usize = 300;

/// "My account" (web: the profile card itself): the cover in the banner
/// color with the swatches on it, the photo (click to change) and the name
/// edited in place, then cards for the note, status, bio and nudges. Name,
/// bio and banner wait for the save bar; the rest applies at once.
fn account(app: &mut DissonanceApp, ui: &mut Ui) {
    let Some(me) = app.store.me() else { return };
    let p = theme::pal();
    let panel = ui.max_rect();
    let saved_bio = me.bio.clone().unwrap_or_default();
    let saved_banner = me.banner_color.clone().unwrap_or_else(|| BANNER_COLORS[0].to_string());
    // The status I chose (stored on the server), not the live one: an
    // "online" choice shows as away while I'm idle, and stays "online" here.
    let saved_status = match app.store.status_choice().as_str() {
        "offline" => "invisible".to_string(),
        "idle" => "away".to_string(),
        s if !s.is_empty() => s.to_string(),
        _ => "online".to_string(),
    };
    let ProfileDraft { mut name, mut bio, mut banner, mut note, mut status } = app
        .profile_draft
        .get_or_insert_with(|| ProfileDraft {
            name: me.display_name.clone(),
            bio: saved_bio.clone(),
            banner: saved_banner.clone(),
            note: app.custom_status.clone(),
            status: None,
        })
        .clone();

    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let full = ui.available_width();
        let side = frame::side(full);

        let (cover, _) = ui.allocate_exact_size(Vec2::new(full, frame::COVER), Sense::hover());
        ui.painter().rect_filled(cover, crate::theme::cr(0), theme::parse_hex(&banner).unwrap_or(p.accent));
        frame::cover_pill(ui, cover, t("settings.account.bannerColor"), BANNER_COLORS.len() as f32 * 30.0 - 6.0, |ui| {
            for hex in BANNER_COLORS {
                let color = theme::parse_hex(hex).unwrap_or(p.accent);
                if frame::swatch(ui, banner.eq_ignore_ascii_case(hex), |ui, c, r| {
                    ui.painter().circle_filled(c, r, color);
                }).clicked() {
                    banner = hex.to_string();
                }
            }
        });

        let url = super::media_url(app, me.avatar_url.as_deref());
        let live = super::status_of(app, &me.id).unwrap_or_else(|| me.status.clone());
        let (photo, resp) = frame::photo_tile(ui, cover, side, icons::CAMERA, t("settings.account.changePhoto"), |ui, r| {
            Avatar::new(&name, &me.id, 100.0).url(url).playing(true).paint_at(ui, r);
        });
        widgets::paint_status(ui, photo, widgets::status_color(Some(&live)), p.main_bg, super::is_mobile(app, &me.id));
        if resp.clicked() {
            pick_avatar(app);
        }
        // Screenshots: `DISSONANCE_CROP=<path>` opens that picture in the photo's dialog, once.
        static SHOT_CROP: std::sync::Once = std::sync::Once::new();
        if crate::shot::Shot::active() && !SHOT_CROP.is_completed() {
            SHOT_CROP.call_once(|| {
                if let Some(bytes) = std::env::var_os("DISSONANCE_CROP").and_then(|path| std::fs::read(path).ok()) {
                    super::avatar_crop::open(app, "avatar.png".into(), bytes);
                }
            });
        }
        resp.context_menu(|ui| {
            if ui.add(widgets::MenuItem::new(t("settings.account.changePhoto")).icon(icons::CAMERA)).clicked() {
                pick_avatar(app);
                ui.close_menu();
            }
            if me.avatar_url.is_some() && ui.add(widgets::MenuItem::new(t("settings.account.removePhoto")).icon(icons::TRASH_2).danger()).clicked() {
                let _ = app.cmd_tx.send(Cmd::SetAvatar { url: None });
                ui.close_menu();
            }
        });

        // Name, edited right in the title, and the email.
        let x = photo.right() + 26.0;
        let max_w = cover.right() - side - x;
        let edit = frame::title_edit(ui, x, cover.bottom() + 8.0, max_w, &mut name, 100);
        let handle = if me.email.is_empty() { me.username.clone().map(|u| format!("@{u}")).unwrap_or_default() } else { me.email.clone() };
        let email = widgets::elided(ui, &handle, FontId::proportional(13.0), p.text_muted, max_w);
        ui.painter().galley(egui::pos2(x, edit.bottom() + 4.0), email, p.text_muted);

        // Cards, in the column below the photo.
        ui.add_space((photo.bottom() + 6.0 + 28.0 - ui.cursor().top()).max(0.0));
        Frame::NONE.inner_margin(Margin { left: side as i8, right: side as i8, top: 0, bottom: 112 }).show(ui, |ui| {
            let w = (full - 2.0 * side).max(200.0);
            ui.set_width(w);
            ui.spacing_mut().item_spacing = Vec2::new(14.0, 14.0);
            let half = (w - 14.0) / 2.0;
            ui.horizontal_top(|ui| {
                ui.allocate_ui(Vec2::new(half, 0.0), |ui| {
                    frame::grid_card(ui, |ui| {
                        frame::card_title(ui, t("settings.account.note"), t("settings.account.noteHint"));
                        // Waits for the save bar, like the rest (web).
                        text_field(ui, &mut note, t("settings.account.notePlaceholder"));
                    });
                });
                ui.allocate_ui(Vec2::new(half, 0.0), |ui| {
                    frame::grid_card(ui, |ui| {
                        frame::card_title(ui, t("settings.account.status"), t("settings.account.statusHint"));
                        ui.add_space(6.0);
                        // Follows the live status until I pick one.
                        let mut shown = status.clone().unwrap_or_else(|| saved_status.clone());
                        if status_select(ui, &mut shown) {
                            status = Some(shown);
                        }
                    });
                });
            });
            frame::grid_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("settings.account.bio")).font(theme::strong_font(14.0)).color(p.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{}/{BIO_MAX}", bio.chars().count())).size(11.0).color(p.text_faint));
                    });
                });
                ui.add_space(6.0);
                let id = ui.id().with("bio");
                frame::field_frame(ui, id, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut bio)
                            .id(id)
                            .hint_text(RichText::new(t("settings.account.bioPlaceholder")).color(p.text_faint))
                            .desired_rows(3)
                            .frame(false)
                            .margin(Margin::ZERO)
                            .char_limit(BIO_MAX)
                            .desired_width(f32::INFINITY),
                    )
                });
            });
            frame::grid_card(ui, |ui| {
                ui.horizontal_top(|ui| {
                    let mut nudges = me.allow_nudges;
                    ui.allocate_ui(Vec2::new(ui.available_width() - 56.0, 0.0), |ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(t("settings.account.nudges")).font(theme::strong_font(14.0)).color(p.text));
                            hint(ui, t("settings.account.nudgesHint"));
                        });
                    });
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if widgets::toggle(ui, &mut nudges).changed() {
                            let _ = app.cmd_tx.send(Cmd::SetAllowNudges { value: nudges });
                        }
                    });
                });
            });
            // Friend requests from people of other instances (docs/federation.md section 8).
            if me.federation {
                frame::grid_card(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        let mut on = me.federated_requests;
                        ui.allocate_ui(Vec2::new(ui.available_width() - 56.0, 0.0), |ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(t("settings.account.federatedRequests")).font(theme::strong_font(14.0)).color(p.text));
                                hint(ui, t("settings.account.federatedRequestsHint"));
                            });
                        });
                        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                            if widgets::toggle(ui, &mut on).changed() {
                                let _ = app.cmd_tx.send(Cmd::SetFederatedRequests { value: on });
                            }
                        });
                    });
                });
                // Status shown to friends on other instances (docs/federation.md section 10).
                frame::grid_card(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        let mut on = me.federated_presence;
                        ui.allocate_ui(Vec2::new(ui.available_width() - 56.0, 0.0), |ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(t("settings.account.federatedPresence")).font(theme::strong_font(14.0)).color(p.text));
                                hint(ui, t("settings.account.federatedPresenceHint"));
                            });
                        });
                        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                            if widgets::toggle(ui, &mut on).changed() {
                                let _ = app.cmd_tx.send(Cmd::SetFederatedPresence { value: on });
                            }
                        });
                    });
                });
                // Mentions on instances this person visits (docs/federation.md section 10).
                let connections = app.store.federation_connections();
                if !connections.is_empty() {
                    frame::grid_card(ui, |ui| {
                        ui.label(RichText::new(t("settings.account.federatedNotify")).font(theme::strong_font(14.0)).color(p.text));
                        hint(ui, t("settings.account.federatedNotifyHint"));
                        ui.add_space(6.0);
                        for c in &connections {
                            ui.separator();
                            ui.horizontal(|ui| {
                                let mut on = c.notify;
                                ui.allocate_ui(Vec2::new(ui.available_width() - 56.0, 0.0), |ui| {
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(c.name.as_deref().unwrap_or(&c.domain)).font(theme::strong_font(13.0)).color(p.text));
                                        if c.name.is_some() {
                                            hint(ui, &c.domain);
                                        }
                                    });
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if widgets::toggle(ui, &mut on).changed() {
                                        let _ = app.cmd_tx.send(Cmd::SetFederationNotify { domain: c.domain.clone(), notify: on });
                                    }
                                });
                            });
                        }
                    });
                }
            }
            super::two_factor::card(app, ui);
        });
    });

    // The save bar floats over the page while something is unsaved, and
    // says "Saved" for a moment after.
    let profile_dirty = name.trim() != me.display_name || bio.trim() != saved_bio || !banner.eq_ignore_ascii_case(&saved_banner);
    let note_dirty = note.trim() != app.custom_status.trim();
    let status_dirty = status.as_ref().is_some_and(|s| *s != saved_status);
    let dirty = profile_dirty || note_dirty || status_dirty;
    let just_saved = app.profile_saved_at.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(2500));
    if just_saved {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
    }
    if dirty || app.profile_saving || just_saved {
        let saved = just_saved && !dirty && !app.profile_saving;
        let (reset, save) = frame::save_bar_saved(ui, panel, app.profile_saving, saved, !name.trim().is_empty());
        if save {
            if profile_dirty {
                // Core toasts "profile updated" on success (or an error).
                let _ = app.cmd_tx.send(Cmd::UpdateProfile {
                    display_name: Some(name.trim().to_string()),
                    bio: Some(bio.trim().to_string()),
                    avatar_url: None,
                    banner_color: (!banner.eq_ignore_ascii_case(&saved_banner)).then(|| banner.clone()),
                });
                app.profile_saving = true;
            }
            if note_dirty {
                super::user_panel::save_custom_status(app, note.clone());
            }
            if let Some(s) = status.take().filter(|_| status_dirty) {
                let _ = app.cmd_tx.send(Cmd::SetStatus { status: s.clone() });
                app.store.set_status(s);
            }
            if !profile_dirty {
                app.profile_saved_at = Some(std::time::Instant::now());
            }
        }
        if reset {
            name = me.display_name.clone();
            bio = saved_bio.clone();
            banner = saved_banner.clone();
            note = app.custom_status.clone();
            status = None;
        }
    }
    app.profile_draft = Some(ProfileDraft { name, bio, banner, note, status });
}

/// My account's unsaved edits.
#[derive(Clone)]
pub struct ProfileDraft {
    name: String,
    bio: String,
    banner: String,
    note: String,
    /// `None`: whatever the live status is.
    status: Option<String>,
}

/// The status as a select with its coloured dot (web `user-status`).
fn status_select(ui: &mut Ui, status: &mut String) -> bool {
    let mut changed = false;
    let p = theme::pal();
    let dot_of = |s: &str| if s == "invisible" { p.gray } else { widgets::status_color(Some(s)) };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
    let popup = ui.make_persistent_id("account_status_select");
    let open = ui.memory(|m| m.is_popup_open(popup));
    let border = if open { p.accent } else if resp.hovered() { p.border } else { p.line };
    ui.painter().rect(rect, crate::theme::cr(8), p.rail, egui::Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
    let dot = egui::Rect::from_center_size(egui::pos2(rect.left() + 12.0 + 5.0, rect.center().y), Vec2::splat(10.0));
    ui.painter().rect_filled(dot, crate::theme::cr(3), dot_of(status));
    ui.painter().text(egui::pos2(rect.left() + 32.0, rect.center().y), egui::Align2::LEFT_CENTER, super::status_label(Some(status)), FontId::proportional(14.0), p.text);
    let chevron = if open { icons::CHEVRON_UP } else { icons::CHEVRON_DOWN };
    ui.painter().text(egui::pos2(rect.right() - 20.0, rect.center().y), egui::Align2::CENTER_CENTER, chevron, FontId::proportional(16.0), p.text_faint);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    let anchor = ui.interact(rect, popup.with("anchor"), Sense::hover());
    let w = rect.width();
    egui::popup::popup_below_widget(ui, popup, &anchor, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_width(w - 12.0);
        for s in ["online", "away", "dnd", "invisible"] {
            if ui.add(widgets::MenuItem::new(super::status_label(Some(s))).dot(dot_of(s)).checked(*status == s)).clicked() {
                *status = s.to_string();
                changed = true;
            }
        }
    });
    changed
}

fn pick_avatar(app: &mut DissonanceApp) {
    if let Some(path) = rfd::FileDialog::new().add_filter("image", &["png", "jpg", "jpeg", "gif", "webp"]).pick_file() {
        match std::fs::read(&path) {
            Ok(bytes) => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "avatar.png".into());
                super::avatar_crop::open(app, name, bytes);
            }
            Err(e) => app.toast(ToastKind::Error, tf("settings.account.readFailed", &[("error", &e.to_string())])),
        }
    }
}

/// Settings → Language (web `LanguageSettings.tsx`): "System language" (the
/// default) or one of the nine, each in its own name with the English one
/// under it. Applies at once.
fn language(app: &mut DissonanceApp, ui: &mut Ui) {
    use crate::i18n;
    let p = theme::pal();
    // Each language is named in its own script: load every script's font
    // (once, from the first visit here on).
    if !app.fonts_all_scripts {
        app.fonts_all_scripts = true;
        theme::install_fonts_with(ui.ctx(), i18n::current(), true);
    }
    let choice = app.appearance.language.clone();
    let mut pick: Option<Option<String>> = None;
    card(ui, |ui| {
        let row = |ui: &mut Ui, title: &str, sub: &str, active: bool| -> bool {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
            let fill = if active { p.accent.gamma_multiply(0.15) } else if resp.hovered() { p.hover_bg.gamma_multiply(0.6) } else { egui::Color32::TRANSPARENT };
            ui.painter().rect_filled(r, crate::theme::cr(8), fill);
            if active {
                ui.painter().rect_stroke(r, crate::theme::cr(8), egui::Stroke::new(1.0_f32, p.accent.gamma_multiply(0.6)), egui::StrokeKind::Inside);
                ui.painter().text(egui::pos2(r.right() - 16.0, r.center().y), egui::Align2::CENTER_CENTER, icons::CHECK, egui::FontId::proportional(15.0), p.accent);
            }
            ui.painter().text(egui::pos2(r.left() + 12.0, r.top() + 15.0), egui::Align2::LEFT_CENTER, title, theme::strong_font(14.0), p.text);
            ui.painter().text(egui::pos2(r.left() + 12.0, r.top() + 32.0), egui::Align2::LEFT_CENTER, sub, egui::FontId::proportional(11.5), p.text_faint);
            resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
        };
        let system = i18n::system_language();
        let hint = tf("language.systemHint", &[("device", t("language.deviceSystem")), ("name", i18n::name_of(system))]);
        if row(ui, t("language.system"), &hint, choice.is_none()) {
            pick = Some(None);
        }
        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);
        for (code, name, english) in i18n::LANGUAGES {
            let name = if code == "hi" { i18n::devanagari_display(name) } else { name.to_string() };
            if row(ui, &name, english, choice.as_deref() == Some(code)) {
                pick = Some(Some(code.to_string()));
            }
        }
    });
    hint(ui, t("language.partial"));
    if let Some(next) = pick {
        let mut a = app.appearance.clone();
        a.language = next;
        app.set_appearance(ui.ctx(), a);
    }
}

fn appearance(app: &mut DissonanceApp, ui: &mut Ui) {
    use dissonance_core::config::Density;
    // My themes and the community gallery (`views::themes`). Before taking `a`: picking a theme
    // there saves at once, and a stale copy would put the old one back below.
    card(ui, |ui| super::themes::section(app, ui));
    let mut a = app.appearance.clone();
    let p = theme::pal();

    let mut size_resp = None;
    card(ui, |ui| {
        let mut custom = a.accent.is_some();
        if toggle_row(ui, t("settings.appearance.customAccent"), t("settings.appearance.customAccentHint"), &mut custom) {
            a.accent = custom.then(|| theme::to_hex(theme::accent()));
        }
        if let Some(hex) = a.accent.clone() {
            let mut c = theme::parse_hex(&hex).unwrap_or_else(theme::accent);
            if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque).changed() {
                a.accent = Some(theme::to_hex(c));
            }
        }
        let mut pct = a.font_scale * 100.0;
        ui.horizontal(|ui| {
            field_label(ui, t("settings.appearance.textSize"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("{}%", pct.round() as i32)).font(theme::strong_font(12.0)).color(p.text_muted));
            });
        });
        let r = widgets::fader(ui, &mut pct, 80.0..=140.0, Some(12), true);
        if r.changed() {
            a.font_scale = (pct / 5.0).round() * 5.0 / 100.0;
        }
        size_resp = Some(r);
        field_label(ui, t("settings.appearance.density"));
        widgets::segmented(ui, &mut a.density, &[(Density::Compact, t("settings.appearance.compact")), (Density::Cozy, t("settings.appearance.cozy")), (Density::Roomy, t("settings.appearance.roomy"))]);
    });

    card(ui, |ui| {
        field_label(ui, t("settings.appearance.themeFiles"));
        hint(ui, t("settings.appearance.themeFilesHint"));
        ui.horizontal_wrapped(|ui| {
            if ui.add(Btn::secondary(&format!("{}  {}", icons::FOLDER_OPEN, t("settings.appearance.openFolder")))).clicked() {
                if let Ok(dir) = dissonance_core::config::themes_dir() {
                    let _ = std::fs::create_dir_all(&dir);
                    super::open_path(&dir);
                }
            }
            if ui.add(Btn::secondary(&format!("{}  {}", icons::REFRESH_CW, t("settings.appearance.reload")))).clicked() {
                app.theme_lib = theme::ThemeLibrary::load();
                theme::apply(ui.ctx(), &app.theme_lib, &app.appearance);
            }
        });
    });

    // "Seu Dissonance num arquivo": what this page and Voice set, saved and brought back.
    card(ui, |ui| super::profile_file::card(app, ui));

    let size = size_resp.expect("slider drawn");
    if a != app.appearance {
        if size.dragged() {
            // Live preview while dragging; saved on release.
            theme::apply(ui.ctx(), &app.theme_lib, &a);
            app.appearance = a;
        } else {
            app.set_appearance(ui.ctx(), a);
        }
    } else if size.drag_stopped() {
        let saved = app.appearance.clone();
        dissonance_core::config::update(|c| c.appearance = saved);
    }
}


fn voice(app: &mut DissonanceApp, ui: &mut Ui) {
    use dissonance_core::config::NoiseMode;
    use dissonance_core::audio::AudioDevice;
    let p = theme::pal();
    let mut cfg = app.store.audio_config();
    let before = cfg.clone();
    let (inputs, outputs) = app.audio_devices.get_or_insert_with(dissonance_core::audio::list_devices).clone();

    fn device_combo(ui: &mut Ui, id: &str, devices: &[AudioDevice], current: &mut Option<String>) {
        let shown = current
            .as_ref()
            .and_then(|id| devices.iter().find(|d| &d.id == id))
            .map(|d| d.name.clone())
            .unwrap_or_else(|| t("common.systemDefault").into());
        egui::ComboBox::from_id_salt(id).selected_text(shown).width(ui.available_width()).show_ui(ui, |ui| {
            ui.selectable_value(current, None, t("common.systemDefault"));
            for d in devices {
                ui.selectable_value(current, Some(d.id.clone()), &d.name);
            }
        });
    }

    let mut g = None;
    let mut o = None;
    card(ui, |ui| {
        ui.columns(2, |cols| {
            field_label(&mut cols[0], t("settings.voice.inputDevice"));
            device_combo(&mut cols[0], "mic_device", &inputs, &mut cfg.input_device);
            field_label(&mut cols[1], t("settings.voice.outputDevice"));
            device_combo(&mut cols[1], "speaker_device", &outputs, &mut cfg.output_device);
        });
        if ui.add(Btn::secondary(&format!("{}  {}", icons::REFRESH_CW, t("settings.voice.rescan"))).small()).clicked() {
            app.audio_devices = None;
        }
        ui.add_space(4.0);
        ui.columns(2, |cols| {
            field_label(&mut cols[0], t("settings.voice.inputVolume"));
            let mut gain = cfg.input_gain * 100.0;
            let w = cols[0].available_width();
            g = Some(widgets::volume_pill(&mut cols[0], "input_gain", &mut gain, 300.0, w));
            cfg.input_gain = gain / 100.0;
            field_label(&mut cols[1], t("settings.voice.outputVolume"));
            let mut vol = cfg.output_volume * 100.0;
            let w = cols[1].available_width();
            o = Some(widgets::volume_pill(&mut cols[1], "output_volume", &mut vol, 200.0, w));
            cfg.output_volume = vol / 100.0;
        });
        ui.add_space(4.0);
        field_label(ui, t("settings.voice.micTest"));
        let level = app.store.audio_level.get();
        let in_voice = app.store.voice_session().is_some();
        if in_voice {
            // Joining a call takes the devices over; the test pipeline is gone.
            app.mic_testing = false;
        }
        level_meter(ui, level);
        if in_voice || app.mic_testing {
            crate::widgets::repaint_in(ui.ctx(), std::time::Duration::from_millis(50));
        }
        if !in_voice {
            ui.horizontal(|ui| {
                let (label, kind) = if app.mic_testing {
                    (format!("{}  {}", icons::MIC_OFF, t("settings.voice.stopTest")), Kind::Danger)
                } else {
                    (format!("{}  {}", icons::MIC, t("settings.voice.testMic")), Kind::Primary)
                };
                if ui.add(Btn::new(&label, kind).small()).clicked() {
                    app.mic_testing = !app.mic_testing;
                    let _ = app.cmd_tx.send(Cmd::MicTest { on: app.mic_testing });
                }
                if app.mic_testing {
                    hint(ui, t("settings.voice.saySomething"));
                }
            });
        }
    });

    let mut s = None;
    card(ui, |ui| {
        field_label(ui, t("settings.voice.noiseSuppression"));
        let mut mode = cfg.noise_mode();
        let ai = format!("{}  {}", icons::SPARKLES, t("settings.voice.noise.ai"));
        if widgets::segmented(ui, &mut mode, &[(NoiseMode::Ai, ai.as_str()), (NoiseMode::Standard, t("settings.voice.noise.standard")), (NoiseMode::Off, t("settings.voice.noise.off"))]) {
            cfg.set_noise_mode(mode);
        }
        hint(ui, t(match cfg.noise_mode() {
            NoiseMode::Ai => "settings.voice.noise.aiHint",
            NoiseMode::Standard => "settings.voice.noise.standardHint",
            NoiseMode::Off => "settings.voice.noise.offHint",
        }));
        ui.add_space(4.0);
        field_label(ui, t("settings.voice.processing"));
        toggle_row(ui, t("settings.voice.echo"), t("settings.voice.echoHint"), &mut cfg.echo_cancellation);
        toggle_row(ui, t("settings.voice.agc"), t("settings.voice.agcHint"), &mut cfg.auto_gain_control);
    });

    card(ui, |ui| {
        field_label(ui, t("settings.voice.camera"));
        toggle_row(
            ui,
            t("settings.voice.blur"),
            t("settings.voice.blurHint"),
            &mut cfg.camera_blur,
        );
    });

    // Push-to-talk and the call's shortcuts.
    use dissonance_core::keys::Action;
    // On Wayland the desktop has the last word on the key: say which one it bound.
    let desktop_key = |action: Action| dissonance_core::keys::portal_key(action).map(|key| tf("settings.voice.keyDesktop", &[("key", &key)]));
    let mut d = None;
    card(ui, |ui| {
        use dissonance_core::keys::InputMode;
        field_label(ui, t("settings.voice.inputMode"));
        let options = [(InputMode::VoiceActivity, t("settings.voice.inputMode.voice")), (InputMode::PushToTalk, t("settings.voice.inputMode.ptt"))];
        widgets::segmented(ui, &mut cfg.input_mode, &options);
        if cfg.input_mode == InputMode::PushToTalk {
            hint(ui, t("settings.voice.inputMode.pttHint"));
            ui.add_space(4.0);
            key_row(app, ui, t("settings.voice.pttKey"), &desktop_key(Action::Talk).unwrap_or_else(|| t("settings.voice.keyTypes").into()), "ptt_key", &mut cfg.ptt_key, false);
            if cfg.ptt_key.is_none() {
                ui.label(RichText::new(t("settings.voice.pttNoKey")).size(12.0).color(p.yellow));
            }
            ui.add_space(4.0);
            let mut ms = cfg.ptt_release_ms as f32;
            ui.horizontal(|ui| {
                field_label(ui, t("settings.voice.releaseDelay"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{} ms", ms.round() as i32)).font(theme::strong_font(12.0)).color(p.text_muted));
                });
            });
            let r = widgets::fader(ui, &mut ms, 0.0..=dissonance_core::keys::MAX_RELEASE_MS as f32, Some(10), true);
            // Steps of 10 ms.
            cfg.ptt_release_ms = ((ms / 10.0).round() * 10.0) as u32;
            d = Some(r);
            hint(ui, t("settings.voice.releaseDelayHint"));
        } else {
            hint(ui, t("settings.voice.inputMode.voiceHint"));
        }
    });

    card(ui, |ui| {
        field_label(ui, t("settings.voice.shortcuts"));
        key_row(app, ui, t("settings.voice.muteKey"), &desktop_key(Action::Mute).unwrap_or_default(), "mute_key", &mut cfg.mute_key, true);
        key_row(app, ui, t("settings.voice.deafenKey"), &desktop_key(Action::Deafen).unwrap_or_default(), "deafen_key", &mut cfg.deafen_key, true);
        if dissonance_core::keys::needs_permission() {
            keys_permission(ui);
            return;
        }
        hint(
            ui,
            t(if dissonance_core::keys::global() {
                "settings.voice.keysGlobal"
            } else if dissonance_core::keys::wayland() {
                "settings.voice.keysWayland"
            } else {
                "settings.voice.keysWindowOnly"
            }),
        );
    });

    // With push-to-talk the key decides when the mic opens, not the sensitivity.
    if !cfg.push_to_talk() {
    card(ui, |ui| {
        field_label(ui, t("settings.voice.sensitivity"));
        toggle_row(
            ui,
            t("settings.voice.autoSensitivity"),
            t("settings.voice.autoSensitivityHint"),
            &mut cfg.auto_sensitivity,
        );
        if !cfg.auto_sensitivity {
            let mut db = cfg.sensitivity_db;
            ui.horizontal(|ui| {
                field_label(ui, t("settings.voice.threshold"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{} dB", db.round() as i32)).font(theme::strong_font(12.0)).color(p.text_muted));
                });
            });
            let r = widgets::fader(ui, &mut db, -100.0..=-30.0, Some(14), true);
            cfg.sensitivity_db = db.round();
            s = Some(r);
            hint(ui, t(if db <= -100.0 { "settings.voice.thresholdOff" } else { "settings.voice.thresholdHint" }));
        }
    });
    }

    card(ui, |ui| {
        use dissonance_core::config::VoiceQuality;
        field_label(ui, t("settings.voice.quality"));
        // The name on the button, the bitrate and trade-off under it.
        let text = |q: VoiceQuality| match q {
            VoiceQuality::Standard => ("settings.voice.quality.standard", "settings.voice.quality.standardHint"),
            VoiceQuality::High => ("settings.voice.quality.high", "settings.voice.quality.highHint"),
            VoiceQuality::Music => ("settings.voice.quality.music", "settings.voice.quality.musicHint"),
        };
        let options: Vec<_> = VoiceQuality::ALL.iter().map(|q| (*q, t(text(*q).0))).collect();
        let mut q = app.store.voice_quality();
        if widgets::segmented(ui, &mut q, &options) {
            let _ = app.cmd_tx.send(Cmd::SetVoiceQuality { quality: q });
            app.store.set_voice_quality(q);
        }
        hint(ui, t(text(q).1));
        hint(ui, t("settings.voice.qualityApplies"));
    });

    card(ui, |ui| {
        field_label(ui, t("settings.voice.callPanel"));
        toggle_row(ui, t("settings.voice.voiceStrip"), t("settings.voice.voiceStripHint"), &mut cfg.show_voice_wave);
        // Over the screen: only where there is an overlay.
        if crate::game_overlay::supported() {
            ui.add_space(6.0);
            toggle_row(ui, t("settings.voice.arrivals"), t("settings.voice.arrivalsHint"), &mut cfg.arrival_notice);
        }
    });

    // Who may draw on my lives (from the start of each one), and the overlay.
    card(ui, |ui| {
        use dissonance_core::models::DrawPolicy;
        field_label(ui, t("settings.voice.drawTitle"));
        hint(ui, t("settings.voice.drawIntro"));
        let live = app.store.live_settings();
        let (mut policy, mut fade, mut overlay) = (live.draw_policy, live.draw_fade, live.draw_overlay);
        let options = [
            (DrawPolicy::All, t("settings.voice.drawAll")),
            (DrawPolicy::Laser, t("settings.voice.drawLaser")),
            (DrawPolicy::Off, t("settings.voice.drawOff")),
        ];
        let mut changed = widgets::segmented(ui, &mut policy, &options);
        hint(ui, t(match policy {
            DrawPolicy::All => "settings.voice.drawAllHint",
            DrawPolicy::Laser => "settings.voice.drawLaserHint",
            DrawPolicy::Off => "settings.voice.drawOffHint",
        }));
        // Only the pen leaves ink that stays: with "laser only" or "nobody" there is nothing to time.
        if policy == DrawPolicy::All {
            use super::user_panel::{fade_hint, fade_label};
            use dissonance_core::models::DRAW_FADES;
            ui.add_space(10.0);
            field_label(ui, t("settings.voice.drawFade"));
            let labels: Vec<String> = DRAW_FADES.iter().map(|f| fade_label(*f)).collect();
            let options: Vec<(u32, &str)> = DRAW_FADES.iter().copied().zip(labels.iter().map(String::as_str)).collect();
            changed |= widgets::segmented(ui, &mut fade, &options);
            hint(ui, &fade_hint(fade));
        }
        // The drawings over the shared screen exist only on Windows.
        if cfg!(windows) {
            ui.add_space(4.0);
            changed |= toggle_row(ui, t("settings.voice.drawOverlay"), t("settings.voice.drawOverlayHint"), &mut overlay);
        }
        if changed {
            let mut next = live;
            next.draw_policy = policy;
            next.draw_fade = fade;
            next.draw_overlay = overlay;
            app.store.set_live_settings(next);
            let _ = app.cmd_tx.send(Cmd::SetDrawDefaults { policy, fade, overlay });
        }
    });

    let (g, o) = (g.expect("drawn"), o.expect("drawn"));
    let s_dragged = s.as_ref().is_some_and(|r| r.dragged()) || d.as_ref().is_some_and(|r| r.dragged());
    let s_stopped = s.as_ref().is_some_and(|r| r.drag_stopped()) || d.as_ref().is_some_and(|r| r.drag_stopped());
    if cfg != before {
        app.store.set_audio_config(cfg.clone());
        // Sliders persist on release; everything else immediately.
        if !(g.dragged() || o.dragged() || s_dragged) {
            let _ = app.cmd_tx.send(Cmd::SetAudioConfig { config: cfg });
        }
    } else if g.drag_stopped() || o.drag_stopped() || s_stopped {
        let _ = app.cmd_tx.send(Cmd::SetAudioConfig { config: cfg });
    }
}

// ---------------------------------------------------------------------------
// Sounds (web `SoundSettings`)
// ---------------------------------------------------------------------------

/// The text of a key built at run time (events, groups, packs, sources).
fn tk(key: &str) -> String {
    crate::i18n::lookup(key).map(str::to_string).unwrap_or_else(|| key.to_string())
}

/// A built-in sound's name: the source's own, or ours in the translations.
fn sound_name(id: &str) -> String {
    match dissonance_core::cues::builtin(id).and_then(|s| s.name.clone()) {
        Some(name) => name,
        None => tk(&format!("settings.sounds.names.{id}")),
    }
}

/// What a pack's play key plays: someone arriving, a message, a mention.
const PACK_SAMPLE: [dissonance_core::cues::SoundEvent; 3] =
    [dissonance_core::cues::SoundEvent::PersonJoin, dissonance_core::cues::SoundEvent::Message, dissonance_core::cues::SoundEvent::Mention];

/// Settings › Sounds (web `SoundSettings`): "sound effects" on this computer, the overall
/// volume, the pack, every event's sound, volume and on/off, and my own sounds. All but the
/// first live in the account (`Cmd::SetSoundSettings`): a change shows at once, a volume is
/// saved when let go.
fn sounds(app: &mut DissonanceApp, ui: &mut Ui) {
    use dissonance_core::cues;
    let mut view = app.store.app_sounds();
    let before = view.settings.clone();
    let (mut dragging, mut released) = (false, false);

    let mut cfg = app.store.audio_config();
    let was_on = cfg.ui_sounds;
    card(ui, |ui| {
        toggle_row(ui, t("settings.sounds.effects"), t("settings.sounds.effectsHint"), &mut cfg.ui_sounds);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(t("settings.sounds.volume")).font(theme::strong_font(14.0)).color(theme::text()));
                hint(ui, t("settings.sounds.volumeHint"));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut v = view.settings.volume() * 100.0;
                let r = widgets::volume_pill(ui, "sounds-volume", &mut v, 100.0, 224.0);
                dragging |= r.dragged();
                released |= r.drag_stopped();
                if (v / 100.0 - view.settings.volume()).abs() > f32::EPSILON {
                    view.settings.volume = Some((v / 100.0).clamp(0.0, 1.0));
                }
            });
        });
    });
    if cfg.ui_sounds != was_on {
        app.store.set_audio_config(cfg.clone());
        let _ = app.cmd_tx.send(Cmd::SetAudioConfig { config: cfg });
    }

    pack_picker(app, ui, &mut view);

    for (group, events) in cues::GROUPS {
        card(ui, |ui| {
            field_label(ui, &tk(&format!("settings.sounds.groups.{group}")));
            ui.add_space(2.0);
            for (i, event) in events.iter().enumerate() {
                if i > 0 {
                    widgets::hline(ui);
                }
                sound_row(app, ui, &mut view, *event, &mut dragging, &mut released);
            }
        });
    }

    own_sounds(app, ui, &view);

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let customized = !view.settings.events.is_empty();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = format!("{}  {}", icons::ROTATE_CCW, t("settings.sounds.resetAll"));
            if ui.add_enabled(customized, Btn::secondary(&label)).clicked() {
                view.settings.events.clear();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                ui.add(egui::Label::new(RichText::new(t("settings.sounds.credits")).size(11.0).color(theme::text_faint())).wrap_mode(egui::TextWrapMode::Wrap));
            });
        });
    });

    if view.settings != before {
        app.store.set_app_sounds(view.clone());
        if !dragging {
            let _ = app.cmd_tx.send(Cmd::SetSoundSettings { settings: view.settings });
        }
    } else if released {
        let _ = app.cmd_tx.send(Cmd::SetSoundSettings { settings: view.settings });
    }
}

/// The five packs as cards in a grid (web `PackPicker`): the chosen one in the accent, each
/// with a key to hear it.
fn pack_picker(app: &mut DissonanceApp, ui: &mut Ui, view: &mut dissonance_core::cues::SoundsView) {
    use dissonance_core::cues;
    let p = theme::pal();
    card(ui, |ui| {
        ui.label(RichText::new(t("settings.sounds.pack")).font(theme::strong_font(14.0)).color(theme::text()));
        hint(ui, t("settings.sounds.packHint"));
        ui.add_space(10.0);
        let current = view.settings.pack().to_string();
        let gap = 8.0;
        let w = ((ui.available_width() - 2.0 * gap) / 3.0).floor();
        for row in cues::PACKS.chunks(3) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for pack in row {
                    let chosen = *pack == current;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 84.0), Sense::click());
                    let fill = if chosen {
                        p.accent.gamma_multiply(0.12)
                    } else if resp.hovered() {
                        p.surface
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let stroke = if chosen { p.accent } else { p.line };
                    ui.painter().rect(rect, theme::cr(8), fill, egui::Stroke::new(1.0_f32, stroke), egui::StrokeKind::Inside);
                    let name = tk(&format!("settings.sounds.packs.{pack}.name"));
                    ui.painter().text(rect.left_top() + Vec2::new(13.0, 13.0), egui::Align2::LEFT_TOP, name, theme::strong_font(14.0), p.text);
                    let desc = tk(&format!("settings.sounds.packs.{pack}.description"));
                    let galley = ui.painter().layout(desc, FontId::proportional(12.0), p.text_muted, w - 26.0 - 34.0);
                    ui.painter().galley(rect.left_top() + Vec2::new(13.0, 36.0), galley, p.text_muted);
                    let play_rect = egui::Rect::from_min_size(rect.right_top() + Vec2::new(-40.0, 9.0), Vec2::splat(30.0));
                    // Drawn by hand: `ui.put` would move the row's cursor and close the gap.
                    let play = ui.interact(play_rect, ui.id().with(("pack-play", *pack)), Sense::click()).tip(t("settings.sounds.play"));
                    if play.hovered() {
                        ui.painter().rect_filled(play_rect, theme::cr(8), p.surface);
                    }
                    let icon_color = if play.hovered() { p.text } else { p.text_faint };
                    ui.painter().text(play_rect.center(), egui::Align2::CENTER_CENTER, icons::PLAY, FontId::proportional(15.0), icon_color);
                    if play.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        let (store, pack) = (app.store.clone(), pack.to_string());
                        let _ = std::thread::Builder::new().name("pack-preview".into()).spawn(move || {
                            for (i, event) in PACK_SAMPLE.into_iter().enumerate() {
                                if i > 0 {
                                    std::thread::sleep(std::time::Duration::from_millis(700));
                                }
                                store.preview_sound(&format!("builtin:{}", cues::pack_sound(&pack, event).0), event);
                            }
                        });
                    } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        view.settings.pack = Some(pack.to_string());
                    }
                }
            });
            ui.add_space(gap);
        }
    });
}

/// One event (web `EventRow`): on/off, its name, the sound, its volume, a key to hear it and
/// one to put it back as the pack has it.
fn sound_row(
    app: &mut DissonanceApp,
    ui: &mut Ui,
    view: &mut dissonance_core::cues::SoundsView,
    event: dissonance_core::cues::SoundEvent,
    dragging: &mut bool,
    released: &mut bool,
) {
    use dissonance_core::cues::EventSetting;
    let p = theme::pal();
    let name = tk(&format!("settings.sounds.events.{}", event.key()));
    let customized = view.settings.event(event).is_some();
    let mut enabled = view.settings.enabled(event);
    ui.horizontal(|ui| {
        ui.set_min_height(36.0);
        ui.spacing_mut().item_spacing.x = 10.0;
        if widgets::toggle(ui, &mut enabled).changed() {
            view.settings.set_event(event, Some(EventSetting { enabled: Some(enabled), ..Default::default() }));
        }
        // The controls on the right take 208 + 160 + 30 + 30 and their gaps.
        let name_w = (ui.available_width() - 470.0).max(80.0);
        let (r, _) = ui.allocate_exact_size(Vec2::new(name_w, 24.0), Sense::hover());
        let color = if enabled { p.text } else { p.text_faint };
        let g = widgets::elided(ui, &name, FontId::proportional(14.0), color, name_w);
        ui.painter().galley(egui::pos2(r.left(), r.center().y - g.size().y / 2.0), g, color);

        if let Some(choice) = sound_picker(ui, event, view) {
            match choice {
                None => view.settings.clear_event_sound(event),
                Some(reference) => {
                    app.store.preview_sound(&reference, event);
                    view.settings.set_event(event, Some(EventSetting { sound: Some(reference), ..Default::default() }));
                }
            }
        }
        let mut vol = view.settings.event_volume(event) * 100.0;
        let resp = widgets::volume_pill(ui, ("sound-volume", event.key()), &mut vol, 100.0, 160.0);
        *dragging |= resp.dragged();
        *released |= resp.drag_stopped();
        if (vol / 100.0 - view.settings.event_volume(event)).abs() > f32::EPSILON {
            view.settings.set_event(event, Some(EventSetting { volume: Some((vol / 100.0).clamp(0.0, 1.0)), ..Default::default() }));
        }
        if ui.add(widgets::IconButton::new(icons::PLAY, t("settings.sounds.play")).size(30.0, 15.0)).clicked() {
            app.store.preview_event(event);
        }
        let reset = ui.add_enabled(customized, widgets::IconButton::new(icons::ROTATE_CCW, t("settings.sounds.reset")).size(30.0, 15.0));
        if reset.clicked() {
            view.settings.set_event(event, None);
        }
    });
}

/// An event's sound (web: a select with groups): the pack's, one of mine, or any built-in
/// one, under its source. Returns the choice: `None` for the pack's.
fn sound_picker(ui: &mut Ui, event: dissonance_core::cues::SoundEvent, view: &dissonance_core::cues::SoundsView) -> Option<Option<String>> {
    use dissonance_core::cues;
    let p = theme::pal();
    let width = 208.0;
    let picked = view.settings.event(event).and_then(|e| e.sound.clone()).filter(|r| cues::source_of(r, &view.sounds).is_some());
    let pack_label = tf("settings.sounds.packDefault", &[("sound", &sound_name(cues::pack_sound(view.settings.pack(), event).0))]);
    let label_of = |reference: &str| match reference.strip_prefix("builtin:") {
        Some(id) => sound_name(id),
        None => view.sounds.iter().find(|s| Some(s.id.as_str()) == reference.strip_prefix("custom:")).map(|s| s.name.clone()).unwrap_or_default(),
    };
    let current = picked.as_deref().map(label_of).unwrap_or_else(|| pack_label.clone());

    // The trigger: the same field as `widgets::dropdown`.
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
    let popup = ui.make_persistent_id(("sound-picker", event.key()));
    let open = ui.memory(|m| m.is_popup_open(popup));
    let border = if open { p.accent } else if resp.hovered() { p.border } else { p.line };
    ui.painter().rect(rect, theme::cr(8), p.rail, egui::Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
    let g = widgets::elided(ui, &current, FontId::proportional(13.0), p.text, width - 44.0);
    ui.painter().galley(egui::pos2(rect.left() + 12.0, rect.center().y - g.size().y / 2.0), g, p.text);
    let chevron = if open { icons::CHEVRON_UP } else { icons::CHEVRON_DOWN };
    ui.painter().text(egui::pos2(rect.right() - 20.0, rect.center().y), egui::Align2::CENTER_CENTER, chevron, FontId::proportional(15.0), p.text_faint);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tf("settings.sounds.soundOf", &[("name", &tk(&format!("settings.sounds.events.{}", event.key())))])).clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }

    let anchor = ui.interact(rect, popup.with("anchor"), Sense::hover());
    let mut choice = None;
    egui::popup::popup_below_widget(ui, popup, &anchor, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_width(width + 40.0);
        ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            if ui.add(widgets::MenuItem::new(&pack_label).checked(picked.is_none())).clicked() {
                choice = Some(None);
            }
            if !view.sounds.is_empty() {
                widgets::menu_heading(ui, t("settings.sounds.own.title"));
                for s in &view.sounds {
                    let reference = format!("custom:{}", s.id);
                    if ui.add(widgets::MenuItem::new(&s.name).checked(picked.as_deref() == Some(reference.as_str()))).clicked() {
                        choice = Some(Some(reference));
                    }
                }
            }
            for source in cues::SOURCES {
                widgets::menu_heading(ui, &tk(&format!("settings.sounds.sources.{source}")));
                for s in cues::builtin_sounds().filter(|s| s.source == source) {
                    let reference = format!("builtin:{}", s.id);
                    if ui.add(widgets::MenuItem::new(&sound_name(&s.id)).checked(picked.as_deref() == Some(reference.as_str()))).clicked() {
                        choice = Some(Some(reference));
                    }
                }
            }
        });
    });
    choice
}

/// My own sounds (web `OwnSounds`): add one (checked here first: size, length, that it is
/// audio), hear, rename and delete them. They live in the account.
fn own_sounds(app: &mut DissonanceApp, ui: &mut Ui, view: &dissonance_core::cues::SoundsView) {
    let seconds = dissonance_core::cues::OWN_MAX_SECS.to_string();
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.set_max_width(ui.available_width() - 160.0);
                ui.label(RichText::new(t("settings.sounds.own.title")).font(theme::strong_font(14.0)).color(theme::text()));
                hint(ui, &tf("settings.sounds.own.hint", &[("seconds", &seconds)]));
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                let full = view.sounds.len() >= view.limits.max_sounds;
                let label = format!("{}  {}", icons::UPLOAD, t("settings.sounds.own.add"));
                if ui.add_enabled(!full, Btn::primary(&label)).clicked() {
                    add_own_sound(app, view.limits.max_bytes);
                }
            });
        });
        ui.add_space(6.0);
        if view.sounds.is_empty() {
            hint(ui, t("settings.sounds.own.empty"));
        }
        for (i, sound) in view.sounds.iter().enumerate() {
            if i > 0 {
                widgets::hline(ui);
            }
            own_sound_row(app, ui, sound);
        }
        ui.add_space(4.0);
        let count = tf("settings.sounds.own.count", &[("used", &view.sounds.len().to_string()), ("max", &view.limits.max_sounds.to_string())]);
        ui.label(RichText::new(count).size(11.0).color(theme::text_faint()));
    });
}

fn own_sound_row(app: &mut DissonanceApp, ui: &mut Ui, sound: &dissonance_core::cues::OwnSound) {
    ui.horizontal(|ui| {
        ui.set_min_height(38.0);
        if ui.add(widgets::IconButton::new(icons::PLAY, t("settings.sounds.play")).size(30.0, 15.0)).clicked() {
            app.store.preview_sound(&format!("custom:{}", sound.id), dissonance_core::cues::SoundEvent::Message);
        }
        // The name, edited in place: saved when the field is left with a new name.
        let id = egui::Id::new(("own-sound-name", &sound.id));
        let mut name = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| sound.name.clone());
        let field_w = (ui.available_width() - 110.0).max(120.0);
        let resp = ui.add_sized(
            Vec2::new(field_w, 28.0),
            egui::TextEdit::singleline(&mut name).char_limit(32).frame(false).vertical_align(Align::Center).font(FontId::proportional(14.0)).hint_text(t("settings.sounds.own.name")),
        );
        if resp.lost_focus() {
            let trimmed = name.trim().to_string();
            if !trimmed.is_empty() && trimmed != sound.name {
                let _ = app.cmd_tx.send(Cmd::RenameAppSound { id: sound.id.clone(), name: trimmed });
            }
            ui.data_mut(|d| d.remove::<String>(id));
        } else if resp.has_focus() {
            ui.data_mut(|d| d.insert_temp(id, name));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let tip = tf("settings.sounds.own.delete", &[("name", &sound.name)]);
            if ui.add(widgets::IconButton::new(icons::TRASH_2, &tip).size(30.0, 15.0)).clicked() {
                let _ = app.cmd_tx.send(Cmd::DeleteAppSound { id: sound.id.clone() });
            }
            let kb = format!("{} KB", (sound.size / 1024).max(1));
            ui.label(RichText::new(kb).size(11.0).color(theme::text_faint()));
        });
    });
}

/// Picks a file and, if it can be a sound (size, length, audio at all), sends it to the account.
fn add_own_sound(app: &mut DissonanceApp, max_bytes: u64) {
    use dissonance_core::cues::{self, CustomError};
    let Some(path) = rfd::FileDialog::new().add_filter(t("settings.sounds.own.title"), &["mp3", "ogg", "wav"]).pick_file() else { return };
    let seconds = cues::OWN_MAX_SECS.to_string();
    let fail = |app: &mut DissonanceApp, key: &'static str| {
        app.toast_detail(ToastKind::Error, t("settings.sounds.own.uploadFailed"), tf(key, &[("seconds", &seconds)]));
    };
    let Ok(bytes) = std::fs::read(&path) else { return fail(app, "settings.sounds.own.errors.unreadable") };
    if bytes.len() as u64 > max_bytes {
        return fail(app, "settings.sounds.own.errors.sound_too_large");
    }
    match cues::prepare_own(bytes.clone()) {
        Err(CustomError::TooBig) => fail(app, "settings.sounds.own.errors.sound_too_large"),
        Err(CustomError::TooLong) => fail(app, "settings.sounds.own.errors.tooLong"),
        Err(CustomError::Unreadable) => fail(app, "settings.sounds.own.errors.unreadable"),
        Ok(_) => {
            let stem = path.file_stem().map(|s| s.to_string_lossy().trim().chars().take(32).collect::<String>()).unwrap_or_default();
            let name = if stem.is_empty() { t("settings.sounds.own.defaultName").to_string() } else { stem };
            let _ = app.cmd_tx.send(Cmd::AddAppSound { name, bytes });
        }
    }
}

fn activity(app: &mut DissonanceApp, ui: &mut Ui) {
    card(ui, |ui| {
        let mut game = app.store.game_enabled();
        if toggle_row(
            ui,
            t("settings.games.show"),
            t("settings.games.detectHint"),
            &mut game,
        ) {
            let _ = app.cmd_tx.send(Cmd::SetShowGameActivity { value: game });
            app.store.set_game_enabled(game);
            dissonance_core::config::update(|c| c.show_game_activity = game);
        }
        if let Some(name) = app.store.game().filter(|_| game) {
            ui.label(RichText::new(format!("{}  {}", icons::GAMEPAD_2, tf("settings.games.nowPlaying", &[("name", &name)]))).color(theme::green()));
        }
        // WoW: Forever lives on Windows; the addon shows the character.
        if cfg!(windows) && game {
            ui.add_space(8.0);
            // Read from disk once, then kept in memory while the page shows.
            let id = egui::Id::new("settings_wow_addon");
            let mut addon = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or_else(|| dissonance_core::config::Config::load().wow_addon);
            if toggle_row(ui, t("settings.games.wowAddon"), t("settings.games.wowAddonHint"), &mut addon) {
                dissonance_core::config::update(|c| c.wow_addon = addon);
            }
            ui.data_mut(|d| d.insert_temp(id, addon));
        }
    });
    // WoW Forever's status in the rail (opt-in; web: the card with the game's icon).
    if let Some(mut me) = app.store.me() {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                let (icon, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                egui::Image::new(super::game_card::wow_badge()).paint_at(ui, icon);
                ui.add_space(4.0);
                let mut on = me.show_wow_status;
                if toggle_row(ui, t("settings.games.wowStatus"), t("settings.games.wowStatusHint"), &mut on) {
                    let _ = app.cmd_tx.send(Cmd::SetShowWowStatus { value: on });
                    // Shown at once; the server's answer confirms it.
                    me.show_wow_status = on;
                    app.store.set_me(me);
                    let key = if on { "settings.games.wowStatusOn" } else { "settings.games.wowStatusOff" };
                    app.toast(ToastKind::Success, t(key));
                }
            });
        });
    }
    // How it works (web).
    card(ui, |ui| {
        field_label(ui, t("settings.games.howItWorks"));
        for key in ["settings.games.how1", "settings.games.how2", "settings.games.how3"] {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new("•").size(13.0).color(theme::text_muted()));
                ui.add(egui::Label::new(RichText::new(t(key)).size(13.0).color(theme::text_muted())).wrap_mode(egui::TextWrapMode::Wrap));
            });
        }
    });
    card(ui, |ui| {
        let mut notify = app.store.notifications_enabled();
        if toggle_row(ui, t("settings.activity.notifications"), t("settings.activity.notificationsHint"), &mut notify) {
            app.store.set_notifications_enabled(notify);
            dissonance_core::config::update(|c| c.notifications = notify);
        }
    });
    // History: what it is on the left, the red key on the right (web).
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.allocate_ui(Vec2::new(ui.available_width() - 180.0, 0.0), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(t("settings.games.history")).font(theme::strong_font(14.0)).color(theme::text()));
                    hint(ui, t("settings.games.historyHint"));
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let red = crate::theme::pal().text_danger;
                let label = format!("{}  {}", icons::TRASH_2, t("settings.games.clearHistory"));
                let g = ui.painter().layout_no_wrap(label, theme::strong_font(14.0), red);
                let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 24.0, 36.0), Sense::click());
                let on = resp.hovered();
                ui.painter().rect_filled(r, crate::theme::cr(8), if on { crate::theme::pal().red } else { red.gamma_multiply(0.1) });
                ui.painter().galley_with_override_text_color(r.center() - g.size() / 2.0, g, if on { egui::Color32::WHITE } else { red });
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    let _ = app.cmd_tx.send(Cmd::ClearGames);
                }
            });
        });
    });

    card(ui, |ui| {
        field_label(ui, t("settings.activity.desktopApp"));
        if cfg!(windows) {
            let mut on = app.hub.close_to_tray();
            if toggle_row(ui, t("settings.activity.closeToTray"), t("settings.activity.closeToTrayHint"), &mut on) {
                app.hub.set_close_to_tray(on);
                dissonance_core::config::update(|c| c.close_to_tray = on);
            }
        }
        // Controle remoto: off unless turned on here (Windows and macOS, where it can be controlled).
        if dissonance_core::remote_input::supported() {
            let mut on = dissonance_core::remote_control::allowed();
            if toggle_row(ui, t("control.setting"), t("control.settingHint"), &mut on) {
                let _ = app.cmd_tx.send(dissonance_core::Cmd::Control(dissonance_core::cmd::ControlCmd::SetAllowed(on)));
            }
            // A Mac also has to be told, in its own settings, that the app may press things.
            let ask = on && dissonance_core::remote_input::needs_permission();
            let asked = ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default(egui::Id::new("control_permission")), ask));
            if ask {
                ui.add_space(4.0);
                hint(ui, t("control.macPermission"));
                ui.add_space(4.0);
                if ui.add(Btn::secondary(t("settings.voice.keysMacOpen")).small()).clicked() {
                    dissonance_core::remote_input::ask_permission();
                }
            } else if asked && on {
                // Allowed just now: a live already running says it can be controlled.
                let _ = app.cmd_tx.send(dissonance_core::Cmd::Control(dissonance_core::cmd::ControlCmd::SetAllowed(true)));
            }
            let log = app.store.control_view(|c| c.log.clone());
            if !log.is_empty() {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(t("control.logTitle")).size(12.0).color(theme::pal().text_muted));
                for entry in log.iter().rev().take(5) {
                    let when = |ms: u64| chrono::DateTime::from_timestamp_millis(ms as i64).map(|d| d.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string()).unwrap_or_default();
                    let line = match entry.ended {
                        Some(end) => tf("control.logLine", &[("name", &entry.name), ("from", &when(entry.started)), ("to", &when(end))]),
                        None => tf("control.logNow", &[("name", &entry.name), ("from", &when(entry.started))]),
                    };
                    ui.label(egui::RichText::new(line).size(12.0).color(theme::pal().text_faint));
                }
            }
        }
        if crate::autostart::supported() {
            let mut on = crate::autostart::is_enabled();
            if toggle_row(ui, t("settings.activity.autostart"), t("settings.activity.autostartHint"), &mut on) {
                if let Err(e) = crate::autostart::set(on) {
                    app.toast_detail(ToastKind::Error, t("settings.activity.autostart"), e.to_string());
                }
            }
        }
    });
}

/// macOS shows the app only some keys until the person allows the rest: which, and the way there.
fn keys_permission(ui: &mut Ui) {
    hint(ui, t("settings.voice.keysMac"));
    ui.add_space(4.0);
    if ui.add(Btn::secondary(t("settings.voice.keysMacOpen")).small()).clicked() {
        dissonance_core::keys::ask_permission();
    }
}

/// The overlay over games (`game_overlay.rs`): on or off, when it shows, where, and how
/// it looks, with the widget itself drawn on a small screen as it will be.
fn overlay(app: &mut DissonanceApp, ui: &mut Ui) {
    use dissonance_core::config::{OverlayConfig, OverlaySize, OverlayWhen, OverlayWho};
    if !crate::game_overlay::supported() {
        card(ui, |ui| hint(ui, t("overlay.unsupported")));
        // The sounds' keys don't need the overlay: they work wherever keys are seen
        // outside the window.
        sound_keys(app, ui);
        return;
    }
    let before = app.game_overlay.config();
    let mut cfg = before;
    // Linux with no compositor running: nothing is see-through, the overlay shows on black.
    if !crate::game_overlay::see_through() {
        card(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new(icons::TRIANGLE_ALERT).size(15.0).color(theme::pal().text_warning));
                ui.add(egui::Label::new(RichText::new(t("overlay.noCompositor")).size(13.0).color(theme::text_muted())).wrap_mode(egui::TextWrapMode::Wrap));
            });
        });
    }
    card(ui, |ui| {
        toggle_row(ui, t("overlay.enable"), t("overlay.enableHint"), &mut cfg.enabled);
    });
    card(ui, |ui| {
        field_label(ui, t("overlay.when"));
        widgets::segmented(ui, &mut cfg.show, &[(OverlayWhen::Game, t("overlay.whenGame")), (OverlayWhen::Call, t("overlay.whenCall"))]);
        hint(ui, t(if cfg.show == OverlayWhen::Game { "overlay.whenGameHint" } else { "overlay.whenCallHint" }));
    });
    overlay_rules(app, ui);
    card(ui, |ui| {
        field_label(ui, t("overlay.position"));
        overlay_screen(app, ui, &mut cfg);
        hint(ui, t("overlay.positionHint"));
    });
    card(ui, |ui| {
        field_label(ui, t("overlay.who"));
        widgets::segmented(ui, &mut cfg.who, &[(OverlayWho::Everyone, t("overlay.whoEveryone")), (OverlayWho::Speaking, t("overlay.whoSpeaking"))]);
        ui.add_space(6.0);
        toggle_row(ui, t("overlay.names"), t("overlay.namesHint"), &mut cfg.names);
        ui.add_space(6.0);
        field_label(ui, t("overlay.size"));
        widgets::segmented(ui, &mut cfg.size, &[(OverlaySize::Small, t("overlay.sizeSmall")), (OverlaySize::Medium, t("overlay.sizeMedium")), (OverlaySize::Large, t("overlay.sizeLarge"))]);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            field_label(ui, t("overlay.opacity"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("{}%", (cfg.opacity * 100.0).round() as i32)).font(theme::strong_font(12.0)).color(theme::text_muted()));
            });
        });
        let mut pct = cfg.opacity * 100.0;
        widgets::fader(ui, &mut pct, OverlayConfig::MIN_OPACITY * 100.0..=100.0, None, true);
        // In steps of 5%.
        cfg.opacity = (pct / 5.0).round() / 20.0;
    });
    card(ui, |ui| {
        field_label(ui, t("overlay.toasts.title"));
        toggle_row(ui, t("overlay.toasts.enable"), t("overlay.toasts.enableHint"), &mut cfg.toasts.enabled);
        if !cfg.toasts.enabled {
            return;
        }
        ui.add_space(6.0);
        toggle_row(ui, t("overlay.toasts.notifications"), t("overlay.toasts.notificationsHint"), &mut cfg.toasts.notifications);
        ui.add_space(4.0);
        toggle_row(ui, t("overlay.toasts.calls"), "", &mut cfg.toasts.calls);
        ui.add_space(4.0);
        toggle_row(ui, t("overlay.toasts.sounds"), "", &mut cfg.toasts.sounds);
        ui.add_space(6.0);
        field_label(ui, t("overlay.toasts.duration"));
        let labels = dissonance_core::config::ToastConfig::SECONDS.map(|n| (n, tf("overlay.toasts.seconds", &[("n", &n.to_string())])));
        let options: Vec<(u8, &str)> = labels.iter().map(|(n, label)| (*n, label.as_str())).collect();
        widgets::segmented(ui, &mut cfg.toasts.seconds, &options);
        hint(ui, t("overlay.toasts.where"));
    });
    // Whether whoever watches a screen I share sees the overlay on it: a choice where
    // the system can keep a window out of screen capture (under X11 it can't).
    let hides = crate::game_overlay::hides_from_capture();
    if hides {
        card(ui, |ui| {
            field_label(ui, t("overlay.lives.title"));
            toggle_row(ui, t("overlay.lives.show"), t("overlay.lives.showHint"), &mut cfg.in_lives);
            if cfg.in_lives && cfg.toasts.enabled {
                ui.add_space(6.0);
                toggle_row(ui, t("overlay.lives.toasts"), t("overlay.lives.toastsHint"), &mut cfg.toasts.in_lives);
            }
        });
    }
    // Ctrl+Tab works without it; a letter chosen here or for a sound doesn't.
    if dissonance_core::keys::needs_permission() {
        card(ui, keys_permission);
    }
    overlay_interactive(app, ui, &mut cfg);
    overlay_wheel(app, ui);
    sound_keys(app, ui);
    card(ui, |ui| {
        field_label(ui, t("overlay.howTitle"));
        let how = if hides { ["overlay.how1", "overlay.how2", "overlay.how3"] } else { ["overlay.how1", "overlay.how2X11", "overlay.how3X11"] };
        for key in how {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new("•").size(13.0).color(theme::text_muted()));
                ui.add(egui::Label::new(RichText::new(t(key)).size(13.0).color(theme::text_muted())).wrap_mode(egui::TextWrapMode::Wrap));
            });
        }
    });
    let cfg = cfg.checked();
    if cfg != before {
        app.game_overlay.set_config(cfg);
        dissonance_core::config::update(|c| c.overlay = cfg);
    }
}

/// A small switch with its label on it (a piece of the overlay, in a rule's row). Dimmed
/// and not clickable while `enabled` is false. True when clicked.
fn chip(ui: &mut Ui, label: &str, on: bool, enabled: bool) -> bool {
    let p = theme::pal();
    let g = ui.painter().layout_no_wrap(label.to_string(), theme::strong_font(11.0), p.text);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 20.0, 24.0), if enabled { Sense::click() } else { Sense::hover() });
    let (fill, text) = match (on && enabled, resp.hovered() && enabled) {
        (true, _) => (p.accent.gamma_multiply(0.22), p.text),
        (false, true) => (p.surface, p.text),
        (false, false) => (p.rail_bg, p.text_faint),
    };
    ui.painter().rect_filled(r, crate::theme::cr(12), fill);
    if on && enabled {
        ui.painter().rect_stroke(r, crate::theme::cr(12), egui::Stroke::new(1.0_f32, p.accent.gamma_multiply(0.7)), egui::StrokeKind::Inside);
    }
    ui.painter().galley(r.center() - g.size() / 2.0, g, text);
    enabled && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The overlay's rules for one game or program each (`OverlayRule`): a program the app
/// doesn't know as a game can be added, so the overlay shows over it; a game can have
/// the overlay off, or one of its pieces left out. New ones are chosen among the windows
/// open now.
fn overlay_rules(app: &mut DissonanceApp, ui: &mut Ui) {
    use dissonance_core::config::OverlayRule;
    use dissonance_core::games::AppWindow;
    let before = app.game_overlay.rules();
    let mut rules = before.clone();
    let p = theme::pal();
    let picker = egui::Id::new("overlay_rule_picker");
    let mut full = false;
    card(ui, |ui| {
        field_label(ui, t("overlay.rules.title"));
        hint(ui, t("overlay.rules.hint"));
        ui.add_space(4.0);
        let mut remove = None;
        for (i, rule) in rules.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let icon = if rule.game.is_empty() { icons::APP_WINDOW } else { icons::GAMEPAD_2 };
                let (r, _) = ui.allocate_exact_size(Vec2::new(18.0, 30.0), Sense::hover());
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, icon, FontId::proportional(15.0), p.text_muted);
                let room = (ui.available_width() - 290.0).max(80.0);
                let name = widgets::elided(ui, &rule.name, theme::strong_font(13.0), if rule.show { p.text } else { p.text_muted }, room * 0.65);
                let (r, _) = ui.allocate_exact_size(Vec2::new(name.size().x, 30.0), Sense::hover());
                ui.painter().galley(egui::pos2(r.left(), r.center().y - name.size().y / 2.0), name, p.text);
                if !rule.exe.is_empty() {
                    let exe = widgets::elided(ui, &rule.exe, FontId::proportional(12.0), p.text_faint, (room * 0.35).max(40.0));
                    let (r, _) = ui.allocate_exact_size(Vec2::new(exe.size().x, 30.0), Sense::hover());
                    ui.painter().galley(egui::pos2(r.left(), r.center().y - exe.size().y / 2.0), exe, p.text_faint);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(widgets::IconButton::new(icons::X, t("overlay.rules.remove")).size(26.0, 14.0)).clicked() {
                        remove = Some(i);
                    }
                    widgets::toggle(ui, &mut rule.show).tip(t("overlay.rules.show"));
                    // Its pieces, while the overlay shows over it at all.
                    if chip(ui, t("overlay.toasts.title"), rule.toasts, rule.show) {
                        rule.toasts = !rule.toasts;
                    }
                    if chip(ui, t("overlay.rules.call"), rule.call, rule.show) {
                        rule.call = !rule.call;
                    }
                });
            });
        }
        if let Some(i) = remove {
            rules.remove(i);
        }
        ui.add_space(6.0);
        // Adding: among the windows open now (looked up when the list opens).
        let mut open: Option<Vec<AppWindow>> = ui.data(|d| d.get_temp(picker));
        if ui.add(Btn::secondary(&format!("{}  {}", icons::PLUS, t("overlay.rules.add"))).small()).clicked() {
            open = match open {
                Some(_) => None,
                None if rules.len() >= OverlayRule::MAX => {
                    full = true;
                    None
                }
                None => Some(dissonance_core::games::open_windows()),
            };
        }
        if let Some(list) = open.clone() {
            ui.add_space(6.0);
            // Those without a rule yet; games first (as the list comes), a screenful at most.
            let left: Vec<&AppWindow> = list.iter().filter(|w| OverlayRule::find(&rules, w.game.as_deref(), &w.exe).is_none()).take(16).collect();
            if left.is_empty() {
                ui.label(RichText::new(t("overlay.rules.pickNone")).size(13.0).color(p.text_muted));
            }
            for w in left {
                let (row, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(row, crate::theme::cr(6), p.hover_bg);
                }
                let icon = if w.game.is_some() { icons::GAMEPAD_2 } else { icons::APP_WINDOW };
                ui.painter().text(egui::pos2(row.left() + 17.0, row.center().y), egui::Align2::CENTER_CENTER, icon, FontId::proportional(15.0), p.text_muted);
                let label = w.game.as_deref().unwrap_or(&w.title);
                let room = row.width() - 44.0;
                let name = widgets::elided(ui, label, theme::strong_font(13.0), p.text, room * 0.7);
                let name_w = name.size().x;
                ui.painter().galley(egui::pos2(row.left() + 34.0, row.center().y - name.size().y / 2.0), name, p.text);
                let exe = widgets::elided(ui, &w.exe, FontId::proportional(12.0), p.text_faint, (room * 0.3).max(40.0));
                ui.painter().galley(egui::pos2(row.left() + 34.0 + name_w + 8.0, row.center().y - exe.size().y / 2.0), exe, p.text_faint);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    rules.push(OverlayRule::of(w.game.as_deref(), &w.exe, &w.title));
                    open = None;
                }
            }
        }
        match open {
            Some(list) => ui.data_mut(|d| d.insert_temp(picker, list)),
            None => ui.data_mut(|d| d.remove::<Vec<AppWindow>>(picker)),
        }
    });
    if full {
        app.toast(ToastKind::Warning, t("overlay.rules.full"));
    }
    if rules != before {
        app.game_overlay.set_rules(rules.clone());
        dissonance_core::config::update(|c| c.overlay_rules = rules);
    }
}

/// The keys that each play one soundboard sound (`AudioConfig::sound_keys`): every one of
/// them, by server, with a way to take it away. They are given in the soundboard itself
/// (a sound's menu), where the sounds are.
fn sound_keys(app: &mut DissonanceApp, ui: &mut Ui) {
    if !dissonance_core::keys::global() {
        return;
    }
    let audio = app.store.audio_config();
    let p = theme::pal();
    let mut remove: Option<(String, String)> = None;
    card(ui, |ui| {
        field_label(ui, t("sound.key.listTitle"));
        hint(ui, t("sound.key.listHint"));
        if audio.sound_keys.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(t("sound.key.none")).size(13.0).color(p.text_muted));
            return;
        }
        // By server name, then by sound name: the same order every time.
        let servers = app.store.servers();
        let name_of = |id: &str| servers.iter().find(|s| s.id == id).map(|s| s.name.clone()).unwrap_or_default();
        let mut rows: Vec<(String, &String, &dissonance_core::config::SoundKey)> =
            audio.sound_keys.iter().flat_map(|(server, list)| list.iter().map(move |k| (server, k))).map(|(server, k)| (name_of(server), server, k)).collect();
        rows.sort_by(|a, b| (a.0.to_lowercase(), a.2.name.to_lowercase()).cmp(&(b.0.to_lowercase(), b.2.name.to_lowercase())));
        ui.add_space(6.0);
        for (server_name, server_id, k) in rows {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let room = ui.available_width() - 200.0;
                let name = widgets::elided(ui, &k.name, theme::strong_font(13.0), p.text, room * 0.6);
                let (r, _) = ui.allocate_exact_size(Vec2::new(name.size().x, 28.0), Sense::hover());
                ui.painter().galley(egui::pos2(r.left(), r.center().y - name.size().y / 2.0), name, p.text);
                if !server_name.is_empty() {
                    let server = widgets::elided(ui, &server_name, egui::FontId::proportional(12.0), p.text_faint, (room * 0.4).max(40.0));
                    let (r, _) = ui.allocate_exact_size(Vec2::new(server.size().x, 28.0), Sense::hover());
                    ui.painter().galley(egui::pos2(r.left(), r.center().y - server.size().y / 2.0), server, p.text_faint);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(widgets::IconButton::new(icons::X, t("sound.key.remove")).size(26.0, 14.0)).clicked() {
                        remove = Some((server_id.clone(), k.sound_id.clone()));
                    }
                    // The key, as a key cap.
                    let g = ui.painter().layout_no_wrap(super::keybind::label(&k.key), theme::strong_font(12.0), p.text);
                    let (cap, _) = ui.allocate_exact_size(Vec2::new(g.size().x + 20.0, 26.0), Sense::hover());
                    ui.painter().rect_filled(cap, crate::theme::cr(6), p.surface);
                    ui.painter().galley(cap.center() - g.size() / 2.0, g, p.text);
                });
            });
        }
    });
    if let Some((server_id, sound_id)) = remove {
        let mut audio = audio;
        audio.set_sound_key(&server_id, &sound_id, "", None);
        app.store.set_audio_config(audio.clone());
        let _ = app.cmd_tx.send(Cmd::SetAudioConfig { config: audio });
    }
}

/// The interactive mode (`overlay_panel.rs`): its key, and a way to open it now, with no
/// call, to drag the overlay's pieces around.
fn overlay_interactive(app: &mut DissonanceApp, ui: &mut Ui, cfg: &mut dissonance_core::config::OverlayConfig) {
    let before = app.store.audio_config();
    let mut audio = before.clone();
    card(ui, |ui| {
        field_label(ui, t("overlay.panel.title"));
        key_row(app, ui, t("overlay.panel.key"), t("overlay.panel.keyHint"), "overlay_key", &mut audio.overlay_key, true);
        ui.add_space(6.0);
        toggle_row(ui, t("overlay.panel.gamesOnly"), t("overlay.panel.gamesOnlyHint"), &mut cfg.panel.games_only);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.set_max_width(ui.available_width() - 220.0);
                ui.label(RichText::new(t("overlay.panel.arrange")).font(theme::strong_font(14.0)).color(theme::text()));
                hint(ui, t("overlay.panel.arrangeHint"));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(Btn::secondary(&format!("{}  {}", icons::PICTURE_IN_PICTURE_2, t("overlay.panel.arrange"))).small()).clicked() {
                    app.game_overlay.open_panel();
                }
            });
        });
        ui.add_space(4.0);
        hint(ui, t("overlay.panel.note"));
    });
    if audio != before {
        app.store.set_audio_config(audio.clone());
        let _ = app.cmd_tx.send(Cmd::SetAudioConfig { config: audio });
    }
}

/// The sound wheel (`sound_wheel.rs`): its key, how many sounds it holds and which, with
/// the wheel itself drawn as it will be (the call's sounds, or made-up ones outside a call).
fn overlay_wheel(app: &mut DissonanceApp, ui: &mut Ui) {
    use dissonance_core::config::{WheelConfig, WheelFill};
    let before = app.game_overlay.wheel_config();
    let mut cfg = before.clone();
    let audio_before = app.store.audio_config();
    let mut audio = audio_before.clone();
    card(ui, |ui| {
        field_label(ui, t("overlay.wheel.title"));
        key_row(app, ui, t("overlay.wheel.key"), t("overlay.wheel.keyHint"), "wheel_key", &mut audio.wheel_key, true);
        if audio.wheel_key.is_none() {
            return;
        }
        ui.add_space(6.0);
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            field_label(ui, t("overlay.wheel.slots"));
            let sizes = WheelConfig::SIZES.map(|n| (n, n.to_string()));
            let options: Vec<(u8, &str)> = sizes.iter().map(|(n, label)| (*n, label.as_str())).collect();
            widgets::segmented(ui, &mut cfg.slots, &options);
            ui.add_space(6.0);
            field_label(ui, t("overlay.wheel.fill"));
            // Two rows of two: four names don't fit side by side in half a card.
            widgets::segmented(ui, &mut cfg.fill, &[(WheelFill::Mine, t("overlay.wheel.fillMine")), (WheelFill::Popular, t("overlay.wheel.fillPopular"))]);
            ui.add_space(4.0);
            widgets::segmented(ui, &mut cfg.fill, &[(WheelFill::Recent, t("overlay.wheel.fillRecent")), (WheelFill::Pinned, t("overlay.wheel.fillPinned"))]);
            hint(ui, t("overlay.wheel.pinHint"));
            ui.add_space(6.0);
            toggle_row(ui, t("overlay.wheel.numbers"), t("overlay.wheel.numbersHint"), &mut cfg.numbers);

            // The wheel as it will open: the call's sounds when in one.
            let ui = &mut cols[1];
            let side = ui.available_width().min(300.0);
            let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), side), Sense::hover());
            let area = egui::Rect::from_center_size(row.center(), Vec2::splat(side));
            let real = super::soundboard::call_server_of(&app.store).and_then(|server| {
                let (sounds, _) = app.store.sounds(&server)?;
                Some(crate::sound_wheel::slots(&sounds, &cfg, &server))
            });
            let slots = real.unwrap_or_else(|| crate::sound_wheel::sample(&cfg));
            let n = slots.len();
            let pointer = if n > 1 { crate::sound_wheel::Pointer::at_slot(1, n) } else { Default::default() };
            let scene = crate::sound_wheel::Scene { slots, selected: pointer.selected(n), pointer: pointer.unit(), numbers: cfg.numbers };
            crate::sound_wheel::paint(ui, area, &scene, app.game_overlay.config().opacity);
        });
        ui.add_space(4.0);
        hint(ui, t("overlay.wheel.how"));
    });
    let cfg = cfg.checked();
    if cfg != before {
        app.game_overlay.set_wheel_config(cfg.clone());
        dissonance_core::config::update(|c| c.sound_wheel = cfg);
    }
    if audio != audio_before {
        app.store.set_audio_config(audio.clone());
        let _ = app.cmd_tx.send(Cmd::SetAudioConfig { config: audio });
    }
}

/// A small screen with the overlay on it as set (you first, speaking, then sample
/// people). A click on one of its quarters moves the overlay to that corner; anywhere
/// else it was dragged to in the interactive mode shows here too.
fn overlay_screen(app: &mut DissonanceApp, ui: &mut Ui, cfg: &mut dissonance_core::config::OverlayConfig) {
    use dissonance_core::config::OverlayCorner;
    let p = theme::pal();
    // A 16:9 screen, centered in the card.
    let h = 280.0_f32.min(ui.available_width() * 9.0 / 16.0);
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let screen = egui::Rect::from_center_size(row.center(), Vec2::new(h * 16.0 / 9.0, h));
    ui.painter().rect_filled(screen, crate::theme::cr(10), p.rail_bg);
    ui.painter().rect_stroke(screen, crate::theme::cr(10), egui::Stroke::new(1.0_f32, p.border_subtle), egui::StrokeKind::Inside);
    // The quarters: the one under the mouse lights up (the overlay itself marks the one in use).
    let mid = screen.center();
    for corner in [OverlayCorner::TopLeft, OverlayCorner::TopRight, OverlayCorner::BottomLeft, OverlayCorner::BottomRight] {
        let min = egui::pos2(if corner.right() { mid.x } else { screen.left() }, if corner.bottom() { mid.y } else { screen.top() });
        let quarter = egui::Rect::from_min_size(min, screen.size() / 2.0).shrink(6.0);
        let resp = ui.interact(quarter, ui.id().with(("overlay_corner", corner as u8)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() && (cfg.at.is_some() || cfg.corner != corner) {
            ui.painter().rect_filled(quarter, crate::theme::cr(8), p.accent.gamma_multiply(0.08));
            ui.painter().rect_stroke(quarter, crate::theme::cr(8), egui::Stroke::new(1.0_f32, p.accent.gamma_multiply(0.5)), egui::StrokeKind::Inside);
        }
        if resp.clicked() {
            cfg.corner = corner;
            cfg.at = None;
        }
    }
    let me = app.store.me().map(|m| {
        let photo = super::media_url(app, m.avatar_url.as_deref());
        (m.id.clone(), m.display_name.clone(), photo)
    });
    let scene = crate::game_overlay::sample(me, cfg.who, false);
    let size = crate::game_overlay::content_size(cfg, &scene);
    let at = crate::game_overlay::place_in(screen.shrink(14.0), size, cfg.spot(), 0.0);
    crate::game_overlay::paint(ui, egui::Rect::from_min_size(at, size), cfg, &scene);
}

fn about(app: &mut DissonanceApp, ui: &mut Ui) {
    card(ui, |ui| {
        field_label(ui, t("settings.about.server"));
        ui.label(RichText::new(&app.auth_url).color(theme::text()));
        field_label(ui, t("settings.about.version"));
        ui.label(RichText::new(format!("Dissonance {}", crate::build_info::label())).color(theme::text()));
    });
    card(ui, |ui| {
        use crate::updater::Status;
        field_label(ui, t("settings.about.updates"));
        let status = app.updater.status();
        let (text, action): (String, Option<(&str, bool)>) = match &status {
            Status::Idle => (t("settings.about.idle").into(), Some((t("settings.about.check"), false))),
            Status::Checking => (t("settings.about.checking").into(), None),
            Status::UpToDate => (tf("settings.about.upToDate", &[("version", crate::build_info::VERSION)]), Some((t("settings.about.checkAgain"), false))),
            Status::Available(r) => (tf("settings.about.available", &[("version", &r.version)]), Some((t("settings.about.download"), true))),
            Status::Downloading { version, percent } => (tf("settings.about.downloading", &[("version", version), ("percent", &percent.to_string())]), None),
            Status::Ready { version, .. } => (tf("settings.about.ready", &[("version", version)]), Some((t("settings.about.restart"), true))),
            Status::Failed(e) => (tf("settings.about.failed", &[("error", &e.to_string())]), Some((t("common.tryAgain"), false))),
        };
        hint(ui, &text);
        if crate::build_info::CHANNEL == "dev" {
            hint(ui, t("settings.about.devBuild"));
        } else if let Some((label, is_primary)) = action {
            let btn = if is_primary { Btn::primary(label) } else { Btn::secondary(label) };
            if ui.add(btn).clicked() {
                if is_primary {
                    app.updater.install();
                } else {
                    app.updater.check();
                }
            }
        }
    });
    card(ui, |ui| {
        field_label(ui, t("settings.about.report"));
        match app.report_draft.as_mut() {
            None => {
                hint(ui, t("settings.about.reportHint"));
                ui.horizontal(|ui| {
                    if ui.add(Btn::secondary(&format!("{}  {}…", icons::BUG, t("settings.about.report")))).clicked() {
                        app.report_draft = Some(String::new());
                    }
                    if ui.add(Btn::secondary(&format!("{}  {}", icons::FOLDER_OPEN, t("settings.about.openLogs")))).clicked() {
                        if let Ok(dir) = dissonance_core::config::log_dir() {
                            let _ = std::fs::create_dir_all(&dir);
                            super::open_path(&dir);
                        }
                    }
                });
            }
            Some(draft) => {
                hint(ui, t("settings.about.reportPrompt"));
                ui.add(egui::TextEdit::multiline(draft).desired_rows(5).desired_width(f32::INFINITY).margin(Margin::same(10)));
                ui.horizontal(|ui| {
                    if primary(ui, t("settings.about.saveReport")).clicked() {
                        let notes = app.report_draft.take().unwrap_or_default();
                        match dissonance_core::diagnostics::write_report(&app.store, &crate::build_info::label(), &notes) {
                            Ok(path) => {
                                app.toast(ToastKind::Success, tf("settings.about.reportSaved", &[("path", &path.display().to_string())]));
                                if let Some(dir) = path.parent() {
                                    super::open_path(dir);
                                }
                            }
                            Err(e) => app.toast(ToastKind::Error, tf("settings.about.reportFailed", &[("error", &e.to_string())])),
                        }
                    }
                    if ui.add(Btn::secondary(t("common.cancel"))).clicked() {
                        app.report_draft = None;
                    }
                });
            }
        }
    });

    // Twemoji's graphics license (CC-BY 4.0) asks for this credit.
    card(ui, |ui| {
        field_label(ui, t("settings.credits"));
        hint(ui, t("settings.creditsText"));
        // The video helper is ffmpeg (LGPL): say so where one came with the app.
        if dissonance_core::video::bundled_helper().is_some() {
            ui.add_space(6.0);
            hint(ui, t("settings.creditsVideo"));
        }
    });
}
