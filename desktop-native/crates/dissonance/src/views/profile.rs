//! User profile card (modal), opened from avatars and names anywhere. A port
//! of the web's `UserProfileModal.tsx`: a cover in the person's colour with
//! the photo over it and the name beside it, the dates in two tiles, the most
//! played games as rows of icon, name and play time (the WoW character under
//! its game, `WowCharacterLine.tsx`), and the friends and servers in common
//! in one row.

use crate::widgets::Tip as _;
use super::game_card;
use crate::app::{DissonanceApp, ToastKind};
use crate::i18n::{t, tf};
use crate::widgets::{self, Avatar};
use crate::{icons, theme};
use dissonance_core::models::{GameStat, Profile, WowCharacter};
use dissonance_core::Cmd;
use egui::{Align2, Color32, Context, CornerRadius, FontId, Frame, Margin, Pos2, Rect, Response, ScrollArea, Sense, Stroke, Ui, Vec2};

const WIDTH: f32 = 400.0;
const BANNER_H: f32 = 96.0;
/// Without a banner of their own: the theme's accent.
fn default_banner() -> Color32 {
    crate::theme::pal().accent
}

pub fn modal(app: &mut DissonanceApp, ctx: &Context) {
    let Some(user_id) = app.profile_open.clone() else { return };
    let p = theme::pal();
    let mut close = false;
    let m = egui::Modal::new(egui::Id::new("profile_modal"))
        .frame(
            Frame::NONE
                .fill(p.column)
                .corner_radius(crate::theme::cr(18))
                .stroke(Stroke::new(1.0_f32, p.surface))
                .shadow(egui::Shadow { offset: [0, 24], blur: 60, spread: 0, color: Color32::from_black_alpha(128) }),
        )
        .show(ctx, |ui| {
            ui.set_width(WIDTH);
            ui.set_max_height(ctx.screen_rect().height() * 0.9);
            ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                body(app, ui, &user_id, &mut close);
            });
        });
    if close || m.should_close() {
        app.profile_open = None;
    }
}

/// `text-[10px] font-extrabold uppercase tracking-[0.1em] text-[#858B98]`.
fn eyebrow(ui: &mut Ui, text: &str) {
    let g = game_card::tracked(ui, text, theme::strong_font(10.0), theme::text_faint(), 0.1, ui.available_width());
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), g.size().y), Sense::hover());
    ui.painter().galley(rect.min, g, theme::text_faint());
}

/// A rounded tile in the darker surface (`rounded-[11px] bg-[#1B1C20]`).
fn tile_frame() -> Frame {
    Frame::NONE.fill(theme::pal().main_bg).corner_radius(crate::theme::cr(11)).inner_margin(Margin::symmetric(12, 8))
}

/// A 24 px chip (`h-6 px-2.5 rounded-[7px] text-[11.5px]`), optional icon.
fn chip(ui: &mut Ui, icon: Option<&str>, text: &str, fg: Color32, bg: Color32, max_w: f32) -> Response {
    let font = theme::strong_font(11.5);
    let icon_w = if icon.is_some() { 12.0 + 4.0 } else { 0.0 };
    let text_w = ui.painter().layout_no_wrap(text.to_string(), font.clone(), fg).size().x;
    let w = (text_w + icon_w + 20.0).min(max_w);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::hover());
    ui.painter().rect_filled(rect, crate::theme::cr(7), bg);
    let mut x = rect.left() + 10.0;
    if let Some(icon) = icon {
        ui.painter().text(Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, icon, FontId::proportional(12.0), fg);
        x += icon_w;
    }
    let g = widgets::elided(ui, text, font, fg, rect.right() - 10.0 - x);
    ui.painter().galley(Pos2::new(x, rect.center().y - g.size().y / 2.0), g, fg);
    resp
}

