//! Home → Friends: online / all / pending / add, plus "Active now".

use crate::widgets::Tip as _;
use crate::app::{DissonanceApp, FriendsTab};
use crate::widgets::{self, Avatar};
use crate::{icons, theme};
use crate::i18n::{t, tf, tn};
use dissonance_core::models::{Friend, FriendRequest};
use dissonance_core::Cmd;
use egui::{Align, Align2, Color32, FontId, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};

pub fn page(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    egui::TopBottomPanel::top("friends_header")
        .exact_height(48.0)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(p.column).inner_margin(Margin::symmetric(16, 0)))
        .show_inside(ui, |ui| {
            // Full width: max_rect stops at the frame's margin.
            let r = ui.max_rect().expand2(egui::Vec2::new(16.0, 0.0));
            ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0_f32, p.line));
            header(app, ui);
        });
    // Like the web: the panel needs a roomy window, not a roomy column.
    // Split the rect by hand: a side panel inside a vertical layout doesn't
    // narrow what's left for the content.
    let full = ui.available_rect_before_wrap();
    let wide = ui.ctx().screen_rect().width() >= 1024.0;
    let main = if wide { full.with_max_x(full.right() - 320.0) } else { full };
    if wide {
        let side = full.with_min_x(main.right());
        ui.painter().rect_filled(side, crate::theme::cr(0), p.panel_bg);
        ui.painter().vline(side.left() + 0.5, side.y_range(), Stroke::new(1.0_f32, p.border.gamma_multiply(0.4)));
        let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(side.shrink(16.0)));
        ScrollArea::vertical().id_salt("active_now").auto_shrink([false, false]).show(&mut panel, |ui| active_now(app, ui));
    }
    let mut content = ui.new_child(egui::UiBuilder::new().max_rect(main.shrink(24.0)));
    content.set_max_width(content.available_width().min(896.0));
    match app.friends_tab {
        FriendsTab::Online | FriendsTab::All => list(app, &mut content),
        FriendsTab::Pending => pending(app, &mut content),
        FriendsTab::Add => add(app, &mut content),
    }
}

fn header(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    ui.horizontal_centered(|ui| {
        ui.label(RichText::new(icons::USERS).size(20.0).color(p.text_faint));
        ui.label(RichText::new(t("dm.friends")).font(theme::strong_font(14.0)).color(p.text));
        ui.add_space(6.0);
        let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 16.0), Sense::hover());
        ui.painter().rect_filled(r, crate::theme::cr(0), p.border);
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.x = 8.0;
        let pending = app.store.friend_requests().incoming.len() as u64;
        for (tab, label) in [(FriendsTab::Online, t("status.online")), (FriendsTab::All, t("friends.tab.all")), (FriendsTab::Pending, t("friends.tab.pending"))] {
            let badge = if tab == FriendsTab::Pending { pending } else { 0 };
            if tab_key(ui, label, app.friends_tab == tab, badge).clicked() {
                app.friends_tab = tab;
            }
        }
        // "Add friend": purple, green text once open (web).
        let active = app.friends_tab == FriendsTab::Add;
        let g = ui.painter().layout_no_wrap(t("person.addFriend").to_string(), theme::strong_font(12.0), Color32::WHITE);
        let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 24.0, 26.0), Sense::click());
        super::tour::mark(ui, super::tour::Target::AddFriend, r);
        if !active {
            ui.painter().rect_filled(r, crate::theme::cr(8), if resp.hovered() { p.accent_hover } else { p.accent });
        }
        let fg = if active { p.green } else { p.accent_text };
        ui.painter().galley_with_override_text_color(r.center() - g.size() / 2.0, g, fg);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            app.friends_tab = FriendsTab::Add;
            app.add_friend_status = None;
        }
    });
}

