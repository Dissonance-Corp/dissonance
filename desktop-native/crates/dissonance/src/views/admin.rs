//! Admin panel (the Dissonance team, `platform_role::is_team`): analytics dashboard,
//! users, allow-list, sign-up invites. Staff see only the read-only side (web `AdminPage`).
//!
//! The analytics dashboard itself is `admin_bi` (the BI on the daily aggregates).

use crate::widgets::Tip as _;
use crate::app::{AdminTab, Confirm, DissonanceApp};
use crate::widgets::{self, Avatar, IconButton, Tone};
use crate::i18n::{t, tf, tn};
use crate::{icons, theme};
use dissonance_core::platform_role;
use dissonance_core::Cmd;
use egui::{Align, Align2, Color32, Context, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
use std::time::{Duration, Instant};

const AUTO_REFRESH: Duration = Duration::from_secs(30);

pub fn page(app: &mut DissonanceApp, ctx: &Context) {
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        app.admin_open = false;
        return;
    }
    // R9: the team's powers need two-factor sign-in on (the server refuses every admin call
    // without it), so until then the page only asks for it.
    let two_factor = super::two_factor::known_on(app).or_else(|| app.store.me().map(|m| m.two_factor_enabled));
    if two_factor != Some(true) {
        two_factor_required(app, ctx);
        return;
    }
    let p = theme::pal();
    // Staff: no sign-ups, no team log, no entering servers (the server refuses them).
    let full = full_panel(app);
    if !full && matches!(app.admin_tab, AdminTab::Allowlist | AdminTab::Invites | AdminTab::Logs | AdminTab::Federation | AdminTab::Security) {
        app.admin_tab = AdminTab::Dashboard;
    }
    // First open, period change and every 30 s.
    let stale = app.admin_loaded_at.is_none_or(|t| t.elapsed() > AUTO_REFRESH);
    if stale && !app.admin_loading {
        app.admin_loading = true;
        app.admin_loaded_at = Some(Instant::now());
        let _ = app.cmd_tx.send(Cmd::LoadAdmin { filters: app.admin_bi.filters() });
        if full {
            let _ = app.cmd_tx.send(Cmd::LoadAccountInvites);
        }
        // The open count is the badge of the Reports tab.
        let _ = app.cmd_tx.send(Cmd::LoadAdminReports { status: "open".into() });
    }
    ctx.request_repaint_after(AUTO_REFRESH);
    let data = app.store.admin();

    egui::SidePanel::left("admin_nav")
        .exact_width(256.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(p.panel_bg))
        .show(ctx, |ui| {
            let r = ui.max_rect();
            ui.painter().vline(r.right() - 0.5, r.y_range(), Stroke::new(1.0_f32, p.border.gamma_multiply(0.4)));
            Frame::NONE.inner_margin(Margin::same(16)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (b, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                    ui.painter().rect_filled(b, crate::theme::cr(8), p.accent);
                    ui.painter().text(b.center(), Align2::CENTER_CENTER, icons::SHIELD, FontId::proportional(18.0), p.accent_text);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new(t("admin.title")).font(theme::strong_font(14.0)).color(p.text));
                        ui.label(theme::faint("Dissonance"));
                    });
                });
                ui.add_space(16.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                let users = data.as_ref().map(|d| d.users_total).unwrap_or(0);
                let emails = data.as_ref().map(|d| d.allowed_emails.len()).unwrap_or(0) as u64;
                for (tab, icon, label, count) in [
                    (AdminTab::Dashboard, icons::CHART_COLUMN, t("admin.tab.dashboard"), 0),
                    (AdminTab::Servers, icons::SERVER, t("admin.tab.servers"), 0),
                    (AdminTab::Reports, icons::FLAG, t("admin.tab.reports"), app.admin_open_reports as u64),
                    (AdminTab::Users, icons::USERS, t("admin.tab.users"), users),
                    (AdminTab::Allowlist, icons::AT_SIGN, t("admin.tab.allowlist"), emails),
                    (AdminTab::Invites, icons::TICKET, t("admin.tab.invites"), app.account_invites.len() as u64),
                    (AdminTab::Federation, icons::GLOBE, t("admin.tab.federation"), 0),
                    (AdminTab::Security, icons::SHIELD_ALERT, t("admin.tab.security"), 0),
                    (AdminTab::Logs, icons::SCROLL_TEXT, t("admin.tab.logs"), 0),
                ] {
                    if !full && matches!(tab, AdminTab::Allowlist | AdminTab::Invites | AdminTab::Logs | AdminTab::Federation | AdminTab::Security) {
                        continue;
                    }
                    let (resp, trailing) = widgets::NavRow::new(label)
                        .lead(widgets::Lead::Icon(icon))
                        .selected(app.admin_tab == tab)
                        .trailing(if count > 0 { 36.0 } else { 0.0 })
                        .height(36.0)
                        .show(ui);
                    if count > 0 {
                        // Open reports wait for someone: red, like the web.
                        let (fill, ink) = if tab == AdminTab::Reports { (p.red, Color32::WHITE) } else { (p.main_bg, p.text_muted) };
                        let g = ui.fonts(|f| f.layout_no_wrap(count.to_string(), theme::strong_font(11.0), ink));
                        let pill = Rect::from_center_size(trailing.center(), g.size() + Vec2::new(12.0, 4.0));
                        ui.painter().rect_filled(pill, crate::theme::cr(8), fill);
                        ui.painter().galley(pill.center() - g.size() / 2.0, g, ink);
                    }
                    if resp.clicked() {
                        if tab == AdminTab::Invites && app.admin_tab != tab {
                            let _ = app.cmd_tx.send(Cmd::LoadAccountInvites);
                        }
                        // Fresh each time the tab opens.
                        if app.admin_tab != tab {
                            app.admin_server_asked = None;
                            app.admin_logs_asked = false;
                            app.admin_federation_asked = false;
                            app.admin_security_at = None;
                            app.admin_reports_asked = None;
                            app.admin_report_open = None;
                            app.admin_report = None;
                        }
                        app.admin_tab = tab;
                    }
                }
                ui.add_space(16.0);
                widgets::hline(ui);
                ui.add_space(8.0);
                let back = egui::Button::new(RichText::new(format!("{}  {}", icons::ARROW_LEFT, t("admin.backToChat"))).font(theme::strong_font(14.0)).color(p.text_muted))
                    .fill(p.main_bg)
                    .corner_radius(crate::theme::cr(6))
                    .min_size(Vec2::new(ui.available_width(), 36.0));
                if ui.add(back).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    app.admin_open = false;
                }
            });
        });

    egui::CentralPanel::default().frame(Frame::NONE.fill(p.main_bg)).show(ctx, |ui| {
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            Frame::NONE.inner_margin(Margin::same(32)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 12.0;
                if let Some(e) = &app.admin_error {
                    ui.label(RichText::new(e).color(p.red));
                }
                match app.admin_tab {
                    AdminTab::Dashboard => super::admin_bi::dashboard(app, ui, data.as_ref().map(|d| &d.analytics)),
                    AdminTab::Users => users(app, ui),
                    AdminTab::Allowlist => allowlist(app, ui),
                    AdminTab::Invites => invites(app, ui),
                    AdminTab::Servers => servers(app, ui),
                    AdminTab::Logs => logs(app, ui),
                    AdminTab::Reports => reports(app, ui),
                    AdminTab::Federation => federation(app, ui),
                    AdminTab::Security => super::admin_security::tab(app, ui),
                }
            });
        });
    });
}

// ---------------------------------------------------------------------------
// Building blocks
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Users + allow-list
// ---------------------------------------------------------------------------