/// The footer's 38 px buttons (`h-[38px] rounded-[11px] text-[13px] font-extrabold`).
fn action(ui: &mut Ui, icon: &str, icon_color: Option<Color32>, text: &str, primary: bool, enabled: bool, width: Option<f32>) -> Response {
    let p = theme::pal();
    let font = theme::strong_font(13.0);
    let fg = if primary { Color32::WHITE } else { p.text_muted.lerp_to_gamma(p.text, 0.6) };
    let g = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let content = 15.0 + 6.0 + g.size().x;
    let w = width.unwrap_or(content + 28.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 38.0), if enabled { Sense::click() } else { Sense::hover() });
    let hot = enabled && resp.hovered();
    let bg = match (primary, hot) {
        (true, false) => p.accent,
        (true, true) => p.accent_hover,
        (false, false) => p.surface,
        (false, true) => p.input_bg,
    };
    let fade = if enabled { 1.0 } else { 0.5 };
    ui.painter().rect_filled(rect, crate::theme::cr(11), bg.gamma_multiply(fade));
    let x = rect.center().x - content / 2.0;
    ui.painter().text(Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, icon, FontId::proportional(15.0), icon_color.unwrap_or(fg).gamma_multiply(fade));
    ui.painter().galley(Pos2::new(x + 21.0, rect.center().y - g.size().y / 2.0), g, fg.gamma_multiply(fade));
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

fn body(app: &mut DissonanceApp, ui: &mut Ui, user_id: &str, close: &mut bool) {
    let p = theme::pal();
    let profile = app.store.profile(user_id);
    let failed = app.profile_failed.contains(user_id);
    let me = app.store.me();

    // Cover: `radial-gradient(circle at 85% 20%, rgba(255,255,255,.18), transparent 40%),
    // linear-gradient(135deg, banner, banner/50% + #141518 at 60%, #1B1C20)`.
    let banner_color = match &profile {
        Some(pr) => pr.banner_color.as_deref().and_then(theme::parse_hex).unwrap_or(default_banner()),
        None => default_banner().gamma_multiply(0.6),
    };
    let (banner, _) = ui.allocate_exact_size(Vec2::new(WIDTH, BANNER_H), Sense::hover());
    let top_round = CornerRadius { nw: 18, ne: 18, sw: 0, se: 0 };
    // 1 px short at the bottom: its soft edge would show under the wash.
    ui.painter().rect_filled(banner.with_max_y(banner.bottom() - 1.0), top_round, banner_color);
    if profile.is_some() {
        // Opaque, base colour included: the fill under it only shapes the
        // anti-aliased top corners.
        let fade = p.main_bg;
        ui.painter().add(game_card::wash(banner, top_round, |u, v| {
            // Along the 135° line: 0 at the top left corner, 1 at the bottom right.
            let t = (u * WIDTH + v * BANNER_H) / (WIDTH + BANNER_H);
            let base = banner_color.lerp_to_gamma(fade, if t < 0.6 { t / 1.2 } else { 0.5 + 0.5 * (t - 0.6) / 0.4 });
            // The farthest corner from (85%, 20%) is the bottom left one.
            let reach = (0.85f32 * WIDTH).hypot(0.8 * BANNER_H);
            let d = ((u - 0.85) * WIDTH).hypot((v - 0.2) * BANNER_H) / reach;
            base.lerp_to_gamma(Color32::WHITE, (0.18 * (1.0 - d / 0.4)).max(0.0))
        }));
    }

    // Close: 30 px, 9 px corners, top right.
    let x = Rect::from_min_size(banner.right_top() + Vec2::new(-12.0 - 30.0, 12.0), Vec2::splat(30.0));
    let xr = ui.interact(x, ui.id().with("close"), Sense::click());
    ui.painter().rect_filled(x, crate::theme::cr(9), p.rail.gamma_multiply(if xr.hovered() { 0.8 } else { 0.55 }));
    ui.painter().text(x.center(), Align2::CENTER_CENTER, icons::X, FontId::proportional(15.0), p.text);
    if xr.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("common.close")).clicked() {
        *close = true;
    }

    let Some(pr) = profile else {
        Frame::NONE.inner_margin(Margin::same(16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if failed {
                ui.label(theme::muted(t("profile.loadFailed")));
            } else {
                for w in [128.0, ui.available_width()] {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(w, if w > 128.0 { 48.0 } else { 16.0 }), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(if w > 128.0 { 12 } else { 4 }), p.surface);
                    ui.add_space(12.0);
                }
            }
        });
        return;
    };

    Frame::NONE.inner_margin(Margin { left: 16, right: 16, top: 0, bottom: 16 }).show(ui, |ui| {
        ui.set_width(WIDTH - 32.0);
        header(app, ui, user_id, &pr);
        details(app, ui, user_id, &pr);
        footer(app, ui, user_id, &pr, me.as_ref().is_some_and(|m| m.id == user_id), close);
    });
}