/// A header tab (web `TabButton`): 12 px, `#34363E` and bold when open;
/// the pending count as a red pill inside it.
fn tab_key(ui: &mut Ui, label: &str, active: bool, badge: u64) -> egui::Response {
    let p = theme::pal();
    let font = if active { theme::strong_font(12.0) } else { FontId::proportional(12.0) };
    let g = ui.painter().layout_no_wrap(label.to_string(), font, Color32::WHITE);
    let pill = (badge > 0).then(|| ui.painter().layout_no_wrap(badge.to_string(), theme::strong_font(10.0), Color32::WHITE));
    let pill_w = pill.as_ref().map_or(0.0, |b| 6.0 + b.size().x + 12.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(12.0 + g.size().x + pill_w + 12.0, 28.0), Sense::click());
    let hovered = resp.hovered();
    if active {
        ui.painter().rect_filled(r, crate::theme::cr(8), p.input_bg);
    } else if hovered {
        ui.painter().rect_filled(r, crate::theme::cr(8), p.hover_bg.gamma_multiply(0.5));
    }
    let fg = if active || hovered { p.text } else { p.text_muted };
    let gw = g.size().x;
    ui.painter().galley_with_override_text_color(egui::pos2(r.left() + 12.0, r.center().y - g.size().y / 2.0), g, fg);
    if let Some(b) = pill {
        let pr = egui::Rect::from_min_size(egui::pos2(r.left() + 12.0 + gw + 6.0, r.center().y - 9.0), Vec2::new(b.size().x + 12.0, 18.0));
        ui.painter().rect_filled(pr, crate::theme::cr(9), p.red);
        ui.painter().galley(pr.center() - b.size() / 2.0, b, Color32::WHITE);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn is_online(app: &DissonanceApp, f: &Friend) -> bool {
    matches!(
        super::status_of(app, &f.id).as_deref().or(Some(f.status.as_str())),
        Some("online") | Some("away") | Some("idle") | Some("dnd")
    )
}

fn filtered_friends(app: &DissonanceApp, online_only: bool) -> Vec<Friend> {
    let needle = app.friend_filter.trim().to_lowercase();
    let mut list: Vec<Friend> = app
        .store
        .friends()
        .into_iter()
        .filter(|f| !online_only || is_online(app, f))
        .filter(|f| {
            needle.is_empty()
                || f.display_name.to_lowercase().contains(&needle)
                || f.username.as_deref().is_some_and(|u| u.to_lowercase().contains(&needle))
                || f.email.as_deref().is_some_and(|e| e.to_lowercase().contains(&needle))
        })
        .collect();
    list.sort_by_key(|f| f.display_name.to_lowercase());
    list
}

fn search_box(ui: &mut Ui, value: &mut String, hint: &str) -> egui::Response {
    let p = theme::pal();
    Frame::NONE
        .fill(p.main_bg)
        .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.5)))
        .corner_radius(crate::theme::cr(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(icons::SEARCH).size(15.0).color(p.text_faint));
                ui.add(egui::TextEdit::singleline(value).frame(false).hint_text(hint).desired_width(f32::INFINITY))
            })
            .inner
        })
        .inner
}

fn list(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    let online_only = app.friends_tab == FriendsTab::Online;
    search_box(ui, &mut app.friend_filter, t("dm.searchFriends"));
    ui.add_space(16.0);
    let friends = filtered_friends(app, online_only);
    let n = friends.len().to_string();
    widgets::section_label(ui, &tf(if online_only { "friends.onlineCount" } else { "friends.allCount" }, &[("n", &n)]));
    ui.add_space(8.0);
    if friends.is_empty() {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(icons::USERS).size(40.0).color(p.text_faint));
            ui.label(RichText::new(t("dm.noFriendFound")).font(theme::strong_font(15.0)));
            ui.label(theme::muted(t(if online_only { "friends.nobodyOnline" } else { "friends.noneHint" })));
        });
        return;
    }
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for f in &friends {
            friend_row(app, ui, f);
            widgets::hline(ui);
        }
    });
}

