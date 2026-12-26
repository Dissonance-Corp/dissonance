//! Problem reports for testers: one text file with build/OS/app state,
//! devices, settings (no secrets) and the recent log, ready to attach to an
//! issue or send to whoever runs the server.

use crate::store::Store;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

const LOG_FILE: &str = "dissonance.log";
const LOG_MAX: u64 = 5 * 1024 * 1024;
const REPORT_LOG_LINES: usize = 400;

pub fn log_path() -> anyhow::Result<PathBuf> {
    Ok(crate::config::log_dir()?.join(LOG_FILE))
}

/// Opens (appending) the log file, rotating it to `.old` past 5 MB.
pub fn open_log_file() -> Option<std::fs::File> {
    let path = log_path().ok()?;
    std::fs::create_dir_all(path.parent()?).ok()?;
    // What an earlier version wrote there, before this one adds to it.
    scrub_log(&path);
    scrub_log(&path.with_extension("log.old"));
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > LOG_MAX) {
        let _ = std::fs::rename(&path, path.with_extension("log.old"));
    }
    std::fs::OpenOptions::new().create(true).append(true).open(&path).ok()
}

/// Up to 0.25.0 a command dropped while the connection was down was logged whole, and a
/// command carries what the person typed: message text, passwords, the recovery key of the
/// encrypted backup. `Cmd`'s `Debug` prints only its name now; this is the start of those lines.
const DROPPED: &str = "dropping command while disconnected: ";

/// A dropped-command line with what the command carried cut off, leaving its name. Any other
/// line, and a line that already holds only the name, comes back as it is.
fn cut_dropped(line: &str) -> std::borrow::Cow<'_, str> {
    let Some(at) = line.find(DROPPED) else { return line.into() };
    let command = &line[at + DROPPED.len()..];
    let name = command.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(command.len());
    if command[name..].trim().is_empty() {
        return line.into();
    }
    format!("{}{} [contents removed]", &line[..at + DROPPED.len()], &command[..name]).into()
}

/// Rewrites a log file without what dropped commands carried (`cut_dropped`), once: a file
/// with nothing to cut is not touched. Best effort; a file that is not there is fine.
fn scrub_log(path: &std::path::Path) {
    let Ok(bytes) = std::fs::read(path) else { return };
    let text = String::from_utf8_lossy(&bytes);
    if !text.contains(DROPPED) {
        return;
    }
    let mut changed = false;
    let mut clean = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let cut = cut_dropped(body);
        changed |= matches!(cut, std::borrow::Cow::Owned(_));
        clean.push_str(&cut);
        clean.push_str(&line[body.len()..]);
    }
    if changed {
        let _ = std::fs::write(path, clean);
    }
}

/// Names whose value is masked wherever a line carries them, in the shapes a log line has:
/// a URL (`name=value`), JSON (`"name":"value"`) and a Rust debug print (`name: "value"`,
/// `name: Some("value")`).
const NAMED: [&str; 5] = ["code_verifier", "password", "recovery_key", "recoveryKey", "passphrase"];

/// Markers that already end where the value starts.
const PREFIXES: [&str; 4] = ["token=", "token\":\"", "Bearer ", "code="];

/// Masks anything secret that could have reached a log line: tokens, sign-in codes,
/// passwords, the backup's recovery key, a channel's passphrase, and what a dropped command
/// carried (`cut_dropped`).
pub fn redact(line: &str) -> String {
    let line = cut_dropped(line);
    let mut out = String::with_capacity(line.len());
    let mut rest: &str = &line;
    while let Some((i, m, named)) = PREFIXES
        .iter()
        .map(|m| (*m, false))
        .chain(NAMED.iter().map(|m| (*m, true)))
        .filter_map(|(m, named)| rest.find(m).map(|i| (i, m, named)))
        .min_by_key(|(i, _, _)| *i)
    {
        out.push_str(&rest[..i + m.len()]);
        rest = &rest[i + m.len()..];
        let (keep, value) = if named { named_value(rest) } else { (0, token_len(rest)) };
        out.push_str(&rest[..keep]);
        if value > 0 {
            out.push_str("[redacted]");
        }
        rest = &rest[keep + value..];
    }
    out.push_str(rest);
    out
}

// How much of `rest` is a token-like value.
fn token_len(rest: &str) -> usize {
    rest.find(|c: char| !(c.is_ascii_alphanumeric() || "-_.=:\"".contains(c))).unwrap_or(rest.len())
}