fn users(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(t("admin.users.title")).font(theme::strong_font(20.0)).color(p.text));
            ui.label(RichText::new(t("admin.users.hint")).size(12.0).color(p.text_faint));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            Frame::NONE.fill(p.panel_bg).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(crate::theme::cr(8)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.set_width(236.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icons::SEARCH).size(14.0).color(p.text_faint));
                    let edit = ui.add(egui::TextEdit::singleline(&mut app.admin_filter).frame(false).hint_text(t("admin.users.search")).desired_width(f32::INFINITY));
                    if edit.changed() {
                        app.admin_filter_at = Some(std::time::Instant::now());
                    }
                });
            });
        });
    });
    let data = app.store.admin();
    let (me, my_role) = app.store.me().map(|m| (m.id, m.role)).unwrap_or_default();
    // The panel reloaded (the list is unfiltered again) while the box still has a search.
    if app.admin_filter_at.is_none() && data.as_ref().is_some_and(|d| !d.users_loading && d.users_query != app.admin_filter.trim()) {
        app.admin_filter_at = Some(std::time::Instant::now() - std::time::Duration::from_secs(1));
    }
    // The search runs on the server, a moment after typing stops.
    if let Some(at) = app.admin_filter_at {
        let wait = std::time::Duration::from_millis(300);
        if at.elapsed() >= wait {
            app.admin_filter_at = None;
            let _ = app.cmd_tx.send(Cmd::AdminUsersPage { query: app.admin_filter.trim().to_string(), after: None });
        } else {
            ui.ctx().request_repaint_after(wait - at.elapsed());
        }
    }
    let all = data.as_ref().map(|d| d.users.clone()).unwrap_or_default();
    let rows: Vec<_> = all.iter().collect();
    let next = data.as_ref().filter(|d| !d.users_loading).and_then(|d| d.users_next.clone().map(|n| (d.users_query.clone(), n)));
    let more = data.as_ref().is_some_and(|d| d.users_next.is_some());
    Frame::NONE.fill(p.panel_bg).corner_radius(crate::theme::cr(8)).stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4))).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        Frame::NONE.fill(p.main_bg).corner_radius(CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let heads = [t("admin.col.user"), t("admin.col.email"), t("admin.col.role"), t("admin.col.actions")];
            user_cells(ui, 16.0, |i, ui| {
                ui.label(RichText::new(heads[i].to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
            });
        });
        // Loading / nobody (web: a line in the table).
        if data.is_none() || rows.is_empty() {
            let text = if data.is_none() { t("admin.users.loading") } else { t("admin.users.none") };
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(13.0), p.text_faint);
        }
        for u in rows {
            Frame::NONE.inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                user_cells(ui, 32.0, |i, ui| match i {
                    0 => middle(ui, 32.0, 32.0, |ui| {
                        ui.add(Avatar::new(&u.display_name, &u.id, 32.0).url(super::media_url(app, u.avatar_url.as_deref())));
                        crate::widgets::cut_label(ui, egui::Label::new(RichText::new(&u.display_name).size(13.0).color(p.text)).truncate());
                    }),
                    1 => middle(ui, 32.0, 20.0, |ui| {
                        crate::widgets::cut_label(ui, egui::Label::new(RichText::new(u.email.as_deref().unwrap_or("—")).size(12.0).color(p.text_muted)).truncate());
                    }),
                    2 => middle(ui, 32.0, 20.0, |ui| {
                        role_badge(ui, &u.role);
                        if u.suspended_at.is_some() {
                            Frame::NONE.fill(p.red.gamma_multiply(0.15)).stroke(Stroke::new(1.0_f32, p.red.gamma_multiply(0.4))).corner_radius(crate::theme::cr(4)).inner_margin(Margin::symmetric(8, 2)).show(ui, |ui| {
                                ui.label(RichText::new(t("admin.suspendedBadge").to_uppercase()).font(theme::strong_font(11.0)).color(p.red));
                            });
                        }
                        if u.two_factor {
                            Frame::NONE.fill(p.green.gamma_multiply(0.15)).stroke(Stroke::new(1.0_f32, p.green.gamma_multiply(0.4))).corner_radius(crate::theme::cr(4)).inner_margin(Margin::symmetric(8, 2)).show(ui, |ui| {
                                ui.label(RichText::new("2FA").font(theme::strong_font(11.0)).color(p.green));
                            })
                            .response
                            .tip(t("admin.twoFactorBadgeTip"));
                        }
                    }),
                    // Right-aligned (web), drawn right to left: Suspend / Reinstate, Disconnect, "Papel".
                    _ => {
                        let can_act = platform_role::can_act_on((&me, &my_role), (&u.id, &u.role));
                        let suspended = u.suspended_at.is_some();
                        if can_act && suspended {
                            let label = format!("{}  {}", icons::ROTATE_CCW, t("admin.unsuspend"));
                            let b = egui::Button::new(RichText::new(label).font(theme::strong_font(12.0)).color(p.green)).fill(p.green.gamma_multiply(0.15)).corner_radius(crate::theme::cr(4));
                            if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                app.confirm = Some(Confirm::AdminSuspend(u.id.clone(), u.display_name.clone(), false));
                            }
                        } else if can_act {
                            let label = format!("{}  {}", icons::BAN, t("admin.suspend"));
                            let b = egui::Button::new(RichText::new(label).font(theme::strong_font(12.0)).color(Color32::WHITE)).fill(p.red).corner_radius(crate::theme::cr(4));
                            if ui.add(b).tip(t("admin.suspendTip")).clicked() {
                                app.confirm = Some(Confirm::AdminSuspend(u.id.clone(), u.display_name.clone(), true));
                            }
                        }
                        if can_act && !suspended {
                            let label = format!("{}  {}", icons::SHIELD_ALERT, t("admin.disconnect"));
                            let b = egui::Button::new(RichText::new(label).font(theme::strong_font(12.0)).color(p.red)).fill(p.red.gamma_multiply(0.15)).corner_radius(crate::theme::cr(4));
                            if ui.add(b).tip(t("admin.revokeTip")).clicked() {
                                app.confirm = Some(Confirm::AdminRevoke(u.id.clone(), u.display_name.clone()));
                            }
                        }
                        // Lost phone and codes: admins only (staff see the mark).
                        if can_act && u.two_factor && dissonance_core::platform_role::is_platform_admin(&my_role) {
                            let label = format!("{}  {}", icons::SHIELD_OFF, t("admin.resetTwoFactor"));
                            let b = egui::Button::new(RichText::new(label).font(theme::strong_font(12.0)).color(p.text)).fill(p.surface).corner_radius(crate::theme::cr(4));
                            if ui.add(b).tip(t("admin.resetTwoFactorTip")).clicked() {
                                app.confirm = Some(Confirm::AdminResetTwoFactor(u.id.clone(), u.display_name.clone()));
                            }
                        }
                        let roles = platform_role::assignable((&me, &my_role), (&u.id, &u.role));
                        if !roles.is_empty() {
                            if let Some(role) = role_menu(ui, &u.id, &roles) {
                                app.confirm = Some(Confirm::AdminSetRole(u.id.clone(), u.display_name.clone(), role));
                            }
                        }
                    }
                });
            });
            widgets::hline(ui);
        }
        // The row after the last one: once it scrolls into view, the next page loads.
        if more {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::hover());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, t("admin.users.loadingMore"), FontId::proportional(13.0), p.text_faint);
            if let Some((query, after)) = next.filter(|_| ui.is_rect_visible(r)) {
                // Marked at once: the next frames must not ask for the same page again.
                app.store.update_admin(|a| a.users_loading = true);
                let _ = app.cmd_tx.send(Cmd::AdminUsersPage { query, after: Some(after) });
            }
        }
    });
}

/// Shares of the users table's width: name, e-mail, role, actions. The actions get the most
/// room, for up to three buttons (web: the last column holds them on one line).
const USER_COLS: [f32; 4] = [0.22, 0.22, 0.19, 0.37];

/// A row of content `content_h` tall, centered in a cell `cell_h` tall.
fn middle(ui: &mut Ui, cell_h: f32, content_h: f32, add: impl FnOnce(&mut Ui)) {
    ui.add_space(((cell_h - content_h) / 2.0).max(0.0));
    ui.horizontal(add);
}

/// One line of the users table: `cell(i, ui)` fills column `i` inside its fixed width, so a
/// wide cell never pushes the next rows out of line. The last column is right-aligned.
fn user_cells(ui: &mut Ui, height: f32, mut cell: impl FnMut(usize, &mut Ui)) {
    let total = ui.available_width();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (i, share) in USER_COLS.iter().enumerate() {
            let w = (total * share).floor();
            // Top-down for the text cells (a centered row would stretch the tags to its height);
            // `cell` centers its own content with `middle`.
            let layout = if i == USER_COLS.len() - 1 { Layout::right_to_left(Align::Center) } else { Layout::top_down(Align::Min) };
            ui.allocate_ui_with_layout(Vec2::new(w, height), layout, |ui| {
                ui.set_width(w);
                ui.set_min_height(height);
                ui.spacing_mut().item_spacing.x = 8.0;
                cell(i, ui);
            });
        }
    });
}