fn friend_row(app: &mut DissonanceApp, ui: &mut Ui, f: &Friend) {
    let p = theme::pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.painter().rect_filled(rect, crate::theme::cr(12), p.hover_bg.gamma_multiply(0.5));
    }
    let status = super::status_of(app, &f.id).unwrap_or_else(|| f.status.clone());
    let av = egui::Rect::from_min_size(egui::pos2(rect.left() + 10.0, rect.center().y - 20.0), Vec2::splat(40.0));
    let url = super::media_url(app, f.avatar_url.as_deref());
    Avatar::new(&f.display_name, &f.id, 40.0)
        .url(url)
        .status(widgets::status_color(Some(&status)), if hovered { theme::shade(p.hover_bg, 0.8) } else { p.main_bg })
        .mobile(super::is_mobile(app, &f.id))
        .paint_at(ui, av);
    let x = av.right() + 12.0;
    ui.painter().text(egui::pos2(x, rect.center().y - 9.0), Align2::LEFT_CENTER, &f.display_name, theme::strong_font(14.0), p.text);
    ui.painter().text(
        egui::pos2(x, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        super::status_label(Some(&status)),
        FontId::proportional(12.0),
        p.text_faint,
    );
    // Right: message, more.
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_max(egui::pos2(rect.right() - 100.0, rect.top()), rect.max))
            .layout(Layout::right_to_left(Align::Center)),
    );
    child.add_space(8.0);
    let more = round_key(&mut child, icons::ELLIPSIS_VERTICAL, t("common.moreOptions"), 34.0, 18.0, false);
    more.context_menu(|ui| friend_menu(app, ui, f));
    let more_popup = child.make_persistent_id(("friend_more", &f.id));
    if more.clicked() {
        child.memory_mut(|m| m.toggle_popup(more_popup));
    }
    egui::popup::popup_below_widget(&child, more_popup, &more, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        friend_menu(app, ui, f);
    });
    if round_key(&mut child, icons::MESSAGE_SQUARE, t("chat.message"), 36.0, 17.0, true).clicked() {
        let _ = app.cmd_tx.send(Cmd::OpenDm { user_id: f.id.clone() });
    }
    if resp.clicked() && !child.rect_contains_pointer(child.max_rect()) {
        app.open_profile(&f.id);
    }
    resp.context_menu(|ui| friend_menu(app, ui, f));
}

/// A round key on a friend row: the message key on a grey disc with a
/// faint ring (web), the "more" key bare until hovered.
fn round_key(ui: &mut Ui, icon: &str, tip: &str, size: f32, glyph: f32, filled: bool) -> egui::Response {
    let p = theme::pal();
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hovered = resp.hovered();
    if filled {
        ui.painter().circle(r.center(), size / 2.0, if hovered { p.hover_bg } else { p.surface }, Stroke::new(1.0_f32, p.border.gamma_multiply(0.3)));
    } else if hovered {
        ui.painter().circle_filled(r.center(), size / 2.0, p.hover_bg);
    }
    let fg = if hovered { p.text } else if filled { p.text_muted } else { p.text_faint };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(glyph), fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip)
}

fn friend_menu(app: &mut DissonanceApp, ui: &mut Ui, f: &Friend) {
    ui.set_min_width(176.0);
    if ui.add(widgets::MenuItem::new(t("person.viewProfile")).icon(icons::USER)).clicked() {
        app.open_profile(&f.id);
        ui.close_menu();
    }
    if ui.add(widgets::MenuItem::new(t("person.message")).icon(icons::MESSAGE_SQUARE)).clicked() {
        let _ = app.cmd_tx.send(Cmd::OpenDm { user_id: f.id.clone() });
        ui.close_menu();
    }
    widgets::menu_separator(ui);
    if ui.add(widgets::MenuItem::new(t("friends.remove")).icon(icons::USER_MINUS).danger()).clicked() {
        let _ = app.cmd_tx.send(Cmd::RemoveFriend { user_id: f.id.clone() });
        ui.close_menu();
    }
}

fn pending(app: &mut DissonanceApp, ui: &mut Ui) {
    let reqs = app.store.friend_requests();
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        widgets::section_label(ui, &tf("friends.incoming", &[("n", &reqs.incoming.len().to_string())]));
        ui.add_space(8.0);
        if reqs.incoming.is_empty() {
            ui.label(theme::muted(t("friends.noIncoming")));
        }
        for r in &reqs.incoming {
            request_card(app, ui, r, true);
        }
        ui.add_space(20.0);
        widgets::section_label(ui, &tf("friends.sentTitle", &[("n", &reqs.outgoing.len().to_string())]));
        ui.add_space(8.0);
        if reqs.outgoing.is_empty() {
            ui.label(theme::muted(t("friends.noSent")));
        }
        for r in &reqs.outgoing {
            request_card(app, ui, r, false);
        }
    });
}

