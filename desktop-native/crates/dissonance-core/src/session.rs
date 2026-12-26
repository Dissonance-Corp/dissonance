//! Core task: the whole client's async side in one `select!` loop.
//!
//! Lifecycle:
//! 1. Authentication (UI button, saved token, or browser deep link) → REST
//!    bootstrap (`/api/me`, servers, DMs, badges) → Phoenix Channels session.
//! 2. The session loop multiplexes: commands, WS frames, heartbeats, the
//!    game-activity driver, typing expiry.
//! 3. On logout or auth loss it goes idle; on network failure it retries with
//!    capped exponential backoff while a token exists.

use crate::api::{ApiClient, ApiError};
use crate::cmd::{Cmd, ConnState, CoreEvent, TwoFactorEvent};
use crate::models::{Attachment, ChannelMessageIn, Me, Message, ServerActivity, UpdateMe};
use crate::phoenix::{push_frame, Frame, Socket, Writer};
use crate::store::{message_key, Selection, Store, VoiceSeat};
use crate::voice::VoiceHandle;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

const HB_EVERY: Duration = Duration::from_secs(25);
const GAME_EVERY: Duration = Duration::from_secs(30);
const GAME_FIRST: Duration = Duration::from_secs(3);
const PRUNE_EVERY: Duration = Duration::from_secs(4);
/// How often the session looks whether WoW Forever's status is due (`Store::wow_status_due`).
const WOW_STATUS_CHECK: Duration = Duration::from_secs(15);

pub struct Core {
    pub store: Arc<Store>,
    pub cmd_tx: UnboundedSender<Cmd>,
}

pub fn spawn(store: Arc<Store>, rt: tokio::runtime::Handle) -> Core {
    let (cmd_tx, cmd_rx) = unbounded_channel::<Cmd>();

    // A second launch (or a `dissonance://` link the system opened) reaches the running
    // app through a local socket or pipe, and brings its window up (`crate::single`).
    let link_tx = cmd_tx.clone();
    rt.spawn(async move {
        crate::single::listen_deep_links(link_tx).await;
    });

    // Push-to-talk and the call's shortcuts, also with another window in focus.
    crate::keys::spawn(store.clone(), cmd_tx.clone());
    #[cfg(target_os = "linux")]
    crate::keys::spawn_portal(store.clone(), &rt);
    start(store, rt, cmd_tx, cmd_rx)
}

/// A session on another instance, as a guest (docs/federation.md 7.4): its own store, socket
/// and voice, without the app-wide parts the home session owns (deep links, shortcuts). Its
/// store must be marked with `Store::set_guest_of` first. It signs in with the guest session
/// token (`Cmd::Authenticate`), which the home session got (`Cmd::ConnectGuest`).
pub fn spawn_guest(store: Arc<Store>, rt: tokio::runtime::Handle) -> Core {
    let (cmd_tx, cmd_rx) = unbounded_channel::<Cmd>();
    start(store, rt, cmd_tx, cmd_rx)
}

fn start(store: Arc<Store>, rt: tokio::runtime::Handle, cmd_tx: UnboundedSender<Cmd>, cmd_rx: UnboundedReceiver<Cmd>) -> Core {
    // Voice runs app-lifetime beside the session (ADM + LiveKit room outlive
    // individual WS sessions).
    let voice = crate::voice::spawn(rt.clone(), store.clone(), cmd_tx.clone());

    let session_store = store.clone();
    let session_tx = cmd_tx.clone();
    rt.spawn(async move {
        supervise(session_store, cmd_rx, voice, session_tx).await;
    });

    Core { store, cmd_tx }
}

/// Surfaces `ref` strings for Phoenix frames.
type RefFn = Arc<dyn Fn() -> String + Send + Sync>;

fn make_ref_fn() -> RefFn {
    let refs = AtomicU32::new(0);
    Arc::new(move || format!("phx-{}", refs.fetch_add(1, Ordering::Relaxed)))
}

// ---------------------------------------------------------------------------
// Supervised loop
// ---------------------------------------------------------------------------

enum Exit {
    /// Logged out (or auth revoked): drop state, go idle.
    LoggedOut,
    /// A new token arrived while connected; restart with these credentials.
    Reauth(Option<(String, String)>),
    /// Network/server failure; supervisor retries after backoff.
    Broken(String),
    /// Socket dissolved silently; same retry as Broken.
    ServerClosed,
}

async fn supervise(
    store: Arc<Store>,
    mut rx: UnboundedReceiver<Cmd>,
    voice: VoiceHandle,
    cmd_tx: tokio::sync::mpsc::UnboundedSender<Cmd>,
) {
    tracing::info!("session supervisor started");
    loop {
        // -------- idle: not authenticated ------------------------------------
        match await_auth(&store, &mut rx, &voice, &cmd_tx).await {
            Idle::Quit => {
                voice.leave();
                return;
            }
            Idle::Credentials(idle_auth) => {
                // proceed straight into the session
                if let Some(auth) = idle_auth {
                    run_until_logout(store.clone(), auth, &mut rx, &voice, &cmd_tx).await;
                }
                continue;
            }
        }
    }
}

enum Idle {
    Quit,
    Credentials(Option<(String, String)>),
}

/// Wait until credentials arrive (or terminal commands); other commands are
/// quiet-ignored or resolved (logout while idle clears state only).
async fn await_auth(
    store: &Arc<Store>,
    rx: &mut UnboundedReceiver<Cmd>,
    voice: &VoiceHandle,
    cmd_tx: &tokio::sync::mpsc::UnboundedSender<Cmd>,
) -> Idle {
    loop {
        tracing::trace!("awaiting credentials …");
        let Some(cmd) = rx.recv().await else { return Idle::Quit };
        match cmd {
            Cmd::Authenticate { .. } => {
                break Idle::Credentials(resolve_auth(cmd));
            }
            Cmd::Logout => logout(store).await,
            Cmd::Reconnect => {}
            cmd @ (Cmd::BrowserSignIn { .. }
            | Cmd::CancelSignIn
            | Cmd::CheckServer { .. }
            | Cmd::PasswordLogin { .. }
            | Cmd::PasswordLoginVerify { .. }
            | Cmd::PasswordForgot { .. }
            | Cmd::Register { .. }) => start_page_cmd(store, cmd_tx, cmd).await,
            Cmd::SetVoiceQuality { quality } => set_voice_quality(store, voice, quality),
            Cmd::SetAudioConfig { config } => set_audio_config(store, voice, config),
            Cmd::ShowWindow => store.emit(CoreEvent::ShowWindow),
            Cmd::SetLiveSettings { settings } => set_live_settings(store, voice, settings),
            // Voice needs an authenticated session (token + api client).
            Cmd::VoiceJoin { .. } | Cmd::VoiceLeave | Cmd::VoiceMute { .. } | Cmd::VoiceScreenShare { .. } | Cmd::VoiceCamera { .. } | Cmd::VoiceDeafen { .. } | Cmd::VoiceChat { .. } | Cmd::VoiceSendFile { .. } | Cmd::VoiceDraw { .. } | Cmd::VoiceDrawLive { .. } | Cmd::VoiceDrawClear { .. } | Cmd::VideoShown { .. } => {
                let _ = voice;
            }
            other => quiet_handle(other),
        }
    }
}

/// What the start page sends: probe a server, start or cancel a sign-in.
/// A sign-in ends with `Cmd::Authenticate` on `cmd_tx`, sent by the app itself
/// (`crate::login`). Used while idle and while a broken session waits to retry (the
/// start page is up then too, e.g. after the server changed address).
async fn start_page_cmd(store: &Arc<Store>, cmd_tx: &tokio::sync::mpsc::UnboundedSender<Cmd>, cmd: Cmd) {
    match cmd {
        Cmd::BrowserSignIn { base_url } => {
            store.set_base_url(base_url.clone());
            crate::login::start(store.clone(), cmd_tx.clone(), base_url).await;
        }
        Cmd::CancelSignIn => crate::login::cancel(),
        Cmd::CheckServer { url } => check_server(store.clone(), url),
        Cmd::PasswordLogin { base_url, username, password } => {
            store.set_base_url(base_url.clone());
            // `device`: the secret of a device the account already trusts ("" the first
            // time). Sending it, even empty, is what asks the server for the e-mailed code.
            let who = username.clone();
            let device = tokio::task::spawn_blocking(move || crate::secrets::load_device_secret(&who))
                .await
                .ok()
                .flatten()
                .unwrap_or_default();
            crate::login::password(
                store.clone(),
                cmd_tx.clone(),
                base_url,
                "/auth/password/login",
                username.clone(),
                serde_json::json!({ "username": username, "password": password, "device": device }),
            );
        }
        Cmd::PasswordLoginVerify { base_url, challenge, code, username, trust_device } => {
            crate::login::password(
                store.clone(),
                cmd_tx.clone(),
                base_url,
                "/auth/password/login/verify",
                username,
                serde_json::json!({ "challenge": challenge, "code": code, "trust_device": trust_device }),
            );
        }
        Cmd::PasswordForgot { base_url, email } => crate::login::forgot(store.clone(), base_url, email),
        Cmd::Register { base_url, username, email, password, password_confirmation, display_name, invite_code } => {
            store.set_base_url(base_url.clone());
            crate::login::password(
                store.clone(),
                cmd_tx.clone(),
                base_url,
                "/auth/password/register",
                username.clone(),
                serde_json::json!({
                    "username": username,
                    "email": email,
                    "password": password,
                    "password_confirmation": password_confirmation,
                    "display_name": display_name,
                    "invite_code": invite_code,
                    // Like the web: the new account proves the e-mail with a code first.
                    "device": "",
                }),
            );
        }
        _ => {}
    }
}

/// The (base_url, token) a sign-in ended with.
///
/// Only `Cmd::Authenticate`, which the app sends itself when a sign-in it started is done
/// (`crate::login`). A token never comes in from outside: `dissonance://auth?token=…` used
/// to be taken here, so any web page could put the app in an account of its choosing.
fn resolve_auth(cmd: Cmd) -> Option<(String, String)> {
    match cmd {
        Cmd::Authenticate { base_url, token } => Some((base_url, token)),
        _ => None,
    }
}

/// Run sessions with exponential backoff until a clean logout.
async fn run_until_logout(
    store: Arc<Store>,
    mut auth: (String, String),
    rx: &mut UnboundedReceiver<Cmd>,
    voice: &VoiceHandle,
    cmd_tx: &tokio::sync::mpsc::UnboundedSender<Cmd>,
) {
    loop {
        let mut backoff: u64 = 2;
        loop {
            store.set_conn(ConnState::Connecting);

            let started = std::time::Instant::now();
            let outcome = run_session(store.clone(), &auth.0, &auth.1, rx, voice).await;

            match outcome {
                Exit::LoggedOut => {
                    voice.leave();
                    logout(&store).await;
                    return;
                }
                Exit::Reauth(new_auth) => {
                    match new_auth {
                        Some(next) => {
                            auth = next;
                            continue; // restart immediately with the fresh token
                        }
                        None => return, // fall back to idle in supervise
                    }
                }
                Exit::Broken(err) => {
                    store.set_conn(ConnState::Failed(err));
                    store.emit(CoreEvent::ConnectionChanged);
                }
                Exit::ServerClosed => {
                    store.set_conn(ConnState::Reloading("connection".into()));
                    store.emit(CoreEvent::ConnectionChanged);
                }
            }
            // A session that held for a while means the network recovered in
            // between: restart the ladder instead of doubling forever.
            backoff = if started.elapsed() > Duration::from_secs(60) { 2 } else { (backoff * 2).min(60) };
            tracing::warn!("connection lost; retrying in {backoff}s");

            // Wait, but let "Retry now" and sign-out act immediately instead
            // of queueing behind the sleep.
            let sleep = tokio::time::sleep(Duration::from_secs(backoff));
            tokio::pin!(sleep);
            loop {
                tokio::select! {
                    _ = &mut sleep => break,
                    cmd = rx.recv() => match cmd {
                        None => return,
                        Some(Cmd::Logout) => {
                            voice.leave();
                            logout(&store).await;
                            return;
                        }
                        Some(Cmd::Reconnect) => break,
                        // Signed in again from the start page (maybe on
                        // another server): drop the broken session for it.
                        Some(cmd @ Cmd::Authenticate { .. }) => {
                            match resolve_auth(cmd) {
                                Some(next) => {
                                    auth = next;
                                    backoff = 2;
                                    break;
                                }
                                None => continue,
                            }
                        }
                        Some(
                            cmd @ (Cmd::BrowserSignIn { .. }
                            | Cmd::CancelSignIn
                            | Cmd::CheckServer { .. }
                            | Cmd::PasswordLogin { .. }
                            | Cmd::PasswordLoginVerify { .. }
                            | Cmd::PasswordForgot { .. }
                            | Cmd::Register { .. }),
                        ) => start_page_cmd(&store, cmd_tx, cmd).await,
                        Some(other) => {
                            // Only its name: `Cmd`'s `Debug` never prints what a command carries.
                            tracing::debug!("dropping command while disconnected: {other:?}");
                        }
                    },
                }
            }
        }
    }
}

async fn logout(store: &Store) {
    crate::cast::stop();
    // A guest session's token was never saved: the keychain holds the home one.
    let guest = store.guest_of().is_some();
    store.clear_all();
    if !guest {
        crate::secrets::clear_token();
    }
    store.set_conn(ConnState::Offline);
    store.emit(CoreEvent::ConnectionChanged);
}

fn quiet_handle(_cmd: Cmd) {}

/// Start-page probe: is `url` a reachable Dissonance server, and how can
/// people sign in there?
fn check_server(store: Arc<Store>, url: String) {
    use crate::store::{ServerHealth, ServerInfo};
    // A re-probe keeps showing what was last known: flipping to "checking" every few
    // seconds made the start page rebuild itself (the sign-in methods vanished and came back).
    if matches!(store.server_health(&url), ServerHealth::Unknown | ServerHealth::Checking) {
        store.set_server_health(&url, ServerHealth::Checking);
    }
    tokio::spawn(async move {
        #[derive(serde::Deserialize)]
        struct Health {
            #[serde(default)]
            status: String,
            #[serde(default)]
            app: String,
            #[serde(flatten)]
            info: ServerInfo,
        }
        // `/api/health` first: reverse proxies often forward only /api,
        // /auth and /socket to the backend. `/health` for older servers.
        let probe = async {
            let client = reqwest::Client::new();
            let mut last = String::from("not a Dissonance server");
            for path in ["/api/health", "/health"] {
                let resp = client
                    .get(format!("{}{path}", url.trim_end_matches('/')))
                    .timeout(std::time::Duration::from_secs(6))
                    .send()
                    .await
                    .map_err(|e| {
                        if e.is_timeout() {
                            "timed out".to_string()
                        } else if e.is_connect() {
                            "can't connect".to_string()
                        } else {
                            e.to_string()
                        }
                    })?;
                if !resp.status().is_success() {
                    last = format!("HTTP {}", resp.status().as_u16());
                    continue;
                }
                match resp.json::<Health>().await {
                    Ok(h) if h.status == "ok" && h.app == "dissonance" => return Ok(h.info),
                    _ => last = "not a Dissonance server".into(),
                }
            }
            Err(last)
        };
        let health = match probe.await {
            Ok(info) => ServerHealth::Online(info),
            Err(e) => ServerHealth::Offline(e),
        };
        store.set_server_health(&url, health);
    });
}

/// Asks WoW Forever's status (the server may have to ask the tracker: off the session loop).
/// When the servers came back: the "reconnected" sound and `CoreEvent::WowServersBack`.
fn load_wow_status(store: &Arc<Store>, api: &ApiClient) {
    let (store, api) = (store.clone(), api.clone());
    tokio::spawn(async move {
        let answer = match api.wow_forever_status().await {
            Ok(s) => Some(s),
            Err(e) => {
                tracing::debug!("wow forever status: {e}");
                None
            }
        };
        if store.set_wow_status(answer) {
            store.cue(crate::cues::SoundEvent::Reconnected);
            store.emit(CoreEvent::WowServersBack);
        }
    });
}

/// Fresh LiveKit token + the channel's E2EE passphrase (OS keychain, read
/// off the async threads) → voice actor.
async fn voice_join(store: &Arc<Store>, api: &ApiClient, voice: &VoiceHandle, channel_id: String) {
    // A call with a friend (a rejoin after a drop comes this way too): back into it.
    if let Some(conversation_id) = crate::dm_call::conversation_of(&channel_id) {
        call_join(store, api, voice, conversation_id.to_string(), "join", false).await;
        return;
    }
    let token = match api.voice_token(&channel_id).await {
        Ok(t) => t,
        Err(e) => {
            store.emit(CoreEvent::Error { message: e.to_string() });
            return;
        }
    };
    let key = if store.has_e2ee_key(&channel_id) {
        let id = channel_id.clone();
        let loaded = tokio::task::spawn_blocking(move || crate::secrets::load_channel_key(&id))
            .await
            .map_err(anyhow::Error::from)
            .and_then(|r| r);
        match loaded {
            Ok(k) => k,
            Err(e) => {
                // Never silently downgrade an encrypted channel to plaintext.
                store.emit(CoreEvent::Error {
                    message: crate::text::tr("core.e2eeKeyUnreadable", "can't read this channel's encryption key ({error}); not joining", &[("error", &e.to_string())]),
                });
                return;
            }
        }
    } else {
        None
    };
    voice.join(channel_id, token, key.map(crate::voice::RoomKey::passphrase));
}

/// Into the room of a call with a friend (`crate::dm_call`): `action` "start", "accept" or "join".
/// In an end-to-end encrypted conversation the call is encrypted with a key from its group
/// (docs/e2ee.md §16), taken before anything rings: without one, this device does not join.
async fn call_join(store: &Arc<Store>, api: &ApiClient, voice: &VoiceHandle, conversation_id: String, action: &str, video: bool) {
    let key = if crate::e2ee::glue::is_encrypted(store, &conversation_id) {
        match crate::e2ee::glue::call_key(store, api, &conversation_id).await {
            Ok(key) => Some(crate::voice::RoomKey { text: key.as_text(), index: key.index() as i32 }),
            Err(message) => {
                store.set_dm_camera_on_join(None);
                store.emit(CoreEvent::Error { message });
                if action != "start" {
                    let _ = api.dm_call_leave(&conversation_id).await;
                }
                return;
            }
        }
    } else {
        None
    };
    match api.dm_call(&conversation_id, action, video).await {
        Ok((call, token)) => {
            store.put_dm_call(call);
            voice.join(crate::dm_call::room(&conversation_id), token, key);
        }
        Err(e) => {
            store.set_dm_camera_on_join(None);
            store.emit(CoreEvent::Error { message: api_message(&e) });
            // The server must not keep me in a call I could not get into.
            let _ = api.dm_call_leave(&conversation_id).await;
        }
    }
}

/// My app sounds from the account (`crate::cues`): kept, my own files downloaded to play at
/// once, and this computer's sound settings from before moved to the account (once).
async fn load_app_sounds(store: &Store, api: &ApiClient) {
    match api.app_sounds().await {
        Ok(view) => {
            store.set_app_sounds(view.clone());
            move_local_sounds(store, api, &view).await;
            fetch_own_sounds(store, api).await;
        }
        Err(e) => tracing::debug!("app sounds failed: {e}"),
    }
}

/// Downloads my own sounds not here yet (each plays the pack's until then).
async fn fetch_own_sounds(store: &Store, api: &ApiClient) {
    for sound in store.app_sounds().sounds {
        if crate::cues::has_own(&sound.url) {
            continue;
        }
        match api.file_bytes(&sound.url).await {
            Ok(bytes) => {
                if let Err(e) = crate::cues::put_own(&sound.url, bytes) {
                    tracing::debug!("my sound {} can't play: {e:?}", sound.id);
                }
            }
            Err(e) => tracing::debug!("my sound {} failed: {e}", sound.id),
        }
    }
}

/// Before sounds were in the account, this computer kept a volume per group of cues and a
/// WAV per group. An account with nothing saved gets them; then they are forgotten here.
async fn move_local_sounds(store: &Store, api: &ApiClient, view: &crate::cues::SoundsView) {
    let volumes = store.audio_config().cue_volumes;
    let files: Vec<(&str, Vec<u8>)> =
        crate::cues::LEGACY_GROUPS.iter().filter_map(|(group, _)| crate::cues::legacy_file(group).map(|b| (*group, b))).collect();
    if volumes.is_empty() && files.is_empty() {
        return;
    }
    if view.settings == crate::cues::SoundSettings::default() && view.sounds.is_empty() {
        let mut own_ids = std::collections::HashMap::new();
        let name = crate::text::tr("settings.sounds.own.defaultName", "My sound", &[]);
        for (group, bytes) in files {
            match api.upload_app_sound(&name, bytes.clone()).await {
                Ok((sound, view)) => {
                    let _ = crate::cues::put_own(&sound.url, bytes);
                    own_ids.insert(group.to_string(), sound.id);
                    store.set_app_sounds(view);
                }
                Err(e) => tracing::warn!("moving my {group} sound to the account failed: {e}"),
            }
        }
        let settings = crate::cues::legacy_settings(&volumes, &own_ids);
        if settings != crate::cues::SoundSettings::default() {
            match api.put_sound_settings(&settings).await {
                Ok(view) => store.set_app_sounds(view),
                // Tried again on the next start.
                Err(e) => return tracing::warn!("moving my sound settings to the account failed: {e}"),
            }
        }
    }
    let mut cfg = store.audio_config();
    cfg.cue_volumes.clear();
    store.set_audio_config(cfg.clone());
    crate::config::update(|c| c.audio = cfg);
    crate::cues::clear_legacy_files();
}

/// Why the account refused a sound of mine, in the person's words.
fn app_sound_refusal(e: &crate::api::ApiError) -> String {
    let code = match e {
        crate::api::ApiError::Status(body, _) => body.get("error").and_then(|v| v.as_str()).unwrap_or("upload_failed"),
        _ => "upload_failed",
    };
    let code = match code {
        "sound_limit" | "sound_too_large" | "not_audio" | "invalid_name" => code,
        _ => "upload_failed",
    };
    crate::text::tr(&format!("settings.sounds.own.errors.{code}"), "Couldn't add the sound", &[])
}

fn set_audio_config(store: &Store, voice: &VoiceHandle, config: crate::config::AudioConfig) {
    store.set_audio_config(config.clone());
    crate::config::update(|c| c.audio = config);
    voice.apply_audio();
}

fn set_live_settings(store: &Store, voice: &VoiceHandle, settings: crate::config::LiveSettings) {
    store.set_live_settings(settings);
    crate::config::update(|c| c.live = settings);
    voice.set_live_settings(settings);
}

fn set_voice_quality(store: &Store, voice: &VoiceHandle, quality: crate::config::VoiceQuality) {
    store.set_voice_quality(quality);
    crate::config::update(|c| c.voice_quality = quality);
    voice.refresh_mic();
}

// ---------------------------------------------------------------------------
// Session
// ---------------------------------------------------------------------------

enum PendingKind {
    /// Waiting on the channel join reply (carries `last_read_message_id`).
    Join { channel_key: Option<String> },
    /// An edit or reaction: only a refusal for going too fast is told.
    Action,
}

struct Pending {
    kind: PendingKind,
}