/// The photo pulled 40 px up into the cover, name and status beside it,
/// then what is being played and the bio.
fn header(app: &DissonanceApp, ui: &mut Ui, user_id: &str, pr: &Profile) {
    let p = theme::pal();
    let status = super::status_of(app, user_id);
    let status_color = widgets::status_color(status.as_deref());
    let owner = super::current_server(app).is_some_and(|d| d.owner_id.as_deref() == Some(user_id));

    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 84.0 - 40.0), Sense::hover());
    let outer = Rect::from_min_size(Pos2::new(row.left(), row.top() - 40.0), Vec2::splat(84.0));
    // `border-4 border-[#141518]` around the photo, in its shape.
    ui.painter().rect_filled(outer, crate::theme::cr(24), p.column);
    let photo = outer.shrink(4.0);
    Avatar::new(&pr.display_name, user_id, photo.width())
        .playing(true)
        .url(super::media_url(app, pr.avatar_url.as_deref()))
        .paint_at(ui, photo);
    // The status mark sits on the outer box's corner (`-right-1 -bottom-1`).
    widgets::paint_status(ui, Rect::from_min_max(outer.max - Vec2::splat(76.0), outer.max), status_color, p.column, super::is_mobile(app, user_id));

    let x = outer.right() + 12.0;
    let room = row.right() - x - if owner { 22.0 } else { 0.0 };
    let label = widgets::elided(ui, super::status_label(status.as_deref()), theme::strong_font(12.0), status_color, room);
    let name = widgets::elided(ui, &pr.display_name, theme::strong_font(20.0), p.text, room);
    let status_top = outer.bottom() - 4.0 - label.size().y;
    let name_top = status_top - 2.0 - name.size().y;
    let name_w = name.size().x;
    ui.painter().galley(Pos2::new(x, status_top), label, status_color);
    ui.painter().galley(Pos2::new(x, name_top), name.clone(), p.text);
    if owner {
        let at = Pos2::new(x + name_w + 6.0, name_top + name.size().y / 2.0);
        ui.painter().text(at, Align2::LEFT_CENTER, icons::CROWN, FontId::proportional(15.0), p.yellow);
    }

    if let Some(g) = pr.playing_now.as_ref().filter(|_| pr.show_game_activity) {
        ui.add_space(12.0);
        let text = widgets::elided(ui, &tf("game.playing", &[("game", &g.name)]), theme::strong_font(12.0), p.green, ui.available_width() - 20.0);
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), text.size().y.max(14.0)), Sense::hover());
        ui.painter().text(Pos2::new(r.left(), r.center().y), Align2::LEFT_CENTER, icons::GAMEPAD_2, FontId::proportional(14.0), p.green);
        ui.painter().galley(Pos2::new(r.left() + 20.0, r.center().y - text.size().y / 2.0), text, p.green);
    }
    if let Some(bio) = pr.bio.as_deref().filter(|b| !b.trim().is_empty()) {
        ui.add_space(12.0);
        let para = super::markdown::inline(bio, 14.0, p.text_muted.lerp_to_gamma(p.text, 0.6));
        super::markdown::paint_inline(ui, para);
    }
}

