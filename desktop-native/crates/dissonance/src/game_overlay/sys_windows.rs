//! The overlay's windows on Windows: what the thread (`super::run`) asks of the system.
//!
//! The windows are found by title among the app's own, given the styles egui and winit
//! don't give (click-through, never focused, no taskbar key, real transparency), and
//! placed, shown, hidden and asked for frames through Win32 directly.

use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmEnableBlurBehindWindow, DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND};
use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_MENU};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_INPUTSINK, RIDEV_REMOVE, RID_INPUT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetClientRect, GetForegroundWindow, GetWindowDisplayAffinity,
    GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsWindow, IsWindowVisible, PeekMessageW, PostMessageW, RegisterClassW,
    SetForegroundWindow, SetLayeredWindowAttributes, SetWindowDisplayAffinity, SetWindowLongW, SetWindowPos, ShowWindow, GWL_EXSTYLE,
    HWND_MESSAGE, HWND_TOPMOST, LWA_ALPHA, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    WM_INPUT, WM_SIZE, WNDCLASSW, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};

use super::{Area, Front, Win};

/// The styles a passive window must have: click-through, never focused, no taskbar key.
const STYLES: u32 = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;

/// A window is shown and hidden by the thread from the start here.
pub const SHOWN_BY_EGUI_FIRST: bool = false;

/// Windows has the overlay everywhere.
pub fn available() -> bool {
    true
}

/// A window of the overlay can be kept out of screen capture here.
pub fn hides_from_capture() -> bool {
    true
}

/// What the overlay doesn't draw always shows what is behind it here.
pub fn see_through() -> bool {
    true
}

/// The main window's scale: not needed here, each monitor tells its own.
pub fn note_scale(_scale: f32) {}

