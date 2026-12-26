//! Server rail: home (DMs), one rounded square per server, add/join. Marks
//! as in the web's `ServerSidebar`: your call's server
//! gets a glowing green pill and a green corner square (a spinning outline
//! while connecting; a crossed mic / headphones when you're muted or
//! deafened), a red pill and a LIVE tag while you share your screen;
//! servers where *other* people are in voice get a grey badge with the
//! voice bars.

use crate::widgets::Tip as _;
use crate::app::{DissonanceApp, ServerDialog};
use crate::i18n::{t, tf};
use crate::widgets::Avatar;
use crate::{icons, theme};
use dissonance_core::models::{RailFolder, RailItem, ServerSummary};
use dissonance_core::rail::{self as layout, Dragged, DropTarget};
use dissonance_core::store::{Selection, VoiceLink};
use dissonance_core::Cmd;
use egui::{Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

const ICON: f32 = 48.0;
/// How many people who wrote to me show under the servers (web `RAIL_DMS`).
const RECENT_DMS: usize = 4;
// The theme's call colors: in a call, live.
fn green() -> Color32 {
    crate::theme::pal().green
}
fn red() -> Color32 {
    crate::theme::pal().red
}

enum Face<'a> {
    Glyph(&'a str),
    /// The green "+" (web `ActionButton`).
    Action(&'a str),
    /// A new version to install: solid green, white glyph.
    Update(&'a str),
    Server { name: &'a str, url: Option<String> },
}

/// Our own call on a server (web `MyCall`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum MyCall {
    Voice,
    Live,
    Connecting,
}

/// Our microphone and headphones in that call (web `MyAudio`).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum MyAudio {
    #[default]
    On,
    Muted,
    Deafened,
}

#[derive(Default)]
struct Marks {
    unread: u64,
    /// Others are in a voice room here.
    others_in_voice: bool,
    my_call: Option<MyCall>,
    audio: MyAudio,
    /// I'm a platform admin inside without being seen (an eye, bottom left).
    hidden: bool,
}

pub fn rail(app: &mut DissonanceApp, ui: &mut Ui) {
    // Each instance's part is drawn with that instance's session active (the rail's pieces read
    // `app.store` and send to `app.cmd_tx`); then the instance the person was on, or the one
    // they clicked in, is active again (crate::federation).
    let shown = app.federation.active.clone();
    let mut chosen = shown.clone();
    let guests = app.guest_domains();

    egui::ScrollArea::vertical()
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.add_space(12.0);
            app.swap_active(None);
            app.federation.section_live = shown.is_none();
            app.federation.section_drag = true;
            let top = ui.cursor().top();
            let went = home_part(app, ui);
            if went || clicked_between(ui, top, ui.cursor().top()) {
                chosen = None;
            }
            // Home's part ends with a line when it has no servers (after the calendar).
            let mut lined = app.store.servers().is_empty();
            for domain in &guests {
                if !app.swap_active(Some(domain.clone())) {
                    continue;
                }
                app.federation.section_live = shown.as_deref() == Some(domain.as_str());
                app.federation.section_drag = false;
                if !lined {
                    separator(ui);
                }
                lined = false;
                let top = ui.cursor().top();
                guest_part(app, ui, domain);
                if clicked_between(ui, top, ui.cursor().top()) {
                    chosen = Some(domain.clone());
                }
            }
            app.swap_active(None);
            app.federation.section_live = true;
            // Web: the line before "+" shows even with no servers.
            separator(ui);
            join_button(app, ui);
            update_button(app, ui);
            app.federation.section_live = shown.is_none();
            let top = ui.cursor().top();
            recent_dms(app, ui);
            if clicked_between(ui, top, ui.cursor().top()) {
                chosen = None;
            }
            ui.add_space(12.0);
        });
    app.swap_active(shown);
    app.switch_to(chosen);
    app.federation.section_live = true;
    app.federation.section_drag = true;
    rename_dialog(app, ui.ctx());
}

/// Whether the person clicked in the rail between `top` and `bottom` this frame.
fn clicked_between(ui: &Ui, top: f32, bottom: f32) -> bool {
    ui.input(|i| {
        (i.pointer.primary_clicked() || i.pointer.secondary_clicked())
            && i.pointer.interact_pos().is_some_and(|p| p.y >= top && p.y < bottom && ui.max_rect().x_range().contains(p.x))
    })
}

/// Another instance's part: its name, then its servers (in the order it gives them; only home's
/// own order and folders can be arranged here).
fn guest_part(app: &mut DissonanceApp, ui: &mut Ui, domain: &str) {
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    let call = my_call(app);
    let short: String = domain.split(':').next().unwrap_or(domain).chars().take(11).collect();
    let label = if short.len() < domain.len() { format!("{short}…") } else { short };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 14.0), Sense::hover());
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(10.0), theme::pal().text_faint);
    resp.tip(domain);
    let servers = app.store.servers();
    if servers.is_empty() {
        let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ICON), Sense::hover());
        loading_square(ui, Rect::from_center_size(row.center(), Vec2::splat(ICON)));
        return;
    }
    let mut target = None;
    for (index, server) in servers.iter().enumerate() {
        server_row(app, ui, &me, &call, server, &[], index, None, None, &mut target);
    }
}

/// Which server our call is on in the active instance, and its state.
fn my_call(app: &DissonanceApp) -> Option<(String, MyCall, MyAudio)> {
    let session = app.store.voice_session();
    session.as_ref().and_then(|s| {
        let server = app
            .store
            .servers()
            .into_iter()
            .find(|sv| app.store.server_detail(&sv.id).is_some_and(|d| d.channels.iter().any(|c| c.id == s.channel_id)))?;
        let state = if s.connecting || matches!(s.link, VoiceLink::Reconnecting | VoiceLink::Rejoining { .. }) {
            MyCall::Connecting
        } else if s.share.is_some() {
            MyCall::Live
        } else {
            MyCall::Voice
        };
        let audio = if s.deafened {
            MyAudio::Deafened
        } else if s.muted {
            MyAudio::Muted
        } else {
            MyAudio::On
        };
        Some((server.id, state, audio))
    })
}