/// Date tiles, roles, games and what is in common.
fn details(app: &mut DissonanceApp, ui: &mut Ui, user_id: &str, pr: &Profile) {
    let p = theme::pal();
    let date = |s: &Option<String>| super::parse_time(s).map(|d| crate::i18n::date(&d, crate::i18n::DateStyle::Medium));
    let member = date(&pr.member_since).unwrap_or_default();
    let friends = if pr.is_friend { date(&pr.friends_since) } else { None };

    ui.add_space(14.0);
    let tiles: Vec<(&str, String)> = std::iter::once(("profile.memberTile", member))
        .chain(friends.map(|f| ("profile.friendsTile", f)))
        .collect();
    let gap = 8.0;
    let tile_w = (ui.available_width() - gap * (tiles.len() as f32 - 1.0)) / tiles.len() as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (key, value) in &tiles {
            tile_frame().show(ui, |ui| {
                ui.set_width(tile_w - 24.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.vertical(|ui| {
                    eyebrow(ui, t(key));
                    ui.add_space(4.0);
                    let g = widgets::elided(ui, value, theme::strong_font(13.0), p.text, tile_w - 24.0);
                    let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                    ui.painter().galley(r.min, g, p.text);
                });
            });
        }
    });

    // Roles: the owner's crown and the member's roles.
    if let Some(d) = super::current_server(app) {
        let owner = d.owner_id.as_deref() == Some(user_id);
        let mut roles = Vec::new();
        if let Some(m) = d.members.iter().find(|m| m.user_id == user_id) {
            roles = d.roles.iter().filter(|r| !r.is_default && m.role_ids.contains(&r.id)).collect::<Vec<_>>();
            if roles.is_empty() {
                if let Some(full) = m.role.as_ref().and_then(|r| d.roles.iter().find(|x| x.id == r.id && !x.is_default)) {
                    roles.push(full);
                }
            }
            roles.sort_by_key(|r| r.position);
        }
        if owner || !roles.is_empty() {
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                let max = ui.available_width();
                if owner {
                    chip(ui, Some(icons::CROWN), t("common.owner"), p.yellow, p.yellow.gamma_multiply(0.15), max);
                }
                for r in roles {
                    chip(ui, None, &r.name, p.text_muted, p.main_bg, max);
                }
            });
        }
    }

    if pr.show_game_activity && !pr.games.is_empty() {
        ui.add_space(16.0);
        eyebrow(ui, t("profile.mostPlayed"));
        ui.add_space(8.0);
        // Most played first (web).
        let mut games: Vec<&GameStat> = pr.games.iter().collect();
        games.sort_by(|a, b| b.total_seconds.cmp(&a.total_seconds));
        for (i, g) in games.into_iter().enumerate() {
            if i > 0 {
                ui.add_space(12.0);
            }
            game_row(app, ui, user_id, g);
            if let Some(c) = &g.character {
                ui.add_space(10.0);
                // Every character the addon saved (web `WowCharacterList`); an
                // older server only knows the last one.
                if pr.wow_characters.is_empty() {
                    character_card(ui, c);
                    ui.add_space(8.0);
                    super::armory::more_details(app, ui, user_id, None);
                } else {
                    super::armory::character_list(app, ui, user_id, &pr.wow_characters);
                }
                if pr.is_self {
                    addon_update_button(app, ui);
                }
            }
        }
    }

    if !pr.is_self && (!pr.mutual_friends.is_empty() || !pr.mutual_servers.is_empty()) {
        ui.add_space(16.0);
        eyebrow(ui, t("profile.inCommon"));
        ui.add_space(8.0);
        in_common(app, ui, pr);
    }
}

