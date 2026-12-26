//! "Start with system": the HKCU Run key on Windows, a LaunchAgent on
//! macOS, an autostart `.desktop` entry on Linux (auto-launch).

fn launcher() -> anyhow::Result<auto_launch::AutoLaunch> {
    let exe = std::env::current_exe()?;
    let mut builder = auto_launch::AutoLaunchBuilder::new();
    builder.set_app_name("Dissonance").set_app_path(&run_path(&exe.to_string_lossy()));
    #[cfg(target_os = "macos")]
    builder.set_use_launch_agent(true);
    Ok(builder.build()?)
}

pub fn supported() -> bool {
    auto_launch::AutoLaunch::is_support()
}

pub fn is_enabled() -> bool {
    launcher().and_then(|l| Ok(l.is_enabled()?)).unwrap_or(false)
}

/// The program as the Run value names it. Windows reads an unquoted path with spaces
/// (`C:\Users\Ana Maria\…`) piece by piece, trying `C:\Users\Ana.exe` first; quoted,
/// it is only the app. auto-launch writes what it is given, and only checks that the value
/// is there, so quoting changes nothing for it. Elsewhere the path goes into a `.desktop`
/// entry or a LaunchAgent, as it is.
fn run_path(exe: &str) -> String {
    if cfg!(windows) { format!("\"{exe}\"") } else { exe.to_string() }
}

/// Rewrites a Run value made before the path was quoted (by this app or its installer), once
/// at start. Nothing when autostart is off.
pub fn requote() {
    if cfg!(windows) && is_enabled() {
        if let Err(e) = set(true) {
            tracing::warn!("autostart: could not rewrite the Run value: {e}");
        }
    }
}

pub fn set(on: bool) -> anyhow::Result<()> {
    let l = launcher()?;
    if on {
        l.enable()?;
    } else {
        l.disable()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_windows_run_value_quotes_the_path() {
        let path = super::run_path(r"C:\Users\Ana Maria\AppData\Local\Programs\Dissonance\Dissonance.exe");
        if cfg!(windows) {
            assert_eq!(path, r#""C:\Users\Ana Maria\AppData\Local\Programs\Dissonance\Dissonance.exe""#);
        } else {
            assert!(!path.starts_with('"'));
        }
    }
}