/// Home's part: the menu key (direct messages, inbox, calendar, alarm clock), my servers and folders.
/// True when the inbox's panel went somewhere (the rail then shows home).
fn home_part(app: &mut DissonanceApp, ui: &mut Ui) -> bool {
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    let call = my_call(app);
    // Only the instance the person is on shows its selection.
    let home = app.store.selection() == Selection::Home && app.federation.section_live;
    let dm_unread: u64 = app
        .store
        .dms()
        .iter()
        .map(|c| app.store.unread_for(&format!("dm:{}", c.id)))
        .sum();
    // Web `totalHomeBadge`: unread DMs + incoming friend requests.
    let badge = dm_unread + app.store.friend_requests().incoming.len() as u64;
    // One key (⋯) with a menu, so the servers start higher: the DMs, the inbox, the calendar,
    // the alarm clock and WoW Forever's status (with its setting on). The inbox and WoW open
    // their panel beside the key. Its badge: theirs together (web `RailMenu`).
    let on_calendar = app.calendar.is_open() && !app.call_view;
    let inbox_unread = app.store.inbox_unread();
    let news = super::calendar::news(app);
    let menu_id = egui::Id::new("rail_menu_open");
    let wow_id = egui::Id::new("wow_status_open");
    let wow_on = app.store.me().is_some_and(|m| m.show_wow_status);
    let mut menu_open = ui.data(|d| d.get_temp::<bool>(menu_id)).unwrap_or(false);
    // Screenshot runs: `DISSONANCE_SCREEN=wow-status` starts with its panel open.
    let mut wow_open = wow_on
        && ui
            .data(|d| d.get_temp::<bool>(wow_id))
            .unwrap_or_else(|| std::env::var("DISSONANCE_SCREEN").is_ok_and(|v| v == "wow-status"));
    let active = home || on_calendar || menu_open || app.inbox.open || app.alarms.is_open() || wow_open;
    let marks = Marks { unread: badge + inbox_unread + news, ..Default::default() };
    let key = item(ui, "menu", Face::Glyph(icons::ELLIPSIS), active, marks, false).tip(t("rail.menu"));
    super::tour::mark(ui, super::tour::Target::Home, key.rect);
    super::tour::mark(ui, super::tour::Target::Calendar, key.rect);
    if key.clicked() {
        // The menu, or closes whatever the key had open.
        menu_open = !(menu_open || app.inbox.open || wow_open);
        app.inbox.open = false;
        wow_open = false;
    }
    if menu_open {
        egui::Area::new(egui::Id::new("rail_menu"))
            .kind(egui::UiKind::Menu)
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(ui.max_rect().right() + 10.0, key.rect.top()))
            .constrain(true)
            // Like egui's own menus: start at the menu width, grow to the labels.
            .default_width(ui.spacing().menu_width)
            .show(ui.ctx(), |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(208.0);
                    ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                        let row = |ui: &mut Ui, item: crate::widgets::MenuItem, count: u64, color: Color32| {
                            let resp = ui.add(item);
                            if count > 0 {
                                crate::widgets::paint_count(ui, resp.rect.right_center() - Vec2::new(10.0, 0.0), count, Align2::RIGHT_CENTER, color, 16.0);
                            }
                            resp.clicked()
                        };
                        let p = theme::pal();
                        if row(ui, crate::widgets::MenuItem::new(t("dm.title")).icon(icons::MESSAGE_SQUARE), badge, theme::red()) {
                            let _ = app.cmd_tx.send(Cmd::SelectHome);
                            app.call_view = false;
                            super::calendar::close(app);
                        }
                        // Mentions, replies, reminders, calendar and friends.
                        if row(ui, crate::widgets::MenuItem::new(t("inbox.title")).icon(icons::INBOX), inbox_unread, theme::red()) {
                            super::inbox::toggle(app);
                        }
                        // What the date polls I voted on scheduled.
                        if row(ui, crate::widgets::MenuItem::new(t("calendar.title")).icon(icons::CALENDAR_DAYS), news, p.accent) {
                            super::calendar::open(app, None);
                        }
                        // The alarm clock, with the next one under it.
                        let next = super::alarms::next().map(|a| format!("{} · {}", super::alarms::name(&a), a.time()));
                        let mut alarm = crate::widgets::MenuItem::new(t("alarm.title")).icon(icons::ALARM_CLOCK);
                        if let Some(next) = &next {
                            alarm = alarm.hint(next);
                        }
                        if row(ui, alarm, 0, p.accent) {
                            super::alarms::open(app);
                        }
                        if wow_on {
                            let (_, kind) = super::wow_status::current(app, ui);
                            let label = tf("wowStatus.label", &[("status", super::wow_status::label(kind))]);
                            if row(ui, crate::widgets::MenuItem::new(&label).dot(super::wow_status::color(kind)), 0, p.accent) {
                                wow_open = true;
                            }
                        }
                    });
                });
            });
        // Any click closes it: on an item (already acted on) or elsewhere; not on the key.
        let dismiss = ui.input(|i| i.pointer.any_click() || i.key_pressed(egui::Key::Escape));
        if dismiss && !key.clicked() {
            menu_open = false;
        }
    }
    ui.data_mut(|d| d.insert_temp(menu_id, menu_open));
    let went = super::inbox::panel(app, ui, key.rect);
    if wow_on {
        let (status, kind) = super::wow_status::current(app, ui);
        super::wow_status::panel(app, ui, key.rect, status.as_deref(), kind, &mut wow_open);
        ui.data_mut(|d| d.insert_temp(wow_id, wow_open));
    }
    separator(ui);

    servers_and_folders(app, ui, &me, &call);
    went
}

/// What a drag carries in the rail.
#[derive(Clone)]
struct RailDrag(Dragged);