/// "Atualizar addon" under the own WoW character: only when the addon in the
/// game folder is older than the one this app ships (the automatic update
/// still runs; this is a warning and a shortcut, and it also works with the
/// addon option off). Windows only, like the addon itself.
fn addon_update_button(app: &mut DissonanceApp, ui: &mut Ui) {
    if !cfg!(windows) {
        return;
    }
    // The folder is read at most every few seconds, not on every frame.
    let id = ui.id().with("wow-addon-outdated");
    let now = ui.input(|i| i.time);
    let cached = ui.data(|d| d.get_temp::<(f64, Option<(String, String)>)>(id));
    let outdated = match cached {
        Some((at, v)) if now - at < 5.0 => v,
        _ => {
            let v = dissonance_core::games::wow::outdated();
            ui.data_mut(|d| d.insert_temp(id, (now, v.clone())));
            v
        }
    };
    let Some((_, bundled)) = outdated else { return };
    ui.add_space(8.0);
    let label = tf("wow.addon.update", &[("version", &bundled)]);
    if action(ui, icons::DOWNLOAD, None, &label, false, true, None).clicked() {
        if dissonance_core::games::wow::update_outdated() {
            app.toast(ToastKind::Success, t("wow.addon.updated"));
        } else {
            app.toast(ToastKind::Error, t("wow.addon.updateFailed"));
        }
        ui.data_mut(|d| d.remove::<(f64, Option<(String, String)>)>(id));
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(5));
}

/// A game (web `GameRow`): its 26 px icon (the one the person's app sent, as in a voice
/// channel; else its initial), the name, the play time.
fn game_row(app: &mut DissonanceApp, ui: &mut Ui, user_id: &str, g: &GameStat) {
    let p = theme::pal();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
    let icon = Rect::from_min_size(rect.min, Vec2::splat(26.0));
    let sent = g.icon.then(|| {
        // The same key as the voice channel's badge: one picture for both.
        let key = format!("icon:{}:{}", user_id.to_lowercase(), g.name.to_lowercase());
        let source = || dissonance_core::cmd::GameArtSource::Icon { user_id: user_id.to_string(), game: g.name.clone() };
        app.game_art(ui.ctx(), &key, source)
    });
    game_card::icon(ui, icon, &g.name, 8.0, sent.flatten().as_ref());
    let time = ui.painter().layout_no_wrap(play_time(g.total_seconds), theme::strong_font(11.5), p.text_faint);
    let time_x = rect.right() - time.size().x;
    ui.painter().galley(Pos2::new(time_x, rect.center().y - time.size().y / 2.0), time, p.text_faint);
    let x = icon.right() + 10.0;
    let name = widgets::elided(ui, &g.name, theme::strong_font(13.0), p.text, (time_x - 10.0 - x).max(20.0));
    ui.painter().galley(Pos2::new(x, rect.center().y - name.size().y / 2.0), name, p.text);
}

