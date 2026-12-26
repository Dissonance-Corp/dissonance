//! End-to-end encrypted conversations, for every Dissonance client.
//!
//! The design is in `docs/e2ee.md`. This crate is its step 3: the part that is the same
//! on the native app and on the web (which runs it as WebAssembly, through
//! `dissonance-e2ee-wasm`), so the two cannot drift apart.
//!
//! - [`Device`]: one installed app. Its key packages, and one MLS group per encrypted
//!   conversation: create, join, add, remove, leave, refresh keys, encrypt, process.
//! - [`Envelope`]: what is inside an encrypted message.
//! - [`attachment`]: a file of a message, encrypted with a key of its own before it is
//!   uploaded.
//! - [`Directory`] and [`Review`]: the server's device list, and a group compared with it.
//! - [`Changes`]: what the app must save after each operation, before sending anything.
//! - [`safety`]: the numbers two people compare to know their keys are each other's.
//! - [`backup`]: the recovery key, the backup's root key and its records.
//! - [`engine::Engine`]: a device at work against a server and a store, which each
//!   client brings ([`engine::Server`], [`engine::Store`]): when to ask, what to save,
//!   what to do when the server says "not now".
//! - [`rest::Rest`]: the server's API, spoken once for every client: a client brings
//!   only how it makes a request ([`rest::Transport`]).
//!
//! The crate does no network, no disk and no UI. It never logs, and its errors never
//! hold message content or keys.
//!
//! Protocol and primitives are OpenMLS's (RFC 9420). Nothing cryptographic is ours.

pub mod account;
pub mod attachment;
pub mod backup;
mod device;
pub mod engine;
mod envelope;
mod error;
mod identity;
pub mod rest;
pub mod safety;
mod store;

pub use device::{inspect, Commit, Device, ExternalJoin, Incoming, Inspected, Kind, CIPHERSUITE, PADDING};
pub use envelope::{Attachment, Envelope, MAX_ATTACHMENTS, MAX_TEXT_CHARS};
pub use error::{Error, Result};
pub use identity::{Directory, Identity, Member, Problem, Review};
pub use store::Changes;