/// The servers part: my order and folders, arranged by dragging.
/// A drag shows where it lands (a green line between items, a green ring on
/// a server or folder to join) and saves on release.
fn servers_and_folders(app: &mut DissonanceApp, ui: &mut Ui, me: &str, call: &Option<(String, MyCall, MyAudio)>) {
    let items = app.store.rail();
    let servers: std::collections::HashMap<String, ServerSummary> = app.store.servers().into_iter().map(|s| (s.id.clone(), s)).collect();
    let dragging = egui::DragAndDrop::payload::<RailDrag>(ui.ctx()).map(|d| d.0.clone());
    let mut target: Option<DropTarget> = None;
    for (index, item) in items.iter().enumerate() {
        match item {
            RailItem::Server { server } => {
                if let Some(s) = servers.get(server) {
                    server_row(app, ui, me, call, s, &items, index, None, dragging.as_ref(), &mut target);
                }
            }
            RailItem::Folder(f) => folder_row(app, ui, me, call, f, &servers, &items, index, dragging.as_ref(), &mut target),
        }
    }
    // After the last item.
    let (end, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
    if dragging.is_some() && pointer_in(ui, end.expand2(Vec2::new(0.0, 4.0))) {
        target = Some(DropTarget::Gap { index: items.len(), in_folder: None });
    }
    if app.rail_target == Some(DropTarget::Gap { index: items.len(), in_folder: None }) {
        drop_line(ui, end.top() - 1.0);
    }
    if let Some(d) = &dragging {
        ui.ctx().request_repaint();
        if ui.input(|i| i.pointer.any_released()) {
            egui::DragAndDrop::clear_payload(ui.ctx());
            if let Some(next) = target.as_ref().and_then(|t| layout::move_item(&items, d, t, layout::new_folder_id)) {
                let _ = app.cmd_tx.send(Cmd::SetRail { items: next });
            }
            target = None;
        }
    }
    app.rail_target = target;
}

fn pointer_in(ui: &Ui, r: Rect) -> bool {
    ui.ctx().pointer_latest_pos().is_some_and(|p| r.contains(p) && ui.clip_rect().contains(p))
}

/// The green line where a drag would land, `y` being the gap's middle.
fn drop_line(ui: &Ui, y: f32) {
    let x = ui.max_rect().center().x;
    let r = Rect::from_center_size(Pos2::new(x, y), Vec2::new(40.0, 2.0));
    ui.painter().rect_filled(r, crate::theme::cr(1), green());
}

fn drop_ring(ui: &Ui, icon: Rect) {
    ui.painter().rect_stroke(icon.expand(4.0), crate::theme::cr(14), Stroke::new(2.0_f32, green()), StrokeKind::Inside);
}

/// One server: in the rail at `index`, or at `index` of an open `folder`.
#[allow(clippy::too_many_arguments)]
fn server_row(
    app: &mut DissonanceApp,
    ui: &mut Ui,
    me: &str,
    call: &Option<(String, MyCall, MyAudio)>,
    server: &ServerSummary,
    items: &[RailItem],
    index: usize,
    folder: Option<&RailFolder>,
    dragging: Option<&Dragged>,
    target: &mut Option<DropTarget>,
) {
    let in_folder = folder.map(|f| f.folder.clone());
    if app.rail_target == Some(DropTarget::Gap { index, in_folder: in_folder.clone() }) {
        drop_line(ui, ui.cursor().top() - 4.0);
    }
    let (face, active, marks, tip) = server_face(app, me, call, server);
    let drag = app.federation.section_drag;
    let resp = item(ui, &server.id, face, active, marks, drag);
    if drag {
        resp.dnd_set_drag_payload(RailDrag(Dragged::Server(server.id.clone())));
    }
    if resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    }
    if app.rail_target == Some(DropTarget::Merge { server: server.id.clone() }) {
        drop_ring(ui, resp.rect);
    }
    // Where a drag over this row would land (web `RailList`).
    if let Some(d) = dragging {
        let zone = Rect::from_x_y_ranges(ui.max_rect().x_range(), (resp.rect.top() - 4.0)..=(resp.rect.bottom() + 4.0));
        if pointer_in(ui, zone) {
            let y = ((ui.ctx().pointer_latest_pos().map_or(0.0, |p| p.y) - zone.top()) / zone.height()).clamp(0.0, 1.0);
            let dragging_server = matches!(d, Dragged::Server(_));
            *target = match &in_folder {
                Some(f) => dragging_server.then(|| DropTarget::Gap { index: if y < 0.5 { index } else { index + 1 }, in_folder: Some(f.clone()) }),
                None if y < 0.25 => Some(DropTarget::Gap { index, in_folder: None }),
                None if y > 0.75 => Some(DropTarget::Gap { index: index + 1, in_folder: None }),
                None if dragging_server && *d != Dragged::Server(server.id.clone()) => Some(DropTarget::Merge { server: server.id.clone() }),
                None => Some(DropTarget::Gap { index: if y < 0.5 { index } else { index + 1 }, in_folder: None }),
            };
        }
    }
    let resp = resp.tip(tip);
    resp.context_menu(|ui| {
        ui.set_min_width(208.0);
        notification_items(app, ui, &server.id);
        crate::widgets::menu_separator(ui);
        for (by, key, glyph) in [(-1, "rail.moveUp", icons::ARROW_UP), (1, "rail.moveDown", icons::ARROW_DOWN)] {
            let next = layout::step(items, &server.id, by);
            if ui.add_enabled(next.is_some(), crate::widgets::MenuItem::new(t(key)).icon(glyph)).clicked() {
                if let Some(next) = next {
                    let _ = app.cmd_tx.send(Cmd::SetRail { items: next });
                }
                ui.close_menu();
            }
        }
    });
    if resp.clicked() {
        let _ = app.cmd_tx.send(Cmd::SelectServer { server_id: server.id.clone(), channel_id: None });
        app.call_view = false;
    }
}

