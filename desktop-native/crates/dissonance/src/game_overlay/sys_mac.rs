//! The overlay's windows on macOS: what the thread (`super::run`) asks of the system.
//!
//! The windows are the app's own, found by title, and only the main thread may touch
//! them: every question about them goes there and waits for the answer.
//!
//! What differs here:
//!
//! - Only a *panel* that doesn't activate its app shows over another program's full
//!   screen, and only such a panel gets the keyboard while the game stays the program in
//!   front (activating ours would take the person to another space). winit makes plain
//!   windows, so the overlay's are turned into panels as they are made ([`make_panels`]).
//! - Places and sizes are in points, not px: it is how macOS measures the desktop, and
//!   each window's sharpness is winit's business. So a point is always one (`scale`).
//! - The keyboard belongs to a program, not to a window: where the keyboard goes back to
//!   ([`Front::keyboard`]) is a program, written as minus its process id.

use std::ptr::NonNull;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::OnceLock;

use block2::RcBlock;
use dispatch2::MainThreadBound;
use dissonance_core::windows_mac::{self, Bounds, Window};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, NSObjectProtocol, Sel};
use objc2::{define_class, ffi, msg_send, sel, ClassType, MainThreadMarker};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSColor, NSEvent, NSEventMask, NSPanel, NSPopUpMenuWindowLevel, NSRunningApplication, NSScreen,
    NSWindow, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowSharingType, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use super::{Area, Front, Win};

/// A window is shown and hidden by the thread from the start here.
pub const SHOWN_BY_EGUI_FIRST: bool = false;

/// Every Mac has the overlay.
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

/// The main window's scale: not needed here, everything is in points.
pub fn note_scale(_scale: f32) {}

/// Runs `f` on the main thread and waits for it.
fn on_main<T: Send>(f: impl FnOnce(MainThreadMarker) -> T + Send) -> T {
    dispatch2::run_on_main(f)
}

/// Runs `f` on the main thread with one of our windows; the default when it is gone.
fn with<T: Send + Default>(win: Win, f: impl FnOnce(&NSWindow, MainThreadMarker) -> T + Send) -> T {
    on_main(|mtm| NSApplication::sharedApplication(mtm).windowWithWindowNumber(win).map(|w| f(&w, mtm)).unwrap_or_default())
}

/// The main screen's height: AppKit measures up from its bottom, everyone else down
/// from its top.
fn height(mtm: MainThreadMarker) -> f64 {
    NSScreen::screens(mtm).firstObject().map_or(0.0, |s| s.frame().size.height)
}

fn area(r: NSRect, height: f64) -> Area {
    let top = height - r.origin.y - r.size.height;
    Area {
        left: r.origin.x.round() as i32,
        top: top.round() as i32,
        right: (r.origin.x + r.size.width).round() as i32,
        bottom: (top + r.size.height).round() as i32,
    }
}

/// The window in front and the screen it is on.
pub fn front() -> Option<Front> {
    let (pid, screens) = on_main(|mtm| {
        let pid = NSWorkspace::sharedWorkspace().frontmostApplication().map(|a| a.processIdentifier());
        let height = height(mtm);
        (pid, NSScreen::screens(mtm).iter().map(|s| (area(s.frame(), height), area(s.visibleFrame(), height))).collect::<Vec<_>>())
    });
    front_of(u32::try_from(pid?).ok()?, &windows_mac::on_screen(), &screens)
}

