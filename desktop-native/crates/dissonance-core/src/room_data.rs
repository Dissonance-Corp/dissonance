//! In-call data over LiveKit data streams: text chat and file transfer.
//!
//! - Chat: text streams on [`CHAT_TOPIC`] (`lk.chat`, the topic LiveKit's
//!   own chat components use, so the web client can join in trivially).
//! - Files: byte streams on [`FILE_TOPIC`], streamed straight to disk under
//!   `Downloads/Dissonance` on receive, with progress both ways. Payloads
//!   travel peer → SFU → peers inside the room's encrypted transport and
//!   never touch the Phoenix backend or any storage service.
//!
//! The draw overlay of the web client (`ScreenShareAnnotation.tsx`) uses
//! raw `publishData` packets with a `dissonance_draw` key; those arrive as
//! `RoomEvent::DataReceived`, a different channel, so nothing collides.

use crate::store::{CallChatBody, CallChatItem, FileState, Store};
use futures_util::StreamExt;
use livekit::data_stream::api::{
    ByteStreamReader, SendByteOptions, SendTextOptions, StreamReader, TextStreamReader,
};
use livekit::prelude::LocalParticipant;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

pub const CHAT_TOPIC: &str = "lk.chat";
pub const FILE_TOPIC: &str = "dissonance.file";

/// Longest chat message we send/accept (characters).
pub const MAX_CHAT_CHARS: usize = 4000;

/// Where received files land (`DISSONANCE_DOWNLOAD_DIR` overrides).
pub fn download_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("DISSONANCE_DOWNLOAD_DIR") {
        return PathBuf::from(dir);
    }
    let base = directories::UserDirs::new()
        .and_then(|u| u.download_dir().map(Path::to_path_buf))
        .or_else(|| crate::config::data_dir().ok())
        .unwrap_or_else(std::env::temp_dir);
    base.join("Dissonance")
}

/// Sender-supplied name → a plain file name that doesn't overwrite anything
/// already in `dir` (`name (1).ext`, …).
pub fn unique_name(dir: &Path, sender_name: &str) -> String {
    let plain = Path::new(sender_name)
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.trim().trim_start_matches('.'))
        .filter(|n| !n.is_empty())
        .unwrap_or("file")
        .to_string();
    if !dir.join(&plain).exists() {
        return plain;
    }
    let (stem, ext) = match plain.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (plain.clone(), String::new()),
    };
    (1..)
        .map(|i| format!("{stem} ({i}){ext}"))
        .find(|n| !dir.join(n).exists())
        .expect("unbounded")
}

/// Sends a chat line; the local echo goes into the store right away.
pub fn send_chat(store: Arc<Store>, local: LocalParticipant, text: String) {
    let text: String = text.trim().chars().take(MAX_CHAT_CHARS).collect();
    if text.is_empty() {
        return;
    }
    tokio::spawn(async move {
        let opts = SendTextOptions::new_with_topic(CHAT_TOPIC);
        match local.send_text(&text, opts).await {
            Ok(info) => store.push_call_chat(CallChatItem {
                id: info.id,
                user_id: local.identity().0.clone(),
                display_name: local.name(),
                mine: true,
                at: SystemTime::now(),
                body: CallChatBody::Text(text),
            }),
            Err(e) => store.emit(crate::cmd::CoreEvent::Toast {
                message: crate::text::tr("core.callChatNotSent", "call chat not sent: {error}", &[("error", &e.to_string())]),
            }),
        }
    });
}

/// Streams `path` to everyone in the room, tracking progress in the store.
pub fn send_file(store: Arc<Store>, local: LocalParticipant, path: PathBuf) {
    tokio::spawn(async move {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string();
        let size = tokio::fs::metadata(&path).await.ok().map(|m| m.len());
        let id = uuid::Uuid::new_v4().to_string();
        store.push_call_chat(CallChatItem {
            id: id.clone(),
            user_id: local.identity().0.clone(),
            display_name: local.name(),
            mine: true,
            at: SystemTime::now(),
            body: CallChatBody::File { name: name.clone(), size, progress: 0.0, state: FileState::Sending },
        });
        let progress_store = store.clone();
        let progress_id = id.clone();
        let mime = mime_for(&name);
        let opts = SendByteOptions::new_with_topic(FILE_TOPIC)
            .with_name(name)
            .with_mime_type(mime)
            .with_id(id.clone())
            .with_on_progress(move |p| {
            if let Some(f) = p.percentage() {
                progress_store.update_call_file(&progress_id, Some(f), None);
            }
        });
        match local.send_file(&path, opts).await {
            Ok(_) => store.update_call_file(&id, Some(1.0), Some(FileState::Sent)),
            Err(e) => store.update_call_file(&id, None, Some(FileState::Failed(e.to_string()))),
        }
    });
}

