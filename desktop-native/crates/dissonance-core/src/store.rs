//! Central client state shared between the Phoenix Channels session (async
//! task) and the UI thread. Short-lived mutex locking plus a version counter
//! the UI cheap-polls to detect changes.

use crate::cmd::{CoreEvent, ConnState};
use crate::models::*;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::sync::mpsc::Sender as StdSender;
use std::time::{Duration, Instant};

/// Which message box a pending file or reply belongs to: the open chat's, or
/// the side thread panel's (both can be on screen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Slot {
    #[default]
    Chat,
    Thread,
}

#[derive(Debug, Clone, Default)]
pub struct ChannelRef {
    pub channel_id: Option<String>,
    pub conversation_id: Option<String>,
}

impl ChannelRef {
    pub fn topic(&self) -> Option<String> {
        self.channel_id
            .as_ref()
            .map(|id| format!("channel:{id}"))
            .or_else(|| self.conversation_id.as_ref().map(|id| format!("dm:{id}")))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    Home,
    Server(String), // id; Server(ChannelView) lives in `active_channel`
}

/// A WoW Armory request (`Cmd::LoadWowArmory`).
#[derive(Debug, Clone)]
pub enum ArmoryState {
    Loading,
    Ready(Arc<crate::models::ArmoryCharacter>),
    /// HTTP status (404 not found, 429 rate limited…; 0: no answer).
    Failed(u16),
}

#[derive(Debug, Clone, Default)]
pub struct VoiceSeat {
    pub user_id: String,
    pub display_name: String,
    pub muted: bool,
    pub deafened: bool,
    pub video: bool,
    pub screen_share: bool,
    /// LiveKit connection quality (live roster only).
    pub quality: Quality,
    /// E2EE status of this member's media (live roster only).
    pub crypto: SeatCrypto,
    /// Their app can be controlled from here ("Pedir controle"; live roster only).
    pub controllable: bool,
    /// Who controls their computer now (an identity), when someone does (live roster only).
    pub controlled_by: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SeatCrypto {
    /// Room isn't encrypted, or nothing known yet.
    #[default]
    Unknown,
    /// Their frames decrypt fine.
    Ok,
    /// They aren't encrypting (no passphrase on their side).
    Unencrypted,
    /// Their frames don't decrypt: different passphrase.
    KeyMismatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quality {
    #[default]
    Unknown,
    Lost,
    Poor,
    Good,
    Excellent,
}

/// Health of our voice connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VoiceLink {
    #[default]
    Connected,
    /// The SDK is healing the session (ICE restart / resume).
    Reconnecting,
    /// The SDK gave up; we're rejoining with a fresh token.
    Rejoining { attempt: u32 },
}

/// The client's own live voice connection (mirrors LiveKit room state).
#[derive(Debug, Clone, PartialEq)]
pub struct VoiceSession {
    pub channel_id: String,
    /// True while the initial connect/publish is still in flight.
    pub connecting: bool,
    pub muted: bool,
    /// Whether we hold a publishable mic (no `speak` permission → view only).
    pub can_speak: bool,
    /// Whether we may publish video (camera / screen share).
    pub can_video: bool,
    /// Playback silenced (and mic muted) by us.
    pub deafened: bool,
    pub link: VoiceLink,
    /// Media and data are end-to-end encrypted with the channel passphrase.
    pub encrypted: bool,
    pub screen_share: ShareState,
    pub camera: ShareState,
    /// The running screen share, once published.
    pub share: Option<LiveShare>,
    /// Round-trip time to the media server (ms), once measured.
    pub rtt_ms: Option<u32>,
    /// When we entered this room (unix seconds), kept across rejoins. Sent with the
    /// presence, so the room's "since when" survives a reconnect.
    pub joined_at: i64,
}

/// What a screen share shows and whether its sound goes along.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveShare {
    pub source: crate::media::ShareSource,
    /// When the live started (unix ms); kept across quality changes.
    pub since_ms: i64,
    pub audio: ShareAudio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareAudio {
    /// The system can't capture it (or the capture failed): `reason` says why.
    Unavailable,
    Off,
    On,
}

/// An outgoing feed (screen share / camera), as the UI shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareState {
    Off,
    /// Capture is starting (OS picker up / camera opening).
    Starting,
    On,
}

/// One entry of the in-call chat (LiveKit data streams, not persisted).
#[derive(Debug, Clone, PartialEq)]
pub struct CallChatItem {
    /// Stream id (unique per message/file).
    pub id: String,
    pub user_id: String,
    pub display_name: String,
    pub mine: bool,
    pub at: std::time::SystemTime,
    pub body: CallChatBody,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CallChatBody {
    Text(String),
    File {
        name: String,
        size: Option<u64>,
        /// 0..1 while transferring.
        progress: f32,
        state: FileState,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum FileState {
    Sending,
    Sent,
    Receiving,
    /// Saved at this path.
    Received(std::path::PathBuf),
    Failed(String),
}

/// Start-page reachability of a server.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum ServerHealth {
    #[default]
    Unknown,
    Checking,
    /// Reachable and it is a Dissonance server; what it supports.
    Online(ServerInfo),
    Offline(String),
}

/// What `/health` advertises (older servers: just `status`/`app`).
#[derive(Debug, Clone, PartialEq, Default, serde::Deserialize)]
#[serde(default)]
pub struct ServerInfo {
    pub version: Option<String>,
    pub name: Option<String>,
    pub auth: Option<AuthMethods>,
    /// How many days a new server's trial of the paid plan lasts, where the instance
    /// charges for hosting and offers one (docs/hosting-plans.md).
    #[serde(rename = "trialDays")]
    pub trial_days: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Default, serde::Deserialize)]
#[serde(default)]
pub struct AuthMethods {
    pub google: bool,
    pub password: bool,
    /// "open" | "invite" | "closed"
    pub registration: Option<String>,
    /// A chat server's invite also creates an account.
    #[serde(rename = "serverInvites")]
    pub server_invites: bool,
    /// No accounts yet: the first one created becomes the admin.
    pub bootstrap: bool,
}

/// Presence snapshot entry (restored on state/diff updates).
#[derive(Debug, Clone, Default)]
pub struct PresenceEntry {
    pub user_id: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub status: String,
    pub voice_channel_id: Option<String>,
    pub voice_muted: Option<bool>,
    pub voice_deafened: Option<bool>,
    pub voice_sharing: Option<bool>,
    /// Their camera is on in the call.
    pub voice_video: Option<bool>,
    /// Unix seconds when they entered their current voice room.
    pub voice_joined_at: Option<i64>,
    pub online_at: Option<serde_json::Value>,
    /// One of their connections is a phone or tablet (the web's
    /// `isMobile`): the status mark becomes a phone.
    pub mobile: bool,
    /// What they are playing, when a connection says so.
    pub game: Option<crate::models::PresenceGame>,
}

/// The safety number with one other person of an encrypted conversation (docs/e2ee.md §6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SafetyEntry {
    pub user: String,
    /// None when they have no device in the conversation's group (yet).
    pub digits: Option<String>,
    pub trust: crate::e2ee::Trust,
    /// The number comes from their account key: it covers all their devices.
    pub account: bool,
}

/// The backup of encrypted messages (docs/e2ee.md §15), as the screens show it.
#[derive(Clone, Debug, Default)]
pub struct BackupView {
    /// Where it stands for this device; None until the engine answered.
    pub status: Option<dissonance_e2ee::engine::BackupStatus>,
    /// An action is running.
    pub busy: bool,
    /// Why the last action failed, in words for the person.
    pub error: Option<String>,
    /// A recovery key just made, to show once (`take_recovery_key`), and whether it
    /// replaced another.
    pub recovery_key: Option<(String, bool)>,
}

/// A file of an encrypted message on its way to being shown (`Store::encrypted_file`).
#[derive(Clone)]
pub enum EncryptedFile {
    Loading,
    /// Decrypted, and checked to be the file its message refers to.
    Ready(Arc<[u8]>),
    /// It could not be downloaded, or it is not the file its message refers to.
    Failed,
}

impl std::fmt::Debug for EncryptedFile {
    // Never the content of a decrypted file, in a log or anywhere else.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EncryptedFile::Loading => f.write_str("Loading"),
            EncryptedFile::Ready(bytes) => write!(f, "Ready({} bytes)", bytes.len()),
            EncryptedFile::Failed => f.write_str("Failed"),
        }
    }
}

/// See `Store::set_focus_probe`.
type FocusProbe = Box<dyn Fn() -> Option<bool> + Send + Sync>;

pub struct Store {
    inner: Mutex<Inner>,
    /// This app's end-to-end encryption device, once the session opened it
    /// (`crate::e2ee::glue`). Its own lock: it is held across requests to the server.
    e2ee: crate::e2ee::glue::Slot,
    /// Whether that device is open: the app offers encryption only then.
    e2ee_ready: std::sync::atomic::AtomicBool,
    /// The conversations this device knows are end-to-end encrypted (`known_encrypted`).
    e2ee_known: Mutex<HashMap<String, ConversationE2ee>>,
    /// The other instance this store is a guest on (docs/federation.md 7.4), or none for the
    /// home instance. A guest session runs no encryption, game activity or keychain.
    guest_of: Mutex<Option<String>>,
    /// Asks the system whether the window is in front (`set_focus_probe`).
    focus_probe: std::sync::OnceLock<FocusProbe>,
    /// Post-processing mic level 0..1 (written by the audio DSP thread).
    pub audio_level: std::sync::Arc<crate::audio::AtomicF32>,
    /// The app's sound cues (see `crate::cues`; `Store::cue` plays one).
    pub cues: crate::cues::CuePlayer,
    /// Audio attachments played in the chat (see `crate::player`).
    pub player: crate::player::MediaPlayer,
    /// Camera background blur on/off, watched by the capture thread (seeded
    /// from the config when the camera starts, live on settings changes).
    pub camera_blur: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Live video frames (own lock; never bumps `version`).
    pub video: std::sync::Arc<crate::media::VideoBoard>,
    version: AtomicU64,
    /// Bumped whenever the drawings over a live change: the window and the overlay over my
    /// screen wait on it instead of looking now and then (`wait_ink`, `set_ink_waker`).
    ink: (Mutex<u64>, parking_lot::Condvar),
    ink_waker: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>,
    /// UI feed (CoreEvent fan-out, single receiver in the app).
    events: StdSender<CoreEvent>,
}

#[derive(Debug)]
struct Inner {
    base_url: Option<String>,
    token: Option<String>,
    me: Option<Me>,
    conn: ConnState,
    servers: Vec<ServerSummary>,
    /// My server rail as last saved; none until it loads.
    rail: Option<Vec<crate::models::RailItem>>,
    /// Shared, not copied: a frame asks for the open server several times, and a copy of one
    /// with a thousand members took 0.3 ms (most of a frame, with a few reactions on screen).
    server_details: HashMap<String, Arc<ServerDetail>>,
    /// channel id → (server id, is voice), for servers whose details
    /// aren't loaded: from `/api/me/server-activity` and `new_server_message`.
    channel_servers: HashMap<String, (String, bool)>,
    dms: Vec<Conversation>,
    /// The other instances this person visits (docs/federation.md 7.4, 10).
    federation_connections: Vec<crate::models::FederationConnection>,
    /// Calls with friends I am part of, by conversation id (`crate::dm_call`); an ended one is gone.
    dm_calls: HashMap<String, crate::dm_call::DmCall>,
    /// The last call that ended, as the server said it (why: `reason`).
    dm_call_ended: Option<crate::dm_call::DmCall>,
    /// A video call I started or answered: the camera turns on once its room is up.
    dm_camera_on_join: Option<String>,
    /// My calendar (`crate::calendar`), by event id; `None` until it was loaded.
    calendar: Option<HashMap<String, crate::calendar::CalendarEvent>>,
    /// Events I just put back myself ("Desfazer"): coming back over the socket, they aren't news.
    calendar_rejoining: std::collections::HashSet<String>,
    /// My inbox (`crate::inbox`): the tab shown and the unread count.
    inbox: crate::inbox::Inbox,
    selection: Selection,
    active_channel: ChannelRef,
    /// Topic key (channel id or dm id) → its messages. Shared: the UI reads them every frame
    /// without a copy; a change copies only while the UI still holds the old list.
    messages: HashMap<String, Arc<Vec<Message>>>,
    has_more: HashMap<String, bool>,
    /// Topics whose history ends where it does because of the server's plan.
    older_hidden: HashMap<String, bool>,
    /// server_id -> hosting plan (only where the instance has plans).
    plans: HashMap<String, crate::plans::ServerPlan>,
    /// server_id -> what is on sale and who pays for its seats (same instances).
    billing: HashMap<String, crate::billing::Billing>,
    unread: HashMap<String, u64>,
    last_read: HashMap<String, Option<String>>, // from channel join reply
    typing: HashMap<String, Vec<TypingEntry>>,
    presence: HashMap<String, PresenceEntry>, // by user_id
    /// Every live connection's raw meta, by user id (one per tab/app):
    /// leaves remove by `phx_ref`, so closing one copy keeps the others.
    presence_metas: HashMap<String, Vec<serde_json::Value>>,
    game: Option<String>,
    game_enabled: bool,
    notifications_enabled: bool,
    focused: bool,
    /// Last keyboard/mouse input in our window (idle detection where the OS
    /// can't tell about the whole computer; see `idle`).
    last_input: std::time::Instant,
    status: String,
    /// Lives I chose to watch in the call (web `watchedLives`): by user id.
    /// Only these lives' picture and sound are received.
    watched_lives: std::collections::HashSet<String>,
    /// Cast of a live to a TV: whether the server offers it, the TVs found,
    /// and what is being cast (`crate::cast`).
    cast: crate::cast::CastState,
    /// Lives' still pictures by user id: when asked (also while in
    /// flight) and the JPEG, once there is one.
    live_thumbs: HashMap<String, (Instant, Option<Arc<Vec<u8>>>)>,
    /// WoW Armory answers by (user id, character key).
    armory: HashMap<(String, Option<String>), ArmoryState>,
    /// WoW Forever's status: when last asked, and the last answer (kept when a later ask fails).
    wow_status: (Option<Instant>, Option<Arc<WowForeverStatus>>),
    /// Game pictures (icons, Steam covers) by key: when asked, and the image.
    game_art: HashMap<String, (Instant, Option<Arc<Vec<u8>>>)>,
    /// The sound heard alone right now: its URL and when it ends.
    sound_preview: Option<(String, Instant)>,
    /// Who came into my call lately, oldest first, and who left it when.
    arrivals: Vec<Arrival>,
    departures: HashMap<String, Instant>,
    /// My app sounds as the account keeps them (`crate::cues`), the last copy kept on disk.
    app_sounds: crate::cues::SoundsView,
    /// The thread open beside its channel, with its summary.
    thread_panel: Option<crate::models::ThreadSummary>,
    /// A channel's threads, for the header's list (by parent channel id).
    threads: HashMap<String, Vec<crate::models::ThreadSummary>>,
    /// While a `Cmd::InThread` runs: the topic key its inner command targets.
    cmd_target: Option<String>,
    /// The chat the overlay shows, while it is open: its topic key.
    overlay_chat: Option<String>,
    /// Files waiting in the composer: (name, bytes, content type), in order.
    pending_uploads: Vec<(String, Vec<u8>, Option<String>)>,
    pending_reply: Option<String>,
    /// The thread panel's box: its own files and reply.
    thread_uploads: Vec<(String, Vec<u8>, Option<String>)>,
    thread_reply: Option<String>,
    reported_game: Option<String>,
    reported_character: Option<crate::games::wow::Character>,
    report_until: Option<Instant>,
    upcoming_heartbeat: Option<Instant>,
    loading_older: bool,
    voice_seats: HashMap<String, Vec<VoiceSeat>>, // channel_id -> seats
    voice_session: Option<VoiceSession>,
    voice_members: Vec<VoiceSeat>,
    voice_speaking: Vec<String>,
    voice_quality: crate::config::VoiceQuality,
    audio_config: crate::config::AudioConfig,
    live: crate::config::LiveSettings,
    e2ee_channels: std::collections::HashSet<String>,
    server_health: HashMap<String, ServerHealth>,
    /// E2EE status per user id for the live room (applied to the roster).
    voice_crypto: HashMap<String, SeatCrypto>,
    call_chat: Vec<CallChatItem>,
    friends: Vec<Friend>,
    /// Who I blocked: their messages are collapsed.
    blocks: Vec<crate::models::BlockedUser>,
    friend_requests: FriendRequests,
    profiles: HashMap<String, Profile>,
    invites: HashMap<String, Vec<Invite>>, // server_id -> invites
    bans: HashMap<String, Vec<crate::models::ServerBan>>, // server_id -> list of bans
    automod: HashMap<String, crate::models::AutoModSettings>, // server_id -> assisted moderation
    mod_flags: HashMap<(String, bool), Vec<crate::models::ModFlag>>, // (server_id, reviewed) -> queue
    sounds: HashMap<String, (Vec<crate::models::Sound>, usize)>, // server_id -> (sounds, limit)
    /// Custom emoji I can use (all my servers), and per server (settings).
    usable_emojis: Vec<crate::models::CustomEmoji>,
    gifs: GifState,
    /// Fresh signed links of private attachments (attachment_links).
    attachment_links: crate::attachment_links::Links,
    /// Files of encrypted messages, decrypted (or being), by the hash of their encrypted
    /// bytes. Only in memory: what this device decrypted never goes to disk unasked.
    encrypted_files: HashMap<[u8; 32], EncryptedFile>,
    /// The safety numbers of an encrypted conversation, with each other person, while its
    /// screen asked for them (`Cmd::LoadSafetyNumbers`).
    safety_numbers: HashMap<String, Vec<SafetyEntry>>,
    backup: BackupView,
    server_emojis: HashMap<String, (Vec<crate::models::CustomEmoji>, usize)>,
    usable_stickers: Vec<crate::models::Sticker>,
    server_stickers: HashMap<String, (Vec<crate::models::Sticker>, usize)>,
    /// Soundboard sounds playing here now, by who played them (user id).
    sound_plays: HashMap<String, SoundPlay>,
    search: Option<SearchState>,
    polls: HashMap<String, Poll>,             // poll id -> poll
    channel_polls: HashMap<String, Vec<String>>, // channel id -> poll ids (newest first)
    muted: std::collections::HashSet<String>, // channel ids
    /// When a silence ends by itself (unix ms), by channel id.
    muted_until: HashMap<String, i64>,
    /// A channel's own notification level; the others follow their server's.
    levels: HashMap<String, String>,
    /// What I want to hear from whole servers, by server id (those changed).
    server_notifications: HashMap<String, crate::api::ServerNotifications>,
    focus: HashMap<String, FocusSummary>,     // channel id -> summary
    drawings: HashMap<String, Vec<Stroke>>,   // sharer identity -> strokes
    /// Who may draw on each live, as its sharer announced (absent: everyone).
    draw_policies: HashMap<String, crate::models::DrawPolicy>,
    /// How long pen strokes stay on each live (seconds; 0 = until erased).
    draw_fades: HashMap<String, u32>,
    /// Controle remoto in this call (`remote_control`).
    control: crate::remote_control::ControlState,
    /// Who may draw on my running live (the live's menu; the saved choice when it starts).
    my_live_policy: crate::models::DrawPolicy,
    /// How long pen strokes stay on my running live.
    my_live_fade: u32,
    admin: Option<AdminData>,
    /// Call-chat items that arrived while the chat panel was closed.
    call_chat_unread: u32,
}