fn area(r: RECT) -> Area {
    Area { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

/// The window in front and the screen it is on.
pub fn front() -> Option<Front> {
    // SAFETY: plain queries with sized, zeroed structs; a window that went away in
    // between answers with zeros.
    unsafe {
        let front = GetForegroundWindow();
        if front.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(front, &mut pid);
        let monitor = MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let mut w: RECT = std::mem::zeroed();
        GetWindowRect(front, &mut w);
        let m = info.rcMonitor;
        let full = w.left <= m.left && w.top <= m.top && w.right >= m.right && w.bottom >= m.bottom;
        let (mut dx, mut dy) = (96u32, 96u32);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) != 0 {
            dx = 96;
        }
        Some(Front { win: front as Win, keyboard: front as Win, pid, monitor: area(m), work: area(info.rcWork), full, scale: dx.max(48) as f32 / 96.0 })
    }
}

/// The window that has the keyboard (0: none).
pub fn focused() -> Win {
    // SAFETY: plain query.
    unsafe { GetForegroundWindow() as Win }
}

/// One of the overlay's windows, once egui made it.
pub fn window(title: &str) -> Option<Win> {
    let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
    // SAFETY: plain queries; the title is NUL-terminated.
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd.is_null() || IsWindow(hwnd) == 0 {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        (pid == std::process::id()).then_some(hwnd as Win)
    }
}

/// Whether `win` is still a window (the game may have closed meanwhile).
pub fn exists(win: Win) -> bool {
    // SAFETY: plain query.
    unsafe { IsWindow(win as HWND) != 0 }
}

pub fn visible(win: Win) -> bool {
    // SAFETY: plain query on our window.
    unsafe { IsWindowVisible(win as HWND) != 0 }
}

/// Where the window is and how big: x, y, width, height, in physical px.
pub fn rect(win: Win) -> (i32, i32, i32, i32) {
    let mut r: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: our window; a zeroed RECT is filled in.
    unsafe { GetWindowRect(win as HWND, &mut r) };
    (r.left, r.top, r.right - r.left, r.bottom - r.top)
}

/// Whether a passive window still has what [`prepare`] gave it.
pub fn styled(win: Win) -> bool {
    // SAFETY: plain query on our window.
    let ex = unsafe { GetWindowLongW(win as HWND, GWL_EXSTYLE) } as u32;
    ex & STYLES == STYLES
}

/// Screenshot runs can keep the overlay capturable (`DISSONANCE_OVERLAY_CAPTURABLE=1`),
/// as the drawing overlay does, to see it in a desktop capture whatever the settings say.
fn capturable() -> bool {
    std::env::var_os("DISSONANCE_OVERLAY_CAPTURABLE").is_some()
}

/// What egui and winit don't do for a window of the overlay. A `passive` one never
/// takes the mouse or the focus; the interactive mode's takes both.
pub fn prepare(win: Win, passive: bool) {
    let hwnd = win as HWND;
    // SAFETY: our own window; the region is made and freed here.
    unsafe {
        // Real transparency. winit does this for a transparent window, but for every
        // window after the first the OpenGL setup (glutin-winit `finalize_window`) reads
        // "no transparency" from the pixel format and turns it off: the window would be
        // black where nothing is drawn. An empty blur region means "all of it takes its
        // alpha from what is drawn".
        let region = CreateRectRgn(0, 0, -1, -1);
        let blur = DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION, fEnable: 1, hRgnBlur: region, fTransitionOnMaximized: 0 };
        let hr = DwmEnableBlurBehindWindow(hwnd, &blur);
        DeleteObject(region);
        if hr < 0 {
            tracing::warn!("game overlay: no transparency ({hr:#x})");
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let want = if passive { (ex | STYLES) & !WS_EX_APPWINDOW } else { (ex | WS_EX_TOOLWINDOW) & !(WS_EX_APPWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT) };
        if want != ex {
            SetWindowLongW(hwnd, GWL_EXSTYLE, want as i32);
        }
        if passive {
            // A layered window shown after it got the style stays invisible until someone says
            // how it blends: whole-window alpha at full, and each pixel's own alpha on top of it.
            SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        }
    }
}

/// Keeps a window of the overlay in what screen capture sees, or out of it: `show`
/// is the person's choice for that window (Settings › Overlay, "in my lives"). Out
/// of it, viewers of a shared screen don't get the overlay on top of the picture.
/// Looked at on every pass, so the choice applies to a live that is already going;
/// the system is only told when it changes.
pub fn in_capture(win: Win, show: bool) {
    let want = if show || capturable() { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE };
    let mut now = u32::MAX;
    // SAFETY: our own window; `now` is filled in.
    unsafe {
        if GetWindowDisplayAffinity(win as HWND, &mut now) == 0 || now != want {
            SetWindowDisplayAffinity(win as HWND, want);
        }
    }
}

/// Places, sizes and shows a passive window on top, without giving it the focus.
pub fn show(win: Win, x: i32, y: i32, w: i32, h: i32) {
    // SAFETY: our window.
    unsafe { SetWindowPos(win as HWND, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW) };
}

/// Covers a screen with the interactive mode's window and gives it the focus.
pub fn cover(win: Win, m: Area) {
    // One pixel taller than the screen: an OpenGL window of exactly the screen's size is
    // taken for a full-screen one and shown past the compositor, and then nothing of it
    // is see-through (it showed nothing at all here).
    // SAFETY: our window; placed over the whole screen and shown on top.
    unsafe { SetWindowPos(win as HWND, HWND_TOPMOST, m.left, m.top, m.right - m.left, m.bottom - m.top + 1, SWP_SHOWWINDOW) };
    take_foreground(win as HWND);
}

pub fn hide(win: Win) {
    // SAFETY: our own window (or one that is gone: then nothing happens).
    unsafe { ShowWindow(win as HWND, SW_HIDE) };
}

/// Gives the focus (back) to another program's window.
pub fn give_focus(win: Win) {
    // SAFETY: a window that may be gone (then nothing happens).
    unsafe { SetForegroundWindow(win as HWND) };
}

/// Asks a window of the overlay for a frame.
///
/// The usual ways end in the window's "paint" message (`Context::request_repaint_of`
/// does, and so does invalidating the window), and that message is only delivered
/// when the thread has nothing else waiting. With the main window repainting all the
/// time (a call on screen) it never reached this window: seen in eframe's trace, the
/// overlay only painted when it was resized. A resize is the one event eframe answers
/// by painting that window at once, so that is what is posted: "your size is" with the
/// size it already has. Nothing changes size, and a posted message isn't held back.
pub fn redraw(win: Win) {
    // SAFETY: our own window; a zeroed RECT is filled in.
    unsafe {
        let mut client: RECT = std::mem::zeroed();
        if GetClientRect(win as HWND, &mut client) == 0 {
            return;
        }
        let (w, h) = ((client.right - client.left).max(0) as u32, (client.bottom - client.top).max(0) as u32);
        // Width in the low word, height in the high one; 0 = SIZE_RESTORED.
        PostMessageW(win as HWND, WM_SIZE, 0, ((h & 0xFFFF) << 16 | (w & 0xFFFF)) as LPARAM);
    }
}

/// Makes `hwnd` the window in front. The system only lets the program that got the
/// last input do that, and our key is read without the system knowing it was for us;
/// so when the plain request is refused, a tap of Alt is sent first: input of ours,
/// which does nothing by itself. (winit's own `focus_window` does the same.) The
/// change takes a moment to show; the thread sees it on a later look.
///
/// A toast's click is the same case: the toast's own callback runs in our process,
/// but the system gave the last input to the notification center, not to us.
pub(crate) fn take_foreground(hwnd: HWND) {
    // SAFETY: our own window; two valid INPUTs of the size given.
    unsafe {
        if SetForegroundWindow(hwnd) != 0 {
            return;
        }
        let alt = |flags: u32| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_MENU, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
        };
        let tap = [alt(0), alt(KEYEVENTF_KEYUP)];
        SendInput(tap.len() as u32, tap.as_ptr(), std::mem::size_of::<INPUT>() as i32);
        SetForegroundWindow(hwnd);
    }
}

