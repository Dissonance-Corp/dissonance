//! Native Linux process enumeration: reads `/proc` directly (no subprocess).

/// Executable paths (or `comm` names) of all user-visible processes. The
/// full `exe` path comes first when readable — the Steam-library heuristic
/// needs it; `comm` (15 chars, always readable) is the fallback. Kernel
/// threads resolve to bracketed comm entries that simply never match.
pub fn running_processes() -> Vec<String> {
    let mut out = Vec::with_capacity(256);
    let Ok(procs) = std::fs::read_dir("/proc") else {
        return out;
    };
    for entry in procs.flatten() {
        // Only numeric dirs are processes.
        if entry.file_name().to_string_lossy().chars().any(|c| !c.is_ascii_digit()) {
            continue;
        }
        let name = std::fs::read_link(entry.path().join("exe"))
            .ok()
            .map(|p| p.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                std::fs::read_to_string(entry.path().join("comm")).ok().map(|s| s.trim().to_string())
            });
        if let Some(name) = name {
            if !name.is_empty() {
                out.push(name);
            }
        }
    }
    out
}

/// The executable of process `pid` and the first word of its command line, as far as
/// `/proc` tells. None when it tells neither (the process is gone, or isn't ours to read).
pub(super) fn program(pid: u32) -> Option<(Option<String>, Option<String>)> {
    let dir = std::path::Path::new("/proc").join(pid.to_string());
    let exe = std::fs::read_link(dir.join("exe")).ok().map(|p| p.to_string_lossy().into_owned()).filter(|s| !s.is_empty());
    let first = std::fs::read(dir.join("cmdline"))
        .ok()
        .and_then(|bytes| bytes.split(|b| *b == 0).next().map(|word| String::from_utf8_lossy(word).into_owned()))
        .filter(|s| !s.is_empty());
    (exe.is_some() || first.is_some()).then_some((exe, first))
}

/// The game a process is, if the app knows it, and the name its program goes by in the
/// overlay's rules. A Windows program run by Wine or Proton is a process of Wine's
/// loader whose command line starts with the program's own path: that `.exe` is its
/// name, and where the game is looked for first.
pub(super) fn identity(exe: Option<&str>, first: Option<&str>) -> (Option<String>, String) {
    // A program replaced on disk while it runs (an update) says so after its path.
    let exe = exe.map(|e| e.strip_suffix(" (deleted)").unwrap_or(e));
    let windows_program = first.filter(|word| word.to_lowercase().ends_with(".exe"));
    let game = super::find_game([windows_program, exe, first].into_iter().flatten());
    let named = windows_program.or(exe).or(first).unwrap_or_default();
    (game, super::exe_name(named))
}

/// The windows the window manager lists, under X11: (process, area, title) each. Those
/// kept off the taskbar are left out, like those with no title or no process known
/// (the X server tells it from the program's connection; a program's own word,
/// `_NET_WM_PID`, is the fallback). Empty without an X server to ask.
pub(super) fn windows() -> Vec<(u32, i64, String)> {
    use x11rb::connection::Connection;
    use x11rb::protocol::res::{ClientIdMask, ClientIdSpec, ConnectionExt as _};
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    let Ok((conn, screen)) = x11rb::connect(None) else { return Vec::new() };
    let Some(root) = conn.setup().roots.get(screen).map(|s| s.root) else { return Vec::new() };
    let atom = |name: &str| conn.intern_atom(false, name.as_bytes()).ok().and_then(|c| c.reply().ok()).map(|r| r.atom);
    let (Some(list), Some(pid), Some(name), Some(utf8), Some(state), Some(skip)) =
        (atom("_NET_CLIENT_LIST"), atom("_NET_WM_PID"), atom("_NET_WM_NAME"), atom("UTF8_STRING"), atom("_NET_WM_STATE"), atom("_NET_WM_STATE_SKIP_TASKBAR"))
    else {
        return Vec::new();
    };
    let numbers = |win: u32, property: u32, kind: AtomEnum, max: u32| -> Vec<u32> {
        conn.get_property(false, win, property, kind, 0, max).ok().and_then(|c| c.reply().ok()).and_then(|r| r.value32().map(|v| v.collect())).unwrap_or_default()
    };
    let text = |win: u32, property: u32, kind: u32| -> Option<String> {
        let reply = conn.get_property(false, win, property, kind, 0, 256).ok()?.reply().ok()?;
        (reply.value_len > 0).then(|| String::from_utf8_lossy(&reply.value).into_owned())
    };
    let by_server = |win: u32| -> Option<u32> {
        let spec = ClientIdSpec { client: win, mask: ClientIdMask::LOCAL_CLIENT_PID };
        let reply = conn.res_query_client_ids(&[spec]).ok()?.reply().ok()?;
        reply.ids.iter().find_map(|id| id.value.first().copied()).filter(|p| *p != 0)
    };
    let mut found = Vec::new();
    for win in numbers(root, list, AtomEnum::WINDOW, 1024) {
        let Some(process) = by_server(win).or_else(|| numbers(win, pid, AtomEnum::CARDINAL, 1).first().copied()) else { continue };
        if numbers(win, state, AtomEnum::ATOM, 32).contains(&skip) {
            continue;
        }
        // The title as the desktop shows it, or the older property programs without it set.
        let Some(title) = text(win, name, utf8).or_else(|| text(win, AtomEnum::WM_NAME.into(), AtomEnum::STRING.into())).filter(|t| !t.trim().is_empty()) else { continue };
        let Some(geometry) = conn.get_geometry(win).ok().and_then(|c| c.reply().ok()) else { continue };
        let area = geometry.width as i64 * geometry.height as i64;
        if area > 0 && process != 0 {
            found.push((process, area, title));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_named_by_its_file_and_a_wine_game_by_its_own_exe() {
        // A native program.
        assert_eq!(identity(Some("/usr/bin/gimp-2.10"), Some("gimp")), (None, "gimp-2.10".to_string()));
        // A native Steam game: known by its folder in the library.
        let (game, exe) = identity(Some("/home/ana/.steam/steam/steamapps/common/Terraria/Terraria.bin.x86_64"), Some("./Terraria.bin.x86_64"));
        assert_eq!((game.as_deref(), exe.as_str()), (Some("Terraria"), "terraria.bin.x86_64"));
        // A Windows game under Proton: Wine's loader is the process, the game's path starts the command line.
        let (game, exe) = identity(Some("/home/ana/.steam/steam/steamapps/common/Proton 9.0/files/bin/wine64-preloader"), Some(r"Z:\home\ana\.steam\steam\steamapps\common\Hades\x64\Hades.exe"));
        assert_eq!((game.as_deref(), exe.as_str()), (Some("Hades"), "hades.exe"));
        // A program updated while it runs.
        assert_eq!(identity(Some("/opt/app/app (deleted)"), None).1, "app");
        // Only the command line is readable.
        assert_eq!(identity(None, Some("/usr/lib/firefox/firefox")).1, "firefox");
    }

    #[test]
    fn this_process_is_found_in_proc() {
        let (exe, first) = program(std::process::id()).expect("our own process");
        assert!(exe.is_some_and(|e| e.starts_with('/')));
        assert!(first.is_some());
        assert_eq!(program(u32::MAX), None);
    }
}
