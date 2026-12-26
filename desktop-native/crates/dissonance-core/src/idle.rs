//! "Is the person still here?" for presence (web `lib/activityDetector.ts`).
//!
//! It only detects. What the idle flag means for the status others see is the
//! server's call (`Dissonance.PresenceStatus`): an "online" choice shows as
//! "away" while every connection of the user is idle; any other choice wins.
//!
//! A desktop app is often in the background while the person plays or works,
//! so where the OS tells how long since the last input anywhere (Windows),
//! that is what counts. Elsewhere, the last input in our own window.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// How long without any input until the person counts as away (web
/// `IDLE_TIMEOUT_MS`).
pub const IDLE_AFTER: Duration = Duration::from_secs(5 * 60);

/// How often the session looks again.
pub const CHECK_EVERY: Duration = Duration::from_secs(15);

/// This device's idle flag, as last computed (sent in the presence join).
static IDLE: AtomicBool = AtomicBool::new(false);

pub fn current() -> bool {
    IDLE.load(Ordering::Relaxed)
}

pub(crate) fn set(idle: bool) {
    IDLE.store(idle, Ordering::Relaxed);
}

/// `IDLE_AFTER`, or `DISSONANCE_IDLE_SECS` when set (testing: 0 makes the
/// app idle at the first check).
pub fn idle_after() -> Duration {
    std::env::var("DISSONANCE_IDLE_SECS").ok().and_then(|v| v.parse().ok()).map(Duration::from_secs).unwrap_or(IDLE_AFTER)
}

/// The rule: time since the last input on the whole computer when the OS
/// knows it, else since the last input in our window.
pub fn is_idle(system: Option<Duration>, window: Duration, after: Duration) -> bool {
    system.unwrap_or(window) >= after
}

/// Time since the last keyboard or mouse input anywhere in the session.
#[cfg(windows)]
pub fn system_idle() -> Option<Duration> {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `info` is a valid, sized LASTINPUTINFO for the call to fill.
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return None;
    }
    // Both are milliseconds since boot and wrap together every ~49.7 days.
    let now = unsafe { GetTickCount() };
    Some(Duration::from_millis(now.wrapping_sub(info.dwTime) as u64))
}

/// Not known here (Linux, macOS): the window's own input decides.
#[cfg(not(windows))]
pub fn system_idle() -> Option<Duration> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: Duration = Duration::from_secs(60);

    #[test]
    fn system_time_wins_when_known() {
        // Playing a game: the window has been quiet for an hour, the computer is in use.
        assert!(!is_idle(Some(Duration::from_secs(3)), 60 * MIN, IDLE_AFTER));
        // Away from the computer, even if the window saw the last input.
        assert!(is_idle(Some(5 * MIN), Duration::ZERO, IDLE_AFTER));
    }

    #[test]
    fn falls_back_to_the_window() {
        assert!(!is_idle(None, 4 * MIN + Duration::from_secs(59), IDLE_AFTER));
        assert!(is_idle(None, 5 * MIN, IDLE_AFTER));
    }

    #[test]
    fn system_idle_is_readable_where_supported() {
        // On Windows the call works in any session (it may be zero in CI); elsewhere it is unknown.
        assert_eq!(system_idle().is_some(), cfg!(windows));
    }
}
