//! Assisted moderation (web `components/settings/AutoModSettings.tsx`, backend
//! `Dissonance.AutoMod`): in the server settings, the owner turns it on and keeps the banned
//! words; moderators review the queue of flagged messages (who, where, how serious, why, the
//! conversation before it) and decide: it's fine, delete, time out, kick, ban. Nothing is ever
//! done by itself. The count of messages waiting shows on the tab, the server menu and the
//! settings key; members see a shield next to the channel name.

use dissonance_core::models::permissions as perm;
use dissonance_core::models::{ModFlag, ServerDetail};
use dissonance_core::Cmd;
use egui::{Align, Color32, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};

use crate::app::DissonanceApp;
use crate::i18n::{t, tf};
use crate::widgets::{self, Avatar, Tip as _};
use crate::{icons, theme};

/// What someone may do with assisted moderation in a server (the backend's rules).
#[derive(Clone, Copy)]
pub struct Access {
    /// Turn it on and edit the words ("Gerenciar servidor").
    pub manage: bool,
    /// See and decide the queue (owner, "Gerenciar membros" or "Apagar mensagens").
    pub review: bool,
    /// Delete the message.
    pub delete: bool,
    /// Time out, kick, ban.
    pub members: bool,
}

pub fn access(app: &DissonanceApp, server_id: &str) -> Access {
    let p = app.store.my_permissions(server_id);
    let delete = perm::has(p, perm::DELETE_MESSAGES);
    let members = perm::has(p, perm::MANAGE_MEMBERS);
    Access { manage: perm::has(p, perm::MANAGE_SERVER), review: delete || members, delete, members }
}

/// A decision taken through another dialog (timeout, kick, ban), recorded on its flag once
/// the moderator confirms there.
#[derive(Clone, PartialEq)]
pub struct After {
    pub server_id: String,
    pub user_id: String,
    pub flag_id: String,
    pub action: &'static str,
}

/// The timeout / kick / ban dialog for `user_id` was confirmed: the flag that opened it
/// records the decision.
pub fn after(app: &mut DissonanceApp, server_id: &str, user_id: &str, action: &str) {
    if let Some(a) = app.automod_after.take() {
        if a.server_id == server_id && a.user_id == user_id && a.action == action {
            resolve(app, &a.server_id, &a.flag_id, a.action);
        }
    }
}

/// A text whose key is built from data (a category, a severity, an action).
fn tx(key: &str) -> String {
    crate::i18n::text(key, &[]).unwrap_or_else(|| key.to_string())
}

fn resolve(app: &mut DissonanceApp, server_id: &str, flag_id: &str, action: &str) {
    let _ = app.cmd_tx.send(Cmd::ResolveFlag {
        server_id: server_id.to_string(),
        flag_id: flag_id.to_string(),
        action: action.to_string(),
        toast: tx(&format!("automod.done.{action}")),
    });
}

/// How many messages wait for me in this server (0 when it's off or not mine to review);
/// asks for the count the first time.
pub fn waiting(app: &mut DissonanceApp, detail: &ServerDetail) -> Option<u32> {
    if !detail.auto_moderation || !access(app, &detail.id).review {
        return None;
    }
    match app.store.automod(&detail.id) {
        Some(s) => Some(s.open),
        None => {
            if app.automod_asked.insert(detail.id.clone()) {
                let _ = app.cmd_tx.send(Cmd::LoadAutoMod { server_id: detail.id.clone() });
            }
            Some(0)
        }
    }
}

/// A red count over `rect`'s top-right corner (a key with something waiting).
pub fn badge(ui: &Ui, rect: egui::Rect, count: u32) {
    if count == 0 {
        return;
    }
    let p = theme::pal();
    let text = if count > 99 { "99+".to_string() } else { count.to_string() };
    let g = ui.painter().layout_no_wrap(text, theme::strong_font(10.0), Color32::WHITE);
    let w = (g.size().x + 8.0).max(18.0);
    let r = egui::Rect::from_center_size(egui::pos2(rect.right() - 2.0, rect.top() + 2.0), Vec2::new(w, 18.0));
    ui.painter().rect_filled(r.expand(2.0), theme::cr(255), p.rail_bg);
    ui.painter().rect_filled(r, theme::cr(255), p.red);
    ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
}

// ---------------------------------------------------------------------------
// The settings tab
// ---------------------------------------------------------------------------

pub fn page(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail) {
    let acc = access(app, &detail.id);
    let settings = app.store.automod(&detail.id);
    if settings.is_none() && app.automod_asked.insert(detail.id.clone()) {
        let _ = app.cmd_tx.send(Cmd::LoadAutoMod { server_id: detail.id.clone() });
    }
    if acc.manage {
        if let Some(s) = &settings {
            settings_card(app, ui, &detail.id, s);
        }
    }
    if acc.review {
        queue(app, ui, detail, acc, settings.as_ref().map_or(0, |s| s.open), settings.as_ref().is_some_and(|s| s.enabled));
    }
}