fn allowlist(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    ui.label(RichText::new(t("admin.tab.allowlist")).font(theme::strong_font(20.0)).color(p.text));
    ui.label(RichText::new(t("admin.allowlist.hint")).size(12.0).color(p.text_faint));
    ui.horizontal(|ui| {
        Frame::NONE.fill(p.panel_bg).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(crate::theme::cr(8)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
            ui.set_width((ui.available_width() - 160.0).max(200.0));
            ui.add(egui::TextEdit::singleline(&mut app.admin_email_draft).frame(false).hint_text(t("admin.allowlist.placeholder")).desired_width(f32::INFINITY));
        });
        let ok = app.admin_email_draft.contains('@');
        let label = format!("{}  {}", icons::PLUS, t("admin.allowlist.add"));
        let b = egui::Button::new(RichText::new(label).font(theme::strong_font(13.0)).color(Color32::WHITE)).fill(p.green).corner_radius(crate::theme::cr(8)).min_size(Vec2::new(80.0, 32.0));
        if ui.add_enabled(ok, b).clicked() {
            let _ = app.cmd_tx.send(Cmd::AdminAddEmail { email: app.admin_email_draft.trim().to_lowercase() });
            app.admin_email_draft.clear();
        }
    });
    let Some(data) = app.store.admin() else { return };
    Frame::NONE.fill(p.panel_bg).corner_radius(crate::theme::cr(8)).stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4))).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        if data.allowed_emails.is_empty() {
            Frame::NONE.inner_margin(Margin::same(14)).show(ui, |ui| {
                ui.label(theme::muted(t("adminApp.allowlistNone")));
            });
        }
        for email in &data.allowed_emails {
            Frame::NONE.inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icons::CIRCLE_CHECK).size(15.0).color(p.green));
                    ui.label(RichText::new(email).size(13.0).color(p.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(IconButton::new(icons::TRASH_2, t("admin.allowlist.remove")).size(28.0, 15.0).tone(Tone::Danger)).clicked() {
                            let _ = app.cmd_tx.send(Cmd::AdminRemoveEmail { email: email.clone() });
                        }
                    });
                });
            });
            widgets::hline(ui);
        }
    });
}

// ---------------------------------------------------------------------------
// Sign-up invites (web `AdminPage` "invites" tab)
// ---------------------------------------------------------------------------

/// Status of an invite: (label, detail line, tone). Same order as the web:
/// used up first, then expired, else usable.
enum InviteTone {
    Ok,
    Used,
    Expired,
}

fn invite_status(inv: &dissonance_core::models::AccountInvite) -> (String, Option<String>, InviteTone) {
    let date = |iso: &Option<String>| super::parse_time(iso).map(|d| d.format(t("common.dateShort")).to_string());
    if inv.uses >= inv.max_uses.unwrap_or(1) {
        let who = inv.used_by.as_ref().map(|p| p.name().to_string()).unwrap_or_else(|| "—".into());
        let detail = date(&inv.used_at).map(|d| tf("admin.invites.usedAt", &[("date", &d)]));
        return (tf("admin.invites.status.used", &[("name", &who)]), detail, InviteTone::Used);
    }
    if super::parse_time(&inv.expires_at).is_some_and(|d| d <= chrono::Local::now()) {
        return (t("admin.invites.status.expired").to_string(), None, InviteTone::Expired);
    }
    let detail = date(&inv.expires_at).map(|d| tf("admin.invites.validUntil", &[("date", &d)]));
    (t("admin.invites.status.unused").to_string(), detail, InviteTone::Ok)
}

fn invites(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(t("admin.invites.title")).font(theme::strong_font(20.0)).color(p.text));
        ui.label(RichText::new(t("admin.invites.hint")).size(12.0).color(p.text_faint));
    });

    // Who it is for (optional) + Create, like the allow-list's add row.
    ui.horizontal(|ui| {
        Frame::NONE.fill(p.panel_bg).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(crate::theme::cr(8)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
            ui.set_width((ui.available_width() - 180.0).max(200.0));
            ui.add(egui::TextEdit::singleline(&mut app.admin_invite_note).frame(false).char_limit(200).hint_text(RichText::new(t("admin.invites.notePlaceholder")).color(p.text_faint)).desired_width(f32::INFINITY));
        });
        let label = format!("{}  {}", icons::PLUS, t("admin.invites.create"));
        let b = egui::Button::new(RichText::new(label).font(theme::strong_font(13.0)).color(Color32::WHITE)).fill(p.green).corner_radius(crate::theme::cr(8)).min_size(Vec2::new(80.0, 32.0));
        if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            let note = app.admin_invite_note.trim().to_string();
            let _ = app.cmd_tx.send(Cmd::CreateAccountInvite { max_uses: 1, expires_in_hours: 168, note: (!note.is_empty()).then_some(note) });
            app.admin_invite_note.clear();
        }
    });

    let list = app.account_invites.clone();
    Frame::NONE.fill(p.panel_bg).corner_radius(crate::theme::cr(8)).stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4))).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        // Code wide, status, actions on the right (web table).
        let widths = |w: f32| [w * 0.46, w * 0.36, w * 0.18];
        Frame::NONE.fill(p.main_bg).corner_radius(CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let [a, b, c] = widths(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (i, (h, w)) in [(t("admin.invites.col.code"), a), (t("admin.invites.col.status"), b), (t("admin.col.action"), c)].into_iter().enumerate() {
                    let label = RichText::new(h.to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint);
                    let layout = if i == 2 { Layout::right_to_left(Align::Center) } else { Layout::left_to_right(Align::Center) };
                    ui.allocate_ui_with_layout(Vec2::new(w, 16.0), layout, |ui| {
                        ui.set_width(w);
                        ui.label(label)
                    });
                }
            });
        });
        if list.is_empty() {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, t("admin.invites.none"), FontId::proportional(13.0), p.text_faint);
        }
        for inv in &list {
            let (label, detail, tone) = invite_status(inv);
            let usable = matches!(tone, InviteTone::Ok);
            Frame::NONE.inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let [a, b, c] = widths(ui.available_width());
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.allocate_ui_with_layout(Vec2::new(a, 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(a);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let mut code = RichText::new(&inv.code).font(FontId::monospace(14.0)).strong().color(if usable { p.text } else { p.text_muted });
                        if !usable {
                            code = code.strikethrough();
                        }
                        ui.label(code);
                        if let Some(note) = inv.note.as_deref().filter(|n| !n.trim().is_empty()) {
                            ui.add(egui::Label::new(RichText::new(note).size(12.0).color(p.text_muted)).wrap());
                        }
                        if let Some(by) = &inv.created_by {
                            ui.label(RichText::new(tf("admin.invites.createdBy", &[("name", by.name())])).size(12.0).color(p.text_muted));
                        }
                    });
                    ui.allocate_ui_with_layout(Vec2::new(b, 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(b);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        let (bg, fg) = match tone {
                            InviteTone::Ok => (p.green.gamma_multiply(0.15), p.text_success),
                            InviteTone::Used => (p.accent.gamma_multiply(0.2), p.accent),
                            InviteTone::Expired => (p.main_bg, p.text_muted),
                        };
                        Frame::NONE.fill(bg).corner_radius(crate::theme::cr(4)).inner_margin(Margin::symmetric(8, 2)).show(ui, |ui| {
                            ui.label(RichText::new(&label).font(theme::strong_font(11.0)).color(fg));
                        });
                        if let Some(d) = &detail {
                            ui.label(RichText::new(d).size(12.0).color(p.text_muted));
                        }
                    });
                    ui.allocate_ui_with_layout(Vec2::new(c, 28.0), Layout::right_to_left(Align::Center), |ui| {
                        ui.set_width(c);
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if ui.add(IconButton::new(icons::TRASH_2, t("admin.invites.revoke")).size(28.0, 15.0).tone(Tone::QuietDanger)).clicked() {
                            app.confirm = Some(Confirm::RevokeAccountInvite(inv.id.clone(), inv.code.clone()));
                        }
                        if usable && ui.add(IconButton::new(icons::COPY, t("admin.invites.copy")).size(28.0, 15.0)).clicked() {
                            ui.ctx().copy_text(inv.code.clone());
                            app.toast(crate::app::ToastKind::Success, t("admin.invites.copied"));
                        }
                    });
                });
            });
            widgets::hline(ui);
        }
    });
}

// ---------------------------------------------------------------------------
// Servers (web: AdminServers)
// ---------------------------------------------------------------------------