fn request_card(app: &mut DissonanceApp, ui: &mut Ui, r: &FriendRequest, incoming: bool) {
    let p = theme::pal();
    Frame::NONE
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4)))
        .corner_radius(crate::theme::cr(12))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                // Round photos for requests (web `rounded-full`).
                let url = super::media_url(app, r.user.avatar_url.as_deref());
                let av = ui.add(Avatar::new(&r.user.display_name, &r.user.id, 40.0).url(url).circle());
                if av.interact(Sense::click()).clicked() {
                    app.open_profile(&r.user.id);
                }
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(&r.user.display_name).font(theme::strong_font(14.0)).color(p.text));
                    ui.label(theme::faint(t(if incoming { "friends.receivedOne" } else { "friends.sentOne" })));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    // Incoming: red ✕ and green ✓ discs; sent: a red ✕ on the dark fill.
                    let (fill, fg) = if incoming { (p.red, Color32::WHITE) } else { (p.rail_bg, p.red) };
                    let tip = t(if incoming { "friends.decline" } else { "common.cancel" });
                    if disc(ui, icons::X, tip, fill, fg).clicked() {
                        let _ = app.cmd_tx.send(Cmd::DeclineFriendRequest { id: r.id.clone() });
                    }
                    if incoming && disc(ui, icons::CHECK, t("friends.accept"), p.green, Color32::WHITE).clicked() {
                        let _ = app.cmd_tx.send(Cmd::AcceptFriendRequest { id: r.id.clone() });
                    }
                });
            });
        });
    ui.add_space(4.0);
}

/// A 32 px round key with a 16 px glyph, a little lighter on hover.
fn disc(ui: &mut Ui, icon: &str, tip: &str, fill: Color32, fg: Color32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    let fill = if resp.hovered() { fill.gamma_multiply(0.8) } else { fill };
    ui.painter().circle_filled(r.center(), 16.0, fill);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip)
}

fn add(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    ui.set_max_width(576.0);
    ui.label(RichText::new(t("person.addFriend").to_uppercase()).font(theme::strong_font(16.0)).color(p.text));
    ui.label(theme::muted(t("friends.addHint")));
    ui.add_space(12.0);
    Frame::NONE
        .fill(p.main_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(crate::theme::cr(12))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut app.add_friend_draft)
                        .frame(false)
                        .hint_text(t("friends.addPlaceholder"))
                        .desired_width(ui.available_width() - 180.0)
                        .margin(Margin::symmetric(8, 8)),
                );
                if edit.changed() {
                    app.add_friend_status = None;
                }
                let can = !app.add_friend_draft.trim().is_empty() && !app.add_friend_busy;
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let label = t(if app.add_friend_busy { "friends.sending" } else { "friends.send" });
                let btn = egui::Button::new(RichText::new(label).font(theme::strong_font(12.0)).color(p.accent_text))
                    .fill(p.accent)
                    .min_size(Vec2::new(0.0, 34.0));
                if (ui.add_enabled(can, btn).clicked() || (enter && can)) && can {
                    app.add_friend_busy = true;
                    let _ = app.cmd_tx.send(Cmd::SendFriendRequest { target: app.add_friend_draft.trim().to_string() });
                }
            });
        });
    if let Some((ok, msg)) = &app.add_friend_status {
        ui.add_space(8.0);
        ui.label(RichText::new(msg).size(13.0).color(if *ok { p.green } else { p.red }));
    }
}

