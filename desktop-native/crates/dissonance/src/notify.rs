//! Desktop notifications on the backend events the user should know about.
//! Linux/Unix: D-Bus `org.freedesktop.Notifications` (notify-rust).
//! Windows: WinRT toasts under the app's own AppUserModelID, whose name
//! and icon are registered under HKCU (no Start Menu shortcut needed);
//! clicking a toast brings the window back.

/// Before the window exists: give this process its identity.
#[cfg(windows)]
pub use win::prepare;
/// Once the window exists: lets a toast click bring it back.
#[cfg(windows)]
pub use win::{attach, notify};

#[cfg(not(windows))]
pub fn prepare() {}

#[cfg(not(windows))]
pub fn attach(_hub: &std::sync::Arc<crate::hub::Hub>) {}

#[cfg(unix)]
/// `open` is for the Windows toast's click; here a click does nothing.
pub fn notify(title: &str, body: &str, _open: Option<&str>) {
    if let Err(e) = notify_rust::Notification::new()
        .appname("Dissonance")
        .summary(title)
        .body(body)
        .timeout(notify_rust::Timeout::Milliseconds(6000))
        .show()
    {
        tracing::warn!("notification failed: {e}");
    }
}

#[cfg(not(any(unix, windows)))]
pub fn notify(_title: &str, _body: &str, _open: Option<&str>) {}

#[cfg(windows)]
mod win {
    use std::path::PathBuf;
    use std::sync::OnceLock;
    use tauri_winrt_notification::{Duration, Toast};

    /// Same id as the Electron app: to Windows both are "Dissonance".
    pub const APP_ID: &str = "br.net.arida.dissonance";

    static HUB: OnceLock<std::sync::Arc<crate::hub::Hub>> = OnceLock::new();

    /// Call before any window is created: the taskbar groups us under the
    /// id, and the notification center shows our name and icon for it.
    pub fn prepare() {
        let wide: Vec<u16> = APP_ID.encode_utf16().chain([0]).collect();
        // SAFETY: a valid NUL-terminated UTF-16 string that outlives the call.
        unsafe { windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(wide.as_ptr()) };
        if let Err(e) = register() {
            tracing::warn!("notification identity not registered: {e}");
        }
    }

    /// `HKCU\Software\Classes\AppUserModelId\<id>`: what a toast from this
    /// id is called and looks like.
    fn register() -> anyhow::Result<()> {
        use winreg::enums::HKEY_CURRENT_USER;
        let icon = icon_path()?;
        let (key, _) = winreg::RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(format!(r"Software\Classes\AppUserModelId\{APP_ID}"))?;
        key.set_value("DisplayName", &"Dissonance")?;
        key.set_value("IconUri", &icon.to_string_lossy().into_owned())?;
        Ok(())
    }

    /// The app icon as a file (in the data dir), for the toast and the
    /// tray; rewritten when the bundled one changes.
    pub fn icon_path() -> anyhow::Result<PathBuf> {
        let dir = dissonance_core::config::data_dir()?;
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("icon.png");
        let bytes: &[u8] = include_bytes!("../../../assets/icon-256.png");
        if std::fs::read(&path).map(|cur| cur != bytes).unwrap_or(true) {
            std::fs::write(&path, bytes)?;
        }
        Ok(path)
    }

    pub fn attach(hub: &std::sync::Arc<crate::hub::Hub>) {
        let _ = HUB.set(hub.clone());
    }

    /// `open`: the conversation the click shows (`channel:<id>` / `dm:<id>`).
    pub fn notify(title: &str, body: &str, open: Option<&str>) {
        let open = open.map(str::to_string);
        let toast = Toast::new(APP_ID).title(title).text1(body).duration(Duration::Short).on_activated(move |_| {
            if let Some(hub) = HUB.get() {
                if let Some(key) = &open {
                    hub.open_conversation(key);
                }
                hub.show_window();
            }
            Ok(())
        });
        if let Err(e) = toast.show() {
            tracing::warn!("notification failed: {e}");
        }
    }

    #[cfg(test)]
    mod tests {
        /// Shows a real toast: `cargo test -p dissonance notify -- --ignored`.
        #[test]
        #[ignore]
        fn shows_a_toast() {
            super::prepare();
            super::notify("Dissonance", "Toast test — click to focus the app.", None);
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
}