/// Every server: search by its name or a channel's, enter hidden (no welcome,
/// not in the member list), open, leave.
fn servers(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 300.0).max(240.0));
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(t("admin.servers.title")).font(theme::strong_font(20.0)).color(p.text));
            ui.add(egui::Label::new(RichText::new(t("admin.servers.hint")).size(12.0).color(p.text_faint)).wrap());
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            Frame::NONE.fill(p.panel_bg).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(crate::theme::cr(8)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.set_width(272.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icons::SEARCH).size(14.0).color(p.text_faint));
                    let edit = ui.add(egui::TextEdit::singleline(&mut app.admin_server_query).frame(false).hint_text(t("admin.servers.search")).desired_width(f32::INFINITY));
                    if edit.changed() {
                        app.admin_server_typed = Some(Instant::now());
                    }
                });
            });
        });
    });

    // One request per pause in the typing (250 ms), and the first one at once.
    let query = app.admin_server_query.trim().to_string();
    let settled = app.admin_server_typed.is_none_or(|at| at.elapsed() >= Duration::from_millis(250));
    if settled && app.admin_server_asked.as_deref() != Some(query.as_str()) {
        app.admin_server_asked = Some(query.clone());
        app.admin_server_typed = None;
        let _ = app.cmd_tx.send(Cmd::LoadAdminServers { query: query.clone() });
    } else if !settled {
        ui.ctx().request_repaint_after(Duration::from_millis(260));
    }

    let list = app.admin_servers.clone();
    if list.is_empty() {
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
        ui.painter().text(r.center(), Align2::CENTER_CENTER, t("admin.servers.none"), FontId::proportional(13.0), p.text_faint);
        return;
    }
    let needle = query.to_lowercase();
    let full = full_panel(app);
    for s in &list {
        // Staff open only the servers they are a member of anyway.
        let can_open = full || s.inside.as_deref() == Some("member");
        Frame::NONE
            .fill(p.panel_bg)
            .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4)))
            .corner_radius(crate::theme::cr(8))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.add(Avatar::new(&s.name, &s.id, 40.0).url(super::media_url(app, s.icon_url.as_deref())).square());
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&s.name).font(theme::strong_font(14.0)).color(p.text));
                            match s.inside.as_deref() {
                                Some("hidden") => {
                                    Frame::NONE.fill(p.accent.gamma_multiply(0.15)).corner_radius(crate::theme::cr(4)).inner_margin(Margin::symmetric(6, 1)).show(ui, |ui| {
                                        ui.label(RichText::new(format!("{}  {}", icons::EYE_OFF, t("admin.servers.insideHidden"))).font(theme::strong_font(11.0)).color(p.accent));
                                    });
                                }
                                Some("member") => {
                                    Frame::NONE.fill(p.input_bg).corner_radius(crate::theme::cr(4)).inner_margin(Margin::symmetric(6, 1)).show(ui, |ui| {
                                        ui.label(RichText::new(t("admin.servers.insideMember")).font(theme::strong_font(11.0)).color(p.text_muted));
                                    });
                                }
                                _ => {}
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            if let Some(owner) = &s.owner {
                                ui.label(RichText::new(format!("{} {}", icons::CROWN, owner.name())).size(12.0).color(p.text_muted));
                            }
                            ui.label(RichText::new(format!("{} {}", icons::USERS, tn("admin.servers.members", s.member_count as i64, &[]))).size(12.0).color(p.text_muted));
                        });
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if s.inside.as_deref() == Some("hidden") {
                            let label = format!("{}  {}", icons::LOG_OUT, t("admin.servers.leave"));
                            let b = egui::Button::new(RichText::new(label).font(theme::strong_font(12.0)).color(p.text)).fill(p.main_bg).corner_radius(crate::theme::cr(4));
                            if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                let _ = app.cmd_tx.send(Cmd::AdminLeaveServer { server_id: s.id.clone(), name: s.name.clone() });
                            }
                        }
                        let (icon, label) = if s.inside.is_some() { (icons::SQUARE_ARROW_OUT_UP_RIGHT, t("admin.servers.open")) } else { (icons::LOG_IN, t("admin.servers.enter")) };
                        let b = egui::Button::new(RichText::new(format!("{icon}  {label}")).font(theme::strong_font(12.0)).color(p.accent_text)).fill(p.accent).corner_radius(crate::theme::cr(4));
                        if can_open && ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            open_server(app, s, None);
                        }
                    });
                });
                // With a search: the channels whose names match (a text one opens directly).
                let matching: Vec<_> = if needle.is_empty() { Vec::new() } else { s.channels.iter().filter(|c| c.name.to_lowercase().contains(&needle)).collect() };
                if !matching.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(52.0);
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        for c in matching {
                            let icon = if c.channel_type == "voice" { icons::AUDIO_LINES } else { icons::HASH };
                            let b = egui::Button::new(RichText::new(format!("{icon} {}", c.name)).size(12.0).color(p.text)).fill(p.main_bg).corner_radius(crate::theme::cr(4));
                            if ui.add_enabled(can_open, b).tip(tf("admin.servers.openChannel", &[("name", &c.name)])).clicked() {
                                open_server(app, s, (c.channel_type == "text").then(|| c.id.clone()));
                            }
                        }
                    });
                }
            });
    }
}

/// Opens `s` (entering hidden first when I'm not in it), on `channel_id` or its default channel.
fn open_server(app: &mut DissonanceApp, s: &dissonance_core::models::AdminServer, channel_id: Option<String>) {
    let channel_id = channel_id.or_else(|| s.channels.iter().find(|c| c.is_default).or_else(|| s.channels.iter().find(|c| c.channel_type == "text")).map(|c| c.id.clone()));
    if s.inside.is_some() {
        app.admin_open = false;
        app.call_view = false;
        let _ = app.cmd_tx.send(Cmd::SelectServer { server_id: s.id.clone(), channel_id });
    } else {
        let _ = app.cmd_tx.send(Cmd::AdminEnterServer { server_id: s.id.clone(), name: s.name.clone(), channel_id });
    }
}

// ---------------------------------------------------------------------------
// Reports (web: AdminReports)
// ---------------------------------------------------------------------------

/// "09/11/2026, 15:30:00" in local time. Report times carry a zone; the copied messages'
/// don't (UTC), which `parse_time` reads right.
fn report_when(iso: &Option<String>) -> String {
    super::parse_time(iso).map(|d| d.format("%d/%m/%Y, %H:%M:%S").to_string()).unwrap_or_else(|| "—".into())
}

fn person(p: &Option<dissonance_core::models::InvitePerson>) -> String {
    p.as_ref().map(|p| p.name().to_string()).unwrap_or_else(|| t("admin.reports.deletedAccount").to_string())
}

fn against(r: &dissonance_core::models::AdminReport) -> String {
    // One another instance's team passed on has no reporter here (docs/federation.md 11).
    match &r.source_domain {
        Some(domain) => tf("admin.reports.againstFrom", &[("reported", &person(&r.reported)), ("domain", domain)]),
        None => tf("admin.reports.against", &[("reported", &person(&r.reported)), ("reporter", &person(&r.reporter))]),
    }
}

/// Direct messages reported by whoever received them: open / resolved, and one opened
/// with its copy of the conversation (each opening is logged by the server).
fn reports(app: &mut DissonanceApp, ui: &mut Ui) {
    if app.admin_report_open.is_some() {
        report_detail(app, ui);
        return;
    }
    let p = theme::pal();
    if app.admin_reports_asked != Some(app.admin_reports_status) {
        app.admin_reports_asked = Some(app.admin_reports_status);
        let _ = app.cmd_tx.send(Cmd::LoadAdminReports { status: app.admin_reports_status.into() });
    }
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 220.0).max(240.0));
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(t("admin.reports.title")).font(theme::strong_font(20.0)).color(p.text));
            ui.add(egui::Label::new(RichText::new(t("admin.reports.hint")).size(12.0).color(p.text_faint)).wrap());
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            Frame::NONE.fill(p.panel_bg).corner_radius(crate::theme::cr(6)).inner_margin(Margin::same(2)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                {
                    // Right to left: "resolved" first puts "open" at the left.
                    for status in ["resolved", "open"] {
                        let on = app.admin_reports_status == status;
                        let label = RichText::new(t(if status == "open" { "admin.reports.status.open" } else { "admin.reports.status.resolved" })).font(theme::strong_font(12.0)).color(if on { Color32::WHITE } else { p.text_muted });
                        let b = egui::Button::new(label).fill(if on { p.hover_bg } else { Color32::TRANSPARENT }).stroke(Stroke::NONE).corner_radius(crate::theme::cr(4));
                        if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
                            app.admin_reports_status = status;
                            app.admin_reports.clear();
                        }
                    }
                }
            });
        });
    });

    let list = app.admin_reports.clone();
    if list.is_empty() {
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
        let empty = t(if app.admin_reports_status == "open" { "admin.reports.none.open" } else { "admin.reports.none.resolved" });
        ui.painter().text(r.center(), Align2::CENTER_CENTER, empty, FontId::proportional(13.0), p.text_faint);
        return;
    }
    ui.spacing_mut().item_spacing.y = 8.0;
    for r in &list {
        let open = r.status == "open";
        let resp = Frame::NONE
            .fill(p.panel_bg)
            .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4)))
            .corner_radius(crate::theme::cr(8))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let (b, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                    let (fill, ink, icon) = if open { (p.red.gamma_multiply(0.15), p.red, icons::FLAG) } else { (p.main_bg, p.text_muted, icons::CIRCLE_CHECK) };
                    ui.painter().rect_filled(b, crate::theme::cr(8), fill);
                    ui.painter().text(b.center(), Align2::CENTER_CENTER, icon, FontId::proportional(15.0), ink);
                    let when = report_when(&r.inserted_at);
                    let when_w = ui.fonts(|f| f.layout_no_wrap(when.clone(), FontId::proportional(11.0), p.text_faint).size().x) + 12.0;
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - when_w).max(120.0));
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(against(r)).size(14.0).color(p.text));
                        let reason = match &r.reason {
                            Some(text) => RichText::new(super::chat::first_line(text)).size(12.0).color(p.text_muted),
                            None => RichText::new(t("admin.reports.noReason")).size(12.0).italics().color(p.text_faint),
                        };
                        crate::widgets::cut_label(ui, egui::Label::new(reason).truncate());
                    });
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        ui.label(RichText::new(when).size(11.0).color(p.text_faint));
                    });
                });
            })
            .response
            .interact(Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            ui.painter().rect_filled(resp.rect, crate::theme::cr(8), p.hover_bg.gamma_multiply(0.25));
        }
        if resp.clicked() {
            app.admin_report = None;
            app.admin_report_open = Some(r.id.clone());
            let _ = app.cmd_tx.send(Cmd::LoadAdminReport { id: r.id.clone() });
        }
    }
}

