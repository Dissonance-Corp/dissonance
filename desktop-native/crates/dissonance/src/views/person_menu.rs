//! Right-click menu on a person, wherever one shows (the web's
//! `PersonContextMenu.tsx`): my volume for them and "Mute for me" while we
//! share a call; profile, message, friend request; a "Moderation" submenu
//! for whoever moderates the server; copy the ID. Items the viewer can't
//! use don't appear at all.

use crate::widgets::Tip as _;
use crate::app::{Confirm, DissonanceApp, ToastKind};
use crate::widgets;
use crate::{icons, theme};
use crate::i18n::t;
use dissonance_core::models::permissions as perm;
use dissonance_core::Cmd;
use egui::Ui;

/// The menu's body (put it inside `resp.context_menu`). `server_hint` is
/// the server the person is shown in; without one, the server is derived
/// from the voice channel they are in (a call tile, a voice seat).
pub fn show(app: &mut DissonanceApp, ui: &mut Ui, user_id: &str, display_name: &str, server_hint: Option<&str>) {
    ui.set_min_width(208.0);
    let is_self = app.store.me().is_some_and(|m| m.id == user_id);
    let my_channel = app.store.voice_session().filter(|s| !s.connecting).map(|s| s.channel_id);
    let their_channel = app.store.presence_entry(user_id).and_then(|p| p.voice_channel_id);

    // -- my volume for them, while we hear each other -------------------------
    if !is_self && my_channel.is_some() && my_channel == their_channel {
        volume_section(app, ui, user_id);
        // Their live's sound has its own volume.
        if is_live(app, user_id) {
            ui.add_space(6.0);
            stream_volume_section(app, ui, user_id);
        }
        widgets::menu_separator(ui);
    }

    // -- profile / message / friend -------------------------------------------
    if ui.add(widgets::MenuItem::new(t("person.viewProfile")).icon(icons::USER)).clicked() {
        app.open_profile(user_id);
        ui.close_menu();
    }
    if !is_self {
        if ui.add(widgets::MenuItem::new(t("person.message")).icon(icons::MESSAGE_SQUARE)).clicked() {
            let _ = app.cmd_tx.send(Cmd::OpenDm { user_id: user_id.to_string() });
            ui.close_menu();
        }
        let friend = app.store.friends().iter().any(|f| f.id == user_id);
        if !friend && ui.add(widgets::MenuItem::new(t("person.addFriend")).icon(icons::USER_PLUS)).clicked() {
            let _ = app.cmd_tx.send(Cmd::SendFriendRequest { target: user_id.to_string() });
            ui.close_menu();
        }
    }
    let block_item = (!is_self).then(|| app.store.is_blocked(user_id));

    // -- moderation ------------------------------------------------------------
    let server_id = server_hint.map(str::to_string).or_else(|| {
        // No server given (a call tile, a seat): the server owning their room.
        let channel = their_channel.as_ref()?;
        app.store
            .servers()
            .into_iter()
            .map(|s| s.id)
            .find(|id| app.store.server_detail(id).is_some_and(|d| d.channels.iter().any(|c| &c.id == channel)))
    });
    // Web order: profile group, a line, then moderation and Copy ID.
    widgets::menu_separator(ui);
    if let Some(server_id) = server_id.filter(|_| !is_self) {
        moderation_submenu(app, ui, user_id, display_name, &server_id, their_channel.as_deref());
    }
    // Block (asks first) / Unblock, before Copy ID (web order).
    match block_item {
        Some(true) => {
            if ui.add(widgets::MenuItem::new(t("block.undo")).icon(icons::BAN)).clicked() {
                let _ = app.cmd_tx.send(Cmd::SetBlocked { user_id: user_id.to_string(), name: display_name.to_string(), blocked: false });
                ui.close_menu();
            }
        }
        Some(false) => {
            if ui.add(widgets::MenuItem::new(t("block.action")).icon(icons::BAN).danger()).clicked() {
                app.confirm = Some(crate::app::Confirm::BlockUser(user_id.to_string(), display_name.to_string()));
                ui.close_menu();
            }
        }
        None => {}
    }
    if ui.add(widgets::MenuItem::new(t("person.copyId")).icon(icons::COPY)).clicked() {
        ui.ctx().copy_text(user_id.to_string());
        app.toast(ToastKind::Success, t("moderation.idCopied"));
        ui.close_menu();
    }
}