fn settings_card(app: &mut DissonanceApp, ui: &mut Ui, server_id: &str, s: &dissonance_core::models::AutoModSettings) {
    let p = theme::pal();
    super::frame::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_max_width(ui.available_width() - 56.0);
                ui.label(RichText::new(t("automod.enable")).font(theme::strong_font(14.0)).color(p.text));
                ui.add(egui::Label::new(RichText::new(t("automod.enableHint")).size(12.0).color(p.text_muted)).wrap());
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                let mut on = s.enabled;
                if widgets::toggle(ui, &mut on).changed() {
                    let _ = app.cmd_tx.send(Cmd::UpdateAutoMod { server_id: server_id.to_string(), enabled: Some(on), words: None });
                }
            });
        });
        ui.separator();
        ui.horizontal_top(|ui| {
            let (icon, color) = if s.ai_available { (icons::SPARKLES, p.text_brand) } else { (icons::INFO, p.text_faint) };
            ui.label(RichText::new(icon).size(13.0).color(color));
            ui.add(egui::Label::new(RichText::new(t(if s.ai_available { "automod.aiOn" } else { "automod.aiOff" })).size(12.0).color(p.text_muted)).wrap());
        });
        ui.separator();
        ui.label(RichText::new(t("automod.words").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
        ui.add(egui::Label::new(RichText::new(t("automod.wordsHint")).size(12.0).color(p.text_muted)).wrap());
        // The words as chips, and a field that adds one on Enter.
        let mut words = s.words.clone();
        let mut changed = false;
        Frame::NONE.fill(p.rail_bg).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(theme::cr(8)).inner_margin(Margin::same(8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                let mut remove = None;
                for (i, w) in words.iter().enumerate() {
                    Frame::NONE.fill(p.surface).corner_radius(theme::cr(6)).inner_margin(Margin { left: 8, right: 4, top: 3, bottom: 3 }).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new(w).font(theme::strong_font(12.0)).color(p.text));
                        let x = ui.add(egui::Label::new(RichText::new(icons::X).size(11.0).color(p.text_faint)).sense(Sense::click()));
                        if x.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tf("automod.removeWord", &[("word", w)])).clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    words.remove(i);
                    changed = true;
                }
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut app.automod_word_draft)
                        .hint_text(RichText::new(t("automod.wordsPlaceholder")).color(p.text_faint))
                        .frame(false)
                        .char_limit(60)
                        .desired_width(180.0),
                );
                if resp.lost_focus() || (resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                    let word = app.automod_word_draft.trim().to_string();
                    if !word.is_empty() && !words.iter().any(|w| w.to_lowercase() == word.to_lowercase()) {
                        words.push(word);
                        changed = true;
                    }
                    app.automod_word_draft.clear();
                    if resp.has_focus() {
                        resp.request_focus();
                    }
                }
            });
        });
        if changed {
            let _ = app.cmd_tx.send(Cmd::UpdateAutoMod { server_id: server_id.to_string(), enabled: None, words: Some(words) });
        }
    });
}

fn queue(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, acc: Access, open: u32, enabled: bool) {
    let p = theme::pal();
    let reviewed = app.automod_reviewed_tab;
    let flags = app.store.mod_flags(&detail.id, reviewed);
    let key = (detail.id.clone(), reviewed);
    if flags.is_none() && app.automod_flags_asked.insert(key) {
        let _ = app.cmd_tx.send(Cmd::LoadModFlags { server_id: detail.id.clone(), closed: reviewed });
    }
    Frame::NONE.fill(p.column).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(theme::cr(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        Frame::NONE.inner_margin(Margin { left: 16, right: 16, top: 12, bottom: 10 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("automod.queue").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Compact, at the right (web: a small segmented control).
                    ui.set_max_width(260.0);
                    let mut tab = reviewed;
                    let pending = if open > 0 { format!("{}  {open}", t("automod.pending")) } else { t("automod.pending").to_string() };
                    if widgets::segmented(ui, &mut tab, &[(false, &pending), (true, t("automod.reviewed"))]) {
                        app.automod_reviewed_tab = tab;
                    }
                });
            });
        });
        let line = |ui: &mut Ui| {
            let r = ui.available_rect_before_wrap();
            ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, p.line));
        };
        let Some(flags) = flags else {
            line(ui);
            empty_text(ui, t("common.loading"));
            return;
        };
        if flags.is_empty() {
            line(ui);
            if !enabled && !acc.manage && !reviewed {
                empty_text(ui, t("automod.off"));
            } else {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(icons::SHIELD_CHECK).size(22.0).color(p.green));
                    ui.add_space(6.0);
                    ui.label(RichText::new(t(if reviewed { "automod.emptyReviewed" } else { "automod.empty" })).font(theme::strong_font(14.0)).color(p.text));
                    if !reviewed {
                        ui.label(RichText::new(t("automod.emptyHint")).size(12.0).color(p.text_faint));
                    }
                });
                ui.add_space(24.0);
            }
            return;
        }
        for f in &flags {
            line(ui);
            flag_card(app, ui, detail, acc, f);
        }
    });
}