#[derive(Debug, Clone)]
pub struct TypingEntry {
    pub user_id: String,
    pub name: String,
    pub until: Instant,
}

/// Typing entries expire after this long without a refresh.
const TYPING_TTL: Duration = Duration::from_secs(8);

impl Store {
    pub fn new(events: StdSender<CoreEvent>, game_enabled: bool, notifications_enabled: bool) -> Self {
        Self {
            e2ee: Default::default(),
            e2ee_ready: Default::default(),
            e2ee_known: Default::default(),
            ink: Default::default(),
            ink_waker: Default::default(),
            guest_of: Mutex::new(None),
            focus_probe: std::sync::OnceLock::new(),
            cues: Default::default(),
            player: Default::default(),
            camera_blur: Default::default(),
            inner: Mutex::new(Inner {
                base_url: None,
                token: None,
                me: None,
                conn: ConnState::Offline,
                servers: Vec::new(),
                server_details: HashMap::new(),
                channel_servers: HashMap::new(),
                dms: Vec::new(),
                federation_connections: Vec::new(),
                dm_calls: HashMap::new(),
                dm_call_ended: None,
                dm_camera_on_join: None,
                calendar: None,
                calendar_rejoining: Default::default(),
                inbox: Default::default(),
                selection: Selection::Home,
                active_channel: ChannelRef::default(),
                messages: HashMap::new(),
                has_more: HashMap::new(),
                older_hidden: HashMap::new(),
                plans: HashMap::new(),
                billing: HashMap::new(),
                unread: HashMap::new(),
                last_read: HashMap::new(),
                typing: HashMap::new(),
                presence: HashMap::new(),
                presence_metas: HashMap::new(),
                game: None,
                game_enabled,
                notifications_enabled,
                focused: true,
                last_input: std::time::Instant::now(),
                status: "online".into(),
                pending_uploads: Vec::new(),
                sound_preview: None,
                arrivals: Vec::new(),
                departures: HashMap::new(),
                app_sounds: crate::cues::load_cache(),
                thread_panel: None,
                threads: HashMap::new(),
                cmd_target: None,
                overlay_chat: None,
                rail: None,
                live_thumbs: HashMap::new(),
                armory: HashMap::new(),
                wow_status: (None, None),
                game_art: HashMap::new(),
                watched_lives: Default::default(),
                cast: Default::default(),
                pending_reply: None,
                thread_uploads: Vec::new(),
                thread_reply: None,
                reported_game: None,
                reported_character: None,
                report_until: None,
                upcoming_heartbeat: None,
                loading_older: false,
                voice_seats: HashMap::new(),
                voice_session: None,
                voice_members: Vec::new(),
                voice_speaking: Vec::new(),
                voice_quality: Default::default(),
                audio_config: Default::default(),
                live: Default::default(),
                e2ee_channels: Default::default(),
                server_health: HashMap::new(),
                voice_crypto: HashMap::new(),
                call_chat: Vec::new(),
                call_chat_unread: 0,
                friends: Vec::new(),
                blocks: Vec::new(),
                friend_requests: FriendRequests::default(),
                profiles: HashMap::new(),
                invites: HashMap::new(),
                bans: HashMap::new(),
                automod: HashMap::new(),
                mod_flags: HashMap::new(),
                sounds: HashMap::new(),
                usable_emojis: Vec::new(),
                gifs: GifState::default(),
                attachment_links: crate::attachment_links::Links::default(),
                encrypted_files: HashMap::new(),
                safety_numbers: HashMap::new(),
                backup: BackupView::default(),
                server_emojis: HashMap::new(),
                usable_stickers: Vec::new(),
                server_stickers: HashMap::new(),
                sound_plays: HashMap::new(),
                search: None,
                polls: HashMap::new(),
                channel_polls: HashMap::new(),
                muted: Default::default(),
                muted_until: HashMap::new(),
                levels: HashMap::new(),
                server_notifications: HashMap::new(),
                focus: HashMap::new(),
                drawings: HashMap::new(),
                draw_policies: HashMap::new(),
                draw_fades: HashMap::new(),
                control: Default::default(),
                my_live_policy: Default::default(),
                my_live_fade: 0,
                admin: None,
            }),
            audio_level: Default::default(),
            video: Default::default(),
            version: AtomicU64::new(0),
            events,
        }
    }

    fn notify_version(&self) {
        self.version.fetch_add(1, Ordering::SeqCst);
    }

    /// The chat's player changed (loading, playing, a video opening): redraw.
    pub fn media_changed(&self) {
        self.notify_version();
    }

    /// The drawings changed: wake whoever shows them.
    fn ink_changed(&self) {
        self.notify_version();
        *self.ink.0.lock() += 1;
        self.ink.1.notify_all();
        if let Some(wake) = self.ink_waker.get() {
            wake();
        }
    }

    /// Called whenever a drawing comes in or goes (the app's window: a repaint).
    pub fn set_ink_waker(&self, wake: impl Fn() + Send + Sync + 'static) {
        let _ = self.ink_waker.set(Box::new(wake));
    }