/// The volume pill (live while dragging, saved on release) and the
/// "Mute for me" toggle, like the web's slider + "Silenciar para mim".
fn volume_section(app: &mut DissonanceApp, ui: &mut Ui, user_id: &str) {
    let silenced = app.store.audio_config().user_volumes.get(user_id).is_some_and(|v| *v < 0.005);
    user_volume_pill(app, ui, user_id, 220.0);
    let (icon, label) = if silenced { (icons::MIC, t("person.listenAgain")) } else { (icons::MIC_OFF, t("person.muteForMe")) };
    if ui.add(widgets::MenuItem::new(label).icon(icon)).clicked() {
        let mut cfg = app.store.audio_config();
        if silenced {
            let back = app.silenced_volumes.remove(user_id).unwrap_or(1.0);
            if (back - 1.0).abs() < 0.005 {
                cfg.user_volumes.remove(user_id);
            } else {
                cfg.user_volumes.insert(user_id.to_string(), back);
            }
        } else {
            let old = cfg.user_volumes.get(user_id).copied().unwrap_or(1.0);
            app.silenced_volumes.insert(user_id.to_string(), old.max(0.05));
            cfg.user_volumes.insert(user_id.to_string(), 0.0);
        }
        app.store.set_audio_config(cfg.clone());
        let _ = app.cmd_tx.send(Cmd::SetAudioConfig { config: cfg });
        ui.close_menu();
    }
}

/// `user_id`'s voice volume for me (0–200 %), `width` wide; saved when
/// let go.
pub fn user_volume_pill(app: &mut DissonanceApp, ui: &mut Ui, user_id: &str, width: f32) -> egui::Response {
    let mut cfg = app.store.audio_config();
    let mut pct = cfg.user_volumes.get(user_id).copied().unwrap_or(1.0) * 100.0;
    let resp = widgets::volume_pill_with(ui, ("person_volume", user_id), &mut pct, 200.0, width, widgets::PillIcon::Voice);
    if resp.changed() {
        let v = pct / 100.0;
        if (v - 1.0).abs() < 0.005 {
            cfg.user_volumes.remove(user_id);
        } else {
            cfg.user_volumes.insert(user_id.to_string(), v);
        }
        app.store.set_audio_config(cfg.clone());
        if !resp.dragged() {
            let _ = app.cmd_tx.send(Cmd::SetAudioConfig { config: cfg.clone() });
        }
    }
    if resp.drag_stopped() {
        let _ = app.cmd_tx.send(Cmd::SetAudioConfig { config: cfg });
    }
    resp
}

/// Whether `user_id` shares a screen in my call (not me).
pub fn is_live(app: &DissonanceApp, user_id: &str) -> bool {
    let me = app.store.me().map(|m| m.id);
    me.as_deref() != Some(user_id) && app.store.voice_members().iter().any(|s| s.user_id == user_id && s.screen_share)
}

/// Right-click on a live (a screen tile, the floating live, its own
/// window): the person's menu, which starts with the live's sound.
pub fn live_menu(app: &mut DissonanceApp, ui: &mut Ui, user_id: &str, display_name: &str) {
    show(app, ui, user_id, display_name, None);
}

/// The live's sound for me, 0–100 % (the web's "Som da transmissão").
pub fn stream_volume(app: &DissonanceApp, user_id: &str) -> f32 {
    app.store.audio_config().stream_volumes.get(user_id).copied().unwrap_or(1.0) * 100.0
}

/// Applies a live's volume at once; `save` also writes the config (on
/// release, not on every step of a drag).
pub fn set_stream_volume(app: &mut DissonanceApp, user_id: &str, pct: f32, save: bool) {
    let mut cfg = app.store.audio_config();
    let v = (pct / 100.0).clamp(0.0, 1.0);
    if (v - 1.0).abs() < 0.005 {
        cfg.stream_volumes.remove(user_id);
    } else {
        cfg.stream_volumes.insert(user_id.to_string(), v);
    }
    app.store.set_audio_config(cfg.clone());
    if save {
        let _ = app.cmd_tx.send(Cmd::SetAudioConfig { config: cfg });
    }
}