fn report_detail(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    let back = egui::Button::new(RichText::new(format!("{}  {}", icons::ARROW_LEFT, t("admin.reports.back"))).font(theme::strong_font(12.0)).color(p.text_muted)).frame(false);
    if ui.add(back).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        app.admin_report_open = None;
        app.admin_report = None;
        app.admin_reports_asked = None;
        return;
    }
    let Some(r) = app.admin_report.clone() else {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| ui.add(egui::Spinner::new().size(20.0).color(p.text_faint)));
        return;
    };

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 240.0).max(240.0));
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add(egui::Label::new(RichText::new(against(&r)).font(theme::strong_font(20.0)).color(p.text)).wrap());
            ui.label(RichText::new(report_when(&r.inserted_at)).size(12.0).color(p.text_faint));
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if r.status == "open" {
                let label = format!("{}  {}", icons::CIRCLE_CHECK, t("admin.reports.resolve"));
                let b = egui::Button::new(RichText::new(label).font(theme::strong_font(12.0)).color(p.accent_text)).fill(p.accent).corner_radius(crate::theme::cr(4));
                if ui.add_enabled(!app.admin_report_busy, b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    app.admin_report_busy = true;
                    let _ = app.cmd_tx.send(Cmd::ResolveReport { id: r.id.clone() });
                }
            } else {
                Frame::NONE.fill(p.panel_bg).corner_radius(crate::theme::cr(4)).inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
                    let by = tf("admin.reports.resolvedBy", &[("name", &person(&r.resolved_by)), ("when", &report_when(&r.resolved_at))]);
                    ui.label(RichText::new(format!("{}  {by}", icons::CIRCLE_CHECK)).font(theme::strong_font(12.0)).color(p.text_muted));
                });
            }
        });
    });

    // Across instances (docs/federation.md section 11).
    if r.pass_on_to.is_some() || r.passed_to.is_some() || r.source_domain.is_some() {
        Frame::NONE.fill(p.panel_bg).stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4))).corner_radius(crate::theme::cr(8)).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let note = match (&r.source_domain, &r.passed_to, &r.pass_on_to) {
                (Some(domain), _, _) => tf("admin.reports.fromHint", &[("domain", domain)]),
                (None, Some(domain), _) => tf("admin.reports.passedOn", &[("domain", domain), ("when", &report_when(&r.passed_at))]),
                (None, None, Some(domain)) => tf("admin.reports.passOnHint", &[("name", &person(&r.reported)), ("domain", domain)]),
                _ => String::new(),
            };
            let line = RichText::new(format!("{}  {note}", icons::GLOBE)).size(12.0).color(p.text_muted);
            let Some(domain) = r.pass_on_to.clone() else {
                ui.add(egui::Label::new(line).wrap());
                return;
            };
            ui.horizontal(|ui| {
                ui.allocate_ui(Vec2::new((ui.available_width() - 200.0).max(200.0), 0.0), |ui| {
                    ui.add(egui::Label::new(line).wrap());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = format!("{}  {}", icons::SEND, tf("admin.reports.passOn", &[("domain", &domain)]));
                    let b = egui::Button::new(RichText::new(label).font(theme::strong_font(12.0)).color(p.text)).fill(p.hover_bg).corner_radius(crate::theme::cr(4));
                    if ui.add_enabled(!app.admin_report_busy, b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        app.admin_report_busy = true;
                        let _ = app.cmd_tx.send(Cmd::PassOnReport { id: r.id.clone() });
                    }
                });
            });
        });
    }

    Frame::NONE.fill(p.panel_bg).stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4))).corner_radius(crate::theme::cr(8)).inner_margin(Margin::same(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(RichText::new(t("admin.reports.reason").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
        let reason = match &r.reason {
            Some(text) => RichText::new(text).size(14.0).color(p.text),
            None => RichText::new(t("admin.reports.noReason")).size(14.0).italics().color(p.text_faint),
        };
        ui.add(egui::Label::new(reason).wrap());
    });

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(t("admin.reports.copy").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
        ui.add(egui::Label::new(RichText::new(t("admin.reports.copyHint")).size(12.0).color(p.text_faint)).wrap());
    });
    let reported_id = r.reported.as_ref().map(|p| p.id.clone());
    Frame::NONE.fill(p.main_bg).stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4))).corner_radius(crate::theme::cr(8)).inner_margin(Margin::same(8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.0;
        for m in &r.messages {
            let marked = m.id == r.message_id;
            let (fill, edge) = if marked { (p.red.gamma_multiply(0.1), Stroke::new(1.0_f32, p.red.gamma_multiply(0.6))) } else { (Color32::TRANSPARENT, Stroke::NONE) };
            Frame::NONE.fill(fill).stroke(edge).corner_radius(crate::theme::cr(6)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let theirs = m.author_id.is_some() && m.author_id == reported_id;
                    let name = m.author_name.clone().unwrap_or_else(|| t("admin.reports.deletedAccount").to_string());
                    ui.label(RichText::new(name).font(theme::strong_font(14.0)).color(if theirs { p.red } else { p.text }));
                    ui.label(RichText::new(report_when(&m.inserted_at)).size(11.0).color(p.text_faint));
                    if m.edited_at.is_some() {
                        ui.label(RichText::new(t("admin.reports.edited")).size(10.0).color(p.text_faint));
                    }
                    if m.deleted {
                        Frame::NONE.fill(p.hover_bg).corner_radius(crate::theme::cr(4)).inner_margin(Margin::symmetric(4, 0)).show(ui, |ui| {
                            ui.label(RichText::new(t("admin.reports.deleted")).font(theme::strong_font(10.0)).color(p.text_muted));
                        });
                    }
                    if marked {
                        Frame::NONE.fill(p.red).corner_radius(crate::theme::cr(4)).inner_margin(Margin::symmetric(6, 0)).show(ui, |ui| {
                            ui.label(RichText::new(t("admin.reports.reportedMessage")).font(theme::strong_font(10.0)).color(Color32::WHITE));
                        });
                    }
                });
                if let Some(text) = m.content.as_deref().filter(|c| !c.is_empty()) {
                    ui.add(egui::Label::new(RichText::new(text).size(14.0).color(p.text)).wrap());
                    if m.provided {
                        ui.label(RichText::new(t("admin.reports.provided")).size(11.0).italics().color(p.text_faint));
                    }
                } else if m.encrypted {
                    ui.label(RichText::new(t("admin.reports.encryptedNoText")).size(12.0).italics().color(p.text_faint));
                }
                for a in &m.attachments {
                    let Some(url) = a.url.as_deref() else { continue };
                    let label = format!("{} {}", icons::PAPERCLIP, a.filename.as_deref().unwrap_or(url));
                    let link = egui::Button::new(RichText::new(label).size(12.0).color(p.link)).frame(false);
                    if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        if let Some(full) = super::media_url(app, Some(url)) {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(full));
                        }
                    }
                }
            });
        }
    });
}

// ---------------------------------------------------------------------------
// Log (web: AdminLogs)
// ---------------------------------------------------------------------------