/// Silence the server for a while (or turn it back on), and what it notifies of (web
/// `ServerNotificationsItems`).
fn notification_items(app: &mut DissonanceApp, ui: &mut Ui, server_id: &str) {
    use crate::widgets::{menu_separator, submenu, submenu_with, MenuItem};
    let settings = app.store.server_notifications(server_id);
    let mute = |muted: bool, minutes: Option<u32>| Cmd::MuteServer { server_id: server_id.to_string(), muted, minutes };
    if settings.muted {
        let until = settings.muted_until.as_deref().and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok());
        let hint = match until {
            Some(at) => tf("rail.mutedLeft", &[("left", &super::chat::mute_left(at.timestamp_millis() - chrono::Utc::now().timestamp_millis()))]),
            None => t("rail.mutedAlways").to_string(),
        };
        if ui.add(MenuItem::new(t("rail.unmuteServer")).icon(icons::BELL_RING).hint(&hint)).clicked() {
            let _ = app.cmd_tx.send(mute(false, None));
            ui.close_menu();
        }
    } else {
        submenu(ui, icons::BELL_OFF, t("rail.muteServer"), |ui| {
            for (key, minutes) in [
                ("rail.muteFor.15m", Some(15)),
                ("rail.muteFor.1h", Some(60)),
                ("rail.muteFor.3h", Some(180)),
                ("rail.muteFor.8h", Some(480)),
                ("rail.muteFor.24h", Some(1440)),
                ("rail.muteFor.always", None),
            ] {
                if ui.add(MenuItem::new(t(key))).clicked() {
                    let _ = app.cmd_tx.send(mute(true, minutes));
                    ui.close_menu();
                }
            }
        });
    }
    let levels = [("all", t("chat.level.all")), ("mentions", t("chat.level.mentions")), ("none", t("chat.level.none"))];
    let level = levels.iter().find(|(value, _)| *value == settings.level).map(|(_, label)| *label);
    submenu_with(ui, icons::BELL, t("rail.notifications"), level, |ui| {
        ui.set_min_width(208.0);
        // The menu stays open: more than one can be changed.
        let set = |choices: serde_json::Value| Cmd::SetServerNotifications { server_id: server_id.to_string(), choices };
        for (value, label) in levels {
            let on = settings.level == value;
            if ui.add(MenuItem::new(label).radio(on)).clicked() && !on {
                let _ = app.cmd_tx.send(set(serde_json::json!({ "level": value })));
            }
        }
        menu_separator(ui);
        for (key, label, on) in [
            ("suppressEveryone", "rail.notif.suppressEveryone", settings.suppress_everyone),
            ("muteEvents", "rail.notif.muteEvents", settings.mute_events),
            ("mobilePush", "rail.notif.mobilePush", settings.mobile_push),
        ] {
            if key == "mobilePush" {
                menu_separator(ui);
            }
            if ui.add(MenuItem::new(t(label)).tick(on)).clicked() {
                let _ = app.cmd_tx.send(set(serde_json::json!({ key: !on })));
            }
        }
    });
}

/// A folder: closed, a tile with up to four of its servers; open, its
/// servers under a folder icon on a band of its color.
#[allow(clippy::too_many_arguments)]
fn folder_row(
    app: &mut DissonanceApp,
    ui: &mut Ui,
    me: &str,
    call: &Option<(String, MyCall, MyAudio)>,
    folder: &RailFolder,
    servers: &std::collections::HashMap<String, ServerSummary>,
    items: &[RailItem],
    index: usize,
    dragging: Option<&Dragged>,
    target: &mut Option<DropTarget>,
) {
    let p = theme::pal();
    let color = {
        let c = layout::folder_color(folder);
        Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
    };
    let members: Vec<&ServerSummary> = folder.servers.iter().filter_map(|id| servers.get(id)).collect();
    let label = folder.name.clone().unwrap_or_else(|| members.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", "));
    let open = app.rail_open.contains(&folder.folder);
    let unread: u64 = folder.servers.iter().map(|id| app.store.server_unread(id)).sum();
    let holds_selected = matches!(app.store.selection(), Selection::Server(ref id) if folder.servers.contains(id));

    if app.rail_target == Some(DropTarget::Gap { index, in_folder: None }) {
        drop_line(ui, ui.cursor().top() - 4.0);
    }
    // The band behind an open folder is painted once its height is known.
    let band = ui.painter().add(egui::Shape::Noop);
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ICON), Sense::hover());
    let tile = Rect::from_center_size(row.center(), Vec2::splat(ICON));
    let resp = ui.interact(tile, ui.id().with(("rail-folder", &folder.folder)), Sense::click_and_drag());
    resp.dnd_set_drag_payload(RailDrag(Dragged::Folder(folder.folder.clone())));
    if resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    }
    let painter = ui.painter();
    if !open {
        // The white pill: the open server is inside, or something is unread.
        let h = if holds_selected { 40.0 } else if resp.hovered() { 20.0 } else if unread > 0 { 8.0 } else { 0.0 };
        let h = ui.ctx().animate_value_with_time(resp.id.with("pill"), h, 0.12);
        if h > 0.5 {
            let pill = Rect::from_min_size(Pos2::new(row.left(), row.center().y - h / 2.0), Vec2::new(4.0, h));
            painter.rect_filled(pill, CornerRadius { nw: 0, sw: 0, ne: 4, se: 4 }, p.text);
        }
        painter.rect_filled(tile, crate::theme::cr(10), color.gamma_multiply(0.25));
        // Up to four servers, 15 px each in a 2×2 grid.
        let origin = tile.center() - Vec2::splat(16.5);
        for (i, s) in members.iter().take(4).enumerate() {
            let at = origin + Vec2::new((i % 2) as f32 * 18.0, (i / 2) as f32 * 18.0);
            let mini = Rect::from_min_size(at, Vec2::splat(15.0));
            painter.rect_filled(mini, crate::theme::cr(4), p.surface);
            let initials: String = s.name.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect::<String>().to_uppercase();
            painter.text(mini.center(), Align2::CENTER_CENTER, initials, theme::strong_font(6.0), p.text_muted);
            if let Some(url) = super::media_url(app, s.icon_url.as_deref()) {
                egui::Image::new(url).corner_radius(crate::theme::cr(4)).show_loading_spinner(false).paint_at(ui, mini);
            }
        }
        if unread > 0 {
            unread_badge(ui, tile, Align2::RIGHT_BOTTOM, unread);
        }
    } else {
        ui.painter().text(tile.center(), Align2::CENTER_CENTER, icons::FOLDER_OPEN, FontId::proportional(22.0), color);
    }
    if app.rail_target == Some(DropTarget::Into { folder: folder.folder.clone() }) {
        drop_ring(ui, tile);
    }
    // Where a drag over the folder's own tile would land.
    if let Some(d) = dragging {
        let zone = Rect::from_x_y_ranges(ui.max_rect().x_range(), (tile.top() - 4.0)..=(tile.bottom() + 4.0));
        if pointer_in(ui, zone) {
            let y = ((ui.ctx().pointer_latest_pos().map_or(0.0, |p| p.y) - zone.top()) / zone.height()).clamp(0.0, 1.0);
            let dragging_server = matches!(d, Dragged::Server(_));
            *target = Some(if y < 0.25 || (!dragging_server && y < 0.5) {
                DropTarget::Gap { index, in_folder: None }
            } else if !open && y > 0.75 {
                DropTarget::Gap { index: index + 1, in_folder: None }
            } else if dragging_server {
                DropTarget::Into { folder: folder.folder.clone() }
            } else {
                DropTarget::Gap { index: index + 1, in_folder: None }
            });
        }
    }
    let resp = resp.tip(&label).on_hover_cursor(CursorIcon::PointingHand);
    resp.context_menu(|ui| {
        if ui.add(crate::widgets::MenuItem::new(t("rail.folderRename")).icon(icons::PENCIL)).clicked() {
            app.rail_rename = Some((folder.folder.clone(), folder.name.clone().unwrap_or_default()));
            ui.close_menu();
        }
        ui.label(egui::RichText::new(t("rail.folderColor")).size(11.0).color(theme::pal().text_faint));
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(4.0 * 30.0);
            for (i, c) in layout::FOLDER_COLORS.iter().enumerate() {
                let swatch = Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, *c as u8);
                let (r, sr) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                ui.painter().circle_filled(r.center(), 11.0, swatch);
                if folder.color.unwrap_or(0) as usize == i {
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::CHECK, FontId::proportional(13.0), Color32::WHITE);
                }
                if sr.hovered() {
                    ui.painter().circle_stroke(r.center(), 12.0, Stroke::new(2.0_f32, Color32::from_white_alpha(150)));
                }
                if sr.tip(tf("rail.folderColorN", &[("n", &(i + 1).to_string())])).clicked() {
                    let color = if i == 0 { None } else { Some(i as u8) };
                    let _ = app.cmd_tx.send(Cmd::SetRail { items: layout::update_folder(items, &folder.folder, None, Some(color)) });
                    ui.close_menu();
                }
            }
        });
        ui.separator();
        if ui.add(crate::widgets::MenuItem::new(t("rail.folderUngroup")).icon(icons::UNGROUP)).clicked() {
            let _ = app.cmd_tx.send(Cmd::SetRail { items: layout::ungroup(items, &folder.folder) });
            ui.close_menu();
        }
    });
    if resp.clicked() {
        app.toggle_rail_folder(&folder.folder);
    }

    if open {
        for (j, s) in members.iter().enumerate() {
            server_row(app, ui, me, call, s, items, j, Some(folder), dragging, target);
        }
        // After the folder's last server.
        let (end, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
        let inside_end = DropTarget::Gap { index: members.len(), in_folder: Some(folder.folder.clone()) };
        if matches!(dragging, Some(Dragged::Server(_))) && pointer_in(ui, end.expand2(Vec2::new(0.0, 3.0))) {
            *target = Some(inside_end.clone());
        }
        if app.rail_target == Some(inside_end) {
            drop_line(ui, end.top());
        }
        let r = Rect::from_x_y_ranges(tile.x_range(), (tile.top())..=(end.bottom() + 2.0));
        ui.painter().set(band, egui::epaint::RectShape::filled(r, crate::theme::cr(12), color.gamma_multiply(0.15)));
    }
}

