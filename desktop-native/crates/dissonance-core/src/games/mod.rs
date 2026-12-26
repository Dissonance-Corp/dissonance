//! Game activity detection: match running processes against the known-games
//! table. Only matched game names ever leave the machine — the raw process
//! list is never reported anywhere.
//!
//! Process enumeration is by native OS facility on each platform (no external
//! commands): `/proc` scanning on Linux, Toolhelp32 snapshots on Windows,
//! libproc on macOS.

mod shared;
pub use shared::{find_game, known_games, normalize_process_name, steam_game_of};
pub mod art;
pub mod wow;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::running_processes;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::running_processes;
#[cfg(target_os = "windows")]
use windows::full_path;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::running_processes;
#[cfg(target_os = "macos")]
use macos::full_path;

/// The game process `pid` is, if it is one the app knows (the table, or Steam's library):
/// what the overlay asks about the window in front. Windows only.
#[cfg(target_os = "windows")]
pub fn game_of_process(pid: u32) -> Option<String> {
    let path = full_path(pid)?;
    find_game(std::iter::once(path.as_str()))
}

/// A program's executable as the overlay's rules name it: the file's name, in lowercase
/// (`C:\Games\WoW\Wow.exe` is "wow.exe").
pub fn exe_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).trim().to_lowercase()
}

/// What process `pid` is, for the overlay's rules: the game the app knows it as, if any,
/// and its executable's name ([`exe_name`]). None when the system doesn't tell (a
/// program run as administrator, another user's process).
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub fn process_identity(pid: u32) -> Option<(Option<String>, String)> {
    let path = full_path(pid)?;
    Some((find_game(std::iter::once(path.as_str())), exe_name(&path)))
}

/// Linux: from `/proc`. A Windows game run by Wine or Proton is named by its own
/// `.exe`, not by Wine's loader.
#[cfg(target_os = "linux")]
pub fn process_identity(pid: u32) -> Option<(Option<String>, String)> {
    let (exe, first) = linux::program(pid)?;
    Some(linux::identity(exe.as_deref(), first.as_deref()))
}

/// Elsewhere there is no overlay to ask.
#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
pub fn process_identity(_pid: u32) -> Option<(Option<String>, String)> {
    None
}

/// A program with a window open, to choose from when adding a rule of the overlay.
#[derive(Debug, Clone, PartialEq)]
pub struct AppWindow {
    /// [`exe_name`] of its program.
    pub exe: String,
    /// Its window's title.
    pub title: String,
    /// The game the app knows it as, if any.
    pub game: Option<String>,
}

/// The programs with a window open now, one entry each (its biggest window), other than
/// this app: what "add a game or program" lists. Windows, Linux under X11 and macOS
/// (there every program of the Dock, with or without a window); empty elsewhere.
pub fn open_windows() -> Vec<AppWindow> {
    #[cfg(target_os = "windows")]
    let found = windows_open();
    #[cfg(target_os = "linux")]
    let found = linux::windows();
    #[cfg(target_os = "macos")]
    let found = macos::programs();
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    let found: Vec<(u32, i64, String)> = Vec::new();
    choose_windows(found, std::process::id(), process_identity)
}

/// One entry per program from its windows (process, area, title): the biggest window
/// of each, games first and then by title. This app (`me`) is left out, and so is any
/// other copy of it running.
fn choose_windows(mut found: Vec<(u32, i64, String)>, me: u32, identity: impl Fn(u32) -> Option<(Option<String>, String)>) -> Vec<AppWindow> {
    let ours = identity(me).map(|(_, exe)| exe).unwrap_or_default();
    // The biggest window of each program first, so that is the one kept.
    found.sort_by(|a, b| b.1.cmp(&a.1));
    let mut out: Vec<AppWindow> = Vec::new();
    for (pid, _, title) in found {
        if pid == me {
            continue;
        }
        let Some((game, exe)) = identity(pid) else { continue };
        if !exe.is_empty() && exe != ours && !out.iter().any(|w| w.exe == exe) {
            out.push(AppWindow { exe, title, game });
        }
    }
    out.sort_by(|a, b| (a.game.is_none(), a.title.to_lowercase()).cmp(&(b.game.is_none(), b.title.to_lowercase())));
    out
}

