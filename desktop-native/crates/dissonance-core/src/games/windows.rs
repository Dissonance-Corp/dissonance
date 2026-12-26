//! Native Windows process enumeration via the Toolhelp32 API (kernel32),
//! compiled with `windows-sys` — no `tasklist` subprocess, no Node.js
//! wrapper. Returns the full executable path when the process lets us ask
//! (the Steam-library heuristic needs it); the base name otherwise.

use windows_sys::Win32::Foundation::{CloseHandle, FALSE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
    TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// Full executable paths (or, failing that, base names) of all running
/// processes.
pub fn running_processes() -> Vec<String> {
    running_processes_with_ids().into_iter().map(|(_, path)| path).collect()
}

/// [`running_processes`] with each process id.
pub fn running_processes_with_ids() -> Vec<(u32, String)> {
    let mut out = Vec::with_capacity(512);

    // SAFETY: CreateToolhelp32Snapshot returns a snapshot handle used
    // immediately and closed before returning. PROCESSENTRY32W is a
    // FFI-sized POD initialized with dwSize before each call as required.
    // Each OpenProcess handle is closed right after the one query.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            return out;
        }

        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        let mut keep_going = Process32FirstW(snapshot, &mut entry) != 0;
        while keep_going {
            // szExeFile is NUL-terminated UTF-16.
            let end = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let stem = String::from_utf16_lossy(&entry.szExeFile[..end]);
            if !stem.is_empty() {
                out.push((entry.th32ProcessID, full_path(entry.th32ProcessID).unwrap_or(stem)));
            }
            keep_going = Process32NextW(snapshot, &mut entry) != 0;
        }

        CloseHandle(snapshot);
    }

    out
}

/// The process's full image path, when it may be asked for.
pub(super) fn full_path(pid: u32) -> Option<String> {
    // SAFETY: the handle is checked, used for one query and closed.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 || len == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}
