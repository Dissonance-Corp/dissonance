//! The tray icon and its menu (what the Electron app's tray offers): open,
//! mute notifications, close to tray, start with system, quit. Clicks are
//! handled on the toolkit's own callback, so they work while the window is
//! hidden and never paints.

#[cfg(any(windows, target_os = "macos"))]
pub use native::{create, Tray};

#[cfg(not(any(windows, target_os = "macos")))]
pub struct Tray;

#[cfg(not(any(windows, target_os = "macos")))]
impl Tray {
    pub fn sync(&mut self, _hub: &crate::hub::Hub, _store: &dissonance_core::store::Store, _updater: &crate::updater::Updater) {}
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn create(
    _hub: std::sync::Arc<crate::hub::Hub>,
    _store: std::sync::Arc<dissonance_core::store::Store>,
    _updater: std::sync::Arc<crate::updater::Updater>,
) -> anyhow::Result<Tray> {
    anyhow::bail!("no tray on this system yet")
}

#[cfg(any(windows, target_os = "macos"))]
mod native {
    use crate::hub::Hub;
    use crate::i18n::{t, tf};
    use crate::updater::{Status, Updater};
    use dissonance_core::store::Store;
    use muda::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
    use std::sync::Arc;
    use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    pub struct Tray {
        icon: TrayIcon,
        /// The hover text last set: "Dissonance", plus the voice state or unread count.
        tooltip: String,
        mute: CheckMenuItem,
        close_to_tray: Option<CheckMenuItem>,
        autostart: CheckMenuItem,
        update: MenuItem,
        update_text: String,
        open: MenuItem,
        quit: MenuItem,
        /// The language the labels are in, to relabel after a switch.
        language: &'static str,
    }

    impl Tray {
        /// Keeps the check marks in step with the settings (cheap: only
        /// touches the menu on a change).
        pub fn sync(&mut self, hub: &Hub, store: &Store, updater: &Updater) {
            if crate::i18n::current() != self.language {
                self.language = crate::i18n::current();
                self.open.set_text(t("tray.open"));
                self.mute.set_text(t("tray.mute"));
                if let Some(item) = &self.close_to_tray {
                    item.set_text(t("tray.closeToTray"));
                }
                self.autostart.set_text(t("tray.autostart"));
                self.quit.set_text(t("tray.quit"));
                self.update_text.clear(); // relabelled just below
            }
            let (text, enabled) = match updater.status() {
                Status::Checking => (t("tray.checking").to_string(), false),
                Status::Downloading { version, percent } => (tf("tray.downloading", &[("version", &version.to_string()), ("percent", &percent.to_string())]), false),
                Status::Ready { version, .. } => (tf("tray.restartToUpdate", &[("version", &version.to_string())]), true),
                Status::Available(r) => (tf("tray.updateAvailable", &[("version", &r.version.to_string())]), true),
                Status::Idle | Status::UpToDate | Status::Failed(_) => (t("tray.checkUpdates").to_string(), true),
            };
            if text != self.update_text {
                self.update.set_text(&text);
                self.update.set_enabled(enabled);
                self.update_text = text;
            }
            let mute = !store.notifications_enabled();
            if self.mute.is_checked() != mute {
                self.mute.set_checked(mute);
            }
            if let Some(item) = &self.close_to_tray {
                if item.is_checked() != hub.close_to_tray() {
                    item.set_checked(hub.close_to_tray());
                }
            }
            let on = crate::autostart::is_enabled();
            if self.autostart.is_checked() != on {
                self.autostart.set_checked(on);
            }
            // Same words as the taskbar badge, so the call's state shows on hover too.
            let state = crate::badge::describe(crate::badge::state(store));
            let tooltip = if state.is_empty() { "Dissonance".to_string() } else { format!("Dissonance · {state}") };
            if tooltip != self.tooltip {
                if let Err(e) = self.icon.set_tooltip(Some(&tooltip)) {
                    tracing::debug!("tray tooltip: {e}");
                }
                self.tooltip = tooltip;
            }
        }
    }

    struct Ids {
        open: MenuId,
        mute: MenuId,
        close_to_tray: Option<MenuId>,
        autostart: MenuId,
        update: MenuId,
        quit: MenuId,
    }

    /// Must run on the main thread, once the event loop exists.
    pub fn create(hub: Arc<Hub>, store: Arc<Store>, updater: Arc<Updater>) -> anyhow::Result<Tray> {
        let menu = Menu::new();
        let open = MenuItem::new(t("tray.open"), true, None);
        let mute = CheckMenuItem::new(t("tray.mute"), true, !store.notifications_enabled(), None);
        let close_to_tray = cfg!(windows).then(|| CheckMenuItem::new(t("tray.closeToTray"), true, hub.close_to_tray(), None));
        let autostart = CheckMenuItem::new(t("tray.autostart"), crate::autostart::supported(), crate::autostart::is_enabled(), None);
        let update = MenuItem::new(t("tray.checkUpdates"), crate::build_info::CHANNEL != "dev", None);
        let version = MenuItem::new(format!("Dissonance {}", crate::build_info::VERSION), false, None);
        let quit = MenuItem::new(t("tray.quit"), true, None);
        let sep_top = PredefinedMenuItem::separator();
        let mut items: Vec<&dyn IsMenuItem> = vec![&open, &sep_top, &mute];
        if let Some(item) = &close_to_tray {
            items.push(item);
        }
        let sep = PredefinedMenuItem::separator();
        items.extend([&autostart as &dyn IsMenuItem, &sep, &update, &version, &quit]);
        menu.append_items(&items)?;

        let ids = Ids {
            open: open.id().clone(),
            mute: mute.id().clone(),
            close_to_tray: close_to_tray.as_ref().map(|i| i.id().clone()),
            autostart: autostart.id().clone(),
            update: update.id().clone(),
            quit: quit.id().clone(),
        };
        {
            let (hub, store, updater) = (hub.clone(), store.clone(), updater.clone());
            MenuEvent::set_event_handler(Some(move |ev: MenuEvent| {
                let id = ev.id();
                if *id == ids.open {
                    hub.show_window();
                } else if *id == ids.mute {
                    let on = !store.notifications_enabled();
                    store.set_notifications_enabled(on);
                    dissonance_core::config::update(|c| c.notifications = on);
                } else if ids.close_to_tray.as_ref() == Some(id) {
                    let on = !hub.close_to_tray();
                    hub.set_close_to_tray(on);
                    dissonance_core::config::update(|c| c.close_to_tray = on);
                } else if *id == ids.autostart {
                    let on = !crate::autostart::is_enabled();
                    if let Err(e) = crate::autostart::set(on) {
                        tracing::warn!("start with system: {e}");
                    }
                } else if *id == ids.update {
                    match updater.status() {
                        Status::Ready { .. } | Status::Available(_) => updater.install(),
                        _ => updater.check(),
                    }
                } else if *id == ids.quit {
                    hub.quit();
                }
                hub.repaint();
            }));
        }
        {
            let hub = hub.clone();
            TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                    hub.show_window();
                }
            }));
        }

        let img = image::load_from_memory(include_bytes!("../../../assets/icon-32.png"))?.to_rgba8();
        let (w, h) = img.dimensions();
        let icon = tray_icon::Icon::from_rgba(img.into_raw(), w, h)?;
        let tray = TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip("Dissonance")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()?;
        Ok(Tray { icon: tray, tooltip: "Dissonance".into(), mute, close_to_tray, autostart, update, update_text: String::new(), open, quit, language: crate::i18n::current() })
    }
}