/// The catalog key that names an action, or None to show its raw name (web
/// `lib/adminLogActions.ts`, `logActionKey`).
fn action_key(action: &str) -> Option<&'static str> {
    let key = match action {
        "server.enter_hidden" => "admin.logs.action.enterHidden",
        "security.block" => "admin.logs.action.securityBlock",
        "security.unblock" => "admin.logs.action.securityUnblock",
        "server.leave_hidden" => "admin.logs.action.leaveHidden",
        "server.delete" => "admin.logs.action.deleteServer",
        "server.transfer" => "admin.logs.action.transferServer",
        "user.promote" => "admin.logs.action.promote",
        "user.role" => "admin.logs.action.role",
        "user.suspend" => "admin.logs.action.suspend",
        "user.unsuspend" => "admin.logs.action.unsuspend",
        "user.revoke_access" => "admin.logs.action.revoke",
        "user.2fa_reset" => "admin.logs.action.twoFactorReset",
        "account_invite.create" => "admin.logs.action.inviteCreate",
        "account_invite.delete" => "admin.logs.action.inviteDelete",
        "allowlist.add" => "admin.logs.action.allowlistAdd",
        "allowlist.remove" => "admin.logs.action.allowlistRemove",
        "report.view" => "admin.logs.action.reportView",
        "report.resolve" => "admin.logs.action.reportResolve",
        "report.pass_on" => "admin.logs.action.reportPassOn",
        // Federation (docs/federation.md): the instances this one talks to, and its key.
        "federation.peer_add" => "admin.logs.action.federationAdd",
        "federation.peer_allowed" => "admin.logs.action.federationAllow",
        "federation.peer_blocked" => "admin.logs.action.federationBlock",
        "federation.peer_paused" => "admin.logs.action.federationPause",
        "federation.peer_remove" => "admin.logs.action.federationRemove",
        "federation.peer_trust_key" => "admin.logs.action.federationTrustKey",
        "federation.key_rotate" => "admin.logs.action.federationKeyRotate",
        // What the team did inside a server ("team.<area>.<action>", backend TeamLog).
        "team.member.kick" => "admin.logs.action.team.kick",
        "team.member.ban" => "admin.logs.action.team.ban",
        "team.member.voice_mute" => "admin.logs.action.team.voiceMute",
        "team.member.voice_disconnect" => "admin.logs.action.team.voiceDisconnect",
        "team.member.voice_move" => "admin.logs.action.team.voiceMove",
        "team.message.delete" => "admin.logs.action.team.deleteMessage",
        "team.message.pin" | "team.message.unpin" => "admin.logs.action.team.pin",
        "team.server.update" => "admin.logs.action.team.serverSettings",
        "team.server.create_invite" | "team.server.delete_invite" => "admin.logs.action.team.invites",
        other => {
            let mut parts = other.split('.');
            if parts.next() != Some("team") {
                return None;
            }
            match parts.next() {
                Some("role") => "admin.logs.action.team.roles",
                Some("channel") => "admin.logs.action.team.channels",
                Some("emoji" | "sticker" | "sound" | "gif") => "admin.logs.action.team.media",
                _ => "admin.logs.action.team.other",
            }
        }
    };
    Some(key)
}

/// The label of an action (anything unknown shows its raw name).
fn action_label(action: &str) -> String {
    match action_key(action) {
        Some(key) => t(key).to_string(),
        None => action.to_string(),
    }
}

/// What the action was about: a server's name (with the channel and the person, for what
/// the team did inside), a username, an e-mail, an invite code or another instance's domain
/// (web `logSubject`).
fn log_subject(entry: &dissonance_core::models::AdminLogEntry) -> String {
    let subject = subject_of(&entry.metadata);
    match role_change(&entry.metadata) {
        Some((from, to)) => {
            let change = format!("{} → {}", t(role_key(from)), t(role_key(to)));
            if subject.is_empty() { change } else { format!("{subject} · {change}") }
        }
        None => subject,
    }
}

/// For "user.role": the roles before and after (web `logRoleChange`).
fn role_change(metadata: &serde_json::Value) -> Option<(&str, &str)> {
    Some((metadata.get("from")?.as_str()?, metadata.get("to")?.as_str()?))
}

fn subject_of(metadata: &serde_json::Value) -> String {
    let text = |k: &str| metadata.get(k).and_then(|v| v.as_str()).filter(|v| !v.is_empty());
    let main = ["name", "username", "email", "code", "note", "domain", "address"].iter().find_map(|k| text(k)).unwrap_or("");
    let place = match text("channel") {
        Some(channel) => format!("{main} #{channel}"),
        None => main.to_string(),
    };
    [Some(place.as_str()), text("target")].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

#[cfg(test)]
mod log_tests {
    use super::*;

    #[test]
    fn names_the_team_actions_like_the_web() {
        assert_eq!(action_key("team.member.kick"), Some("admin.logs.action.team.kick"));
        assert_eq!(action_key("team.message.unpin"), Some("admin.logs.action.team.pin"));
        assert_eq!(action_key("team.role.update"), Some("admin.logs.action.team.roles"));
        assert_eq!(action_key("team.sound.create"), Some("admin.logs.action.team.media"));
        assert_eq!(action_key("team.something.new"), Some("admin.logs.action.team.other"));
        assert_eq!(action_key("server.enter_hidden"), Some("admin.logs.action.enterHidden"));
        assert_eq!(action_key("report.view"), Some("admin.logs.action.reportView"));
        assert_eq!(action_key("report.resolve"), Some("admin.logs.action.reportResolve"));
        assert_eq!(action_key("user.role"), Some("admin.logs.action.role"));
        assert_eq!(action_key("user.suspend"), Some("admin.logs.action.suspend"));
        assert_eq!(action_key("server.transfer"), Some("admin.logs.action.transferServer"));
        assert_eq!(action_key("user.2fa_reset"), Some("admin.logs.action.twoFactorReset"));
        assert_eq!(action_key("user.unsuspend"), Some("admin.logs.action.unsuspend"));
        assert_eq!(action_key("federation.peer_blocked"), Some("admin.logs.action.federationBlock"));
        assert_eq!(action_key("federation.key_rotate"), Some("admin.logs.action.federationKeyRotate"));
        assert_eq!(action_key("made.up"), None);
    }

    #[test]
    fn reads_a_role_change() {
        let m = serde_json::json!({ "name": "Ana", "from": "member", "to": "staff" });
        assert_eq!(role_change(&m), Some(("member", "staff")));
        assert_eq!(role_change(&serde_json::json!({ "name": "Ana" })), None);
        assert_eq!(role_key("staff"), "admin.role.staff");
        assert_eq!(role_key("king"), "admin.role.member");
    }

    #[test]
    fn says_where_and_to_whom() {
        let m = serde_json::json!({ "name": "Casa Azul", "channel": "geral", "target": "Ana" });
        assert_eq!(subject_of(&m), "Casa Azul #geral · Ana");
        let m = serde_json::json!({ "name": "Casa Azul", "target": "Ana", "ip": "1.2.3.4" });
        assert_eq!(subject_of(&m), "Casa Azul · Ana");
        assert_eq!(subject_of(&serde_json::json!({ "email": "a@b.c" })), "a@b.c");
        assert_eq!(subject_of(&serde_json::json!({ "domain": "amigos.example", "ip": "1.2.3.4" })), "amigos.example");
        assert_eq!(subject_of(&serde_json::Value::Null), "");
    }
}

/// "09/11/2026, 11:26:48" in local time (the API sends UTC).
pub(super) fn log_when(iso: Option<&str>) -> String {
    iso.and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y, %H:%M:%S").to_string())
        .unwrap_or_else(|| "—".into())
}

fn logs(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    if !app.admin_logs_asked {
        app.admin_logs_asked = true;
        let _ = app.cmd_tx.send(Cmd::LoadAdminLogs);
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(t("admin.logs.title")).font(theme::strong_font(20.0)).color(p.text));
        ui.label(RichText::new(t("admin.logs.hint")).size(12.0).color(p.text_faint));
    });
    let list = app.admin_logs.clone();
    Frame::NONE.fill(p.panel_bg).corner_radius(crate::theme::cr(8)).stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4))).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        let widths = |w: f32| [w * 0.24, w * 0.16, w * 0.44, w * 0.16];
        Frame::NONE.fill(p.main_bg).corner_radius(CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let ws = widths(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (h, w) in [t("admin.logs.col.when"), t("admin.logs.col.who"), t("admin.logs.col.what"), t("admin.logs.col.ip")].into_iter().zip(ws) {
                    ui.allocate_ui_with_layout(Vec2::new(w, 16.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.set_width(w);
                        ui.label(RichText::new(h.to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint))
                    });
                }
            });
        });
        if list.is_empty() {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, t("admin.logs.none"), FontId::proportional(13.0), p.text_faint);
        }
        for entry in &list {
            Frame::NONE.inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let [a, b, c, d] = widths(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.allocate_ui_with_layout(Vec2::new(a, 18.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.set_width(a);
                        ui.label(RichText::new(log_when(entry.inserted_at.as_deref())).size(12.0).color(p.text_muted))
                    });
                    ui.allocate_ui_with_layout(Vec2::new(b, 18.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.set_width(b);
                        ui.label(RichText::new(entry.actor.as_ref().map(|a| a.name()).unwrap_or("—")).font(theme::strong_font(12.0)).color(p.text))
                    });
                    ui.allocate_ui_with_layout(Vec2::new(c, 18.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.set_width(c);
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(RichText::new(action_label(&entry.action)).size(12.0).color(p.text_muted));
                        let about = log_subject(entry);
                        if !about.is_empty() {
                            ui.label(RichText::new(about).font(theme::strong_font(12.0)).color(p.text));
                        }
                    });
                    ui.allocate_ui_with_layout(Vec2::new(d, 18.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.set_width(d);
                        let ip = entry.metadata.get("ip").and_then(|v| v.as_str()).unwrap_or("—");
                        ui.label(RichText::new(ip).font(FontId::monospace(11.0)).color(p.text_faint))
                    });
                });
            });
            widgets::hline(ui);
        }
    });
}