fn empty_text(ui: &mut Ui, text: &str) {
    ui.add_space(26.0);
    ui.vertical_centered(|ui| ui.label(RichText::new(text).size(13.0).color(theme::pal().text_faint)));
    ui.add_space(26.0);
}

/// Severity in form and color: red when someone may be in danger, amber for clear offences,
/// the theme's quiet gray for borderline ones.
fn severity_color(severity: &str) -> Color32 {
    let p = theme::pal();
    match severity {
        "high" => p.red,
        "medium" => p.yellow,
        _ => p.text_faint,
    }
}

fn pill(ui: &mut Ui, text: &str, fill: Color32, color: Color32) {
    Frame::NONE.fill(fill).corner_radius(theme::cr(255)).inner_margin(Margin::symmetric(8, 2)).show(ui, |ui| {
        ui.label(RichText::new(text).font(theme::strong_font(10.0)).color(color));
    });
}

/// "há 5 min": when, in the reader's language.
fn ago(iso: &Option<String>) -> String {
    super::parse_time(iso).map(|at| crate::i18n::time_ago(&at)).unwrap_or_default()
}

fn flag_card(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, acc: Access, f: &ModFlag) {
    let p = theme::pal();
    let name = f.author.as_ref().map(|a| a.display_name.clone()).unwrap_or_else(|| t("automod.authorGone").to_string());
    let member = f.author.as_ref().and_then(|a| detail.members.iter().find(|m| m.user_id == a.id)).cloned();
    let sev = severity_color(&f.severity);
    let open = f.status == "open";
    Frame::NONE.inner_margin(Margin { left: 16, right: 16, top: 14, bottom: 14 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let author_id = f.author.as_ref().map(|a| a.id.clone()).unwrap_or_default();
            let url = super::media_url(app, f.author.as_ref().and_then(|a| a.avatar_url.as_deref()));
            ui.add(Avatar::new(&name, &author_id, 36.0).url(url));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                // Who, where, when, how serious, from where.
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&name).font(theme::strong_font(14.0)).color(p.text));
                    let place = f.channel_name.as_ref().map(|c| format!("#{c} · ")).unwrap_or_default();
                    ui.label(RichText::new(format!("{place}{}", ago(&f.created_at))).size(12.0).color(p.text_faint));
                    pill(ui, &tx(&format!("automod.severity.{}", f.severity)).to_uppercase(), sev.gamma_multiply(0.18), sev);
                    let ai = f.source == "ai";
                    let label = if ai { format!("{} {}", icons::SPARKLES, t("automod.source.ai")) } else { t("automod.source.rules").to_string() };
                    let (fill, color) = if ai { (p.accent.gamma_multiply(0.18), p.text_brand) } else { (p.surface, p.text_muted) };
                    pill(ui, &label, fill, color);
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for c in &f.categories {
                        Frame::NONE.fill(p.surface).corner_radius(theme::cr(6)).inner_margin(Margin::symmetric(6, 2)).show(ui, |ui| {
                            ui.label(RichText::new(tx(&format!("automod.category.{c}"))).font(theme::strong_font(11.0)).color(p.text));
                        });
                    }
                });
                if let Some(reason) = f.reason.as_ref().filter(|r| !r.is_empty()) {
                    ui.add(egui::Label::new(RichText::new(reason).size(13.0).color(p.text_muted)).wrap());
                }
                // The conversation before it, on demand, then the message itself.
                let ctx_open = app.automod_context_open.contains(&f.id);
                if !f.context.is_empty() {
                    let arrow = if ctx_open { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT };
                    let label = format!("{arrow}  {}", t(if ctx_open { "automod.hideContext" } else { "automod.showContext" }));
                    let resp = ui.add(egui::Label::new(RichText::new(label).font(theme::strong_font(12.0)).color(p.text_faint)).sense(Sense::click()));
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        if ctx_open {
                            app.automod_context_open.remove(&f.id);
                        } else {
                            app.automod_context_open.insert(f.id.clone());
                        }
                    }
                }
                Frame::NONE.fill(p.rail_bg).corner_radius(theme::cr(8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if ctx_open {
                        ui.add_space(6.0);
                        for line in &f.context {
                            Frame::NONE.inner_margin(Margin::symmetric(12, 3)).show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    ui.label(RichText::new(format!("{}:", line.author)).font(theme::strong_font(13.0)).color(p.text_muted));
                                    ui.label(RichText::new(&line.content).size(13.0).color(p.text_faint));
                                });
                            });
                        }
                    }
                    let resp = Frame::NONE.inner_margin(Margin { left: 14, right: 12, top: 8, bottom: 8 }).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(egui::Label::new(RichText::new(&f.content).size(14.0).color(p.text)).wrap());
                    });
                    let r = resp.response.rect;
                    ui.painter().vline(r.left() + 1.0, r.y_range(), Stroke::new(2.0_f32, sev));
                });
                if open {
                    actions(app, ui, detail, acc, f, member.as_ref());
                } else {
                    let action = tx(&format!("automod.done.{}", f.action.as_deref().unwrap_or("dismiss")));
                    let by = f.reviewed_by.as_ref().map(|r| r.display_name.clone()).unwrap_or_else(|| "?".into());
                    let text = tf("automod.reviewedBy", &[("action", &action), ("name", &by), ("when", &ago(&f.reviewed_at))]);
                    ui.label(RichText::new(text).size(12.0).color(p.text_faint));
                }
            });
        });
    });
}