async fn run_session(
    store: Arc<Store>,
    base_url: &str,
    token: &str,
    rx: &mut UnboundedReceiver<Cmd>,
    voice: &VoiceHandle,
) -> Exit {
    tracing::info!("session starting against {base_url}");
    store.set_base_url(base_url.to_string());
    store.set_token(token.to_string());
    store.set_pending_reply(crate::store::Slot::Chat, None);
    store.set_pending_reply(crate::store::Slot::Thread, None);
    store.clear_pending_uploads();

    let api = match ApiClient::new(base_url, token) {
        Ok(api) => api,
        Err(e) => return Exit::Broken(e.to_string()),
    };

    // ---- REST bootstrap -----------------------------------------------------
    let me: Me = match api.me().await {
        Ok(me) => me,
        Err(ApiError::Unauthorized) => return Exit::LoggedOut,
        Err(e) => return Exit::Broken(e.to_string()),
    };
    tracing::info!("authenticated as {}", me.email);
    store.set_me(me.clone());
    store.set_status(me.status.clone());
    store.emit(CoreEvent::MeLoaded);

    match api.servers().await {
        Ok(servers) => store.set_servers(servers),
        Err(e) => store.emit(CoreEvent::Error { message: e.to_string() }),
    }
    // My order and folders; without them the rail keeps the servers' order.
    match api.rail().await {
        Ok(items) => store.set_rail(Some(items)),
        Err(e) => tracing::debug!("rail failed: {e}"),
    }
    // My app sounds (pack, each event's sound), the same on every device.
    load_app_sounds(&store, &api).await;
    // This app's end-to-end encryption device (docs/e2ee.md). Without it the session
    // works as before, and encrypted conversations say they cannot be read here.
    // A guest has no direct messages or devices on another instance: only at home.
    let guest = store.guest_of().is_some();
    if !guest {
        crate::e2ee::glue::open(&store, &api, &me.id).await;
        // Where the backup stands, and what an earlier run left to upload.
        let (store, api) = (store.clone(), api.clone());
        tokio::spawn(async move { crate::e2ee::glue::drain_backup(&store, &api).await });
    }
    match api.dm_list().await {
        Ok(dms) => set_dms(&store, dms).await,
        Err(e) => tracing::debug!("dm list failed: {e}"),
    }
    refresh_friends(&store, &api).await;
    refresh_blocks(&store, &api).await;
    refresh_usable_emojis(&store, &api).await;
    refresh_usable_stickers(&store, &api).await;
    if let Ok(focus) = api.focus_state().await {
        store.set_focus_state(focus.muted, focus.levels, focus.servers);
    }
    // A friend may have called while the socket was down (or the app was closed).
    if let Ok(calls) = api.dm_calls().await {
        store.set_dm_calls(calls);
    }
    // My themes (made on another device too).
    if let Ok(themes) = api.themes_mine().await {
        store.emit(CoreEvent::MyThemes { themes });
    }
    // What the date polls scheduled (and what changed while the socket was down).
    match api.calendar().await {
        Ok(events) => store.set_calendar(events),
        Err(e) => tracing::debug!("calendar load failed: {e}"),
    }
    // The inbox's first page and unread count (what came while the socket was down).
    load_inbox(&store, &api, None, false).await;
    if let Ok(reminders) = api.reminders().await {
        for r in reminders.into_iter().filter(|r| r.due) {
            store.emit(CoreEvent::ReminderDue { reminder: r });
        }
    }
    match api.server_activity().await {
        Ok(activity) => {
            register_activity(&store, &activity);
            store.replace_channel_unread(activity.unread.into_iter().map(|u| (format!("channel:{}", u.channel_id), u.count)));
        }
        Err(e) => tracing::debug!("server activity failed: {e}"),
    }

    // ---- WS connect ---------------------------------------------------------
    let (writer_base, mut reader) = match Socket::connect(base_url, token).await {
        Ok(pair) => pair,
        Err(e) => return Exit::Broken(e.to_string()),
    };
    let writer = Arc::new(tokio::sync::Mutex::new(writer_base));
    store.set_conn(ConnState::Online);
    store.emit(CoreEvent::ConnectionChanged);

    let next_ref = make_ref_fn();
    let mut pending: HashMap<String, Pending> = HashMap::new();
    // joined topic → join ref (used as join_ref for that topic's pushes)
    let mut joined: HashMap<String, String> = HashMap::new();

    let mut hb = tokio::time::interval(HB_EVERY);
    hb.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    hb.tick().await; // immediate first tick: skip

    let mut prune = tokio::time::interval(PRUNE_EVERY);
    prune.tick().await;

    // First look a few seconds after connecting (not a whole GAME_EVERY), so
    // a game already running shows up in the voice list right away.
    let mut game = tokio::time::interval_at(tokio::time::Instant::now() + GAME_FIRST, GAME_EVERY);
    game.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    // The game this connection last announced on presence:global (what the
    // voice list shows next to our name), with the WoW character. A new
    // connection starts with none.
    let mut announced_game: Option<Shown> = None;
    // WoW: Forever's addon and the character it saves.
    let mut wow = crate::games::wow::WowAddon::default();
    // The games whose icon went to the server, and their Steam app ids.
    let mut art = GameArtSent::default();

    // Voice presence (channel / mute / sharing) mirrored to presence:global
    // whenever it differs from what this connection last announced.
    let mut voice_presence = tokio::time::interval(VOICE_PRESENCE_EVERY);
    voice_presence.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut announced_voice: Option<VoicePresence> = None;

    // Idle flag (5 min without input): the join below carries the current
    // one, then `set_idle` only when it changes.
    let mut idle_check = tokio::time::interval(crate::idle::CHECK_EVERY);
    idle_check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut announced_idle = crate::idle::current();

    // WoW Forever's status (only with it on), asked from here so the "servers are back" notice
    // comes also while the window is hidden; `Store::wow_status_due` keeps it to once a minute.
    let mut wow_status = tokio::time::interval(WOW_STATUS_CHECK);
    wow_status.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    // Join personal + presence topics.
    send_join(&writer, &next_ref, &format!("user:{}", me.id), &mut joined, &mut pending, None).await;
    send_join(&writer, &next_ref, "presence:global", &mut joined, &mut pending, None).await;

    // Re-enter the previously hi conversation, if any.
    if let Some(key) = store.active_topic_key() {
        let (path, ws_topic, channel_key) = topic_parts(&key);
        match fetch_messages(&api, &path, None).await {
            Ok((messages, has_more)) => {
                store.set_messages(&key, messages, has_more);
                store.set_unread(&key, 0);
            }
            Err(e) => store.emit(CoreEvent::Error { message: e.to_string() }),
        }
        send_join(&writer, &next_ref, &ws_topic, &mut joined, &mut pending, channel_key).await;
    }
    // And the thread open beside it, and the overlay's chat.
    let others = [store.thread_key(), store.overlay_chat()];
    for key in others.into_iter().flatten() {
        let (path, ws_topic, channel_key) = topic_parts(&key);
        if let Ok((messages, has_more)) = fetch_messages(&api, &path, None).await {
            store.set_messages(&key, messages, has_more);
        }
        send_join(&writer, &next_ref, &ws_topic, &mut joined, &mut pending, channel_key).await;
    }

    loop {
        tokio::select! {
            biased;

            frame_maybe = reader.next_frame() => {
                match frame_maybe {
                    Some(frame) => {
                        tracing::trace!(topic = %frame.topic, event = %frame.event, payload = %frame.payload, "frame");
                        handle_frame(&store, &api, &writer, &next_ref, frame, &mut joined, &mut pending).await;
                    }
                    None => return Exit::ServerClosed, // socket dissolved
                }
            }

            cmd = rx.recv() => {
                match cmd {
                    None => return Exit::LoggedOut,
                    Some(Cmd::Logout) => {
                        // Before the session ends: this device leaves its encrypted
                        // conversations and erases what it kept of them.
                        crate::e2ee::glue::sign_out(&store, &api).await;
                        let _ = api.logout().await;
                        return Exit::LoggedOut;
                    }
                    Some(Cmd::Authenticate { base_url, token }) => {
                        return Exit::Reauth(Some((base_url, token)));
                    }
                    Some(cmd) => {
                        handle_cmd(&store, &api, &writer, &next_ref, cmd, &mut joined, &mut pending, voice).await;
                    }
                }
            }

            _ = hb.tick() => {
                let mut w = writer.lock().await;
                let frame = push_frame(None, &next_ref(), "phoenix", "heartbeat", serde_json::json!({}));
                if let Err(e) = w.send_raw(&frame).await {
                    return Exit::Broken(format!("heartbeat failed: {e}"));
                }
            }

            _ = prune.tick() => {
                store.prune_typing();
            }

            _ = wow_status.tick() => {
                if store.me().is_some_and(|m| m.show_wow_status) && store.wow_status_due() {
                    load_wow_status(&store, &api);
                }
            }

            _ = voice_presence.tick() => {
                let now = VoicePresence::of(&store);
                // Nothing announced yet and not in voice: nothing to say.
                let unchanged = announced_voice.as_ref() == Some(&now)
                    || (announced_voice.is_none() && now.channel_id.is_none());
                if !unchanged
                    && topic_push(&writer, &next_ref, &joined, "presence:global",
                                  "update_voice_channel", now.payload()).await
                {
                    announced_voice = Some(now);
                }
            }

            _ = idle_check.tick() => {
                let idle = crate::idle::is_idle(crate::idle::system_idle(), store.since_input(), crate::idle::idle_after());
                crate::idle::set(idle);
                if idle != announced_idle
                    && topic_push(&writer, &next_ref, &joined, "presence:global",
                                  "set_idle", serde_json::json!({ "idle": idle })).await
                {
                    announced_idle = idle;
                }
            }

            _ = game.tick(), if !guest => {
                let shown = game_activity_tick(&store, &api, &mut wow, &mut art).await;
                // The web's `updateGlobalGame`: only on change (the server keeps
                // `since` and broadcasts every update to everyone).
                if shown != announced_game
                    && topic_push(&writer, &next_ref, &joined, "presence:global",
                                  "update_game", game_presence_payload(shown.as_ref())).await
                {
                    announced_game = shown;
                }
            }
        }
    }
}

/// Splits "channel:<id>" / "dm:<id>" into REST path, ws topic, and reply-key.
fn topic_parts(key: &str) -> (String, String, Option<String>) {
    if let Some(id) = key.strip_prefix("channel:") {
        (
            format!("/api/channels/{id}/messages?limit=100"),
            format!("channel:{id}"),
            Some(format!("channel:{id}")),
        )
    } else if let Some(id) = key.strip_prefix("dm:") {
        (format!("/api/dm/{id}/messages?limit=100"), format!("dm:{id}"), None)
    } else {
        (String::new(), key.to_string(), None)
    }
}

async fn fetch_messages(
    api: &ApiClient,
    path: &str,
    before: Option<&str>,
) -> Result<(Vec<Message>, crate::plans::HistoryEnd), ApiError> {
    let wrapped = api.get_messages(&page_path(path, before)).await?;
    let end = crate::plans::HistoryEnd { has_more: wrapped.has_more, older_hidden: wrapped.older_hidden };
    Ok((wrapped.messages, end))
}

/// The messages path with the `before` cursor appended, if any.
fn page_path(path: &str, before: Option<&str>) -> String {
    match before {
        Some(b) => format!("{path}&before={}", query_escape(b)),
        None => path.to_string(),
    }
}

/// Percent-encodes one query value (only the value, no `key=`).
fn query_escape(v: &str) -> String {
    url::form_urlencoded::byte_serialize(v.as_bytes()).collect()
}

#[cfg(test)]
mod join_tests {
    use super::ends_join;

    #[test]
    fn the_close_of_an_old_join_leaves_the_new_one() {
        // Left with join "4", entered again with "9": the close that answers the leave names "4".
        assert!(!ends_join(Some("9"), Some("4")));
        assert!(ends_join(Some("9"), Some("9")));
        // A frame that names no join is about the one we hold.
        assert!(ends_join(Some("9"), None));
        // Not joined: nothing to end.
        assert!(!ends_join(None, Some("4")));
        assert!(!ends_join(None, None));
    }
}

#[cfg(test)]
mod page_path_tests {
    use super::*;

    #[test]
    fn before_cursor_is_the_bare_id() {
        let id = "0b5c7c1e-7e1a-4c35-9a59-3f1c2d4e5f60";
        assert_eq!(
            page_path("/api/channels/c1/messages?limit=100", Some(id)),
            format!("/api/channels/c1/messages?limit=100&before={id}")
        );
        assert_eq!(page_path("/api/dm/d1/messages?limit=100", None), "/api/dm/d1/messages?limit=100");
        assert_eq!(query_escape("a b&c"), "a+b%26c");
    }
}

// ---------------------------------------------------------------------------
// Frame sends
// ---------------------------------------------------------------------------

async fn send_join(
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    topic: &str,
    joined: &mut HashMap<String, String>,
    pending: &mut HashMap<String, Pending>,
    channel_key: Option<String>,
) {
    if joined.contains_key(topic) {
        return;
    }
    let join_ref = (next_ref)();
    // Presence: say in the join itself whether this device is idle, so a
    // reconnect never shows "online" for a moment (web join params).
    let payload = if topic == "presence:global" {
        serde_json::json!({ "idle": crate::idle::current() })
    } else {
        serde_json::json!({})
    };
    let frame = push_frame(Some(&join_ref), &join_ref, topic, "phx_join", payload);
    match writer.lock().await.send_raw(&frame).await {
        Ok(()) => {
            joined.insert(topic.to_string(), join_ref.clone());
            pending.insert(join_ref, Pending { kind: PendingKind::Join { channel_key } });
        }
        Err(e) => {
            tracing::warn!("join for {topic} failed to send: {e}");
        }
    }
}

async fn leave_topic(
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    joined: &mut HashMap<String, String>,
    topic: &str,
) {
    if let Some(join_ref) = joined.remove(topic) {
        let frame = push_frame(
            Some(&join_ref),
            &next_ref(),
            topic,
            "phx_leave",
            serde_json::json!({}),
        );
        let _ = writer.lock().await.send_raw(&frame).await;
    }
}

/// Topic-scoped push (uses the topic's join ref; false when not joined).
const VOICE_PRESENCE_EVERY: Duration = Duration::from_millis(500);

/// What the web/desktop sidebars show about our voice seat.
#[derive(Debug, Clone, PartialEq, Eq)]
struct VoicePresence {
    channel_id: Option<String>,
    muted: bool,
    deafened: bool,
    sharing: bool,
    /// The camera is on (the room's list shows it to everyone).
    video: bool,
    /// When we entered the room (unix seconds): a reconnect keeps the room's time.
    joined_at: Option<i64>,
}

impl VoicePresence {
    fn of(store: &Store) -> Self {
        match store.voice_session() {
            // A call with a friend is not a server's voice channel: nobody sees it in a list.
            Some(s) if !s.connecting && crate::dm_call::conversation_of(&s.channel_id).is_none() => Self {
                channel_id: Some(s.channel_id),
                muted: s.muted,
                deafened: s.deafened,
                sharing: s.screen_share == crate::store::ShareState::On,
                video: s.camera == crate::store::ShareState::On,
                joined_at: Some(s.joined_at),
            },
            _ => Self { channel_id: None, muted: false, deafened: false, sharing: false, video: false, joined_at: None },
        }
    }

    fn payload(&self) -> serde_json::Value {
        serde_json::json!({
            "voice_channel_id": self.channel_id,
            "is_muted": self.muted,
            "is_deafened": self.deafened,
            "is_sharing": self.sharing,
            "is_video": self.video,
            "voice_joined_at": self.joined_at,
        })
    }
}