// ---------------------------------------------------------------------------
// Federation (web: AdminFederation)
// ---------------------------------------------------------------------------

/// Other instances this one talks to (docs/federation.md section 5): this instance's domain,
/// mode and key fingerprint; add an instance (with the fingerprint its team gave), test the
/// connection, allow, pause, block, trust a key that changed without a signature, remove.
fn federation(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    if !app.admin_federation_asked {
        app.admin_federation_asked = true;
        let _ = app.cmd_tx.send(Cmd::LoadFederation);
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(t("admin.tab.federation")).font(theme::strong_font(20.0)).color(p.text));
        ui.label(RichText::new(t("admin.federation.hint")).size(12.0).color(p.text_faint));
    });
    let Some(data) = app.admin_federation.clone() else {
        ui.add(egui::Spinner::new());
        return;
    };
    let card = Frame::NONE.fill(p.panel_bg).corner_radius(crate::theme::cr(8)).stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4)));

    // Off: how to turn it on (it is the installation's decision, not a setting here).
    if data.mode == "off" {
        card.inner_margin(Margin::same(16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.label(RichText::new(icons::GLOBE).size(20.0).color(p.text_muted));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(RichText::new(t("admin.federation.off.title")).font(theme::strong_font(14.0)).color(p.text));
                    ui.add(egui::Label::new(RichText::new(t("admin.federation.off.body")).size(12.0).color(p.text_muted)).wrap());
                });
            });
        });
        return;
    }

    // This instance.
    card.inner_margin(Margin::same(16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("admin.federation.thisInstance").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = format!("{}  {}", icons::REFRESH_CW, t("admin.federation.rotate"));
                let b = egui::Button::new(RichText::new(label).font(theme::strong_font(12.0)).color(p.text))
                    .fill(p.main_bg)
                    .corner_radius(crate::theme::cr(6))
                    .min_size(Vec2::new(0.0, 28.0));
                if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    app.confirm = Some(Confirm::FederationRotateKey);
                }
            });
        });
        let mode_key = if data.mode == "open" { "admin.federation.mode.open" } else { "admin.federation.mode.allowlist" };
        let fingerprint = data.key.as_ref().map(|k| k.fingerprint.clone()).unwrap_or_default();
        egui::Grid::new("federation_instance").num_columns(2).spacing(Vec2::new(28.0, 8.0)).show(ui, |ui| {
            ui.label(RichText::new(t("admin.federation.domain")).size(12.0).color(p.text_muted));
            ui.label(RichText::new(&data.domain).font(theme::strong_font(12.0)).color(p.text));
            ui.end_row();
            ui.label(RichText::new(t("admin.federation.modeLabel")).size(12.0).color(p.text_muted));
            ui.label(RichText::new(t(mode_key)).size(12.0).color(p.text));
            ui.end_row();
            ui.label(RichText::new(t("admin.federation.fingerprint")).size(12.0).color(p.text_muted));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&fingerprint).font(FontId::monospace(11.0)).color(p.text));
                    if !fingerprint.is_empty() && ui.add(IconButton::new(icons::COPY, t("admin.federation.copy")).size(24.0, 13.0)).clicked() {
                        ui.ctx().copy_text(fingerprint.clone());
                        app.toast(crate::app::ToastKind::Success, t("admin.federation.copied"));
                    }
                });
                ui.add(egui::Label::new(RichText::new(t("admin.federation.fingerprintHint")).size(11.0).color(p.text_faint)).wrap());
            });
            ui.end_row();
        });
    });

    // Add an instance: its domain and, optionally, the fingerprint its team gave.
    ui.horizontal(|ui| {
        // Two fields (10 px padding and a 1 px border on each side), the button and the gaps.
        let field = ((ui.available_width() - 100.0 - 2.0 * 22.0 - 2.0 * ui.spacing().item_spacing.x) / 2.0).max(160.0);
        let fields = [
            (&mut app.admin_federation_domain, t("admin.federation.add.domain"), FontId::proportional(14.0)),
            (&mut app.admin_federation_fingerprint, t("admin.federation.add.fingerprint"), FontId::monospace(12.0)),
        ];
        for (value, hint, font) in fields {
            Frame::NONE.fill(p.panel_bg).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(crate::theme::cr(8)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.set_width(field);
                ui.add(egui::TextEdit::singleline(value).frame(false).font(font).char_limit(200).hint_text(RichText::new(hint).color(p.text_faint)).desired_width(f32::INFINITY));
            });
        }
        let ok = !app.admin_federation_domain.trim().is_empty();
        let label = format!("{}  {}", icons::PLUS, t("admin.federation.add.submit"));
        let b = egui::Button::new(RichText::new(label).font(theme::strong_font(13.0)).color(Color32::WHITE)).fill(p.green).corner_radius(crate::theme::cr(8)).min_size(Vec2::new(100.0, 32.0));
        if ui.add_enabled(ok, b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            let domain = app.admin_federation_domain.trim().to_string();
            let fingerprint = app.admin_federation_fingerprint.trim().to_string();
            let _ = app.cmd_tx.send(Cmd::FederationAddPeer { domain, fingerprint });
            app.admin_federation_domain.clear();
            app.admin_federation_fingerprint.clear();
        }
    });

    // The instances.
    card.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        let widths = |w: f32| [w * 0.32, w * 0.28, w * 0.16, w * 0.24];
        Frame::NONE.fill(p.main_bg).corner_radius(CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let ws = widths(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let heads = [t("admin.federation.col.instance"), t("admin.federation.col.status"), t("admin.federation.col.lastSeen"), t("admin.federation.col.action")];
                for (i, (h, w)) in heads.into_iter().zip(ws).enumerate() {
                    let layout = if i == 3 { Layout::right_to_left(Align::Center) } else { Layout::left_to_right(Align::Center) };
                    ui.allocate_ui_with_layout(Vec2::new(w, 16.0), layout, |ui| {
                        ui.set_width(w);
                        ui.label(RichText::new(h.to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint))
                    });
                }
            });
        });
        if data.peers.is_empty() {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, t("admin.federation.none"), FontId::proportional(13.0), p.text_faint);
        }
        for peer in &data.peers {
            Frame::NONE.inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let [a, b, c, d] = widths(ui.available_width());
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.allocate_ui_with_layout(Vec2::new(a, 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(a - 12.0);
                        peer_identity(ui, peer);
                    });
                    ui.allocate_ui_with_layout(Vec2::new(b, 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(b - 12.0);
                        peer_status(ui, peer);
                    });
                    ui.allocate_ui_with_layout(Vec2::new(c, 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(c);
                        let seen = if peer.last_seen_at.is_some() { log_when(peer.last_seen_at.as_deref()) } else { t("admin.federation.never").to_string() };
                        ui.label(RichText::new(seen).size(12.0).color(p.text_muted));
                    });
                    ui.allocate_ui_with_layout(Vec2::new(d, 0.0), Layout::right_to_left(Align::Min).with_main_wrap(true), |ui| {
                        ui.set_width(d);
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                        peer_actions(app, ui, peer);
                    });
                });
            });
            widgets::hline(ui);
        }
    });
}

fn peer_identity(ui: &mut Ui, peer: &dissonance_core::models::FederationPeer) {
    let p = theme::pal();
    ui.spacing_mut().item_spacing.y = 3.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(RichText::new(icons::GLOBE).size(15.0).color(p.text_muted));
        ui.add(egui::Label::new(RichText::new(&peer.domain).font(theme::strong_font(13.0)).color(p.text)).wrap());
    });
    if let Some(name) = peer.name.as_deref().filter(|n| !n.is_empty()) {
        ui.label(RichText::new(name).size(12.0).color(p.text_muted));
    }
    for fp in &peer.fingerprints {
        // The icon in the icon font, the digits in monospace (which has no icon glyphs).
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new(icons::KEY_ROUND).size(11.0).color(p.text_faint));
            ui.add(egui::Label::new(RichText::new(fp).font(FontId::monospace(10.0)).color(p.text_faint)).wrap());
        });
    }
}