/// The folder name dialog ("Rename folder").
fn rename_dialog(app: &mut DissonanceApp, ctx: &egui::Context) {
    let Some((folder, mut name)) = app.rail_rename.take() else { return };
    let p = theme::pal();
    let mut close = false;
    let mut submit = false;
    let m = egui::Modal::new(egui::Id::new("rail_folder_rename"))
        .frame(egui::Frame::NONE.fill(p.column).corner_radius(crate::theme::cr(14)).stroke(Stroke::new(1.0_f32, p.border)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(340.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(icons::FOLDER).size(17.0).color(p.text_muted));
                ui.label(egui::RichText::new(t("rail.folderRename")).font(theme::strong_font(16.0)).color(p.text));
            });
            ui.add_space(12.0);
            ui.label(egui::RichText::new(t("rail.folderName").to_uppercase()).font(theme::strong_font(10.0)).color(p.text_faint));
            // Enter saves: taken before the field sees it (as the composers do).
            let id = egui::Id::new("rail_folder_name");
            if ui.memory(|m| m.has_focus(id)) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
                submit = true;
            }
            let r = ui.add(
                egui::TextEdit::singleline(&mut name)
                    .id(id)
                    .char_limit(layout::FOLDER_NAME_MAX)
                    .desired_width(f32::INFINITY)
                    .margin(egui::Margin::symmetric(10, 8)),
            );
            if !r.has_focus() && ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            ui.add_space(14.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let b = egui::Button::new(egui::RichText::new(t("common.save")).font(theme::strong_font(14.0)).color(Color32::WHITE))
                    .fill(p.accent)
                    .corner_radius(crate::theme::cr(8))
                    .min_size(Vec2::new(90.0, 36.0));
                if ui.add(b).clicked() {
                    submit = true;
                }
                if ui.add(egui::Button::new(egui::RichText::new(t("common.cancel")).size(14.0).color(p.text)).frame(false)).clicked() {
                    close = true;
                }
            });
        });
    if m.should_close() {
        close = true;
    }
    if submit {
        let trimmed = name.trim();
        let value = (!trimmed.is_empty()).then(|| trimmed.to_string());
        let items = app.store.rail();
        let _ = app.cmd_tx.send(Cmd::SetRail { items: layout::update_folder(&items, &folder, Some(value), None) });
        close = true;
    }
    if !close {
        app.rail_rename = Some((folder, name));
    }
}

