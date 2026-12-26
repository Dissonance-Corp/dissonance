//! Cast of a call's live (someone's shared screen) to a TV with Chromecast.
//!
//! The same flow as the web and Android apps (docs/cast.md): this app opens
//! the Dissonance Receiver on the TV and hands it a launch token from the
//! server; the Receiver joins the call through LiveKit as a hidden, read-only
//! spectator and plays the live, its sound and the voices. No media goes
//! from here to the TV. While the TV plays the live, this app stops receiving
//! it (`Store::casting_live`, `voice::apply_subscriptions`).
//!
//! Google has no Cast SDK for desktop apps, so this speaks the Cast protocol
//! itself: mDNS to find the TVs (`discovery`), TLS + framed protobuf to talk
//! to them (`channel`, `proto`), and the receiver/connection/heartbeat
//! messages of a session (`session`).

pub mod channel;
pub mod discovery;
pub mod proto;
pub mod session;

use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use tokio::sync::mpsc::UnboundedSender;

use crate::api::ApiClient;
use crate::voice::VoiceHandle;
use crate::{CoreEvent, Store};
use session::{Ctl, End, Timing};

/// A TV found on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// Stable id the TV announces (TXT `id`).
    pub id: String,
    /// The name its owner gave it.
    pub name: String,
    pub model: String,
    pub addr: SocketAddr,
}

/// What is being cast.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum CastLink {
    #[default]
    Idle,
    /// Opening the Receiver on `device`.
    Connecting { device: String },
    /// `device` plays `sharer_id`'s live in voice channel `channel_id`.
    Casting { device: String, channel_id: String, sharer_id: String },
}

#[derive(Debug, Clone, Default)]
pub struct CastState {
    /// The Cast application id: `Some` when the server offers Cast.
    pub app_id: Option<String>,
    /// TVs found while in a call, by name.
    pub devices: Vec<Device>,
    pub link: CastLink,
}

impl CastState {
    /// Who the TV is playing, while it plays someone.
    pub fn casting_sharer(&self) -> Option<&str> {
        match &self.link {
            CastLink::Casting { sharer_id, .. } => Some(sharer_id),
            _ => None,
        }
    }

    pub fn device_name(&self) -> Option<&str> {
        match &self.link {
            CastLink::Idle => None,
            CastLink::Connecting { device } | CastLink::Casting { device, .. } => Some(device),
        }
    }
}

/// The running session, if any, with its number: a session only cleans up
/// after itself while it is still the current one.
static CURRENT: Mutex<Option<(u64, UnboundedSender<Ctl>)>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

/// A call started: asks the server whether it offers Cast and, if so, looks
/// for TVs on the network for as long as there is a call.
pub fn prepare(store: Arc<Store>, api: ApiClient) {
    tokio::spawn(async move {
        match api.screen_cast_config().await {
            Ok(app_id) => {
                let on = app_id.is_some();
                store.set_cast_app_id(app_id);
                if on {
                    discovery::ensure_running(store);
                }
            }
            Err(e) => tracing::debug!("cast config: {e}"),
        }
    });
}

/// Casts `sharer_id`'s live in the current call to the TV `device_id`
/// (replacing any cast already running).
pub fn start(store: Arc<Store>, api: ApiClient, voice: VoiceHandle, device_id: String, sharer_id: String) {
    stop();
    let state = store.cast();
    let Some(app_id) = state.app_id else { return };
    let Some(device) = state.devices.into_iter().find(|d| d.id == device_id) else { return };
    let Some(channel_id) = store.voice_session().map(|s| s.channel_id) else { return };
    // An encrypted call: the TV has no key, it would only get noise.
    if store.has_e2ee_key(&channel_id) {
        return;
    }

    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    *CURRENT.lock() = Some((id, tx));
    let mine = move || CURRENT.lock().as_ref().is_some_and(|(n, _)| *n == id);
    store.set_cast_link(CastLink::Connecting { device: device.name.clone() });

    tokio::spawn(async move {
        let token = {
            let (api, channel_id, sharer_id) = (api.clone(), channel_id.clone(), sharer_id.clone());
            async move { api.screen_cast_launch(&channel_id, &sharer_id).await.map_err(|e| e.to_string()) }
        };
        let still_wanted = {
            let (store, channel_id, sharer_id) = (store.clone(), channel_id.clone(), sharer_id.clone());
            move || {
                store.voice_session().is_some_and(|s| s.channel_id == channel_id)
                    && store.voice_members().iter().any(|m| m.user_id == sharer_id && m.screen_share)
            }
        };
        let on_casting = {
            let (store, voice, device) = (store.clone(), voice.clone(), device.name.clone());
            let (channel_id, sharer_id) = (channel_id.clone(), sharer_id.clone());
            move || {
                if mine() {
                    store.set_cast_link(CastLink::Casting { device, channel_id, sharer_id });
                    voice.apply_subscriptions();
                }
            }
        };

        let result = match channel::connect(device.addr).await {
            Ok(stream) => session::run(stream, &app_id, token, still_wanted, on_casting, rx, Timing::default()).await,
            Err(e) => Err(e.into()),
        };
        match &result {
            Ok(End::Stopped | End::NotWanted) => tracing::info!("cast to {} ended", device.name),
            Ok(End::ClosedByTv) => tracing::info!("cast closed on the TV {}", device.name),
            Err(e) => tracing::warn!("cast to {} failed: {e}", device.name),
        }
        if mine() {
            *CURRENT.lock() = None;
            store.set_cast_link(CastLink::Idle);
            // The live comes back here, if it is still being watched.
            voice.apply_subscriptions();
            if result.is_err() {
                store.emit(CoreEvent::Error { message: crate::text::tr("screenCast.failed", "Could not cast to the TV", &[]) });
            }
        }
    });
}

/// Ends the cast, closing the Receiver on the TV. Nothing to do when not casting.
pub fn stop() {
    if let Some((_, tx)) = CURRENT.lock().as_ref() {
        let _ = tx.send(Ctl::Stop);
    }
}