/// The front window of program `pid` among `windows` (front to back), and its screen: one
/// of `screens`, each whole and without the menu bar and the Dock, the main one first.
fn front_of(pid: u32, windows: &[Window], screens: &[(Area, Area)]) -> Option<Front> {
    // Without what floats above menus, like the overlay itself. Some games put their full
    // screen above the ordinary windows, and full screen has a strip of its own in front of
    // the window (the hidden title bar).
    let mut mine = windows.iter().filter(|w| w.pid == pid && (w.layer as isize) < NSPopUpMenuWindowLevel);
    let win = mine.clone().find(|w| w.place.2 >= 320 && w.place.3 >= 200).or_else(|| mine.next());
    let shared = |s: &Area, w: Bounds| {
        let side = |a: i32, b: i32, from: i32, len: i32| (b.min(from + len) - a.max(from)).max(0) as i64;
        side(s.left, s.right, w.0, w.2) * side(s.top, s.bottom, w.1, w.3)
    };
    let mut on = *screens.first()?;
    if let Some(w) = win {
        for s in screens {
            if shared(&s.0, w.place) > shared(&on.0, w.place) {
                on = *s;
            }
        }
    }
    let (mut monitor, work) = on;
    // The height of the notch, or of the menu bar beside it, that full screen leaves out.
    const NOTCH: i32 = 50;
    let full = win.is_some_and(|w| {
        let (x, y, width, height) = w.place;
        x <= monitor.left && x + width >= monitor.right && y + height >= monitor.bottom && y <= monitor.top + NOTCH
    });
    if let (true, Some(w)) = (full, win) {
        monitor.top = monitor.top.max(w.place.1);
    }
    let program = -(pid as Win);
    // A program with no window (the desktop) still has the person's attention.
    Some(Front { win: win.map_or(program, |w| w.id as Win), keyboard: program, pid, monitor, work, full, scale: 1.0 })
}

/// The window of ours that has the keyboard (0: none, it is another program's).
pub fn focused() -> Win {
    on_main(|mtm| NSApplication::sharedApplication(mtm).keyWindow().map_or(0, |w| w.windowNumber()))
}

/// One of the overlay's windows, once egui made it.
pub fn window(title: &str) -> Option<Win> {
    on_main(|mtm| NSApplication::sharedApplication(mtm).windows().iter().find(|w| w.title().to_string() == title).map(|w| w.windowNumber()))
        .filter(|n| *n > 0)
}

/// Whether the program the keyboard goes back to still runs.
pub fn exists(win: Win) -> bool {
    NSRunningApplication::runningApplicationWithProcessIdentifier(-win as i32).is_some_and(|a| !a.isTerminated())
}

pub fn visible(win: Win) -> bool {
    with(win, |w, _| w.isVisible())
}

/// Where the window is and how big: x, y, width, height, in points.
pub fn rect(win: Win) -> (i32, i32, i32, i32) {
    with(win, |w, mtm| {
        let a = area(w.frame(), height(mtm));
        (a.left, a.top, a.right - a.left, a.bottom - a.top)
    })
}

/// Whether a window still is what [`prepare`] made of it.
pub fn styled(win: Win) -> bool {
    with(win, |w, _| w.level() == NSPopUpMenuWindowLevel)
}

/// Screenshot runs can keep the overlay capturable (`DISSONANCE_OVERLAY_CAPTURABLE=1`),
/// to see it in a capture of the screen whatever the settings say.
fn capturable() -> bool {
    std::env::var_os("DISSONANCE_OVERLAY_CAPTURABLE").is_some()
}

define_class!(
    // SAFETY: it has no data and no `Drop`; NSPanel allows both answers.
    #[unsafe(super(NSPanel))]
    #[name = "DissonanceOverlayPanel"]
    struct OverlayPanel;

    impl OverlayPanel {
        /// A window without a title bar says no by itself; the interactive mode types.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            false
        }
    }
);