/// Right column (web `ActiveNowPanel`): who's in voice, per room, and the
/// online friends.
fn active_now(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    // Rooms with people, across my servers.
    let mut rooms = Vec::new();
    for server in app.store.servers() {
        let Some(detail) = app.store.server_detail(&server.id) else {
            // Someone's in voice there but the server was never opened:
            // fetch its detail for the room names (web: every server's channels).
            let busy = app.store.server_voice_channels(&server.id).iter().any(|c| !app.store.voice_seats(c).is_empty());
            if busy && app.details_requested.insert(server.id.clone()) {
                let _ = app.cmd_tx.send(Cmd::LoadServerDetail { server_id: server.id.clone() });
            }
            continue;
        };
        for ch in detail.channels.iter().filter(|c| c.channel_type == "voice") {
            // Presence-merged seats: rooms we never joined show up too.
            let people = app.store.voice_seats(&ch.id);
            if !people.is_empty() {
                rooms.push((server.clone(), ch.clone(), people));
            }
        }
    }
    let online: Vec<Friend> = app.store.friends().into_iter().filter(|f| is_online(app, f)).collect();

    // Title, with "N voice channels" when there are any.
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("friends.activeNow")).font(theme::strong_font(18.0)).color(p.text));
        if !rooms.is_empty() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let text = tn("friends.voiceChannels", rooms.len() as i64, &[]);
                let g = ui.painter().layout_no_wrap(text, theme::strong_font(12.0), p.green);
                let (r, _) = ui.allocate_exact_size(Vec2::new(8.0 + 12.0 + 6.0 + g.size().x + 8.0, 20.0), Sense::hover());
                ui.painter().rect_filled(r, crate::theme::cr(10), p.green.gamma_multiply(0.1));
                // The radio icon breathes like the web's `animate-pulse`.
                let t = ui.input(|i| i.time) as f32;
                let pulse = 0.65 + 0.35 * (t * std::f32::consts::PI).cos().abs();
                ui.painter().text(egui::pos2(r.left() + 8.0 + 6.0, r.center().y), Align2::CENTER_CENTER, icons::RADIO, FontId::proportional(12.0), p.green.gamma_multiply(pulse));
                ui.painter().galley(egui::pos2(r.left() + 8.0 + 12.0 + 6.0, r.center().y - g.size().y / 2.0), g, p.green);
                crate::widgets::repaint_in(ui.ctx(), std::time::Duration::from_millis(50));
            });
        }
    });
    ui.add_space(16.0);

    if rooms.is_empty() && online.is_empty() {
        ui.add_space(32.0);
        ui.vertical_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
            ui.painter().rect(r, crate::theme::cr(16), p.surface, Stroke::new(1.0_f32, p.border.gamma_multiply(0.4)), egui::StrokeKind::Inside);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::RADIO, FontId::proportional(22.0), p.text_faint);
            ui.add_space(12.0);
            ui.label(RichText::new(t("friends.quiet")).font(theme::strong_font(14.0)).color(p.text));
            ui.add_space(4.0);
            ui.set_max_width(200.0);
            ui.label(RichText::new(t("friends.quietHint")).size(12.0).color(p.text_faint));
        });
        return;
    }

    for (server, ch, people) in &rooms {
        room_card(app, ui, server, ch, people);
        ui.add_space(12.0);
    }

    if !online.is_empty() {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            ui.label(RichText::new(t("friends.onlineFriends").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint));
        });
        ui.add_space(8.0);
        for f in &online {
            online_friend(app, ui, f);
            ui.add_space(6.0);
        }
    }
}

/// A voice room with people in it: the server's round initials, its name,
/// the room in green, the first three photos (and "+N"), then who's there.
fn room_card(app: &mut DissonanceApp, ui: &mut Ui, server: &dissonance_core::models::ServerSummary, ch: &dissonance_core::models::Channel, people: &[dissonance_core::store::VoiceSeat]) {
    let p = theme::pal();
    let id = ui.id().with(("room_card", &ch.id));
    let hovered = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let resp = Frame::NONE
        .fill(if hovered { p.input_bg } else { p.surface })
        .stroke(Stroke::new(1.0_f32, p.border.gamma_multiply(0.4)))
        .corner_radius(crate::theme::cr(12))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                // Round, purple-to-indigo, the name's first two letters (web).
                let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                let (a, b) = (crate::theme::pal().accent, crate::theme::shade(crate::theme::pal().accent_hover, 0.75));
                ui.painter().add(super::game_card::wash(r, crate::theme::cr(18), |x, y| b.lerp_to_gamma(a, (x + (1.0 - y)) / 2.0)));
                let letters: String = server.name.chars().take(2).collect::<String>().to_uppercase();
                ui.painter().text(r.center(), Align2::CENTER_CENTER, letters, theme::strong_font(12.0), Color32::WHITE);
                ui.add_space(4.0);
                // Photos first (right), the names take what's left.
                let shown = people.len().min(3);
                let extra = people.len() - shown;
                let stack_w = 28.0 + (shown + usize::from(extra > 0)).saturating_sub(1) as f32 * 20.0;
                let text_w = (ui.available_width() - stack_w - 12.0).max(40.0);
                ui.vertical(|ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    super::markdown::line(ui, &server.name, theme::strong_font(12.0), p.text, text_w).show(ui, p.text);
                    super::markdown::line(ui, &format!("{}  {}", icons::VOLUME_2, ch.name), theme::strong_font(11.0), p.green, text_w).show(ui, p.green);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (stack, _) = ui.allocate_exact_size(Vec2::new(stack_w, 28.0), Sense::hover());
                    let ring = if hovered { p.input_bg } else { p.surface };
                    for (i, seat) in people.iter().take(shown).enumerate() {
                        let c = egui::pos2(stack.left() + 14.0 + i as f32 * 20.0, stack.center().y);
                        ui.painter().circle_filled(c, 15.0, ring);
                        let url = super::media_url(app, app.store.presence_entry(&seat.user_id).and_then(|e| e.avatar_url).as_deref());
                        Avatar::new(&seat.display_name, &seat.user_id, 26.0).url(url).circle().paint_at(ui, egui::Rect::from_center_size(c, Vec2::splat(26.0)));
                    }
                    if extra > 0 {
                        let c = egui::pos2(stack.left() + 14.0 + shown as f32 * 20.0, stack.center().y);
                        ui.painter().circle_filled(c, 15.0, ring);
                        ui.painter().circle_filled(c, 13.0, p.red);
                        ui.painter().text(c, Align2::CENTER_CENTER, format!("+{extra}"), theme::strong_font(10.0), Color32::WHITE);
                    }
                });
            });
            ui.add_space(10.0);
            let top = ui.cursor().min;
            ui.painter().hline(top.x..=top.x + ui.available_width(), top.y, Stroke::new(1.0_f32, p.border.gamma_multiply(0.4)));
            ui.add_space(4.0);
            // "<names> in the call", the names brighter (web).
            let names: Vec<&str> = people.iter().map(|s| s.display_name.as_str()).collect();
            let summary = match names.as_slice() {
                [a, b, rest @ ..] if !rest.is_empty() => tf("friends.andMore", &[("names", &format!("{a}, {b}")), ("n", &rest.len().to_string())]),
                _ => names.join(", "),
            };
            let sentence = tf("friends.inCall", &[("names", "\u{0}")]);
            let mut job = egui::text::LayoutJob::default();
            let faint = egui::TextFormat::simple(FontId::proportional(11.0), p.text_faint);
            let bright = egui::TextFormat::simple(theme::strong_font(11.0), p.text_muted);
            for (i, part) in sentence.split('\u{0}').enumerate() {
                if i > 0 {
                    job.append(&summary, 0.0, bright.clone());
                }
                job.append(part, 0.0, faint.clone());
            }
            job.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width());
            ui.label(job);
        })
        .response;
    let click = resp.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.ctx().data_mut(|d| d.insert_temp(id, click.hovered()));
    if click.clicked() {
        let _ = app.cmd_tx.send(Cmd::SelectServer { server_id: server.id.clone(), channel_id: Some(ch.id.clone()) });
    }
}