/// The WoW character under its game (web `WowCharacterLine`): a stripe in
/// the class colour, the class picture, a "Personagem" light, name and
/// class, the level big on the right; race and map; how old that is.
pub(super) fn character_card(ui: &mut Ui, c: &WowCharacter) {
    let p = theme::pal();
    let accent = game_card::wow_accent();
    let class = game_card::wow_class(Some(&c.class_file));
    let class_color = class.map(|k| k.color).unwrap_or(p.text_muted);
    let class_name = c
        .class
        .clone()
        .filter(|s| !s.is_empty())
        .or_else(|| game_card::class_label(Some(&c.class_file)).map(str::to_string))
        .unwrap_or_else(|| c.class_file.clone());

    let shown = Frame::NONE.fill(p.main_bg).corner_radius(crate::theme::cr(12)).inner_margin(Margin::same(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
        game_card::paint_class_icon(ui, Rect::from_min_size(row.min, Vec2::splat(40.0)), &c.class_file);

        // Level, big, on the right.
        let level = ui.painter().layout_no_wrap(c.level.to_string(), theme::strong_font(26.0), accent);
        let label = game_card::tracked(ui, t("game.levelLabel"), theme::strong_font(8.0), p.text_faint, 0.12, 80.0);
        let col_w = level.size().x.max(label.size().x);
        let col_x = row.right() - col_w / 2.0;
        let col_h = level.size().y + 2.0 + label.size().y;
        let col_top = row.center().y - col_h / 2.0;
        ui.painter().galley(Pos2::new(col_x - level.size().x / 2.0, col_top), level.clone(), accent);
        ui.painter().galley(Pos2::new(col_x - label.size().x / 2.0, col_top + level.size().y + 2.0), label, p.text_faint);

        // "● PERSONAGEM", then name and class.
        let x = row.left() + 40.0 + 10.0;
        let w = row.right() - col_w - 10.0 - x;
        let eyebrow = game_card::tracked(ui, t("wow.character"), theme::strong_font(10.0), accent, 0.1, w - 14.0);
        let mut job = egui::text::LayoutJob::default();
        job.append(&c.name, 0.0, egui::TextFormat { font_id: theme::strong_font(15.0), color: p.text, valign: egui::Align::BOTTOM, ..Default::default() });
        job.append(&format!(" {class_name}"), 0.0, egui::TextFormat { font_id: theme::strong_font(12.0), color: class_color, valign: egui::Align::BOTTOM, ..Default::default() });
        job.wrap = egui::text::TextWrapping::truncate_at_width(w);
        let name = ui.fonts(|f| f.layout_job(job));
        let block = eyebrow.size().y + 4.0 + name.size().y;
        let top = row.center().y - block / 2.0;
        let dot = Pos2::new(x + 4.0, top + eyebrow.size().y / 2.0);
        ui.painter().circle_filled(dot, 7.0, accent.gamma_multiply(0.15));
        ui.painter().circle_filled(dot, 4.0, accent);
        let eyebrow_h = eyebrow.size().y;
        ui.painter().galley(Pos2::new(x + 14.0, top), eyebrow, accent);
        ui.painter().galley(Pos2::new(x, top + eyebrow_h + 4.0), name, p.text);

        // Race (with the faction's crest) and the last map.
        let race = c.race.as_deref().filter(|s| !s.is_empty());
        let zone = c.zone.as_deref().filter(|s| !s.is_empty());
        if race.is_some() || zone.is_some() {
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                if let Some(race) = race {
                    let crest = game_card::faction(c.race_file.as_deref(), c.faction.as_deref());
                    pill(ui, race, crest.map(Pill::Crest).unwrap_or(Pill::None));
                }
                if let Some(zone) = zone {
                    pill(ui, zone, Pill::Icon(icons::MAP_PIN, accent)).tip(t("wow.lastMap"));
                }
            });
        }

        // The game only saves the character on /reload and logout.
        if let Some(updated) = game_card::updated_ago(c.at) {
            ui.add_space(10.0);
            let mut job = egui::text::LayoutJob::default();
            job.append(&updated, 0.0, egui::TextFormat { font_id: theme::strong_font(10.5), color: p.text_muted, ..Default::default() });
            job.append(&format!(" · {}", t("wow.updatedHint")), 0.0, egui::TextFormat { font_id: FontId::proportional(10.5), color: p.text_faint, ..Default::default() });
            job.wrap.max_width = ui.available_width() - 18.0;
            let g = ui.fonts(|f| f.layout_job(job));
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), g.size().y), Sense::hover());
            ui.painter().text(Pos2::new(r.left(), r.top() + 1.0), Align2::LEFT_TOP, icons::HISTORY, FontId::proportional(12.0), p.text_faint);
            ui.painter().galley(Pos2::new(r.left() + 18.0, r.top()), g, p.text_faint);
        }
    });
    let rect = shown.response.rect;
    // `inset 0 0 0 1px accent/33%` and the class stripe, cut by the corners.
    ui.painter().rect_stroke(rect, crate::theme::cr(12), Stroke::new(1.0_f32, accent.gamma_multiply(0.33)), egui::StrokeKind::Inside);
    let stripe = Rect::from_min_max(rect.min, Pos2::new(rect.left() + 3.0, rect.bottom()));
    ui.painter().with_clip_rect(stripe).rect_filled(rect, crate::theme::cr(12), class_color);
}

