//! Native macOS process enumeration via libproc (`proc_listallpids` /
//! `proc_pidpath`) — no `ps` subprocess.

use libproc::libproc::proc_pid::pidpath;
use libproc::processes::{pids_by_type, ProcFilter};
use objc2_app_kit::{NSApplicationActivationPolicy, NSWorkspace};

/// The executable of process `pid`; `None` when the system doesn't tell.
pub fn full_path(pid: u32) -> Option<String> {
    pidpath(i32::try_from(pid).ok()?).ok().filter(|p| !p.is_empty())
}

/// (process, area, name) of each program the Dock shows. By its own name: a window's title
/// needs the Screen Recording permission. No area: one entry a program already.
pub fn programs() -> Vec<(u32, i64, String)> {
    let running = NSWorkspace::sharedWorkspace().runningApplications();
    let shown = running.iter().filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular);
    shown.filter_map(|a| Some((u32::try_from(a.processIdentifier()).ok()?, 0, a.localizedName()?.to_string()))).collect()
}

/// Executable paths of all running processes (the Steam-library heuristic
/// wants the whole path; the known-games table strips it back down).
pub fn running_processes() -> Vec<String> {
    let mut out = Vec::with_capacity(256);
    let pids = pids_by_type(ProcFilter::All).unwrap_or_default();
    for pid in pids {
        // pid 0 (kernel_task) and processes we may not inspect just fail.
        let Ok(pid) = i32::try_from(pid) else { continue };
        if let Ok(path) = pidpath(pid) {
            if !path.is_empty() {
                out.push(path);
            }
        }
    }
    out
}