/// (process, area, title) of each window a person would call "a window".
#[cfg(target_os = "windows")]
fn windows_open() -> Vec<(u32, i64, String)> {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
        IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WS_EX_TOOLWINDOW,
    };
    // (pid, area, title) of each window a person would call "a window".
    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the list below, alive for the whole EnumWindows call; the
        // window calls only read.
        let found = &mut *(data as *mut Vec<(u32, i64, String)>);
        if IsWindowVisible(hwnd) == 0 || !GetWindow(hwnd, GW_OWNER).is_null() || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0 {
            return 1;
        }
        // Store apps keep hidden ("cloaked") windows that still count as visible.
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut _, 4);
        let len = GetWindowTextLengthW(hwnd);
        if cloaked != 0 || len <= 0 {
            return 1;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut r);
        let area = (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if area > 0 && pid != 0 {
            found.push((pid, area, String::from_utf16_lossy(&buf[..n.max(0) as usize])));
        }
        1
    }
    let mut found: Vec<(u32, i64, String)> = Vec::new();
    // SAFETY: the callback only touches `found` through the pointer, during the call.
    unsafe {
        EnumWindows(Some(visit), &mut found as *mut Vec<(u32, i64, String)> as LPARAM);
    }
    found
}

/// Which game, if any, is running right now?
pub fn current_game() -> Option<String> {
    current_game_in(&running_processes())
}

/// The window of `game` (as [`current_game`] names it), to share it at
/// once: its biggest visible top-level window with a title, as the share
/// source id (the HWND, what the capturer lists) and title. Windows only.
#[cfg(target_os = "windows")]
pub fn game_window(game: &str) -> Option<(u64, String)> {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindow, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
        IsWindowVisible, GW_OWNER,
    };
    let pids: Vec<u32> = windows::running_processes_with_ids()
        .into_iter()
        .filter(|(_, path)| find_game(std::iter::once(path.as_str())).as_deref() == Some(game))
        .map(|(pid, _)| pid)
        .collect();
    if pids.is_empty() {
        return None;
    }
    struct Search {
        pids: Vec<u32>,
        best: Option<(i64, u64, String)>,
    }
    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the `Search` below, alive for the whole
        // EnumWindows call; the window calls only read.
        let s = &mut *(data as *mut Search);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if !s.pids.contains(&pid) || IsWindowVisible(hwnd) == 0 || !GetWindow(hwnd, GW_OWNER).is_null() {
            return 1;
        }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return 1;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut r);
        let area = (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
        if s.best.as_ref().is_none_or(|(a, _, _)| area > *a) {
            s.best = Some((area, hwnd as usize as u64, title));
        }
        1
    }
    let mut search = Search { pids, best: None };
    // SAFETY: the callback only touches `search` through the pointer, during the call.
    unsafe {
        EnumWindows(Some(visit), &mut search as *mut Search as LPARAM);
    }
    search.best.map(|(_, id, title)| (id, title))
}

/// Elsewhere the system picker chooses the window.
#[cfg(not(target_os = "windows"))]
pub fn game_window(_game: &str) -> Option<(u64, String)> {
    None
}

/// [`current_game`] over a process list already taken.
pub fn current_game_in(processes: &[String]) -> Option<String> {
    find_game(processes.iter().map(|s| s.as_str()))
}

#[cfg(test)]
mod tests {
    use super::shared::{find_game, normalize_process_name, known_games};

    fn n(raw: &str) -> String {
        normalize_process_name(raw)
    }

    #[test]
    fn the_programs_to_choose_from_are_one_each_games_first_without_this_app() {
        use super::{choose_windows, AppWindow};
        let identity = |pid: u32| match pid {
            1 => Some((None, "dissonance".to_string())),
            2 => Some((None, "dissonance".to_string())), // another copy of the app
            3 => Some((None, "editor".to_string())),
            4 => Some((Some("Hades".to_string()), "hades.exe".to_string())),
            5 => Some((None, String::new())), // nothing told about it
            _ => None,
        };
        let found = vec![
            (1, 900, "Dissonance".to_string()),
            (2, 900, "Dissonance".to_string()),
            (3, 100, "Editor: small".to_string()),
            (3, 500, "Editor: big".to_string()),
            (4, 800, "Hades".to_string()),
            (5, 800, "Unknown".to_string()),
            (9, 800, "Gone".to_string()),
        ];
        assert_eq!(
            choose_windows(found, 1, identity),
            vec![
                AppWindow { exe: "hades.exe".into(), title: "Hades".into(), game: Some("Hades".into()) },
                AppWindow { exe: "editor".into(), title: "Editor: big".into(), game: None },
            ]
        );
    }