enum Pill {
    None,
    Crest(game_card::Faction),
    Icon(&'static str, Color32),
}

/// A 26 px pill on the darkest background (`h-[26px] rounded-lg bg-[#0F1013]`).
fn pill(ui: &mut Ui, text: &str, lead: Pill) -> Response {
    let p = theme::pal();
    let font = theme::strong_font(11.5);
    let lead_w = match lead {
        Pill::None => 0.0,
        Pill::Crest(_) => 16.0 + 6.0,
        Pill::Icon(..) => 13.0 + 6.0,
    };
    let max = ui.available_width();
    let text_w = ui.painter().layout_no_wrap(text.to_string(), font.clone(), p.text).size().x;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new((text_w + lead_w + 16.0).min(max), 26.0), Sense::hover());
    ui.painter().rect_filled(rect, crate::theme::cr(8), p.rail);
    let mut x = rect.left() + 8.0;
    match lead {
        Pill::None => {}
        Pill::Crest(which) => {
            game_card::paint_faction_icon(ui, Rect::from_min_size(Pos2::new(x, rect.center().y - 8.0), Vec2::splat(16.0)), which);
        }
        Pill::Icon(icon, color) => {
            ui.painter().text(Pos2::new(x + 6.5, rect.center().y), Align2::CENTER_CENTER, icon, FontId::proportional(13.0), color);
        }
    }
    x += lead_w;
    let g = widgets::elided(ui, text, font, p.text, rect.right() - 8.0 - x);
    ui.painter().galley(Pos2::new(x, rect.center().y - g.size().y / 2.0), g, p.text);
    resp
}

/// Friends (up to three photos and a count) and servers in common, one row.
fn in_common(app: &DissonanceApp, ui: &mut Ui, pr: &Profile) {
    let p = theme::pal();
    tile_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if !pr.mutual_friends.is_empty() {
                let shown = pr.mutual_friends.len().min(3);
                let (faces, _) = ui.allocate_exact_size(Vec2::new(6.0 + 22.0 + 16.0 * (shown as f32 - 1.0), 26.0), Sense::hover());
                for (i, f) in pr.mutual_friends.iter().take(3).enumerate() {
                    let r = Rect::from_min_size(Pos2::new(faces.left() + 6.0 + 16.0 * i as f32, faces.center().y - 11.0), Vec2::splat(22.0));
                    // 6 px-radius squares with a ring of the tile's fill (web `MiniAvatar`).
                    ui.painter().rect_filled(r.expand(2.0), crate::theme::cr(8), p.main_bg);
                    Avatar::new(&f.display_name, &f.id, 22.0).square().url(super::media_url(app, f.avatar_url.as_deref())).paint_at(ui, r);
                }
                let n = pr.mutual_friends.len();
                let text = if n == 1 { t("profile.oneFriend").to_string() } else { tf("profile.friendsCount", &[("n", &n.to_string())]) };
                let names = pr.mutual_friends.iter().map(|f| f.display_name.as_str()).collect::<Vec<_>>().join(", ");
                let g = widgets::elided(ui, &text, theme::strong_font(12.0), p.text, 120.0);
                let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x, 26.0), Sense::hover());
                ui.painter().galley(Pos2::new(r.left(), r.center().y - g.size().y / 2.0), g, p.text_muted.lerp_to_gamma(p.text, 0.6));
                resp.tip(names);
            }
            if !pr.mutual_servers.is_empty() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true), |ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                    for s in pr.mutual_servers.iter().rev() {
                        let font = theme::strong_font(11.0);
                        let g = widgets::elided(ui, &s.name, font, p.text_muted, 144.0 - 16.0);
                        let (r, _) = ui.allocate_exact_size(Vec2::new(g.size().x + 16.0, 20.0), Sense::hover());
                        ui.painter().rect_filled(r, crate::theme::cr(6), p.surface);
                        ui.painter().galley(r.center() - g.size() / 2.0, g, p.text_muted);
                    }
                });
            }
        });
    });
}