    /// Waits up to `timeout` for the drawings to change after `seen` (what this returned last
    /// time); returns where they are now.
    pub fn wait_ink(&self, seen: u64, timeout: Duration) -> u64 {
        let mut now = self.ink.0.lock();
        if *now == seen {
            self.ink.1.wait_for(&mut now, timeout);
        }
        *now
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::SeqCst)
    }

    pub fn emit(&self, event: CoreEvent) {
        let _ = self.events.send(event);
    }

    /// Emits an event and bumps the version.
    fn emit_changed(&self, event: CoreEvent) {
        self.emit(event.clone());
        self.notify_version();
    }

    // -- meta ---------------------------------------------------------------

    pub fn base_url(&self) -> Option<String> {
        self.inner.lock().base_url.clone()
    }

    /// Makes this the store of a guest session on `domain` (set before it signs in).
    pub fn set_guest_of(&self, domain: String) {
        *self.guest_of.lock() = Some(domain);
    }

    /// The instance this store is a guest on, or none for the home instance.
    pub fn guest_of(&self) -> Option<String> {
        self.guest_of.lock().clone()
    }

    pub fn set_base_url(&self, url: String) {
        self.inner.lock().base_url = Some(url);
        self.notify_version();
    }

    pub fn token(&self) -> Option<String> {
        self.inner.lock().token.clone()
    }

    pub fn set_token(&self, t: String) {
        self.inner.lock().token = Some(t);
        self.notify_version();
    }

    pub fn conn(&self) -> ConnState {
        self.inner.lock().conn.clone()
    }

    pub fn set_conn(&self, c: ConnState) {
        self.inner.lock().conn = c;
        self.emit_changed(CoreEvent::ConnectionChanged);
    }

    pub fn me(&self) -> Option<Me> {
        self.inner.lock().me.clone()
    }

    /// My status is "do not disturb": the one I picked this session, or
    /// what presence says (`me.status` from the API can be stale).
    pub fn do_not_disturb(&self) -> bool {
        let c = self.inner.lock();
        let live = c.me.as_ref().and_then(|m| c.presence.get(&m.id)).map(|p| p.status.as_str());
        c.status == "dnd" || live == Some("dnd")
    }

    pub fn set_me(&self, me: Me) {
        self.inner.lock().me = Some(me);
        self.notify_version();
    }

    pub fn clear_all(&self) {
        let mut c = self.inner.lock();
        *c = Inner {
            base_url: c.base_url.clone(),
            token: None,
            me: None,
            conn: ConnState::Offline,
            servers: vec![],
            server_details: HashMap::new(),
            channel_servers: HashMap::new(),
            dms: vec![],
            federation_connections: vec![],
            dm_calls: HashMap::new(),
            dm_call_ended: None,
            dm_camera_on_join: None,
            calendar: None,
            calendar_rejoining: Default::default(),
            inbox: Default::default(),
            selection: Selection::Home,
            active_channel: ChannelRef::default(),
            messages: HashMap::new(),
            has_more: HashMap::new(),
            older_hidden: HashMap::new(),
            plans: HashMap::new(),
            billing: HashMap::new(),
            unread: HashMap::new(),
            last_read: HashMap::new(),
            typing: HashMap::new(),
            presence: HashMap::new(),
            presence_metas: HashMap::new(),
            game: None,
            game_enabled: c.game_enabled,
            notifications_enabled: c.notifications_enabled,
            focused: c.focused,
            last_input: c.last_input,
            status: "online".into(),
            pending_uploads: Vec::new(),
            sound_preview: None,
            arrivals: Vec::new(),
            departures: HashMap::new(),
            app_sounds: crate::cues::load_cache(),
            thread_panel: None,
            threads: HashMap::new(),
            cmd_target: None,
            overlay_chat: None,
            rail: None,
            live_thumbs: HashMap::new(),
            armory: HashMap::new(),
            wow_status: (None, None),
            game_art: HashMap::new(),
            watched_lives: Default::default(),
            cast: Default::default(),
            pending_reply: None,
            thread_uploads: Vec::new(),
            thread_reply: None,
            reported_game: None,
            reported_character: None,
            report_until: None,
            upcoming_heartbeat: None,
            loading_older: false,
            voice_seats: HashMap::new(),
            voice_session: None,
            voice_members: Vec::new(),
            voice_speaking: Vec::new(),
            voice_quality: c.voice_quality,
            audio_config: c.audio_config.clone(),
            live: c.live,
            e2ee_channels: c.e2ee_channels.clone(),
            server_health: c.server_health.clone(),
            friends: Vec::new(),
            blocks: Vec::new(),
            friend_requests: FriendRequests::default(),
            profiles: HashMap::new(),
            invites: HashMap::new(),
            bans: HashMap::new(),
            automod: HashMap::new(),
            mod_flags: HashMap::new(),
            sounds: HashMap::new(),
            usable_emojis: Vec::new(),
            gifs: GifState::default(),
            attachment_links: crate::attachment_links::Links::default(),
            encrypted_files: HashMap::new(),
            safety_numbers: HashMap::new(),
            backup: BackupView::default(),
            server_emojis: HashMap::new(),
            usable_stickers: Vec::new(),
            server_stickers: HashMap::new(),
            sound_plays: HashMap::new(),
            search: None,
            polls: HashMap::new(),
            channel_polls: HashMap::new(),
            muted: Default::default(),
            muted_until: HashMap::new(),
            levels: HashMap::new(),
            server_notifications: HashMap::new(),
            focus: HashMap::new(),
            drawings: HashMap::new(),
            draw_policies: HashMap::new(),
            draw_fades: HashMap::new(),
            control: Default::default(),
            my_live_policy: Default::default(),
            my_live_fade: 0,
            admin: None,
            voice_crypto: HashMap::new(),
            call_chat: Vec::new(),
            call_chat_unread: 0,
        };
    }

    pub fn loading_older(&self) -> bool {
        self.inner.lock().loading_older
    }

    // -- user settings -------------------------------------------------------

    pub fn game_enabled(&self) -> bool {
        self.inner.lock().game_enabled
    }

    pub fn set_game_enabled(&self, v: bool) {
        self.inner.lock().game_enabled = v;
        self.emit_changed(CoreEvent::GameActivityChanged);
    }

    pub fn game(&self) -> Option<String> {
        self.inner.lock().game.clone()
    }

    pub fn set_game(&self, g: Option<String>) {
        self.inner.lock().game = g;
        self.notify_version();
    }

    pub fn upcoming_heartbeat(&self) -> Option<Instant> {
        self.inner.lock().upcoming_heartbeat
    }

    pub fn set_upcoming_heartbeat(&self, at: Instant) {
        self.inner.lock().upcoming_heartbeat = Some(at);
    }

    pub fn notifications_enabled(&self) -> bool {
        self.inner.lock().notifications_enabled
    }

    pub fn set_notifications_enabled(&self, v: bool) {
        self.inner.lock().notifications_enabled = v;
        self.notify_version();
    }

    /// Every unread count added up (the taskbar badge).
    pub fn unread_total(&self) -> u64 {
        self.inner.lock().unread.values().sum()
    }

    /// What the window's frames saw; true when that changed it (focus came
    /// back, or went).
    pub fn set_focused(&self, focused: bool) -> bool {
        let mut c = self.inner.lock();
        std::mem::replace(&mut c.focused, focused) != focused
    }

    /// Whether the person is looking at the window. The system is asked
    /// when the app gave a way to (`set_focus_probe`): the frames' answer
    /// goes stale while the window is in the tray or minimized, where it
    /// paints none.
    pub fn focused(&self) -> bool {
        if let Some(looking) = self.focus_probe.get().and_then(|probe| probe()) {
            return looking;
        }
        self.inner.lock().focused
    }

    /// How `focused` asks the system; `None` from it falls back to the frames.
    pub fn set_focus_probe(&self, probe: impl Fn() -> Option<bool> + Send + Sync + 'static) {
        let _ = self.focus_probe.set(Box::new(probe));
    }

    /// The window saw keyboard or mouse input now.
    pub fn note_input(&self) {
        self.inner.lock().last_input = std::time::Instant::now();
    }

    /// Time since the window's last input.
    pub fn since_input(&self) -> std::time::Duration {
        self.inner.lock().last_input.elapsed()
    }

    pub fn set_status(&self, status: String) {
        self.inner.lock().status = status;
        self.notify_version();
    }

    /// The status I chose (online, away, dnd, invisible), stored on the
    /// server. What others see can differ: "online" shows as "away" while
    /// every device of mine is idle (presence has that one).
    pub fn status_choice(&self) -> String {
        self.inner.lock().status.clone()
    }

    // -- selection ------------------------------------------------------------

    pub fn selection(&self) -> Selection {
        self.inner.lock().selection.clone()
    }

    pub fn active_channel(&self) -> ChannelRef {
        self.inner.lock().active_channel.clone()
    }

    pub fn set_selection(&self, sel: Selection, channel: ChannelRef) {
        let mut c = self.inner.lock();
        c.selection = sel;
        c.active_channel = channel;
        // clear typing badges for the newly selected channel
        drop(c);
        self.notify_version();
    }

    // -- servers ---------------------------------------------------------------

    pub fn servers(&self) -> Vec<ServerSummary> {
        self.inner.lock().servers.clone()
    }

    /// My server rail, merged with the servers I'm in now (new ones on top);
    /// until it loads, the servers as they came.
    pub fn rail(&self) -> Vec<crate::models::RailItem> {
        let inner = self.inner.lock();
        let ids: Vec<String> = inner.servers.iter().map(|s| s.id.clone()).collect();
        match &inner.rail {
            Some(items) => crate::rail::arrange(items, &ids),
            None => ids.into_iter().map(|server| crate::models::RailItem::Server { server }).collect(),
        }
    }

    /// The rail as saved (to put back when saving fails).
    pub fn rail_saved(&self) -> Option<Vec<crate::models::RailItem>> {
        self.inner.lock().rail.clone()
    }

    pub fn set_rail(&self, items: Option<Vec<crate::models::RailItem>>) {
        self.inner.lock().rail = items;
        self.emit_changed(CoreEvent::ServersLoaded);
    }

    pub fn set_servers(&self, servers: Vec<ServerSummary>) {
        self.inner.lock().servers = servers;
        self.emit_changed(CoreEvent::ServersLoaded);
    }

    /// The server (shared: cloning the `Arc` copies nothing; `(*d).clone()` for an owned copy).
    /// The server `channel_id` belongs to, among the servers loaded (none for a DM's call).
    pub fn server_of_channel(&self, channel_id: &str) -> Option<String> {
        let c = self.inner.lock();
        c.server_details.values().find(|d| d.channels.iter().any(|ch| ch.id == channel_id)).map(|d| d.id.clone())
    }

    pub fn server_detail(&self, id: &str) -> Option<Arc<ServerDetail>> {
        self.inner.lock().server_details.get(id).cloned()
    }

    pub fn upsert_server(&self, detail: ServerDetail) {
        self.inner.lock().server_details.insert(detail.id.clone(), Arc::new(detail));
        self.notify_version();
    }

    pub fn invalidate_server(&self, id: &str) {
        self.inner.lock().server_details.remove(id);
        self.notify_version();
    }

    // -- DMs --------------------------------------------------------------------

    /// The slot of this app's end-to-end encryption device.
    pub fn e2ee(&self) -> &crate::e2ee::glue::Slot {
        &self.e2ee
    }

    /// Whether this app has an end-to-end encryption device open.
    pub fn e2ee_ready(&self) -> bool {
        self.e2ee_ready.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn set_e2ee_ready(&self, ready: bool) {
        self.e2ee_ready.store(ready, std::sync::atomic::Ordering::Relaxed);
        self.notify_version();
    }

    pub fn dms(&self) -> Vec<Conversation> {
        self.inner.lock().dms.clone()
    }

    /// The other instances this person visits (`GET /api/federation/connections`).
    pub fn federation_connections(&self) -> Vec<crate::models::FederationConnection> {
        self.inner.lock().federation_connections.clone()
    }

    pub fn set_federation_connections(&self, list: Vec<crate::models::FederationConnection>) {
        self.inner.lock().federation_connections = list;
        self.notify_version();
    }

    /// The end-to-end encryption of a conversation this device knows is encrypted: what
    /// the server's list said at some point, or what the device's own store holds
    /// (`crate::e2ee::glue`). Turning encryption on is one way (docs/e2ee.md), so this is
    /// believed over a server that later lists the conversation as a plain one.
    pub fn known_encrypted(&self, conversation_id: &str) -> Option<ConversationE2ee> {
        self.e2ee_known.lock().get(conversation_id).cloned()
    }

    /// The device learned that conversations are encrypted. `true` for each one that is
    /// news (new, or a newer group), which is then worth writing down.
    pub fn learn_encrypted(&self, conversation_id: &str, e2ee: &ConversationE2ee) -> bool {
        let mut known = self.e2ee_known.lock();
        match known.get(conversation_id) {
            Some(current) if current.generation >= e2ee.generation => false,
            _ => {
                known.insert(conversation_id.to_string(), e2ee.clone());
                true
            }
        }
    }

    /// Signed out: the next account starts knowing nothing.
    pub fn forget_encrypted(&self) {
        self.e2ee_known.lock().clear();
    }

    /// A conversation as the server lists it, with its encryption as this device knows
    /// it: listed as encrypted, it is learned; listed as plain when the device knows it
    /// is encrypted, it stays encrypted here (and nothing is sent to it in plain text).
    fn hold_encrypted(&self, conv: &mut Conversation) {
        match &conv.e2ee {
            Some(e2ee) => {
                self.learn_encrypted(&conv.id, e2ee);
            }
            None => {
                if let Some(known) = self.known_encrypted(&conv.id) {
                    tracing::warn!("e2ee: the server lists {} as not encrypted; this device knows it is, and treats it so", conv.id);
                    conv.e2ee = Some(known);
                }
            }
        }
    }

    pub fn set_dms(&self, mut dms: Vec<Conversation>) {
        dms.iter_mut().for_each(|conv| self.hold_encrypted(conv));
        self.inner.lock().dms = dms;
        self.notify_version();
    }

    pub fn add_or_update_dm(&self, mut conv: Conversation) {
        self.hold_encrypted(&mut conv);
        let mut c = self.inner.lock();
        if let Some(pos) = c.dms.iter().position(|d| d.id == conv.id) {
            c.dms[pos] = conv;
        } else {
            c.dms.push(conv);
        }
        drop(c);
        self.notify_version();
    }

    pub fn touch_dm(&self, conversation_id: &str, last_message: Option<ConversationLastMessage>) {
        let mut c = self.inner.lock();
        if let Some(pos) = c.dms.iter().position(|d| d.id == conversation_id) {
            let mut conv = c.dms.remove(pos);
            if let Some(msg) = last_message {
                conv.last_message = Some(msg);
            }
            c.dms.insert(0, conv);
        }
        drop(c);
        self.notify_version();
    }

    /// Someone else wrote in a conversation, `at` (as the server says it) or now.
    pub fn note_dm_received(&self, conversation_id: &str, at: Option<&str>) {
        let mut c = self.inner.lock();
        if let Some(conv) = c.dms.iter_mut().find(|d| d.id == conversation_id) {
            conv.last_received_at = Some(at.map_or_else(|| chrono::Utc::now().naive_utc().format("%Y-%m-%dT%H:%M:%S").to_string(), str::to_string));
        }
        drop(c);
        self.notify_version();
    }

    /// The one-to-one conversations of the last people who sent me a message, newest first
    /// (web `lib/recentDms`). What I send doesn't move anyone.
    pub fn recent_senders(&self, limit: usize) -> Vec<Conversation> {
        let mut list: Vec<Conversation> = self.inner.lock().dms.iter().filter(|d| !d.is_group() && d.last_received_at.is_some()).cloned().collect();
        list.sort_by(|a, b| b.last_received_at.cmp(&a.last_received_at));
        list.truncate(limit);
        list
    }

    // -- messages ----------------------------------------------------------------

    pub fn has_more(&self, key: &str) -> bool {
        self.inner.lock().has_more.get(key).copied().unwrap_or(false)
    }

    /// The history of `key` ends where it does because of the server's plan: older messages
    /// are hidden, not gone (docs/hosting-plans.md).
    pub fn older_hidden(&self, key: &str) -> bool {
        self.inner.lock().older_hidden.get(key).copied().unwrap_or(false)
    }

    /// The server's hosting plan, once loaded (`Cmd::LoadPlan`); `None` where there are none.
    pub fn plan(&self, server_id: &str) -> Option<crate::plans::ServerPlan> {
        self.inner.lock().plans.get(server_id).cloned()
    }

    /// What is on sale for the server and who pays for its seats, once loaded
    /// (`Cmd::LoadBilling`); `None` where hosting is not charged.
    pub fn billing(&self, server_id: &str) -> Option<crate::billing::Billing> {
        self.inner.lock().billing.get(server_id).cloned()
    }

    pub fn set_billing(&self, server_id: &str, billing: Option<crate::billing::Billing>) {
        let mut c = self.inner.lock();
        match billing {
            Some(billing) => c.billing.insert(server_id.to_string(), billing),
            None => c.billing.remove(server_id),
        };
        drop(c);
        self.notify_version();
    }

    pub fn set_plan(&self, server_id: &str, plan: Option<crate::plans::ServerPlan>) {
        let mut c = self.inner.lock();
        match plan {
            Some(plan) => c.plans.insert(server_id.to_string(), plan),
            None => c.plans.remove(server_id),
        };
        drop(c);
        self.notify_version();
    }

    pub fn set_messages(&self, key: &str, msgs: Vec<Message>, end: impl Into<crate::plans::HistoryEnd>) {
        let end = end.into();
        let has_more = end.has_more;
        let mut c = self.inner.lock();
        let vec = Arc::make_mut(c.messages.entry(key.to_string()).or_default());
        // The history replaces the list, but what this device is still sending, or
        // failed to send, stays at the end (web `setMessages`): the server doesn't
        // know them, and a failed one vanished as soon as the chat was opened again.
        let ids: std::collections::HashSet<&str> = msgs.iter().map(|m| m.id.as_str()).collect();
        let kept: Vec<Message> = vec.drain(..).filter(|m| m.is_local() && !ids.contains(m.id.as_str())).collect();
        vec.extend(msgs);
        vec.extend(kept);
        c.has_more.insert(key.to_string(), has_more);
        c.older_hidden.insert(key.to_string(), end.older_hidden);
        c.loading_older = false;
        drop(c);
        self.notify_version();
    }

    /// Prepend a page of older messages fetched via REST; dedupe by id.
    pub fn prepend_messages(&self, key: &str, mut msgs: Vec<Message>, end: impl Into<crate::plans::HistoryEnd>) {
        let end = end.into();
        let has_more = end.has_more;
        let mut c = self.inner.lock();
        c.older_hidden.insert(key.to_string(), end.older_hidden);
        let vec = Arc::make_mut(c.messages.entry(key.to_string()).or_default());
        let existing: std::collections::HashSet<String> = vec.iter().map(|m| m.id.clone()).collect();
        msgs.retain(|m| !existing.contains(&m.id));
        let mut new_vec = msgs;
        // Keep chronology: combined sort stable by insertion order.
        new_vec.extend(vec.iter().cloned());
        *vec = new_vec;
        c.has_more.insert(key.to_string(), has_more);
        c.loading_older = false;
        drop(c);
        self.notify_version();
    }

    /// Set loading flag for older-page fetches.
    pub fn set_loading_older(&self, v: bool) {
        self.inner.lock().loading_older = v;
    }

    /// Insert a message (broadcast or REST response); dedupe/update by id.
    pub fn push_message(&self, key: &str, msg: Message) {
        let mut c = self.inner.lock();
        let vec = Arc::make_mut(c.messages.entry(key.to_string()).or_default());
        if let Some(existing) = vec.iter_mut().find(|m| m.id == msg.id) {
            *existing = msg;
        } else if let Some(mine) = (!msg.pending)
            .then(|| vec.iter_mut().find(|m| m.pending && m.author_id == msg.author_id && m.content == msg.content))
            .flatten()
        {
            // Our own message back from the server before the send's reply:
            // it takes the pending copy's place (web `addMessage`).
            *mine = msg;
        } else {
            vec.push(msg);
        }
        drop(c);
        self.notify_version();
    }

    /// The server took the pending message `temp_id`: `msg` replaces it,
    /// unless the socket already brought `msg` in (then the copy goes). Plays "sent".
    pub fn confirm_message(&self, key: &str, temp_id: &str, msg: Message) {
        self.cue(crate::cues::SoundEvent::Sent);
        let mut c = self.inner.lock();
        let vec = Arc::make_mut(c.messages.entry(key.to_string()).or_default());
        if vec.iter().any(|m| m.id == msg.id) {
            vec.retain(|m| m.id != temp_id);
        } else if let Some(temp) = vec.iter_mut().find(|m| m.id == temp_id) {
            *temp = msg;
        } else {
            vec.push(msg);
        }
        drop(c);
        self.notify_version();
    }

    /// The pending message `temp_id` didn't go: it stays, marked failed.
    pub fn fail_message(&self, key: &str, temp_id: &str) {
        let mut c = self.inner.lock();
        if let Some(m) = c.messages.get_mut(key).map(Arc::make_mut).and_then(|v| v.iter_mut().find(|m| m.id == temp_id)) {
            m.pending = false;
            m.failed = true;
        }
        drop(c);
        self.notify_version();
    }

    /// Drops a message from the list (a failed one the user discards).
    pub fn remove_message(&self, key: &str, msg_id: &str) {
        let mut c = self.inner.lock();
        if let Some(v) = c.messages.get_mut(key).map(Arc::make_mut) {
            v.retain(|m| m.id != msg_id);
        }
        drop(c);
        self.notify_version();
    }

    /// The link previews of a message arrived (or were removed).
    // -- threads ---------------------------------------------------

    /// The thread open in the panel, if any.
    pub fn thread_panel(&self) -> Option<crate::models::ThreadSummary> {
        self.inner.lock().thread_panel.clone()
    }

    /// Its messages' key (`channel:<thread id>`), if one is open.
    pub fn thread_key(&self) -> Option<String> {
        self.inner.lock().thread_panel.as_ref().map(|t| format!("channel:{}", t.id))
    }

    pub fn set_thread_panel(&self, thread: Option<crate::models::ThreadSummary>) {
        self.inner.lock().thread_panel = thread;
        self.notify_version();
    }

    /// A thread changed: the summary under its parent message, the channel's list and
    /// the open panel (which keeps its `following`).
    pub fn update_thread(&self, t: crate::models::ThreadSummary) {
        let mut c = self.inner.lock();
        let parent_key = format!("channel:{}", t.parent_channel_id);
        if let Some(m) = c.messages.get_mut(&parent_key).map(Arc::make_mut).and_then(|v| v.iter_mut().find(|m| m.id == t.parent_message_id)) {
            m.thread = Some(crate::models::ThreadSummary { following: None, ..t.clone() });
        }
        if let Some(list) = c.threads.get_mut(&t.parent_channel_id) {
            match list.iter_mut().find(|x| x.id == t.id) {
                Some(x) => *x = t.clone(),
                None => list.insert(0, t.clone()),
            }
        }
        if let Some(open) = c.thread_panel.as_mut().filter(|o| o.id == t.id) {
            let following = t.following.or(open.following);
            *open = crate::models::ThreadSummary { following, ..t };
        }
        drop(c);
        self.notify_version();
    }

    /// A thread was deleted: off its message, out of the list, and the panel closes.
    pub fn remove_thread(&self, thread_id: &str, parent_channel_id: Option<&str>, parent_message_id: &str) {
        let mut c = self.inner.lock();
        for msgs in c.messages.values_mut().map(Arc::make_mut) {
            if let Some(m) = msgs.iter_mut().find(|m| m.id == parent_message_id) {
                m.thread = None;
            }
        }
        if let Some(p) = parent_channel_id {
            if let Some(list) = c.threads.get_mut(p) {
                list.retain(|x| x.id != thread_id);
            }
        }
        if c.thread_panel.as_ref().is_some_and(|o| o.id == thread_id) {
            c.thread_panel = None;
        }
        drop(c);
        self.notify_version();
    }

    pub fn set_threads(&self, parent_channel_id: &str, list: Vec<crate::models::ThreadSummary>) {
        self.inner.lock().threads.insert(parent_channel_id.to_string(), list);
        self.notify_version();
    }

    /// A channel's threads, once loaded.
    pub fn threads(&self, parent_channel_id: &str) -> Option<Vec<crate::models::ThreadSummary>> {
        self.inner.lock().threads.get(parent_channel_id).cloned()
    }

    /// The key a message command targets: the thread of a `Cmd::InThread`, else the
    /// active chat.
    pub fn command_key(&self) -> String {
        let target = self.inner.lock().cmd_target.clone();
        target.unwrap_or_else(|| message_key(&self.active_channel()))
    }

    /// The chat the overlay shows, while it is open.
    pub fn overlay_chat(&self) -> Option<String> {
        self.inner.lock().overlay_chat.clone()
    }

    pub fn set_overlay_chat(&self, key: Option<String>) {
        self.inner.lock().overlay_chat = key;
        self.notify_version();
    }

    /// Someone came into my call. Back within [`Arrival::BACK`] of leaving it, they only lost
    /// the connection: not news.
    pub fn note_arrival(&self, user_id: &str, name: &str) {
        let now = Instant::now();
        let mut c = self.inner.lock();
        let back = c.departures.remove(user_id).is_some_and(|at| now.saturating_duration_since(at) < Arrival::BACK);
        if !back {
            c.arrivals.retain(|a| a.user_id != user_id);
            c.arrivals.push(Arrival { user_id: user_id.to_string(), name: name.to_string(), at: now });
            let over = c.arrivals.len().saturating_sub(Arrival::KEPT);
            c.arrivals.drain(..over);
        }
        drop(c);
        self.notify_version();
    }

    pub fn note_departure(&self, user_id: &str) {
        self.inner.lock().departures.insert(user_id.to_string(), Instant::now());
    }

    /// Who came into my call lately (see [`Arrival`]).
    pub fn arrivals(&self) -> Vec<Arrival> {
        self.inner.lock().arrivals.clone()
    }

    /// Whether `key` is a chat on screen somewhere in the app: the open one, the thread
    /// beside it or the overlay's.
    pub fn chat_on_screen(&self, key: &str) -> bool {
        message_key(&self.active_channel()) == key || self.thread_key().as_deref() == Some(key) || self.overlay_chat().as_deref() == Some(key)
    }

    pub fn set_cmd_target(&self, key: Option<String>) {
        self.inner.lock().cmd_target = key;
    }

    pub fn set_embeds(&self, key: &str, msg_id: &str, embeds: Vec<crate::models::LinkEmbed>) {
        let mut c = self.inner.lock();
        if let Some(m) = c.messages.get_mut(key).map(Arc::make_mut).and_then(|v| v.iter_mut().find(|m| m.id == msg_id)) {
            m.embeds = embeds;
        }
        drop(c);
        self.notify_version();
    }

    /// A new text, with its image links through the server (`images`; none for an encrypted one).
    pub fn edit_message(&self, key: &str, msg_id: &str, content: String, edited_at: Option<String>, images: std::collections::HashMap<String, String>) {
        let mut c = self.inner.lock();
        if let Some(vec) = c.messages.get_mut(key).map(Arc::make_mut) {
            if let Some(msg) = vec.iter_mut().find(|m| m.id == msg_id) {
                msg.content = content;
                msg.edited_at = edited_at;
                msg.images = images;
            }
        }
        drop(c);
        self.notify_version();
    }

    pub fn delete_message(&self, key: &str, msg_id: &str) {
        let mut c = self.inner.lock();
        if let Some(vec) = c.messages.get_mut(key).map(Arc::make_mut) {
            if let Some(msg) = vec.iter_mut().find(|m| m.id == msg_id) {
                msg.deleted = true;
                msg.content = String::new();
                msg.attachments.clear();
            }
        }
        drop(c);
        self.notify_version();
    }

    pub fn pin_message(&self, key: &str, msg_id: &str, pinned: bool) {
        let mut c = self.inner.lock();
        if let Some(vec) = c.messages.get_mut(key).map(Arc::make_mut) {
            if let Some(msg) = vec.iter_mut().find(|m| m.id == msg_id) {
                msg.pinned = pinned;
            }
        }
        drop(c);
        self.notify_version();
    }

    /// Apply a reaction update; `count` is the total the server reports.
    pub fn reaction(&self, key: &str, msg_id: &str, emoji: &str, user_id: &str, added: bool, count: u64) {
        let mut c = self.inner.lock();
        if let Some(vec) = c.messages.get_mut(key).map(Arc::make_mut) {
            if let Some(msg) = vec.iter_mut().find(|m| m.id == msg_id) {
                match msg.reactions.iter_mut().find(|r| r.emoji == emoji) {
                    Some(r) => {
                        r.count = count;
                        r.user_ids.retain(|u| u != user_id);
                        if added && !r.user_ids.iter().any(|u| u == user_id) {
                            r.user_ids.push(user_id.to_string());
                        }
                    }
                    None if added => {
                        msg.reactions.push(Reaction {
                            emoji: emoji.to_string(),
                            count,
                            user_ids: vec![user_id.to_string()],
                        });
                    }
                    None => {}
                }
                // Drop any empty reactions.
                msg.reactions.retain(|r| !(r.count == 0 && r.user_ids.is_empty()));
            }
        }
        drop(c);
        self.notify_version();
    }

    /// Unread badge bookkeeping from server-driven deltas.
    pub fn bump_unread(&self, key: &str) {
        let mut c = self.inner.lock();
        *c.unread.entry(key.to_string()).or_default() += 1;
        drop(c);
        self.notify_version();
    }

    /// Replaces every `channel:` badge with the server's authoritative counts
    /// (DM badges are socket-driven and left alone). Clears badges of channels
    /// read elsewhere in the meantime.
    pub fn replace_channel_unread(&self, counts: impl IntoIterator<Item = (String, u64)>) {
        let mut c = self.inner.lock();
        c.unread.retain(|k, _| !k.starts_with("channel:"));
        c.unread.extend(counts.into_iter().filter(|(_, n)| *n > 0));
        drop(c);
        self.notify_version();
    }

    pub fn set_unread(&self, key: &str, n: u64) {
        let mut c = self.inner.lock();
        if n == 0 {
            c.unread.remove(key);
        } else {
            c.unread.insert(key.to_string(), n);
        }
        drop(c);
        self.notify_version();
    }

    pub fn unread_for(&self, key: &str) -> u64 {
        self.inner.lock().unread.get(key).copied().unwrap_or(0)
    }

    /// Remembers which server a channel belongs to, for the rail's marks on
    /// servers not opened yet (web `registerChannel`).
    pub fn register_channel(&self, channel_id: &str, server_id: &str, voice: bool) {
        if channel_id.is_empty() || server_id.is_empty() {
            return;
        }
        let mut c = self.inner.lock();
        let entry = c.channel_servers.entry(channel_id.to_string()).or_insert_with(|| (server_id.to_string(), voice));
        entry.1 |= voice;
    }

    /// The server's channel ids we know of: its loaded details plus the
    /// channels registered for it. `voice_only` keeps the voice rooms.
    fn known_channels(c: &Inner, server_id: &str, voice_only: bool) -> std::collections::HashSet<String> {
        let mut ids: std::collections::HashSet<String> = c
            .channel_servers
            .iter()
            .filter(|(_, (s, voice))| s == server_id && (*voice || !voice_only))
            .map(|(id, _)| id.clone())
            .collect();
        if let Some(d) = c.server_details.get(server_id) {
            ids.extend(d.channels.iter().filter(|ch| !voice_only || ch.channel_type == "voice").map(|ch| ch.id.clone()));
        }
        ids
    }

    /// Unread messages over the server's channels (web `serverUnread`), also
    /// before its details are loaded.
    pub fn server_unread(&self, server_id: &str) -> u64 {
        let c = self.inner.lock();
        Self::known_channels(&c, server_id, false)
            .iter()
            .map(|id| c.unread.get(&format!("channel:{id}")).copied().unwrap_or(0))
            .sum()
    }

    /// The server's voice rooms we know of (details or server activity).
    pub fn server_voice_channels(&self, server_id: &str) -> Vec<String> {
        let c = self.inner.lock();
        Self::known_channels(&c, server_id, true).into_iter().collect()
    }

    /// Server-side last-read marker received with the channel join reply.
    pub fn set_last_read(&self, channel_key: &str, id: Option<String>) {
        self.inner.lock().last_read.insert(channel_key.to_string(), id);
        self.notify_version();
    }

    pub fn last_read(&self, channel_key: &str) -> Option<String> {
        self.inner.lock().last_read.get(channel_key).cloned().flatten()
    }

    // -- typing -------------------------------------------------------------------

    pub fn set_typing(&self, key: &str, user_id: &str, name: &str, typing: bool) {
        let mut c = self.inner.lock();
        let entries = c.typing.entry(key.to_string()).or_default();
        if !typing {
            entries.retain(|t| t.user_id != user_id);
        } else if !entries.iter().any(|t| t.user_id == user_id) {
            entries.push(TypingEntry {
                user_id: user_id.to_string(),
                name: name.to_string(),
                until: Instant::now() + TYPING_TTL,
            });
        } else if let Some(t) = entries.iter_mut().find(|t| t.user_id == user_id) {
            t.until = Instant::now() + TYPING_TTL;
        }
        drop(c);
        self.notify_version();
    }

    pub fn typing_names(&self, key: &str) -> Vec<String> {
        self.inner
            .lock()
            .typing
            .get(key)
            .map(|v| v.iter().map(|t| t.name.clone()).collect())
            .unwrap_or_default()
    }

    /// Someone is typing somewhere (their badge has to expire on time).
    pub fn any_typing(&self) -> bool {
        self.inner.lock().typing.values().any(|v| !v.is_empty())
    }

    /// Expire stale typing entries (call from heartbeats/frame updates).
    pub fn prune_typing(&self) {
        let mut changed = false;
        let now = Instant::now();
        {
            let mut c = self.inner.lock();
            for (_, entries) in c.typing.iter_mut() {
                let before = entries.len();
                entries.retain(|t| t.until > now);
                if entries.len() != before {
                    changed = true;
                }
            }
        }
        if changed {
            self.notify_version();
        }
    }

    // -- presence -------------------------------------------------------------------

    pub fn presence(&self) -> HashMap<String, PresenceEntry> {
        self.inner.lock().presence.clone()
    }

    pub fn presence_entry(&self, user_id: &str) -> Option<PresenceEntry> {
        self.inner.lock().presence.get(user_id).cloned()
    }

    /// Replace the whole presence map with a `presence_state` snapshot.
    pub fn set_presence_snapshot(&self, state: serde_json::Value) {
        let mut c = self.inner.lock();
        c.presence_metas = metas_by_user(&state);
        c.presence = c.presence_metas.iter().filter_map(|(id, metas)| Some((id.clone(), entry_from_metas(id, metas)?))).collect();
        drop(c);
        self.notify_version();
    }

    /// Apply a `presence_diff` like Phoenix's own `syncDiff`: joins add (or
    /// replace) metas, leaves drop the metas with their `phx_ref`. A user is
    /// gone only when no connection is left.
    pub fn apply_presence_diff(&self, diff: &serde_json::Value) {
        let joins = metas_by_user(diff.get("joins").unwrap_or(&serde_json::Value::Null));
        let leaves = metas_by_user(diff.get("leaves").unwrap_or(&serde_json::Value::Null));
        let mut c = self.inner.lock();
        let mut touched: Vec<String> = Vec::new();
        for (user, metas) in joins {
            let list = c.presence_metas.entry(user.clone()).or_default();
            for m in metas {
                let r = phx_ref(&m);
                list.retain(|old| r.is_none() || phx_ref(old) != r);
                list.push(m);
            }
            touched.push(user);
        }
        for (user, metas) in leaves {
            if let Some(list) = c.presence_metas.get_mut(&user) {
                let gone: Vec<_> = metas.iter().filter_map(phx_ref).collect();
                list.retain(|m| phx_ref(m).is_some_and(|r| !gone.contains(&r)));
            }
            touched.push(user);
        }
        for user in touched {
            match c.presence_metas.get(&user).and_then(|metas| entry_from_metas(&user, metas)) {
                Some(entry) => {
                    c.presence.insert(user, entry);
                }
                None => {
                    c.presence_metas.remove(&user);
                    c.presence.remove(&user);
                }
            }
        }
        drop(c);
        self.notify_version();
    }

    pub fn remove_presence(&self, ids: Vec<String>) {
        let mut c = self.inner.lock();
        for id in ids {
            c.presence.remove(&id);
        }
        drop(c);
        self.notify_version();
    }

    pub fn update_voice_state(&self, user_id: &str, voice_channel_id: Option<String>, muted: Option<bool>, deafened: Option<bool>, sharing: Option<bool>) {
        let mut c = self.inner.lock();
        if let Some(p) = c.presence.get_mut(user_id) {
            if voice_channel_id.is_some() {
                p.voice_channel_id = voice_channel_id;
            }
            if let Some(v) = muted {
                p.voice_muted = Some(v);
            }
            if let Some(v) = deafened {
                p.voice_deafened = Some(v);
            }
            if let Some(v) = sharing {
                p.voice_sharing = Some(v);
            }
        }
        drop(c);
        self.notify_version();
    }


    // -- live voice session (mirrors the LiveKit room state) -----------------

    pub fn voice_session(&self) -> Option<VoiceSession> {
        self.inner.lock().voice_session.clone()
    }

    /// Every change here emits `VoiceStateChanged` so the UI redraws.
    pub fn set_voice_session(&self, session: Option<VoiceSession>) {
        self.inner.lock().voice_session = session;
        self.emit_changed(CoreEvent::VoiceStateChanged);
    }

    pub fn voice_quality(&self) -> crate::config::VoiceQuality {
        self.inner.lock().voice_quality
    }

    pub fn set_voice_quality(&self, q: crate::config::VoiceQuality) {
        self.inner.lock().voice_quality = q;
        self.notify_version();
    }

    /// Plays a soundboard sound for me alone (any time, call or not), on the
    /// configured speaker; `url` is marked as playing until it ends.
    pub fn preview_clip(&self, url: &str, samples: Arc<Vec<i16>>, volume: f32) {
        let cfg = self.audio_config();
        let len = Duration::from_secs_f64(samples.len() as f64 / crate::audio::RATE as f64);
        let gain = volume * cfg.soundboard_volume.clamp(0.0, 1.0) * cfg.output_volume;
        self.cues.stop();
        self.cues.play_clip(samples, cfg.output_device.clone(), gain);
        self.inner.lock().sound_preview = Some((url.to_string(), Instant::now() + len));
        self.notify_version();
    }

    /// Stops the sound heard alone.
    pub fn stop_preview(&self) {
        self.cues.stop();
        self.inner.lock().sound_preview = None;
        self.notify_version();
    }

    /// Whether the sound at `url` is being heard alone now.
    pub fn previewing(&self, url: &str) -> bool {
        self.inner.lock().sound_preview.as_ref().is_some_and(|(u, end)| u == url && Instant::now() < *end)
    }

    /// Plays an event's sound on the configured speaker, as my settings have it
    /// (`crate::cues`): nothing with the sounds off on this computer, or the event off.
    /// Returns how long it plays.
    pub fn cue(&self, event: crate::cues::SoundEvent) -> Option<Duration> {
        let cfg = self.audio_config();
        if !cfg.ui_sounds {
            return None;
        }
        self.play_event(&cfg, event, false)
    }

    /// The alarm clock's sound, once, loud whatever the app's sounds say; how long it lasts.
    pub fn play_alarm(&self) -> Duration {
        let cfg = self.audio_config();
        let pack = self.app_sounds().settings.pack().to_string();
        let (id, _) = crate::cues::pack_sound(&pack, crate::cues::SoundEvent::Ring);
        let Some(samples) = crate::cues::builtin_samples(id) else { return Duration::from_secs(2) };
        let len = crate::cues::length(&samples);
        self.cues.play_clip(samples, cfg.output_device.clone(), 1.0);
        len
    }

    pub fn hush_alarm(&self) {
        self.cues.stop();
    }

    /// The settings' play key: an event as it plays now, even when it (or the sounds) is off.
    pub fn preview_event(&self, event: crate::cues::SoundEvent) {
        let cfg = self.audio_config();
        self.cues.stop();
        self.play_event(&cfg, event, true);
    }

    /// The sound picker's play key: a sound (`builtin:<id>` / `custom:<id>`) at an event's volume.
    pub fn preview_sound(&self, reference: &str, event: crate::cues::SoundEvent) {
        let cfg = self.audio_config();
        let view = self.app_sounds();
        let Some(source) = crate::cues::source_of(reference, &view.sounds) else { return };
        let volume = crate::cues::resolve(&view.settings, &view.sounds, event, true).map_or(1.0, |(_, v)| v);
        if let Some(samples) = crate::cues::samples_for(&source, &view.settings, event) {
            self.cues.stop();
            self.cues.play_clip(samples, cfg.output_device.clone(), cfg.output_volume * volume);
        }
    }

    fn play_event(&self, cfg: &crate::config::AudioConfig, event: crate::cues::SoundEvent, ignore_off: bool) -> Option<Duration> {
        let (settings, sounds) = {
            let inner = self.inner.lock();
            (inner.app_sounds.settings.clone(), inner.app_sounds.sounds.clone())
        };
        let (source, volume) = crate::cues::resolve(&settings, &sounds, event, ignore_off)?;
        let level = cfg.output_volume * volume;
        if level <= 0.0 {
            return None;
        }
        let samples = crate::cues::samples_for(&source, &settings, event)?;
        let len = crate::cues::length(&samples);
        self.cues.play_clip(samples, cfg.output_device.clone(), level);
        Some(len)
    }

    /// My app sounds (settings and own files), as last known.
    pub fn app_sounds(&self) -> crate::cues::SoundsView {
        self.inner.lock().app_sounds.clone()
    }

    /// My app sounds changed (loaded, saved, another device): kept, and on disk for the next start.
    pub fn set_app_sounds(&self, view: crate::cues::SoundsView) {
        crate::cues::save_cache(&view);
        self.inner.lock().app_sounds = view;
        self.notify_version();
    }

    pub fn audio_config(&self) -> crate::config::AudioConfig {
        self.inner.lock().audio_config.clone()
    }

    /// The keys to follow during a call (`crate::keys`).
    pub fn key_settings(&self) -> crate::keys::KeySettings {
        self.inner.lock().audio_config.key_settings()
    }

    pub fn set_audio_config(&self, cfg: crate::config::AudioConfig) {
        self.camera_blur.store(cfg.camera_blur, std::sync::atomic::Ordering::Relaxed);
        self.player.set_gain(cfg.media_gain());
        self.inner.lock().audio_config = cfg;
        self.notify_version();
    }

    pub fn live_settings(&self) -> crate::config::LiveSettings {
        self.inner.lock().live
    }

    pub fn set_live_settings(&self, s: crate::config::LiveSettings) {
        self.inner.lock().live = s;
        self.notify_version();
    }

    // -- start page: server reachability ------------------------------------

    pub fn server_health(&self, url: &str) -> ServerHealth {
        self.inner.lock().server_health.get(url).cloned().unwrap_or_default()
    }

    pub fn set_server_health(&self, url: &str, h: ServerHealth) {
        self.inner.lock().server_health.insert(url.to_string(), h);
        self.notify_version();
    }

    // -- E2EE channel flags (passphrases live in the OS keychain) ------------

    pub fn has_e2ee_key(&self, channel_id: &str) -> bool {
        self.inner.lock().e2ee_channels.contains(channel_id)
    }

    pub fn set_e2ee_channels(&self, ids: impl IntoIterator<Item = String>) {
        self.inner.lock().e2ee_channels = ids.into_iter().collect();
        self.notify_version();
    }

    pub fn set_e2ee_channel(&self, channel_id: &str, on: bool) {
        {
            let mut c = self.inner.lock();
            if on {
                c.e2ee_channels.insert(channel_id.to_string());
            } else {
                c.e2ee_channels.remove(channel_id);
            }
        }
        self.notify_version();
    }

    /// Records a member's E2EE status (works before their seat exists).
    pub fn set_voice_crypto(&self, user_id: &str, crypto: SeatCrypto) {
        {
            let mut c = self.inner.lock();
            c.voice_crypto.insert(user_id.to_string(), crypto);
            if let Some(seat) = c.voice_members.iter_mut().find(|s| s.user_id == user_id) {
                seat.crypto = crypto;
            }
        }
        self.emit_changed(CoreEvent::VoiceStateChanged);
    }

    // -- in-call chat --------------------------------------------------------

    pub fn call_chat(&self) -> Vec<CallChatItem> {
        self.inner.lock().call_chat.clone()
    }

    /// Appends an item; remote ones count as unread.
    pub fn push_call_chat(&self, item: CallChatItem) {
        {
            let mut c = self.inner.lock();
            if !item.mine {
                c.call_chat_unread += 1;
            }
            c.call_chat.push(item);
            // Bounded: an evening of chatter, not forever.
            let len = c.call_chat.len();
            if len > 500 {
                c.call_chat.drain(..len - 500);
            }
        }
        self.emit_changed(CoreEvent::VoiceStateChanged);
    }

    /// Updates a file transfer entry in place.
    pub fn update_call_file(&self, id: &str, progress: Option<f32>, state: Option<FileState>) {
        {
            let mut c = self.inner.lock();
            let Some(item) = c.call_chat.iter_mut().find(|i| i.id == id) else { return };
            if let CallChatBody::File { progress: p, state: st, .. } = &mut item.body {
                if let Some(v) = progress {
                    *p = v;
                }
                if let Some(v) = state {
                    *st = v;
                }
            }
        }
        self.emit_changed(CoreEvent::VoiceStateChanged);
    }

    pub fn clear_call_chat(&self) {
        let mut c = self.inner.lock();
        c.call_chat.clear();
        c.call_chat_unread = 0;
        drop(c);
        self.notify_version();
    }

    pub fn call_chat_unread(&self) -> u32 {
        self.inner.lock().call_chat_unread
    }

    pub fn mark_call_chat_read(&self) {
        self.inner.lock().call_chat_unread = 0;
    }

    /// Edits the live session in place (no-op when not in voice).
    pub fn update_voice_session(&self, f: impl FnOnce(&mut VoiceSession)) {
        {
            let mut c = self.inner.lock();
            let Some(s) = c.voice_session.as_mut() else { return };
            f(s);
        }
        self.emit_changed(CoreEvent::VoiceStateChanged);
    }

    /// Participants currently in our joined room (LiveKit-side view).
    pub fn voice_members(&self) -> Vec<VoiceSeat> {
        self.inner.lock().voice_members.clone()
    }

    pub fn set_voice_members(&self, mut members: Vec<VoiceSeat>) {
        let mut c = self.inner.lock();
        if members.is_empty() {
            c.voice_crypto.clear(); // left the room
        }
        for m in &mut members {
            if let Some(cr) = c.voice_crypto.get(&m.user_id) {
                m.crypto = *cr;
            }
        }
        // Whoever left takes their drawings along (and their live's).
        if !members.is_empty() {
            let here: std::collections::HashSet<&str> = members.iter().map(|m| m.user_id.as_str()).collect();
            let mut drawings = std::mem::take(&mut c.drawings);
            drawings.retain(|target, list| {
                list.retain(|s| s.author.is_empty() || here.contains(s.author.as_str()));
                here.contains(target.as_str())
            });
            c.drawings = drawings;
            c.draw_policies.retain(|target, _| here.contains(target.as_str()));
            c.draw_fades.retain(|target, _| here.contains(target.as_str()));
        }
        c.voice_members = members;
        drop(c);
        self.emit_changed(CoreEvent::VoiceStateChanged);
    }

    /// User ids of remote participants currently producing audio.
    pub fn voice_speaking(&self) -> Vec<String> {
        self.inner.lock().voice_speaking.clone()
    }

    pub fn set_voice_speaking(&self, speakers: Vec<String>) {
        self.inner.lock().voice_speaking = speakers;
        self.emit_changed(CoreEvent::VoiceStateChanged);
    }

    // -- voice channel seats -------------------------------------------------

    /// Since when `channel_id`'s voice room has had people: the earliest
    /// `voice_joined_at` among them (unix seconds), when anyone reports it.
    pub fn voice_room_since(&self, channel_id: &str) -> Option<i64> {
        let c = self.inner.lock();
        c.presence
            .values()
            .filter(|p| p.voice_channel_id.as_deref() == Some(channel_id))
            .filter_map(|p| p.voice_joined_at)
            .min()
    }

    /// Who is hanging out in `channel_id`'s voice channel.
    /// Channel-event seats merged with presence (`voice_channel_id`), which
    /// is what every client announces — so seats show up even while the
    /// channel's own topic isn't joined.
    pub fn voice_seats(&self, channel_id: &str) -> Vec<VoiceSeat> {
        let c = self.inner.lock();
        let mut seats = c.voice_seats.get(channel_id).cloned().unwrap_or_default();
        for p in c.presence.values() {
            if p.voice_channel_id.as_deref() != Some(channel_id) {
                continue;
            }
            let seat = VoiceSeat {
                user_id: p.user_id.clone(),
                display_name: p.display_name.clone(),
                muted: p.voice_muted.unwrap_or(false),
                deafened: p.voice_deafened.unwrap_or(false),
                video: p.voice_video.unwrap_or(false),
                screen_share: p.voice_sharing.unwrap_or(false),
                ..Default::default()
            };
            match seats.iter_mut().find(|s| s.user_id == seat.user_id) {
                // Presence is the fresher source for flags.
                Some(existing) => {
                    existing.muted = seat.muted;
                    existing.deafened = seat.deafened;
                    existing.screen_share = seat.screen_share;
                    // The call's own roster knows the camera first; presence tells everyone else.
                    existing.video |= seat.video;
                }
                None => seats.push(seat),
            }
        }
        seats.sort_by(|a, b| a.display_name.cmp(&b.display_name));
        seats
    }

    pub fn voice_seats_map(&self) -> HashMap<String, Vec<VoiceSeat>> {
        self.inner.lock().voice_seats.clone()
    }

    pub fn voice_seat_join(&self, channel_id: &str, seat: VoiceSeat) {
        let mut c = self.inner.lock();
        let seats = c.voice_seats.entry(channel_id.to_string()).or_default();
        if let Some(existing) = seats.iter_mut().find(|s| s.user_id == seat.user_id) {
            *existing = seat;
        } else {
            seats.push(seat);
        }
        drop(c);
        self.notify_version();
    }

    pub fn voice_seat_leave(&self, channel_id: &str, user_id: &str) {
        let mut c = self.inner.lock();
        if let Some(seats) = c.voice_seats.get_mut(channel_id) {
            seats.retain(|s| s.user_id != user_id);
            if seats.is_empty() {
                c.voice_seats.remove(channel_id);
            }
        }
        drop(c);
        self.notify_version();
    }

    // -- uploads -----------------------------------------------------------------------

    /// Name (and mime) of the staged attachment without cloning its bytes.
    /// `user_id`'s live picture: when it was asked for, and the JPEG.
    pub fn live_thumb(&self, user_id: &str) -> Option<(Instant, Option<Arc<Vec<u8>>>)> {
        self.inner.lock().live_thumbs.get(user_id).cloned()
    }

    /// A game picture (`key`): when it was asked for, and the image.
    pub fn game_art(&self, key: &str) -> Option<(Instant, Option<Arc<Vec<u8>>>)> {
        self.inner.lock().game_art.get(key).cloned()
    }

    /// Marks a game picture as asked for now (keeps the one there is).
    pub fn game_art_asked(&self, key: &str) {
        let mut c = self.inner.lock();
        let old = c.game_art.get(key).and_then(|(_, img)| img.clone());
        c.game_art.insert(key.to_string(), (Instant::now(), old));
    }

    /// The fetched game picture (`None`: there is none; the old one stays).
    pub fn set_game_art(&self, key: &str, image: Option<Vec<u8>>) {
        let mut c = self.inner.lock();
        if let (Some(entry), Some(image)) = (c.game_art.get_mut(key), image) {
            entry.1 = Some(Arc::new(image));
        }
        drop(c);
        self.notify_version();
    }

    /// Marks `user_id`'s picture as asked for now (keeps the old one).
    pub fn live_thumb_asked(&self, user_id: &str) {
        let mut c = self.inner.lock();
        let old = c.live_thumbs.get(user_id).and_then(|(_, img)| img.clone());
        c.live_thumbs.insert(user_id.to_string(), (Instant::now(), old));
    }

    /// The fetched picture (`None`: none yet; the old one stays).
    /// The Armory answer for (user id, character key), if asked for.
    pub fn armory(&self, key: &(String, Option<String>)) -> Option<ArmoryState> {
        self.inner.lock().armory.get(key).cloned()
    }

    pub fn set_armory(&self, key: (String, Option<String>), state: ArmoryState) {
        self.inner.lock().armory.insert(key, state);
        self.notify_version();
    }

    /// How often WoW Forever's status is asked again (web `WOW_STATUS_REFRESH_MS`).
    pub const WOW_STATUS_EVERY: Duration = Duration::from_secs(60);

    /// The last WoW Forever status there is.
    pub fn wow_status(&self) -> Option<Arc<WowForeverStatus>> {
        self.inner.lock().wow_status.1.clone()
    }

    /// True, and noted as asked, when it's time to ask again (never, or two minutes since).
    pub fn wow_status_due(&self) -> bool {
        let mut c = self.inner.lock();
        let due = c.wow_status.0.is_none_or(|at| at.elapsed() >= Self::WOW_STATUS_EVERY);
        if due {
            c.wow_status.0 = Some(Instant::now());
        }
        due
    }

    /// An answer (`None`: the ask failed; the last answer stays). True when the servers
    /// came back with it (`WowForeverStatus::came_back`).
    pub fn set_wow_status(&self, status: Option<WowForeverStatus>) -> bool {
        let Some(s) = status else { return false };
        let back = {
            let mut c = self.inner.lock();
            let back = WowForeverStatus::came_back(c.wow_status.1.as_deref().map(|b| b.status.as_str()), &s.status);
            c.wow_status.1 = Some(Arc::new(s));
            back
        };
        self.notify_version();
        back
    }

    pub fn set_live_thumb(&self, user_id: &str, jpeg: Option<Vec<u8>>) {
        let mut c = self.inner.lock();
        if let Some(entry) = c.live_thumbs.get_mut(user_id) {
            if let Some(jpeg) = jpeg {
                entry.1 = Some(Arc::new(jpeg));
            }
        }
        drop(c);
        self.notify_version();
    }

    /// Watch (or stop watching) `user_id`'s live.
    pub fn set_watching(&self, user_id: &str, on: bool) {
        let mut c = self.inner.lock();
        if on {
            c.watched_lives.insert(user_id.to_string());
        } else {
            c.watched_lives.remove(user_id);
        }
        drop(c);
        self.notify_version();
    }

    pub fn watching(&self, user_id: &str) -> bool {
        self.inner.lock().watched_lives.contains(user_id)
    }

    /// Nobody's live is watched (a new call starts like the web: none).
    pub fn clear_watching(&self) {
        self.inner.lock().watched_lives.clear();
        self.notify_version();
    }

    /// Cast as it stands (whether offered, the TVs found, what is cast).
    pub fn cast(&self) -> crate::cast::CastState {
        self.inner.lock().cast.clone()
    }

    /// The Cast application id from the server, `None` when Cast is off there.
    pub fn set_cast_app_id(&self, app_id: Option<String>) {
        self.inner.lock().cast.app_id = app_id;
        self.emit_changed(CoreEvent::VoiceStateChanged);
    }

    pub fn set_cast_devices(&self, devices: Vec<crate::cast::Device>) {
        self.inner.lock().cast.devices = devices;
        self.emit_changed(CoreEvent::VoiceStateChanged);
    }

    pub fn set_cast_link(&self, link: crate::cast::CastLink) {
        self.inner.lock().cast.link = link;
        self.emit_changed(CoreEvent::VoiceStateChanged);
    }

    /// Is a TV playing `user_id`'s live in this call? Then the app does not
    /// receive it (it would only spend the data twice; web `isCastingLive`).
    pub fn casting_live(&self, user_id: &str) -> bool {
        let c = self.inner.lock();
        matches!(&c.cast.link, crate::cast::CastLink::Casting { sharer_id, channel_id, .. }
            if sharer_id == user_id && c.voice_session.as_ref().is_some_and(|s| &s.channel_id == channel_id))
    }

    /// The box a command from the session goes to: the thread panel's while
    /// `Cmd::InThread` runs, else the open chat's.
    pub fn command_slot(&self) -> Slot {
        let c = self.inner.lock();
        let thread = c.thread_panel.as_ref().map(|t| format!("channel:{}", t.id));
        if c.cmd_target.is_some() && c.cmd_target == thread { Slot::Thread } else { Slot::Chat }
    }

    /// The composer's files: (name, size in bytes, content type).
    pub fn pending_uploads(&self, slot: Slot) -> Vec<(String, usize, Option<String>)> {
        let c = self.inner.lock();
        let list = match slot {
            Slot::Chat => &c.pending_uploads,
            Slot::Thread => &c.thread_uploads,
        };
        list.iter().map(|(n, b, t)| (n.clone(), b.len(), t.clone())).collect()
    }

    pub fn has_pending_uploads(&self, slot: Slot) -> bool {
        let c = self.inner.lock();
        match slot {
            Slot::Chat => !c.pending_uploads.is_empty(),
            Slot::Thread => !c.thread_uploads.is_empty(),
        }
    }

    /// The bytes of the composer's `index`th file (for its thumbnail).
    pub fn pending_upload_bytes(&self, slot: Slot, index: usize) -> Option<Vec<u8>> {
        let c = self.inner.lock();
        let list = match slot {
            Slot::Chat => &c.pending_uploads,
            Slot::Thread => &c.thread_uploads,
        };
        list.get(index).map(|(_, b, _)| b.clone())
    }

    pub fn add_pending_upload(&self, slot: Slot, file: (String, Vec<u8>, Option<String>)) {
        let mut c = self.inner.lock();
        match slot {
            Slot::Chat => c.pending_uploads.push(file),
            Slot::Thread => c.thread_uploads.push(file),
        }
        drop(c);
        self.notify_version();
    }

    pub fn remove_pending_upload(&self, slot: Slot, index: usize) {
        let mut c = self.inner.lock();
        let list = match slot {
            Slot::Chat => &mut c.pending_uploads,
            Slot::Thread => &mut c.thread_uploads,
        };
        if index < list.len() {
            list.remove(index);
        }
        drop(c);
        self.notify_version();
    }

    /// Marks the composer's `index`th file as a spoiler, or takes the mark off: its name
    /// says so (`spoiler_file`).
    pub fn toggle_pending_spoiler(&self, slot: Slot, index: usize) {
        let mut c = self.inner.lock();
        let list = match slot {
            Slot::Chat => &mut c.pending_uploads,
            Slot::Thread => &mut c.thread_uploads,
        };
        if let Some((name, _, _)) = list.get_mut(index) {
            *name = crate::spoiler_file::named(name, !crate::spoiler_file::is_spoiler(name));
        }
        drop(c);
        self.notify_version();
    }

    /// Takes every file for sending.
    pub fn take_pending_uploads(&self, slot: Slot) -> Vec<(String, Vec<u8>, Option<String>)> {
        let mut c = self.inner.lock();
        match slot {
            Slot::Chat => std::mem::take(&mut c.pending_uploads),
            Slot::Thread => std::mem::take(&mut c.thread_uploads),
        }
    }

    /// Every box's files go (signing in again).
    pub fn clear_pending_uploads(&self) {
        let mut c = self.inner.lock();
        c.pending_uploads.clear();
        c.thread_uploads.clear();
        drop(c);
        self.notify_version();
    }

    // -- pending reply (composer) ------------------------------------------

    /// Same as [`Self::take_pending_reply`] without removing (UI chip).
    pub fn pending_reply(&self, slot: Slot) -> Option<String> {
        let c = self.inner.lock();
        match slot {
            Slot::Chat => c.pending_reply.clone(),
            Slot::Thread => c.thread_reply.clone(),
        }
    }

    pub fn set_pending_reply(&self, slot: Slot, id: Option<String>) {
        let mut c = self.inner.lock();
        match slot {
            Slot::Chat => c.pending_reply = id,
            Slot::Thread => c.thread_reply = id,
        }
        drop(c);
        self.notify_version();
    }

    pub fn take_pending_reply(&self, slot: Slot) -> Option<String> {
        let mut c = self.inner.lock();
        match slot {
            Slot::Chat => c.pending_reply.take(),
            Slot::Thread => c.thread_reply.take(),
        }
    }

    /// The thread panel's box is emptied (its thread closed or changed).
    pub fn clear_thread_box(&self) {
        let mut c = self.inner.lock();
        c.thread_uploads.clear();
        c.thread_reply = None;
    }

    // -- messages ------------------------------------------------------------

    /// Snapshot of the message list for a topic key.
    pub fn messages(&self, key: &str) -> Arc<Vec<Message>> {
        self.inner.lock().messages.get(key).cloned().unwrap_or_default()
    }

    /// Oldest loaded message id for a topic key (cursor for LoadOlder).
    pub fn oldest_message_id(&self, key: &str) -> Option<String> {
        self.inner
            .lock()
            .messages
            .get(key)
            .and_then(|v| v.first().map(|m| m.id.clone()))
    }

    /// Display title for a server channel id ("#name").
    pub fn channel_title(&self, channel_id: &str) -> Option<String> {
        let c = self.inner.lock();
        // A call with a friend (`dm:<conversation>`): their name.
        if let Some(conversation_id) = crate::dm_call::conversation_of(channel_id) {
            let me = c.me.as_ref().map(|m| m.id.clone()).unwrap_or_default();
            return c.dms.iter().find(|d| d.id == conversation_id).map(|d| crate::group_dm::title(d, &me));
        }
        for detail in c.server_details.values() {
            for ch in &detail.channels {
                if ch.id == channel_id {
                    return Some(format!("#{}", ch.name));
                }
            }
        }
        None
    }

    /// Topic key for the currently open channel/DM, if any.
    pub fn active_topic_key(&self) -> Option<String> {
        let key = message_key(&self.inner.lock().active_channel);
        (!key.is_empty()).then_some(key)
    }
    // -- game activity bookkeeping -------------------------------------------

    pub fn last_reported_game(&self) -> Option<String> {
        self.inner.lock().reported_game.clone()
    }

    pub fn set_last_reported_game(&self, name: String) {
        self.inner.lock().reported_game = Some(name);
    }

    /// The WoW character sent with the last report.
    pub fn last_reported_character(&self) -> Option<crate::games::wow::Character> {
        self.inner.lock().reported_character.clone()
    }

    pub fn set_last_reported_character(&self, c: Option<crate::games::wow::Character>) {
        self.inner.lock().reported_character = c;
    }

    pub fn set_activity_report_until(&self, until: Instant) {
        self.inner.lock().report_until = Some(until);
    }

    pub fn clear_activity_report(&self) {
        let mut c = self.inner.lock();
        c.reported_game = None;
        c.reported_character = None;
        c.report_until = None;
    }

    pub fn activity_report_due(&self) -> bool {
        let c = self.inner.lock();
        c.report_until
            .map(|until| Instant::now() >= until)
            .unwrap_or(true)
    }

    // -- presence ---------------------------------------------------------------

    pub fn upsert_presence(&self, entry: PresenceEntry) {
        self.inner.lock().presence.insert(entry.user_id.clone(), entry);
        self.notify_version();
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Topic key for a channel/DM reference: `channel:<id>` / `dm:<id>`, or the
/// empty string when nothing is open (keys must be `&str`-friendly).
pub fn message_key(r: &ChannelRef) -> String {
    r.topic().unwrap_or_default()
}


/// Someone who came into my call.
#[derive(Debug, Clone, PartialEq)]
pub struct Arrival {
    pub user_id: String,
    pub name: String,
    pub at: Instant,
}

impl Arrival {
    /// Back this soon, someone only lost the connection.
    pub const BACK: std::time::Duration = std::time::Duration::from_secs(10);
    /// How many are kept: a burst pushes the oldest out.
    const KEPT: usize = 3;
}

/// Phoenix Presence json: `{ "user:<uuid>": { metas: [ {...}, ... ] }, ... }`
fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn parse_ms(rfc3339: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(rfc3339).ok().map(|t| t.timestamp_millis())
}

/// `{"user:<id>" | "<id>": {"metas": [...]}}` → raw metas by user id.
fn metas_by_user(state: &serde_json::Value) -> HashMap<String, Vec<serde_json::Value>> {
    let mut out = HashMap::new();
    let Some(obj) = state.as_object() else { return out };
    for (key, entry) in obj {
        let Some(metas) = entry.get("metas").and_then(|m| m.as_array()) else { continue };
        let user_id = metas
            .iter()
            .find_map(|m| m.get("user_id").and_then(|v| v.as_str()))
            .map(str::to_string)
            .unwrap_or_else(|| key.trim_start_matches("user:").to_string());
        out.insert(user_id, metas.clone());
    }
    out
}

fn phx_ref(meta: &serde_json::Value) -> Option<String> {
    meta.get("phx_ref").and_then(|v| v.as_str()).map(str::to_string)
}

/// The entry shown for a user with these connections: the one in a voice
/// room wins (like the web), else the first.
fn entry_from_metas(user_id: &str, metas: &[serde_json::Value]) -> Option<PresenceEntry> {
    let parsed: Vec<PresenceMeta> = metas.iter().filter_map(|m| serde_json::from_value(m.clone()).ok()).collect();
    let meta = parsed.iter().find(|m| m.voice_channel_id.is_some()).or(parsed.first())?.clone();
    Some(PresenceEntry {
        user_id: user_id.to_string(),
        display_name: meta.display_name.unwrap_or_else(|| user_id.to_string()),
        avatar_url: meta.avatar_url,
        status: meta.status.unwrap_or_else(|| "online".into()),
        voice_channel_id: meta.voice_channel_id,
        voice_muted: meta.voice_muted,
        voice_deafened: meta.voice_deafened,
        voice_sharing: meta.voice_sharing,
        voice_video: meta.voice_video,
        voice_joined_at: meta.voice_joined_at,
        online_at: meta.online_at,
        mobile: parsed.iter().any(|m| m.mobile == Some(true)),
        game: parsed.iter().find_map(|m| m.game.clone()),
    })
}

/// One server-wide search, as the header dropdown shows it.
#[derive(Debug, Clone, Default)]
pub struct SearchState {
    pub server_id: String,
    pub query: SearchQuery,
    pub results: Vec<SearchHit>,
    pub has_more: bool,
    pub loading: bool,
    pub error: Option<String>,
}

// -- friends, profiles, invites, search --------------------------------------------

impl Store {
    pub fn friends(&self) -> Vec<Friend> {
        self.inner.lock().friends.clone()
    }

    pub fn friend_requests(&self) -> FriendRequests {
        self.inner.lock().friend_requests.clone()
    }

    pub fn set_blocks(&self, blocks: Vec<crate::models::BlockedUser>) {
        self.inner.lock().blocks = blocks;
        self.notify_version();
    }

    pub fn blocks(&self) -> Vec<crate::models::BlockedUser> {
        self.inner.lock().blocks.clone()
    }

    /// Whether I blocked `user_id`.
    pub fn is_blocked(&self, user_id: &str) -> bool {
        self.inner.lock().blocks.iter().any(|b| b.user_id.eq_ignore_ascii_case(user_id))
    }

    pub fn set_friends(&self, friends: Vec<Friend>, requests: FriendRequests) {
        let mut c = self.inner.lock();
        c.friends = friends;
        c.friend_requests = requests;
        drop(c);
        self.notify_version();
    }

    pub fn is_friend(&self, user_id: &str) -> bool {
        self.inner.lock().friends.iter().any(|f| f.id == user_id)
    }

    pub fn profile(&self, user_id: &str) -> Option<Profile> {
        self.inner.lock().profiles.get(user_id).cloned()
    }

    pub fn set_profile(&self, p: Profile) {
        self.inner.lock().profiles.insert(p.id.clone(), p);
        self.notify_version();
    }

    // -- custom emoji ------------------------------------------------------------

    /// Every custom emoji I can use, servers by name.
    pub fn gifs(&self) -> GifState {
        self.inner.lock().gifs.clone()
    }

    /// The link to show for an attachment `url`: the freshest known for its file.
    pub fn attachment_link(&self, url: &str) -> String {
        self.inner.lock().attachment_links.best(url)
    }

    /// True the first time `url` is asked about (the caller sends the request).
    pub fn want_fresh_link(&self, url: &str) -> bool {
        self.inner.lock().attachment_links.ask(url)
    }

    /// Keeps fresh attachment links from the server and redraws.
    /// A file of an encrypted message, as far as it got (`None`: never asked for).
    pub fn encrypted_file(&self, sha256: &[u8; 32]) -> Option<EncryptedFile> {
        self.inner.lock().encrypted_files.get(sha256).cloned()
    }

    /// Whether to fetch a file of an encrypted message: true once, for whoever asks first
    /// (it is then marked as coming), and again after it failed.
    pub fn want_encrypted_file(&self, sha256: &[u8; 32]) -> bool {
        let mut inner = self.inner.lock();
        match inner.encrypted_files.get(sha256) {
            Some(EncryptedFile::Loading | EncryptedFile::Ready(_)) => false,
            _ => {
                inner.encrypted_files.insert(*sha256, EncryptedFile::Loading);
                true
            }
        }
    }

    /// The safety numbers of a conversation, once loaded.
    pub fn safety_numbers(&self, conversation_id: &str) -> Option<Vec<SafetyEntry>> {
        self.inner.lock().safety_numbers.get(conversation_id).cloned()
    }

    pub fn set_safety_numbers(&self, conversation_id: &str, entries: Vec<SafetyEntry>) {
        self.inner.lock().safety_numbers.insert(conversation_id.to_string(), entries);
        self.media_changed();
    }

    /// The backup of encrypted messages, as the screens show it.
    pub fn backup(&self) -> BackupView {
        let mut view = self.inner.lock().backup.clone();
        // The key is shown once, from `take_recovery_key`; never handed out twice.
        view.recovery_key = None;
        view
    }

    pub fn update_backup(&self, change: impl FnOnce(&mut BackupView)) {
        change(&mut self.inner.lock().backup);
        self.media_changed();
    }

    /// A recovery key just made, once.
    pub fn take_recovery_key(&self) -> Option<(String, bool)> {
        self.inner.lock().backup.recovery_key.take()
    }

    pub fn set_encrypted_file(&self, sha256: [u8; 32], file: EncryptedFile) {
        self.inner.lock().encrypted_files.insert(sha256, file);
        self.media_changed();
    }

    pub fn learn_attachment_links(&self, links: impl IntoIterator<Item = String>) {
        self.inner.lock().attachment_links.learn(links);
        self.notify_version();
    }

    pub fn update_gifs(&self, f: impl FnOnce(&mut GifState)) {
        f(&mut self.inner.lock().gifs);
        self.notify_version();
    }

    pub fn usable_emojis(&self) -> Vec<crate::models::CustomEmoji> {
        self.inner.lock().usable_emojis.clone()
    }

    pub fn set_usable_emojis(&self, list: Vec<crate::models::CustomEmoji>) {
        self.inner.lock().usable_emojis = list;
        self.notify_version();
    }

    /// A server's emoji and its limit; `None` until loaded.
    pub fn usable_stickers(&self) -> Vec<crate::models::Sticker> {
        self.inner.lock().usable_stickers.clone()
    }

    pub fn set_usable_stickers(&self, list: Vec<crate::models::Sticker>) {
        self.inner.lock().usable_stickers = list;
        self.notify_version();
    }

    pub fn server_stickers(&self, server_id: &str) -> Option<(Vec<crate::models::Sticker>, usize)> {
        self.inner.lock().server_stickers.get(server_id).cloned()
    }

    pub fn set_server_stickers(&self, server_id: &str, list: Vec<crate::models::Sticker>, limit: usize) {
        self.inner.lock().server_stickers.insert(server_id.to_string(), (list, limit));
        self.notify_version();
    }

    pub fn server_emojis(&self, server_id: &str) -> Option<(Vec<crate::models::CustomEmoji>, usize)> {
        self.inner.lock().server_emojis.get(server_id).cloned()
    }

    pub fn set_server_emojis(&self, server_id: &str, list: Vec<crate::models::CustomEmoji>, limit: usize) {
        self.inner.lock().server_emojis.insert(server_id.to_string(), (list, limit));
        self.notify_version();
    }

    // -- soundboard ------------------------------------------------------------

    /// The server's sounds and its limit; `None` until loaded.
    pub fn sounds(&self, server_id: &str) -> Option<(Vec<crate::models::Sound>, usize)> {
        self.inner.lock().sounds.get(server_id).cloned()
    }

    pub fn set_sounds(&self, server_id: &str, list: Vec<crate::models::Sound>, limit: usize) {
        self.inner.lock().sounds.insert(server_id.to_string(), (list, limit));
        self.notify_version();
    }

    /// `user_id` played `sound_id`, audible here for `len`. A newer sound by
    /// the same person replaces theirs.
    pub fn start_sound_play(&self, user_id: &str, sound_id: Option<String>, len: std::time::Duration) {
        let play = SoundPlay { sound_id, started: Instant::now(), len };
        self.inner.lock().sound_plays.insert(user_id.to_string(), play);
        self.notify_version();
    }

    /// The sounds playing here now: who plays, which sound, and since when (a new play
    /// by the same person has a new start). What the overlay's notices follow.
    pub fn sound_plays_now(&self) -> Vec<(String, Option<String>, Instant)> {
        self.inner.lock().sound_plays.iter().filter(|(_, p)| !p.finished()).map(|(user, p)| (user.clone(), p.sound_id.clone(), p.started)).collect()
    }

    /// Who is playing a sound right now (purple ring in the call).
    pub fn sound_playing_by(&self, user_id: &str) -> bool {
        self.inner.lock().sound_plays.get(user_id).is_some_and(|p| !p.finished())
    }

    /// Progress 0..1 of `sound_id` if it is playing here (pad progress bar).
    pub fn sound_progress(&self, sound_id: &str) -> Option<f32> {
        self.inner
            .lock()
            .sound_plays
            .values()
            .filter(|p| p.sound_id.as_deref() == Some(sound_id) && !p.finished())
            .map(|p| p.started.elapsed().as_secs_f32() / p.len.as_secs_f32().max(0.001))
            .reduce(f32::min)
    }

    /// Any sound still playing (the UI keeps repainting while so).
    pub fn any_sound_playing(&self) -> bool {
        self.inner.lock().sound_plays.values().any(|p| !p.finished())
    }

    /// Deafen / leaving the call: everything stopped.
    pub fn clear_sound_plays(&self) {
        self.inner.lock().sound_plays.clear();
        self.notify_version();
    }

    /// A server's assisted moderation; None until loaded.
    pub fn automod(&self, server_id: &str) -> Option<crate::models::AutoModSettings> {
        self.inner.lock().automod.get(server_id).cloned()
    }

    pub fn set_automod(&self, server_id: &str, settings: crate::models::AutoModSettings) {
        self.inner.lock().automod.insert(server_id.to_string(), settings);
        self.notify_version();
    }

    /// How many flags wait (the socket's `automod_flags`), when the settings are loaded.
    pub fn set_automod_open(&self, server_id: &str, open: u32) {
        if let Some(s) = self.inner.lock().automod.get_mut(server_id) {
            s.open = open;
        }
        self.notify_version();
    }

    /// The review queue (`reviewed`: the last decided ones); None until loaded.
    pub fn mod_flags(&self, server_id: &str, reviewed: bool) -> Option<Vec<crate::models::ModFlag>> {
        self.inner.lock().mod_flags.get(&(server_id.to_string(), reviewed)).cloned()
    }

    pub fn set_mod_flags(&self, server_id: &str, reviewed: bool, list: Vec<crate::models::ModFlag>) {
        self.inner.lock().mod_flags.insert((server_id.to_string(), reviewed), list);
        self.notify_version();
    }

    /// Which queues of this server are loaded (to refresh them).
    pub fn mod_flags_loaded(&self, server_id: &str) -> Vec<bool> {
        let inner = self.inner.lock();
        [false, true].into_iter().filter(|r| inner.mod_flags.contains_key(&(server_id.to_string(), *r))).collect()
    }

    /// A server's list of bans; None until loaded.
    pub fn bans(&self, server_id: &str) -> Option<Vec<crate::models::ServerBan>> {
        self.inner.lock().bans.get(server_id).cloned()
    }

    pub fn set_bans(&self, server_id: &str, list: Vec<crate::models::ServerBan>) {
        self.inner.lock().bans.insert(server_id.to_string(), list);
        self.notify_version();
    }

    pub fn invites(&self, server_id: &str) -> Vec<Invite> {
        self.inner.lock().invites.get(server_id).cloned().unwrap_or_default()
    }

    pub fn set_invites(&self, server_id: &str, list: Vec<Invite>) {
        self.inner.lock().invites.insert(server_id.to_string(), list);
        self.notify_version();
    }

    pub fn search(&self) -> Option<SearchState> {
        self.inner.lock().search.clone()
    }

    pub fn set_search(&self, s: Option<SearchState>) {
        self.inner.lock().search = s;
        self.notify_version();
    }

    pub fn update_search(&self, f: impl FnOnce(&mut SearchState)) {
        if let Some(s) = self.inner.lock().search.as_mut() {
            f(s);
        }
        self.notify_version();
    }
}

// -- server settings -------------------------------------------------------------

impl Store {
    /// Replaces the roles of a loaded server (from the roles endpoint, which
    /// carries member counts).
    pub fn set_server_roles(&self, server_id: &str, roles: Vec<Role>) {
        if let Some(d) = self.inner.lock().server_details.get_mut(server_id).map(Arc::make_mut) {
            d.roles = roles;
        }
        self.notify_version();
    }

    /// Our permissions on a loaded server (0 if unknown; all of them for a
    /// platform admin).
    pub fn my_permissions(&self, server_id: &str) -> i64 {
        let c = self.inner.lock();
        match (&c.me, c.server_details.get(server_id)) {
            (_, Some(d)) if d.viewer_is_platform_admin => crate::models::permissions::ALL,
            (Some(me), Some(d)) => d.permissions_of(&me.id),
            _ => 0,
        }
    }
}

// -- polls, focus mode -------------------------------------------------------------

impl Store {
    pub fn poll(&self, poll_id: &str) -> Option<Poll> {
        self.inner.lock().polls.get(poll_id).cloned()
    }

    /// Newest first.
    pub fn channel_polls(&self, channel_id: &str) -> Vec<Poll> {
        let c = self.inner.lock();
        c.channel_polls
            .get(channel_id)
            .map(|ids| ids.iter().filter_map(|id| c.polls.get(id).cloned()).collect())
            .unwrap_or_default()
    }

    pub fn set_channel_polls(&self, channel_id: &str, polls: Vec<Poll>) {
        let mut c = self.inner.lock();
        let ids = polls.iter().map(|p| p.id.clone()).collect();
        for p in polls {
            c.polls.insert(p.id.clone(), p);
        }
        c.channel_polls.insert(channel_id.to_string(), ids);
        drop(c);
        self.notify_version();
    }

    pub fn upsert_poll(&self, poll: Poll) {
        let mut c = self.inner.lock();
        let ids = c.channel_polls.entry(poll.channel_id.clone()).or_default();
        if !ids.contains(&poll.id) {
            ids.insert(0, poll.id.clone());
        }
        c.polls.insert(poll.id.clone(), poll);
        drop(c);
        self.notify_version();
    }

    pub fn remove_poll(&self, poll_id: &str) {
        let mut c = self.inner.lock();
        c.polls.remove(poll_id);
        for ids in c.channel_polls.values_mut() {
            ids.retain(|id| id != poll_id);
        }
        drop(c);
        self.notify_version();
    }

    /// Silenced, and the silence (if timed) hasn't run out yet.
    pub fn is_muted(&self, channel_id: &str) -> bool {
        let c = self.inner.lock();
        c.muted.contains(channel_id) && c.muted_until.get(channel_id).is_none_or(|until| *until > now_ms())
    }

    /// When the channel's silence ends (unix ms), when it's timed.
    pub fn muted_until(&self, channel_id: &str) -> Option<i64> {
        self.inner.lock().muted_until.get(channel_id).copied()
    }

    /// "all", "mentions" or "none": the channel's own, or its server's.
    pub fn notification_level(&self, channel_id: &str) -> String {
        let own = self.inner.lock().levels.get(channel_id).cloned();
        own.unwrap_or_else(|| self.notifications_around(channel_id).level)
    }

    /// What I want to hear from a server. A silence that ran out is none.
    pub fn server_notifications(&self, server_id: &str) -> crate::api::ServerNotifications {
        let mut s = self.inner.lock().server_notifications.get(server_id).cloned().unwrap_or_default();
        if s.muted_until.as_deref().and_then(parse_ms).is_some_and(|until| until <= now_ms()) {
            s.muted = false;
            s.muted_until = None;
        }
        s
    }

    /// [`Self::server_notifications`] of the server a channel is in.
    pub fn notifications_around(&self, channel_id: &str) -> crate::api::ServerNotifications {
        let server = {
            let c = self.inner.lock();
            let known = c.channel_servers.get(channel_id).map(|(s, _)| s.clone());
            known.or_else(|| c.server_details.iter().find(|(_, d)| d.channels.iter().any(|ch| ch.id == channel_id)).map(|(id, _)| id.clone()))
        };
        server.map(|id| self.server_notifications(&id)).unwrap_or_default()
    }

    pub fn put_server_notifications(&self, settings: crate::api::ServerNotifications) {
        self.inner.lock().server_notifications.insert(settings.server_id.clone(), settings);
        self.notify_version();
    }

    /// "all" is only a choice of its own where the server's is another.
    pub fn set_notification_level(&self, channel_id: &str, level: &str) {
        let follows = level == "all" && self.notifications_around(channel_id).level == "all";
        let mut c = self.inner.lock();
        if follows {
            c.levels.remove(channel_id);
        } else {
            c.levels.insert(channel_id.to_string(), level.to_string());
        }
        drop(c);
        self.notify_version();
    }

    /// Replaces mutes (with deadlines, RFC 3339), levels and servers' settings from the server.
    pub fn set_focus_state(&self, muted: Vec<(String, Option<String>)>, levels: Vec<(String, String)>, servers: Vec<crate::api::ServerNotifications>) {
        let mut c = self.inner.lock();
        c.muted = muted.iter().map(|(id, _)| id.clone()).collect();
        c.muted_until = muted.into_iter().filter_map(|(id, until)| Some((id, parse_ms(until.as_deref()?)?))).collect();
        c.levels = levels.into_iter().collect();
        c.server_notifications = servers.into_iter().map(|s| (s.server_id.clone(), s)).collect();
        drop(c);
        self.notify_version();
    }


    /// `until`: when the silence ends (RFC 3339), if it's timed.
    pub fn set_channel_muted(&self, channel_id: &str, muted: bool, until: Option<&str>) {
        let mut c = self.inner.lock();
        c.muted_until.remove(channel_id);
        if muted {
            c.muted.insert(channel_id.to_string());
            if let Some(ms) = until.and_then(parse_ms) {
                c.muted_until.insert(channel_id.to_string(), ms);
            }
        } else {
            c.muted.remove(channel_id);
            c.focus.remove(channel_id);
        }
        drop(c);
        self.notify_version();
    }

    pub fn focus_summary(&self, channel_id: &str) -> Option<FocusSummary> {
        self.inner.lock().focus.get(channel_id).cloned()
    }

    pub fn set_focus_summary(&self, channel_id: &str, s: FocusSummary) {
        self.inner.lock().focus.insert(channel_id.to_string(), s);
        self.notify_version();
    }
}

// -- drawing over screen shares ----------------------------------------------------

pub fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Store {
    /// Strokes over `target`'s share; ink past its time (laser always, pen
    /// when the person sharing set a time) already dropped.
    pub fn drawings(&self, target: &str) -> Vec<Stroke> {
        let now = unix_ms();
        let c = self.inner.lock();
        let fade = c.draw_fades.get(target).copied().unwrap_or(0);
        c.drawings.get(target).map(|v| v.iter().filter(|s| s.shown_at(fade, now)).cloned().collect()).unwrap_or_default()
    }

    /// Reads or changes the controle remoto state (and redraws).
    pub fn control<R>(&self, f: impl FnOnce(&mut crate::remote_control::ControlState) -> R) -> R {
        let r = f(&mut self.inner.lock().control);
        self.notify_version();
        r
    }

    /// A look at the controle remoto state, without redrawing.
    pub fn control_view<R>(&self, f: impl FnOnce(&crate::remote_control::ControlState) -> R) -> R {
        f(&self.inner.lock().control)
    }

    pub fn add_stroke(&self, target: &str, stroke: Stroke) {
        let now = unix_ms();
        let mut c = self.inner.lock();
        // What the person sharing doesn't allow (an older app still sends it) never shows.
        if !c.draw_policies.get(target).copied().unwrap_or_default().allows(stroke.is_laser) {
            return;
        }
        let fade = c.draw_fades.get(target).copied().unwrap_or(0);
        let list = c.drawings.entry(target.to_string()).or_default();
        // It replaces what came of it while it was being drawn.
        list.retain(|s| s.shown_at(fade, now) && !(s.live && s.author == stroke.author && s.id == stroke.id));
        list.push(stroke);
        drop(c);
        self.ink_changed();
    }

    /// A piece of a stroke `part.author` is still drawing on `target`'s live: its points from
    /// index `from` on. It shows at once and grows; the finished stroke replaces it.
    pub fn add_live_stroke(&self, target: &str, mut part: Stroke, from: usize) {
        let now = unix_ms();
        let mut c = self.inner.lock();
        if !c.draw_policies.get(target).copied().unwrap_or_default().allows(part.is_laser) {
            return;
        }
        let fade = c.draw_fades.get(target).copied().unwrap_or(0);
        let list = c.drawings.entry(target.to_string()).or_default();
        list.retain(|s| s.shown_at(fade, now));
        match list.iter_mut().find(|s| s.author == part.author && s.id == part.id) {
            Some(s) if s.live => {
                s.points.truncate(from);
                s.points.append(&mut part.points);
                s.created_at = now;
            }
            // Finished already: a late piece changes nothing.
            Some(_) => return,
            None => {
                part.live = true;
                part.created_at = now;
                list.push(part);
            }
        }
        drop(c);
        self.ink_changed();
    }

    pub fn clear_drawings(&self, target: &str) {
        self.inner.lock().drawings.remove(target);
        self.ink_changed();
    }

    pub fn clear_all_drawings(&self) {
        let mut c = self.inner.lock();
        c.drawings.clear();
        c.draw_policies.clear();
        c.draw_fades.clear();
        drop(c);
        self.ink_changed();
    }

    /// Who may draw on `target`'s live (everyone until they say otherwise).
    pub fn draw_policy(&self, target: &str) -> crate::models::DrawPolicy {
        self.inner.lock().draw_policies.get(target).copied().unwrap_or_default()
    }

    /// How long pen strokes stay on `target`'s live (seconds; 0 = until erased).
    pub fn draw_fade(&self, target: &str) -> u32 {
        self.inner.lock().draw_fades.get(target).copied().unwrap_or(0)
    }

    /// `target` announced who may draw on their live and how long pen strokes
    /// stay: what it no longer allows goes (and, with a shorter time, what
    /// has been there longer, by itself).
    pub fn set_draw_policy(&self, target: &str, policy: crate::models::DrawPolicy, fade: u32) {
        let mut c = self.inner.lock();
        c.draw_policies.insert(target.to_string(), policy);
        c.draw_fades.insert(target.to_string(), fade);
        if let Some(list) = c.drawings.get_mut(target) {
            list.retain(|s| policy.allows(s.is_laser));
        }
        drop(c);
        self.ink_changed();
    }

    /// Who may draw on my running live.
    pub fn my_live_policy(&self) -> crate::models::DrawPolicy {
        self.inner.lock().my_live_policy
    }

    pub fn set_my_live_policy(&self, policy: crate::models::DrawPolicy) {
        self.inner.lock().my_live_policy = policy;
        self.ink_changed();
    }

    /// How long pen strokes stay on my running live (seconds; 0 = until erased).
    pub fn my_live_fade(&self) -> u32 {
        self.inner.lock().my_live_fade
    }

    pub fn set_my_live_fade(&self, fade: u32) {
        self.inner.lock().my_live_fade = fade;
        self.ink_changed();
    }

    /// `sender` took back some of their own strokes (`ids`) on `target`'s live.
    pub fn erase_strokes(&self, target: &str, sender: &str, ids: &[String]) {
        if let Some(list) = self.inner.lock().drawings.get_mut(target) {
            list.retain(|s| !(s.author == sender && ids.contains(&s.id)));
        }
        self.ink_changed();
    }

    /// A "clear" from `sender`: the person sharing empties their live; anyone
    /// else (an older app's trash key) takes only their own strokes.
    pub fn clear_from(&self, target: &str, sender: &str) {
        if sender == target {
            return self.clear_drawings(target);
        }
        if let Some(list) = self.inner.lock().drawings.get_mut(target) {
            list.retain(|s| s.author != sender);
        }
        self.ink_changed();
    }
}

#[cfg(test)]
mod drawing_tests {
    use super::*;
    use crate::models::{DrawPoint, Stroke};

    fn line(id: &str, author: &str) -> Stroke {
        Stroke {
            id: id.into(),
            points: vec![DrawPoint { x: 0.1, y: 0.1 }, DrawPoint { x: 0.9, y: 0.9 }],
            color: "#FF6B6E".into(),
            width: 3.0,
            is_laser: false,
            created_at: unix_ms(),
            author: author.into(),
            live: false,
        }
    }

    fn store() -> Store {
        let (tx, _rx) = std::sync::mpsc::channel();
        Store::new(tx, false, false)
    }

    #[test]
    fn the_system_answers_focus_when_it_can() {
        let s = store();
        // The frames' answer, and whether it changed.
        assert!(!s.set_focused(true));
        assert!(s.set_focused(false));
        assert!(!s.focused());
        // The system says the window is in front: it wins over a stale frame.
        let front = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(1));
        let probe = front.clone();
        s.set_focus_probe(move || match probe.load(std::sync::atomic::Ordering::Relaxed) {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        });
        assert!(s.focused());
        front.store(0, std::sync::atomic::Ordering::Relaxed);
        s.set_focused(true);
        assert!(!s.focused());
        // No answer from the system: the frames'.
        front.store(2, std::sync::atomic::Ordering::Relaxed);
        assert!(s.focused());
    }

    fn ids(s: &Store, target: &str) -> Vec<String> {
        s.drawings(target).into_iter().map(|s| s.id).collect()
    }

    #[test]
    fn a_stroke_shows_while_it_is_drawn_and_the_finished_one_takes_its_place() {
        let s = store();
        let piece = |points: &[(f32, f32)]| Stroke { points: points.iter().map(|&(x, y)| DrawPoint { x, y }).collect(), ..line("a", "ana") };
        s.add_live_stroke("carla", piece(&[(0.1, 0.1), (0.2, 0.2)]), 0);
        s.add_live_stroke("carla", piece(&[(0.3, 0.3)]), 2);
        let now = s.drawings("carla");
        assert_eq!((now.len(), now[0].points.len(), now[0].live), (1, 3, true));
        // The same piece again (sent twice) changes nothing.
        s.add_live_stroke("carla", piece(&[(0.3, 0.3)]), 2);
        assert_eq!(s.drawings("carla")[0].points.len(), 3);
        // The finished stroke replaces it, and a late piece doesn't bring it back.
        s.add_stroke("carla", piece(&[(0.1, 0.1), (0.2, 0.2), (0.3, 0.3), (0.4, 0.4)]));
        s.add_live_stroke("carla", piece(&[(0.5, 0.5)]), 4);
        let done = s.drawings("carla");
        assert_eq!((done.len(), done[0].points.len(), done[0].live), (1, 4, false));
        // The eraser and "whoever leaves" take a stroke being drawn too.
        s.add_live_stroke("carla", Stroke { id: "b".into(), ..piece(&[(0.1, 0.1)]) }, 0);
        s.erase_strokes("carla", "ana", &["b".into()]);
        assert_eq!(ids(&s, "carla"), vec!["a"]);
        // Nobody may draw: nothing shows, not even a piece.
        s.set_draw_policy("carla", crate::models::DrawPolicy::Off, 0);
        s.add_live_stroke("carla", Stroke { id: "c".into(), ..piece(&[(0.1, 0.1)]) }, 0);
        assert!(s.drawings("carla").is_empty());
    }

    #[test]
    fn a_stroke_whose_sender_went_quiet_goes() {
        let s = store();
        s.add_live_stroke("carla", line("a", "ana"), 0);
        let mut c = s.inner.lock();
        c.drawings.get_mut("carla").unwrap()[0].created_at = unix_ms() - crate::models::LIVE_STALE_MS;
        drop(c);
        assert!(s.drawings("carla").is_empty());
    }

    #[test]
    fn waiting_for_ink_wakes_when_it_changes() {
        let s = Arc::new(store());
        let seen = s.wait_ink(0, Duration::ZERO);
        let t = { let s = s.clone(); std::thread::spawn(move || s.wait_ink(seen, Duration::from_secs(5))) };
        std::thread::sleep(Duration::from_millis(50));
        let started = Instant::now();
        s.add_stroke("carla", line("a", "ana"));
        assert!(t.join().unwrap() > seen);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn people_erase_only_their_own_strokes() {
        let s = store();
        s.add_stroke("carla", line("a", "ana"));
        s.add_stroke("carla", line("b", "bruno"));
        s.erase_strokes("carla", "bruno", &["a".into(), "b".into()]);
        assert_eq!(ids(&s, "carla"), vec!["a"]);
    }

    #[test]
    fn a_clear_empties_the_live_only_from_whoever_shares_it() {
        let s = store();
        s.add_stroke("carla", line("a", "ana"));
        s.add_stroke("carla", line("b", "bruno"));
        s.clear_from("carla", "ana");
        assert_eq!(ids(&s, "carla"), vec!["b"]);
        s.clear_from("carla", "carla");
        assert!(ids(&s, "carla").is_empty());
    }

    #[test]
    fn whoever_leaves_takes_their_strokes() {
        let s = store();
        s.add_stroke("carla", line("a", "ana"));
        s.add_stroke("carla", line("b", "bruno"));
        let seat = |id: &str| VoiceSeat { user_id: id.into(), ..Default::default() };
        s.set_voice_members(vec![seat("carla"), seat("bruno")]);
        assert_eq!(ids(&s, "carla"), vec!["b"]);
        // The person sharing left: their live and what was on it go.
        s.set_voice_members(vec![seat("bruno")]);
        assert!(ids(&s, "carla").is_empty());
    }

    #[test]
    fn who_may_draw_filters_what_is_there_and_what_arrives() {
        use crate::models::DrawPolicy;
        let s = store();
        let laser = |id: &str| Stroke { is_laser: true, ..line(id, "ana") };
        s.add_stroke("carla", line("p", "ana"));
        s.add_stroke("carla", laser("l"));
        s.set_draw_policy("carla", DrawPolicy::Laser, 0);
        assert_eq!(ids(&s, "carla"), vec!["l"]);
        // An older app's pen stroke is dropped on arrival.
        s.add_stroke("carla", line("p2", "bruno"));
        assert_eq!(ids(&s, "carla"), vec!["l"]);
        s.set_draw_policy("carla", DrawPolicy::Off, 0);
        assert!(ids(&s, "carla").is_empty());
        assert_eq!(s.draw_policy("carla"), DrawPolicy::Off);
        assert_eq!(s.draw_policy("bruno"), DrawPolicy::All);
    }

    #[test]
    fn with_a_time_set_pen_strokes_go_after_it() {
        use crate::models::DrawPolicy;
        let s = store();
        let old = Stroke { created_at: unix_ms() - 20_000, ..line("old", "ana") };
        s.add_stroke("carla", old);
        s.add_stroke("carla", line("new", "ana"));
        // Until erased (an older app, or "Never"): both stay.
        assert_eq!(ids(&s, "carla"), vec!["old", "new"]);
        s.set_draw_policy("carla", DrawPolicy::All, 10);
        assert_eq!(ids(&s, "carla"), vec!["new"]);
        assert_eq!((s.draw_fade("carla"), s.draw_fade("bruno")), (10, 0));
    }
}

/// A soundboard sound playing here (see [`Store::start_sound_play`]).
#[derive(Debug, Clone)]
struct SoundPlay {
    sound_id: Option<String>,
    started: Instant,
    len: std::time::Duration,
}

impl SoundPlay {
    fn finished(&self) -> bool {
        self.started.elapsed() >= self.len
    }
}

/// Everything the admin panel shows.
#[derive(Debug, Clone, Default)]
pub struct AdminData {
    pub analytics: Analytics,
    /// The pages of the user list loaded so far, for `users_query`.
    pub users: Vec<AdminUser>,
    pub allowed_emails: Vec<String>,
    /// The search the user list answers, the cursor of its next page (None: all loaded),
    /// everyone matching it, and whether a page is on its way.
    pub users_query: String,
    pub users_next: Option<String>,
    pub users_total: u64,
    pub users_loading: bool,
}

impl Store {
    pub fn admin(&self) -> Option<AdminData> {
        self.inner.lock().admin.clone()
    }

    pub fn set_admin(&self, data: AdminData) {
        self.inner.lock().admin = Some(data);
        self.notify_version();
    }

    pub fn update_admin(&self, f: impl FnOnce(&mut AdminData)) {
        if let Some(a) = self.inner.lock().admin.as_mut() {
            f(a);
        }
        self.notify_version();
    }
}

#[cfg(test)]
mod presence_tests {
    use super::*;
    use serde_json::json;

    fn store() -> Store {
        let (tx, _rx) = std::sync::mpsc::channel();
        Store::new(tx, false, false)
    }

    fn meta(r: &str, voice: Option<&str>) -> serde_json::Value {
        json!({ "phx_ref": r, "user_id": "u1", "display_name": "Ana", "status": "away", "voice_channel_id": voice, "voice_joined_at": 100 })
    }

    #[test]
    fn a_camera_on_shows_in_the_rooms_list() {
        let s = store();
        let mut on = meta("app", Some("c1"));
        on["voice_video"] = json!(true);
        s.set_presence_snapshot(json!({ "u1": { "metas": [on] } }));
        assert!(s.voice_seats("c1")[0].video);
        // An app that doesn't send it (older): no camera.
        s.set_presence_snapshot(json!({ "u1": { "metas": [meta("app", Some("c1"))] } }));
        assert!(!s.voice_seats("c1")[0].video);
    }

    #[test]
    fn voice_connection_wins_and_one_leave_keeps_the_other() {
        let s = store();
        // Web tab (no voice) + desktop app in a room.
        s.set_presence_snapshot(json!({ "u1": { "metas": [meta("web", None), meta("app", Some("c1"))] } }));
        assert_eq!(s.presence_entry("u1").unwrap().voice_channel_id.as_deref(), Some("c1"));
        assert_eq!(s.presence_entry("u1").unwrap().status, "away");
        assert_eq!(s.voice_seats("c1").len(), 1);
        assert_eq!(s.voice_room_since("c1"), Some(100));

        // The web tab closes: still online, still in the room.
        s.apply_presence_diff(&json!({ "joins": {}, "leaves": { "u1": { "metas": [meta("web", None)] } } }));
        assert_eq!(s.presence_entry("u1").unwrap().voice_channel_id.as_deref(), Some("c1"));

        // The app leaves voice (Phoenix sends join new ref + leave old ref).
        s.apply_presence_diff(&json!({
            "joins": { "u1": { "metas": [meta("app2", None)] } },
            "leaves": { "u1": { "metas": [meta("app", Some("c1"))] } }
        }));
        assert!(s.presence_entry("u1").unwrap().voice_channel_id.is_none());
        assert!(s.voice_seats("c1").is_empty());

        // Last connection gone: offline.
        s.apply_presence_diff(&json!({ "joins": {}, "leaves": { "u1": { "metas": [meta("app2", None)] } } }));
        assert!(s.presence_entry("u1").is_none());
    }

    #[test]
    fn on_a_phone_while_any_connection_is_mobile() {
        let s = store();
        let mut phone = meta("phone", None);
        phone["mobile"] = json!(true);
        // Desktop app + phone: the web shows the phone (any meta is mobile).
        s.set_presence_snapshot(json!({ "u1": { "metas": [meta("app", None), phone.clone()] } }));
        assert!(s.presence_entry("u1").unwrap().mobile);
        // The phone disconnects: back to the square.
        s.apply_presence_diff(&json!({ "joins": {}, "leaves": { "u1": { "metas": [phone] } } }));
        assert!(!s.presence_entry("u1").unwrap().mobile);
    }
}

/// The GIF picker's data.
#[derive(Debug, Clone, Default)]
pub struct GifState {
    /// `None` until asked; `Some(None)`: the server has no search provider.
    pub provider: Option<Option<String>>,
    pub favorites: Vec<crate::models::Gif>,
    pub favorites_loaded: bool,
    /// The search (or "" for trending) the `browse` list belongs to.
    pub browse_query: String,
    pub browse: Vec<crate::models::Gif>,
    pub browse_next: Option<String>,
    pub browse_loading: bool,
    pub browse_error: Option<String>,
    /// (server id, query) the `server` list belongs to.
    pub server_key: (String, String),
    pub server: Vec<crate::models::Gif>,
    pub server_loading: bool,
}

#[cfg(test)]
mod server_marks_tests {
    use super::*;

    fn store() -> Store {
        let (tx, _rx) = std::sync::mpsc::channel();
        Store::new(tx, false, false)
    }

    #[test]
    fn unread_adds_up_for_servers_without_details() {
        let s = store();
        s.register_channel("c1", "s1", false);
        s.register_channel("c2", "s1", false);
        s.register_channel("c3", "s2", false);
        s.replace_channel_unread([("channel:c1".to_string(), 2), ("channel:c2".to_string(), 3), ("channel:c3".to_string(), 7)]);
        assert_eq!(s.server_unread("s1"), 5);
        assert_eq!(s.server_unread("s2"), 7);
        assert_eq!(s.server_unread("unknown"), 0);
        // A message bumping a registered channel counts at once.
        s.bump_unread("channel:c1");
        assert_eq!(s.server_unread("s1"), 6);
    }

    #[test]
    fn voice_rooms_come_from_the_activity() {
        let s = store();
        s.register_channel("v1", "s1", true);
        s.register_channel("t1", "s1", false);
        // Seen as text first, as voice later: it is a voice room.
        s.register_channel("t1", "s1", true);
        let mut rooms = s.server_voice_channels("s1");
        rooms.sort();
        assert_eq!(rooms, vec!["t1".to_string(), "v1".to_string()]);
        assert!(s.server_voice_channels("s2").is_empty());
    }
}

#[cfg(test)]
mod optimistic_tests {
    use super::*;

    fn store() -> Store {
        let (tx, _rx) = std::sync::mpsc::channel();
        Store::new(tx, false, false)
    }

    fn msg(id: &str, content: &str, pending: bool) -> Message {
        Message { id: id.into(), content: content.into(), author_id: "me".into(), pending, ..Default::default() }
    }

    #[test]
    fn the_reply_replaces_the_pending_copy() {
        let s = store();
        s.push_message("channel:c", msg("temp-1", "oi", true));
        s.confirm_message("channel:c", "temp-1", msg("real-1", "oi", false));
        let list = s.messages("channel:c");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "real-1");
        assert!(!list[0].pending);
    }

    #[test]
    fn the_socket_copy_arriving_first_is_not_doubled() {
        let s = store();
        s.push_message("channel:c", msg("temp-1", "oi", true));
        // new_message over the socket, before the POST's reply.
        s.push_message("channel:c", msg("real-1", "oi", false));
        s.confirm_message("channel:c", "temp-1", msg("real-1", "oi", false));
        let ids: Vec<String> = s.messages("channel:c").iter().map(|m| m.id.clone()).collect();
        assert_eq!(ids, vec!["real-1".to_string()]);
    }

    #[test]
    fn a_failed_send_stays_marked() {
        let s = store();
        s.push_message("dm:d", msg("temp-2", "tchau", true));
        s.fail_message("dm:d", "temp-2");
        let m = &s.messages("dm:d")[0];
        assert!(m.failed && !m.pending && m.is_local());
        s.remove_message("dm:d", "temp-2");
        assert!(s.messages("dm:d").is_empty());
    }

    #[test]
    fn a_failed_send_survives_the_history_loading_again() {
        let s = store();
        s.set_messages("channel:c", vec![msg("real-1", "oi", false)], false);
        s.push_message("channel:c", msg("temp-3", "não foi", true));
        s.fail_message("channel:c", "temp-3");
        s.push_message("channel:c", msg("temp-4", "indo", true));
        // Back to the chat: the history comes again, with a newer message.
        s.set_messages("channel:c", vec![msg("real-1", "oi", false), msg("real-2", "novo", false)], false);
        let ids: Vec<String> = s.messages("channel:c").iter().map(|m| m.id.clone()).collect();
        assert_eq!(ids, vec!["real-1", "real-2", "temp-3", "temp-4"]);
        assert!(s.messages("channel:c")[2].failed);
    }
}

#[cfg(test)]
mod platform_admin_tests {
    use super::*;

    #[test]
    fn the_last_people_who_wrote_to_me_newest_first() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let store = Store::new(tx, false, false);
        let dm = |id: &str, kind: &str, at: &str| serde_json::json!({"id": id, "kind": kind, "lastReceivedAt": if at.is_empty() { None } else { Some(at) }});
        let dms = serde_json::json!([
            dm("a", "direct", "2026-11-24T10:01:00"),
            dm("never", "direct", ""),
            dm("group", "group", "2026-11-24T10:09:00"),
            dm("b", "direct", "2026-11-24T10:03:00"),
            dm("c", "direct", "2026-11-24T10:02:00"),
        ]);
        store.set_dms(serde_json::from_value(dms).unwrap());
        let ids = |n| store.recent_senders(n).into_iter().map(|d| d.id).collect::<Vec<_>>();
        assert_eq!(ids(4), ["b", "c", "a"]);
        assert_eq!(ids(2), ["b", "c"]);
        store.note_dm_received("a", Some("2026-11-24T10:05:00"));
        assert_eq!(ids(2), ["a", "b"]);
    }

    #[test]
    fn a_channel_follows_its_server_unless_it_has_its_own_level() {
        use crate::api::ServerNotifications;
        let (tx, _rx) = std::sync::mpsc::channel();
        let store = Store::new(tx, false, false);
        store.register_channel("c1", "s1", false);
        assert_eq!(store.notification_level("c1"), "all");
        let settings = |json: &str| serde_json::from_str::<ServerNotifications>(json).unwrap();
        store.put_server_notifications(settings(r#"{"serverId": "s1", "muted": false, "mutedUntil": null, "level": "mentions", "suppressEveryone": true}"#));
        assert_eq!(store.notification_level("c1"), "mentions");
        assert!(store.notifications_around("c1").suppress_everyone && store.notifications_around("c1").mobile_push);
        assert!(!store.notifications_around("elsewhere").suppress_everyone);
        // Over the server's, "all" is a choice of its own.
        store.set_notification_level("c1", "all");
        assert_eq!(store.notification_level("c1"), "all");
        store.set_focus_state(vec![], vec![], vec![settings(r#"{"serverId": "s1", "muted": true, "mutedUntil": "2020-01-01T00:00:00Z"}"#)]);
        assert!(!store.server_notifications("s1").muted, "it ran out");
        store.put_server_notifications(settings(r#"{"serverId": "s1", "muted": true}"#));
        assert!(store.server_notifications("s1").muted);
    }

    #[test]
    fn who_comes_into_the_call_is_told_unless_they_only_lost_the_connection() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let store = Store::new(tx, false, false);
        let names = || store.arrivals().into_iter().map(|a| a.name).collect::<Vec<_>>();
        store.note_arrival("b", "Bruno");
        assert_eq!(names(), ["Bruno"]);
        // Gone and back at once.
        store.note_departure("c");
        store.note_arrival("c", "Carla");
        assert_eq!(names(), ["Bruno"]);
        for id in ["d", "e", "f", "f"] {
            store.note_arrival(id, id);
        }
        assert_eq!(names(), ["d", "e", "f"], "the newest few, one per person");
    }

    #[test]
    fn a_platform_admin_has_every_permission_without_being_a_member() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let s = Store::new(tx, false, false);
        // Not in the member list (inside hidden), no role: all the same.
        let detail: ServerDetail = serde_json::from_value(serde_json::json!({
            "id": "s1", "name": "A", "ownerId": "dona", "viewerIsPlatformAdmin": true,
            "roles": [{ "id": "everyone", "name": "@everyone", "permissions": 32, "position": 9, "isDefault": true }],
            "members": [{ "userId": "dona", "displayName": "Dona", "avatarUrl": null, "role": null, "roleIds": [] }]
        }))
        .unwrap();
        s.upsert_server(detail.clone());
        assert_eq!(s.my_permissions("s1"), crate::models::permissions::ALL);

        // Without the flag, someone outside the member list has nothing.
        s.upsert_server(ServerDetail { viewer_is_platform_admin: false, ..detail });
        assert_eq!(s.my_permissions("s1"), 0);
    }
}

// ---------------------------------------------------------------------------
// The calendar (`crate::calendar`)
// ---------------------------------------------------------------------------

impl Store {
    /// My calendar as the server lists it (on connect).
    /// My inbox, as the panel shows it.
    pub fn inbox(&self) -> crate::inbox::Inbox {
        self.inner.lock().inbox.clone()
    }

    /// How many inbox items are unread (the badge on the rail's key).
    pub fn inbox_unread(&self) -> u64 {
        self.inner.lock().inbox.unread
    }

    /// Changes the inbox (`crate::inbox::Inbox`'s rules) and redraws.
    pub fn update_inbox<R>(&self, f: impl FnOnce(&mut crate::inbox::Inbox) -> R) -> R {
        let r = f(&mut self.inner.lock().inbox);
        self.notify_version();
        r
    }

    pub fn set_calendar(&self, events: Vec<crate::calendar::CalendarEvent>) {
        self.inner.lock().calendar = Some(events.into_iter().map(|e| (e.id.clone(), e)).collect());
        self.notify_version();
    }

    /// An event came in or changed. True when it is new to my calendar (and not one I just put back).
    pub fn put_calendar_event(&self, event: crate::calendar::CalendarEvent) -> bool {
        let new = {
            let mut c = self.inner.lock();
            let rejoining = c.calendar_rejoining.remove(&event.id);
            let map = c.calendar.get_or_insert_with(HashMap::new);
            let new = !map.contains_key(&event.id) && !rejoining;
            map.insert(event.id.clone(), event);
            new
        };
        self.notify_version();
        new
    }

    pub fn remove_calendar_event(&self, id: &str) -> Option<crate::calendar::CalendarEvent> {
        let gone = self.inner.lock().calendar.as_mut().and_then(|m| m.remove(id));
        self.notify_version();
        gone
    }

    /// I am putting `id` back in my calendar myself: its return isn't news.
    pub fn calendar_rejoining(&self, id: &str) {
        self.inner.lock().calendar_rejoining.insert(id.to_string());
    }

    /// My events, soonest first (empty until loaded: see `calendar_loaded`).
    pub fn calendar_events(&self) -> Vec<crate::calendar::CalendarEvent> {
        let c = self.inner.lock();
        crate::calendar::sorted(c.calendar.as_ref().map(|m| m.values().cloned().collect::<Vec<_>>()).unwrap_or_default())
    }

    pub fn calendar_event(&self, id: &str) -> Option<crate::calendar::CalendarEvent> {
        self.inner.lock().calendar.as_ref().and_then(|m| m.get(id).cloned())
    }

    pub fn calendar_loaded(&self) -> bool {
        self.inner.lock().calendar.is_some()
    }
}

// ---------------------------------------------------------------------------
// Calls with friends (`crate::dm_call`)
// ---------------------------------------------------------------------------

impl Store {
    /// A call as the server just told it: kept while it rings or goes on, gone once it ended.
    pub fn put_dm_call(&self, call: crate::dm_call::DmCall) {
        {
            let mut c = self.inner.lock();
            if call.state == "ended" {
                c.dm_calls.remove(&call.conversation_id);
                c.dm_call_ended = Some(call);
            } else {
                c.dm_calls.insert(call.conversation_id.clone(), call);
            }
        }
        self.notify_version();
    }

    /// Every call I am part of, as the server lists them (after the socket came back).
    pub fn set_dm_calls(&self, calls: Vec<crate::dm_call::DmCall>) {
        self.inner.lock().dm_calls = calls.into_iter().filter(|c| c.state != "ended").map(|c| (c.conversation_id.clone(), c)).collect();
        self.notify_version();
    }

    pub fn dm_call(&self, conversation_id: &str) -> Option<crate::dm_call::DmCall> {
        self.inner.lock().dm_calls.get(conversation_id).cloned()
    }

    pub fn dm_calls(&self) -> Vec<crate::dm_call::DmCall> {
        self.inner.lock().dm_calls.values().cloned().collect()
    }

    /// The last call that ended (to say why when mine stops ringing).
    pub fn dm_call_ended(&self) -> Option<crate::dm_call::DmCall> {
        self.inner.lock().dm_call_ended.clone()
    }

    pub fn set_dm_camera_on_join(&self, conversation_id: Option<String>) {
        self.inner.lock().dm_camera_on_join = conversation_id;
    }

    /// Takes the "camera on" asked for this conversation's call, once.
    pub fn take_dm_camera_on_join(&self, conversation_id: &str) -> bool {
        let mut c = self.inner.lock();
        if c.dm_camera_on_join.as_deref() == Some(conversation_id) {
            c.dm_camera_on_join = None;
            true
        } else {
            false
        }
    }
}