// After a name: `(what to keep, how much to mask)`. The value follows `:` or `=` (through an
// optional closing quote of the name, spaces and `Some(`); without one, the name was only a
// word in a sentence and nothing is masked. A quoted value runs to its closing quote, spaces
// and all; a bare one to the next space or separator.
fn named_value(rest: &str) -> (usize, usize) {
    let mut at = 0;
    let skip = |at: &mut usize, what: &str| {
        let found = rest[*at..].starts_with(what);
        if found {
            *at += what.len();
        }
        found
    };
    skip(&mut at, "\"");
    while skip(&mut at, " ") {}
    if !(skip(&mut at, ":") || skip(&mut at, "=")) {
        return (0, 0);
    }
    while skip(&mut at, " ") {}
    skip(&mut at, "Some(");
    let value = &rest[at..];
    let len = match value.chars().next() {
        Some(quote @ ('"' | '\'')) => {
            at += 1;
            let value = &rest[at..];
            let mut escaped = false;
            value
                .find(|c: char| {
                    let ends = c == quote && !escaped;
                    escaped = c == '\\' && !escaped;
                    ends
                })
                .unwrap_or(value.len())
        }
        _ => value.find(|c: char| c.is_whitespace() || "&,)}\"'".contains(c)).unwrap_or(value.len()),
    };
    (at, len)
}

fn tail(path: &std::path::Path, lines: usize) -> String {
    let Ok(mut f) = std::fs::File::open(path) else { return "(no log file)".into() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(256 * 1024)));
    let mut buf = String::new();
    let _ = f.read_to_string(&mut buf);
    let all: Vec<&str> = buf.lines().collect();
    all[all.len().saturating_sub(lines)..]
        .iter()
        .map(|l| redact(l))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Writes a report next to received call files and returns its path.
