//! Single-instance lock and deep-link forwarding.
//!
//! - `std::fs::File::try_lock` on a data-dir lockfile prevents a second full
//!   instance (flock on unix, LockFileEx on Windows) — no extra deps.
//! - A second launch forwards a message to the running app over a Unix
//!   datagram socket and exits immediately. On Windows the same goes over a
//!   named pipe. (macOS still has no channel: cold-launch restarts only.)
//! - The message is [`OPEN_URL`], or the `dissonance://` link the system
//!   started the second launch with. Either way it brings the running window
//!   back (it may be hidden in the tray), and that is all it does.
//! - No link carries anything the app acts on. `dissonance://auth?token=…`
//!   used to sign the app in with the token in the link: any web page could
//!   put the app in an account of its choosing and drop the person's own
//!   session. Sign-in ends on the loopback listener of [`crate::login`], which
//!   only takes the answer to a request this app made.

use crate::cmd::Cmd;
use tokio::sync::mpsc::UnboundedSender as Tx;

/// What a second launch without a deep link sends: "show yourself".
pub const OPEN_URL: &str = "dissonance://open";

/// Turns a forwarded message into the running instance's command: the window comes up,
/// whatever the link says after the scheme. Anything else is ignored.
fn forwarded(url: &str, cmd_tx: &Tx<Cmd>) {
    if url.trim().starts_with("dissonance://") {
        tracing::info!("second launch asked for the window");
        let _ = cmd_tx.send(Cmd::ShowWindow);
    }
}

pub struct SingleInstance {
    /// Held for the process lifetime; the OS lock releases on close.
    _lock: std::fs::File,
}

#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    #[error("another Dissonance instance is already running")]
    AlreadyRunning,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Acquire the process lock.
pub fn acquire() -> Result<SingleInstance, StartupError> {
    let dir = crate::config::data_dir().map_err(|e| {
        StartupError::Io(std::io::Error::other(format!("data dir unavailable: {e}")))
    })?;
    let path = dir.join("dissonance.lock");
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)?;
    match file.try_lock() {
        Ok(()) => Ok(SingleInstance { _lock: file }),
        Err(std::fs::TryLockError::WouldBlock) => Err(StartupError::AlreadyRunning),
        Err(std::fs::TryLockError::Error(e)) => Err(StartupError::Io(e)),
    }
}

#[cfg(unix)]
const SOCKET_NAME: &str = "deep_link.sock";

#[cfg(unix)]
fn socket_path() -> anyhow::Result<std::path::PathBuf> {
    Ok(crate::config::data_dir()?.join(SOCKET_NAME))
}

/// Deliver a deep link to a live instance, if any.
/// Ok(true) = delivered; Ok(false) = no listener (caller starts fresh); Err = failure.
#[cfg(unix)]
pub async fn forward_deep_link(url: &str) -> anyhow::Result<bool> {
    use std::os::unix::net::UnixDatagram;
    let path = socket_path()?;
    let socket = UnixDatagram::unbound()?;
    match socket.connect(&path) {
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound
            ) =>
        {
            return Ok(false)
        }
        Err(_) => return Ok(false),
        Ok(()) => {}
    }
    socket.send(url.as_bytes())?;
    Ok(true)
}

#[cfg(windows)]
fn pipe_name() -> String {
    format!(r"\\.\pipe\{}", crate::config::instance_name())
}

/// Named pipe: the client writes the URL and hangs up.
#[cfg(windows)]
pub async fn forward_deep_link(url: &str) -> anyhow::Result<bool> {
    use tokio::io::AsyncWriteExt;
    use tokio::net::windows::named_pipe::ClientOptions;
    let name = pipe_name();
    let mut client = None;
    for _ in 0..10 {
        match ClientOptions::new().open(&name) {
            Ok(c) => {
                client = Some(c);
                break;
            }
            // No listener at all.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            // Busy with another client: it reopens right away.
            Err(_) => tokio::time::sleep(std::time::Duration::from_millis(50)).await,
        }
    }
    let Some(mut client) = client else { return Ok(false) };
    client.write_all(url.as_bytes()).await?;
    client.shutdown().await?;
    Ok(true)
}

#[cfg(not(any(unix, windows)))]
pub async fn forward_deep_link(_url: &str) -> anyhow::Result<bool> {
    Ok(false)
}

/// Loop that merges forwarded deep links into the shared command stream.
#[cfg(unix)]
pub async fn listen_deep_links(cmd_tx: Tx<Cmd>) {
    let path = match socket_path() {
        Ok(p) => p,
        Err(_) => return,
    };
    let _ = std::fs::remove_file(&path);
    let socket = match tokio::net::UnixDatagram::bind(&path) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("deep-link socket unavailable: {e}");
            return;
        }
    };
    let mut buf = [0u8; 4096];
    loop {
        match socket.recv_from(&mut buf).await {
            Ok((n, _)) => {
                let url = String::from_utf8_lossy(&buf[..n]).into_owned();
                forwarded(&url, &cmd_tx);
            }
            Err(e) => {
                tracing::warn!("deep-link socket error: {e}");
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
        }
    }
}

#[cfg(windows)]
pub async fn listen_deep_links(cmd_tx: Tx<Cmd>) {
    use tokio::io::AsyncReadExt;
    use tokio::net::windows::named_pipe::ServerOptions;
    let name = pipe_name();
    let mut server = match ServerOptions::new().first_pipe_instance(true).create(&name) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("instance pipe unavailable: {e}");
            return;
        }
    };
    loop {
        if let Err(e) = server.connect().await {
            tracing::warn!("instance pipe error: {e}");
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            continue;
        }
        let mut connected = server;
        // The next client needs its own instance before this one is read.
        server = match ServerOptions::new().create(&name) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!("instance pipe error: {e}");
                return;
            }
        };
        let mut buf = Vec::new();
        let _ = connected.read_to_end(&mut buf).await;
        forwarded(&String::from_utf8_lossy(&buf), &cmd_tx);
    }
}

#[cfg(not(any(unix, windows)))]
pub async fn listen_deep_links(_cmd_tx: Tx<Cmd>) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(url: &str) -> Vec<Cmd> {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        forwarded(url, &tx);
        drop(tx);
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    #[test]
    fn a_link_only_brings_the_window_up() {
        for url in [OPEN_URL, " dissonance://open\n", "dissonance://invite/abc"] {
            assert!(matches!(sent(url)[..], [Cmd::ShowWindow]), "{url}");
        }
    }

    // It used to sign the app in with the token in the link, and end the session it had.
    #[test]
    fn a_link_with_a_token_does_not_sign_in_or_out() {
        for url in [
            "dissonance://auth?token=attacker-token&userId=9f3",
            "dissonance://auth/?token=x",
            "dissonance://auth?error=any+text+on+screen",
        ] {
            assert!(matches!(sent(url)[..], [Cmd::ShowWindow]), "{url}");
        }
    }

    #[test]
    fn what_is_not_a_link_of_the_app_is_ignored() {
        for url in ["", "https://example.com/dissonance://auth?token=x", "auth?token=x", "DISSONANCE"] {
            assert!(sent(url).is_empty(), "{url}");
        }
    }
}