    #[test]
    fn a_programs_executable_is_named_by_its_file_in_lowercase() {
        use super::exe_name;
        assert_eq!(exe_name("C:\\Games\\World of Warcraft\\_retail_\\Wow.exe"), "wow.exe");
        assert_eq!(exe_name("/usr/bin/Some-Game"), "some-game");
        assert_eq!(exe_name("notepad.EXE "), "notepad.exe");
        assert_eq!(exe_name(""), "");
    }

    #[test]
    fn normalizes_executable_names() {
        // Windows paths with backslashes.
        assert_eq!(n("C:\\Games\\Steam\\cs2.exe"), "cs2");
        // macOS bundles.
        assert_eq!(n("/Applications/Minecraft.app"), "minecraft");
        // Case and whitespace insensitive.
        assert_eq!(n("  Dota2.EXE "), "dota2");
        assert_eq!(n("RustClient.exe"), "rustclient");
    }

    #[test]
    fn normalizes_invalid_input() {
        assert_eq!(n(""), "");
    }

    #[test]
    fn finds_known_games_in_process_list() {
        assert_eq!(find_game(["chrome.exe", "cs2"]).as_deref(), Some("Counter-Strike 2"));
        assert_eq!(find_game(["/usr/bin/java", "minecraft"]).as_deref(), Some("Minecraft"));

        // Multiple known games: deterministic.
        assert_eq!(
            find_game(["dota2", "leagueclient"]).as_deref(),
            Some(known_games("dota2").unwrap())
        );
    }

    #[test]
    fn aion2_and_steam_library_games() {
        use super::shared::steam_game_of;
        assert_eq!(find_game(["aion2.exe"]).as_deref(), Some("AION 2"));
        // Any Steam-library game, named after its install folder.
        assert_eq!(
            find_game([r"D:\SteamLibrary\steamapps\common\Hades II\Hades2.exe"]).as_deref(),
            Some("Hades II")
        );
        assert_eq!(
            find_game(["/home/p/.steam/steam/steamapps/common/Factorio/bin/x64/factorio"]).as_deref(),
            Some("Factorio")
        );
        // The curated name wins over the folder.
        assert_eq!(
            find_game([r"C:\Steam\steamapps\common\Counter-Strike Global Offensive\cs2.exe"]).as_deref(),
            Some("Counter-Strike 2")
        );
        // Tools under the library are not games; bare folders match nothing.
        assert_eq!(steam_game_of(r"C:\Steam\steamapps\common\SteamVRinrserver.exe"), None);
        assert_eq!(steam_game_of(r"C:\Steam\steamapps\common\Hades II"), None);
        assert_eq!(steam_game_of(r"C:\Program Files\AION2ion2.exe"), None);
    }

    #[test]
    fn no_match_for_unknown_apps() {
        assert_eq!(find_game(["chrome.exe"]), None);
        assert_eq!(find_game(["code", "explorer"]), None);
        assert_eq!(find_game(Vec::<&str>::new()), None);
    }

    #[test]
    fn generic_process_names_ignored() {
        // `javaw` is mapped to null in the table — never reported.
        assert_eq!(find_game(["javaw"]), None);
    }

    #[test]
    fn prototype_pollution_names_never_reported() {
        assert_eq!(
            find_game(["constructor", "__proto__", "toString"]),
            None
        );
    }

    #[test]
    fn table_has_expected_entries() {
        assert_eq!(known_games("cs2"), Some("Counter-Strike 2"));
        assert_eq!(known_games("valorant"), Some("VALORANT"));
        assert_eq!(known_games("rust"), Some("Rust"));
        assert_eq!(known_games("not_a_game"), None);
    }
}
