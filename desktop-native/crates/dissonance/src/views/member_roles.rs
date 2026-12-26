//! A member's roles (the web's `MemberRolesDialog`): a header tinted with
//! their top role's colour, a search, one card per role with a switch,
//! "n of total" and Done. Roles above mine show a lock and can't change.

use crate::widgets::Tip as _;
use crate::app::DissonanceApp;
use crate::i18n::{t, tf};
use crate::widgets::{self, Avatar};
use crate::{icons, theme};
use dissonance_core::Cmd;
use egui::{Align, Align2, Color32, Context, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText, Sense, Stroke, Vec2};

/// The open dialog: whose roles, in which server, and the search.
#[derive(Clone, Default)]
pub struct MemberRoles {
    pub server_id: String,
    pub user_id: String,
    pub query: String,
}

pub fn open(app: &mut DissonanceApp, server_id: &str, user_id: &str) {
    app.member_roles = Some(MemberRoles { server_id: server_id.to_string(), user_id: user_id.to_string(), query: String::new() });
}

const W: f32 = 416.0;

pub fn dialog(app: &mut DissonanceApp, ctx: &Context) {
    // Screenshot runs: `DISSONANCE_OPEN=roles:<server>/<user>` opens it once
    // the server is loaded.
    if crate::shot::Shot::active() {
        static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Some((server, user)) = std::env::var("DISSONANCE_OPEN").ok().and_then(|v| v.strip_prefix("roles:").and_then(|r| r.split_once('/').map(|(a, b)| (a.to_string(), b.to_string())))) {
            if app.store.server_detail(&server).is_some() && !DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
                open(app, &server, &user);
            }
        }
    }
    let Some(mut state) = app.member_roles.take() else { return };
    let Some(detail) = app.store.server_detail(&state.server_id) else { return };
    let Some(member) = detail.members.iter().find(|m| m.user_id == state.user_id).cloned() else { return };
    let p = theme::pal();
    let line = theme::shade(p.rail_bg, 1.25);
    let mut roles: Vec<_> = detail.roles.iter().filter(|r| !r.is_default).cloned().collect();
    roles.sort_by_key(|r| r.position);
    let held = roles.iter().filter(|r| member.role_ids.contains(&r.id)).count();
    let q = state.query.trim().to_lowercase();
    let mut close = false;

    let m = egui::Modal::new(egui::Id::new("member_roles"))
        .frame(Frame::NONE.fill(p.rail_bg).corner_radius(crate::theme::cr(16)).stroke(Stroke::new(1.0_f32, line)))
        .show(ctx, |ui| {
            ui.set_width(W);
            ui.spacing_mut().item_spacing.y = 0.0;

            // Header, washed with their top role's colour.
            let head = Frame::NONE.inner_margin(Margin::symmetric(20, 16)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let url = super::media_url(app, member.avatar_url.as_deref());
                    ui.add(Avatar::new(&member.display_name, &member.user_id, 40.0).url(url).square());
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(t("serverSettings.tabs.roles")).font(theme::strong_font(16.0)).color(p.text));
                        ui.label(RichText::new(&member.display_name).size(12.0).color(p.text_muted));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
                        let hovered = resp.hovered();
                        ui.painter().rect_filled(r, crate::theme::cr(12), if hovered { p.surface } else { Color32::from_black_alpha(60) });
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::X, FontId::proportional(18.0), if hovered { p.text } else { p.text_muted });
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("common.close")).clicked() {
                            close = true;
                        }
                    });
                });
            });
            let hr = head.response.rect;
            if let Some(c) = member.color.as_deref().and_then(theme::parse_hex) {
                // linear-gradient(120deg, colour 24%, transparent 70%)
                let wash = super::game_card::wash(hr.shrink(1.0), CornerRadius { nw: 15, ne: 15, sw: 0, se: 0 }, |x, y| {
                    let k = ((x * 0.87 + y * 0.5) / 0.7 / 1.37).clamp(0.0, 1.0);
                    c.gamma_multiply(0.24 * (1.0 - k))
                });
                ui.painter().add(wash);
            }
            ui.painter().hline(hr.x_range(), hr.bottom(), Stroke::new(1.0_f32, line));

            // Search.
            Frame::NONE.inner_margin(Margin { left: 20, right: 20, top: 16, bottom: 12 }).show(ui, |ui| {
                widgets::text_field(ui, &mut state.query, t("serverSettings.roles.search"), Some(icons::SEARCH));
            });

            // One card per role.
            let visible: Vec<_> = roles.iter().filter(|r| q.is_empty() || r.name.to_lowercase().contains(&q)).collect();
            Frame::NONE.inner_margin(Margin { left: 20, right: 20, top: 0, bottom: 16 }).show(ui, |ui| {
                egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    if visible.is_empty() {
                        ui.add_space(16.0);
                        ui.vertical_centered(|ui| ui.label(RichText::new(t("serverSettings.roles.noneFound")).size(14.0).color(p.text_faint)));
                        ui.add_space(16.0);
                    }
                    for r in visible {
                        let has = member.role_ids.contains(&r.id);
                        // Same checks as the server: the role, its permissions and who the member is.
                        let blocked = super::role_access::role_assign_block(app, &detail, r, &state.user_id);
                        let editable = blocked.is_none();
                        let color = r.color.as_deref().and_then(theme::parse_hex).unwrap_or_else(|| super::frame::hex(0x99AAB5));
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::click());
                        let alpha = if editable { 1.0 } else { 0.5 };
                        let (fill, edge) = if has {
                            (color.gamma_multiply(0.12), color.gamma_multiply(0.5))
                        } else if resp.hovered() && editable {
                            (p.column, p.border)
                        } else {
                            (p.column, line)
                        };
                        ui.painter().rect(rect, crate::theme::cr(12), fill.gamma_multiply(alpha), Stroke::new(1.0_f32, edge.gamma_multiply(alpha)), egui::StrokeKind::Inside);
                        let chip = Rect::from_min_size(egui::pos2(rect.left() + 12.0, rect.center().y - 16.0), Vec2::splat(32.0));
                        ui.painter().rect_filled(chip, crate::theme::cr(8), color.gamma_multiply(0.16 * alpha));
                        ui.painter().text(chip.center(), Align2::CENTER_CENTER, icons::SHIELD, FontId::proportional(16.0), color.gamma_multiply(alpha));
                        // The switch, then the lock, from the right.
                        let sw = Rect::from_min_size(egui::pos2(rect.right() - 12.0 - 36.0, rect.center().y - 10.0), Vec2::new(36.0, 20.0));
                        ui.painter().rect_filled(sw, crate::theme::cr(10), if has { p.green } else { p.border }.gamma_multiply(alpha));
                        let knob_x = if has { sw.right() - 10.0 } else { sw.left() + 10.0 };
                        ui.painter().circle_filled(egui::pos2(knob_x, sw.center().y), 8.0, Color32::WHITE.gamma_multiply(alpha));
                        let mut right = sw.left() - 10.0;
                        if !editable {
                            ui.painter().text(egui::pos2(right - 7.0, rect.center().y), Align2::CENTER_CENTER, icons::LOCK, FontId::proportional(14.0), p.text_faint);
                            right -= 24.0;
                        }
                        let x = chip.right() + 12.0;
                        let name = widgets::elided(ui, &r.name, theme::strong_font(14.0), p.text, (right - x).max(20.0));
                        ui.painter().galley(egui::pos2(x, rect.center().y - name.size().y / 2.0), name, p.text.gamma_multiply(alpha));
                        let resp = if editable {
                            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                        } else {
                            resp.tip(blocked.unwrap_or_default())
                        };
                        if resp.clicked() && editable {
                            let _ = app.cmd_tx.send(Cmd::SetMemberRole {
                                server_id: state.server_id.clone(),
                                user_id: state.user_id.clone(),
                                role_id: r.id.clone(),
                                add: !has,
                            });
                        }
                    }
                });
            });

            // Footer: "n of total" and Done.
            let top = ui.cursor().min;
            let foot = Frame::NONE.fill(p.column).inner_margin(Margin::symmetric(20, 12)).corner_radius(CornerRadius { nw: 0, ne: 0, sw: 16, se: 16 }).show(ui, |ui| {
                ui.set_width(W - 40.0);
                ui.horizontal(|ui| {
                    let n = held.to_string();
                    let total = roles.len().to_string();
                    ui.label(RichText::new(tf("serverSettings.roles.ofTotal", &[("n", &n), ("total", &total)])).size(12.0).color(p.text_faint));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(widgets::Btn::primary(t("common.done"))).clicked() {
                            close = true;
                        }
                    });
                });
            });
            ui.painter().hline(top.x..=top.x + foot.response.rect.width(), top.y, Stroke::new(1.0_f32, line));
        });
    if m.should_close() {
        close = true;
    }
    if !close {
        app.member_roles = Some(state);
    }
}
