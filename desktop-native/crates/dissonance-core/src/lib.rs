//! Dissonance native client core.
//!
//! Contains everything independent of the GUI: configuration, OS credential
//! store, REST/WS protocol clients, the shared [`store::Store`], the session
//! actor, native per-OS game detection, single-instance locking, and OS
//! deep-link plumbing.

pub mod alarms;
pub mod api;
pub mod attachment_links;
pub mod audio;
pub mod cmd;
pub mod config;
pub mod diagnostics;
pub mod calendar;
pub mod dm_call;
pub mod e2ee;
pub mod federation;
pub mod camera_fx;
pub mod cast;
pub mod billing;
pub mod cues;
pub mod player;
pub mod rail;
pub mod spoiler_file;
pub mod games;
pub mod group_dm;
pub mod idle;
pub mod inbox;
pub mod keys;
#[cfg(target_os = "macos")]
mod keys_mac;
#[cfg(target_os = "macos")]
pub mod windows_mac;
#[cfg(target_os = "linux")]
mod keys_portal;
#[cfg(target_os = "linux")]
mod keys_x11;
pub mod gtcrn;
pub mod remote_control;
pub mod remote_input;
pub mod replay;
pub mod login;
pub mod media;
pub mod mentions;
pub mod models;
pub mod phoenix;
pub mod plans;
pub mod platform_role;
pub mod profile;
pub mod room_data;
pub mod screen_audio;
pub mod secrets;
pub mod session;
pub mod single;
pub mod soundboard;
pub mod store;
pub mod text;
pub mod theme_gen;
pub mod themes;
pub mod update;
pub mod uploads;
pub mod video;
pub mod voice;

pub use cmd::{CalendarNoticeKind, Cmd, CoreEvent, ConnState, TwoFactorEvent};
pub use store::Store;
pub use session::{spawn, spawn_guest, Core};
pub type CmdTx = tokio::sync::mpsc::UnboundedSender<Cmd>;