/// `build` is the UI's version label; `notes` is what the tester typed.
pub fn write_report(store: &Store, build: &str, notes: &str) -> anyhow::Result<PathBuf> {
    use std::fmt::Write;
    let mut r = String::new();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let os = os_info::get();
    let _ = writeln!(r, "Dissonance problem report");
    let _ = writeln!(r, "=========================");
    let _ = writeln!(r, "build:    {build}");
    let _ = writeln!(r, "os:       {os} ({})", std::env::consts::ARCH);
    let _ = writeln!(r, "unix time: {now}");
    let _ = writeln!(r, "profile:  {}", crate::config::profile().unwrap_or_else(|| "default".into()));
    let _ = writeln!(r, "session:  {}", if std::env::var_os("WAYLAND_DISPLAY").is_some() { "wayland" } else { "x11/other" });
    let _ = writeln!(r, "\n## What happened\n{}", if notes.trim().is_empty() { "(no description)" } else { notes.trim() });

    let _ = writeln!(r, "\n## App state");
    let _ = writeln!(r, "server:     {}", store.base_url().unwrap_or_default());
    let _ = writeln!(r, "connection: {:?}", store.conn());
    let _ = writeln!(r, "signed in:  {}", store.me().map(|m| format!("yes (role {})", m.role)).unwrap_or_else(|| "no".into()));
    match store.voice_session() {
        Some(v) => {
            let _ = writeln!(
                r,
                "voice:      in call (link {:?}, muted {}, deafened {}, encrypted {}, screen {:?}, camera {:?}, {} members)",
                v.link,
                v.muted,
                v.deafened,
                v.encrypted,
                v.screen_share,
                v.camera,
                store.voice_members().len()
            );
            let _ = writeln!(r, "mic:        {}", crate::voice::mic_report());
        }
        None => {
            let _ = writeln!(r, "voice:      not in a call");
        }
    }

    let _ = writeln!(r, "\n## Devices");
    let (ins, outs) = crate::audio::list_devices();
    for d in &ins {
        let _ = writeln!(r, "mic:     {}", d.name);
    }
    for d in &outs {
        let _ = writeln!(r, "speaker: {}", d.name);
    }
    for c in crate::media::list_cameras() {
        let _ = writeln!(r, "camera:  {}", c.name);
    }

    let _ = writeln!(r, "\n## Settings (no secrets)");
    let cfg = crate::config::Config::load();
    let a = &cfg.audio;
    let _ = writeln!(r, "voice quality: {:?}", cfg.voice_quality);
    let _ = writeln!(
        r,
        "audio: in={:?} out={:?} gain={} volume={} aec={} noise={:?} agc={} per-user volumes={}",
        a.input_device, a.output_device, a.input_gain, a.output_volume,
        a.echo_cancellation, a.noise_mode(), a.auto_gain_control, a.user_volumes.len()
    );
    let _ = writeln!(r, "appearance: {:?}", cfg.appearance);
    let _ = writeln!(r, "encrypted channels: {}", cfg.e2ee_channels.len());

    let _ = writeln!(r, "\n## Recent log (last {REPORT_LOG_LINES} lines, tokens redacted)");
    let _ = writeln!(r, "{}", tail(&log_path()?, REPORT_LOG_LINES));

    let dir = crate::room_data::download_dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("dissonance-report-{now}.txt"));
    std::fs::write(&path, r)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::{cut_dropped, redact, scrub_log};

    #[test]
    fn redacts_tokens_and_codes() {
        assert_eq!(redact("GET /x?token=abc123&y=1"), "GET /x?token=[redacted]&y=1");
        assert_eq!(redact("Authorization: Bearer eyJhbGc.def"), "Authorization: Bearer [redacted]");
        assert_eq!(redact(r#"{"token":"AbC_-1"}"#), r#"{"token":"[redacted]}"#);
        assert_eq!(redact("plain line"), "plain line");
        assert!(!redact("callback?code=SECRET123&state=s").contains("SECRET123"));
    }

    #[test]
    fn redacts_named_secrets_in_the_shapes_a_log_line_has() {
        // A Rust debug print, with spaces inside the value.
        assert_eq!(redact(r#"OpenBackup { recovery_key: "ABCD EFGH-1234" }"#), r#"OpenBackup { recovery_key: "[redacted]" }"#);
        assert_eq!(redact(r#"passphrase: Some("correct horse battery") }"#), r#"passphrase: Some("[redacted]") }"#);
        assert_eq!(redact(r#"password: "p4ss w0rd", next: 1"#), r#"password: "[redacted]", next: 1"#);
        // An escaped quote does not end the value early.
        assert_eq!(redact(r#"password: "a\"b c" }"#), r#"password: "[redacted]" }"#);
        // JSON and a URL.
        assert_eq!(redact(r#"{"password":"hunter2","x":1}"#), r#"{"password":"[redacted]","x":1}"#);
        assert_eq!(redact(r#"{"recoveryKey": "AB-CD"}"#), r#"{"recoveryKey": "[redacted]"}"#);
        assert_eq!(redact("/x?code_verifier=abc.DEF&y=1"), "/x?code_verifier=[redacted]&y=1");
        // The word in a sentence is left alone.
        assert_eq!(redact("wrong password for ana"), "wrong password for ana");
        assert_eq!(redact("passphrase missing"), "passphrase missing");
    }

    const OLD: &str = r#"2026-11-20T10:00:00Z DEBUG dissonance_core::session: dropping command while disconnected: OpenBackup { recovery_key: "ZEBRA-KEY" }"#;

    #[test]
    fn a_dropped_command_keeps_its_name_and_loses_what_it_carried() {
        let cut = cut_dropped(OLD);
        assert_eq!(cut, "2026-11-20T10:00:00Z DEBUG dissonance_core::session: dropping command while disconnected: OpenBackup [contents removed]");
        // Message text has no name to look for: the whole command goes.
        let send = r#"x: dropping command while disconnected: Send { text: "ZEBRA segredo" }"#;
        assert!(!cut_dropped(send).contains("ZEBRA"));
        assert!(!cut_dropped(r#"x: dropping command while disconnected: SendTo("ZEBRA")"#).contains("ZEBRA"));
        // As it is written now, and any other line: untouched.
        let now = "x: dropping command while disconnected: OpenBackup";
        assert!(matches!(cut_dropped(now), std::borrow::Cow::Borrowed(_)));
        assert!(matches!(cut_dropped("x: connected"), std::borrow::Cow::Borrowed(_)));
        // The report goes through the same cut.
        assert!(!redact(send).contains("ZEBRA"));
    }

    #[test]
    fn an_old_log_file_is_scrubbed_once_and_otherwise_left_alone() {
        let dir = std::env::temp_dir().join(format!("dissonance-scrub-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("dissonance.log");

        let before = format!("first line\r\n{OLD}\nlast line, no newline");
        std::fs::write(&path, &before).unwrap();
        scrub_log(&path);
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(!after.contains("ZEBRA"));
        assert_eq!(
            after,
            "first line\r\n2026-11-20T10:00:00Z DEBUG dissonance_core::session: dropping command while disconnected: OpenBackup [contents removed]\nlast line, no newline"
        );

        // Nothing left to cut: the file is not written again.
        let clean = "a\nx: dropping command while disconnected: Send\nb\n";
        std::fs::write(&path, clean).unwrap();
        let stamp = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        scrub_log(&path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), clean);
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), stamp);

        // A file that is not there is fine.
        scrub_log(&dir.join("missing.log"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
