//! What the window, the tray, the toasts and the background thread share:
//! the egui context (to ask for a frame), the native window handle (to
//! show or hide the window without waiting for one — a hidden window never
//! paints, so egui's own commands could not bring it back), and the flags
//! that outlive a frame.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, OnceLock};

pub struct Hub {
    ctx: OnceLock<egui::Context>,
    hwnd: AtomicIsize,
    quit: AtomicBool,
    close_to_tray: AtomicBool,
    /// The conversation a clicked notification is about (`channel:<id>` or
    /// `dm:<id>`), opened by the next frame.
    open: std::sync::Mutex<Option<String>>,
}

impl Hub {
    pub fn new(close_to_tray: bool) -> Arc<Self> {
        Arc::new(Self {
            ctx: OnceLock::new(),
            hwnd: AtomicIsize::new(0),
            quit: AtomicBool::new(false),
            close_to_tray: AtomicBool::new(close_to_tray),
            open: std::sync::Mutex::new(None),
        })
    }

    /// A notification was clicked: show its conversation on the next frame. (Only Windows
    /// toasts can be clicked.)
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn open_conversation(&self, key: &str) {
        *self.open.lock().unwrap_or_else(|e| e.into_inner()) = Some(key.to_string());
        self.repaint();
    }

    pub fn take_conversation(&self) -> Option<String> {
        self.open.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    pub fn attach(&self, ctx: &egui::Context) {
        let _ = self.ctx.set(ctx.clone());
    }

    pub fn set_hwnd(&self, hwnd: isize) {
        self.hwnd.store(hwnd, Ordering::Relaxed);
    }

    pub fn hwnd(&self) -> Option<isize> {
        match self.hwnd.load(Ordering::Relaxed) {
            0 => None,
            h => Some(h),
        }
    }

    pub fn repaint(&self) {
        if let Some(ctx) = self.ctx.get() {
            ctx.request_repaint();
        }
    }

    pub fn close_to_tray(&self) -> bool {
        self.close_to_tray.load(Ordering::Relaxed)
    }

    pub fn set_close_to_tray(&self, on: bool) {
        self.close_to_tray.store(on, Ordering::Relaxed);
    }

    /// Hiding needs the native handle (Windows only for now).
    pub fn can_hide(&self) -> bool {
        cfg!(windows) && self.hwnd().is_some()
    }

    pub fn want_quit(&self) -> bool {
        self.quit.load(Ordering::Relaxed)
    }

    /// The next frame closes the window for good (shown first, so there is
    /// a next frame).
    pub fn quit(&self) {
        self.quit.store(true, Ordering::Relaxed);
        self.show_window();
    }

    /// Whether the person is looking at the window, asked of the system:
    /// `Store::focused` is only written on a frame, and a window hidden in
    /// the tray or minimized paints none, so it can stay "focused" there.
    /// `None` where the system can't be asked (no handle, not Windows).
    pub fn in_front(&self) -> Option<bool> {
        #[cfg(windows)]
        if let Some(h) = self.hwnd() {
            use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsIconic, IsWindowVisible};
            // SAFETY: plain queries on our own top-level window.
            return Some(unsafe { IsWindowVisible(h as _) != 0 && IsIconic(h as _) == 0 && GetForegroundWindow() as isize == h });
        }
        None
    }

    /// Brings the window back (from the tray, a toast, a second launch).
    pub fn show_window(&self) {
        #[cfg(windows)]
        if let Some(h) = self.hwnd() {
            use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, ShowWindow, SW_RESTORE, SW_SHOW};
            // SAFETY: the handle is our own top-level window.
            unsafe {
                // SW_SHOW leaves a minimized window minimized.
                ShowWindow(h as _, if IsIconic(h as _) != 0 { SW_RESTORE } else { SW_SHOW });
            }
            // A plain SetForegroundWindow is refused after a toast click (the
            // taskbar key only blinks): the system didn't give us the input.
            crate::game_overlay::take_foreground(h as _);
        }
        if let Some(ctx) = self.ctx.get() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.request_repaint();
        }
    }

    /// Close to tray: the window goes away, the process stays.
    pub fn hide_window(&self) {
        #[cfg(windows)]
        if let Some(h) = self.hwnd() {
            use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
            // SAFETY: the handle is our own top-level window.
            unsafe { ShowWindow(h as _, SW_HIDE) };
        }
    }
}