/// Makes a panel of each window winit makes with one of these titles, before it makes any.
///
/// A panel is a window with other answers and no data of its own, so changing the
/// object's class is all it takes. It has to happen before winit watches the window
/// (watching an object changes its class too): the title is the first thing it gives a
/// window it made, so that is the moment. winit's own window class, a subclass of
/// NSWindow with no `setTitle:` of its own, gets one here that does it.
///
/// AppKit already watches something by then, under the class the window was made with,
/// and looks for it under that class when the window goes away (it throws when it isn't
/// there, which ends the app). So a panel's last act is to be winit's window again.
pub fn make_panels(titles: &'static [&'static str]) {
    static TITLES: OnceLock<(&'static AnyClass, &'static [&'static str])> = OnceLock::new();
    unsafe extern "C-unwind" fn set_title(window: &NSWindow, _: Sel, title: &NSString) {
        let object: &AnyObject = window;
        let (panel, now) = (OverlayPanel::class(), title.to_string());
        if TITLES.get().is_some_and(|(plain, titles)| object.class() == *plain && titles.contains(&now.as_str())) {
            // SAFETY: a subclass of the same NSWindow, of the same size (checked below), with
            // no data to set up.
            unsafe { AnyObject::set_class(object, panel) };
        }
        // SAFETY: what the window would have answered without this.
        let _: () = unsafe { msg_send![super(window, NSWindow::class()), setTitle: title] };
    }
    unsafe extern "C-unwind" fn dealloc(panel: NonNull<AnyObject>, _: Sel) {
        // SAFETY: nobody holds it any more; it is again what it was made as, for the
        // cleaning up it would have had.
        unsafe {
            if let Some((plain, _)) = TITLES.get() {
                AnyObject::set_class(panel.as_ref(), plain);
            }
            let _: () = msg_send![super(panel.as_ptr(), NSPanel::class()), dealloc];
        }
    }
    if TITLES.get().is_some() {
        return;
    }
    // Registered when winit makes its first window, the main one.
    let Some(plain) = AnyClass::get(c"WinitWindow") else { return };
    let panel = OverlayPanel::class();
    if panel.instance_size() != plain.instance_size() {
        return;
    }
    let _ = TITLES.set((plain, titles));
    let set_title: unsafe extern "C-unwind" fn(&'static NSWindow, Sel, &'static NSString) = set_title;
    let dealloc: unsafe extern "C-unwind" fn(NonNull<AnyObject>, Sel) = dealloc;
    // SAFETY: each function takes what its method does and returns nothing, as the types
    // say. Neither class is ever freed, and their windows live on this thread.
    unsafe {
        ffi::class_addMethod(panel as *const AnyClass as *mut _, sel!(dealloc), std::mem::transmute::<_, Imp>(dealloc), c"v@:".as_ptr());
        ffi::class_addMethod(plain as *const AnyClass as *mut _, sel!(setTitle:), std::mem::transmute::<_, Imp>(set_title), c"v@:@".as_ptr());
    }
}

/// What egui and winit don't do for a window of the overlay. A `passive` one never
/// takes the mouse or the focus; the interactive mode's takes both.
pub fn prepare(win: Win, passive: bool) {
    let panel = with(win, move |w, _| {
        let panel = w.isKindOfClass(OverlayPanel::class());
        if panel {
            w.setStyleMask(w.styleMask() | NSWindowStyleMask::NonactivatingPanel);
            // AppKit only tells the window server about that style when a panel is made
            // with it; without this a click would still activate the app.
            if w.respondsToSelector(sel!(_setPreventsActivation:)) {
                // SAFETY: it exists, and takes one BOOL.
                let _: () = unsafe { msg_send![w, _setPreventsActivation: true] };
            }
            // A change of style forgets who gets the keys.
            if let Some(view) = w.contentView() {
                w.makeFirstResponder(Some(&view));
            }
        }
        w.setLevel(NSPopUpMenuWindowLevel);
        w.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        w.setAnimationBehavior(NSWindowAnimationBehavior::None);
        w.setExcludedFromWindowsMenu(true);
        // Hiding the app (Command+H) leaves it over the game.
        w.setCanHide(false);
        w.setIgnoresMouseEvents(passive);
        w.setHasShadow(false);
        w.setOpaque(false);
        w.setBackgroundColor(Some(&NSColor::clearColor()));
        panel
    });
    if !panel {
        tracing::warn!("game overlay: not a panel; it won't show over a program in full screen");
    }
    on_main(|_| see_through_gl());
}

/// Makes what the app draws keep its transparency on the way to the screen: every window
/// shares one OpenGL context, made for the main window, which is solid.
#[allow(deprecated)] // All of OpenGL is; it is what the app draws with.
fn see_through_gl() {
    use objc2_app_kit::{NSOpenGLContext, NSOpenGLContextParameter};
    let Some(gl) = NSOpenGLContext::currentContext() else {
        tracing::warn!("game overlay: no OpenGL context, so no transparency");
        return;
    };
    let solid = 0i32;
    // SAFETY: this parameter is one integer, read during the call.
    let _: () = unsafe { msg_send![&gl, setValues: &solid as *const i32, forParameter: NSOpenGLContextParameter::SurfaceOpacity] };
}

/// Keeps a window of the overlay in what screen capture sees, or out of it: `show`
/// is the person's choice for that window (Settings › Overlay, "in my lives").
pub fn in_capture(win: Win, show: bool) {
    let want = if show || capturable() { NSWindowSharingType::ReadOnly } else { NSWindowSharingType::None };
    with(win, move |w, _| {
        if w.sharingType() != want {
            w.setSharingType(want);
        }
    });
}

/// Places, sizes and shows a window on top, without giving it the focus.
pub fn show(win: Win, x: i32, y: i32, w: i32, h: i32) {
    with(win, move |window, mtm| {
        let at = NSPoint::new(x as f64, height(mtm) - (y + h) as f64);
        window.setFrame_display(NSRect::new(at, NSSize::new(w as f64, h as f64)), false);
        window.orderFrontRegardless();
    });
}

/// Covers a screen with the interactive mode's window and gives it the keyboard. The
/// program in front stays the same.
pub fn cover(win: Win, m: Area) {
    show(win, m.left, m.top, m.right - m.left, m.bottom - m.top);
    with(win, |w, _| w.makeKeyWindow());
}

pub fn hide(win: Win) {
    with(win, |w, _| w.orderOut(None));
}

/// Gives the focus back to a program. It never stopped being the one in front unless
/// something else came up meanwhile.
pub fn give_focus(win: Win) {
    if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(-win as i32) {
        app.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}

/// Asks a window of the overlay for a frame: winit answers a view that has to be drawn by
/// having egui paint it.
pub fn redraw(win: Win) {
    with(win, |w, _| {
        if let Some(view) = w.contentView() {
            view.setNeedsDisplay(true);
        }
    });
}

/// The mouse's movement since last asked, and how many reports brought it. Written by the
/// monitors below, on the main thread.
static MOUSE_X: AtomicI32 = AtomicI32::new(0);
static MOUSE_Y: AtomicI32 = AtomicI32::new(0);
static MOUSE_EVENTS: AtomicU32 = AtomicU32::new(0);

fn mouse_moved(event: &NSEvent) {
    MOUSE_X.fetch_add(event.deltaX() as i32, Ordering::Relaxed);
    MOUSE_Y.fetch_add(event.deltaY() as i32, Ordering::Relaxed);
    MOUSE_EVENTS.fetch_add(1, Ordering::Relaxed);
}

/// The mouse's movement as the system hands it out, also while a game has the pointer
/// captured or hidden. It is listened to, never held back, and only while the wheel is
/// open. This takes no permission (an event tap does, and without it stays silent).
#[derive(Default)]
pub struct RawMouse {
    /// While listening: one for events that go to other programs, one for our own.
    monitors: Option<MainThreadBound<Vec<Retained<AnyObject>>>>,
}

impl RawMouse {
    pub fn new() -> Option<Self> {
        Some(Self::default())
    }

    /// Starts or stops receiving the mouse's movement.
    pub fn listen(&mut self, on: bool) {
        if on == self.monitors.is_some() {
            return;
        }
        let old = self.monitors.take();
        self.monitors = on_main(move |mtm| {
            for monitor in old.into_iter().flat_map(|m| m.into_inner(mtm)) {
                // SAFETY: one of those made below.
                unsafe { NSEvent::removeMonitor(&monitor) };
            }
            if !on {
                return None;
            }
            let what = NSEventMask::MouseMoved | NSEventMask::LeftMouseDragged | NSEventMask::RightMouseDragged | NSEventMask::OtherMouseDragged;
            // SAFETY: AppKit hands both a valid event.
            let theirs = RcBlock::new(|event: NonNull<NSEvent>| mouse_moved(unsafe { event.as_ref() }));
            let ours = RcBlock::new(|event: NonNull<NSEvent>| {
                // SAFETY: as above; it goes on to its window.
                mouse_moved(unsafe { event.as_ref() });
                event.as_ptr()
            });
            let theirs = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(what, &theirs);
            // SAFETY: it returns the event it got.
            let ours = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(what, &ours) };
            Some(MainThreadBound::new(theirs.into_iter().chain(ours).collect(), mtm))
        });
    }

    /// The movement since the last call (x, y, reports).
    pub fn take(&mut self) -> (i32, i32, u32) {
        (MOUSE_X.swap(0, Ordering::Relaxed), MOUSE_Y.swap(0, Ordering::Relaxed), MOUSE_EVENTS.swap(0, Ordering::Relaxed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: (Area, Area) = (Area { left: 0, top: 0, right: 1512, bottom: 982 }, Area { left: 0, top: 38, right: 1512, bottom: 900 });
    const SIDE: (Area, Area) = (Area { left: -1920, top: 0, right: 0, bottom: 1080 }, Area { left: -1920, top: 25, right: 0, bottom: 1080 });

    fn window(id: u32, pid: u32, layer: i64, place: Bounds) -> Window {
        Window { id, pid, layer, place }
    }

    #[test]
    fn the_front_window_is_the_first_of_the_program_in_front() {
        let windows = [window(1, 9, 101, (0, 0, 200, 40)), window(2, 7, 0, (100, 100, 800, 600)), window(3, 7, 0, (0, 0, 1512, 982))];
        let front = front_of(7, &windows, &[MAIN, SIDE]).unwrap();
        assert_eq!((front.win, front.keyboard, front.pid, front.full), (2, -7, 7, false));
        assert_eq!((front.monitor, front.work), MAIN);
        // The desktop: a program with no window.
        let front = front_of(5, &windows, &[MAIN, SIDE]).unwrap();
        assert_eq!((front.win, front.full, front.monitor), (-5, false, MAIN.0));
        assert_eq!(front_of(7, &windows, &[]), None);
    }

    #[test]
    fn a_game_is_on_the_screen_most_of_it_is_on() {
        let front = front_of(7, &[window(2, 7, 0, (-900, 100, 1000, 600))], &[MAIN, SIDE]).unwrap();
        assert_eq!((front.monitor, front.full), (SIDE.0, false));
        let front = front_of(7, &[window(2, 7, 0, (-1920, 0, 1920, 1080))], &[MAIN, SIDE]).unwrap();
        assert_eq!((front.monitor, front.full), (SIDE.0, true));
    }

    #[test]
    fn full_screen_stops_at_the_notch_and_may_float() {
        // Beside the notch: full, without the strip the game doesn't have.
        let front = front_of(7, &[window(2, 7, 0, (0, 38, 1512, 944))], &[MAIN]).unwrap();
        assert_eq!((front.full, front.monitor), (true, Area { top: 38, ..MAIN.0 }));
        // Above the ordinary windows, with a small thing of the same game over it.
        let windows = [window(2, 7, 25, (10, 10, 60, 20)), window(3, 7, 25, (0, 0, 1512, 982))];
        let front = front_of(7, &windows, &[MAIN]).unwrap();
        assert_eq!((front.win, front.full), (3, true));
        // The strip of the system's full screen, and our own overlay over our own window.
        let front = front_of(7, &[window(4, 7, 101, (0, 0, 1512, 982)), window(2, 7, 0, (0, 0, 1512, 32)), window(3, 7, 0, (0, 0, 1512, 982))], &[MAIN]).unwrap();
        assert_eq!((front.win, front.full), (3, true));
        // With the Dock showing it isn't.
        assert!(!front_of(7, &[window(2, 7, 0, (0, 38, 1512, 862))], &[MAIN]).unwrap().full);
    }
}