fn footer(app: &mut DissonanceApp, ui: &mut Ui, user_id: &str, pr: &Profile, is_me: bool, close: &mut bool) {
    let p = theme::pal();
    ui.add_space(16.0);
    if is_me || pr.is_self {
        ui.label(egui::RichText::new(t("profile.self")).size(12.0).color(p.text_faint));
        return;
    }
    if app.store.is_blocked(user_id) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let note_w = ui.available_width() - 130.0;
            ui.allocate_ui(Vec2::new(note_w, 38.0), |ui| {
                ui.add(egui::Label::new(egui::RichText::new(tf("block.profileNote", &[("name", &pr.display_name)])).size(12.0).color(p.text_muted)).wrap());
            });
            if action(ui, icons::BAN, None, t("block.undo"), false, true, None).clicked() {
                let _ = app.cmd_tx.send(Cmd::SetBlocked { user_id: user_id.to_string(), name: pr.display_name.clone(), blocked: false });
            }
        });
        return;
    }
    let is_friend = pr.is_friend || app.store.is_friend(user_id);
    let incoming = app.store.friend_requests().incoming.iter().any(|r| r.user.id == user_id);
    if !is_friend && incoming {
        ui.label(egui::RichText::new(tf("profile.sentYouRequest", &[("name", &pr.display_name)])).size(12.0).color(p.text_muted));
        return;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        // The second button's width first: "Mensagem" takes the rest (flex-1).
        let (second_icon, second_text, second_color, enabled, hover) = if is_friend {
            let friend = app.store.friends().into_iter().find(|f| f.id == user_id);
            let allowed = friend.as_ref().is_none_or(|f| f.allow_nudges);
            let wait = app.nudge_wait(user_id);
            let hover = if !allowed {
                tf("nudge.disabled", &[("name", &pr.display_name)])
            } else if wait > 0 {
                tf("nudge.againIn", &[("time", &format!("{}:{:02}", wait / 60, wait % 60))])
            } else {
                tf("nudge.title", &[("name", &pr.display_name)])
            };
            (icons::BELL_RING, t(if wait > 0 { "nudge.done" } else { "nudge.button" }).to_string(), None, allowed && wait == 0, Some(hover))
        } else {
            let sent = app.friend_requests_sent.contains(user_id)
                || app.store.friend_requests().outgoing.iter().any(|r| r.user.id == user_id);
            if sent {
                (icons::CHECK, t("profile.requestSent").to_string(), Some(p.green), false, None)
            } else {
                (icons::USER_PLUS, t("profile.add").to_string(), None, true, None)
            }
        };
        let second_w = ui.painter().layout_no_wrap(second_text.clone(), theme::strong_font(13.0), p.text).size().x + 15.0 + 6.0 + 28.0;
        // The Block key (38 px) closes the row.
        let msg_w = ui.available_width() - 8.0 - second_w - 8.0 - 38.0;
        if action(ui, icons::MESSAGE_SQUARE, None, t("chat.message"), true, true, Some(msg_w)).clicked() {
            let _ = app.cmd_tx.send(Cmd::OpenDm { user_id: user_id.to_string() });
            *close = true;
        }
        let resp = action(ui, second_icon, second_color, &second_text, false, enabled, Some(second_w));
        // A disabled button still senses hover (see `action`), so one tooltip fits both.
        let resp = match hover {
            Some(h) => resp.tip(h),
            None => resp,
        };
        let block = ui.add(widgets::IconButton::new(icons::BAN, t("block.action")).size(38.0, 16.0));
        if block.clicked() {
            app.confirm = Some(crate::app::Confirm::BlockUser(user_id.to_string(), pr.display_name.clone()));
            *close = true;
        }
        if resp.clicked() {
            if is_friend {
                let _ = app.cmd_tx.send(Cmd::Nudge { user_id: user_id.to_string() });
            } else {
                // Optimistic: the button flips to "Request sent" at once;
                // a failure rolls it back with an error toast.
                app.friend_requests_sent.insert(user_id.to_string());
                let _ = app.cmd_tx.send(Cmd::SendFriendRequest { target: user_id.to_string() });
            }
        }
    });
}

fn play_time(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let (h, m) = (h.to_string(), m.to_string());
    if h != "0" { tf("game.hoursMinutes", &[("h", &h), ("m", &m)]) } else { tf("game.minutes", &[("m", &m)]) }
}