/// An online friend in the side column: a card that opens the DM.
fn online_friend(app: &mut DissonanceApp, ui: &mut Ui, f: &Friend) {
    let p = theme::pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
    let hovered = resp.hovered();
    let fill = if hovered { p.input_bg } else { p.surface.gamma_multiply(0.6) };
    ui.painter().rect(rect, crate::theme::cr(12), fill, Stroke::new(1.0_f32, p.border.gamma_multiply(0.3)), egui::StrokeKind::Inside);
    let status = super::status_of(app, &f.id).unwrap_or_else(|| f.status.clone());
    let url = super::media_url(app, f.avatar_url.as_deref());
    let av = egui::Rect::from_min_size(egui::pos2(rect.left() + 10.0, rect.center().y - 16.0), Vec2::splat(32.0));
    Avatar::new(&f.display_name, &f.id, 32.0)
        .url(url)
        .status(widgets::status_color(Some(&status)), if hovered { p.input_bg } else { p.panel_bg })
        .mobile(super::is_mobile(app, &f.id))
        .paint_at(ui, av);
    let key = egui::Rect::from_center_size(egui::pos2(rect.right() - 10.0 - 14.0, rect.center().y), Vec2::splat(28.0));
    let x = av.right() + 10.0;
    let w = (key.left() - 8.0 - x).max(20.0);
    let name = widgets::elided(ui, &f.display_name, theme::strong_font(12.0), p.text, w);
    ui.painter().galley(egui::pos2(x, rect.center().y - name.size().y), name, p.text);
    let label = widgets::elided(ui, super::status_label(Some(&status)), FontId::proportional(11.0), p.text_faint, w);
    ui.painter().galley(egui::pos2(x, rect.center().y + 1.0), label, p.text_faint);
    let key_resp = ui.interact(key, ui.id().with(("friend_chat", &f.id)), Sense::click()).tip(t("friends.chat"));
    let (bg, fg) = if key_resp.hovered() { (p.accent, crate::theme::pal().accent_text) } else { (p.rail_bg, p.text_faint) };
    ui.painter().circle_filled(key.center(), 14.0, bg);
    ui.painter().text(key.center(), Align2::CENTER_CENTER, icons::MESSAGE_SQUARE, FontId::proportional(13.0), fg);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() || key_resp.clicked() {
        let _ = app.cmd_tx.send(Cmd::OpenDm { user_id: f.id.clone() });
    }
}
