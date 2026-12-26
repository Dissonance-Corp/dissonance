//! Top-level layout of the signed-in app, mirroring the web client:
//!
//! ```text
//! ┌──────┬─────────────┬──────────────────────────┬──────────┐
//! │ rail │ sidebar     │ header                   │ members  │
//! │ 72px │ (resizable) ├──────────────────────────┤ 240px    │
//! │      │             │ messages / call stage    │ (server  │
//! ├──────┴─────────────┤                          │  only)   │
//! │ voice + user card  │ composer                 │          │
//! └────────────────────┴──────────────────────────┴──────────┘
//! ```
//!
//! Settings replace the whole window while open.

use crate::widgets::Tip as _;
use crate::app::DissonanceApp;
use crate::theme;
use crate::views;
use dissonance_core::store::Selection;
use egui::{Context, Frame};

pub const RAIL_W: f32 = 72.0;

pub fn paint(app: &mut DissonanceApp, ctx: &Context) {
    if std::mem::take(&mut app.settings_open_on_start) {
        app.settings_open = true;
    }
    // Custom emoji images are fetched from this server.
    crate::emoji::set_server(&app.store.base_url().unwrap_or_default());
    // Over every page (an Area on the foreground layer), like the web's.
    views::live::show(app, ctx);
    views::detached::show(app, ctx);
    // Ctrl+R / F5 reload the open conversation (the web desktop app's
    // reload keys; it replaces the header's old reload button).
    let reload = ctx.input_mut(|i| {
        i.consume_key(egui::Modifiers::COMMAND, egui::Key::R) | i.consume_key(egui::Modifiers::NONE, egui::Key::F5)
    });
    if reload {
        let _ = app.cmd_tx.send(dissonance_core::Cmd::RefreshActive);
    }
    // Screenshots: `DISSONANCE_OVERLAY_HERE=1` draws the overlay's interactive mode in the
    // window, instead of over the desktop.
    if crate::shot::Shot::active() && std::env::var_os("DISSONANCE_OVERLAY_HERE").is_some() {
        crate::overlay_panel::show(ctx, &app.game_overlay.clone());
        return;
    }
    if app.settings_open {
        views::settings::page(app, ctx);
        views::avatar_crop::dialog(app, ctx);
        views::two_factor::dialog(app, ctx);
        views::dialogs::confirm_dialog(app, ctx);
        // The backup's card is in Settings › Sessions: its recovery key shows over it.
        views::backup::modals(app, ctx);
        return;
    }
    if app.admin_open {
        views::admin::page(app, ctx);
        views::two_factor::dialog(app, ctx);
        views::dialogs::confirm_dialog(app, ctx);
        return;
    }
    if app.server_settings.is_some() {
        views::server_settings::page(app, ctx);
        views::moderation::modal(app, ctx);
        // After the mod view: its "Edit" opens it on top.
        views::member_roles::dialog(app, ctx);
        views::edit_channel::dialog(app, ctx);
        views::timeout::dialog(app, ctx);
        // The Soundboard tab's "Add sound" opens it over the settings.
        views::soundboard::add_dialog(app, ctx);
        views::dialogs::confirm_dialog(app, ctx);
        views::profile::modal(app, ctx);
        views::armory::modal(app, ctx);
        return;
    }
    // Leaving the call closes its view.
    if app.store.voice_session().is_none() && !app.call_join_pending {
        app.call_view = false;
    }

    // Going to a chat or a server closes the calendar.
    views::calendar::follow_navigation(app);

    // Full screen (web: the stage `fixed inset-0`): no columns around it.
    let stage_full = app.call_view && app.stage_fullscreen;
    if !stage_full {
        nav_column(app, ctx);
    }

    let in_server_chat = matches!(app.store.selection(), Selection::Server(_))
        && !app.call_view
        && views::active_key(app).is_some();
    // Threads: the open one belongs to the channel on screen; elsewhere it closes.
    let thread = app.store.thread_panel();
    let thread_here = thread.clone().filter(|t| in_server_chat && views::active_key(app).as_deref() == Some(&format!("channel:{}", t.parent_channel_id)));
    if thread.is_some() && thread_here.is_none() {
        let _ = app.cmd_tx.send(dissonance_core::Cmd::CloseThread);
    }
    // Set again by the panel while it shows.
    app.thread_panel_rect = None;
    if let Some(t) = &thread_here {
        // It takes the member list's place, at any width.
        views::thread::panel(app, ctx, t);
    } else if in_server_chat && ctx.screen_rect().width() >= 1280.0 {
        // Web: the member list from the `xl` breakpoint (1280 px) up.
        if app.members_open {
            views::members::panel(app, ctx);
        }
    }

    // A group DM's people, on the right like a server's member list.
    if app.group_panel && !app.call_view {
        if let Some(conv) = views::group_dm::open_group(app) {
            views::group_dm::panel(app, ctx, &conv);
        }
    }

    // The theme editor docks on the right of the real app (everything changes live).
    views::themes::shot(app, ctx);
    views::themes::editor_panel(app, ctx);

    egui::CentralPanel::default()
        .frame(Frame::NONE.fill(theme::main_bg()))
        .show(ctx, |ui| {
            crate::pixel_art::stars(ui, ui.max_rect());
            crate::pixel_art::fortress(ui, ui.max_rect());
            crate::frost::slab(ui, ui.max_rect());
            crate::parchment::sheet(ui, ui.max_rect());
            crate::frost::gems(ctx, ui.max_rect());
            views::connection_banner(app, ui);
            if app.call_view {
                views::call::stage(app, ui);
            } else if app.calendar.is_open() {
                views::calendar::page(app, ui);
            } else if app.store.selection() == Selection::Home && views::active_key(app).is_none() {
                views::friends::page(app, ui);
            } else {
                views::chat::column(app, ui);
            }
        });

    views::chat::mention_clicks(app, ctx);
    views::call::key_dialog(app, ctx);
    views::themes::try_bar(app, ctx);
    views::profile::modal(app, ctx);
    views::armory::modal(app, ctx);
    views::dialogs::server_dialog(app, ctx);
    views::dialogs::invite_dialog(app, ctx);
    views::dialogs::quick_switcher(app, ctx);
    views::dialogs::new_dm_dialog(app, ctx);
    views::dialogs::confirm_dialog(app, ctx);
    views::wow_status::back_popup(app, ctx);
    views::chat::delete_dialog(app, ctx);
    views::remote::prompts(app, ctx);
    views::clip::clip_dialog(app, ctx);
    views::chat::reactions_dialog(app, ctx);
    views::chat::report_dialog(app, ctx);
    views::polls::create_dialog(app, ctx);
    views::profile_file::dialog(app, ctx);
    views::calendar::create_dialog(app, ctx);
    views::polls::details_dialog(app, ctx);
    views::soundboard::add_dialog(app, ctx);
    views::soundboard::key_dialog(app, ctx);
    views::member_roles::dialog(app, ctx);
    views::edit_channel::dialog(app, ctx);
    views::timeout::dialog(app, ctx);
    views::thread::naming_dialog(app, ctx);
    views::share_picker::dialog(app, ctx);
    views::chat::reaction_picker(app, ctx);
    views::call::live_card(app, ctx);
    // A friend calling (over everything), and my own calls' follow-up.
    views::dm_call::overlay(app, ctx);
    // Last: above the chat and any other dialog.
    views::safety::modal(app, ctx);
    views::backup::modals(app, ctx);
    views::video_player::modal(app, ctx);
    views::image_viewer::modal(app, ctx);
    // What changed, after an update. (Not with the tour: that one shows the app as it is.)
    views::whats_new::maybe_open(app);
    views::whats_new::dialog(app, ctx);
    if crate::shot::Shot::active() && !app.alarms.is_open() && std::env::var("DISSONANCE_SCREEN").is_ok_and(|s| s.starts_with("alarms")) {
        views::alarms::open(app);
    }
    views::alarms::dialog(app, ctx);
    // The tour, over everything: after the panels, whose parts it lights up, said where they are.
    views::tour::maybe_start(app);
    views::tour::show(app, ctx);
}

