//! App entry: single-instance, deep-link startup, config, the core session
//! and the egui (eframe) UI.

// Release builds are a GUI program on Windows: no console window opens
// next to the app. Debug builds keep it for the logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod autostart;
mod pixel_art;
mod frost;
mod game_overlay;
mod parchment;
mod background;
mod badge;
mod hub;
mod i18n;
mod tray;
mod updater;
mod avatar_color;
mod build_info;
mod emoji;
mod emoji_text;
mod federation;
mod icons;
mod image_loader;
mod image_budget;
mod perf;
mod start;
mod startup_update;
mod notify;
mod overlay_arrivals;
mod overlay_card;
mod overlay_chat;
mod overlay_panel;
mod overlay_toasts;
mod overlay;
#[cfg(target_os = "macos")]
mod overlay_mac;
mod shot;
mod sound_wheel;
mod theme;
mod ui;
mod views;
mod widgets;
mod titlebar;
mod window_size;

use dissonance_core::{Cmd, Store};

fn main() {
    tracing_subscriber_init();
    tracing::info!("dissonance starting");
    // Preload emoji database and assets in background so opening chat never freezes.
    std::thread::Builder::new()
        .name("emoji-preload".into())
        .spawn(crate::emoji::preload)
        .ok();
    // The core's toasts and errors come out in the UI's language.
    i18n::install_core_translator();

    let url_args: Vec<String> = std::env::args()
        .filter(|a| a.starts_with("dissonance://"))
        .collect();

    // Single instance: forward browser-launched deep links and exit.
    // The guard inside `instance` holds the lock until main returns.
    // Screenshot runs (see shot.rs) skip it so they can run beside the app.
    let instance = if shot::Shot::active() {
        Ok(None)
    } else {
        dissonance_core::single::acquire().map(Some)
    };
    if let Err(err) = instance {
        // The running instance gets the deep link, or is asked to show
        // itself (it may be hidden in the tray).
        let url = url_args.first().cloned().unwrap_or_else(|| dissonance_core::single::OPEN_URL.to_string());
        if tokio_forward(&url) {
            eprintln!("handed off to the running instance.");
        } else {
            eprintln!("Dissonance is already running ({err}).");
        }
        return;
    }

    // Our identity to the OS (taskbar, notifications) before any window.
    notify::prepare();

    let (evt_tx, evt_rx) = std::sync::mpsc::channel::<dissonance_core::CoreEvent>();
    let cfg = dissonance_core::config::Config::load();
    // First run: write the defaults out. Never rewrite an existing file
    // here, or a `DISSONANCE_URL` override would replace the saved server.
    if dissonance_core::config::config_path().is_ok_and(|p| !p.exists()) {
        let _ = cfg.save();
    }

    let store = std::sync::Arc::new(Store::new(evt_tx, cfg.show_game_activity, cfg.notifications));
    // Screenshot runs close themselves when done: never to the tray.
    let hub = hub::Hub::new(cfg.close_to_tray && !shot::Shot::active());
    // "Is the person looking" from the system, not from the last frame.
    store.set_focus_probe({
        let hub = hub.clone();
        move || hub.in_front()
    });
    // OS notifications and the badge come from this thread, not from frames.
    // The overlay over games: who is in the call, notices, the sound wheel (Windows).
    let game_overlay = game_overlay::Host::start(cfg.overlay, cfg.sound_wheel.clone(), cfg.overlay_rules.clone());
    let evt_rx = background::spawn(evt_rx, store.clone(), hub.clone(), game_overlay.clone());
    // The alarm clock: rings also from the tray.
    {
        let (tell, ring, hush) = (store.clone(), store.clone(), store.clone());
        views::alarms::set_clock(dissonance_core::alarms::Alarms::start(
            move |event| tell.emit(dissonance_core::CoreEvent::Alarm(event)),
            // Screenshot runs make no noise.
            move || match () {
                _ if shot::Shot::active() => std::time::Duration::from_secs(2),
                _ => ring.play_alarm(),
            },
            move || hush.hush_alarm(),
        ));
    }
    // Off the UI thread: it can take a moment on a slow disk.
    std::thread::spawn(dissonance_core::config::remove_old_speech_models);
    // A drawing coming in shows at once, not with the next frame of the live.
    {
        let hub = hub.clone();
        store.set_ink_waker(move || hub.repaint());
    }
    // Viewers' drawings on your real screen while you share (Windows).
    overlay::spawn(store.clone());
    store.set_base_url(cfg.server_url.clone());
    store.set_voice_quality(cfg.voice_quality);
    store.set_audio_config(cfg.audio.clone());
    store.set_live_settings(cfg.live);
    store.set_e2ee_channels(cfg.e2ee_channels.clone());

    // Core session on its own tokio runtime.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    // Windows, like Discord: look for an update before the app's window, and install it
    // (the installer starts the new version once this process is gone).
    if !shot::Shot::active() || std::env::var_os("DISSONANCE_SPLASH_DEMO").is_some() {
        if startup_update::wanted() && startup_update::run(cfg.server_url.clone(), runtime.handle().clone()) == startup_update::Outcome::Quit {
            tracing::info!("quitting for the update installer");
            return;
        }
        if std::env::var_os("DISSONANCE_SPLASH_DEMO").is_some() {
            return;
        }
    }

    let core = dissonance_core::spawn(store.clone(), runtime.handle().clone());
    tracing::info!("core session spawned");
    let updater = updater::Updater::new(runtime.handle().clone(), hub.clone(), store.clone());
    if !shot::Shot::active() {
        updater.start();
    } else if let Ok(version) = std::env::var("DISSONANCE_UPDATE") {
        updater.pretend(&version);
    }

    // Saved session token → silent re-login.
    // Screenshot runs never read the real session; they can be handed a
    // token explicitly to capture signed-in screens.
    let saved = if shot::Shot::active() {
        std::env::var("DISSONANCE_SCREENSHOT_TOKEN").ok()
    } else {
        dissonance_core::secrets::load_token().ok().flatten()
    };
    if let Some(token) = saved {
        tracing::info!("saved token found; requesting silent re-login");
        let _ = core.cmd_tx.send(Cmd::Authenticate { base_url: cfg.server_url.clone(), token });
    }

    let options = eframe::NativeOptions {
        // Size and position come back next run (one file per profile).
        persist_window: !shot::Shot::active(),
        persistence_path: dissonance_core::config::data_dir().ok().map(|d| d.join("window.ron")),
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 600.0])
            .with_title("Dissonance")
            // Windows: our own bar (titlebar.rs) instead of the system one.
            .with_decorations(!titlebar::enabled())
            .with_app_id("dissonance")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon-256.png"))
                    .expect("bundled icon"),
            )
            // X11: every window of the app shares the main window's visual, and the
            // overlay over games needs one with alpha to be see-through. So the main
            // window asks for it; it stays solid, painted edge to edge.
            .with_transparent(game_overlay::wants_alpha_visual()),
        ..Default::default()
    };
    tracing::info!("starting eframe");

    let app_store = store.clone();
    let app_base_url = cfg.server_url.clone();
    let app_language = cfg.appearance.language.clone();
    let app_hub = hub.clone();
    let app_updater = updater.clone();
    // Guest sessions on other instances start their cores on the same runtime.
    let app_rt = runtime.handle().clone();

    eframe::run_native(
        "Dissonance",
        options,
        Box::new(move |cc| {
            // The saved language (or the system's), and the fonts its script needs.
            let language = i18n::resolve(app_language.as_deref());
            i18n::set_language(language);
            theme::install_fonts(&cc.egui_ctx, language);
            // Fetching over HTTP (egui_extras); decoding off the UI thread (ours).
            egui_extras::install_image_loaders(&cc.egui_ctx);
            cc.egui_ctx.add_image_loader(std::sync::Arc::new(image_loader::BackgroundImageLoader::default()));
            cc.egui_ctx.add_texture_loader(std::sync::Arc::new(image_loader::AnimationTextures::default()));
            // A texture made, egui drops the decoded copy and the download (the GPU has the picture).
            cc.egui_ctx.options_mut(|o| o.reduce_texture_memory = true);
            cc.egui_ctx.tessellation_options_mut(|opt| {
                opt.debug_paint_clip_rects = false;
                opt.debug_paint_text_rects = false;
            });
            app_hub.attach(&cc.egui_ctx);
            notify::attach(&app_hub);
            let mut app = app::DissonanceApp::new(app_store.clone(), core.cmd_tx, evt_rx, app_base_url, app_hub.clone(), app_updater.clone(), game_overlay);
            app.federation.rt = Some(app_rt);
            app.window_guard = window_size::WindowGuard::new(cc.storage);
            if !shot::Shot::active() {
                autostart::requote();
                match tray::create(app_hub, app_store, app_updater) {
                    Ok(t) => app.tray = Some(t),
                    Err(e) => tracing::warn!("no tray: {e}"),
                }
            }
            app.init_servers();
            theme::apply(&cc.egui_ctx, &app.theme_lib, &app.appearance);
            Ok::<Box<dyn eframe::App>, Box<dyn std::error::Error + Send + Sync>>(Box::new(app))
        }),
    )
    .expect("eframe failed");
    // Quit for good with an update downloaded: it installs now, and the next start is the new
    // version (no update screen to wait for).
    updater.apply_on_exit();
}

fn tokio_forward(url: &str) -> bool {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    rt.block_on(dissonance_core::single::forward_deep_link(url))
        // A delivery failure here is marginal (rare race); a fresh instance
        // will also register as the listener below.
        .unwrap_or(true)
}

fn tracing_subscriber_init() {
    use tracing_subscriber::prelude::*;
    use tracing_subscriber::{fmt, EnvFilter};
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,dissonance_core=debug"));
    let stderr = fmt::layer().with_writer(std::io::stderr).with_ansi(true);
    // Plain-text file for "Report a problem" (rotated at 5 MB).
    let file = dissonance_core::diagnostics::open_log_file().map(|f| {
        fmt::layer().with_writer(std::sync::Mutex::new(f)).with_ansi(false)
    });
    tracing_subscriber::registry().with(filter).with(stderr).with(file).init();
}