/// Whether a `phx_close` / `phx_error` ends the join we hold for its topic (`current`):
/// only when it names that join, or names none (`frame_join_ref`).
fn ends_join(current: Option<&str>, frame_join_ref: Option<&str>) -> bool {
    match (current, frame_join_ref) {
        (Some(current), Some(theirs)) => current == theirs,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// Joins the chat `key` ("channel:<id>" / "dm:<id>") when its topic is not joined: the open
/// chat always should be, so an action on one of its messages joins first instead of failing.
async fn ensure_joined(
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    joined: &mut HashMap<String, String>,
    pending: &mut HashMap<String, Pending>,
    key: &str,
) {
    if !joined.contains_key(key) && (key.starts_with("channel:") || key.starts_with("dm:")) {
        tracing::warn!("{key} is open but not joined; joining");
        send_join(writer, next_ref, key, joined, pending, None).await;
    }
}

async fn topic_push(
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    joined: &HashMap<String, String>,
    topic: &str,
    event: &str,
    payload: serde_json::Value,
) -> bool {
    let Some(join_ref) = joined.get(topic).cloned() else { return false };
    let frame = push_frame(Some(&join_ref), &next_ref(), topic, event, payload);
    writer.lock().await.send_raw(&frame).await.is_ok()
}

/// `topic_push` whose reply is awaited (`PendingKind::Action`), so a refusal
/// for going too fast reaches the user.
async fn topic_push_tracked(
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    joined: &HashMap<String, String>,
    pending: &mut HashMap<String, Pending>,
    topic: &str,
    event: &str,
    payload: serde_json::Value,
) -> bool {
    let Some(join_ref) = joined.get(topic).cloned() else { return false };
    let reference = next_ref();
    let frame = push_frame(Some(&join_ref), &reference, topic, event, payload);
    let sent = writer.lock().await.send_raw(&frame).await.is_ok();
    if sent {
        pending.insert(reference, Pending { kind: PendingKind::Action });
    }
    sent
}

/// A refusal for going too fast, from a REST body (`error`) or a socket reply
/// (`reason`), both with `retry_after` seconds: `(reason, seconds)`. A
/// timeout (`timed_out` with `until`) counts too: the seconds left of it.
pub(crate) fn limit_refusal(body: &serde_json::Value) -> Option<(String, u64)> {
    let reason = body.get("error").or_else(|| body.get("reason")).and_then(|v| v.as_str())?;
    if reason == "timed_out" {
        let left = body
            .get("until")
            .and_then(|v| v.as_str())
            .and_then(|u| chrono::DateTime::parse_from_rfc3339(u).ok())
            .map_or(1, |end| (end.with_timezone(&chrono::Utc) - chrono::Utc::now()).num_seconds().max(1) as u64);
        return Some((reason.to_string(), left));
    }
    if reason != "rate_limited" && reason != "slowmode" {
        return None;
    }
    let seconds = body.get("retry_after").and_then(|v| v.as_u64()).unwrap_or(1).max(1);
    Some((reason.to_string(), seconds))
}

/// The server refused a message for going too fast; nothing was saved. Its
/// text goes back to the composer when that chat is still the open one and it
/// had no files; otherwise it stays as a failed message.
fn send_refused(store: &Arc<Store>, key: &str, temp_id: &str, text: &str, had_files: bool, reason: String, seconds: u64) {
    let open = message_key(&store.active_channel()) == key;
    let returned = (open && !had_files).then(|| text.to_string());
    if returned.is_some() {
        store.remove_message(key, temp_id);
    } else {
        store.fail_message(key, temp_id);
    }
    store.emit(CoreEvent::Limited { reason, seconds, returned });
}

/// Mirror a profile change into `presence:global` (as the web client does), so
/// other clients' presence-driven names/avatars refresh without a reconnect.
async fn push_profile_presence(
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    joined: &HashMap<String, String>,
    me: &crate::models::Me,
) {
    let _ = topic_push(
        writer,
        next_ref,
        joined,
        "presence:global",
        "update_profile",
        serde_json::json!({ "display_name": me.display_name, "avatar_url": me.avatar_url }),
    )
    .await;
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

async fn handle_cmd(
    store: &Arc<Store>,
    api: &ApiClient,
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    cmd: Cmd,
    joined: &mut HashMap<String, String>,
    pending: &mut HashMap<String, Pending>,
    voice: &VoiceHandle,
) {
    match cmd {
        // Handled by the run_session select loop.
        Cmd::Logout | Cmd::Authenticate { .. } | Cmd::Reconnect => {}

        Cmd::SelectServer { server_id, channel_id } => {
            select_server(store, api, writer, next_ref, joined, pending, server_id, channel_id).await;
        }

        Cmd::SelectHome => {
            leave_current(store, writer, next_ref, joined).await;
            store.set_selection(Selection::Home, crate::store::ChannelRef::default());
        }

        Cmd::SelectDm { conversation_id } => {
            leave_current(store, writer, next_ref, joined).await;
            store.set_selection(
                Selection::Home,
                crate::store::ChannelRef {
                    channel_id: None,
                    conversation_id: Some(conversation_id.clone()),
                },
            );
            enter_dm(store, api, &conversation_id).await;
            let key = format!("dm:{conversation_id}");
            send_join(writer, next_ref, &key, joined, pending, None).await;
        }

        Cmd::EnableEncryption { conversation_id } => {
            match crate::e2ee::glue::enable(store, api, &conversation_id, false).await {
                Ok(()) => {
                    if let Ok(dms) = api.dm_list().await {
                        set_dms(store, dms).await;
                    }
                    store.emit(CoreEvent::Toast {
                        message: crate::text::tr("e2ee.enabled", "This conversation is now end-to-end encrypted.", &[]),
                    });
                }
                Err(message) => store.emit(CoreEvent::Error { message }),
            }
        }

        Cmd::RefreshActive => {
            let key = message_key(&store.active_channel());
            let (path, _, _) = topic_parts(&key);
            if let Some(id) = key.strip_prefix("dm:").filter(|id| crate::e2ee::glue::is_encrypted(store, id)) {
                crate::e2ee::glue::catch_up(store, api, id, true).await;
            }
            match fetch_messages(api, &path, None).await {
                Ok((mut messages, has_more)) => {
                    if let Some(id) = key.strip_prefix("dm:") {
                        crate::e2ee::glue::show(store, id, &mut messages, true).await;
                    }
                    store.set_messages(&key, messages, has_more);
                    store.set_unread(&key, 0);
                }
                Err(e) => store.emit(CoreEvent::Toast {
                    message: crate::text::tr("core.refreshFailed", "refresh failed: {error}", &[("error", &e.to_string())]),
                }),
            }
        }

        Cmd::LoadOlder => {
            let key = store.command_key();
            if key.is_empty() {
                return;
            }
            let oldest = store.oldest_message_id(&key);
            let has_more = store.has_more(&key);
            if !has_more || oldest.is_none() || store.loading_older() {
                return;
            }
            store.set_loading_older(true);
            let (path, _, _) = topic_parts(&key);
            match fetch_messages(api, &path, oldest.as_deref()).await {
                Ok((mut older, has_more)) => {
                    if let Some(id) = key.strip_prefix("dm:") {
                        crate::e2ee::glue::show(store, id, &mut older, false).await;
                    }
                    store.prepend_messages(&key, older, has_more);
                }
                Err(e) => store.emit(CoreEvent::Toast {
                    message: crate::text::tr("core.historyFailed", "couldn't fetch history: {error}", &[("error", &e.to_string())]),
                }),
            }
            store.set_loading_older(false);
        }

        Cmd::SendClip { channel_id, channel_name, path, text } => {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "clipe.webm".into());
            match tokio::fs::read(&path).await {
                Ok(bytes) => {
                    let key = format!("channel:{channel_id}");
                    // Kept a day on the server, then deleted (`Dissonance.ClipExpiry`).
                    send_with_expiry(store, api, &key, text, vec![(name, bytes, Some("video/webm".into()))], None, Some("1d")).await;
                    store.emit(CoreEvent::Toast { message: crate::text::tr("call.clipSent", "Clip sent to #{channel}", &[("channel", &channel_name)]) });
                }
                Err(e) => store.emit(CoreEvent::Error { message: crate::text::tr("call.clipFailed", "Couldn't make the clip.", &[]) + &format!(" ({e})") }),
            }
            let _ = tokio::fs::remove_file(&path).await;
        }

        Cmd::Send { text } => {
            let key = store.command_key();
            if key.is_empty() {
                store.emit(CoreEvent::Toast {
                    message: crate::text::tr("core.openChannelFirst", "open a channel or DM first", &[]),
                });
            } else {
                // The thread panel's box sends its own files and reply.
                let slot = store.command_slot();
                let files = store.take_pending_uploads(slot);
                let reply_to_id = store.take_pending_reply(slot);
                send_with(store, api, &key, text, files, reply_to_id).await;
            }
        }

        Cmd::Typing { typing } => {
            let key = store.command_key();
            if key.is_empty() {
                return;
            }
            let event = if typing { "typing_start" } else { "typing_stop" };
            ensure_joined(writer, next_ref, joined, pending, &key).await;
            topic_push(writer, next_ref, joined, &key, event, serde_json::json!({})).await;
        }

        Cmd::DeleteMessage { msg_id } => {
            let key = store.command_key();
            if key.is_empty() {
                return;
            }
            ensure_joined(writer, next_ref, joined, pending, &key).await;
            let sent = topic_push(
                writer,
                next_ref,
                joined,
                &key,
                "delete_message",
                serde_json::json!({ "message_id": msg_id }),
            )
            .await;
            if !sent {
                store.emit(CoreEvent::Toast {
                    message: crate::text::tr("core.notJoined", "not joined to that channel", &[]),
                });
            }
        }

        Cmd::EditMessage { msg_id, content } => {
            let key = store.command_key();
            if key.is_empty() {
                return;
            }
            // An end-to-end encrypted message: the new text goes encrypted, through the
            // conversation's sequence. The server refuses it in plain text.
            if let Some(id) = key.strip_prefix("dm:") {
                if store.messages(&key).iter().any(|m| m.id == msg_id && m.encrypted) {
                    if let Err(message) = crate::e2ee::glue::edit(store, api, id, &msg_id, &content).await {
                        store.emit(CoreEvent::Error { message });
                    }
                    return;
                }
            }
            ensure_joined(writer, next_ref, joined, pending, &key).await;
            let sent = topic_push_tracked(
                writer,
                next_ref,
                joined,
                pending,
                &key,
                "edit_message",
                serde_json::json!({ "message_id": msg_id, "content": content }),
            )
            .await;
            if !sent {
                store.emit(CoreEvent::Toast {
                    message: crate::text::tr("core.notJoined", "not joined to that channel", &[]),
                });
            }
        }

        Cmd::React { msg_id, emoji, added } => {
            let key = store.command_key();
            if key.is_empty() {
                return;
            }
            let event = if added { "add_reaction" } else { "remove_reaction" };
            ensure_joined(writer, next_ref, joined, pending, &key).await;
            let sent = topic_push_tracked(
                writer,
                next_ref,
                joined,
                pending,
                &key,
                event,
                serde_json::json!({ "message_id": msg_id, "emoji": emoji }),
            )
            .await;
            if !sent {
                store.emit(CoreEvent::Toast {
                    message: crate::text::tr("core.notJoined", "not joined to that channel", &[]),
                });
            }
        }

        Cmd::ReplyTo { msg_id } => {
            store.set_pending_reply(store.command_slot(), msg_id);
        }

        Cmd::AddAttachment { name, content_type, bytes } => {
            // Over the size limit: never attached, so never sent (the server checks again).
            match crate::uploads::check(&name, content_type.as_deref(), bytes.len() as u64) {
                Some(message) => store.emit(CoreEvent::UploadRejected { message }),
                None => store.add_pending_upload(store.command_slot(), (name, bytes, content_type)),
            }
        }

        Cmd::RemoveAttachment { index } => {
            store.remove_pending_upload(store.command_slot(), index);
        }

        Cmd::ToggleSpoiler { index } => {
            store.toggle_pending_spoiler(store.command_slot(), index);
        }

        Cmd::SetStatus { status } => {
            store.set_status(status.clone());
            let sent = topic_push(
                writer,
                next_ref,
                joined,
                "presence:global",
                "update_status",
                serde_json::json!({ "status": status }),
            )
            .await;
            if !sent {
                tracing::debug!("presence not joined yet; status sent on reconnect");
            }
        }

        Cmd::UpdateProfile {
            display_name,
            bio,
            avatar_url,
            banner_color,
        } => {
            let patch = UpdateMe {
                display_name,
                bio,
                avatar_url,
                banner_color,
                ..Default::default()
            };
            match api.update_me(&patch).await {
                Ok(me) => {
                    push_profile_presence(writer, next_ref, joined, &me).await;
                    store.set_me(me);
                    store.emit(CoreEvent::MeLoaded);
                    store.emit(CoreEvent::Toast {
                        message: crate::text::tr("core.profileUpdated", "profile updated", &[]),
                    });
                }
                Err(e) => store.emit(CoreEvent::Error { message: e.to_string() }),
            }
        }

        Cmd::SetShowGameActivity { value } => {
            store.set_game_enabled(value);
            match api
                .update_me(&UpdateMe {
                    show_game_activity: Some(value),
                    ..Default::default()
                })
                .await
            {
                Ok(me) => store.set_me(me),
                Err(e) => store.emit(CoreEvent::Error { message: e.to_string() }),
            }
        }

        Cmd::SetShowWowStatus { value } => {
            match api
                .update_me(&UpdateMe {
                    show_wow_status: Some(value),
                    ..Default::default()
                })
                .await
            {
                Ok(me) => store.set_me(me),
                Err(e) => store.emit(CoreEvent::Error { message: e.to_string() }),
            }
        }

        Cmd::LoadWowStatus => load_wow_status(store, api),

        Cmd::RefreshActivityBadges => {
            // Back in the window: what's on screen counts as read first.
            mark_active_read(store, writer, next_ref, joined).await;
            refresh_unread(store, api).await;
        }

        // Federation (docs/federation.md 7.1): an identity token from home, traded for a guest
        // session on `domain`; the app starts that session's core.
        Cmd::ConnectGuest { domain, join_code } => connect_guest(store, api, domain, join_code).await,
        Cmd::LoadFederationConnections => {
            if let Ok(list) = api.federation_connections().await {
                store.set_federation_connections(list.clone());
                store.emit(CoreEvent::FederationConnections { domains: list.into_iter().map(|c| c.domain).collect() });
            }
        }
        Cmd::SetFederationNotify { domain, notify } => match api.set_federation_notify(&domain, notify).await {
            Ok(list) => {
                let name = list.iter().find(|c| c.domain == domain).and_then(|c| c.name.clone()).unwrap_or_else(|| domain.clone());
                store.set_federation_connections(list);
                let key = if notify { "settings.account.federatedNotifyOn" } else { "settings.account.federatedNotifyOff" };
                let fallback = if notify { "Mentions on {name} will notify you" } else { "Mentions on {name} won't notify you" };
                store.emit(CoreEvent::Toast { message: crate::text::tr(key, fallback, &[("name", &name)]) });
            }
            Err(_) => store.emit(CoreEvent::Error {
                message: crate::text::tr("settings.account.federatedNotifyFailed", "Couldn't change the mention notifications", &[]),
            }),
        },

        Cmd::JoinServer { code } => match api.join_server(&code).await {
            Ok(server) => {
                store.emit(CoreEvent::Toast {
                    message: crate::text::tr("core.joinedServer", "joined \"{name}\"", &[("name", &server.name)]),
                });
                match api.servers().await {
                    Ok(servers) => store.set_servers(servers),
                    Err(e) => store.emit(CoreEvent::Error { message: e.to_string() }),
                }
                store.emit(CoreEvent::ServerJoined { server_id: server.id });
            }
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        Cmd::DmUser { user_id, text } => {
            let sent = match api.dm_open(&user_id).await {
                Ok(conv) => {
                    let id = conv.id.clone();
                    // The conversation as the app keeps it (encrypted, if this device
                    // knows it is), before anything is written to it.
                    store.add_or_update_dm(conv);
                    dm_text(store, api, &id, text).await
                }
                Err(e) => Err(api_message(&e)),
            };
            let (ok, message) = match sent {
                Ok(()) => (true, String::new()),
                Err(message) => (false, message),
            };
            store.emit(CoreEvent::DmSent { user_id, ok, message });
        }

        Cmd::LoadFriends => refresh_friends(store, api).await,

        Cmd::SendFriendRequest { target } => {
            let (ok, message) = match api.send_friend_request(&target).await {
                Ok(()) => (true, format!("friend request sent to {target}")),
                Err(e) => (false, api_message(&e)),
            };
            if ok {
                refresh_friends(&store, &api).await;
            }
            store.emit(CoreEvent::FriendRequestSent { target, ok, message });
        }

        Cmd::AcceptFriendRequest { id } => {
            if let Err(e) = api.accept_friend_request(&id).await {
                store.emit(CoreEvent::Error { message: api_message(&e) });
            }
            refresh_friends(&store, &api).await;
        }

        Cmd::DeclineFriendRequest { id } => {
            if let Err(e) = api.decline_friend_request(&id).await {
                store.emit(CoreEvent::Error { message: api_message(&e) });
            }
            refresh_friends(&store, &api).await;
        }

        Cmd::RemoveFriend { user_id } => {
            if let Err(e) = api.remove_friend(&user_id).await {
                store.emit(CoreEvent::Error { message: api_message(&e) });
            }
            refresh_friends(&store, &api).await;
        }

        Cmd::Nudge { user_id } => {
            use crate::api::ApiError;
            // Their name for the toast: a friend's, else what presence knows.
            let name = store
                .friends()
                .into_iter()
                .find(|f| f.id == user_id)
                .map(|f| f.display_name)
                .or_else(|| store.presence_entry(&user_id).map(|p| p.display_name))
                .unwrap_or_default();
            let (ok, retry_after, message) = match api.nudge(&user_id).await {
                Ok(()) => (true, None, crate::text::tr("nudge.sent", "You nudged {name}", &[("name", &name)])),
                Err(ApiError::Status(body, 429)) => (
                    false,
                    body.get("retryAfter").and_then(|v| v.as_u64()).or(Some(300)),
                    crate::text::tr("nudge.cooling", "You nudged them a moment ago", &[]),
                ),
                Err(ApiError::Status(body, 403))
                    if body.get("error").and_then(|v| v.as_str()) == Some("nudges_disabled") =>
                {
                    (false, None, crate::text::tr("nudge.disabled", "{name} turned nudges off", &[("name", &name)]))
                }
                Err(e) => (false, None, api_message(&e)),
            };
            store.emit(CoreEvent::NudgeResult { user_id, ok, retry_after, message });
        }

        Cmd::OpenDm { user_id } => match api.dm_open(&user_id).await {
            Ok(conv) => {
                let id = conv.id.clone();
                store.add_or_update_dm(conv);
                leave_current(store, writer, next_ref, joined).await;
                store.set_selection(
                    Selection::Home,
                    crate::store::ChannelRef { channel_id: None, conversation_id: Some(id.clone()) },
                );
                enter_dm(store, api, &id).await;
                send_join(writer, next_ref, &format!("dm:{id}"), joined, pending, None).await;
            }
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        Cmd::LoadProfile { user_id } => {
            let ok = match api.profile(&user_id).await {
                Ok(p) => {
                    store.set_profile(p);
                    true
                }
                Err(e) => {
                    tracing::debug!("profile {user_id}: {e}");
                    false
                }
            };
            store.emit(CoreEvent::ProfileLoaded { user_id, ok });
        }

        Cmd::LoadWowArmory { user_id, character_key, locale } => {
            let key = (user_id, character_key);
            store.set_armory(key.clone(), crate::store::ArmoryState::Loading);
            // The server asks Blizzard's site: seconds, off the session loop.
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move {
                let state = match api.wow_armory(&key.0, key.1.as_deref(), &locale).await {
                    Ok(c) => crate::store::ArmoryState::Ready(Arc::new(c)),
                    Err(crate::api::ApiError::Status(_, code)) => crate::store::ArmoryState::Failed(code),
                    Err(e) => {
                        tracing::debug!("wow armory: {e}");
                        crate::store::ArmoryState::Failed(0)
                    }
                };
                store.set_armory(key, state);
            });
        }

        Cmd::CreateServer { name, trial } => match api.create_server(&name, None, trial).await {
            Ok(server) => {
                match api.servers().await {
                    Ok(servers) => store.set_servers(servers),
                    Err(e) => store.emit(CoreEvent::Error { message: e.to_string() }),
                }
                store.emit(CoreEvent::ServerJoined { server_id: server.id });
            }
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        // Nothing to tell the person when it fails: the page keeps what it had.
        Cmd::LoadPlan { server_id } => refresh_plan(store, api, &server_id).await,
        Cmd::LoadBilling { server_id } => refresh_billing(store, api, &server_id).await,

        Cmd::StartCheckout { server_id, cycle, seats } => {
            // The server asks the payment provider: seconds, off the session loop.
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move {
                match api.start_checkout(&server_id, &cycle, seats).await {
                    Ok(checkout) => {
                        store.emit(CoreEvent::CheckoutStarted { server_id, subscription_id: checkout.subscription.id, url: checkout.url })
                    }
                    Err(e) => store.emit(CoreEvent::CheckoutFailed { server_id, message: api_message(&e) }),
                }
            });
        }

        Cmd::ConfirmPayment { server_id, subscription_id, quiet } => {
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move {
                // The provider can take a moment to tell the server: a person who asked
                // waits for a few tries.
                let tries = if quiet { 1 } else { CONFIRM_PAYMENT_TRIES };
                let mut answer = api.sync_subscription(&server_id, &subscription_id).await;
                for _ in 1..tries {
                    if !answer.as_ref().is_ok_and(|s| s.pending()) {
                        break;
                    }
                    tokio::time::sleep(CONFIRM_PAYMENT_WAIT).await;
                    answer = api.sync_subscription(&server_id, &subscription_id).await;
                }
                if let Err(e) = &answer {
                    tracing::debug!("payment check: {e}");
                }
                // Paid: the server, its plan and its seats, wherever they are shown.
                if answer.as_ref().is_ok_and(|s| !s.pending()) {
                    refresh_server(&store, &api, &server_id).await;
                    refresh_plan(&store, &api, &server_id).await;
                    refresh_billing(&store, &api, &server_id).await;
                }
                store.emit(CoreEvent::PaymentChecked { server_id, subscription_id, subscription: answer.ok(), quiet });
            });
        }

        Cmd::CancelSubscription { server_id, subscription_id } => {
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move {
                match api.cancel_subscription(&server_id, &subscription_id).await {
                    Ok(cancelled) => {
                        refresh_billing(&store, &api, &server_id).await;
                        refresh_plan(&store, &api, &server_id).await;
                        store.emit(CoreEvent::RenewalCancelled { server_id, paid_until: cancelled.paid_until });
                    }
                    Err(e) => store.emit(CoreEvent::RenewalCancelFailed { server_id, message: api_message(&e) }),
                }
            });
        }

        Cmd::LoadInvites { server_id } => match api.server_invites(&server_id).await {
            Ok(list) => {
                store.set_invites(&server_id, list);
                store.emit(CoreEvent::InvitesLoaded { server_id });
            }
            Err(e) => {
                store.emit(CoreEvent::Error { message: api_message(&e) });
                store.emit(CoreEvent::InviteError { server_id });
            }
        },

        Cmd::CreateInvite { server_id } => match api.create_invite(&server_id).await {
            Ok(invite) => {
                let code = invite.code.clone();
                let mut list = store.invites(&server_id);
                list.insert(0, invite);
                store.set_invites(&server_id, list);
                store.emit(CoreEvent::InviteMinted { server_id, code });
            }
            Err(e) => {
                store.emit(CoreEvent::Error { message: api_message(&e) });
                store.emit(CoreEvent::InviteError { server_id });
            }
        },

        Cmd::DeleteInvite { server_id, code } => match api.delete_invite(&server_id, &code).await {
            Ok(()) => {
                let list = store.invites(&server_id).into_iter().filter(|i| i.code != code).collect();
                store.set_invites(&server_id, list);
            }
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        Cmd::Search { server_id, query, before } => {
            let paging = before.is_some();
            if paging {
                store.update_search(|s| s.loading = true);
            } else {
                store.set_search(Some(crate::store::SearchState {
                    server_id: server_id.clone(),
                    query: query.clone(),
                    loading: true,
                    ..Default::default()
                }));
            }
            match api.search(&server_id, &query, before.as_deref()).await {
                Ok(page) => store.update_search(|s| {
                    // The box may have moved on to another query meanwhile.
                    if s.query != query || s.server_id != server_id {
                        return;
                    }
                    if paging {
                        s.results.extend(page.results);
                    } else {
                        s.results = page.results;
                    }
                    s.has_more = page.has_more;
                    s.loading = false;
                    s.error = None;
                }),
                Err(e) => {
                    let message = api_message(&e);
                    store.update_search(|s| {
                        s.loading = false;
                        s.error = Some(message);
                    });
                }
            }
            store.emit(CoreEvent::SearchResults);
        }

        Cmd::LeaveServer { server_id } => match api.leave_server(&server_id).await {
            Ok(()) => server_gone(store, api, writer, next_ref, joined, &server_id).await,
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        Cmd::DeleteServer { server_id } => match api.delete_server(&server_id).await {
            Ok(()) => server_gone(store, api, writer, next_ref, joined, &server_id).await,
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        Cmd::TransferServer { server_id, user_id, name } => match api.transfer_server(&server_id, &user_id).await {
            Ok(()) => {
                refresh_server(store, api, &server_id).await;
                store.emit(CoreEvent::Toast {
                    message: crate::text::tr("serverSettings.transfer.done", "The server now belongs to {name}", &[("name", &name)]),
                });
            }
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        Cmd::UpdateServer { server_id, name, description, icon, banner } => {
            let mut patch = serde_json::Map::new();
            if let Some(n) = name {
                patch.insert("name".into(), n.into());
            }
            if let Some(d) = description {
                patch.insert("description".into(), d.into());
            }
            if let Some(i) = icon {
                patch.insert("icon_url".into(), i.map(serde_json::Value::String).unwrap_or(serde_json::Value::Null));
            }
            if let Some(b) = banner {
                let (from, to) = b.map_or((serde_json::Value::Null, serde_json::Value::Null), |(f, t)| (f.into(), t.into()));
                patch.insert("banner_from".into(), from);
                patch.insert("banner_to".into(), to);
            }
            let result = api.update_server(&server_id, &serde_json::Value::Object(patch)).await.map(|_| ());
            server_saved(store, api, &server_id, result).await;
        }

        Cmd::SetServerAllowGuests { server_id, value } => {
            let result = api.update_server(&server_id, &serde_json::json!({ "allow_guests": value })).await.map(|_| ());
            server_saved(store, api, &server_id, result).await;
        }

        Cmd::UploadServerIcon { server_id, name, content_type, bytes } => {
            let result = match api.upload_file(name, content_type.as_deref(), bytes).await {
                Ok(up) => api
                    .update_server(&server_id, &serde_json::json!({ "icon_url": up.url }))
                    .await
                    .map(|_| ()),
                Err(e) => Err(e),
            };
            server_saved(store, api, &server_id, result).await;
        }

        Cmd::CreateChannel { server_id, name, kind, category_id, topic, open } => {
            let body = serde_json::json!({ "name": name, "type": kind, "category_id": category_id, "topic": topic });
            let result = api.create_channel(&server_id, &body).await;
            let created = result.as_ref().ok().map(|c| c.id.clone());
            server_saved(store, api, &server_id, result.map(|_| ())).await;
            // After the refresh, so the new channel is in the server detail.
            if let Some(channel_id) = created.filter(|_| open) {
                store.emit(CoreEvent::OpenChannel { server_id, channel_id });
            }
        }

        Cmd::UpdateChannel { server_id, channel_id, name, topic, slowmode } => {
            let mut body = serde_json::Map::new();
            if let Some(n) = name {
                body.insert("name".into(), n.into());
            }
            if let Some(s) = slowmode {
                body.insert("slowmode_seconds".into(), s.into());
            }
            if let Some(t) = topic {
                body.insert("topic".into(), t.map(serde_json::Value::String).unwrap_or(serde_json::Value::Null));
            }
            let result = api.update_channel(&server_id, &channel_id, &serde_json::Value::Object(body)).await.map(|_| ());
            server_saved(store, api, &server_id, result).await;
        }

        Cmd::DeleteChannel { server_id, channel_id } => {
            let result = api.delete_channel(&server_id, &channel_id).await;
            if result.is_ok() && store.active_channel().channel_id.as_deref() == Some(channel_id.as_str()) {
                leave_current(store, writer, next_ref, joined).await;
                store.set_selection(Selection::Server(server_id.clone()), crate::store::ChannelRef::default());
            }
            server_saved(store, api, &server_id, result).await;
        }

        Cmd::CreateCategory { server_id, name } => {
            let result = api.create_category(&server_id, &name).await.map(|_| ());
            server_saved(store, api, &server_id, result).await;
        }

        Cmd::LoadRoles { server_id } => match api.roles(&server_id).await {
            Ok(roles) => store.set_server_roles(&server_id, roles),
            Err(e) => store.emit(CoreEvent::Toast { message: crate::text::tr("core.loadRolesFailed", "couldn't load roles: {error}", &[("error", &api_message(&e))]) }),
        },

        Cmd::CreateRole { server_id } => match api.create_role(&server_id, &serde_json::json!({})).await {
            Ok(role) => {
                refresh_server(store, api, &server_id).await;
                store.emit(CoreEvent::RoleCreated { server_id, role_id: role.id });
            }
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        Cmd::CreateSuggestedRole { server_id, name, color, permissions } => {
            let body = serde_json::json!({ "name": name, "color": color, "hoist": true, "permissions": permissions });
            match api.create_role(&server_id, &body).await {
                Ok(_) => {
                    refresh_server(store, api, &server_id).await;
                    store.emit(CoreEvent::Toast { message: crate::text::tr("serverSettings.roles.suggest.created", "{name} role created", &[("name", &name)]) });
                }
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
        }

        Cmd::UpdateRole { server_id, role_id, name, color, hoist, permissions } => {
            let mut body = serde_json::Map::new();
            if let Some(n) = name {
                body.insert("name".into(), n.into());
            }
            if let Some(c) = color {
                body.insert("color".into(), c.map(serde_json::Value::String).unwrap_or(serde_json::Value::Null));
            }
            if let Some(h) = hoist {
                body.insert("hoist".into(), h.into());
            }
            if let Some(p) = permissions {
                body.insert("permissions".into(), p.into());
            }
            let result = api.update_role(&server_id, &role_id, &serde_json::Value::Object(body)).await.map(|_| ());
            server_saved(store, api, &server_id, result).await;
        }

        Cmd::DeleteRole { server_id, role_id } => {
            let result = api.delete_role(&server_id, &role_id).await;
            server_saved(store, api, &server_id, result).await;
        }

        Cmd::ReorderRoles { server_id, role_ids } => {
            let result = api.reorder_roles(&server_id, &role_ids).await;
            server_saved(store, api, &server_id, result).await;
        }

        // My app sounds: already shown (the app set the store); the account's answer wins.
        Cmd::SetSoundSettings { settings } => match api.put_sound_settings(&settings).await {
            Ok(view) => store.set_app_sounds(view),
            Err(e) => {
                tracing::warn!("saving the sounds failed: {e}");
                store.emit(CoreEvent::Toast { message: crate::text::tr("settings.sounds.saveFailed", "Couldn't save your sounds. Try again.", &[]) });
                load_app_sounds(store, api).await;
            }
        },
        Cmd::AddAppSound { name, bytes } => match api.upload_app_sound(&name, bytes.clone()).await {
            Ok((sound, view)) => {
                let _ = crate::cues::put_own(&sound.url, bytes);
                store.set_app_sounds(view);
            }
            Err(e) => {
                tracing::warn!("adding a sound failed: {e}");
                store.emit(CoreEvent::Toast { message: app_sound_refusal(&e) });
            }
        },
        Cmd::RenameAppSound { id, name } => match api.rename_app_sound(&id, &name).await {
            Ok(view) => store.set_app_sounds(view),
            Err(e) => {
                tracing::warn!("renaming a sound failed: {e}");
                store.emit(CoreEvent::Toast { message: crate::text::tr("settings.sounds.saveFailed", "Couldn't save your sounds. Try again.", &[]) });
                load_app_sounds(store, api).await;
            }
        },
        Cmd::ImportSounds { sounds } => {
            let mut new_ids = std::collections::HashMap::new();
            let mut failed = 0usize;
            for (key, file) in &sounds.custom {
                let name: String = file.name.rsplit_once('.').map_or(file.name.as_str(), |(n, _)| n).trim().chars().take(32).collect();
                let name = if name.is_empty() { crate::text::tr("settings.sounds.own.defaultName", "My sound", &[]) } else { name };
                let added = match file.bytes() {
                    Some(bytes) => api.upload_app_sound(&name, bytes.clone()).await.ok().map(|(sound, view)| (sound, view, bytes)),
                    None => None,
                };
                match added {
                    Some((sound, view, bytes)) => {
                        let _ = crate::cues::put_own(&sound.url, bytes);
                        new_ids.insert(key.clone(), sound.id);
                        store.set_app_sounds(view);
                    }
                    None => failed += 1,
                }
            }
            match api.put_sound_settings(&crate::profile::sound_settings(&sounds, &new_ids)).await {
                Ok(view) => store.set_app_sounds(view),
                Err(e) => {
                    tracing::warn!("saving the file's sounds failed: {e}");
                    failed += 1;
                }
            }
            if failed > 0 {
                let count = failed.to_string();
                store.emit(CoreEvent::Toast {
                    message: crate::text::tr("profileFile.soundsFailed", "{count} sounds in the file couldn't be used and kept the app's sound.", &[("count", &count)]),
                });
            }
        }
        Cmd::DeleteAppSound { id } => match api.delete_app_sound(&id).await {
            Ok(view) => store.set_app_sounds(view),
            Err(e) => {
                tracing::warn!("deleting a sound failed: {e}");
                store.emit(CoreEvent::Toast { message: crate::text::tr("settings.sounds.saveFailed", "Couldn't save your sounds. Try again.", &[]) });
            }
        },

        // My server rail: shown at once; the last saved one comes back if it fails.
        Cmd::SetRail { items } => {
            let previous = store.rail_saved();
            store.set_rail(Some(items.clone()));
            match api.put_rail(&items).await {
                Ok(saved) => store.set_rail(Some(saved)),
                Err(e) => {
                    tracing::warn!("saving the rail failed: {e}");
                    store.set_rail(previous);
                    store.emit(CoreEvent::Toast { message: crate::text::tr("rail.saveFailed", "Couldn't save your server order.", &[]) });
                }
            }
        }

        Cmd::LoadServerDetail { server_id } => refresh_server(store, api, &server_id).await,

        Cmd::SetMemberRole { server_id, user_id, role_id, add } => {
            let result = api.set_member_role(&server_id, &user_id, &role_id, add).await;
            server_saved(store, api, &server_id, result).await;
        }

        Cmd::LoadMemberOverview { server_id, user_id } => {
            let result = api.member_overview(&server_id, &user_id).await.map_err(|e| api_message(&e));
            store.emit(CoreEvent::MemberOverviewLoaded { user_id, result });
        }

        Cmd::LoadMemberMessages { server_id, user_id, before, query } => {
            let result = api.member_messages(&server_id, &user_id, before.as_deref(), &query).await.map_err(|e| api_message(&e));
            store.emit(CoreEvent::MemberMessagesLoaded { user_id, query, before, result });
        }

        Cmd::SetWelcomeChannel { server_id, channel_id } => {
            let result = api.update_server(&server_id, &serde_json::json!({ "welcome_channel_id": channel_id })).await.map(|_| ());
            server_saved(store, api, &server_id, result).await;
        }

        Cmd::SetMemberVoiceMute { server_id, user_id, name, muted } => {
            match api.set_voice_mute(&server_id, &user_id, muted).await {
                Ok(()) => {
                    // The member's `voiceMuted` lives in the server detail.
                    refresh_server(store, api, &server_id).await;
                    let message = if muted {
                        format!("{name} is now muted in this server's calls, for everyone")
                    } else {
                        format!("{name} can speak again")
                    };
                    store.emit(CoreEvent::Toast { message });
                }
                Err(e) => store.emit(CoreEvent::Toast { message: crate::text::tr("core.muteFailed", "couldn't change the mute: {error}", &[("error", &api_message(&e))]) }),
            }
        }

        Cmd::DisconnectMemberVoice { server_id, user_id, name } => {
            match api.voice_disconnect(&server_id, &user_id).await {
                Ok(()) => store.emit(CoreEvent::Toast { message: crate::text::tr("core.disconnectedFromCall", "{name} was disconnected from the call", &[("name", &name)]) }),
                Err(e) => store.emit(CoreEvent::Toast { message: crate::text::tr("core.disconnectFailed", "couldn't disconnect: {error}", &[("error", &api_message(&e))]) }),
            }
        }

        Cmd::MoveMemberVoice { server_id, user_id, name, channel_id, channel_name } => {
            match api.voice_move(&server_id, &user_id, &channel_id).await {
                Ok(()) => store.emit(CoreEvent::Toast { message: crate::text::tr("person.moved", "{name} was moved to {channel}", &[("name", &name), ("channel", &channel_name)]) }),
                Err(e) => store.emit(CoreEvent::Toast {
                    message: format!("{}: {}", crate::text::tr("person.moveFailed", "Couldn't move them", &[]), api_message(&e)),
                }),
            }
        }

        Cmd::KickMember { server_id, user_id } => {
            let result = api.kick_member(&server_id, &user_id).await;
            server_saved(store, api, &server_id, result).await;
        }

        Cmd::BanMember { server_id, user_id, reason } => {
            let result = api.ban_member(&server_id, &user_id, reason.as_deref()).await;
            if result.is_ok() && store.bans(&server_id).is_some() {
                load_bans(store, api, &server_id).await;
            }
            server_saved(store, api, &server_id, result).await;
        }

        Cmd::LoadBans { server_id } => load_bans(store, api, &server_id).await,

        Cmd::LoadAutoMod { server_id } => {
            if let Ok(settings) = api.automod(&server_id).await {
                store.set_automod(&server_id, settings);
            }
        }

        Cmd::UpdateAutoMod { server_id, enabled, words } => match api.update_automod(&server_id, enabled, words.as_deref()).await {
            Ok(settings) => store.set_automod(&server_id, settings),
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        Cmd::LoadModFlags { server_id, closed } => {
            if let Ok(list) = api.mod_flags(&server_id, closed).await {
                store.set_mod_flags(&server_id, closed, list);
            }
        }

        Cmd::ResolveFlag { server_id, flag_id, action, toast } => match api.resolve_flag(&server_id, &flag_id, &action).await {
            Ok(()) => {
                refresh_automod(store, api, &server_id).await;
                store.emit(CoreEvent::Toast { message: toast });
            }
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        Cmd::Unban { server_id, user_id, name } => match api.unban(&server_id, &user_id).await {
            Ok(()) => {
                load_bans(store, api, &server_id).await;
                store.emit(CoreEvent::Toast { message: crate::text::tr("serverSettings.bans.unbanned", "{name} was unbanned", &[("name", &name)]) });
            }
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        Cmd::TimeoutMember { server_id, user_id, name, seconds, label } => {
            match api.timeout_member(&server_id, &user_id, seconds).await {
                Ok(()) => {
                    // `timedOutUntil` lives in the server detail.
                    refresh_server(store, api, &server_id).await;
                    let message = if seconds == 0 {
                        crate::text::tr("moderation.timeout.lifted", "{name}'s timeout was removed", &[("name", &name)])
                    } else {
                        crate::text::tr("moderation.timeout.done", "{name} is timed out for {time}", &[("name", &name), ("time", &label)])
                    };
                    store.emit(CoreEvent::Toast { message });
                }
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
        }

        Cmd::SuppressEmbeds { msg_id } => {
            let key = message_key(&store.active_channel());
            if !key.is_empty() {
                ensure_joined(writer, next_ref, joined, pending, &key).await;
                let _ = topic_push(writer, next_ref, joined, &key, "suppress_embeds", serde_json::json!({ "message_id": msg_id })).await;
            }
        }

        Cmd::PinMessage { msg_id, pinned } => {
            let key = message_key(&store.active_channel());
            if key.is_empty() {
                return;
            }
            let event = if pinned { "pin_message" } else { "unpin_message" };
            ensure_joined(writer, next_ref, joined, pending, &key).await;
            let sent = topic_push(writer, next_ref, joined, &key, event, serde_json::json!({ "message_id": msg_id })).await;
            if !sent {
                store.emit(CoreEvent::Toast { message: crate::text::tr("core.notJoined", "not joined to that channel", &[]) });
            }
        }

        Cmd::LoadPolls { channel_id } => match api.polls(&channel_id).await {
            Ok(polls) => {
                store.set_channel_polls(&channel_id, polls);
                store.emit(CoreEvent::PollsChanged);
            }
            Err(e) => store.emit(CoreEvent::PollError { message: api_message(&e) }),
        },

        Cmd::LoadPoll { poll_id } => match api.poll(&poll_id).await {
            Ok(poll) => {
                store.upsert_poll(poll);
                store.emit(CoreEvent::PollsChanged);
            }
            Err(e) => {
                tracing::debug!("poll {poll_id}: {e}");
                store.emit(CoreEvent::PollLoadFailed { poll_id });
            }
        },

        Cmd::CreatePoll { scope, channel_id, title, options, allow_suggestions, multiple_choice, allow_comments, expires_at, announce } => {
            let body = serde_json::json!({
                "scope": scope,
                "channel_id": channel_id,
                "title": title,
                // A text, or a text with its moment (a date poll).
                "options": options.iter().map(|(text, at)| match at {
                    Some(at) => serde_json::json!({ "text": text, "starts_at": at }),
                    None => serde_json::json!(text),
                }).collect::<Vec<_>>(),
                "allow_suggestions": allow_suggestions,
                "multiple_choice": multiple_choice,
                "allow_comments": allow_comments,
                "expires_at": expires_at,
            });
            match api.create_poll(&body).await {
                Ok(poll) => {
                    if announce {
                        // The web announces polls with a tagged chat message.
                        let msg = crate::models::ChannelMessageIn {
                            content: format!("[POLL:{}] {}", poll.id, poll.title),
                            reply_to_id: None,
                            attachments: None,
                        };
                        let sent = if scope == "dm" {
                            dm_text(store, api, &channel_id, msg.content.clone()).await
                        } else {
                            api.channel_send(&channel_id, &msg).await.map(|_| ()).map_err(|e| api_message(&e))
                        };
                        if let Err(error) = sent {
                            // The poll exists; only the chat post failed.
                            store.emit(CoreEvent::Toast {
                                message: crate::text::tr("core.pollAnnounceFailed", "poll created, but announcing it in the chat failed: {error}", &[("error", &error)]),
                            });
                        }
                    }
                    store.upsert_poll(poll);
                    store.emit(CoreEvent::PollsChanged);
                    store.emit(CoreEvent::PollCreated { ok: true, message: String::new() });
                }
                Err(e) => store.emit(CoreEvent::PollCreated { ok: false, message: api_message(&e) }),
            }
        }

        Cmd::VotePoll { poll_id, option_id } => poll_result(store, api.vote_poll(&poll_id, &option_id).await),

        // "Não vou mais": out of my calendar at once (back if the server says no); undo puts it back.
        Cmd::CalendarGoing { event_id, attend } => {
            let before = if attend {
                store.calendar_rejoining(&event_id);
                None
            } else {
                store.remove_calendar_event(&event_id)
            };
            match api.calendar_going(&event_id, attend).await {
                Ok(event) => {
                    if attend {
                        store.put_calendar_event(event);
                    }
                }
                // Already that way (two devices): nothing to undo.
                Err(ApiError::Status(_, 409)) => {}
                Err(e) => {
                    tracing::warn!("calendar going failed: {e}");
                    if let Some(event) = before.clone() {
                        store.put_calendar_event(event);
                    }
                    if let Some(event) = before.or_else(|| store.calendar_event(&event_id)) {
                        store.emit(CoreEvent::CalendarNotice { kind: crate::CalendarNoticeKind::Failed, event: Box::new(event), by: None });
                    }
                }
            }
        }
        Cmd::LoadMyThemes => match api.themes_mine().await {
            Ok(themes) => store.emit(CoreEvent::MyThemes { themes }),
            Err(e) => tracing::debug!("themes load failed: {e}"),
        },
        Cmd::LoadThemeGallery { sort, query, base, page } => match api.themes_gallery(sort, &query, base.as_deref(), page).await {
            Ok((themes, more)) => store.emit(CoreEvent::ThemeGallery { page, themes, more, failed: false }),
            Err(e) => {
                tracing::debug!("theme gallery failed: {e}");
                store.emit(CoreEvent::ThemeGallery { page, themes: vec![], more: false, failed: true });
            }
        },
        Cmd::SaveTheme { id, body } => {
            let created = id.is_none();
            match serde_json::to_value(&body) {
                Ok(json) => match api.theme_save(id.as_deref(), &json).await {
                    Ok(theme) => store.emit(CoreEvent::ThemeSaved { theme: Box::new(theme), created }),
                    Err(e) => store.emit(CoreEvent::ThemeError { code: theme_error(&e) }),
                },
                Err(_) => store.emit(CoreEvent::ThemeError { code: "invalid_theme".into() }),
            }
        }
        Cmd::PublishTheme { id, published, name, description } => {
            let mut body = serde_json::json!({ "published": published });
            if let Some(n) = name {
                body["name"] = serde_json::json!(n);
            }
            if let Some(d) = description {
                body["description"] = serde_json::json!(d);
            }
            match api.theme_save(Some(&id), &body).await {
                Ok(theme) => store.emit(CoreEvent::ThemeSaved { theme: Box::new(theme), created: false }),
                Err(e) => store.emit(CoreEvent::ThemeError { code: theme_error(&e) }),
            }
        }
        Cmd::DeleteTheme { id } => match api.theme_delete(&id).await {
            Ok(()) => store.emit(CoreEvent::ThemeDeleted { id }),
            Err(e) => store.emit(CoreEvent::ThemeError { code: theme_error(&e) }),
        },
        Cmd::UseTheme { id } => match api.theme_use(&id).await {
            Ok(theme) => store.emit(CoreEvent::ThemeSaved { theme: Box::new(theme), created: false }),
            Err(e) => tracing::debug!("theme use failed: {e}"),
        },
        Cmd::CalendarCreate { title, starts_at, description, invitees, server } => {
            match api.calendar_create(&title, &starts_at, description.as_deref(), &invitees, server.as_deref()).await {
                Ok(event) => {
                    store.put_calendar_event(event.clone());
                    store.emit(CoreEvent::CalendarCreated { event: Some(Box::new(event)), problem: None });
                }
                Err(e) => {
                    tracing::warn!("calendar create failed: {e}");
                    let problem = match &e {
                        ApiError::Status(body, 422) => body
                            .get("field")
                            .and_then(|v| v.as_str())
                            .or_else(|| body.get("error").and_then(|v| v.as_str()).filter(|c| *c == "not_invitable"))
                            .unwrap_or("failed")
                            .to_string(),
                        _ => "failed".to_string(),
                    };
                    store.emit(CoreEvent::CalendarCreated { event: None, problem: Some(problem) });
                }
            }
        }
        Cmd::CalendarAccept { event_id } => match api.calendar_accept(&event_id).await {
            Ok(event) => {
                store.put_calendar_event(event);
            }
            // Already answered (another device).
            Err(ApiError::Status(_, 409)) => {}
            Err(e) => {
                tracing::warn!("calendar accept failed: {e}");
                if let Some(event) = store.calendar_event(&event_id) {
                    store.emit(CoreEvent::CalendarNotice { kind: crate::CalendarNoticeKind::AcceptFailed, event: Box::new(event), by: None });
                }
            }
        },
        Cmd::CalendarPeople { query } => match api.calendar_people(&query).await {
            Ok(people) => store.emit(CoreEvent::CalendarPeople { query, people }),
            Err(e) => tracing::debug!("calendar people failed: {e}"),
        },
        Cmd::CalendarServers => match api.calendar_servers().await {
            Ok(servers) => store.emit(CoreEvent::CalendarServers { servers }),
            Err(e) => tracing::debug!("calendar servers failed: {e}"),
        },
        Cmd::InboxLoad { tab, more } => load_inbox(store, api, Some(tab), more).await,
        // At once here; the socket's `inbox_read` / `inbox_removed` then change nothing.
        Cmd::InboxRead { ids } => {
            store.update_inbox(|i| i.apply_read(ids.as_deref()));
            if let Err(e) = api.inbox_read(ids.as_deref()).await {
                tracing::debug!("inbox read failed: {e}");
            }
        }
        Cmd::InboxRemove { id } => {
            store.update_inbox(|i| i.apply_removed(std::slice::from_ref(&id)));
            if let Err(e) = api.inbox_remove(&id).await {
                tracing::debug!("inbox remove failed: {e}");
            }
        }
        Cmd::CalendarCancel { event_id } => match api.calendar_cancel(&event_id).await {
            Ok(()) => {
                store.remove_calendar_event(&event_id);
            }
            Err(e) => {
                tracing::warn!("calendar cancel failed: {e}");
                if let Some(event) = store.calendar_event(&event_id) {
                    store.emit(CoreEvent::CalendarNotice { kind: crate::CalendarNoticeKind::Failed, event: Box::new(event), by: None });
                }
            }
        },
        Cmd::SuggestPollOption { poll_id, text } => poll_result(store, api.suggest_poll_option(&poll_id, &text).await),
        Cmd::CommentPoll { poll_id, text } => poll_result(store, api.comment_poll(&poll_id, &text).await),
        Cmd::SetPollClosed { poll_id, closed } => poll_result(store, api.set_poll_closed(&poll_id, closed).await),

        Cmd::DeletePoll { poll_id } => match api.delete_poll(&poll_id).await {
            Ok(()) => {
                store.remove_poll(&poll_id);
                store.emit(CoreEvent::PollsChanged);
            }
            Err(e) => store.emit(CoreEvent::PollError { message: api_message(&e) }),
        },

        Cmd::MuteChannel { channel_id, muted, minutes } => {
            let result = if muted { api.mute_channel(&channel_id, minutes).await } else { api.unmute_channel(&channel_id).await.map(|()| None) };
            match result {
                Ok(until) => {
                    store.set_channel_muted(&channel_id, muted, until.as_deref());
                    store.emit(CoreEvent::MutedChanged);
                    store.emit(CoreEvent::Toast {
                        message: if muted { crate::text::tr("core.focusMuted", "Focus mode: channel muted", &[]) } else { crate::text::tr("core.focusUnmuted", "Channel notifications back on", &[]) },
                    });
                }
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
        }

        Cmd::SetNotificationLevel { channel_id, level } => match api.set_notification_level(&channel_id, &level).await {
            Ok(()) => {
                store.set_notification_level(&channel_id, &level);
                store.emit(CoreEvent::MutedChanged);
            }
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        // The counts follow with the `server_notifications` event.
        Cmd::MuteServer { server_id, muted, minutes } => {
            let result = if muted { api.mute_server(&server_id, minutes).await } else { api.unmute_server(&server_id).await };
            match result {
                Ok(settings) => store.put_server_notifications(settings),
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
        }

        Cmd::SetServerNotifications { server_id, choices } => match api.update_server_notifications(&server_id, &choices).await {
            Ok(settings) => store.put_server_notifications(settings),
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        Cmd::LoadFocusSummary { channel_id } => match api.focus_summary(&channel_id).await {
            Ok(s) => {
                store.set_focus_summary(&channel_id, s);
                store.emit(CoreEvent::FocusSummaryLoaded { channel_id });
            }
            Err(e) => store.emit(CoreEvent::Toast { message: crate::text::tr("core.focusSummaryFailed", "couldn't load the focus summary: {error}", &[("error", &api_message(&e))]) }),
        },

        Cmd::CreateReminder { scope, message_id, remind_at } => {
            let (ok, message) = match api.create_reminder(&scope, &message_id, &remind_at).await {
                Ok(_) => (true, "Reminder set".to_string()),
                Err(crate::api::ApiError::Status(_, 429)) => (false, "You already have too many pending reminders.".to_string()),
                Err(crate::api::ApiError::Status(_, 403 | 404)) => (false, "Couldn't set a reminder for this message.".to_string()),
                Err(e) => (false, api_message(&e)),
            };
            store.emit(CoreEvent::ReminderCreated { ok, message });
        }

        Cmd::AckReminder { id } => {
            if let Err(e) = api.delete_reminder(&id).await {
                // Not found = already dismissed elsewhere; anything else means
                // the reminder will ring again.
                if !matches!(e, crate::api::ApiError::Status(_, 404)) {
                    store.emit(CoreEvent::Toast { message: crate::text::tr("core.reminderDismissFailed", "couldn't dismiss the reminder: {error}", &[("error", &api_message(&e))]) });
                }
            }
        }

        Cmd::SetFederatedPresence { value } => {
            let patch = UpdateMe { federated_presence: Some(value), ..Default::default() };
            match api.update_me(&patch).await {
                Ok(me) => {
                    store.set_me(me);
                    store.emit(CoreEvent::MeLoaded);
                }
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
        }

        Cmd::SetFederatedRequests { value } => {
            let patch = UpdateMe { federated_requests: Some(value), ..Default::default() };
            match api.update_me(&patch).await {
                Ok(me) => {
                    store.set_me(me);
                    store.emit(CoreEvent::MeLoaded);
                }
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
        }

        Cmd::SetAllowNudges { value } => {
            let patch = UpdateMe { allow_nudges: Some(value), ..Default::default() };
            match api.update_me(&patch).await {
                Ok(me) => {
                    store.set_me(me);
                    store.emit(CoreEvent::MeLoaded);
                }
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
        }

        Cmd::ClearGames => {
            let ok = api.clear_games().await.is_ok();
            store.emit(CoreEvent::GamesCleared { ok });
        }

        Cmd::SearchAnalyticsServers { query } => {
            let store = store.clone();
            let api = api.clone();
            // Off the command loop: typing must not wait for it.
            tokio::spawn(async move {
                match api.analytics_servers(&query).await {
                    Ok(servers) => store.emit(CoreEvent::AnalyticsServers { query, servers }),
                    Err(e) => tracing::debug!("analytics servers: {e}"),
                }
            });
        }

        Cmd::LoadAdmin { filters } => {
            // Staff can't read the allow-list (the server answers 403): not asked.
            let full = store.me().is_some_and(|m| crate::platform_role::is_platform_admin(&m.role));
            let (analytics, users) = (api.analytics(&filters).await, api.admin_users_page(None, "").await);
            let emails = if full { api.allowed_emails().await } else { Ok(Vec::new()) };
            match analytics {
                Ok(analytics) => {
                    // Partial failures still show the dashboard, but say so
                    // instead of quietly rendering empty lists.
                    let mut broken = Vec::new();
                    let users = users.map_err(|e| broken.push(format!("users: {}", api_message(&e)))).ok();
                    let allowed_emails = emails.unwrap_or_else(|e| {
                        broken.push(format!("allowlist: {}", api_message(&e)));
                        Vec::new()
                    });
                    store.set_admin(crate::store::AdminData {
                        analytics,
                        users_total: users.as_ref().map_or(0, |p| p.total),
                        users_next: users.as_ref().and_then(|p| p.next_cursor.clone()),
                        users: users.map(|p| p.data).unwrap_or_default(),
                        allowed_emails,
                        ..Default::default()
                    });
                    store.emit(CoreEvent::AdminLoaded { ok: true, message: broken.join(" · ") });
                }
                Err(e) => store.emit(CoreEvent::AdminLoaded { ok: false, message: api_message(&e) }),
            }
        }

        Cmd::AdminSetRole { user_id, role } => {
            match api.set_user_role(&user_id, &role).await {
                Ok(()) => store.update_admin(|a| {
                    if let Some(u) = a.users.iter_mut().find(|u| u.id == user_id) {
                        u.role = role.clone();
                    }
                }),
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
        }

        Cmd::AdminSetSuspended { user_id, suspended } => match api.set_user_suspended(&user_id, suspended).await {
            Ok(()) => store.update_admin(|a| {
                if let Some(u) = a.users.iter_mut().find(|u| u.id == user_id) {
                    u.suspended_at = suspended.then(|| chrono::Utc::now().to_rfc3339());
                }
            }),
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        Cmd::AdminResetTwoFactor { user_id, name } => match api.reset_two_factor(&user_id).await {
            Ok(()) => {
                store.update_admin(|a| {
                    if let Some(u) = a.users.iter_mut().find(|u| u.id == user_id) {
                        u.two_factor = false;
                    }
                });
                store.emit(CoreEvent::Toast {
                    message: crate::text::tr("admin.twoFactorReset", "Two-factor sign-in turned off for {name}.", &[("name", &name)]),
                });
            }
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        Cmd::AdminRevoke { user_id } => {
            match api.revoke_access(&user_id).await {
                Ok(()) => store.emit(CoreEvent::Toast { message: crate::text::tr("core.sessionsRevoked", "sessions revoked", &[]) }),
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
        }

        Cmd::AdminAddEmail { email } => match api.add_allowed_email(&email).await {
            Ok(()) => store.update_admin(|a| {
                if !a.allowed_emails.contains(&email) {
                    a.allowed_emails.push(email.clone());
                }
            }),
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        Cmd::AdminRemoveEmail { email } => match api.remove_allowed_email(&email).await {
            Ok(()) => store.update_admin(|a| a.allowed_emails.retain(|e| e != &email)),
            Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
        },

        Cmd::SetAvatar { url } => {
            let patch = serde_json::json!({ "avatarUrl": url });
            match api.patch_me(&patch).await {
                Ok(me) => {
                    push_profile_presence(writer, next_ref, joined, &me).await;
                    store.set_me(me);
                    store.emit(CoreEvent::MeLoaded);
                }
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
        }

        Cmd::UploadAvatar { name, content_type, bytes } => {
            match api.upload_file(name, content_type.as_deref(), bytes).await {
                Ok(up) => match api.patch_me(&serde_json::json!({ "avatarUrl": up.url })).await {
                    Ok(me) => {
                        push_profile_presence(writer, next_ref, joined, &me).await;
                        store.set_me(me);
                        store.emit(CoreEvent::MeLoaded);
                        store.emit(CoreEvent::Toast { message: crate::text::tr("core.avatarUpdated", "profile picture updated", &[]) });
                    }
                    Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
                },
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
        }

        Cmd::VoiceJoin { channel_id } => {
            // A new call starts with no live watched (web), and nothing on the TV.
            store.clear_watching();
            crate::cast::stop();
            voice_join(store, api, voice, channel_id).await;
            crate::cast::prepare(store.clone(), api.clone());
        }
        Cmd::SendLiveThumbnail { jpeg } => {
            if let Some(channel_id) = store.voice_session().map(|s| s.channel_id) {
                if let Err(e) = api.put_live_thumbnail(&channel_id, &jpeg).await {
                    // Offline for a moment: the next one goes in 30 s.
                    tracing::debug!("live thumbnail not sent: {e}");
                }
            }
        }
        Cmd::ClearLiveThumbnail => {
            if let Some(channel_id) = store.voice_session().map(|s| s.channel_id) {
                let _ = api.delete_live_thumbnail(&channel_id).await;
            }
        }
        Cmd::LoadLiveThumbnail { channel_id, user_id } => {
            store.live_thumb_asked(&user_id);
            let store = store.clone();
            let api = api.clone();
            // Off the command loop: a slow picture must not hold anything up.
            tokio::spawn(async move {
                match api.live_thumbnail(&channel_id, &user_id).await {
                    Ok(jpeg) => store.set_live_thumb(&user_id, jpeg),
                    Err(e) => tracing::debug!("live thumbnail of {user_id}: {e}"),
                }
            });
        }
        Cmd::LoadGameArt { key, source } => {
            store.game_art_asked(&key);
            let store = store.clone();
            let api = api.clone();
            // Off the command loop, like the live pictures.
            tokio::spawn(async move {
                let image = match source {
                    crate::cmd::GameArtSource::Icon { user_id, game } => api.game_icon(&user_id, &game).await,
                    crate::cmd::GameArtSource::SteamCover { app_id } => api.steam_header(app_id).await,
                };
                match image {
                    Ok(image) => store.set_game_art(&key, image),
                    Err(e) => tracing::debug!("game picture {key}: {e}"),
                }
            });
        }
        Cmd::AdminUsersPage { query, after } => {
            store.update_admin(|a| {
                a.users_loading = true;
                if after.is_none() {
                    a.users_query = query.clone();
                }
            });
            let store = store.clone();
            let api = api.clone();
            // Off the command loop: scrolling and typing must not wait for it.
            tokio::spawn(async move {
                let page = api.admin_users_page(after.as_deref(), &query).await;
                store.update_admin(|a| {
                    // An answer for a search that was replaced since is dropped.
                    if a.users_query != query {
                        return;
                    }
                    a.users_loading = false;
                    match page {
                        Ok(p) => {
                            if after.is_none() {
                                a.users = p.data;
                            } else {
                                let have: std::collections::HashSet<String> = a.users.iter().map(|u| u.id.clone()).collect();
                                a.users.extend(p.data.into_iter().filter(|u| !have.contains(&u.id)));
                            }
                            a.users_next = p.next_cursor;
                            a.users_total = p.total;
                        }
                        Err(e) => tracing::warn!("admin users page: {e}"),
                    }
                });
            });
        }
        Cmd::Control(c) => {
            use crate::cmd::ControlCmd;
            use crate::remote_control as rc;
            match c {
                ControlCmd::Request { sharer } => rc::request(store, voice, &sharer),
                ControlCmd::Release { sharer } => rc::release(store, voice, &sharer),
                ControlCmd::Input { sharer, events } => rc::send_input(store, voice, &sharer, events),
                ControlCmd::Grant { identity } => rc::grant(store, voice, &identity),
                ControlCmd::Deny { identity } => rc::deny(store, voice, &identity),
                ControlCmd::TakeBack => rc::take_back(store, voice),
                ControlCmd::SetAllowed(on) => rc::set_allowed(store, voice, on),
            }
        }
        Cmd::WatchLive { user_id, watch } => {
            let changed = store.watching(&user_id) != watch;
            store.set_watching(&user_id, watch);
            voice.apply_subscriptions();
            // The streamer hears that someone came (or left): web `announceWatchChanges`.
            if changed {
                voice.announce_watch(user_id, watch);
            }
        }

        Cmd::SetChannelKey { channel_id, passphrase } => {
            let passphrase = passphrase.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
            let on = passphrase.is_some();
            let id = channel_id.clone();
            let saved = tokio::task::spawn_blocking(move || {
                crate::secrets::set_channel_key(&id, passphrase.as_deref())
            })
            .await;
            match saved {
                Ok(Ok(())) => {
                    store.set_e2ee_channel(&channel_id, on);
                    let id = channel_id.clone();
                    crate::config::update(|c| {
                        c.e2ee_channels.retain(|x| *x != id);
                        if on {
                            c.e2ee_channels.push(id);
                        }
                    });
                    store.emit(CoreEvent::Toast {
                        message: if on { crate::text::tr("core.e2eeKeySaved", "channel encryption key saved", &[]) } else { crate::text::tr("core.e2eeKeyRemoved", "channel encryption key removed", &[]) },
                    });
                    // In that channel right now: rejoin so it takes effect.
                    if store.voice_session().is_some_and(|s| s.channel_id == channel_id) {
                        voice_join(store, api, voice, channel_id).await;
                    }
                }
                Ok(Err(e)) => store.emit(CoreEvent::Error { message: e.to_string() }),
                Err(e) => store.emit(CoreEvent::Error { message: e.to_string() }),
            }
        }

        Cmd::CastStart { device_id, sharer_id } => {
            crate::cast::start(store.clone(), api.clone(), voice.clone(), device_id, sharer_id);
        }
        Cmd::CastStop => crate::cast::stop(),

        Cmd::VoiceLeave => {
            let channel_id = store.voice_session().map(|s| s.channel_id);
            crate::cast::stop();
            voice.leave();
            if let Some(id) = channel_id {
                // A call with a friend ends (or goes on without me) on the server too.
                let done = match crate::dm_call::conversation_of(&id) {
                    Some(conversation_id) => api.dm_call_leave(conversation_id).await,
                    None => api.voice_leave(&id).await,
                };
                if let Err(e) = done {
                    tracing::debug!("voice leave bookkeeping failed: {e}");
                }
            }
        }

        Cmd::CallFriend { conversation_id, video, answer } => {
            // Like joining a voice channel: no live watched yet, nothing on the TV.
            store.clear_watching();
            crate::cast::stop();
            store.set_dm_camera_on_join(video.then(|| conversation_id.clone()));
            call_join(store, api, voice, conversation_id, if answer { "accept" } else { "start" }, video).await;
        }
        Cmd::DeclineCall { conversation_id } => {
            if let Err(e) = api.dm_call_decline(&conversation_id).await {
                tracing::debug!("decline call failed: {e}");
            }
        }

        Cmd::VoiceMute { muted } => voice.set_muted(muted),

        Cmd::VoiceScreenShare { source } => voice.set_screen_share(source),

        Cmd::VoiceCamera { enabled, device } => voice.set_camera(enabled, device),
        Cmd::VideoShown { sid, height } => voice.video_shown(sid, height),

        Cmd::SetVoiceQuality { quality } => set_voice_quality(store, voice, quality),

        Cmd::SetAudioConfig { config } => set_audio_config(store, voice, config),

        Cmd::ShowWindow => store.emit(CoreEvent::ShowWindow),
        Cmd::SetLiveSettings { settings } => set_live_settings(store, voice, settings),

        // Already signed in: a browser sign-in only makes sense when idle.
        Cmd::BrowserSignIn { .. } => {}
        Cmd::CancelSignIn => crate::login::cancel(),
        Cmd::CheckServer { url } => check_server(store.clone(), url),
        Cmd::PasswordLogin { .. } | Cmd::PasswordLoginVerify { .. } | Cmd::PasswordForgot { .. } | Cmd::Register { .. } => {}

        Cmd::InThread { cmd } => {
            if let Some(key) = store.thread_key() {
                store.set_cmd_target(Some(key));
                Box::pin(handle_cmd(store, api, writer, next_ref, *cmd, joined, pending, voice)).await;
                store.set_cmd_target(None);
            }
        }
        Cmd::OverlayChat { key } => {
            overlay_chat(store, api, writer, next_ref, joined, pending, key).await;
        }
        Cmd::SendTo { key, text } => {
            send_with(store, api, &key, text, Vec::new(), None).await;
        }
        Cmd::OpenThread { thread_id } => {
            open_thread_beside(store, api, writer, next_ref, joined, pending, &thread_id).await;
        }
        Cmd::OpenSearchHit { server_id, channel_id } => {
            // Not a channel the server lists: a thread, if the server says so (404 otherwise).
            // Never through a nested handle_cmd: in a debug build its poll frame is huge (every
            // command's locals), and two of them overflowed the worker's stack on the way into
            // the channel.
            let listed = store.server_detail(&server_id).is_some_and(|d| d.channels.iter().any(|c| c.id.eq_ignore_ascii_case(&channel_id)));
            if !listed && api.thread(&channel_id).await.is_ok() {
                open_thread_beside(store, api, writer, next_ref, joined, pending, &channel_id).await;
            } else if store.active_channel().channel_id.as_deref() != Some(channel_id.as_str()) {
                Box::pin(select_server(store, api, writer, next_ref, joined, pending, server_id, Some(channel_id))).await;
            }
        }
        Cmd::CloseThread => {
            if let Some(key) = store.thread_key() {
                leave_topic(writer, next_ref, joined, &key).await;
            }
            store.set_thread_panel(None);
            store.clear_thread_box();
        }
        Cmd::StartThread { message_id, name } => {
            let channel = message_key(&store.active_channel());
            let Some(channel_id) = channel.strip_prefix("channel:").map(str::to_string) else { return };
            match api.start_thread(&channel_id, &message_id, &name).await {
                Ok(t) => {
                    store.update_thread(t.clone());
                    open_thread(store, api, writer, next_ref, joined, pending, &t.id).await;
                }
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
        }
        Cmd::RenameThread { name } => thread_change(store, api, serde_json::json!({ "name": name })).await,
        Cmd::ArchiveThread { archived } => thread_change(store, api, serde_json::json!({ "archived": archived })).await,
        Cmd::FollowThread { follow } => {
            let Some(open) = store.thread_panel() else { return };
            match api.follow_thread(&open.id, follow).await {
                Ok(t) => store.update_thread(t),
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
        }
        Cmd::DeleteThread => {
            let Some(open) = store.thread_panel() else { return };
            match api.delete_thread(&open.id).await {
                Ok(()) => {
                    if let Some(key) = store.thread_key() {
                        leave_topic(writer, next_ref, joined, &key).await;
                    }
                    store.remove_thread(&open.id, Some(&open.parent_channel_id), &open.parent_message_id);
                }
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
        }
        Cmd::LoadThreads => {
            let channel = message_key(&store.active_channel());
            if let Some(channel_id) = channel.strip_prefix("channel:") {
                match api.channel_threads(channel_id).await {
                    Ok(list) => store.set_threads(channel_id, list),
                    Err(e) => tracing::debug!("threads load failed: {e}"),
                }
            }
        }

        Cmd::SetBlocked { user_id, name, blocked } => {
            match api.set_blocked(&user_id, blocked).await {
                Ok(()) => {
                    let (key, english) = if blocked { ("block.done", "You blocked {name}.") } else { ("block.undone", "You unblocked {name}.") };
                    store.emit(CoreEvent::Toast { message: crate::text::tr(key, english, &[("name", &name)]) });
                }
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
            // A block ends the friendship: the lists and the DMs change too.
            refresh_blocks(store, api).await;
            refresh_friends(store, api).await;
            if let Ok(dms) = api.dm_list().await {
                set_dms(store, dms).await;
            }
        }
        Cmd::LoadSessions => store.emit(CoreEvent::SessionsLoaded(api.sessions().await.ok())),
        Cmd::SignOutSession { id, name } => {
            match api.sign_out_session(&id).await {
                Ok(()) => store.emit(CoreEvent::Toast { message: crate::text::tr("sessions.signedOut", "{device} was signed out.", &[("device", &name)]) }),
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
            store.emit(CoreEvent::SessionsLoaded(api.sessions().await.ok()));
        }
        Cmd::SignOutOtherSessions => {
            match api.sign_out_other_sessions().await {
                Ok(count) => store.emit(CoreEvent::OtherSessionsSignedOut { count }),
                Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
            }
            store.emit(CoreEvent::SessionsLoaded(api.sessions().await.ok()));
        }

        Cmd::LoadTwoFactor => match api.two_factor().await {
            Ok(v) => store.emit(CoreEvent::TwoFactor(two_factor_status(&v))),
            Err(e) => store.emit(CoreEvent::TwoFactor(TwoFactorEvent::Failed { message: api_message(&e) })),
        },
        Cmd::TwoFactorSetup { password } => {
            let asked = password.is_some();
            let body = match password {
                Some(p) => serde_json::json!({ "password": p }),
                None => serde_json::json!({}),
            };
            let event = match api.two_factor_post("/api/me/2fa/setup", body).await {
                Ok(v) => {
                    let secret = v.get("secret").and_then(|s| s.as_str()).unwrap_or_default().to_string();
                    let qr = v.get("qr").and_then(|s| s.as_str()).unwrap_or_default();
                    match png_of_data_url(qr) {
                        Some(qr_png) if !secret.is_empty() => TwoFactorEvent::Setup { secret, qr_png },
                        _ => TwoFactorEvent::Failed { message: "bad setup answer".into() },
                    }
                }
                // Tried without a password: this account has one, so ask for it.
                Err(crate::api::ApiError::Status(_, 401)) if !asked => TwoFactorEvent::NeedsPassword,
                Err(e) => TwoFactorEvent::Failed { message: api_message(&e) },
            };
            store.emit(CoreEvent::TwoFactor(event));
        }
        Cmd::TwoFactorEnable { code } => two_factor_codes(store, api, "/api/me/2fa/enable", code).await,
        Cmd::TwoFactorNewCodes { code } => two_factor_codes(store, api, "/api/me/2fa/backup-codes", code).await,
        Cmd::TwoFactorDisable { code } => {
            match api.two_factor_post("/api/me/2fa/disable", serde_json::json!({ "code": code })).await {
                Ok(_) => store.emit(CoreEvent::TwoFactor(TwoFactorEvent::Disabled)),
                Err(e) => store.emit(CoreEvent::TwoFactor(TwoFactorEvent::Failed { message: api_message(&e) })),
            }
            refresh_two_factor(store, api).await;
        }
        Cmd::CreateAccountInvite { max_uses, expires_in_hours, note } => {
            match api.create_account_invite(max_uses, expires_in_hours, note.as_deref()).await {
                Ok(code) => {
                    store.emit(CoreEvent::InviteCreated { code });
                    refresh_account_invites(store, api).await;
                }
                Err(e) => store.emit(CoreEvent::Error { message: crate::text::tr("core.inviteError", "invite: {error}", &[("error", &e.to_string())]) }),
            }
        }

        Cmd::LoadUsableEmojis => refresh_usable_emojis(store, api).await,

        // GIF calls go to the provider through the backend (seconds, at
        // worst): off the session loop, so a slow search never stalls chat.
        Cmd::LoadGifStatus => {
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move {
                if let Ok(provider) = api.gif_status().await {
                    store.update_gifs(|g| g.provider = Some(provider));
                }
            });
        }
        Cmd::LoadGifFavorites => {
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move { refresh_gif_favorites(&store, &api).await });
        }
        Cmd::GifBrowse { query, next } => {
            store.update_gifs(|g| {
                if next.is_none() || g.browse_query != query {
                    g.browse.clear();
                    g.browse_next = None;
                }
                g.browse_query = query.clone();
                g.browse_loading = true;
                g.browse_error = None;
            });
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move {
                let result = api.gif_browse(&query, next.as_deref()).await;
                store.update_gifs(|g| {
                    // Typed on since: this answer is stale.
                    if g.browse_query != query {
                        return;
                    }
                    g.browse_loading = false;
                    match result {
                        Ok((list, more)) => {
                            for gif in list {
                                if !g.browse.iter().any(|x| x.url == gif.url) {
                                    g.browse.push(gif);
                                }
                            }
                            g.browse_next = more;
                        }
                        Err(e) => g.browse_error = Some(gif_error(&e)),
                    }
                });
            });
        }
        Cmd::LoadServerGifs { server_id, query } => {
            store.update_gifs(|g| {
                g.server_key = (server_id.clone(), query.clone());
                g.server_loading = true;
            });
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move {
                let result = api.server_gifs(&server_id, &query).await;
                store.update_gifs(|g| {
                    if g.server_key != (server_id.clone(), query.clone()) {
                        return;
                    }
                    g.server_loading = false;
                    g.server = result.unwrap_or_default();
                });
            });
        }
        Cmd::AddGifFavorite { gif } => {
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move {
                let result = api.add_gif_favorite(&gif).await;
                gif_favorite_done(&store, &api, result).await;
            });
        }
        Cmd::LoadSafetyNumbers { conversation_id } => {
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move { crate::e2ee::glue::safety_numbers(&store, &api, &conversation_id).await });
        }
        Cmd::VerifySafetyNumber { conversation_id, user, verified } => {
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move {
                if let Err(message) = crate::e2ee::glue::verify(&store, &api, &conversation_id, &user, verified).await {
                    store.emit(CoreEvent::Error { message });
                }
            });
        }
        Cmd::LoadBackup => {
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move { crate::e2ee::glue::backup_status(&store, &api).await });
        }
        Cmd::EnableBackup => {
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move { crate::e2ee::glue::enable_backup(&store, &api).await });
        }
        Cmd::NewRecoveryKey => {
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move { crate::e2ee::glue::new_recovery_key(&store, &api).await });
        }
        Cmd::OpenBackup { recovery_key } => {
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move { crate::e2ee::glue::open_backup(&store, &api, &recovery_key).await });
        }
        Cmd::DisableBackup => {
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move { crate::e2ee::glue::disable_backup(&store, &api).await });
        }
        // The app asks once per file (`Store::want_encrypted_file`).
        Cmd::OpenEncryptedFile { url, file } => {
            let store = store.clone();
            tokio::spawn(async move {
                let opened = crate::e2ee::glue::open_file(&url, &file).await;
                if let Err(e) = &opened {
                    tracing::warn!("e2ee: a file of an encrypted message: {e}");
                }
                store.set_encrypted_file(file.sha256, opened.map_or(crate::store::EncryptedFile::Failed, crate::store::EncryptedFile::Ready));
            });
        }
        Cmd::SaveEncryptedFile { url, file, name } => {
            let store = store.clone();
            tokio::spawn(async move {
                let bytes = match store.encrypted_file(&file.sha256) {
                    Some(crate::store::EncryptedFile::Ready(bytes)) => Ok(bytes),
                    _ => crate::e2ee::glue::open_file(&url, &file).await,
                };
                let bytes = match bytes {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        tracing::warn!("e2ee: a file of an encrypted message: {e}");
                        store.set_encrypted_file(file.sha256, crate::store::EncryptedFile::Failed);
                        return;
                    }
                };
                // Decrypted on disk only where the person asked for it: the downloads folder.
                let dir = crate::room_data::download_dir();
                let saved = std::fs::create_dir_all(&dir).and_then(|()| {
                    let path = dir.join(crate::room_data::unique_name(&dir, &name));
                    std::fs::write(&path, &bytes).map(|()| path)
                });
                match saved {
                    Ok(path) => {
                        store.emit(CoreEvent::Toast {
                            message: crate::text::tr("e2ee.fileSaved", "Saved to {path}", &[("path", &path.display().to_string())]),
                        });
                        let _ = crate::player::open_folder(&dir);
                    }
                    Err(e) => store.emit(CoreEvent::Error {
                        message: crate::text::tr("e2ee.fileSaveFailed", "Couldn't save the file: {error}", &[("error", &e.to_string())]),
                    }),
                }
            });
        }
        Cmd::RefreshAttachmentLinks { urls } => {
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move {
                for chunk in urls.chunks(100) {
                    match api.attachment_links(chunk).await {
                        Ok(links) => store.learn_attachment_links(links.into_values()),
                        // Offline or restarting: the image keeps its current link.
                        Err(e) => tracing::warn!("attachment links: {e}"),
                    }
                }
            });
        }
        Cmd::RemoveGifFavorite { id } => {
            // Optimistic: the star goes out at once.
            store.update_gifs(|g| g.favorites.retain(|f| f.id.as_deref() != Some(id.as_str())));
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move {
                let result = api.remove_gif_favorite(&id).await;
                gif_favorite_done(&store, &api, result).await;
            });
        }
        Cmd::UploadGifFavorite { file_name, bytes } => {
            let (store, api) = (store.clone(), api.clone());
            tokio::spawn(async move {
                let mime = if file_name.to_lowercase().ends_with(".webp") { "image/webp" } else { "image/gif" };
                let title: String = file_name.rsplit_once('.').map(|(b, _)| b).unwrap_or(&file_name).chars().take(200).collect();
                let result = match api.upload_file(file_name.clone(), Some(mime), bytes).await {
                    Ok(up) => {
                        let gif = crate::models::Gif { url: up.url.clone(), preview: up.url, title, ..Default::default() };
                        api.add_gif_favorite(&gif).await
                    }
                    Err(e) => Err(e),
                };
                gif_favorite_done(&store, &api, result).await;
            });
        }

        Cmd::LoadServerEmojis { server_id } => refresh_server_emojis(store, api, &server_id).await,

        Cmd::CreateEmoji { server_id, name, file_name, bytes } => {
            let mime = match file_name.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
                Some("gif") => "image/gif",
                Some("webp") => "image/webp",
                Some("jpg" | "jpeg") => "image/jpeg",
                _ => "image/png",
            };
            let result = async {
                let up = api.upload_file(file_name, Some(mime), bytes).await?;
                api.create_emoji(&server_id, &name, &up.url).await
            }
            .await;
            emoji_saved(store, api, &server_id, result).await;
        }

        Cmd::RenameEmoji { server_id, emoji_id, name } => {
            let result = api.rename_emoji(&server_id, &emoji_id, &name).await;
            emoji_saved(store, api, &server_id, result).await;
        }

        Cmd::DeleteEmoji { server_id, emoji_id } => match api.delete_emoji(&server_id, &emoji_id).await {
            Ok(()) => {
                refresh_server_emojis(store, api, &server_id).await;
                refresh_usable_emojis(store, api).await;
            }
            Err(e) => store.emit(CoreEvent::Toast { message: crate::text::tr("core.removeEmojiFailed", "couldn't remove the emoji: {error}", &[("error", &api_message(&e))]) }),
        },

        Cmd::LoadUsableStickers => refresh_usable_stickers(store, api).await,
        Cmd::LoadServerStickers { server_id } => refresh_server_stickers(store, api, &server_id).await,

        Cmd::CreateSticker { server_id, name, file_name, bytes } => {
            let mime = match file_name.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
                Some("gif") => "image/gif",
                Some("webp") => "image/webp",
                _ => "image/png",
            };
            let result = async {
                let up = api.upload_file(file_name, Some(mime), bytes).await?;
                api.create_sticker(&server_id, &name, &up.url).await
            }
            .await;
            sticker_saved(store, api, &server_id, result).await;
        }

        Cmd::UpdateSticker { server_id, sticker_id, name, emoji, description } => {
            let result = api
                .update_sticker(&server_id, &sticker_id, name.as_deref(), emoji.as_deref(), description.as_deref())
                .await;
            sticker_saved(store, api, &server_id, result).await;
        }

        Cmd::DeleteSticker { server_id, sticker_id } => match api.delete_sticker(&server_id, &sticker_id).await {
            Ok(()) => {
                refresh_server_stickers(store, api, &server_id).await;
                refresh_usable_stickers(store, api).await;
            }
            Err(e) => store.emit(CoreEvent::Toast { message: crate::text::tr("core.removeStickerFailed", "couldn't remove the sticker: {error}", &[("error", &api_message(&e))]) }),
        },

        Cmd::LoadSounds { server_id } => refresh_sounds(store, api, &server_id).await,

        Cmd::PlaySound { server_id, sound_id } => {
            let Some(sound) = store.sounds(&server_id).and_then(|(list, _)| list.into_iter().find(|s| s.id == sound_id)) else {
                return;
            };
            let Some(me) = store.me().map(|m| m.id) else { return };
            match api.play_sound(&server_id, &sound_id).await {
                Ok(()) => {
                    let event = crate::soundboard::SoundEvent {
                        url: sound.url.clone(),
                        sound_id: Some(sound.id.clone()),
                        volume: sound.volume.clamp(0.0, 1.0),
                        name: Some(sound.name.clone()),
                        emoji: sound.emoji.clone(),
                    };
                    voice.broadcast_sound(event, me);
                    // Plays counts and "recent" changed.
                    refresh_sounds(store, api, &server_id).await;
                }
                Err(e) => store.emit(CoreEvent::Toast { message: crate::text::tr("core.playSoundFailed", "couldn't play the sound: {error}", &[("error", &api_message(&e))]) }),
            }
        }

        // On my speaker alone, in a call or not (web `playSoundLocally`).
        Cmd::PreviewSound { url, volume } => {
            let Some(base) = store.base_url() else { return };
            let store = store.clone();
            tokio::spawn(async move {
                match crate::soundboard::load(&base, &url).await {
                    Ok(samples) => store.preview_clip(&url, samples, volume),
                    Err(e) => tracing::warn!("soundboard: couldn't preview {url}: {e}"),
                }
            });
        }
        Cmd::StopPreview => store.stop_preview(),

        // Audio attachments: downloaded once, then decoded as they play (`crate::player`).
        Cmd::PlayAudio { url, chat } => {
            store.player.loading(&url, &chat);
            store.player.set_gain(store.audio_config().media_gain());
            store.media_changed();
            let store = store.clone();
            tokio::spawn(async move {
                match crate::player::fetch(&url).await {
                    Ok(bytes) => store.player.open(&url, bytes, store.audio_config().output_device),
                    Err(e) => {
                        tracing::warn!("chat audio: couldn't fetch {url}: {e}");
                        store.player.failed(&url);
                    }
                }
                store.media_changed();
            });
        }
        // Video attachments play in the chat through the helper next to the
        // app (`crate::video`); without one, or with a file it can't read,
        // the system's player takes over.
        Cmd::PlayVideo { url, chat } => {
            store.player.loading(&url, &chat);
            store.player.set_gain(store.audio_config().media_gain());
            store.media_changed();
            let store = store.clone();
            tokio::spawn(async move {
                let ours = |store: &Store| store.player.state().is_some_and(|s| s.url == url && s.loading);
                match crate::player::download_video(&url).await {
                    Ok(file) => {
                        let probed = {
                            let file = file.clone();
                            tokio::task::spawn_blocking(move || {
                                let helper = crate::video::find_helper().ok_or_else(|| anyhow::anyhow!("no video helper in this install"))?;
                                let info = crate::video::probe(&helper, &file)?;
                                anyhow::Ok((helper, info))
                            })
                            .await
                        };
                        match probed {
                            Ok(Ok((helper, info))) => store.player.open_video(&url, &helper, &file, &info, store.audio_config().output_device),
                            // Clicked something else meanwhile: nothing to hand over.
                            _ if !ours(&store) => {}
                            other => {
                                if let Ok(Err(e)) = other {
                                    tracing::info!("video: {url} goes to the system's player: {e}");
                                }
                                store.player.stop();
                                if let Err(e) = crate::player::open_video_file(&file) {
                                    tracing::warn!("video: couldn't open {url}: {e}");
                                    store.emit(CoreEvent::Toast { message: crate::text::tr("core.openVideoFailed", "couldn't open the video", &[]) });
                                }
                            }
                        }
                    }
                    Err(e) => {
                        tracing::warn!("video: couldn't fetch {url}: {e}");
                        if ours(&store) {
                            store.player.failed(&url);
                            store.emit(CoreEvent::Toast { message: crate::text::tr("core.openVideoFailed", "couldn't open the video", &[]) });
                        }
                    }
                }
                store.media_changed();
            });
        }
        // The same file in the system's player (the card's menu, and the fallback).
        Cmd::OpenVideo { url } => {
            store.player.set_opening_video(Some(url.clone()));
            store.media_changed();
            let store = store.clone();
            tokio::spawn(async move {
                if let Err(e) = crate::player::open_video(&url).await {
                    tracing::warn!("video: couldn't open {url}: {e}");
                    store.emit(CoreEvent::Toast { message: crate::text::tr("core.openVideoFailed", "couldn't open the video", &[]) });
                }
                store.player.set_opening_video(None);
                store.media_changed();
            });
        }

        Cmd::PreviewSamples { samples, volume } => voice.preview_samples(samples, volume),

        Cmd::CreateSound { server_id, name, emoji, volume, wav } => {
            let file = format!("{}.wav", name.chars().filter(|c| c.is_ascii_alphanumeric()).take(24).collect::<String>().to_lowercase());
            let result = async {
                let up = api.upload_file(if file == ".wav" { "sound.wav".into() } else { file }, Some("audio/wav"), wav).await?;
                api.create_sound(&server_id, &name, emoji.as_deref(), &up.url, volume.clamp(0.0, 1.0)).await
            }
            .await;
            match result {
                Ok(_) => {
                    store.emit(CoreEvent::SoundSaved { ok: true, message: String::new() });
                    refresh_sounds(store, api, &server_id).await;
                }
                Err(e) => {
                    let message = match api_message(&e).as_str() {
                        "sound_limit" => crate::text::tr("apiError.soundLimit", "This server already has the maximum number of sounds", &[]),
                        "invalid_sound" => crate::text::tr("apiError.invalidSound", "The server refused this sound (name up to 32 characters)", &[]),
                        other => other.to_string(),
                    };
                    store.emit(CoreEvent::SoundSaved { ok: false, message });
                }
            }
        }

        Cmd::UpdateSound { server_id, sound_id, name, emoji, volume } => {
            let result = api
                .update_sound(&server_id, &sound_id, name.as_deref(), emoji.as_ref().map(Option::as_deref), volume.map(|v| v.clamp(0.0, 1.0)))
                .await;
            match result {
                Ok(()) => {
                    store.emit(CoreEvent::SoundUpdated { ok: true, message: String::new() });
                    refresh_sounds(store, api, &server_id).await;
                }
                Err(e) => {
                    let message = match api_message(&e).as_str() {
                        "invalid_sound" => "the server refused this change (name up to 32 characters)".to_string(),
                        other => other.to_string(),
                    };
                    store.emit(CoreEvent::SoundUpdated { ok: false, message });
                }
            }
        }

        Cmd::DeleteSound { server_id, sound_id } => match api.delete_sound(&server_id, &sound_id).await {
            Ok(()) => refresh_sounds(store, api, &server_id).await,
            Err(e) => store.emit(CoreEvent::Toast { message: crate::text::tr("core.removeSoundFailed", "couldn't remove the sound: {error}", &[("error", &api_message(&e))]) }),
        },

        Cmd::LoadAccountInvites => refresh_account_invites(store, api).await,

        Cmd::LoadAdminServers { query } => {
            let result = api.admin_servers(&query).await.map_err(|e| api_message(&e));
            store.emit(CoreEvent::AdminServers { query, result });
        }

        // Enter hidden, then the server shows in the list and the app opens it.
        Cmd::AdminEnterServer { server_id, name, channel_id } => match api.admin_enter_server(&server_id).await {
            Ok(()) => {
                store.invalidate_server(&server_id);
                match api.servers().await {
                    Ok(servers) => store.set_servers(servers),
                    Err(e) => store.emit(CoreEvent::Error { message: e.to_string() }),
                }
                store.emit(CoreEvent::Toast { message: crate::text::tr("admin.servers.entered", "You entered {name} hidden", &[("name", &name)]) });
                store.emit(CoreEvent::AdminEntered { server_id, channel_id });
            }
            Err(e) => store.emit(CoreEvent::Toast {
                message: format!("{}: {}", crate::text::tr("admin.servers.enterFailed", "Couldn't enter the server", &[]), api_message(&e)),
            }),
        },

        Cmd::AdminLeaveServer { server_id, name } => match api.admin_leave_server(&server_id).await {
            Ok(()) => {
                server_gone(store, api, writer, next_ref, joined, &server_id).await;
                store.emit(CoreEvent::Toast { message: crate::text::tr("admin.servers.left", "You left {name}", &[("name", &name)]) });
                store.emit(CoreEvent::AdminLeft { server_id });
            }
            Err(e) => store.emit(CoreEvent::Toast {
                message: format!("{}: {}", crate::text::tr("admin.servers.leaveFailed", "Couldn't leave the server", &[]), api_message(&e)),
            }),
        },

        Cmd::LoadAdminSecurity => {
            let result = api.admin_security().await.map_err(|e| api_message(&e));
            store.emit(CoreEvent::AdminSecurity { result });
        }

        Cmd::AdminBlockIp { ip, minutes, reason } => {
            let result = api.admin_block_ip(&ip, minutes, &reason).await.map_err(|e| api_message(&e));
            store.emit(CoreEvent::AdminIpBlock { ip, blocked: true, result });
        }

        Cmd::AdminUnblockIp { ip } => {
            let result = api.admin_unblock_ip(&ip).await.map_err(|e| api_message(&e));
            store.emit(CoreEvent::AdminIpBlock { ip, blocked: false, result });
        }

        Cmd::LoadAdminLogs => {
            let result = api.admin_logs().await.map_err(|e| api_message(&e));
            store.emit(CoreEvent::AdminLogs { result });
        }

        // Federation (docs/federation.md): each change is followed by the fresh list.
        Cmd::LoadFederation => federation_reload(store, api).await,
        Cmd::FederationAddPeer { domain, fingerprint } => {
            match api.admin_federation_add(&domain, &fingerprint).await {
                Ok(()) => store.emit(CoreEvent::Toast {
                    message: crate::text::tr("admin.federation.added", "{domain} added", &[("domain", domain.trim())]),
                }),
                Err(e) => federation_failed(store, "admin.federation.addFailed", "Couldn't add the instance", &e),
            }
            federation_reload(store, api).await;
        }
        Cmd::FederationSetStatus { domain, status } => {
            if let Err(e) = api.admin_federation_update(&domain, serde_json::json!({ "status": status })).await {
                federation_failed(store, "admin.federation.changeFailed", "Couldn't change the instance", &e);
            }
            federation_reload(store, api).await;
        }
        Cmd::FederationTrustKey { domain } => {
            if let Err(e) = api.admin_federation_update(&domain, serde_json::json!({ "trustNewKey": true })).await {
                federation_failed(store, "admin.federation.changeFailed", "Couldn't change the instance", &e);
            }
            federation_reload(store, api).await;
        }
        Cmd::FederationRemovePeer { domain } => {
            if let Err(e) = api.admin_federation_remove(&domain).await {
                federation_failed(store, "admin.federation.changeFailed", "Couldn't change the instance", &e);
            }
            federation_reload(store, api).await;
        }
        Cmd::FederationPing { domain } => {
            let failed = || crate::text::tr("admin.federation.pingFailed", "{domain} didn't accept it", &[("domain", &domain)]);
            let message = match api.admin_federation_ping(&domain).await {
                Ok(ping) if ping.ok => crate::text::tr("admin.federation.pingOk", "{domain} accepted a signed request", &[("domain", &domain)]),
                Ok(ping) => {
                    let code = ping.error.or(ping.status.map(|s| format!("http_{s}"))).unwrap_or_default();
                    format!("{}: {}", failed(), crate::federation::reason(&code))
                }
                Err(e) => format!("{}: {}", failed(), crate::federation::error_reason(&e)),
            };
            store.emit(CoreEvent::Toast { message });
            federation_reload(store, api).await;
        }
        Cmd::FederationRotateKey => {
            match api.admin_federation_rotate().await {
                Ok(()) => store.emit(CoreEvent::Toast { message: crate::text::tr("admin.federation.rotated", "New key made", &[]) }),
                Err(e) => federation_failed(store, "admin.federation.rotateFailed", "Couldn't make a new key", &e),
            }
            federation_reload(store, api).await;
        }

        // Group DMs. The server tells everyone's apps what changed
        // (`conversation_updated` and friends); here only the asker's errors show.
        Cmd::CreateGroupDm { user_ids, name } => match api.dm_create_group(&user_ids, Some(&name)).await {
            Ok(conv) => {
                let id = conv.id.clone();
                store.add_or_update_dm(conv);
                leave_current(store, writer, next_ref, joined).await;
                store.set_selection(
                    Selection::Home,
                    crate::store::ChannelRef { channel_id: None, conversation_id: Some(id.clone()) },
                );
                enter_dm(store, api, &id).await;
                send_join(writer, next_ref, &format!("dm:{id}"), joined, pending, None).await;
            }
            Err(e) => store.emit(CoreEvent::Error { message: group_dm_error(&e) }),
        },

        Cmd::AddGroupMembers { conversation_id, user_ids } => match api.dm_add_members(&conversation_id, &user_ids).await {
            Ok(conv) => store.add_or_update_dm(conv),
            Err(e) => store.emit(CoreEvent::Error { message: group_dm_error(&e) }),
        },

        Cmd::RemoveGroupMember { conversation_id, user_id } => {
            if let Err(e) = api.dm_remove_member(&conversation_id, &user_id).await {
                store.emit(CoreEvent::Error { message: group_dm_error(&e) });
            }
        }

        Cmd::RenameGroupDm { conversation_id, name } => {
            let name = name.trim();
            let value = if name.is_empty() { serde_json::Value::Null } else { name.into() };
            match api.dm_update_group(&conversation_id, serde_json::json!({ "name": value })).await {
                Ok(conv) => store.add_or_update_dm(conv),
                Err(e) => store.emit(CoreEvent::Error { message: group_dm_error(&e) }),
            }
        }

        Cmd::SetGroupIcon { conversation_id, path } => {
            let icon = match path {
                None => Ok(serde_json::Value::Null),
                Some(path) => match tokio::fs::read(&path).await {
                    Ok(bytes) => {
                        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "icon".into());
                        let mime = match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
                            Some("png") => Some("image/png"),
                            Some("jpg") | Some("jpeg") => Some("image/jpeg"),
                            Some("webp") => Some("image/webp"),
                            Some("gif") => Some("image/gif"),
                            _ => None,
                        };
                        api.upload_file(name, mime, bytes).await.map(|up| serde_json::Value::from(up.url))
                    }
                    Err(e) => {
                        tracing::debug!("group icon: can't read {}: {e}", path.display());
                        Err(crate::api::ApiError::Status(serde_json::json!({ "error": "unreadable_file" }), 0))
                    }
                },
            };
            let saved = match icon {
                Ok(icon) => api.dm_update_group(&conversation_id, serde_json::json!({ "iconUrl": icon })).await,
                Err(e) => Err(e),
            };
            match saved {
                Ok(conv) => store.add_or_update_dm(conv),
                Err(e) => store.emit(CoreEvent::Error { message: group_dm_error(&e) }),
            }
        }

        Cmd::ReportDm { conversation_id, message_id, reason, texts } => {
            let ok = api.report_dm(&conversation_id, &message_id, &reason, &texts).await.is_ok();
            store.emit(CoreEvent::ReportSent { ok });
        }

        Cmd::LoadAdminReports { status } => {
            let result = api.admin_reports(&status).await.map_err(|e| api_message(&e));
            store.emit(CoreEvent::AdminReports { status, result });
        }

        Cmd::LoadAdminReport { id } => {
            let result = api.admin_report(&id).await.map_err(|e| api_message(&e));
            store.emit(CoreEvent::AdminReport { resolved: false, result });
        }

        Cmd::PassOnReport { id } => match api.pass_on_report(&id).await {
            Ok(report) => {
                let domain = report.passed_to.clone().unwrap_or_default();
                store.emit(CoreEvent::Toast { message: crate::text::tr("admin.reports.passedToast", "Report passed on to {domain}", &[("domain", &domain)]) });
                store.emit(CoreEvent::AdminReport { resolved: false, result: Ok(report) });
            }
            Err(e) => {
                store.emit(CoreEvent::Error { message: format!("{}: {}", crate::text::tr("admin.reports.passOnFailed", "Couldn't pass the report on", &[]), api_message(&e)) });
                store.emit(CoreEvent::AdminReport { resolved: false, result: Err(api_message(&e)) });
            }
        },

        Cmd::ResolveReport { id } => {
            let result = api.resolve_report(&id).await.map_err(|e| api_message(&e));
            store.emit(CoreEvent::AdminReport { resolved: true, result });
        }

        Cmd::DeleteAccountInvite { id } => match api.delete_account_invite(&id).await {
            Ok(()) => refresh_account_invites(store, api).await,
            Err(e) => store.emit(CoreEvent::Error { message: crate::text::tr("core.inviteError", "invite: {error}", &[("error", &api_message(&e))]) }),
        },

        Cmd::MicTest { on } => voice.set_mic_test(on),

        Cmd::VoiceChat { text } => voice.send_chat(text),

        Cmd::VoiceDraw { target, mut stroke } => {
            // Show ours at once; the packet tells everyone else.
            stroke.author = store.me().map(|m| m.id).unwrap_or_default();
            store.add_stroke(&target, stroke.clone());
            let ev = crate::models::DrawEvent { stroke: Some(stroke), ..crate::models::DrawEvent::bare("stroke", target) };
            voice.send_data(ev.to_packet());
        }

        Cmd::VoiceDrawLive { target, stroke, from } => voice.send_data(crate::models::DrawEvent::live(target, stroke, from).to_packet()),

        Cmd::VoiceDrawClear { target } => {
            store.clear_drawings(&target);
            let ev = crate::models::DrawEvent::bare("clear", target);
            voice.send_data(ev.to_packet());
        }

        Cmd::VoiceDrawErase { target, ids } => {
            if ids.is_empty() {
                return;
            }
            let me = store.me().map(|m| m.id).unwrap_or_default();
            store.erase_strokes(&target, &me, &ids);
            let ev = crate::models::DrawEvent { ids, ..crate::models::DrawEvent::bare("erase", target) };
            voice.send_data(ev.to_packet());
        }

        Cmd::SetLiveDrawPolicy { policy, fade } => {
            let me = store.me().map(|m| m.id).unwrap_or_default();
            let fade = crate::models::draw_fade(Some(fade));
            store.set_my_live_policy(policy);
            store.set_my_live_fade(fade);
            store.set_draw_policy(&me, policy, fade);
            let ev = crate::models::DrawEvent { policy: Some(policy), fade: Some(fade), ..crate::models::DrawEvent::bare("policy", me) };
            voice.send_data(ev.to_packet());
        }

        Cmd::SetDrawDefaults { policy, fade, overlay } => {
            let mut live = store.live_settings();
            live.draw_policy = policy;
            live.draw_fade = fade;
            live.draw_overlay = overlay;
            store.set_live_settings(live);
            crate::config::update(|c| {
                c.live.draw_policy = policy;
                c.live.draw_fade = fade;
                c.live.draw_overlay = overlay;
            });
        }

        Cmd::VoiceSendFile { path } => voice.send_file(path),

        Cmd::VoiceDeafen { deafened } => voice.set_deafened(deafened),
    }
}

/// Leave the previously joined channel/DM topic.
async fn leave_current(
    store: &Arc<Store>,
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    joined: &mut HashMap<String, String>,
) {
    let old = message_key(&store.active_channel());
    // Still the overlay's: it stays joined.
    if !old.is_empty() && store.overlay_chat().as_deref() != Some(old.as_str()) {
        leave_topic(writer, next_ref, joined, &old).await;
    }
}

/// `Cmd::SelectServer`: the server (loaded if needed) and that channel, or its first text
/// channel. Its own function so other commands reach it without a nested `handle_cmd`.
#[allow(clippy::too_many_arguments)]
async fn select_server(
    store: &Arc<Store>,
    api: &ApiClient,
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    joined: &mut HashMap<String, String>,
    pending: &mut HashMap<String, Pending>,
    server_id: String,
    channel_id: Option<String>,
) {
    if store.server_detail(&server_id).is_none() {
        match api.server(&server_id).await {
            Ok(detail) => {
                store.upsert_server(detail);
                store.emit(CoreEvent::ServerLoaded {
                    server_id: server_id.clone(),
                });
            }
            Err(e) => {
                store.emit(CoreEvent::Toast {
                    message: crate::text::tr("core.loadServerFailed", "couldn't load server: {error}", &[("error", &e.to_string())]),
                });
                return;
            }
        }
    }
    // First text channel when none specified.
    let channel_id = channel_id.or_else(|| {
        store.server_detail(&server_id).and_then(|d| {
            d.channels
                .iter()
                .find(|c| c.channel_type == "text" || c.channel_type == "polls")
                .map(|c| c.id.clone())
        })
    });
    leave_current(store, writer, next_ref, joined).await;
    store.set_selection(
        Selection::Server(server_id.clone()),
        crate::store::ChannelRef {
            channel_id: channel_id.clone(),
            conversation_id: None,
        },
    );
    if let Some(cid) = channel_id {
        enter_channel(store, api, writer, next_ref, &cid, joined, pending).await;
    }
}

/// Enters a server text channel: REST page + WS join.
async fn enter_channel(
    store: &Arc<Store>,
    api: &ApiClient,
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    channel_id: &str,
    joined: &mut HashMap<String, String>,
    pending: &mut HashMap<String, Pending>,
) {
    let key = format!("channel:{channel_id}");
    match fetch_messages(api, &format!("/api/channels/{channel_id}/messages?limit=100"), None).await {
        Ok((messages, has_more)) => {
            store.set_messages(&key, messages, has_more);
            store.set_unread(&key, 0);
        }
        Err(e) => {
            store.set_messages(&key, vec![], false);
            store.emit(CoreEvent::Toast {
                message: crate::text::tr("core.loadMessagesFailed", "couldn't load messages: {error}", &[("error", &e.to_string())]),
            });
        }
    }
    send_join(writer, next_ref, &key, joined, pending, Some(key.clone())).await;
    store.emit(CoreEvent::MessagesLoaded { key });
}

/// Enters a conversation: REST page + WS join via the SelectDm handler.
/// The conversation list, with the last message of an encrypted conversation shown as
/// this device decrypted it.
async fn set_dms(store: &Arc<Store>, mut dms: Vec<crate::models::Conversation>) {
    crate::e2ee::glue::show_previews(store, &mut dms).await;
    store.set_dms(dms);
}

async fn enter_dm(store: &Arc<Store>, api: &ApiClient, conversation_id: &str) {
    let key = format!("dm:{conversation_id}");
    // With someone of another instance: encrypted before anything is said in it.
    crate::e2ee::glue::ensure_encrypted(store, api, conversation_id).await;
    // An encrypted conversation: read what is new in it first, so its messages have text.
    if crate::e2ee::glue::is_encrypted(store, conversation_id) {
        crate::e2ee::glue::catch_up(store, api, conversation_id, true).await;
    }
    match fetch_messages(api, &format!("/api/dm/{conversation_id}/messages?limit=100"), None).await {
        Ok((mut messages, has_more)) => {
            crate::e2ee::glue::show(store, conversation_id, &mut messages, true).await;
            store.set_messages(&key, messages, has_more);
            store.set_unread(&key, 0);
        }
        Err(e) => {
            store.set_messages(&key, vec![], false);
            store.emit(CoreEvent::Toast {
                message: crate::text::tr("core.loadMessagesFailed", "couldn't load messages: {error}", &[("error", &e.to_string())]),
            });
        }
    }
    store.emit(CoreEvent::MessagesLoaded { key });
}

/// A text for a conversation that doesn't come from the composer (a first message from a
/// profile, a poll's announcement): encrypted when the conversation is, like the
/// composer's. Plain text never goes to a conversation this device knows is encrypted,
/// whatever the server lists it as.
async fn dm_text(store: &Arc<Store>, api: &ApiClient, conversation_id: &str, text: String) -> Result<(), String> {
    if !crate::e2ee::glue::ensure_encrypted(store, api, conversation_id).await && crate::e2ee::glue::waiting_for_encryption(store, conversation_id) {
        return Err(crate::text::tr(
            "e2ee.across.notReady",
            "This conversation is end-to-end encrypted from the start, and it is still being set up. Try again in a moment.",
            &[],
        ));
    }
    if crate::e2ee::glue::is_encrypted(store, conversation_id) {
        return crate::e2ee::glue::send(store, api, conversation_id, &text, Vec::new(), None).await.map(|_| ());
    }
    let body = crate::models::ChannelMessageIn { content: text, reply_to_id: None, attachments: None };
    api.dm_send(conversation_id, &body).await.map(|_| ()).map_err(|e| api_message(&e))
}

/// Send the composer's text to the active channel/DM (may upload first).
/// Sends `text` with `files` (and as a reply) to `key`, shown at once while it goes.
async fn send_with(
    store: &Arc<Store>,
    api: &ApiClient,
    key: &str,
    text: String,
    files: Vec<(String, Vec<u8>, Option<String>)>,
    reply_to_id: Option<String>,
) {
    send_with_expiry(store, api, key, text, files, reply_to_id, None).await
}

/// `send_with`, the files kept only for `expires` (`"1d"`: a clip of a live).
async fn send_with_expiry(
    store: &Arc<Store>,
    api: &ApiClient,
    key: &str,
    text: String,
    files: Vec<(String, Vec<u8>, Option<String>)>,
    reply_to_id: Option<String>,
    expires: Option<&str>,
) {
    // The message shows at once, faded, while it uploads and sends (web
    // optimistic send); the server's copy replaces it, or it's marked failed.
    let temp_id = format!("temp-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    if let Some(me) = store.me() {
        store.push_message(
            key,
            Message {
                id: temp_id.clone(),
                content: text.clone(),
                author_id: me.id,
                author_name: me.display_name,
                author_avatar: me.avatar_url,
                reply_to_id: reply_to_id.clone(),
                kind: "user".into(),
                inserted_at: Some(chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S").to_string()),
                attachments: files
                    .iter()
                    .map(|(name, bytes, content_type)| Attachment {
                        filename: Some(name.clone()),
                        size: Some(bytes.len() as u64),
                        content_type: content_type.clone(),
                        ..Default::default()
                    })
                    .collect(),
                pending: true,
                ..Default::default()
            },
        );
    }
    // With someone of another instance: encrypted from the first message, so it waits until
    // it is (docs/federation.md 9.1).
    if let Some(id) = key.strip_prefix("dm:") {
        if !crate::e2ee::glue::ensure_encrypted(store, api, id).await && crate::e2ee::glue::waiting_for_encryption(store, id) {
            store.fail_message(key, &temp_id);
            store.emit(CoreEvent::Error {
                message: crate::text::tr(
                    "e2ee.across.notReady",
                    "This conversation is end-to-end encrypted from the start, and it is still being set up. Try again in a moment.",
                    &[],
                ),
            });
            return;
        }
    }
    // An end-to-end encrypted conversation: the text is encrypted here and goes through
    // the conversation's sequence. The server refuses plain text in it.
    if let Some(id) = key.strip_prefix("dm:").filter(|id| crate::e2ee::glue::is_encrypted(store, id)) {
        // Its files are encrypted here first, each with a key of its own; the server only
        // ever gets encrypted bytes (docs/e2ee.md §7).
        let sealed = match crate::e2ee::glue::seal_and_upload(api, &files).await {
            Ok(sealed) => sealed,
            Err(e) => {
                store.fail_message(key, &temp_id);
                match e {
                    // Too big for the server: say which limit, like before attaching.
                    crate::e2ee::glue::UploadError::Api(ApiError::Status(body, 413), name) => {
                        store.emit(CoreEvent::UploadRejected { message: crate::uploads::refused_message(&body, &name) });
                    }
                    crate::e2ee::glue::UploadError::Api(e, _) => store.emit(CoreEvent::Error {
                        message: crate::text::tr("core.uploadFailed", "upload failed: {error}", &[("error", &e.to_string())]),
                    }),
                    crate::e2ee::glue::UploadError::Other(error) => store.emit(CoreEvent::Error {
                        message: crate::text::tr("core.uploadFailed", "upload failed: {error}", &[("error", &error)]),
                    }),
                }
                return;
            }
        };
        match crate::e2ee::glue::send(store, api, id, &text, sealed, reply_to_id.as_deref()).await {
            Ok(msg) => {
                store.confirm_message(key, &temp_id, msg.clone());
                store.set_unread(key, 0);
                store.touch_dm(
                    id,
                    Some(crate::models::ConversationLastMessage {
                        id: msg.id,
                        encrypted: true,
                        content: msg.content,
                        author_id: msg.author_id,
                        kind: msg.kind,
                    }),
                );
            }
            Err(message) => {
                store.fail_message(key, &temp_id);
                store.emit(CoreEvent::Error { message });
            }
        }
        return;
    }

    let mut uploaded = Vec::with_capacity(files.len());
    // Every file first, in order; one failing fails the message.
    for (name, bytes, content_type) in &files {
        match api.upload_file(name.clone(), content_type.as_deref(), bytes.clone()).await {
            Ok(up) => uploaded.push(Attachment {
                id: up.id,
                url: up.url,
                filename: up.filename,
                size: up.size,
                content_type: up.content_type,
                width: up.width,
                height: up.height,
                expires: expires.map(str::to_string),
                ..Default::default()
            }),
            Err(e) => {
                store.fail_message(key, &temp_id);
                match &e {
                    // Too big for the server: say which limit, like before attaching.
                    crate::api::ApiError::Status(body, 413) => {
                        store.emit(CoreEvent::UploadRejected { message: crate::uploads::refused_message(body, name) });
                    }
                    _ => store.emit(CoreEvent::Error { message: crate::text::tr("core.uploadFailed", "upload failed: {error}", &[("error", &e.to_string())]) }),
                }
                return;
            }
        }
    }
    let sent_text = text.clone();
    let had_files = !files.is_empty();
    let body = ChannelMessageIn {
        content: text,
        reply_to_id,
        attachments: (!uploaded.is_empty()).then_some(uploaded),
    };

    if let Some(id) = key.strip_prefix("channel:") {
        match api.channel_send(id, &body).await {
            Ok(msg) => {
                store.confirm_message(key, &temp_id, msg);
                store.set_unread(key, 0);
            }
            Err(ApiError::Status(wire, 429 | 403)) if limit_refusal(&wire).is_some() => {
                let (reason, seconds) = limit_refusal(&wire).unwrap_or_default();
                send_refused(store, key, &temp_id, &sent_text, had_files, reason, seconds);
            }
            Err(ApiError::Status(wire, code)) => {
                store.fail_message(key, &temp_id);
                store.emit(CoreEvent::Error {
                    message: crate::text::tr("core.sendFailedCode", "send failed ({code}): {error}", &[("code", &code.to_string()), ("error", &wire.to_string())]),
                });
            }
            Err(e) => {
                store.fail_message(key, &temp_id);
                store.emit(CoreEvent::Error { message: crate::text::tr("core.sendFailed", "send failed: {error}", &[("error", &e.to_string())]) });
            }
        }
    } else if let Some(id) = key.strip_prefix("dm:") {
        match api.dm_send(id, &body).await {
            Ok(msg) => {
                store.confirm_message(key, &temp_id, msg.clone());
                store.set_unread(key, 0);
                store.touch_dm(
                    id,
                    Some(crate::models::ConversationLastMessage {
                        id: msg.id,
                        encrypted: false,
                        content: msg.content,
                        author_id: msg.author_id,
                        kind: msg.kind,
                    }),
                );
            }
            Err(ApiError::Status(wire, 429)) if limit_refusal(&wire).is_some() => {
                let (reason, seconds) = limit_refusal(&wire).unwrap_or_default();
                send_refused(store, key, &temp_id, &sent_text, had_files, reason, seconds);
            }
            // No longer friends: said in words, not as the server's code.
            Err(e @ ApiError::Status(..)) if not_friends(&e) => {
                store.fail_message(key, &temp_id);
                store.emit(CoreEvent::Error { message: api_message(&e) });
            }
            Err(ApiError::Status(wire, code)) => {
                store.fail_message(key, &temp_id);
                store.emit(CoreEvent::Error {
                    message: crate::text::tr("core.sendFailedCode", "send failed ({code}): {error}", &[("code", &code.to_string()), ("error", &wire.to_string())]),
                });
            }
            Err(e) => {
                store.fail_message(key, &temp_id);
                store.emit(CoreEvent::Error { message: crate::text::tr("core.sendFailed", "send failed: {error}", &[("error", &e.to_string())]) });
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Frames
// ---------------------------------------------------------------------------

async fn handle_frame(
    store: &Arc<Store>,
    api: &ApiClient,
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    frame: Frame,
    joined: &mut HashMap<String, String>,
    pending: &mut HashMap<String, Pending>,
) {
    // ---- topic errors / closes ----------------------------------------------
    // A server-side channel process that dies sends phx_error; without this the
    // topic would stay in `joined` and its realtime events would silently stop.
    if frame.event == "phx_error" || frame.event == "phx_close" {
        // Leaving a topic is answered with its `phx_close` a moment later. When the same
        // chat was entered again in between (its channel clicked again, a jump to one of
        // its messages), that close is about the old join: taking the new one with it
        // left the chat open but "not joined", so editing, deleting, reacting and pinning
        // were refused here until another chat was opened.
        if !ends_join(joined.get(&frame.topic).map(String::as_str), frame.join_ref.as_deref()) {
            tracing::debug!("{} of an earlier join of {}: ignored", frame.event, frame.topic);
            return;
        }
        if joined.remove(&frame.topic).is_some() && frame.event == "phx_error" {
            tracing::warn!("topic {} errored; rejoining", frame.topic);
            let channel_key = (frame.topic.starts_with("channel:")
                || frame.topic.starts_with("dm:"))
            .then(|| frame.topic.clone());
            send_join(writer, next_ref, &frame.topic, joined, pending, channel_key).await;
        }
        return;
    }

    // ---- replies ------------------------------------------------------------
    if frame.event == "phx_reply" {
        let Some(reference) = frame.ref_of.clone() else { return };
        let Some(p) = pending.remove(&reference) else { return };
        let status = frame.payload.get("status").and_then(|v| v.as_str()).unwrap_or("");
        match (p.kind, status) {
            (PendingKind::Join { channel_key }, "ok") => {
                // The presence join answers with the status chosen by hand,
                // stored on the server: the truth after every (re)connect.
                if frame.topic == "presence:global" {
                    if let Some(status) = frame.payload.pointer("/response/status").and_then(|v| v.as_str()) {
                        store.set_status(status.to_string());
                    }
                }
                if let (Some(key), response) = (
                    channel_key,
                    frame.payload.get("response").cloned().unwrap_or_default(),
                ) {
                    let last_read = response
                        .get("last_read_message_id")
                        .and_then(|v| v.as_str())
                        .map(str::to_string);
                    store.set_last_read(&key, last_read);
                }
                // Joined the open channel (its messages are loaded): it's
                // read now, on the server too. The divider keeps the old
                // marker set just above.
                mark_active_read(store, writer, next_ref, joined).await;
            }
            (PendingKind::Action, "error") => {
                if let Some((reason, seconds)) = frame.payload.get("response").and_then(limit_refusal) {
                    store.emit(CoreEvent::Limited { reason, seconds, returned: None });
                }
            }
            (PendingKind::Action, _) => {}
            (PendingKind::Join { .. }, _) => {
                // Refused: not joined (the next action there asks again).
                if joined.get(&frame.topic) == Some(&reference) {
                    joined.remove(&frame.topic);
                }
                let reason = frame
                    .payload
                    .pointer("/response/reason")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown");
                store.emit(CoreEvent::Toast {
                    message: crate::text::tr("core.joinTopicFailed", "couldn't join {topic}: {reason}", &[("topic", &frame.topic), ("reason", reason)]),
                });
            }
        }
        return;
    }

    // ---- presence -----------------------------------------------------------
    if frame.topic == "presence:global" {
        match frame.event.as_str() {
            "presence_state" => {
                store.set_presence_snapshot(frame.payload.clone());
                tracing::debug!(users = store.presence().len(), "presence snapshot");
                store.emit(CoreEvent::PresenceChanged);
            }
            "presence_diff" => {
                apply_presence_diff(&store, &frame.payload);
                store.emit(CoreEvent::PresenceChanged);
            }
            // Another device (or tab) of mine chose a different status.
            "status_preference" => {
                if let Some(status) = frame.payload.get("status").and_then(|v| v.as_str()) {
                    store.set_status(status.to_string());
                    store.emit(CoreEvent::PresenceChanged);
                }
            }
            _ => {}
        }
        return;
    }

    // ---- user channel -------------------------------------------------------
    if frame.topic.starts_with("user:") {
        match frame.event.as_str() {
            "new_server_message" => {
                store.register_channel(&str_of(&frame.payload, "channelId"), &str_of(&frame.payload, "serverId"), false);
                let key = format!("channel:{}", str_of(&frame.payload, "channelId"));
                let title = format!(
                    "{} · {}",
                    str_of(&frame.payload, "serverName"),
                    str_of(&frame.payload, "channelName")
                );
                let msg_json = frame.payload.get("message").cloned().unwrap_or_default();
                if let Ok(msg) = serde_json::from_value::<Message>(msg_json) {
                    msg_deliver(store, writer, next_ref, joined, key, title, msg).await;
                }
            }
            // A group's messages have their own event (apps from before groups ignore it).
            // A welcome waits for this device: it joins that conversation's group.
            "e2ee_welcome" => {
                let conversation_id = str_of(&frame.payload, "conversationId").to_string();
                crate::e2ee::glue::catch_up(store, api, &conversation_id, false).await;
            }
            "new_dm" | "new_group_dm" => {
                let conversation_id = str_of(&frame.payload, "conversationId").to_string();
                let key = format!("dm:{conversation_id}");
                let msg_json = frame.payload.get("message").cloned().unwrap_or_default();
                if let Ok(mut msg) = serde_json::from_value::<Message>(msg_json) {
                    if msg.encrypted {
                        // A conversation that is not open has not read it yet.
                        if !joined.contains_key(&key) {
                            crate::e2ee::glue::catch_up(store, api, &conversation_id, false).await;
                        }
                        crate::e2ee::glue::show_one(store, &mut msg).await;
                    }
                    // Plain text in an encrypted conversation is not shown as part of it.
                    crate::e2ee::glue::hold_plain(store, &conversation_id, &mut msg);
                    let title = msg.author_name.clone();
                    msg_deliver(store, writer, next_ref, joined, key, title, msg).await;
                }
            }
            // In a new conversation, or a group I am in changed (name, icon, people, owner).
            "conversation_created" | "conversation_updated" => match api.dm_list().await {
                Ok(dms) => set_dms(store, dms).await,
                Err(e) => tracing::debug!("dm refresh failed: {e}"),
            },
            // Out of a group (removed, or I left): it leaves the list, and the app leaves it.
            "conversation_removed" => {
                let conversation_id = str_of(&frame.payload, "conversation_id").to_string();
                match api.dm_list().await {
                    Ok(dms) => set_dms(store, dms).await,
                    Err(e) => tracing::debug!("dm refresh failed: {e}"),
                }
                store.emit(CoreEvent::ConversationRemoved { conversation_id });
            }
            // A call with a friend rang, was answered, changed or ended (views::dm_call).
            "dm_call" => {
                if let Ok(call) = serde_json::from_value::<crate::dm_call::DmCall>(frame.payload.clone()) {
                    store.put_dm_call(call);
                }
            }
            // The line a call left: the conversation list shows it last.
            "call_line" => match api.dm_list().await {
                Ok(dms) => set_dms(store, dms).await,
                Err(e) => tracing::debug!("dm refresh failed: {e}"),
            },
            "nudge" | "nudge_received" => {
                let from = str_of(&frame.payload, "fromName").to_string();
                let from_name = if from.is_empty() { crate::text::tr("notif.aFriend", "A friend", &[]) } else { from };
                store.cue(crate::cues::SoundEvent::Nudge);
                store.emit(CoreEvent::NudgeReceived { from_name });
            }
            // A server I'm in changed its stickers.
            "stickers_changed" => {
                refresh_usable_stickers(store, api).await;
                let server_id = str_of(&frame.payload, "serverId").to_string();
                if store.server_stickers(&server_id).is_some() {
                    refresh_server_stickers(store, api, &server_id).await;
                }
            }
            // My app sounds changed on another device: they play the new way here too.
            "sounds_updated" => {
                if let Ok(view) = serde_json::from_value::<crate::cues::SoundsView>(frame.payload.clone()) {
                    store.set_app_sounds(view);
                    fetch_own_sounds(store, api).await;
                }
            }
            // My server rail changed on another device.
            "rail_updated" => {
                if let Ok(items) = serde_json::from_value::<Vec<crate::models::RailItem>>(frame.payload.get("items").cloned().unwrap_or_default()) {
                    store.set_rail(Some(items));
                }
            }
            // Assisted moderation flagged a message (or a moderator decided one) in a server
            // I moderate: the count and the queues on screen follow.
            "automod_flags" => {
                let server_id = str_of(&frame.payload, "serverId").to_string();
                if let Some(open) = frame.payload.get("open").and_then(|v| v.as_u64()) {
                    store.set_automod_open(&server_id, open as u32);
                }
                for reviewed in store.mod_flags_loaded(&server_id) {
                    if let Ok(list) = api.mod_flags(&server_id, reviewed).await {
                        store.set_mod_flags(&server_id, reviewed, list);
                    }
                }
            }
            // A server I'm in changed its custom emoji.
            "emojis_changed" => {
                refresh_usable_emojis(store, api).await;
                let server_id = str_of(&frame.payload, "serverId").to_string();
                if store.server_emojis(&server_id).is_some() {
                    refresh_server_emojis(store, api, &server_id).await;
                }
            }
            // A moderator moved me to another room: follow only from the call
            // they moved me out of (I may have left or switched meanwhile).
            "voice_move" => {
                if let Some(event) = voice_move_event(store.voice_session().map(|s| s.channel_id).as_deref(), &frame.payload) {
                    store.cue(crate::cues::SoundEvent::Moved);
                    store.emit(event);
                }
            }
            // The calendar (date polls that ended, events people made): events in it, notices
            // for me, reminders.
            "calendar_event" => {
                if let Ok(event) = serde_json::from_value::<crate::calendar::CalendarEvent>(frame.payload.clone()) {
                    let me = store.me().map(|m| m.id).unwrap_or_default();
                    let mine = me == event.author_id;
                    let invited = event.invited(&me);
                    let quiet = event.quiet;
                    if store.put_calendar_event(event.clone()) && !mine && !quiet {
                        let (kind, by) = if invited { (crate::CalendarNoticeKind::Invited, event.author_name.clone()) } else { (crate::CalendarNoticeKind::Added, None) };
                        store.emit(CoreEvent::CalendarNotice { kind, event: Box::new(event), by });
                    }
                }
            }
            // What I want to hear from a server changed (here or on another device): the
            // counts follow.
            "server_notifications" => {
                if let Ok(settings) = serde_json::from_value::<crate::api::ServerNotifications>(frame.payload.clone()) {
                    store.put_server_notifications(settings);
                    refresh_unread(store, api).await;
                }
            }
            "calendar_event_removed" => {
                store.remove_calendar_event(&str_of(&frame.payload, "id"));
            }
            // The inbox (`crate::inbox`): a new item, items read or removed (here or elsewhere).
            "inbox_item" => {
                if let Ok(item) = serde_json::from_value::<crate::inbox::InboxItem>(frame.payload.clone()) {
                    store.update_inbox(|i| i.add(item));
                }
            }
            "inbox_read" => {
                let all = frame.payload.get("all").and_then(|v| v.as_bool()).unwrap_or(false);
                let ids: Vec<String> = serde_json::from_value(frame.payload.get("ids").cloned().unwrap_or_default()).unwrap_or_default();
                store.update_inbox(|i| i.apply_read(if all { None } else { Some(&ids) }));
            }
            "inbox_removed" => {
                let ids: Vec<String> = serde_json::from_value(frame.payload.get("ids").cloned().unwrap_or_default()).unwrap_or_default();
                store.update_inbox(|i| i.apply_removed(&ids));
            }
            "calendar_notice" => {
                if let Ok(event) = serde_json::from_value::<crate::calendar::CalendarEvent>(frame.payload.get("event").cloned().unwrap_or_default()) {
                    let kind = match str_of(&frame.payload, "kind").as_str() {
                        "canceled" => crate::CalendarNoticeKind::Canceled,
                        "back" => crate::CalendarNoticeKind::Back,
                        "accepted" => crate::CalendarNoticeKind::Accepted,
                        "refused" => crate::CalendarNoticeKind::Refused,
                        _ => crate::CalendarNoticeKind::Declined,
                    };
                    let by = Some(str_of(&frame.payload, "by").to_string()).filter(|s| !s.is_empty());
                    store.emit(CoreEvent::CalendarNotice { kind, event: Box::new(event), by });
                }
            }
            "calendar_reminder" => {
                if let Ok(event) = serde_json::from_value::<crate::calendar::CalendarEvent>(frame.payload.get("event").cloned().unwrap_or_default()) {
                    let kind = if str_of(&frame.payload, "lead") == "day" { crate::CalendarNoticeKind::Tomorrow } else { crate::CalendarNoticeKind::Soon };
                    if kind == crate::CalendarNoticeKind::Soon && !store.do_not_disturb() {
                        store.cue(crate::cues::SoundEvent::Message);
                    }
                    store.emit(CoreEvent::CalendarNotice { kind, event: Box::new(event), by: None });
                }
            }
            "reminder_due" => {
                if let Ok(r) = serde_json::from_value::<crate::models::Reminder>(frame.payload.clone()) {
                    store.emit(CoreEvent::ReminderDue { reminder: r });
                }
            }
            // A server I'm in changed its channels, categories or roles (or
            // who holds them): its list and my permissions follow at once.
            "server_changed" => {
                let server_id = str_of(&frame.payload, "serverId").to_string();
                // A server this app doesn't list yet: I joined it on another device,
                // and it enters the list here too.
                if !server_id.is_empty() && !store.servers().iter().any(|s| s.id == server_id) {
                    match api.servers().await {
                        Ok(servers) => store.set_servers(servers),
                        Err(e) => tracing::debug!("server list refresh failed: {e}"),
                    }
                }
                let ids: Vec<String> = if server_id.is_empty() {
                    store.servers().into_iter().map(|s| s.id).collect()
                } else {
                    vec![server_id]
                };
                for id in ids {
                    // Only what's loaded: the rest loads fresh when opened.
                    if store.server_detail(&id).is_some() {
                        refresh_server(store, api, &id).await;
                    }
                    // Its hosting plan may be what changed (seats paid, or over).
                    if store.plan(&id).is_some() {
                        refresh_plan(store, api, &id).await;
                    }
                    if store.billing(&id).is_some() {
                        refresh_billing(store, api, &id).await;
                    }
                }
            }
            // I'm no longer in a server (kicked, banned, it was deleted, or I left
            // from another device): it leaves the list, its screen closes, and
            // unless I left on my own I'm told why.
            "server_removed" => {
                let server_id = str_of(&frame.payload, "serverId");
                if !server_id.is_empty() {
                    server_gone(store, api, writer, next_ref, joined, &server_id).await;
                    let server = str_of(&frame.payload, "serverName");
                    let notice = match str_of(&frame.payload, "reason").as_str() {
                        "kicked" => Some(("serverRemoved.kicked", "You were kicked from {server}.")),
                        "banned" => Some(("serverRemoved.banned", "You were banned from {server}.")),
                        "deleted" => Some(("serverRemoved.deleted", "The server {server} was deleted.")),
                        _ => None,
                    };
                    if let Some((key, english)) = notice {
                        store.emit(CoreEvent::Toast {
                            message: crate::text::tr(key, english, &[("server", &server)]),
                        });
                    }
                }
            }
            "friend_request_received" => {
                store.cue(crate::cues::SoundEvent::Message);
                store.emit(CoreEvent::FriendRequestReceived { from: str_of(&frame.payload, "from").to_string() });
                refresh_friends(store, api).await;
            }
            "friend_request_sent"
            | "friend_request_declined" => refresh_friends(store, api).await,
            // I blocked or unblocked someone on another device.
            "blocks_changed" => refresh_blocks(store, api).await,
            // A friendship came or went: the DMs with that person lock or unlock.
            "friend_request_accepted" | "friend_removed" => {
                refresh_friends(store, api).await;
                match api.dm_list().await {
                    Ok(dms) => set_dms(store, dms).await,
                    Err(e) => tracing::debug!("dm refresh failed: {e}"),
                }
            }
            _ => {}
        }
        return;
    }

    // ---- channel topic ------------------------------------------------------
    if let Some(channel_id) = frame.topic.strip_prefix("channel:").map(str::to_string) {
        let key = frame.topic.clone();
        let payload = &frame.payload;
        match frame.event.as_str() {
            "new_message" => match serde_json::from_value::<Message>(payload.clone()) {
                Ok(msg) => {
                    let title = store
                        .channel_title(&channel_id)
                        .unwrap_or_else(|| format!("#{channel_id}"));
                    msg_deliver(store, writer, next_ref, joined, key, title, msg).await;
                }
                Err(e) => tracing::debug!("bad new_message payload: {e}"),
            },
            "message_edited" => {
                store.edit_message(
                    &key,
                    &id_of(payload),
                    str_of(payload, "content"),
                    str_of_opt(payload, "editedAt"),
                    images_of(payload),
                );
            }
            "message_deleted" => {
                store.delete_message(&key, &id_of(payload));
            }
            // Threads: the summary under their message, the list, the panel.
            "thread_updated" => {
                if let Ok(t) = serde_json::from_value::<crate::models::ThreadSummary>(payload.clone()) {
                    store.update_thread(t);
                }
            }
            "thread_deleted" => {
                let parent = store.thread_panel().filter(|t| t.id == id_of(payload)).map(|t| t.parent_channel_id);
                store.remove_thread(&id_of(payload), parent.as_deref(), &str_of(payload, "parentMessageId"));
            }
            // Link previews arrive after the message (the server fetches them), or go away.
            "message_embeds" => {
                let embeds = payload.get("embeds").cloned().and_then(|e| serde_json::from_value(e).ok()).unwrap_or_default();
                store.set_embeds(&key, &id_of(payload), embeds);
            }
            "reaction_added" | "reaction_removed" => {
                let added = frame.event == "reaction_added";
                store.reaction(
                    &key,
                    &str_of(payload, "messageId"),
                    &str_of(payload, "emoji"),
                    &str_of(payload, "userId"),
                    added,
                    payload.get("count").and_then(|v| v.as_u64()).unwrap_or(0),
                );
            }
            "message_pinned" | "message_unpinned" => {
                store.pin_message(&key, &id_of(payload), frame.event == "message_pinned");
            }
            "poll_updated" => {
                if let Ok(poll) = serde_json::from_value::<crate::models::Poll>(payload.clone()) {
                    store.upsert_poll(poll);
                    store.emit(CoreEvent::PollsChanged);
                }
            }
            "poll_deleted" => {
                store.remove_poll(&id_of(payload));
                store.emit(CoreEvent::PollsChanged);
            }
            "typing" => {
                store.set_typing(
                    &key,
                    &str_of(payload, "userId"),
                    &str_of(payload, "displayName"),
                    payload.get("typing").and_then(|v| v.as_bool()).unwrap_or(false),
                );
            }
            "voice_user_joined" | "voice_state_updated" => {
                let seat = VoiceSeat {
                    user_id: str_of(payload, "userId"),
                    display_name: str_of(payload, "displayName"),
                    muted: payload.get("muted").and_then(|v| v.as_bool()).unwrap_or(false),
                    deafened: payload.get("deafened").and_then(|v| v.as_bool()).unwrap_or(false),
                    video: payload.get("video").and_then(|v| v.as_bool()).unwrap_or(false),
                    screen_share: payload.get("screenShare").and_then(|v| v.as_bool()).unwrap_or(false),
                    ..Default::default()
                };
                store.voice_seat_join(&channel_id, seat);
            }
            "voice_user_left" => {
                store.voice_seat_leave(&channel_id, &str_of(payload, "userId"));
            }
            _ => {}
        }
        return;
    }

    // ---- DM topic -----------------------------------------------------------
    if frame.topic.starts_with("dm:") {
        let key = frame.topic.clone();
        let payload = &frame.payload;
        match frame.event.as_str() {
            "new_message" => match serde_json::from_value::<Message>(payload.clone()) {
                Ok(mut msg) => {
                    // An encrypted message: its text is what this device just decrypted
                    // (its `e2ee_event` came first on this topic).
                    crate::e2ee::glue::show_one(store, &mut msg).await;
                    // Plain text in an encrypted conversation is not shown as part of it.
                    if let Some(id) = key.strip_prefix("dm:") {
                        crate::e2ee::glue::hold_plain(store, id, &mut msg);
                    }
                    let title = msg.author_name.clone();
                    msg_deliver(store, writer, next_ref, joined, key, title, msg).await;
                }
                Err(e) => tracing::debug!("bad dm new_message: {e}"),
            },
            // An item of an encrypted conversation's sequence: a message, an edit, a
            // commit or a request to leave (docs/e2ee.md §14).
            "e2ee_event" => {
                if let Some(id) = key.strip_prefix("dm:") {
                    crate::e2ee::glue::on_event(store, api, id, payload).await;
                }
            }
            // The server's word for a new text: taken for a plain message, never for an
            // encrypted one (its edits come through `e2ee_event`, from its author's device).
            "message_edited" => {
                let id = id_of(payload);
                if crate::e2ee::glue::server_may_edit(store, &key, &id) {
                    store.edit_message(&key, &id, str_of(payload, "content"), str_of_opt(payload, "editedAt"), images_of(payload));
                } else {
                    tracing::warn!("e2ee: the server sent a new text for the encrypted message {id}; ignored");
                }
            }
            "message_deleted" => {
                store.delete_message(&key, &id_of(payload));
            }
            // Link previews arrive after the message (the server fetches them), or go away.
            // Never on an encrypted message: they would be the server's words under it.
            "message_embeds" => {
                let id = id_of(payload);
                if crate::e2ee::glue::server_may_edit(store, &key, &id) {
                    let embeds = payload.get("embeds").cloned().and_then(|e| serde_json::from_value(e).ok()).unwrap_or_default();
                    store.set_embeds(&key, &id, embeds);
                } else {
                    tracing::warn!("e2ee: the server sent link previews for the encrypted message {id}; ignored");
                }
            }
            "message_pinned" | "message_unpinned" => {
                store.pin_message(&key, &id_of(payload), frame.event == "message_pinned");
            }
            "poll_updated" => {
                if let Ok(poll) = serde_json::from_value::<crate::models::Poll>(payload.clone()) {
                    store.upsert_poll(poll);
                    store.emit(CoreEvent::PollsChanged);
                }
            }
            "poll_deleted" => {
                store.remove_poll(&id_of(payload));
                store.emit(CoreEvent::PollsChanged);
            }
            "typing" => {
                store.set_typing(
                    &key,
                    &str_of(payload, "userId"),
                    &str_of(payload, "displayName"),
                    payload.get("typing").and_then(|v| v.as_bool()).unwrap_or(false),
                );
            }
            _ => {}
        }
    }
}

/// Whether a message elsewhere counts as unread and notifies: not in a
/// silenced channel or server, not on level "none", and on "mentions" only when
/// it mentions me (the same rule the server uses for its counters).
fn wants_notice(store: &Store, key: &str, msg: &Message) -> bool {
    let Some(channel_id) = key.strip_prefix("channel:") else { return true };
    let server = store.notifications_around(channel_id);
    if store.is_muted(channel_id) || server.muted {
        return false;
    }
    match store.notification_level(channel_id).as_str() {
        "none" => false,
        "mentions" => {
            let me = store.me();
            let names: Vec<&str> = me.iter().flat_map(|m| [m.display_name.as_str(), m.username.as_deref().unwrap_or("")]).collect();
            crate::mentions::mentions(&msg.content, &names, !server.suppress_everyone)
        }
        _ => true,
    }
}

/// Which sound a message elsewhere makes (web `serverMessageSound`): a direct message, one
/// that mentions me (or @everyone / @here), a reply to a message of mine, or a plain one.
fn incoming_sound(store: &Store, key: &str, msg: &Message) -> crate::cues::SoundEvent {
    use crate::cues::SoundEvent;
    if key.starts_with("dm:") {
        return SoundEvent::Dm;
    }
    let me = store.me();
    let names: Vec<&str> = me.iter().flat_map(|m| [m.display_name.as_str(), m.username.as_deref().unwrap_or("")]).collect();
    let everyone = key.strip_prefix("channel:").is_none_or(|id| !store.notifications_around(id).suppress_everyone);
    if crate::mentions::mentions(&msg.content, &names, everyone) {
        return SoundEvent::Mention;
    }
    if let (Some(reply), Some(me)) = (msg.reply_to_id.as_deref(), me.as_ref()) {
        if store.messages(key).iter().any(|m| m.id == reply && m.author_id == me.id) {
            return SoundEvent::Reply;
        }
    }
    SoundEvent::Message
}

/// The channels' unread counts as the server has them.
async fn refresh_unread(store: &Arc<Store>, api: &ApiClient) {
    match api.server_activity().await {
        Ok(activity) => {
            register_activity(store, &activity);
            store.replace_channel_unread(activity.unread.into_iter().map(|u| (format!("channel:{}", u.channel_id), u.count)));
            // The count may predate a mark_read just sent (socket vs
            // REST): the open channel stays at zero either way.
            let open = message_key(&store.active_channel());
            if open.starts_with("channel:") && store.focused() {
                store.set_unread(&open, 0);
            }
        }
        Err(e) => tracing::debug!("badge refresh failed: {e}"),
    }
}

/// Which server each unread channel and voice room belongs to, so the rail
/// can mark servers whose details aren't loaded (web `useSeedUnread`).
fn register_activity(store: &Store, activity: &ServerActivity) {
    for u in &activity.unread {
        store.register_channel(&u.channel_id, &u.server_id, false);
    }
    for v in &activity.voice_channels {
        store.register_channel(&v.channel_id, &v.server_id, true);
    }
}

/// Apply an incoming message: shown & read-marked when the user is on the
/// channel; otherwise unread + notification. `title` is precomputed by the
/// caller (channel name or author).
async fn msg_deliver(
    store: &Arc<Store>,
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    joined: &mut HashMap<String, String>,
    key: String,
    title: String,
    msg: Message,
) {
    // The open thread is on screen too, and the overlay's chat.
    let active = store.chat_on_screen(&key);
    let in_overlay = store.overlay_chat().as_deref() == Some(key.as_str());
    // An open conversation's message comes on its own topic and on mine: told once.
    let seen = store.messages(&key).iter().any(|m| m.id == msg.id);
    store.push_message(&key, msg.clone());
    if let Some(conv_id) = key.strip_prefix("dm:") {
        store.touch_dm(
            conv_id,
            Some(crate::models::ConversationLastMessage {
                id: msg.id.clone(),
                encrypted: msg.encrypted,
                content: msg.content.clone(),
                author_id: msg.author_id.clone(),
                kind: msg.kind.clone(),
            }),
        );
        // A message, not a line about the conversation (a call, the group).
        let said = matches!(msg.kind.as_str(), "" | "default" | "user");
        if said && store.me().is_some_and(|me| me.id != msg.author_id) {
            store.note_dm_received(conv_id, msg.inserted_at.as_deref());
        }
    }

    if active {
        // Open, but nobody looking (window in the tray, minimized, behind another): told
        // as the web tells a hidden tab (`document.hidden`), without an unread mark. Its
        // own topic also brings back my messages.
        let mine = store.me().is_some_and(|me| me.id == msg.author_id);
        if !seen && !mine && !in_overlay && !store.focused() && wants_notice(store, &key, &msg) {
            announce_message(store, title, &key, &msg);
        }
        store.set_unread(&key, 0);
        // Only channel topics have a server-side mark_read handler; DmChannel has none.
        if key.starts_with("channel:") && (store.focused() || in_overlay) && has_joined(joined, &key) {
            // Tell the server the user saw this message.
            let join_ref = joined.get(&key).cloned().unwrap_or_default();
            let w = writer.clone();
            let reference = (next_ref)();
            let capture_key = key.clone();
            tokio::runtime::Handle::current().spawn(async move {
                let frame = push_frame(
                    Some(&join_ref),
                    &reference,
                    &capture_key,
                    "mark_read",
                    serde_json::json!({ "message_id": msg.id }),
                );
                let _ = w.lock().await.send_raw(&frame).await;
            });
        }
    } else if wants_notice(store, &key, &msg) {
        store.bump_unread(&key);
        announce_message(store, title, &key, &msg);
    }
    store.emit(CoreEvent::MessageArrived { key: key.clone() });
}

/// A message's sound and system notification (the app shows the latter only while
/// nobody is looking at the window).
fn announce_message(store: &Store, title: String, key: &str, msg: &Message) {
    // No message sound in do-not-disturb (web `isDnd`).
    if !store.do_not_disturb() {
        store.cue(incoming_sound(store, key, msg));
    }
    store.emit(CoreEvent::NotifyRequest {
        title,
        body: plain_of(msg),
        channel_key: key.to_string(),
    });
}

/// Tells the server the open channel is read up to its newest message, as
/// the web does when the last message is on screen (`markRead`). Without
/// it the server kept the old count, and the next badge refresh (every time
/// the window gets focus) brought back badges already seen.
async fn mark_active_read(
    store: &Arc<Store>,
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    joined: &HashMap<String, String>,
) {
    // Only when the user is looking.
    if !store.focused() {
        return;
    }
    // The open chat, and the thread open beside it.
    let keys = [Some(message_key(&store.active_channel())), store.thread_key()];
    for key in keys.into_iter().flatten() {
        // Only channel topics have mark_read.
        if !key.starts_with("channel:") {
            continue;
        }
        let Some(join_ref) = joined.get(&key).cloned() else { continue };
        let Some(last) = store.messages(&key).last().map(|m| m.id.clone()).filter(|id| !id.starts_with("temp-")) else {
            continue;
        };
        let frame = push_frame(Some(&join_ref), &next_ref(), &key, "mark_read", serde_json::json!({ "message_id": last }));
        let _ = writer.lock().await.send_raw(&frame).await;
    }
}

fn has_joined(_joined: &HashMap<String, String>, _key: &str) -> bool {
    // The join-ref lookup inside the spawn only matters for the server; if the
    // join is momentarily absent the push is silently dropped there.
    true
}

/// A message's `images` (its image links through the server), or none.
fn images_of(payload: &serde_json::Value) -> std::collections::HashMap<String, String> {
    payload.get("images").cloned().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

fn id_of(payload: &serde_json::Value) -> String {
    payload
        .get("id")
        .or_else(|| payload.get("messageId"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

/// `voice_move`: what to do when a moderator moved me (`payload`), given
/// the call I'm in now. Only from the call they moved me out of: if I left or
/// switched rooms meanwhile, it's stale and nothing happens.
fn voice_move_event(my_channel: Option<&str>, payload: &serde_json::Value) -> Option<CoreEvent> {
    let from = str_of(payload, "fromChannelId");
    let to = str_of(payload, "channelId");
    let mine = my_channel?;
    if from.is_empty() || to.is_empty() || !mine.eq_ignore_ascii_case(&from) || mine.eq_ignore_ascii_case(&to) {
        return None;
    }
    Some(CoreEvent::VoiceMoved {
        channel_id: to,
        channel_name: str_of(payload, "channelName"),
        by: str_of(payload, "by"),
        by_team: payload.get("byTeam").and_then(|v| v.as_bool()).unwrap_or(false),
    })
}

#[cfg(test)]
mod voice_move_tests {
    use super::*;

    fn payload() -> serde_json::Value {
        serde_json::json!({ "serverId": "s1", "channelId": "v2", "channelName": "Jogatina", "fromChannelId": "v1", "by": "Ana" })
    }

    #[test]
    fn follows_from_the_call_i_was_moved_out_of() {
        match voice_move_event(Some("v1"), &payload()) {
            Some(CoreEvent::VoiceMoved { channel_id, channel_name, by, by_team }) => {
                assert_eq!((channel_id.as_str(), channel_name.as_str(), by.as_str()), ("v2", "Jogatina", "Ana"));
                assert!(!by_team);
            }
            other => panic!("expected VoiceMoved, got {other:?}"),
        }
        // Ids may differ in case.
        assert!(voice_move_event(Some("V1"), &payload()).is_some());
    }

    #[test]
    fn says_when_the_dissonance_team_did_it() {
        let team = serde_json::json!({ "channelId": "v2", "channelName": "Jogatina", "fromChannelId": "v1", "by": null, "byTeam": true });
        match voice_move_event(Some("v1"), &team) {
            Some(CoreEvent::VoiceMoved { by, by_team, .. }) => assert!(by.is_empty() && by_team),
            other => panic!("expected VoiceMoved, got {other:?}"),
        }
    }

    #[test]
    fn ignores_a_stale_move() {
        // Out of any call, already in another room, or already there.
        assert!(voice_move_event(None, &payload()).is_none());
        assert!(voice_move_event(Some("v3"), &payload()).is_none());
        assert!(voice_move_event(Some("v2"), &payload()).is_none());
        assert!(voice_move_event(Some("v1"), &serde_json::json!({ "fromChannelId": "v1" })).is_none());
    }
}

fn str_of(payload: &serde_json::Value, key: &str) -> String {
    payload.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

fn str_of_opt(payload: &serde_json::Value, key: &str) -> Option<String> {
    payload.get(key).and_then(|v| v.as_str()).map(str::to_string)
}

/// Notification body: content or, when empty, the attachment list.
fn plain_of(msg: &Message) -> String {
    let content = msg.content.trim();
    if content.is_empty() && !msg.attachments.is_empty() {
        msg.attachments
            .iter()
            .map(|a| a.filename.clone().unwrap_or_else(|| "attachment".into()))
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        content.to_string()
    }
}

// ---------------------------------------------------------------------------
// Presence
// ---------------------------------------------------------------------------

/// At most one "friend online" sound in this long (several friends at once make one).
const FRIEND_ONLINE_QUIET: std::time::Duration = std::time::Duration::from_secs(3);
static FRIEND_ONLINE_AT: parking_lot::Mutex<Option<std::time::Instant>> = parking_lot::Mutex::new(None);

/// Applies who came and went; a friend coming online plays its sound (web `watchFriendsOnline`).
/// The whole list at once (`presence_state`, on joining) says nothing.
fn apply_presence_diff(store: &Store, diff: &serde_json::Value) {
    let joining: Vec<String> = diff.get("joins").and_then(|j| j.as_object()).map(|o| o.keys().cloned().collect()).unwrap_or_default();
    let was_online: Vec<bool> = joining.iter().map(|u| store.presence_entry(u).is_some()).collect();
    store.apply_presence_diff(diff);
    let me = store.me().map(|m| m.id);
    let arrived = joining
        .iter()
        .zip(was_online)
        .any(|(u, was)| !was && Some(u) != me.as_ref() && store.is_friend(u) && store.presence_entry(u).is_some());
    if arrived && !store.do_not_disturb() {
        let mut last = FRIEND_ONLINE_AT.lock();
        if last.is_none_or(|at| at.elapsed() >= FRIEND_ONLINE_QUIET) {
            *last = Some(std::time::Instant::now());
            store.cue(crate::cues::SoundEvent::FriendOnline);
        }
    }
}

// ---------------------------------------------------------------------------
// Game activity driver
// ---------------------------------------------------------------------------

/// The game everyone may see, the WoW character with it, and its pictures.
#[derive(Debug, Clone, PartialEq)]
struct Shown {
    game: String,
    character: Option<crate::games::wow::Character>,
    /// The game's Steam app id (the server shows its Steam cover).
    steam_app_id: Option<u64>,
    /// Its icon reached the server (`PUT /api/me/game-icon`).
    has_icon: bool,
}

/// What this session learned about each game's pictures.
#[derive(Default)]
struct GameArtSent {
    /// Game -> its icon went to the server (true) or was refused (false: not again).
    icon: std::collections::HashMap<String, bool>,
    /// Game -> its Steam app id (None: not a Steam game).
    steam: std::collections::HashMap<String, Option<u64>>,
}

/// The icon (once per game per session) and the Steam app id of `game`,
/// from its executable among `processes` (web `readArt`).
async fn game_art(api: &ApiClient, processes: &[String], game: &str, sent: &mut GameArtSent) -> (Option<u64>, bool) {
    let needs_icon = !sent.icon.contains_key(game);
    if needs_icon || !sent.steam.contains_key(game) {
        if let Some(exe) = crate::games::art::game_exe_path(processes, game) {
            // Reading the executable and the Steam manifests touches the disk.
            let (icon, steam) = tokio::task::spawn_blocking(move || {
                let icon = needs_icon.then(|| crate::games::art::exe_icon_png(&exe, 64)).flatten();
                (icon, crate::games::art::steam_app_id_of(&exe))
            })
            .await
            .unwrap_or((None, None));
            sent.steam.insert(game.to_string(), steam);
            if let Some(png) = icon {
                match api.put_game_icon(game, &png).await {
                    Ok(()) => {
                        sent.icon.insert(game.to_string(), true);
                    }
                    // A server without Redis (503) may take it later: only a refusal is final.
                    Err(crate::api::ApiError::Status(_, 422)) => {
                        sent.icon.insert(game.to_string(), false);
                    }
                    Err(e) => tracing::debug!("game icon: {e}"),
                }
            }
        }
    }
    (sent.steam.get(game).copied().flatten(), sent.icon.get(game) == Some(&true))
}

/// Every GAME_EVERY: detect the current game and heartbeat the backend when
/// the user allows it. The raw process list never leaves the machine.
/// Returns the game everyone may see (None when nothing runs or the user
/// keeps game activity off), for the presence announcement.
async fn game_activity_tick(
    store: &Arc<Store>,
    api: &ApiClient,
    wow: &mut crate::games::wow::WowAddon,
    art: &mut GameArtSent,
) -> Option<Shown> {
    let processes = crate::games::running_processes();
    let game = crate::games::current_game_in(&processes);
    store.set_game(game.clone());

    // Keep the WoW addon installed (whether the game runs or not), unless
    // the user turned it off. Never uninstalled here.
    let addon = crate::config::Config::load().wow_addon;
    if addon {
        wow.check(&processes);
    } else {
        wow.recheck();
    }

    let allowed =
        store.game_enabled() && store.me().map(|m| m.show_game_activity).unwrap_or(false);

    if !allowed {
        store.clear_activity_report();
        return None;
    }

    let Some(game_name) = game else {
        store.clear_activity_report();
        return None;
    };

    // For WoW, the character the addon saved last (/reload or logout), and
    // the player's other saved characters (sent with each heartbeat).
    let (character, others) =
        if addon && crate::games::wow::is_wow(&game_name) { wow.characters() } else { (None, Vec::new()) };

    // Report when the game (or its character) changed or the previous
    // window expired.
    let reported = store.last_reported_game();
    let changed = reported.as_deref() != Some(game_name.as_str()) || store.last_reported_character() != character;
    let expired = store.activity_report_due();

    if changed || expired {
        match api.report_activity(&game_name, character.as_ref(), &others).await {
            Ok(_) => {
                store.set_last_reported_game(game_name.clone());
                store.set_last_reported_character(character.clone());
                store.set_activity_report_until(now_plus(85));
            }
            Err(e) => tracing::debug!("activity heartbeat failed: {e}"),
        }
    }
    let (steam_app_id, has_icon) = game_art(api, &processes, &game_name, art).await;
    Some(Shown { game: game_name, character, steam_app_id, has_icon })
}

/// The `update_game` payload for presence:global: the game and its WoW
/// character (or null, which clears it).
fn game_presence_payload(shown: Option<&Shown>) -> serde_json::Value {
    match shown {
        Some(s) => {
            let mut payload = serde_json::json!({ "game": s.game, "character": s.character });
            if let Some(id) = s.steam_app_id {
                payload["steam_app_id"] = id.into();
            }
            if s.has_icon {
                payload["has_icon"] = true.into();
            }
            payload
        }
        None => serde_json::json!({ "game": null, "character": null }),
    }
}

fn now_plus(secs: u64) -> Instant {
    Instant::now() + Duration::from_secs(secs)
}

// ---------------------------------------------------------------------------
// Friends / servers helpers
// ---------------------------------------------------------------------------

/// Human message from an API error (`{"error": "..."}` bodies first).
/// `{enabled, backupCodesLeft}` from `/api/me/2fa`.
fn two_factor_status(v: &serde_json::Value) -> TwoFactorEvent {
    TwoFactorEvent::Status {
        enabled: v.get("enabled").and_then(|b| b.as_bool()).unwrap_or(false),
        backup_codes_left: v.get("backupCodesLeft").and_then(|n| n.as_u64()).unwrap_or(0) as u32,
    }
}

async fn refresh_two_factor(store: &Store, api: &ApiClient) {
    if let Ok(v) = api.two_factor().await {
        store.emit(CoreEvent::TwoFactor(two_factor_status(&v)));
    }
}

/// Turning it on, or new backup codes: both answer `{backupCodes}`.
async fn two_factor_codes(store: &Store, api: &ApiClient, path: &str, code: String) {
    match api.two_factor_post(path, serde_json::json!({ "code": code })).await {
        Ok(v) => {
            let codes = v
                .get("backupCodes")
                .and_then(|c| c.as_array())
                .map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            store.emit(CoreEvent::TwoFactor(TwoFactorEvent::BackupCodes(codes)));
        }
        Err(e) => store.emit(CoreEvent::TwoFactor(TwoFactorEvent::Failed { message: api_message(&e) })),
    }
    refresh_two_factor(store, api).await;
}

/// The bytes of a `data:image/png;base64,…` address.
fn png_of_data_url(url: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let b64 = url.strip_prefix("data:image/png;base64,")?;
    base64::engine::general_purpose::STANDARD.decode(b64).ok()
}

/// The server refused because the two people are not friends.
fn not_friends(e: &ApiError) -> bool {
    matches!(e, ApiError::Status(body, 403) if body.get("error").and_then(|v| v.as_str()) == Some("not_friends"))
}

/// What to say when a group DM action is refused: the server's reason in words.
fn group_dm_error(e: &crate::api::ApiError) -> String {
    use crate::text::tr;
    let reason = match e {
        crate::api::ApiError::Status(body, _) => body.get("error").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        _ => String::new(),
    };
    match reason.as_str() {
        "not_friends" => tr("dm.group.notFriends", "You can only add your own friends.", &[]),
        "too_many" => tr("dm.group.full", "A group holds up to {max} people.", &[("max", &crate::group_dm::MAX_MEMBERS.to_string())]),
        _ => tr("dm.group.failed", "That didn't work. Try again.", &[]),
    }
}

async fn connect_guest(store: &Arc<Store>, api: &ApiClient, domain: String, join_code: Option<String>) {
    // The other instance is reached the way home is (plain HTTP only for a home that is).
    let scheme = if api.base().starts_with("http://") { "http" } else { "https" };
    let base_url = format!("{scheme}://{domain}");
    let session = async {
        let token = api.federation_identity_token(&domain).await.map_err(|e| crate::federation::error_reason(&e))?;
        let guest = ApiClient::new(&base_url, "").map_err(|e| e.to_string())?;
        guest.federation_guest_session(&token).await.map_err(|e| crate::federation::error_reason(&e))
    };
    match session.await {
        Ok(s) => store.emit(CoreEvent::GuestSession { domain, base_url, token: s.token, expires_at: s.expires_at, join_code }),
        Err(message) => store.emit(CoreEvent::GuestFailed { domain, message, joining: join_code.is_some() }),
    }
}

async fn federation_reload(store: &Arc<Store>, api: &ApiClient) {
    let result = api.admin_federation().await.map_err(|e| api_message(&e));
    store.emit(CoreEvent::Federation { result });
}

fn federation_failed(store: &Arc<Store>, key: &str, english: &str, e: &crate::api::ApiError) {
    let message = format!("{}: {}", crate::text::tr(key, english, &[]), crate::federation::error_reason(e));
    store.emit(CoreEvent::Toast { message });
}

fn api_message(e: &crate::api::ApiError) -> String {
    // `ApiError`'s Display already turns response bodies into human text.
    e.to_string()
}

async fn refresh_gif_favorites(store: &Arc<Store>, api: &ApiClient) {
    match api.gif_favorites().await {
        Ok(list) => store.update_gifs(|g| {
            g.favorites = list;
            g.favorites_loaded = true;
        }),
        Err(e) => tracing::debug!("gif favorites: {e}"),
    }
}

async fn gif_favorite_done(store: &Arc<Store>, api: &ApiClient, result: Result<(), crate::api::ApiError>) {
    match result {
        Ok(()) => store.emit(CoreEvent::GifFavoriteResult { ok: true, message: String::new() }),
        Err(e) => store.emit(CoreEvent::GifFavoriteResult { ok: false, message: gif_error(&e) }),
    }
    refresh_gif_favorites(store, api).await;
}

/// Human text for a GIF API refusal (the backend's error codes).
fn gif_error(e: &crate::api::ApiError) -> String {
    let code = match e {
        crate::api::ApiError::Status(body, _) => body.get("error").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        _ => String::new(),
    };
    match code.as_str() {
        "rate_limited" => "Too many searches in a row — wait a minute.".into(),
        "gif_provider_unavailable" => "GIF search is down right now. Favorites and the server's GIFs still work.".into(),
        "favorite_limit" => "You reached the favorites limit. Remove some to keep new ones.".into(),
        "already_favorite" => "That GIF is already in your favorites.".into(),
        "invalid_gif" => "That file can't be a favorite.".into(),
        "gif_search_disabled" => "This server has no GIF search.".into(),
        _ => api_message(e),
    }
}

async fn refresh_usable_emojis(store: &Arc<Store>, api: &ApiClient) {
    match api.usable_emojis().await {
        Ok(list) => store.set_usable_emojis(list),
        Err(e) => tracing::debug!("usable emoji: {e}"),
    }
}

async fn refresh_usable_stickers(store: &Arc<Store>, api: &ApiClient) {
    match api.usable_stickers().await {
        Ok(list) => store.set_usable_stickers(list),
        Err(e) => tracing::debug!("usable stickers: {e}"),
    }
}

async fn refresh_server_stickers(store: &Arc<Store>, api: &ApiClient, server_id: &str) {
    match api.server_stickers(server_id).await {
        Ok((list, limit)) => store.set_server_stickers(server_id, list, limit),
        Err(e) => tracing::debug!("stickers of {server_id}: {e}"),
    }
}

/// After adding or editing a sticker: refresh, or say what went wrong.
async fn sticker_saved(store: &Arc<Store>, api: &ApiClient, server_id: &str, result: Result<(), ApiError>) {
    match result {
        Ok(()) => {
            store.emit(CoreEvent::StickerSaved { ok: true, message: String::new() });
            refresh_server_stickers(store, api, server_id).await;
            refresh_usable_stickers(store, api).await;
        }
        Err(e) => {
            let message = match api_message(&e).as_str() {
                "sticker_limit" => crate::text::tr("stickerError.limit", "This server already has the maximum of stickers (30).", &[]),
                "name_taken" => crate::text::tr("stickerError.taken", "There's already a sticker with that name here.", &[]),
                "invalid_sticker" => crate::text::tr("stickerError.invalid", "Use PNG, GIF or WebP, with a name of 2 to 30 characters.", &[]),
                other => other.to_string(),
            };
            store.emit(CoreEvent::StickerSaved { ok: false, message });
        }
    }
}

async fn refresh_server_emojis(store: &Arc<Store>, api: &ApiClient, server_id: &str) {
    match api.server_emojis(server_id).await {
        Ok((list, limit)) => store.set_server_emojis(server_id, list, limit),
        Err(e) => tracing::debug!("emoji of {server_id}: {e}"),
    }
}

/// After adding or renaming: refresh the lists, or say what went wrong.
async fn emoji_saved(store: &Arc<Store>, api: &ApiClient, server_id: &str, result: Result<(), ApiError>) {
    match result {
        Ok(()) => {
            store.emit(CoreEvent::EmojiSaved { ok: true, message: String::new() });
            refresh_server_emojis(store, api, server_id).await;
            refresh_usable_emojis(store, api).await;
        }
        Err(e) => {
            let message = match api_message(&e).as_str() {
                "emoji_limit" => crate::text::tr("emojiError.limit", "This server already has 50 emoji.", &[]),
                "name_taken" => crate::text::tr("emojiError.taken", "There's already an emoji with that name.", &[]),
                "invalid_emoji" => crate::text::tr("emojiError.invalid", "A name of 2 to 32 letters, numbers or _, and a PNG, GIF, WebP or JPEG image.", &[]),
                other => other.to_string(),
            };
            store.emit(CoreEvent::EmojiSaved { ok: false, message });
        }
    }
}

async fn refresh_sounds(store: &Arc<Store>, api: &ApiClient, server_id: &str) {
    match api.sounds(server_id).await {
        Ok((list, limit)) => {
            store.set_sounds(server_id, list, limit);
            store.emit(CoreEvent::SoundsLoaded { server_id: server_id.to_string(), ok: true });
        }
        Err(e) => {
            tracing::warn!("sounds of {server_id}: {e}");
            store.emit(CoreEvent::SoundsLoaded { server_id: server_id.to_string(), ok: false });
        }
    }
}

/// Reloads the admin's account invites into the UI.
async fn refresh_account_invites(store: &Arc<Store>, api: &ApiClient) {
    match api.account_invites().await {
        Ok(invites) => store.emit(CoreEvent::AccountInvites { invites }),
        Err(e) => store.emit(CoreEvent::Error { message: crate::text::tr("core.invitesError", "invites: {error}", &[("error", &api_message(&e))]) }),
    }
}

/// Opens a thread beside its channel: its summary, its history, its topic (the
/// previous thread's topic is left).
/// Opens a thread beside its channel. Reached from search, its channel may not
/// be the open one: that opens first, or the panel (shown only beside its own
/// channel) would close again.
#[allow(clippy::too_many_arguments)]
async fn open_thread_beside(
    store: &Arc<Store>,
    api: &ApiClient,
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    joined: &mut HashMap<String, String>,
    pending: &mut HashMap<String, Pending>,
    thread_id: &str,
) {
    if let Ok(t) = api.thread(thread_id).await {
        let here = store.active_channel().channel_id.is_some_and(|c| c.eq_ignore_ascii_case(&t.parent_channel_id));
        let server = match store.selection() {
            crate::store::Selection::Server(id) => Some(id),
            _ => None,
        };
        if let (false, Some(server_id)) = (here, server) {
            // Not through a nested handle_cmd (see `Cmd::OpenSearchHit`).
            Box::pin(select_server(store, api, writer, next_ref, joined, pending, server_id, Some(t.parent_channel_id.clone()))).await;
        }
    }
    if store.thread_panel().is_none_or(|t| t.id != thread_id) {
        store.clear_thread_box();
    }
    open_thread(store, api, writer, next_ref, joined, pending, thread_id).await
}

/// `Cmd::OverlayChat`: the overlay's chat becomes `key` (loaded and joined), or closes. The
/// one before is left, unless the app has it open too.
async fn overlay_chat(
    store: &Arc<Store>,
    api: &ApiClient,
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    joined: &mut HashMap<String, String>,
    pending: &mut HashMap<String, Pending>,
    key: Option<String>,
) {
    let old = store.overlay_chat();
    if old == key {
        return;
    }
    store.set_overlay_chat(key.clone());
    if let Some(old) = old.filter(|k| !store.chat_on_screen(k)) {
        leave_topic(writer, next_ref, joined, &old).await;
    }
    let Some(key) = key else { return };
    // Open in the app too: its messages are here and live already.
    if joined.contains_key(&key) && message_key(&store.active_channel()) == key {
        return;
    }
    if let Some(id) = key.strip_prefix("dm:") {
        enter_dm(store, api, id).await;
        send_join(writer, next_ref, &key, joined, pending, None).await;
    } else if let Some(id) = key.strip_prefix("channel:") {
        enter_channel(store, api, writer, next_ref, id, joined, pending).await;
    }
}

async fn open_thread(
    store: &Arc<Store>,
    api: &ApiClient,
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    joined: &mut HashMap<String, String>,
    pending: &mut HashMap<String, Pending>,
    thread_id: &str,
) {
    if let Some(old) = store.thread_key() {
        if old != format!("channel:{thread_id}") {
            leave_topic(writer, next_ref, joined, &old).await;
        }
    }
    match api.thread(thread_id).await {
        Ok(t) => {
            store.set_thread_panel(Some(t));
            let key = format!("channel:{thread_id}");
            let (path, ws_topic, channel_key) = topic_parts(&key);
            match fetch_messages(api, &path, None).await {
                Ok((messages, has_more)) => store.set_messages(&key, messages, has_more),
                Err(e) => store.emit(CoreEvent::Error { message: e.to_string() }),
            }
            send_join(writer, next_ref, &ws_topic, joined, pending, channel_key).await;
        }
        Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
    }
}

/// Renames or archives the open thread.
async fn thread_change(store: &Arc<Store>, api: &ApiClient, body: serde_json::Value) {
    let Some(open) = store.thread_panel() else { return };
    match api.update_thread(&open.id, body).await {
        Ok(t) => store.update_thread(t),
        Err(e) => store.emit(CoreEvent::Error { message: api_message(&e) }),
    }
}

async fn refresh_blocks(store: &Arc<Store>, api: &ApiClient) {
    match api.blocks().await {
        Ok(list) => store.set_blocks(list),
        Err(e) => tracing::debug!("blocks refresh failed: {e}"),
    }
}

/// A page of the inbox for `tab` (the one shown when `None`): the first, or the next (`more`).
async fn load_inbox(store: &Store, api: &ApiClient, tab: Option<crate::inbox::InboxTab>, more: bool) {
    let (tab, before) = store.update_inbox(|i| {
        let tab = tab.unwrap_or(i.tab);
        if tab != i.tab {
            // Another tab: its own list (the old one would mix kinds).
            *i = crate::inbox::Inbox { tab, unread: i.unread, ..Default::default() };
        }
        i.loading = true;
        (tab, if more { i.items.last().map(|x| x.id.clone()) } else { None })
    });
    if more && before.is_none() {
        store.update_inbox(|i| i.loading = false);
        return;
    }
    match api.inbox(before.as_deref(), tab.kinds()).await {
        Ok(page) => store.update_inbox(|i| i.set_page(tab, page, more)),
        Err(e) => {
            tracing::debug!("inbox load failed: {e}");
            store.update_inbox(|i| {
                if i.tab == tab {
                    i.loading = false;
                    i.failed = true;
                }
            });
        }
    }
}

async fn refresh_friends(store: &Arc<Store>, api: &ApiClient) {
    match (api.friends().await, api.friend_requests().await) {
        (Ok(friends), Ok(requests)) => {
            store.set_friends(friends, requests);
            store.emit(CoreEvent::FriendsLoaded);
        }
        (Err(e), _) | (_, Err(e)) => tracing::debug!("friends refresh failed: {e}"),
    }
}

/// We left or deleted `server_id`: drop it from the UI and go home.
async fn server_gone(
    store: &Arc<Store>,
    api: &ApiClient,
    writer: &Arc<tokio::sync::Mutex<Writer>>,
    next_ref: &RefFn,
    joined: &mut HashMap<String, String>,
    server_id: &str,
) {
    if matches!(store.selection(), Selection::Server(ref id) if id == server_id) {
        leave_current(store, writer, next_ref, joined).await;
        store.set_selection(Selection::Home, crate::store::ChannelRef::default());
    }
    store.invalidate_server(server_id);
    match api.servers().await {
        Ok(servers) => store.set_servers(servers),
        Err(e) => store.emit(CoreEvent::Error { message: e.to_string() }),
    }
}

/// Refetches a server's detail (and its roles with member counts).
/// How many times, and how far apart, the server is asked about a payment the person
/// says they made (the web's `confirmPayment`).
const CONFIRM_PAYMENT_TRIES: u32 = 4;
const CONFIRM_PAYMENT_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// The server's hosting plan, limits and usage, read again.
async fn refresh_plan(store: &Arc<Store>, api: &ApiClient, server_id: &str) {
    match api.server_plan(server_id).await {
        Ok(plan) => store.set_plan(server_id, plan),
        Err(e) => tracing::debug!("server plan: {e}"),
    }
}

/// What is on sale for the server and who pays for its seats, read again.
async fn refresh_billing(store: &Arc<Store>, api: &ApiClient, server_id: &str) {
    match api.server_billing(server_id).await {
        Ok(billing) => {
            store.set_billing(server_id, billing);
            store.emit(CoreEvent::BillingLoaded { server_id: server_id.to_string() });
        }
        Err(e) => tracing::debug!("server billing: {e}"),
    }
}

async fn refresh_server(store: &Arc<Store>, api: &ApiClient, server_id: &str) {
    match api.server(server_id).await {
        Ok(detail) => {
            store.upsert_server(detail);
            if let Ok(roles) = api.roles(server_id).await {
                store.set_server_roles(server_id, roles);
            }
            store.emit(CoreEvent::ServerLoaded { server_id: server_id.to_string() });
        }
        Err(e) => tracing::debug!("server refresh failed: {e}"),
    }
}

/// Ends a settings mutation: refresh on success, report either way.
/// Loads a server's list of bans into the store.
/// After a decision: the count and every queue of the server that is on screen.
async fn refresh_automod(store: &Arc<Store>, api: &ApiClient, server_id: &str) {
    if let Ok(settings) = api.automod(server_id).await {
        store.set_automod(server_id, settings);
    }
    for reviewed in store.mod_flags_loaded(server_id) {
        if let Ok(list) = api.mod_flags(server_id, reviewed).await {
            store.set_mod_flags(server_id, reviewed, list);
        }
    }
}

async fn load_bans(store: &Arc<Store>, api: &ApiClient, server_id: &str) {
    match api.server_bans(server_id).await {
        Ok(list) => {
            store.set_bans(server_id, list);
            store.emit(CoreEvent::BansLoaded { server_id: server_id.to_string(), ok: true });
        }
        Err(e) => {
            store.emit(CoreEvent::Error { message: api_message(&e) });
            store.emit(CoreEvent::BansLoaded { server_id: server_id.to_string(), ok: false });
        }
    }
}

async fn server_saved(store: &Arc<Store>, api: &ApiClient, server_id: &str, result: Result<(), crate::api::ApiError>) {
    let (ok, message) = match result {
        Ok(()) => {
            refresh_server(store, api, server_id).await;
            // The rail's name/icon come from the summaries.
            if let Ok(servers) = api.servers().await {
                store.set_servers(servers);
            }
            (true, String::new())
        }
        Err(e) => (false, api_message(&e)),
    };
    store.emit(CoreEvent::ServerSaved { server_id: server_id.to_string(), ok, message });
}

/// Stores the poll a poll action returned, or reports why it failed.
fn poll_result(store: &Arc<Store>, result: Result<crate::models::Poll, crate::api::ApiError>) {
    match result {
        Ok(poll) => {
            store.upsert_poll(poll);
            store.emit(CoreEvent::PollsChanged);
        }
        Err(e) => store.emit(CoreEvent::PollError { message: api_message(&e) }),
    }
}

#[cfg(test)]
mod game_art_tests {
    use super::{game_presence_payload, Shown};

    #[test]
    fn update_game_carries_the_pictures_only_when_there_are_some() {
        let mut shown = Shown { game: "AION 2".into(), character: None, steam_app_id: None, has_icon: false };
        assert_eq!(game_presence_payload(Some(&shown)), serde_json::json!({ "game": "AION 2", "character": null }));

        shown.steam_app_id = Some(3393110);
        shown.has_icon = true;
        assert_eq!(
            game_presence_payload(Some(&shown)),
            serde_json::json!({ "game": "AION 2", "character": null, "steam_app_id": 3393110, "has_icon": true })
        );
        assert_eq!(game_presence_payload(None), serde_json::json!({ "game": null, "character": null }));
    }
}

#[cfg(test)]
mod limit_tests {
    use super::limit_refusal;
    use serde_json::json;

    #[test]
    fn reads_rest_and_socket_refusals() {
        // REST 429 body
        assert_eq!(limit_refusal(&json!({"error": "rate_limited", "retry_after": 7})), Some(("rate_limited".into(), 7)));
        // socket reply response
        assert_eq!(limit_refusal(&json!({"reason": "slowmode", "retry_after": 30})), Some(("slowmode".into(), 30)));
    }

    #[test]
    fn waits_at_least_a_second() {
        assert_eq!(limit_refusal(&json!({"error": "rate_limited"})), Some(("rate_limited".into(), 1)));
        assert_eq!(limit_refusal(&json!({"error": "rate_limited", "retry_after": 0})), Some(("rate_limited".into(), 1)));
    }

    #[test]
    fn a_timeout_counts_its_seconds_left() {
        let until = (chrono::Utc::now() + chrono::Duration::seconds(90)).to_rfc3339();
        let (reason, left) = limit_refusal(&json!({"error": "timed_out", "until": until})).unwrap();
        assert_eq!(reason, "timed_out");
        assert!((88..=90).contains(&left), "{left}");
        assert_eq!(limit_refusal(&json!({"reason": "timed_out"})), Some(("timed_out".into(), 1)));
    }

    #[test]
    fn other_errors_are_not_refusals() {
        assert_eq!(limit_refusal(&json!({"error": "insufficient permissions"})), None);
        assert_eq!(limit_refusal(&json!({"reason": "not_found"})), None);
        assert_eq!(limit_refusal(&json!({})), None);
    }
}

/// The server's error code for a theme action (`too_many_themes`, `invalid_theme`…).
fn theme_error(e: &ApiError) -> String {
    match e {
        ApiError::Status(body, _) => body.get("error").and_then(|v| v.as_str()).unwrap_or("unknown").to_string(),
        _ => "network".into(),
    }
}