/// Rail + sidebar, with the voice/user card spanning both at the bottom.
fn nav_column(app: &mut DissonanceApp, ctx: &Context) {
    // The channel column as the web's (`SIDEBAR_*_WIDTH`): 288 px, 200–480.
    // egui keeps the width across launches (window.ron); a double click on
    // the edge puts it back to the default (web `SidebarResizeHandle`).
    let nav_id = egui::Id::new("nav");
    let edge = ctx.read_response(nav_id.with("__resize"));
    let edge_hot = edge.as_ref().is_some_and(|r| r.hovered() || r.dragged());
    if edge.as_ref().is_some_and(|r| r.hovered()) && ctx.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary)) {
        if let Some(mut state) = egui::containers::panel::PanelState::load(ctx, nav_id) {
            state.rect.set_width(RAIL_W + 288.0);
            ctx.data_mut(|d| d.insert_persisted(nav_id, state));
        }
    }
    if let Some(r) = edge.filter(|r| r.hovered()) {
        r.tip(crate::i18n::t("resize.title"));
    }
    // egui fits the panel to the window every frame: minimized (0 wide) it
    // would forget the width that was set. Kept and put back after.
    let kept = (!crate::window_size::usable(ctx)).then(|| egui::containers::panel::PanelState::load(ctx, nav_id)).flatten();
    let nav = egui::SidePanel::left("nav")
        .resizable(true)
        .default_width(RAIL_W + 288.0)
        .width_range((RAIL_W + 200.0)..=(RAIL_W + 480.0))
        .show_separator_line(false)
        // The theme's sidebar color (the columns' background unless it has its own).
        .frame(Frame::NONE.fill(theme::pal().el_sidebar))
        .show(ctx, |ui| {
            let full = ui.max_rect();
            // Both columns keep going down behind the card.
            let rail_rect = egui::Rect::from_min_max(full.min, egui::pos2(full.left() + RAIL_W, full.bottom()));
            ui.painter().rect_filled(rail_rect, crate::theme::cr(0), theme::rail());
            // Pixel art: stars and the night landscape under the channel list.
            let column = egui::Rect::from_min_max(egui::pos2(rail_rect.right(), full.top()), full.max);
            crate::pixel_art::stars(ui, column);
            crate::pixel_art::landscape(ui, column);
            crate::pixel_art::banner(ui, column);
            crate::frost::stone(ui, rail_rect, 0.55);
            crate::frost::stone(ui, column, 0.35);
            crate::parchment::leather(ui, rail_rect);
            crate::parchment::vellum(ui, column, 0.0);
            let line = egui::Stroke::new(1.0_f32, theme::line());
            ui.painter().vline(rail_rect.right() - 0.5, full.y_range(), line);
            ui.painter().vline(full.right() - 0.5, full.y_range(), line);

            let card = egui::TopBottomPanel::bottom("user_card")
                .show_separator_line(false)
                .frame(Frame::NONE.inner_margin(8))
                .show_inside(ui, |ui| views::user_panel::card(app, ui));
            // Frost: the card in an iron frame.
            crate::frost::frame(ui, card.response.rect.shrink(6.0), 10.0);
            // Parchment: the card in a gold frame.
            crate::parchment::frame(ui, card.response.rect.shrink(4.0), 12.0);

            egui::SidePanel::left("rail")
                .exact_width(RAIL_W)
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::NONE)
                .show_inside(ui, |ui| views::rail::rail(app, ui));

            egui::CentralPanel::default()
                .frame(Frame::NONE)
                .show_inside(ui, |ui| views::sidebar::sidebar(app, ui));
        });
    if let Some(state) = kept {
        ctx.data_mut(|d| d.insert_persisted(nav_id, state));
    }
    // Web: a 2 px accent line on the edge while hovered or dragged.
    if edge_hot {
        let r = nav.response.rect;
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, nav_id.with("edge")));
        painter.vline(r.right() - 1.0, r.y_range(), egui::Stroke::new(2.0_f32, theme::accent()));
    }
}