/// Reads one incoming chat stream to completion.
pub fn receive_chat(store: Arc<Store>, reader: TextStreamReader, user_id: String, display_name: String) {
    tokio::spawn(async move {
        let id = reader.info().id.clone();
        match reader.read_all().await {
            Ok(text) => {
                let text: String = text.chars().take(MAX_CHAT_CHARS).collect();
                store.push_call_chat(CallChatItem {
                    id,
                    user_id,
                    display_name,
                    mine: false,
                    at: SystemTime::now(),
                    body: CallChatBody::Text(text),
                });
            }
            Err(e) => tracing::warn!("call chat stream failed: {e}"),
        }
    });
}

/// Streams one incoming file to `download_dir()`, with progress.
pub fn receive_file(store: Arc<Store>, reader: ByteStreamReader, user_id: String, display_name: String) {
    tokio::spawn(async move {
        let info = reader.info().clone();
        let dir = download_dir();
        // Reserve the name atomically (create_new) so two same-named files
        // arriving at once can't pick the same free name.
        let _ = tokio::fs::create_dir_all(&dir).await;
        let mut saved_name = unique_name(&dir, &info.name);
        for _ in 0..100 {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join(&saved_name)) {
                Ok(_) => break,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    saved_name = unique_name(&dir, &info.name);
                }
                Err(_) => break, // surfaces below as a write error
            }
        }
        store.push_call_chat(CallChatItem {
            id: info.id.clone(),
            user_id,
            display_name,
            mine: false,
            at: SystemTime::now(),
            body: CallChatBody::File {
                name: saved_name.clone(),
                size: info.total_length,
                progress: 0.0,
                state: FileState::Receiving,
            },
        });
        if let Err(e) = tokio::fs::create_dir_all(&dir).await {
            store.update_call_file(&info.id, None, Some(FileState::Failed(e.to_string())));
            reader.closer().close();
            return;
        }
        let mut progress = reader.progress_stream();
        let (pstore, pid) = (store.clone(), info.id.clone());
        let ticker = tokio::spawn(async move {
            while let Some(p) = progress.next().await {
                if let Some(f) = p.percentage() {
                    pstore.update_call_file(&pid, Some(f), None);
                }
            }
        });
        let result = reader.write_to_file(Some(&dir), Some(&saved_name)).await;
        ticker.abort();
        match result {
            Ok(path) => {
                tracing::info!("call file saved to {}", path.display());
                store.update_call_file(&info.id, Some(1.0), Some(FileState::Received(path)));
            }
            Err(e) => {
                // Don't leave a truncated file behind.
                let _ = tokio::fs::remove_file(dir.join(&saved_name)).await;
                store.update_call_file(&info.id, None, Some(FileState::Failed(e.to_string())));
            }
        }
    });
}

/// Received files we offer to open directly. Everything else (scripts,
/// executables, `.desktop` launchers, Office macros, …) is only revealed in
/// its folder: a click in the call chat must never run code.
pub fn safe_to_open(path: &Path) -> bool {
    const SAFE: &[&str] = &[
        "png", "jpg", "jpeg", "gif", "webp", "bmp", "avif", "pdf", "txt", "log", "md",
        "csv", "json", "mp3", "ogg", "opus", "flac", "wav", "m4a", "mp4", "webm", "mkv", "mov",
    ];
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| SAFE.contains(&e.to_ascii_lowercase().as_str()))
}

fn mime_for(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "txt" | "log" | "md" => "text/plain",
        "zip" => "application/zip",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_inert_files_open_directly() {
        assert!(safe_to_open(Path::new("/d/photo.JPG")));
        assert!(safe_to_open(Path::new("/d/notes.txt")));
        for bad in ["x.desktop", "x.sh", "x.exe", "x.bat", "x.lnk", "x.docm", "x.AppImage", "x", "x.html", "x.svg"] {
            assert!(!safe_to_open(Path::new(bad)), "{bad}");
        }
    }

    #[test]
    fn unique_names_never_escape_or_overwrite() {
        let dir = std::env::temp_dir().join(format!("dissonance-un-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(unique_name(&dir, "../../etc/passwd"), "passwd");
        assert_eq!(unique_name(&dir, "/abs/x.txt"), "x.txt");
        assert_eq!(unique_name(&dir, ".bashrc"), "bashrc");
        assert_eq!(unique_name(&dir, ""), "file");
        assert_eq!(unique_name(&dir, ".."), "file");
        std::fs::write(dir.join("a.txt"), b"x").unwrap();
        std::fs::write(dir.join("a (1).txt"), b"x").unwrap();
        assert_eq!(unique_name(&dir, "a.txt"), "a (2).txt");
        std::fs::write(dir.join("noext"), b"x").unwrap();
        assert_eq!(unique_name(&dir, "noext"), "noext (1)");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
