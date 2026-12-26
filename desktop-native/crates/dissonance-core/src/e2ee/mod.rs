//! End-to-end encrypted direct messages in the native app (docs/e2ee.md, step 5).
//!
//! The engine itself is in the crate every client shares
//! (`dissonance_e2ee::engine`): joining groups, reading each conversation's sequence,
//! sending, looking after the groups. So is the server's API (`dissonance_e2ee::rest`).
//! This module is what the native app brings to them:
//!
//! - [`Api`]: how it makes a request, over the app's `ApiClient`;
//! - [`vault::Vault`]: where it keeps the device's state and the messages it decrypted;
//! - [`glue`]: what the session actor calls.

pub mod glue;
pub mod vault;

pub use dissonance_e2ee::engine::{BackupState, BackupStatus, EngineError as E2eeError, Event, Refusal, Sent, Trust, Update};
use dissonance_e2ee::rest::{Failure, Method, Rest, Transport};

use crate::api::{ApiClient, ApiError};

/// This app's device, and everything it keeps.
pub type Engine = dissonance_e2ee::engine::Engine<vault::Vault>;

/// Opens this account's device: the one in `vault`, or a new one, registered with the
/// server and with key packages published.
pub async fn open(api: &ApiClient, vault: vault::Vault, user_id: &str) -> Result<Engine, E2eeError> {
    Engine::open(&server(api), vault, user_id, new_device_id).await
}

/// The id of a new device: a random UUID.
fn new_device_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// The server, as the engine reaches it from this app.
pub fn server(api: &ApiClient) -> Rest<Api<'_>> {
    Rest(Api(api))
}

/// How this app makes a request of the server's API.
pub struct Api<'a>(pub &'a ApiClient);

impl Transport for Api<'_> {
    async fn request(&self, method: Method, path: &str, body: Option<&serde_json::Value>) -> Result<serde_json::Value, Failure> {
        let method = match method {
            Method::Get => reqwest::Method::GET,
            Method::Post => reqwest::Method::POST,
            Method::Put => reqwest::Method::PUT,
            Method::Delete => reqwest::Method::DELETE,
        };
        self.0.json(method, path, body).await.map_err(failure)
    }
}

/// A failed request: its status and the server's word for it, for the engine, and the
/// app's own wording of it (in the person's language), for the person.
fn failure(error: ApiError) -> Failure {
    let (status, code) = match &error {
        ApiError::Unauthorized => (Some(401), None),
        ApiError::Status(body, status) => (Some(*status), body.get("error").and_then(|e| e.as_str()).map(str::to_string)),
        ApiError::Json(_) | ApiError::Network(_) => (None, None),
    };
    Failure { status, code, message: error.to_string() }
}