fn peer_status(ui: &mut Ui, peer: &dissonance_core::models::FederationPeer) {
    let p = theme::pal();
    ui.spacing_mut().item_spacing.y = 4.0;
    let key_changed = peer.key_changed();
    let (label, bg, fg) = if key_changed {
        (t("admin.federation.status.keyChanged").to_string(), p.red.gamma_multiply(0.15), p.red)
    } else {
        match peer.status.as_str() {
            "blocked" => (t("admin.federation.status.blocked").to_string(), p.red.gamma_multiply(0.15), p.red),
            "paused" => (t("admin.federation.status.paused").to_string(), p.yellow.gamma_multiply(0.15), p.yellow),
            "seen" => (t("admin.federation.status.seen").to_string(), p.green.gamma_multiply(0.15), p.text_success),
            _ => (t("admin.federation.status.allowed").to_string(), p.green.gamma_multiply(0.15), p.text_success),
        }
    };
    Frame::NONE.fill(bg).corner_radius(crate::theme::cr(10)).inner_margin(Margin::symmetric(8, 2)).show(ui, |ui| {
        ui.label(RichText::new(label).font(theme::strong_font(11.0)).color(fg));
    });
    if key_changed {
        ui.add(egui::Label::new(RichText::new(format!("{} {}", icons::SHIELD_ALERT, t("admin.federation.keyChangedHint"))).size(11.0).color(p.red)).wrap());
    }
    if let Some(since) = &peer.unreachable_since {
        let date = log_when(Some(since));
        ui.label(RichText::new(tf("admin.federation.unreachable", &[("date", &date)])).size(11.0).color(p.yellow));
    }
    if let Some(error) = peer.last_error.as_deref().filter(|_| !key_changed) {
        ui.add(egui::Label::new(RichText::new(dissonance_core::federation::reason(error)).size(11.0).color(p.text_muted)).wrap());
    }
    if peer.pending > 0 {
        ui.label(RichText::new(tf("admin.federation.pending", &[("count", &peer.pending.to_string())])).size(11.0).color(p.text_muted));
    }
}

/// Right to left: remove, block, pause or allow, trust a changed key, test (web order, mirrored).
fn peer_actions(app: &mut DissonanceApp, ui: &mut Ui, peer: &dissonance_core::models::FederationPeer) {
    let p = theme::pal();
    let small = |ui: &mut Ui, text: String, fill: Color32, ink: Color32| {
        let b = egui::Button::new(RichText::new(text).font(theme::strong_font(12.0)).color(ink)).fill(fill).corner_radius(crate::theme::cr(4)).min_size(Vec2::new(0.0, 24.0));
        ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    };
    let domain = peer.domain.clone();
    let key_changed = peer.key_changed();
    if ui.add(IconButton::new(icons::TRASH_2, t("admin.federation.remove")).size(26.0, 14.0).tone(Tone::QuietDanger)).clicked() {
        app.confirm = Some(Confirm::FederationRemovePeer(domain.clone()));
    }
    if peer.status != "blocked" && small(ui, t("admin.federation.block").to_string(), p.main_bg, p.red) {
        let _ = app.cmd_tx.send(Cmd::FederationSetStatus { domain: domain.clone(), status: "blocked".into() });
    }
    if matches!(peer.status.as_str(), "allowed" | "seen") && small(ui, t("admin.federation.pause").to_string(), p.main_bg, p.text) {
        let _ = app.cmd_tx.send(Cmd::FederationSetStatus { domain: domain.clone(), status: "paused".into() });
    }
    // A changed key is trusted on purpose, never by unpausing.
    if peer.status != "allowed" && !key_changed && small(ui, t("admin.federation.allow").to_string(), p.main_bg, p.text) {
        let _ = app.cmd_tx.send(Cmd::FederationSetStatus { domain: domain.clone(), status: "allowed".into() });
    }
    if key_changed && small(ui, t("admin.federation.trustKey").to_string(), p.red.gamma_multiply(0.15), p.red) {
        app.confirm = Some(Confirm::FederationTrustKey(domain.clone()));
    }
    if small(ui, format!("{} {}", icons::ZAP, t("admin.federation.ping")), p.main_bg, p.text) {
        let _ = app.cmd_tx.send(Cmd::FederationPing { domain });
    }
}

// ---------------------------------------------------------------------------
// Platform roles (web `AdminPage` `ROLE_BADGE`, `RoleMenu`)
// ---------------------------------------------------------------------------

/// Owners and admins see the whole panel; staff only its read-only side.
/// The web's `TwoFactorRequired`: what the panel needs, the two-factor card to turn it on,
/// and the way back.
fn two_factor_required(app: &mut DissonanceApp, ctx: &Context) {
    let p = theme::pal();
    egui::CentralPanel::default().frame(Frame::NONE.fill(p.main_bg)).show(ctx, |ui| {
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let w = (ui.available_width() - 32.0).min(512.0);
            ui.add_space(((ui.available_height() - 320.0) / 2.0).max(16.0));
            ui.vertical_centered(|ui| {
                ui.allocate_ui(Vec2::new(w, 0.0), |ui| {
                    Frame::NONE
                        .fill(p.panel_bg)
                        .stroke(Stroke::new(1.0_f32, p.line))
                        .corner_radius(crate::theme::cr(12))
                        .inner_margin(Margin::same(24))
                        .show(ui, |ui| {
                            ui.set_width(w - 48.0);
                            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                ui.horizontal(|ui| {
                                    let (b, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                                    ui.painter().rect_filled(b, crate::theme::cr(8), p.accent);
                                    ui.painter().text(b.center(), Align2::CENTER_CENTER, icons::SHIELD, FontId::proportional(20.0), p.accent_text);
                                    ui.add_space(4.0);
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(t("admin.twoFactorRequired.title")).font(theme::strong_font(18.0)).color(p.text));
                                        ui.add(egui::Label::new(RichText::new(t("admin.twoFactorRequired.body")).size(14.0).color(p.text_muted)).wrap());
                                    });
                                });
                                ui.add_space(20.0);
                                super::two_factor::card(app, ui);
                                ui.add_space(20.0);
                                let back = egui::Button::new(RichText::new(format!("{}  {}", icons::ARROW_LEFT, t("admin.backToChat"))).font(theme::strong_font(14.0)).color(p.text_muted))
                                    .fill(p.main_bg)
                                    .corner_radius(crate::theme::cr(6))
                                    .min_size(Vec2::new(ui.available_width(), 36.0));
                                if ui.add(back).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    app.admin_open = false;
                                }
                            });
                        });
                });
            });
        });
    });
}

fn full_panel(app: &DissonanceApp) -> bool {
    app.store.me().is_some_and(|m| platform_role::is_platform_admin(&m.role))
}

/// The label key of a platform role (anything unknown is a member).
pub fn role_key(role: &str) -> &'static str {
    match role {
        "owner" => "admin.role.owner",
        "admin" => "admin.role.admin",
        "staff" => "admin.role.staff",
        _ => "admin.role.member",
    }
}

/// "Tornar …": the menu entry that gives `role`.
pub fn set_role_key(role: &str) -> &'static str {
    match role {
        "admin" => "admin.setRole.admin",
        "staff" => "admin.setRole.staff",
        _ => "admin.setRole.member",
    }
}

/// The role tag: the owner filled with the accent, admin washed accent, staff green,
/// member grey (web `ROLE_BADGE`).
fn role_badge(ui: &mut Ui, role: &str) {
    let p = theme::pal();
    let (bg, fg, stroke) = match role {
        "owner" => (p.accent, p.accent_text, p.accent),
        "admin" => (p.accent.gamma_multiply(0.2), p.accent, p.accent.gamma_multiply(0.4)),
        "staff" => (p.green.gamma_multiply(0.15), p.green, p.green.gamma_multiply(0.4)),
        _ => (p.input_bg, p.text_muted, Color32::TRANSPARENT),
    };
    Frame::NONE.fill(bg).stroke(Stroke::new(1.0_f32, stroke)).corner_radius(crate::theme::cr(4)).inner_margin(Margin::symmetric(8, 2)).show(ui, |ui| {
        ui.label(RichText::new(t(role_key(role)).to_uppercase()).font(theme::strong_font(11.0)).color(fg));
    });
}

/// "Papel ▾" and its menu of `roles` (the ones I may give); the role picked, if any.
fn role_menu(ui: &mut Ui, user_id: &str, roles: &[&'static str]) -> Option<&'static str> {
    let p = theme::pal();
    let label = format!("{}  {}  {}", icons::USER_COG, t("admin.roleMenu"), icons::CHEVRON_DOWN);
    let b = egui::Button::new(RichText::new(label).font(theme::strong_font(12.0)).color(p.accent_text)).fill(p.accent).corner_radius(crate::theme::cr(4));
    let resp = ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("admin.roleMenuTip"));
    let popup = ui.make_persistent_id(("admin_role_menu", user_id));
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    let mut picked = None;
    egui::popup::popup_below_widget(ui, popup, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_min_width(192.0);
        for role in roles {
            if ui.add(widgets::MenuItem::new(t(set_role_key(role)))).clicked() {
                picked = Some(*role);
            }
        }
    });
    picked
}