/// The volume pill for a live's sound (live while dragging, saved on
/// release); its speaker mutes and restores.
pub fn stream_volume_pill(app: &mut DissonanceApp, ui: &mut Ui, user_id: &str, width: f32) -> egui::Response {
    let mut pct = stream_volume(app, user_id);
    let resp = widgets::volume_pill_with(ui, ("stream_volume", user_id), &mut pct, 100.0, width, widgets::PillIcon::Stream)
        .tip(t("call.streamVolumeTitle"));
    if resp.changed() {
        set_stream_volume(app, user_id, pct, !resp.dragged());
    }
    if resp.drag_stopped() {
        set_stream_volume(app, user_id, pct, true);
    }
    resp
}

/// "Stream sound", its volume pill and "Mute the stream" / "Hear it again".
fn stream_volume_section(app: &mut DissonanceApp, ui: &mut Ui, user_id: &str) {
    ui.label(theme::faint(t("call.streamSound")));
    stream_volume_pill(app, ui, user_id, 220.0);
    let silenced = stream_volume(app, user_id) < 0.5;
    let (icon, label) = if silenced { (icons::MONITOR_PLAY, t("call.unmuteLive")) } else { (icons::MONITOR_OFF, t("call.muteLive")) };
    if ui.add(widgets::MenuItem::new(label).icon(icon)).clicked() {
        let key = format!("live:{user_id}");
        if silenced {
            let back = app.silenced_volumes.remove(&key).unwrap_or(1.0);
            set_stream_volume(app, user_id, back * 100.0, true);
        } else {
            let old = stream_volume(app, user_id) / 100.0;
            app.silenced_volumes.insert(key, old.max(0.05));
            set_stream_volume(app, user_id, 0.0, true);
        }
        ui.close_menu();
    }
}