/// A server's face, marks and tooltip in the rail.
fn server_face<'a>(app: &DissonanceApp, me: &str, call: &Option<(String, MyCall, MyAudio)>, server: &'a ServerSummary) -> (Face<'a>, bool, Marks, String) {
    // Only the instance the person is on shows its selection.
    let active = app.federation.section_live && matches!(app.store.selection(), Selection::Server(ref id) if *id == server.id);
    // Also for servers not opened yet: the store knows their
    // channels from the server activity (web `useSeedUnread`).
    let unread = app.store.server_unread(&server.id);
    // Seats merge presence, so this sees rooms we haven't joined.
    let others_in_voice = app
        .store
        .server_voice_channels(&server.id)
        .iter()
        .any(|c| app.store.voice_seats(c).iter().any(|s| s.user_id != me));
    let (my_call, audio) = match &call {
        Some((id, state, audio)) if *id == server.id => (Some(*state), *audio),
        _ => (None, MyAudio::On),
    };
    // Web: "name — you're in this voice room" (lowercased first letter).
    let state = match my_call {
        Some(MyCall::Voice) => Some("rail.inVoice"),
        Some(MyCall::Live) => Some("rail.live"),
        Some(MyCall::Connecting) => Some("rail.connecting"),
        None if others_in_voice => Some("rail.someoneInVoice"),
        None => None,
    };
    let tip = match state {
        Some(key) => format!("{} — {}", server.name, lower_first(t(key))),
        None => server.name.clone(),
    };
    let url = super::media_url(app, server.icon_url.as_deref());
    let face = Face::Server { name: &server.name, url };
    let marks = Marks { unread, others_in_voice, my_call, audio, hidden: server.hidden };
    let tip = if server.hidden { format!("{tip}
{}", t("rail.insideHidden")) } else { tip };
    (face, active, marks, tip)
}

fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
    let line = Rect::from_center_size(rect.center(), Vec2::new(32.0, 2.0));
    ui.painter().rect_filled(line, crate::theme::cr(1), theme::line());
}

/// One rail entry: indicator pill, rounded-square face, the marks.
fn item(ui: &mut Ui, id: &str, face: Face, active: bool, m: Marks, drag: bool) -> Response {
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ICON), Sense::hover());
    let rect = Rect::from_center_size(row.center(), Vec2::splat(ICON));
    let sense = if drag { Sense::click_and_drag() } else { Sense::click() };
    let resp = ui.interact(rect, ui.id().with(("rail", id)), sense);
    let hovered = resp.hovered();
    let p = theme::pal();
    let painter = ui.painter();
    let radius = crate::theme::cr(10);
    let ctx = ui.ctx().clone();

    // Left pill: glowing green (red while live, pulsing grey while
    // connecting) on our call's server, else the white one.
    match m.my_call {
        Some(call) => {
            let h = if active { 40.0 } else if hovered { 32.0 } else { 26.0 };
            let h = ctx.animate_value_with_time(resp.id.with("pill"), h, 0.12);
            let pill = Rect::from_min_size(Pos2::new(row.left(), row.center().y - h / 2.0), Vec2::new(6.0, h));
            let shape = CornerRadius { nw: 0, sw: 0, ne: 4, se: 4 };
            let color = match call {
                MyCall::Voice => green(),
                MyCall::Live => red(),
                MyCall::Connecting => {
                    ctx.request_repaint();
                    let t = ctx.input(|i| i.time) as f32;
                    crate::theme::pal().border.gamma_multiply(0.55 + 0.45 * (t * std::f32::consts::PI).sin().abs())
                }
            };
            if call != MyCall::Connecting {
                // `shadow-[0_0_10px_…]`
                painter.add(egui::epaint::Shadow { offset: [0, 0], blur: 10, spread: 0, color: color.gamma_multiply(0.55) }.as_shape(pill, shape));
            }
            painter.rect_filled(pill, shape, color);
        }
        None => {
            pill(ui, row, &resp, active, m.unread);
        }
    }

    let (bg, fg) = match &face {
        Face::Action(_) if hovered => (green(), Color32::WHITE),
        Face::Action(_) => (p.surface, green()),
        Face::Update(_) if hovered => (green().gamma_multiply(0.85), Color32::WHITE),
        Face::Update(_) => (green(), Color32::WHITE),
        _ if active || hovered => (p.accent, p.accent_text),
        _ => (p.surface, p.text_muted),
    };
    // Frost: every server on a steel shield (its picture as a round medallion on it), the
    // actions on square plaques; the selected one's enamel is lit, the hovered one glows.
    let frost = crate::frost::on();
    // Parchment: every server and action on a gold medallion; the selected one's well lit.
    let parchment = crate::parchment::on();
    if parchment && !matches!(face, Face::Update(_)) {
        crate::parchment::medallion(ui, rect, active && !matches!(face, Face::Action(_)), hovered);
    } else if frost && matches!(face, Face::Action(_)) {
        crate::frost::icebox(ui, rect, hovered);
    } else if frost && !matches!(face, Face::Update(_)) {
        crate::frost::shield(ui, rect, active, hovered);
    } else if crate::theme::pal().fantasy && !(active || hovered) && !matches!(face, Face::Update(_)) {
        crate::theme::metal_key(painter, rect, radius, false);
    } else if crate::theme::pal().fantasy && (active || hovered) && matches!(face, Face::Glyph(_) | Face::Server { .. }) {
        // The selected one: the accent as the game's buttons (web `.theme-tile.bg-brand`).
        crate::theme::bevel_button(painter, rect, radius, bg, false);
    } else {
        painter.rect_filled(rect, radius, bg);
        if crate::theme::pal().fantasy {
            painter.rect_stroke(rect, radius, egui::Stroke::new(1.0_f32, crate::theme::GOLD), egui::StrokeKind::Inside);
        }
    }
    let fg = if crate::theme::pal().fantasy && !(active || hovered) && matches!(face, Face::Glyph(_)) { Color32::from_rgb(0xE6, 0xC4, 0x7A) } else { fg };
    let fg = match &face {
        _ if parchment => match &face {
            Face::Action(_) => Color32::from_rgb(0x7F, 0xD8, 0x7F),
            Face::Glyph(_) | Face::Server { .. } if active || hovered => crate::parchment::GOLD_LIT,
            Face::Glyph(_) | Face::Server { .. } => crate::parchment::GOLD,
            _ => fg,
        },
        _ if !frost => fg,
        Face::Action(_) => Color32::from_rgb(0x5F, 0xE0, 0xB5),
        Face::Glyph(_) | Face::Server { .. } if active || hovered => Color32::WHITE,
        Face::Glyph(_) | Face::Server { .. } => Color32::from_rgb(0xCD, 0xEB, 0xFF),
        _ => fg,
    };
    match face {
        Face::Glyph(g) | Face::Action(g) | Face::Update(g) => {
            painter.text(rect.center(), Align2::CENTER_CENTER, g, FontId::proportional(22.0), fg);
        }
        Face::Server { name, url } => {
            let label: String = name
                .split_whitespace()
                .filter_map(|w| w.chars().next())
                .take(3)
                .collect::<String>()
                .to_uppercase();
            // Frost: a picture's medallion doesn't cover the whole key, so no initials under it.
            if !((frost || parchment) && url.is_some()) {
                painter.text(rect.center(), Align2::CENTER_CENTER, label, theme::strong_font(14.0), fg);
            }
            if let Some(url) = url {
                if parchment {
                    let m = crate::parchment::well(rect);
                    crate::widgets::paint_photo(ui, m, &url, egui::CornerRadius::same((m.width() / 2.0) as u8), false);
                } else if frost {
                    let m = crate::frost::medallion(rect);
                    crate::widgets::paint_photo(ui, m, &url, egui::CornerRadius::same((m.width() / 2.0) as u8), false);
                    crate::frost::medallion_rim(ui, m);
                } else {
                    crate::widgets::paint_photo(ui, rect, &url, radius, false);
                }
            }
        }
    }

    let audio_off = matches!(m.my_call, Some(MyCall::Voice | MyCall::Live)) && m.audio != MyAudio::On;
    // Our call: the corner square (live shows the LIVE tag instead, unless muted).
    if let Some(call) = m.my_call {
        if call != MyCall::Live || audio_off {
            corner_square(ui, rect, call, if audio_off { m.audio } else { MyAudio::On });
        }
        if call == MyCall::Live {
            live_tag(ui, rect);
        }
    } else if m.others_in_voice {
        voice_badge(ui, rect);
    }
    if m.hidden {
        hidden_badge(ui, rect);
    }
    if m.unread > 0 {
        // The same 16 px badge on Home and the servers (web `HomePillButton`).
        // While live the tag takes the bottom: a free top corner.
        let corner = match m.my_call {
            Some(MyCall::Live) if audio_off => Align2::LEFT_TOP,
            Some(MyCall::Live) => Align2::RIGHT_TOP,
            _ => Align2::RIGHT_BOTTOM,
        };
        unread_badge(ui, rect, corner, m.unread);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// The white pill at the row's left: open, hovered or with something unread.
fn pill(ui: &Ui, row: Rect, resp: &Response, active: bool, unread: u64) {
    let p = theme::pal();
    let h = if active { 40.0 } else if resp.hovered() { 20.0 } else if unread > 0 { 8.0 } else { 0.0 };
    let h = ui.ctx().animate_value_with_time(resp.id.with("pill"), h, 0.12);
    if h > 0.5 {
        let pill = Rect::from_min_size(Pos2::new(row.left(), row.center().y - h / 2.0), Vec2::new(4.0, h));
        // Parchment: gold on the leather (the theme's ink would not show).
        let color = if p.parchment { crate::parchment::GOLD } else { p.text };
        ui.painter().rect_filled(pill, CornerRadius { nw: 0, sw: 0, ne: 4, se: 4 }, color);
    }
}

/// Outer box of a mark sitting `out` px past `corner` of the icon.
fn at_corner(rect: Rect, corner: Align2, size: Vec2, out: f32) -> Rect {
    let x = match corner.x() {
        egui::Align::Min => rect.left() - out,
        _ => rect.right() + out - size.x,
    };
    let y = match corner.y() {
        egui::Align::Min => rect.top() - out,
        _ => rect.bottom() + out - size.y,
    };
    Rect::from_min_size(Pos2::new(x, y), size)
}

/// Green square (`w-4`, 3 px rail border) at the top-right; 20 px with a
/// crossed mic / headphones when muted / deafened; dark with a line running
/// around it while connecting.
fn corner_square(ui: &Ui, rect: Rect, call: MyCall, audio: MyAudio) {
    let p = theme::pal();
    let big = audio != MyAudio::On;
    let (size, out) = if big { (20.0, 6.0) } else { (16.0, 4.0) };
    let outer = at_corner(rect, Align2::RIGHT_TOP, Vec2::splat(size), out);
    let painter = ui.painter();
    painter.rect_filled(outer, crate::theme::cr(5), p.rail);
    let inner = outer.shrink(3.0);
    let fill = match call {
        MyCall::Voice => green(),
        MyCall::Live => red(),
        MyCall::Connecting => p.rail,
    };
    painter.rect_filled(inner, crate::theme::cr(2), fill);
    match (call, audio) {
        (MyCall::Connecting, _) => loading_square(ui, inner),
        (_, MyAudio::Muted) => {
            painter.text(inner.center(), Align2::CENTER_CENTER, icons::MIC_OFF, FontId::proportional(11.0), p.rail);
        }
        (_, MyAudio::Deafened) => {
            painter.text(inner.center(), Align2::CENTER_CENTER, icons::HEADPHONE_OFF, FontId::proportional(11.0), p.rail);
        }
        _ => {}
    }
}

/// The web's `LoadingSquare`: a grey outline with a lighter dash running
/// around it once a second.
fn loading_square(ui: &Ui, r: Rect) {
    let ctx = ui.ctx();
    crate::widgets::repaint_in(ctx, std::time::Duration::from_millis(33));
    let r = r.shrink(1.0);
    let painter = ui.painter();
    painter.rect_stroke(r, crate::theme::cr(2), Stroke::new(2.0_f32, crate::theme::pal().hover_bg), StrokeKind::Middle);
    // Walk the perimeter: 35% of it, starting where the clock says.
    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    let sides: Vec<(Pos2, Pos2)> = (0..4).map(|i| (corners[i], corners[(i + 1) % 4])).collect();
    let total: f32 = sides.iter().map(|(a, b)| a.distance(*b)).sum();
    let start = (ctx.input(|i| i.time) as f32).fract() * total;
    let mut pts = Vec::new();
    let steps = 24;
    for k in 0..=steps {
        let mut d = (start + total * 0.35 * k as f32 / steps as f32) % total;
        for (a, b) in &sides {
            let len = a.distance(*b);
            if d <= len {
                pts.push(a.lerp(*b, d / len));
                break;
            }
            d -= len;
        }
    }
    painter.add(egui::Shape::line(pts, Stroke::new(2.0_f32, crate::theme::pal().text_muted)));
}

/// "LIVE" in red under the icon (the voice list's tag), rail-bordered.
fn live_tag(ui: &Ui, rect: Rect) {
    tag(ui, rect, t("sidebar.live"), 8.0, red(), Color32::WHITE);
}

/// A few letters under the icon, rail-bordered.
fn tag(ui: &Ui, rect: Rect, text: &str, font: f32, fill: Color32, fg: Color32) {
    let p = theme::pal();
    let g = ui.painter().layout_no_wrap(text.to_owned(), theme::strong_font(font), fg);
    let size = Vec2::new(g.size().x + 8.0 + 4.0, g.size().y + 4.5 + 4.0);
    let outer = Rect::from_min_size(Pos2::new(rect.center().x - size.x / 2.0, rect.bottom() + 4.0 - size.y), size);
    ui.painter().rect_filled(outer, crate::theme::cr(5), p.rail);
    let inner = outer.shrink(2.0);
    ui.painter().rect_filled(inner, crate::theme::cr(3), fill);
    ui.painter().galley(inner.center() - g.size() / 2.0, g, fg);
}

/// Others in voice here: a mid-grey badge (`w-[22px] h-5`, 3 px rail border)
/// with the voice channel's four bars.
/// Web: a 20 px rounded square with a crossed eye, bottom left (`server-hidden-indicator`).
fn hidden_badge(ui: &Ui, rect: Rect) {
    let p = theme::pal();
    let outer = at_corner(rect, Align2::LEFT_BOTTOM, Vec2::splat(20.0), 4.0);
    let painter = ui.painter();
    painter.rect_filled(outer, crate::theme::cr(6), p.rail);
    let inner = outer.shrink(3.0);
    painter.rect_filled(inner, crate::theme::cr(3), crate::theme::pal().hover_bg);
    painter.text(inner.center(), Align2::CENTER_CENTER, icons::EYE_OFF, egui::FontId::proportional(10.0), crate::theme::pal().text);
}

fn voice_badge(ui: &Ui, rect: Rect) {
    let p = theme::pal();
    let outer = at_corner(rect, Align2::RIGHT_TOP, Vec2::new(22.0, 20.0), 6.0);
    let painter = ui.painter();
    painter.rect_filled(outer, crate::theme::cr(6), p.rail);
    let inner = outer.shrink(3.0);
    painter.rect_filled(inner, crate::theme::cr(3), crate::theme::pal().hover_bg);
    // `VoiceBars`: viewBox 14..98 × 20..100 drawn at 12×11.
    let (k_x, k_y) = (12.0 / 84.0, 11.0 / 80.0);
    let origin = inner.center() - Vec2::new(6.0, 5.5);
    for (x, y, h) in [(14.0, 44.0, 32.0), (38.0, 20.0, 80.0), (62.0, 36.0, 48.0), (86.0, 28.0, 64.0)] {
        let bar = Rect::from_min_size(origin + Vec2::new((x - 14.0) * k_x, (y - 20.0) * k_y), Vec2::new(12.0 * k_x, h * k_y));
        painter.rect_filled(bar, crate::theme::cr(1), crate::theme::pal().text);
    }
}

/// Unread count, 16 px (`min-w-4 h-4`, 2 px rail border), in `corner`.
fn unread_badge(ui: &Ui, rect: Rect, corner: Align2, n: u64) {
    let p = theme::pal();
    let text = if n > 99 { "99+".to_string() } else { n.to_string() };
    let g = ui.painter().layout_no_wrap(text, theme::strong_font(9.0), Color32::WHITE);
    let size = Vec2::new((g.size().x + 6.0 + 4.0).max(16.0), 16.0);
    let outer = at_corner(rect, corner, size, 4.0);
    ui.painter().rect_filled(outer, crate::theme::cr(5), p.rail);
    let inner = outer.shrink(2.0);
    ui.painter().rect_filled(inner, crate::theme::cr(3), red());
    ui.painter().galley(inner.center() - g.size() / 2.0, g, Color32::WHITE);
}

/// "+" → the create / join dialog.
fn join_button(app: &mut DissonanceApp, ui: &mut Ui) {
    let join = item(ui, "join", Face::Action(icons::PLUS), false, Marks::default(), false).tip(t("rail.addServer"));
    super::tour::mark(ui, super::tour::Target::Servers, join.rect);
    if join.clicked() {
        app.server_dialog = Some(ServerDialog::Choose);
    }
}

/// Under the servers: the last few people who sent me a direct message, each opening their
/// conversation (web `RailDms`). The others are in the list behind the key at the top.
fn recent_dms(app: &mut DissonanceApp, ui: &mut Ui) {
    let recent = app.store.recent_senders(RECENT_DMS);
    if recent.is_empty() {
        return;
    }
    separator(ui);
    let p = theme::pal();
    let home = app.store.selection() == Selection::Home && app.federation.section_live && !app.call_view && !app.calendar.is_open();
    let open = app.store.active_channel().conversation_id.filter(|_| home);
    for conv in recent {
        let who = &conv.recipient;
        let unread = app.store.unread_for(&format!("dm:{}", conv.id));
        let active = open.as_deref() == Some(conv.id.as_str());
        let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ICON), Sense::hover());
        let rect = Rect::from_center_size(row.center(), Vec2::splat(ICON));
        let resp = ui.interact(rect, ui.id().with(("rail-dm", &conv.id)), Sense::click());
        pill(ui, row, &resp, active, unread);
        let status = super::status_of(app, &who.id).or(Some(who.status.clone()));
        Avatar::new(&who.display_name, &who.id, ICON)
            .url(super::media_url(app, who.avatar_url.as_deref()))
            .status(crate::widgets::status_color(status.as_deref()), p.rail)
            .mobile(super::is_mobile(app, &who.id))
            .paint_at(ui, rect);
        if unread > 0 {
            unread_badge(ui, rect, Align2::RIGHT_TOP, unread);
        }
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand).tip(&who.display_name);
        resp.context_menu(|ui| super::person_menu::show(app, ui, &who.id, &who.display_name, None));
        if resp.clicked() {
            app.call_view = false;
            super::calendar::close(app);
            let _ = app.cmd_tx.send(Cmd::SelectDm { conversation_id: conv.id.clone() });
        }
    }
}

/// "Você está…" → "você está…", for the middle of a sentence (web `lowerFirst`).
/// A new version is waiting (downloaded on Windows, to download elsewhere):
/// a green download key under "+" until the app restarts.
fn update_button(app: &mut DissonanceApp, ui: &mut Ui) {
    use crate::updater::Status;
    let tip = match app.updater.status() {
        Status::Ready { version, .. } => tf("tray.restartToUpdate", &[("version", &version)]),
        Status::Available(r) => tf("tray.updateAvailable", &[("version", &r.version)]),
        _ => return,
    };
    if item(ui, "update", Face::Update(icons::DOWNLOAD), false, Marks::default(), false).tip(tip).clicked() {
        app.updater.install();
    }
}

fn lower_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}