/// The mouse's movement since last asked, in its own counts, and how many reports
/// brought it. Written by the window procedure below, on the overlay's thread.
static MOUSE_X: AtomicI32 = AtomicI32::new(0);
static MOUSE_Y: AtomicI32 = AtomicI32::new(0);
static MOUSE_EVENTS: AtomicU32 = AtomicU32::new(0);

/// The mouse's raw movement, also while another window has the focus and has the
/// pointer captured or hidden (a game). A window that shows nothing receives it, and
/// only while the wheel is open: the registration is made when it opens and removed
/// when it closes. Movement is read, never held back: the game gets it too.
pub struct RawMouse {
    hwnd: isize,
    on: bool,
}

impl RawMouse {
    pub fn new() -> Option<Self> {
        let class: Vec<u16> = "DissonanceWheelMouse".encode_utf16().chain([0]).collect();
        // SAFETY: standard class registration and creation of a message-only window.
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(mouse_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class.as_ptr(),
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), instance, std::ptr::null());
            if hwnd.is_null() {
                tracing::warn!("sound wheel: no window for the mouse; only the number keys pick");
                return None;
            }
            Some(Self { hwnd: hwnd as isize, on: false })
        }
    }

    /// Starts or stops receiving the mouse's movement.
    pub fn listen(&mut self, on: bool) {
        if self.on == on {
            return;
        }
        // Generic desktop / mouse. Removing takes no window.
        let device = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
            hwndTarget: if on { self.hwnd as HWND } else { std::ptr::null_mut() },
        };
        // SAFETY: one device of the size given; the window is ours.
        let ok = unsafe { RegisterRawInputDevices(&device, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32) } != 0;
        if !ok && on {
            tracing::warn!("sound wheel: the mouse can't be followed; only the number keys pick");
            return;
        }
        self.on = on;
    }

    /// The movement since the last call (x, y, reports), after handling what arrived.
    pub fn take(&mut self) -> (i32, i32, u32) {
        // SAFETY: the standard message loop for this thread's windows.
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
        }
        (MOUSE_X.swap(0, Ordering::Relaxed), MOUSE_Y.swap(0, Ordering::Relaxed), MOUSE_EVENTS.swap(0, Ordering::Relaxed))
    }
}

unsafe extern "system" fn mouse_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_INPUT {
        // SAFETY: `l` is the handle of this message's raw input; the buffer is one
        // RAWINPUT, which is as much as a mouse report takes.
        let mut raw: RAWINPUT = std::mem::zeroed();
        let mut size = std::mem::size_of::<RAWINPUT>() as u32;
        let got = GetRawInputData(l as HRAWINPUT, RID_INPUT, &mut raw as *mut RAWINPUT as *mut _, &mut size, std::mem::size_of::<RAWINPUTHEADER>() as u32);
        // A mouse (type 0) reporting movement relative to where it was (flag 1 is
        // absolute: a tablet or a remote session, which the wheel can't add up).
        if got != u32::MAX && raw.header.dwType == 0 {
            let mouse = raw.data.mouse;
            if mouse.usFlags & 1 == 0 && (mouse.lLastX != 0 || mouse.lLastY != 0) {
                MOUSE_X.fetch_add(mouse.lLastX, Ordering::Relaxed);
                MOUSE_Y.fetch_add(mouse.lLastY, Ordering::Relaxed);
                MOUSE_EVENTS.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    DefWindowProcW(hwnd, msg, w, l)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Moves the real mouse three pixels right and back, with whatever program is in
    /// front keeping the focus (a test has no window), and reads the movement back:
    /// what the wheel relies on under a game (run by hand on a desktop session:
    /// `--ignored`).
    #[test]
    #[ignore]
    fn the_mouse_is_read_while_another_program_has_the_focus() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT};
        let nudge = |dx: i32| {
            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy: 0, mouseData: 0, dwFlags: MOUSEEVENTF_MOVE, time: 0, dwExtraInfo: 0 } },
            };
            // SAFETY: one valid INPUT of the size given.
            assert_eq!(unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) }, 1);
            std::thread::sleep(Duration::from_millis(40));
        };
        let in_front = front().map(|f| f.pid);
        assert_ne!(in_front, Some(std::process::id()), "the test itself must not be the program in front");

        let mut mouse = RawMouse::new().expect("a window for the mouse");
        // Not listening: nothing arrives.
        nudge(3);
        nudge(-3);
        assert_eq!(mouse.take().2, 0, "nothing is read before the wheel opens");

        mouse.listen(true);
        mouse.take();
        nudge(3);
        let (dx, _, events) = mouse.take();
        assert!(events >= 1 && dx >= 3, "moved right: {dx} in {events} reports");
        nudge(-3);
        let (dx, _, events) = mouse.take();
        assert!(events >= 1 && dx <= -3, "and back: {dx} in {events} reports");

        // Closed again: the mouse is no longer followed.
        mouse.listen(false);
        mouse.take();
        nudge(3);
        nudge(-3);
        assert_eq!(mouse.take().2, 0, "nothing is read after the wheel closes");
    }
}