/// "Moderation ›" with only what the viewer may actually do; nothing for
/// the owner of the server (nobody moderates the owner).
fn moderation_submenu(app: &mut DissonanceApp, ui: &mut Ui, user_id: &str, display_name: &str, server_id: &str, their_channel: Option<&str>) {
    use super::role_access as access;
    let Some(detail) = app.store.server_detail(server_id) else { return };
    let me = app.store.me().map(|m| m.id).unwrap_or_default();
    if user_id.eq_ignore_ascii_case(&me) || detail.members.iter().all(|m| m.user_id != user_id) {
        return;
    }
    // Web `PersonContextMenu`: what I may see; what the role order forbids
    // shows greyed out with the reason.
    let my = app.store.my_permissions(server_id);
    let owner = access::i_own(app, &detail);
    let can = |bit: i64| owner || perm::has(my, bit);
    let show_removal = owner || super::moderation::can_moderate(my);
    let show_voice = can(perm::MUTE_MEMBERS) || can(perm::MOVE_MEMBERS);
    let show_mute = show_voice && can(perm::MUTE_MEMBERS);
    let in_this_server_call = their_channel
        .is_some_and(|ch| detail.channels.iter().any(|c| c.id == ch && c.channel_type == "voice"));
    let show_disconnect = show_voice && can(perm::MOVE_MEMBERS) && in_this_server_call;
    // "Roles" only when the server would accept at least one change for them.
    let manage_roles = access::can_change_roles_of(app, &detail, user_id);
    if !(show_removal || manage_roles || show_mute || show_disconnect) {
        return;
    }
    let removal_block = show_removal.then(|| access::removal_block(app, &detail, user_id)).flatten();
    let mute_block = show_mute.then(|| access::voice_block(app, &detail, user_id, perm::MUTE_MEMBERS)).flatten();
    let move_block = show_disconnect.then(|| access::voice_block(app, &detail, user_id, perm::MOVE_MEMBERS)).flatten();
    // "Move to ›": the server's other voice rooms, in list order.
    let mut other_rooms: Vec<(String, String, i64)> = if show_disconnect {
        detail
            .channels
            .iter()
            .filter(|c| c.channel_type == "voice" && !their_channel.is_some_and(|ch| ch.eq_ignore_ascii_case(&c.id)))
            .map(|c| (c.id.clone(), c.name.clone(), c.position))
            .collect()
    } else {
        Vec::new()
    };
    other_rooms.sort_by_key(|r| r.2);
    let voice_muted = detail.members.iter().find(|m| m.user_id == user_id).and_then(|m| m.voice_muted) == Some(true);
    let (sid, uid, name) = (server_id.to_string(), user_id.to_string(), display_name.to_string());
    // A greyed-out row tells why on hover.
    let row = |ui: &mut Ui, item: widgets::MenuItem, block: Option<&str>| -> bool {
        match block {
            Some(why) => {
                ui.add_enabled(false, item).tip_disabled(why);
                false
            }
            None => ui.add(item).clicked(),
        }
    };
    widgets::submenu(ui, icons::SHIELD, t("person.moderation"), |ui| {
        ui.set_min_width(208.0);
        if manage_roles && ui.add(widgets::MenuItem::new(t("serverSettings.tabs.roles")).icon(icons::TAG)).clicked() {
            super::member_roles::open(app, &sid, &uid);
            ui.close_menu();
        }
        if show_removal && ui.add(widgets::MenuItem::new(t("moderation.title")).icon(icons::SCAN_EYE)).clicked() {
            super::moderation::open(app, &sid, &uid);
            ui.close_menu();
        }
        if show_mute || show_disconnect {
            if manage_roles || show_removal {
                widgets::menu_separator(ui);
            }
            if show_mute {
                let (icon, label) = if voice_muted { (icons::MIC, t("person.unmuteAll")) } else { (icons::MIC_OFF, t("person.muteAll")) };
                if row(ui, widgets::MenuItem::new(label).icon(icon), mute_block) {
                    let _ = app.cmd_tx.send(Cmd::SetMemberVoiceMute {
                        server_id: sid.clone(),
                        user_id: uid.clone(),
                        name: name.clone(),
                        muted: !voice_muted,
                    });
                    ui.close_menu();
                }
            }
            if show_disconnect && row(ui, widgets::MenuItem::new(t("person.disconnect")).icon(icons::PHONE_OFF), move_block) {
                let _ = app.cmd_tx.send(Cmd::DisconnectMemberVoice { server_id: sid.clone(), user_id: uid.clone(), name: name.clone() });
                ui.close_menu();
            }
            if show_disconnect && !other_rooms.is_empty() {
                let moved = ui.add_enabled_ui(move_block.is_none(), |ui| {
                    widgets::submenu(ui, icons::ARROW_RIGHT_LEFT, t("person.moveTo"), |ui| {
                        ui.set_min_width(176.0);
                        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            for (id, room, _) in &other_rooms {
                                if ui.add(widgets::MenuItem::new(room.as_str()).icon(icons::AUDIO_LINES)).clicked() {
                                    let _ = app.cmd_tx.send(Cmd::MoveMemberVoice {
                                        server_id: sid.clone(),
                                        user_id: uid.clone(),
                                        name: name.clone(),
                                        channel_id: id.clone(),
                                        channel_name: room.clone(),
                                    });
                                    ui.close_menu();
                                }
                            }
                        });
                    })
                });
                if let Some(why) = move_block {
                    moved.response.tip_disabled(why);
                }
            }
        }
        if show_removal {
            widgets::menu_separator(ui);
            // Timeout: same rank rules as kicking; "change" while one runs.
            let timed_out = super::timeout::running(app, &sid, &uid).is_some();
            let label = t(if timed_out { "moderation.timeout.manage" } else { "moderation.timeout.menu" });
            if row(ui, widgets::MenuItem::new(label).icon(icons::CLOCK).danger(), removal_block) {
                super::timeout::open(app, &sid, &uid, &name);
                ui.close_menu();
            }
            if row(ui, widgets::MenuItem::new(t("moderation.kickAction")).icon(icons::LOG_OUT).danger(), removal_block) {
                app.confirm = Some(Confirm::KickMember(sid.clone(), uid.clone(), name.clone()));
                ui.close_menu();
            }
            if row(ui, widgets::MenuItem::new(t("moderation.banAction")).icon(icons::BAN).danger(), removal_block) {
                app.confirm = Some(Confirm::BanMember(sid.clone(), uid.clone(), name.clone()));
                ui.close_menu();
            }
        }
    });
}