#[derive(Clone, Copy)]
enum Tone {
    Neutral,
    Danger,
    Moderation,
    /// Kick and ban: quiet until pointed at, so the row isn't a wall of red.
    Quiet,
}

fn key(ui: &mut Ui, icon: &str, label: &str, tone: Tone) -> egui::Response {
    let p = theme::pal();
    let text = format!("{icon}  {label}");
    let g = ui.painter().layout_no_wrap(text.clone(), theme::strong_font(12.0), p.text);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 20.0, 30.0), Sense::click());
    let hot = resp.hovered();
    let (fill, color) = match tone {
        Tone::Neutral => (if hot { p.input_bg } else { p.surface }, p.text),
        Tone::Danger => (if hot { p.red.gamma_multiply(0.12) } else { Color32::TRANSPARENT }, p.text_danger),
        Tone::Moderation => (if hot { p.moderation.gamma_multiply(0.12) } else { Color32::TRANSPARENT }, p.moderation),
        Tone::Quiet => (if hot { p.red.gamma_multiply(0.12) } else { Color32::TRANSPARENT }, if hot { p.text_danger } else { p.text_faint }),
    };
    ui.painter().rect_filled(r, theme::cr(8), fill);
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, text, theme::strong_font(12.0), color);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn actions(app: &mut DissonanceApp, ui: &mut Ui, detail: &ServerDetail, acc: Access, f: &ModFlag, member: Option<&dissonance_core::models::Member>) {
    let p = theme::pal();
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if key(ui, icons::CHECK, t("automod.action.dismiss"), Tone::Neutral).clicked() {
            resolve(app, &detail.id, &f.id, "dismiss");
        }
        if acc.delete && f.message_id.is_some() && key(ui, icons::TRASH_2, t("automod.action.delete"), Tone::Danger).clicked() {
            resolve(app, &detail.id, &f.id, "delete");
        }
        if let (true, Some(m)) = (acc.members, member) {
            let pending = |app: &mut DissonanceApp, action: &'static str| {
                app.automod_after = Some(After { server_id: detail.id.clone(), user_id: m.user_id.clone(), flag_id: f.id.clone(), action });
            };
            if key(ui, icons::CLOCK, t("automod.action.timeout"), Tone::Moderation).clicked() {
                pending(app, "timeout");
                super::timeout::open(app, &detail.id, &m.user_id, &m.display_name);
            }
            if key(ui, icons::LOG_OUT, t("automod.action.kick"), Tone::Quiet).clicked() {
                pending(app, "kick");
                app.confirm = Some(crate::app::Confirm::KickMember(detail.id.clone(), m.user_id.clone(), m.display_name.clone()));
            }
            if key(ui, icons::BAN, t("automod.action.ban"), Tone::Quiet).clicked() {
                pending(app, "ban");
                app.confirm = Some(crate::app::Confirm::BanMember(detail.id.clone(), m.user_id.clone(), m.display_name.clone()));
            }
        }
        if let Some(message_id) = &f.message_id {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = format!("{}  {}", t("automod.jump"), icons::ARROW_UP_RIGHT);
                let resp = ui.add(egui::Label::new(RichText::new(label).font(theme::strong_font(12.0)).color(p.link)).sense(Sense::click()));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    // The same jump as search: its channel, then flash it once it renders.
                    app.server_settings = None;
                    let _ = app.cmd_tx.send(Cmd::OpenSearchHit { server_id: detail.id.clone(), channel_id: f.channel_id.clone() });
                    app.highlight_msg = Some((message_id.clone(), std::time::Instant::now()));
                    app.highlight_scroll_pending = true;
                }
            });
        }
    });
}
