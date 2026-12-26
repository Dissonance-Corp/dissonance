//! GUI state: what eframe owns between frames and how core events enter it.

use dissonance_core::{Cmd, CoreEvent, ConnState, Store};
use dissonance_core::store::Slot;
use egui::Context;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

const TYPE_THROTTLE: Duration = Duration::from_secs(3);
/// One "too fast" notice per kind in this window.
const LIMIT_TOAST_QUIET: Duration = Duration::from_secs(2);
/// After a nudge, the same friend can't be nudged again for this long.
pub const NUDGE_COOLDOWN: Duration = Duration::from_secs(300);
const TOAST_LIFE: Duration = Duration::from_secs(4);

/// A DM message being reported: where it is, what it says and the reason typed so far.
pub struct ReportDraft {
    pub conversation_id: String,
    pub message_id: String,
    pub author: String,
    pub preview: String,
    pub reason: String,
    pub sending: bool,
    /// End-to-end encrypted: the app sends the text it read (docs/e2ee.md section 9).
    pub encrypted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Warning,
    Error,
}

pub struct Toast {
    pub kind: ToastKind,
    /// The title line (web `Toast.Title`).
    pub message: String,
    /// The optional second line in a fainter, smaller type (web `Toast.Description`).
    pub detail: Option<String>,
    /// When it came (it eases in) and when it goes (it fades out just before).
    pub born: Instant,
    pub until: Instant,
    /// A key on the toast (web `toast.withAction`): its label and what it does.
    pub action: Option<(String, ToastAction)>,
}

/// What a toast's key does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToastAction {
    /// Opens the calendar on an event.
    OpenCalendar(String),
    /// Puts an event I just declined back in my calendar ("Desfazer").
    Rejoin(String),
}

impl Toast {
    fn alive(t: &Toast) -> bool {
        t.until > Instant::now()
    }
}

/// Sections of the full-screen settings view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Account,
    Sessions,
    Blocked,
    Appearance,
    Voice,
    Sounds,
    Activity,
    Overlay,
    Language,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FriendsTab {
    Online,
    All,
    Pending,
    Add,
}

/// The "+" dialog on the rail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerDialog {
    Choose,
    /// `trial`: start with the trial of the paid plan (shown where the instance offers one).
    Create { name: String, busy: bool, error: Option<String>, trial: bool },
    Join { code: String, busy: bool, error: Option<String> },
}

/// Destructive actions that ask first.
/// A chat's message box while another chat is open: text, reply, files.
#[derive(Default)]
pub struct ParkedDraft {
    pub text: String,
    pub reply: Option<String>,
    pub files: Vec<(String, Vec<u8>, Option<String>)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirm {
    LeaveServer(String),
    DeleteServer(String),
    /// (server id, new owner's user id, their name)
    TransferServer(String, String, String),
    /// (server id, channel id, channel name)
    DeleteChannel(String, String, String),
    /// (user id, name, new platform role)
    AdminSetRole(String, String, &'static str),
    /// (user id, name, suspend or lift)
    AdminSuspend(String, String, bool),
    /// (user id, name)
    AdminRevoke(String, String),
    /// Federation: a new key for this instance.
    FederationRotateKey,
    /// Federation: (domain) trust the key it changed without a signature.
    FederationTrustKey(String),
    /// Federation: (domain) remove it.
    FederationRemovePeer(String),
    /// Settings › Sessions: sign out of the other (count) devices.
    SignOutOtherSessions(usize),
    /// Settings: sign out of this account, here.
    SignOut,
    /// (user id, name): block them.
    BlockUser(String, String),
    /// (conversation id): turn end-to-end encryption on in it. One way.
    EncryptConversation(String),
    /// (thread name): delete the open thread.
    DeleteThread(String),
    /// (user id, name): turn their two-factor sign-in off
    AdminResetTwoFactor(String, String),
    /// (invite id, code)
    RevokeAccountInvite(String, String),
    /// (server id, user id, name)
    KickMember(String, String, String),
    /// (server id, user id, name); the reason is `DissonanceApp::ban_reason`.
    BanMember(String, String, String),
    /// (server id, user id, name)
    Unban(String, String, String),
    /// (server id, role id, name)
    DeleteRole(String, String, String),
    /// (server id, subscription id, the date its seats last until): stop its renewal.
    CancelRenewal(String, String, String),
    /// Settings › Sessions: turn the backup of encrypted messages off (the server deletes it).
    DisableBackup,
}

/// Where the "NEW" messages divider sits in the open conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DividerPos {
    /// Everything loaded is new (the last read message is older than the page).
    Top,
    /// New messages start right after this message id.
    After(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminTab {
    Dashboard,
    /// Every server: search, enter hidden, open, leave.
    Servers,
    Users,
    Allowlist,
    Invites,
    /// What the admins did.
    Logs,
    /// Possible attacks: what the server refused, and blocking an address.
    Security,
    /// Reports of direct messages.
    Reports,
    /// Other instances this one talks to (docs/federation.md).
    Federation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerTab {
    Profile,
    /// Which channel greets newcomers (needs "manage channels").
    Welcome,
    Channels,
    Members,
    Roles,
    /// Custom emoji (needs "manage emoji").
    Emojis,
    /// Stickers (the same permission as emoji).
    Stickers,
    /// The soundboard's sounds (needs "manage sounds").
    Soundboard,
    Invites,
    /// The list of bans (needs "manage members").
    Bans,
    /// Assisted moderation: its settings (owner) and the review queue (moderators).
    AutoMod,
    /// The hosting plan, its limits and usage (only where the instance has plans).
    Plan,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoleTab {
    Display,
    Permissions,
    Members,
}

/// A role being edited (drafts; saved with the bar at the bottom).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleDraft {
    pub role_id: String,
    pub name: String,
    pub color: Option<String>,
    pub hoist: bool,
    pub permissions: i64,
    pub tab: RoleTab,
    pub member_add: String,
}

impl From<&dissonance_core::models::Role> for RoleDraft {
    fn from(r: &dissonance_core::models::Role) -> Self {
        Self {
            role_id: r.id.clone(),
            name: r.name.clone(),
            color: r.color.clone(),
            hoist: r.hoist,
            permissions: r.permissions,
            tab: if r.is_default { RoleTab::Permissions } else { RoleTab::Display },
            member_add: String::new(),
        }
    }
}

/// The full-screen server settings.
#[derive(Debug, Clone)]
pub struct ServerSettings {
    pub server_id: String,
    pub tab: ServerTab,
    /// Drafts seeded from the server detail once (`loaded`).
    pub loaded: bool,
    pub name: String,
    pub description: String,
    /// Cover gradient draft; `None` = the default cover.
    pub banner: Option<(String, String)>,
    pub saving: bool,
    pub role_editor: Option<RoleDraft>,
    pub role_filter: String,
    pub member_filter: String,
    /// Members list order: (by account age instead of server join, oldest first).
    pub member_sort: (bool, bool),
    pub member_page: usize,
    pub new_channel_name: String,
    pub new_channel_kind: String,
    pub new_channel_category: Option<String>,
    pub new_category_name: String,
    /// Role editor to open once the roles are loaded (screenshots).
    pub pending_role: Option<(String, Option<RoleTab>)>,
    /// Emoji tab: name drafts by emoji id (saved on Enter / leaving).
    pub emoji_names: HashMap<String, String>,
    /// Sticker tab: (name, emoji, description) drafts by sticker id.
    pub sticker_drafts: HashMap<String, (String, String, String)>,
    /// Soundboard tab: name drafts by sound id.
    pub sound_names: HashMap<String, String>,
    /// Soundboard tab: volume drafts (0..100) by sound id.
    pub sound_volumes: HashMap<String, f32>,
    /// Soundboard tab: the sound whose emoji picker is open.
    pub sound_emoji_open: Option<String>,
    /// Danger zone: the member search and the chosen new owner.
    pub transfer_filter: String,
    pub transfer_to: Option<String>,
    /// Opened by a member who can change nothing here: only the Plan section, which every
    /// member can read and support the server from (docs/hosting-plans.md).
    pub plan_only: bool,
}

/// Drawing tool over a screen share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawTool {
    Off,
    Pen,
    Laser,
    /// Takes back my own pen strokes it passes over.
    Eraser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollFilter {
    Open,
    Closed,
    All,
}

/// An option of a new poll: its text, and the moment it stands for when it is one (a date
/// poll: the most voted moment goes into calendars when the poll ends).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PollChoice {
    pub text: String,
    pub at: Option<chrono::NaiveDateTime>,
}

/// The "New poll" dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollDraft {
    pub scope: String,
    pub channel_id: String,
    /// Post a `[POLL:id]` message too (text channels / DMs).
    pub announce: bool,
    pub title: String,
    pub options: Vec<PollChoice>,
    pub allow_suggestions: bool,
    pub multiple_choice: bool,
    pub allow_comments: bool,
    pub expires_hours: Option<u64>,
    /// A date picked for the end (wins over `expires_hours`).
    pub expires_custom: Option<chrono::NaiveDateTime>,
    /// The end was chosen by hand: it no longer moves to close before the first date.
    pub expires_touched: bool,
    pub busy: bool,
    pub error: Option<String>,
    /// The title got its one-time focus on open.
    pub title_focused: bool,
}

impl PollDraft {
    pub fn new(scope: &str, channel_id: &str, announce: bool) -> Self {
        Self {
            scope: scope.into(),
            channel_id: channel_id.into(),
            announce,
            title: String::new(),
            options: crate::views::polls::weekend_options(),
            allow_suggestions: true,
            multiple_choice: false,
            allow_comments: true,
            expires_hours: Some(168),
            expires_custom: None,
            expires_touched: false,
            busy: false,
            error: None,
            title_focused: false,
        }
    }
}

/// Ctrl+K: jump to a server, DM or friend.
#[derive(Debug, Clone, Default)]
pub struct Switcher {
    pub query: String,
    pub selected: usize,
}

/// "Invite friends to <server>".
/// The inline "new channel" form under a sidebar section (web
/// `ChannelSection` `adding`).
pub struct ChannelDraft {
    pub server_id: String,
    /// "text", "voice" or "polls".
    pub kind: String,
    pub name: String,
    /// Sent, waiting for the server.
    pub busy: bool,
}

#[derive(Debug, Clone)]
pub struct InviteDialog {
    pub server_id: String,
    pub search: String,
    /// Friends we already DM'd the link to.
    pub sent: std::collections::HashSet<String>,
    pub busy: std::collections::HashSet<String>,
    pub copied_at: Option<Instant>,
    /// Asked the core for an invite; waiting for the list.
    pub minting: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthTab {
    SignIn,
    Register,
    /// "Forgot my password" (the web form's third mode).
    Forgot,
}

/// Least time between two "send me the link" requests for one address
/// (the web's `RESEND_LINK_SECONDS`).
pub const RESEND_LINK_SECONDS: u64 = 60;

/// The "new message" dialog (`views::dialogs::new_dm_dialog`): friends are
/// ticked; one opens the conversation with them, several create a group DM.
#[derive(Debug, Clone, Default)]
pub struct NewDm {
    pub search: String,
    /// The friends ticked, in the order they were.
    pub picked: Vec<String>,
    /// The new group's name (optional).
    pub name: String,
    /// "Add people" from this conversation: into it when it is a group; from a
    /// one-to-one conversation, a new group of the two of us and who is picked.
    pub add_to: Option<String>,
}

impl NewDm {
    pub fn adding_to(conversation_id: &str) -> Self {
        Self { add_to: Some(conversation_id.to_string()), ..Default::default() }
    }
}

pub struct DissonanceApp {
    pub store: Arc<Store>,
    pub cmd_tx: dissonance_core::CmdTx,
    pub evt_rx: std::sync::mpsc::Receiver<CoreEvent>,

    /// Signing-in target (editable in the login view).
    pub auth_url: String,
    /// Set while the browser handshake page is presumed open.
    pub awaiting_deep_link: bool,

    // composer
    pub draft: String,
    /// The chat `draft` belongs to ("channel:<id>" / "dm:<id>"); the others'
    /// unsent text, reply and files wait in `parked` (web `composerStore`).
    draft_key: String,
    parked: HashMap<String, ParkedDraft>,
    /// Whose drafts are loaded from the config, and what was last written there.
    drafts_owner: Option<String>,
    drafts_saved: HashMap<String, String>,
    drafts_saved_at: Instant,
    pub editing: Option<String>,
    last_typing_emit: Instant,
    typing_active: bool,

    // dialogs
    pub settings_open: bool,

    pub toasts: Vec<Toast>,
    /// When each kind of "too fast" notice was last shown: one per 2 s, even
    /// with Enter held down (web `lib/sendLimits.ts`).
    limit_toast_at: HashMap<String, Instant>,
    /// Volume someone had before "Mute for me", to give back on unmute.
    pub silenced_volumes: HashMap<String, f32>,
    /// Remote tiles' on-screen size this frame → simulcast layer requests.
    video_shown: HashMap<String, ShownTile>,
    /// When the connection left `Online` (the banner waits out blips).
    pub conn_down_since: Option<Instant>,

    // video
    /// "Share your screen" dialog (`views::share_picker`), while open.
    pub share_picker: Option<crate::views::share_picker::SharePicker>,
    pub settings_open_on_start: bool,
    // start page
    pub servers: Vec<String>,
    /// Browser sign-in in flight (loopback + PKCE).
    pub signing_in: bool,
    pub last_login_url: Option<String>,
    pub health_checked: HashMap<String, Instant>,
    logo_tex: Option<((bool, egui::Color32), egui::TextureHandle)>,
    // password sign-in / registration form
    pub auth_tab: AuthTab,
    /// The start page is painted in the built-in dark theme (the web landing's
    /// `data-fixed-dark`); set while that theme, and not the user's, is applied.
    start_pinned: bool,
    pub form_user: String,
    pub form_email: String,
    pub form_pass: String,
    pub form_confirm: String,
    pub form_display: String,
    pub form_invite: String,
    pub login_busy: bool,
    pub login_error: Option<String>,
    /// A failed sign-in with an e-mail may be an old Google account: the
    /// server mailed it a link (web `legacyHint`).
    pub legacy_hint: bool,
    /// "Forgot my password": the request went out.
    pub forgot_sent: bool,
    /// "Forgot my password": the address (lower case) and when it may be asked again.
    pub forgot_wait: Option<(String, Instant)>,
    /// Sign-in step two: the server's challenge and the code typed.
    pub login_challenge: Option<String>,
    /// That step is the code e-mailed for a new device (else: the authenticator app's).
    pub login_by_mail: bool,
    /// Two-factor step: the person has no phone and types a backup code instead.
    pub login_use_backup: bool,
    pub form_code: String,
    /// Settings › My Account › two-factor sign-in (`views::two_factor`).
    pub two_factor: crate::views::two_factor::TwoFactorUi,
    /// Settings › Sessions (`views::sessions`).
    pub sessions: crate::views::sessions::SessionsUi,
    /// Messages of blocked people opened with "Show" (by message id).
    pub revealed_blocked: std::collections::HashSet<String>,
    /// Threads: the name dialog.
    pub thread_naming: Option<crate::views::thread::ThreadNaming>,
    /// Which message box is being drawn: the chat's, or the thread panel's
    /// (`with_thread_box`). Its commands, files and reply go to that one.
    pub composer_slot: dissonance_core::store::Slot,
    /// The box that takes the keyboard when it is drawn next ("Reply").
    pub focus_composer: Option<dissonance_core::store::Slot>,
    /// The box whose GIF / sticker picker is open.
    pub gif_slot: dissonance_core::store::Slot,
    pub sticker_slot: dissonance_core::store::Slot,
    /// Where the thread panel was last drawn (files dropped there go to it).
    pub thread_panel_rect: Option<egui::Rect>,
    /// The thread list's "NEW" line, kept apart from the chat's (key, decided, where).
    pub thread_divider: (Option<String>, bool, Option<DividerPos>),
    pub field_errors: HashMap<String, String>,
    /// Open "report a problem" text (Settings → About).
    pub report_draft: Option<String>,
    /// Account invites listed in Admin → Invites.
    pub account_invites: Vec<dissonance_core::models::AccountInvite>,
    /// A standalone mic test is running (Settings → Voice, out of a call).
    pub mic_testing: bool,
    /// Soundboard panel: tab, search, my last play (cooldown), servers loaded.
    pub sound_tab: crate::views::soundboard::Tab,
    pub sound_query: String,
    pub sound_last_fire: Option<Instant>,
    pub sounds_requested: std::collections::HashSet<String>,
    /// Servers whose sound list failed to load (the panel offers a retry).
    pub sounds_failed: std::collections::HashSet<String>,
    /// Moderator view of a member, when open.
    pub mod_view: Option<crate::views::moderation::ModView>,
    /// The safety numbers screen of this encrypted conversation (`views::safety`).
    pub safety_view: Option<String>,
    /// The backup of encrypted messages: its card and dialogs (`views::backup`).
    pub backup: crate::views::backup::BackupUi,
    /// The "add a sound" dialog, when open.
    pub add_sound: Option<crate::views::soundboard::AddSound>,
    /// The sound whose key is being chosen, while that dialog is open.
    pub sound_key: Option<crate::views::soundboard::SoundKeyEdit>,
    /// Image attachment open in the full-window viewer.
    pub image_view: Option<crate::views::image_viewer::ImageView>,
    /// The composer's GIF picker (search, tab, caption stage).
    pub gif_picker: crate::views::gif_picker::GifPickerState,
    /// Every script's font is loaded (the language picker asked once).
    pub fonts_all_scripts: bool,
    /// Keeps a minimized window's size out of `window.ron` (`window_size`).
    pub window_guard: crate::window_size::WindowGuard,
    /// The composer's sticker picker.
    pub sticker_picker: crate::views::stickers::StickerPickerState,
    /// Set when running as `DISSONANCE_SCREENSHOT=…` (see `shot.rs`).
    pub shot: Option<crate::shot::Shot>,
    /// Themes (built-in + user files) and the user's appearance settings.
    pub theme_lib: crate::theme::ThemeLibrary,
    pub appearance: dissonance_core::config::AppearanceConfig,
    /// Open E2EE passphrase dialog: (channel id, channel name, draft).
    pub key_dialog: Option<(String, String, String)>,
    /// In-call chat composer and panel state.
    pub call_chat_draft: String,
    pub call_chat_open: bool,
    /// Audio devices for the settings pickers (inputs, outputs).
    pub audio_devices: Option<(Vec<dissonance_core::audio::AudioDevice>, Vec<dissonance_core::audio::AudioDevice>)>,
    /// Webcams offered in the camera menu (refetched per opening).
    pub cameras: Option<Vec<dissonance_core::media::CameraDevice>>,
    /// GPU textures per video tile, with the frame seq they hold.
    pub video_textures: HashMap<String, (u64, egui::TextureHandle)>,
    /// The key field of the settings waiting for a key (`views::keybind`).
    pub key_capture: Option<crate::views::keybind::Capture>,
    /// The frame of the video playing in the chat, with the seq it holds (`views::video_player`).
    pub chat_video: Option<(u64, egui::TextureHandle)>,
    /// The chat video shown over the whole window: its address and attachment.
    pub video_expanded: Option<(String, dissonance_core::models::Attachment)>,
    /// Tile shown large (click a tile to focus/unfocus).
    pub focused_tile: Option<String>,
    /// Floating live (`views::live`): where it was dragged to (None = the
    /// top-right corner), whose live was closed with X (until they stop
    /// sharing), and whether it's popped out into its own window.
    pub live_pos: Option<egui::Pos2>,
    pub live_dismissed: Option<String>,
    /// Video tiles shown in their own windows (`views::detached`).
    pub detached: Vec<String>,

    // layout
    pub settings_tab: SettingsTab,
    /// My account edits not saved yet (name, bio, banner, note, status).
    pub profile_draft: Option<crate::views::settings::ProfileDraft>,
    /// My account's save is out (the bar says "Saving…").
    pub profile_saving: bool,
    /// When My account last saved (the bar says "Saved" for a moment).
    pub profile_saved_at: Option<Instant>,
    /// Member list shown beside server channels (header toggle).
    pub members_open: bool,
    /// The server rail: open folders (this device), where a drag
    /// would land (last frame), and the folder being renamed (id, text).
    pub rail_open: std::collections::HashSet<String>,
    pub rail_target: Option<dissonance_core::rail::DropTarget>,
    /// Guest sessions on other instances, and which instance is active (crate::federation).
    pub federation: crate::federation::Federation,
    pub rail_rename: Option<(String, String)>,
    /// Windows of a video (`detached`): which fill instead of fit, until
    /// when their controls show, and which have the pointer on a control.
    pub detached_fill: std::collections::HashSet<String>,
    pub detached_awake: HashMap<String, Instant>,
    pub detached_on_controls: std::collections::HashSet<String>,
    /// The call stage (web `VoiceChannelPanel`): the others beside the
    /// big picture (off: exclusive), cover instead of contain, the stage
    /// over the whole window, the grid chosen over a spotlight (and how
    /// many lives there were, so a new one takes the stage back).
    pub stage_others: bool,
    pub stage_fill: bool,
    pub stage_fullscreen: bool,
    pub stage_grid: bool,
    pub stage_lives: usize,
    /// A live asked for (watch, or its picture in the channel list's card): it takes the
    /// stage as soon as its picture arrives, over the one already there (web
    /// `focusSharerId`).
    pub focus_live: Option<String>,
    /// The controls over the picture show until then (2.5 s after the
    /// pointer last moved), and while the pointer is on one of them.
    pub stage_awake_until: Option<Instant>,
    pub stage_on_controls: bool,
    /// My live's pictures: when the share went on, and the last sent.
    pub thumb_since: Option<Instant>,
    pub thumb_sent: Option<Instant>,
    /// Lives' pictures as textures, by user id: (the JPEG's address, texture).
    pub live_thumb_tex: HashMap<String, (usize, egui::TextureHandle)>,
    /// Game pictures (icons, Steam covers) as textures, by key: (the image's address, texture).
    pub game_art_tex: HashMap<String, (usize, egui::TextureHandle)>,
    /// The card over a live in the channel list (web `LiveHoverCard`).
    pub live_card: Option<crate::views::call::LiveCard>,
    /// The poll form's date-and-time picker, while open.
    pub poll_picker: Option<crate::views::polls::Picker>,
    /// The text of the message being edited in place (`editing`).
    pub edit_draft: String,
    /// The message waiting for the delete confirmation: (id, preview).
    pub delete_msg: Option<(String, String)>,
    /// Shift/Ctrl/Alt as last sent while controlling someone's computer (`views::remote`).
    pub control_mods: egui::Modifiers,
    /// A clip of the live being written, and the one ready in its window (`views::clip`).
    pub clip_job: Option<crate::views::clip::ClipJob>,
    pub clip_ready: Option<crate::views::clip::ClipReady>,
    /// The DM message being reported (web `ReportMessageModal`).
    pub report_msg: Option<ReportDraft>,
    /// The message list jumps to its end on the next frame.
    pub scroll_to_latest: bool,
    /// Composer autocomplete (`@`, `#`, `$`): the highlighted row, the
    /// query it belongs to, and a query closed with Esc (stays closed).
    pub ac_index: usize,
    pub ac_query: String,
    pub ac_closed: Option<String>,
    /// The pointer is over the suggestions: pressing on a row takes the focus from
    /// the composer, and they must stay open until the click lands.
    pub ac_pointer: bool,
    /// Thumbnails of the composer's images, by "name:size" (None: not an image).
    pub upload_thumbs: HashMap<String, Option<egui::TextureHandle>>,
    /// The joined call fills the content column instead of the chat.
    pub call_view: bool,
    /// Collapsed channel categories (by id).
    pub collapsed: std::collections::HashSet<String>,
    /// Channel list filter (the search box under the server header).
    pub channel_filter: String,
    /// Shared with the tray, the toasts and the event thread.
    pub hub: Arc<crate::hub::Hub>,
    /// The overlay over games (`game_overlay.rs`): its settings and its window's thread.
    pub game_overlay: Arc<crate::game_overlay::Host>,
    pub tray: Option<crate::tray::Tray>,
    pub updater: Arc<crate::updater::Updater>,
    /// The note under your name (saved in the config).
    pub custom_status: String,
    /// Its draft in the status menu, while open.
    pub custom_status_draft: Option<String>,
    /// Message under the pointer (last frame): shows its action toolbar.
    pub hovered_msg: Option<String>,
    /// The message list's measured rows and scroll anchor (`views::chat::message_list`).
    pub chat_list: crate::views::chat::ChatListState,
    /// Themes: mine, the gallery, the editor and a theme being tried (`views::themes`).
    pub themes: crate::views::themes::ThemesUi,
    /// The calendar: open or not, the month and day on show (`views::calendar`).
    pub calendar: crate::views::calendar::CalendarUi,
    /// The inbox's panel beside the rail (`views::inbox`).
    pub inbox: crate::views::inbox::InboxUi,
    /// Calls with friends: the ring's timing, my call waiting for an answer (`views::dm_call`).
    pub call_ui: crate::views::dm_call::CallUi,
    /// A `VoiceJoin` was sent and the core hasn't answered yet: keeps the
    /// call view open across the frames before the session exists.
    pub call_join_pending: bool,

    // friends page
    pub friends_tab: FriendsTab,
    pub friend_filter: String,
    pub add_friend_draft: String,
    pub add_friend_busy: bool,
    /// (ok, message) under the add-friend box.
    pub add_friend_status: Option<(bool, String)>,
    /// Nudge cooldown end per friend (5 min, like the web).
    pub nudge_cooldown: HashMap<String, Instant>,
    /// Users we sent a request to this session (button turns into "sent").
    pub friend_requests_sent: std::collections::HashSet<String>,

    // overlays
    pub profile_open: Option<String>,
    /// WoW Armory open over the profile: (user id, character key), and when
    /// its request went out (the loading screen's progress).
    pub armory_open: Option<(String, Option<String>)>,
    pub armory_since: std::time::Instant,
    pub profile_failed: std::collections::HashSet<String>,
    pub server_dialog: Option<ServerDialog>,
    pub invite_dialog: Option<InviteDialog>,
    pub channel_draft: Option<ChannelDraft>,
    pub switcher: Option<Switcher>,
    /// The "new message" friend picker (web `NewDmModal`): its search.
    pub new_dm: Option<NewDm>,
    /// A group DM's member panel shows (`views::group_dm::panel`).
    pub group_panel: bool,
    /// The group name being typed in that panel: the conversation and the text.
    pub group_name: Option<(String, String)>,
    /// The DM header's search: (conversation id, text). Filters the
    /// loaded messages, as the web's `DmPage`.
    pub dm_filter: (String, String),
    pub confirm: Option<Confirm>,
    /// WoW Forever's servers came back (`CoreEvent::WowServersBack`): its popup is open.
    pub wow_back: bool,
    /// The Plan page's buy form, and the checkout open in the browser (docs/hosting-plans.md).
    pub seats: crate::views::seats::SeatsForm,
    /// A profile file picked to import, waiting for a yes (`views::profile_file`).
    pub profile_import: Option<dissonance_core::profile::Profile>,
    /// The tour of the main parts (`views::tour`).
    pub tour: crate::views::tour::TourUi,
    /// The alarm clock's window (`views::alarms`).
    pub alarms: crate::views::alarms::AlarmsUi,
    /// What changed, after an update (`views::whats_new`).
    pub whats_new: crate::views::whats_new::WhatsNewUi,
    /// The message whose "Reactions" dialog is open (`views::chat::reactions_dialog`).
    pub reactions_of: Option<String>,
    /// The optional reason typed in the ban confirmation.
    pub ban_reason: String,
    /// "Time out" dialog (`views::timeout`), while open.
    pub timeout_draft: Option<crate::views::timeout::TimeoutDraft>,
    /// The photo just picked, being adjusted.
    pub avatar_crop: Option<crate::views::avatar_crop::AvatarCrop>,
    pub server_settings: Option<ServerSettings>,

    // admin panel
    pub admin_open: bool,
    pub admin_tab: AdminTab,
    /// The BI dashboard: its filters and controls (`views::admin_bi`).
    pub admin_bi: crate::views::admin_bi::BiState,
    pub admin_loaded_at: Option<Instant>,
    pub admin_loading: bool,
    pub admin_error: Option<String>,
    pub admin_filter: String,
    /// When the admin's user search last changed (it runs on the server once typing stops).
    pub admin_filter_at: Option<std::time::Instant>,
    pub admin_email_draft: String,
    /// Admin → Invites: who the next invite is for (optional note).
    pub admin_invite_note: String,
    /// Admin → Servers: the search box, the query last sent (and when it was
    /// typed: one request per pause) and its results.
    pub admin_server_query: String,
    pub admin_server_asked: Option<String>,
    pub admin_server_typed: Option<Instant>,
    pub admin_servers: Vec<dissonance_core::models::AdminServer>,
    /// Admin → Log: the entries, and whether a load is on its way.
    pub admin_logs: Vec<dissonance_core::models::AdminLogEntry>,
    pub admin_logs_asked: bool,
    /// The "Ataques" tab, and when it was last asked for (it asks again every 10 s).
    pub admin_security: Option<dissonance_core::models::SecurityOverview>,
    pub admin_security_at: Option<std::time::Instant>,
    /// The block being written in its dialog.
    pub admin_block: Option<crate::views::admin_security::BlockDraft>,
    /// Admin → Federation: what the server said, whether it was asked for, and the add row.
    pub admin_federation: Option<dissonance_core::models::FederationOverview>,
    pub admin_federation_asked: bool,
    pub admin_federation_domain: String,
    pub admin_federation_fingerprint: String,
    /// Admin → Reports: the list shown ("open"/"resolved"), the one asked for, the open
    /// count (the tab's badge) and the report opened with its copy.
    pub admin_reports: Vec<dissonance_core::models::AdminReport>,
    pub admin_reports_status: &'static str,
    pub admin_reports_asked: Option<&'static str>,
    pub admin_open_reports: usize,
    pub admin_report: Option<dissonance_core::models::AdminReport>,
    pub admin_report_open: Option<String>,
    pub admin_report_busy: bool,

    // polls
    pub poll_create: Option<PollDraft>,
    pub poll_open: Option<String>,
    pub poll_suggest: Option<String>,
    pub poll_comment: String,
    pub poll_filter: PollFilter,
    /// Polls we asked for because a `[POLL:id]` message showed them.
    pub polls_requested: std::collections::HashSet<String>,
    /// Polls whose fetch failed; their cards show "unavailable" (click retries).
    pub polls_failed: std::collections::HashSet<String>,
    /// Polls channel whose list was fetched.
    pub polls_loaded_for: Option<String>,

    // drawing over screen shares
    pub draw_tool: DrawTool,
    /// Whose live holds the tool (user id): the stage and each window draw
    /// only on their own live, so the pen in one doesn't open the others'.
    pub draw_target: Option<String>,
    /// Where the "Draw" corner key was last drawn, and on whose live: the
    /// drawing bar hangs under it.
    pub draw_key_at: Option<(String, egui::Rect)>,
    /// Servers whose detail Active now asked for (once each).
    pub details_requested: std::collections::HashSet<String>,
    /// The "Edit channel" dialog, when open.
    pub edit_channel: Option<crate::views::edit_channel::EditChannel>,
    /// A member's roles dialog, when open.
    pub member_roles: Option<crate::views::member_roles::MemberRoles>,
    /// The game whose share suggestion was waved away; it comes back when
    /// another game starts.
    pub game_share_dismissed: Option<String>,
    /// The update version the toast was shown for (once each).
    pub update_announced: Option<String>,
    /// `#rrggbb`
    pub draw_color: String,
    pub draw_visible: bool,
    /// Stroke in progress (normalized points) and the share it targets.
    pub draw_current: Vec<dissonance_core::models::DrawPoint>,
    /// That stroke as the others see it so far: its id, on whose live, how many of its points
    /// went out and when the last ones did (`views::call::send_live`).
    pub draw_live: Option<crate::views::call::LiveStroke>,

    // pins, focus, reminders
    /// Channels whose focus summary was requested this session.
    pub focus_requested: std::collections::HashSet<String>,
    pub focus_dismissed: std::collections::HashSet<String>,
    pub reminders_seen: std::collections::HashSet<String>,
    /// The emoji picker (`views::emoji_picker`): search and jumps.
    pub emoji_picker: crate::views::emoji_picker::PickerState,
    /// Recently used emoji (most recent first) and the skin tone, kept in the config.
    pub emoji_recent: Vec<String>,
    pub emoji_skin: u8,
    /// "Add reaction" picker: for which message, and its anchor.
    pub react_picker: Option<(String, egui::Pos2)>,

    // message search (channel header)
    pub search_draft: String,
    pub search_open: bool,
    /// Last keystroke; the query is sent 300 ms after typing stops.
    pub search_typed_at: Option<Instant>,
    pub search_only_channel: bool,
    /// Message to flash after jumping to a search hit.
    pub highlight_msg: Option<(String, Instant)>,
    /// True until the highlighted message actually renders (it may need a
    /// fetch first); the scroll-and-flash clock restarts at that moment.
    pub highlight_scroll_pending: bool,
    /// Assisted moderation (`views::automod`): a timeout / kick / ban opened from a flag,
    /// recorded on it once confirmed; servers whose count was asked for; queues asked for;
    /// the "Revisadas" tab; the banned word being typed; flags with their conversation open.
    pub automod_after: Option<crate::views::automod::After>,
    pub automod_asked: std::collections::HashSet<String>,
    pub automod_flags_asked: std::collections::HashSet<(String, bool)>,
    pub automod_reviewed_tab: bool,
    pub automod_word_draft: String,
    pub automod_context_open: std::collections::HashSet<String>,
    /// Conversation the "NEW" divider below was computed for.
    pub divider_key: Option<String>,
    /// Where new messages start in the open conversation (frozen per visit,
    /// from the channel join's `last_read_message_id`).
    pub unread_divider: Option<DividerPos>,
    /// The divider was decided for this visit (even if there is none).
    pub divider_decided: bool,
}

impl DissonanceApp {
    pub fn new(
        store: Arc<Store>,
        cmd_tx: dissonance_core::CmdTx,
        evt_rx: std::sync::mpsc::Receiver<CoreEvent>,
        base_url: String,
        hub: Arc<crate::hub::Hub>,
        updater: Arc<crate::updater::Updater>,
        game_overlay: Arc<crate::game_overlay::Host>,
    ) -> Self {
        Self {
            hub,
            game_overlay,
            updater,
            tray: None,
            custom_status: dissonance_core::config::Config::load().custom_status,
            custom_status_draft: None,
            store,
            cmd_tx,
            evt_rx,
            auth_url: base_url,
            awaiting_deep_link: false,
            // Screenshots: `DISSONANCE_DRAFT=<text>` starts the composer with it.
            draft: std::env::var("DISSONANCE_DRAFT").unwrap_or_default(),
            editing: None,
            last_typing_emit: Instant::now() - TYPE_THROTTLE,
            typing_active: false,
            settings_open: false,
            toasts: screenshot_toasts(),
            silenced_volumes: HashMap::new(),
            limit_toast_at: HashMap::new(),
            video_shown: HashMap::new(),
            conn_down_since: None,
            share_picker: None,
            cameras: None,
            audio_devices: None,
            servers: Vec::new(),
            // Screenshot runs: `DISSONANCE_SCREEN=signing-in` shows the
            // start page waiting for the browser.
            signing_in: crate::shot::Shot::active() && screen_is("signing-in"),
            last_login_url: (crate::shot::Shot::active() && screen_is("signing-in"))
                .then(|| "about:blank".to_string()),
            health_checked: HashMap::new(),
            logo_tex: None,
            auth_tab: AuthTab::SignIn,
            start_pinned: false,
            form_user: String::new(),
            form_email: String::new(),
            form_pass: String::new(),
            form_confirm: String::new(),
            form_display: String::new(),
            form_invite: String::new(),
            login_busy: false,
            login_error: None,
            legacy_hint: false,
            forgot_sent: false,
            forgot_wait: None,
            login_challenge: None,
            login_by_mail: false,
            login_use_backup: false,
            form_code: String::new(),
            two_factor: Default::default(),
            sessions: Default::default(),
            revealed_blocked: Default::default(),
            thread_naming: None,
            composer_slot: Default::default(),
            focus_composer: None,
            gif_slot: Default::default(),
            sticker_slot: Default::default(),
            thread_panel_rect: None,
            thread_divider: (None, false, None),
            field_errors: HashMap::new(),
            account_invites: Vec::new(),
            mic_testing: false,
            sound_tab: Default::default(),
            sound_query: String::new(),
            sound_last_fire: None,
            sounds_requested: Default::default(),
            sounds_failed: Default::default(),
            channel_filter: String::new(),
            add_sound: None,
            sound_key: None,
            image_view: None,
            gif_picker: Default::default(),
            fonts_all_scripts: false,
            window_guard: Default::default(),
            sticker_picker: Default::default(),
            mod_view: None,
            safety_view: None,
            backup: Default::default(),
            report_draft: None,
            shot: crate::shot::Shot::from_env(),
            settings_open_on_start: std::env::var("DISSONANCE_SCREEN").is_ok_and(|v| v.starts_with("settings")),
            theme_lib: crate::theme::ThemeLibrary::load(),
            appearance: {
                let mut a = dissonance_core::config::Config::load().appearance;
                // Testing/screenshots: force a theme without saving it.
                if let Ok(t) = std::env::var("DISSONANCE_THEME") {
                    a.theme = t;
                }
                a
            },
            key_dialog: None,
            call_chat_draft: String::new(),
            call_chat_open: false,
            video_textures: HashMap::new(),
            key_capture: None,
            chat_video: None,
            video_expanded: None,
            focused_tile: None,
            live_pos: None,
            live_dismissed: None,
            detached: Vec::new(),
            // Screenshots: `DISSONANCE_SCREEN=settings:<tab>` opens that tab.
            settings_tab: match std::env::var("DISSONANCE_SCREEN").ok().and_then(|v| v.strip_prefix("settings:").map(String::from)).as_deref() {
                Some("appearance" | "appearance:community") => SettingsTab::Appearance,
                Some("voice") => SettingsTab::Voice,
                Some("sounds") => SettingsTab::Sounds,
                Some("activity") => SettingsTab::Activity,
                Some("overlay") => SettingsTab::Overlay,
                Some("about") => SettingsTab::About,
                Some("language") => SettingsTab::Language,
                Some("sessions") => SettingsTab::Sessions,
                Some("blocked") => SettingsTab::Blocked,
                _ => SettingsTab::Account,
            },
            profile_draft: None,
            profile_saving: false,
            profile_saved_at: None,
            members_open: dissonance_core::config::Config::load().layout.members_open,
            rail_open: dissonance_core::config::Config::load().layout.rail_open.into_iter().collect(),
            rail_target: None,
            federation: Default::default(),
            rail_rename: None,
            detached_fill: Default::default(),
            detached_awake: HashMap::new(),
            detached_on_controls: Default::default(),
            stage_others: false,
            stage_fill: false,
            stage_fullscreen: false,
            stage_grid: false,
            stage_lives: 0,
            focus_live: None,
            stage_awake_until: None,
            stage_on_controls: false,
            thumb_since: None,
            thumb_sent: None,
            live_thumb_tex: HashMap::new(),
            game_art_tex: HashMap::new(),
            live_card: None,
            poll_picker: None,
            edit_draft: String::new(),
            delete_msg: None,
            control_mods: egui::Modifiers::NONE,
            clip_job: None,
            clip_ready: crate::views::clip::screenshot_clip(),
            report_msg: None,
            scroll_to_latest: false,
            ac_index: 0,
            ac_query: String::new(),
            ac_closed: None,
            ac_pointer: false,
            upload_thumbs: HashMap::new(),
            call_view: false,
            collapsed: Default::default(),
            hovered_msg: None,
            chat_list: Default::default(),
            themes: crate::views::themes::ThemesUi::from_screen(),
            calendar: crate::views::calendar::CalendarUi::from_screen(),
            inbox: crate::views::inbox::InboxUi::from_screen(),
            call_ui: Default::default(),
            call_join_pending: false,
            friends_tab: match std::env::var("DISSONANCE_SCREEN").as_deref() {
                Ok("friends:all") => FriendsTab::All,
                Ok("friends:pending") => FriendsTab::Pending,
                Ok("friends:add") => FriendsTab::Add,
                _ => FriendsTab::Online,
            },
            friend_filter: String::new(),
            add_friend_draft: String::new(),
            add_friend_busy: false,
            add_friend_status: None,
            nudge_cooldown: HashMap::new(),
            friend_requests_sent: Default::default(),
            profile_open: None,
            armory_open: None,
            armory_since: std::time::Instant::now(),
            profile_failed: Default::default(),
            invite_dialog: None,
            channel_draft: None,
            switcher: screen_is("switcher").then(Switcher::default),
            new_dm: screen_is("new-dm").then(NewDm::default),
            group_panel: screen_is("group-panel"),
            group_name: None,
            dm_filter: Default::default(),
            server_dialog: screen_is("server-dialog").then_some(ServerDialog::Choose),
            confirm: None,
            // Screenshot runs: `DISSONANCE_SCREEN=wow-back` starts with it open.
            wow_back: std::env::var("DISSONANCE_SCREEN").is_ok_and(|v| v == "wow-back"),
            seats: Default::default(),
            profile_import: None,
            tour: Default::default(),
            alarms: Default::default(),
            whats_new: Default::default(),
            reactions_of: None,
            draft_key: String::new(),
            parked: HashMap::new(),
            drafts_owner: None,
            drafts_saved: HashMap::new(),
            drafts_saved_at: Instant::now(),
            ban_reason: String::new(),
            timeout_draft: None,
            avatar_crop: None,
            server_settings: None,
            admin_open: std::env::var("DISSONANCE_SCREEN").is_ok_and(|v| v.starts_with("admin")),
            admin_tab: match std::env::var("DISSONANCE_SCREEN").as_deref() {
                Ok("admin:users") => AdminTab::Users,
                Ok("admin:allowlist") => AdminTab::Allowlist,
                Ok("admin:invites") => AdminTab::Invites,
                Ok("admin:servers") => AdminTab::Servers,
                Ok("admin:logs") => AdminTab::Logs,
                Ok("admin:federation") => AdminTab::Federation,
                Ok("admin:security") => AdminTab::Security,
                Ok("admin:reports") => AdminTab::Reports,
                _ => AdminTab::Dashboard,
            },
            admin_bi: Default::default(),
            admin_loaded_at: None,
            admin_loading: false,
            admin_error: None,
            admin_filter: String::new(),
            admin_filter_at: None,
            admin_email_draft: String::new(),
            admin_invite_note: String::new(),
            admin_server_query: String::new(),
            admin_server_asked: None,
            admin_server_typed: None,
            admin_servers: Vec::new(),
            admin_logs: Vec::new(),
            admin_logs_asked: false,
            admin_security: None,
            admin_security_at: None,
            admin_block: None,
            admin_federation: None,
            admin_federation_asked: false,
            admin_federation_domain: String::new(),
            admin_federation_fingerprint: String::new(),
            admin_reports: Vec::new(),
            admin_reports_status: "open",
            admin_reports_asked: None,
            admin_open_reports: 0,
            admin_report: None,
            admin_report_open: None,
            admin_report_busy: false,
            // Screenshots: poll-create:<channel id> / poll:<poll id> open the dialogs.
            poll_create: std::env::var("DISSONANCE_SCREEN").ok().and_then(|v| v.strip_prefix("poll-create:").map(|c| PollDraft::new("channel", c, true))),
            poll_open: std::env::var("DISSONANCE_SCREEN").ok().and_then(|v| v.strip_prefix("poll:").map(String::from)),
            poll_suggest: None,
            poll_comment: String::new(),
            poll_filter: PollFilter::Open,
            polls_requested: Default::default(),
            polls_failed: Default::default(),
            polls_loaded_for: None,
            draw_tool: DrawTool::Off,
            draw_target: None,
            draw_key_at: None,
            update_announced: None,
            game_share_dismissed: None,
            member_roles: None,
            edit_channel: None,
            details_requested: Default::default(),
            draw_color: crate::views::call::DRAW_COLORS[0].into(),
            draw_visible: true,
            draw_current: Vec::new(),
            draw_live: None,
            focus_requested: Default::default(),
            focus_dismissed: Default::default(),
            reminders_seen: Default::default(),
            emoji_picker: Default::default(),
            emoji_recent: dissonance_core::config::Config::load().emoji.recent,
            emoji_skin: dissonance_core::config::Config::load().emoji.skin,
            react_picker: None,
            // Screenshots: `DISSONANCE_SEARCH=<text>` opens the search dropdown.
            search_draft: std::env::var("DISSONANCE_SEARCH").unwrap_or_default(),
            search_open: std::env::var_os("DISSONANCE_SEARCH").is_some(),
            search_typed_at: std::env::var_os("DISSONANCE_SEARCH").map(|_| Instant::now()),
            search_only_channel: false,
            highlight_msg: None,
            highlight_scroll_pending: false,
            automod_after: None,
            automod_asked: Default::default(),
            automod_flags_asked: Default::default(),
            automod_reviewed_tab: false,
            automod_word_draft: String::new(),
            automod_context_open: Default::default(),
            divider_key: None,
            unread_divider: None,
            divider_decided: false,
        }
    }

    /// Loads the saved server list (current server first if missing).
    pub fn init_servers(&mut self) {
        let cfg = dissonance_core::config::Config::load();
        let mut list = cfg.servers;
        if !list.contains(&self.auth_url) {
            list.insert(0, self.auth_url.clone());
        }
        self.servers = list;
    }

    fn save_servers(&self) {
        let (list, cur) = (self.servers.clone(), self.auth_url.clone());
        dissonance_core::config::update(|c| {
            c.servers = list;
            c.server_url = cur;
        });
    }

    pub fn clear_login_errors(&mut self) {
        self.login_error = None;
        self.field_errors.clear();
        self.legacy_hint = false;
    }

    /// Switching between sign in / create account / forgot (web `switchMode`).
    pub fn switch_auth_tab(&mut self, tab: AuthTab) {
        self.auth_tab = tab;
        self.form_user.clear();
        self.form_email.clear();
        self.form_pass.clear();
        self.form_confirm.clear();
        self.form_display.clear();
        self.form_invite.clear();
        self.form_code.clear();
        self.forgot_sent = false;
        self.login_challenge = None;
        self.login_by_mail = false;
        self.login_use_backup = false;
        self.clear_login_errors();
    }

    /// Whole seconds before the "forgot" link may be asked again for the typed address.
    pub fn forgot_seconds_left(&self) -> u64 {
        match &self.forgot_wait {
            Some((email, until)) if *email == self.form_email.trim().to_lowercase() => {
                until.saturating_duration_since(Instant::now()).as_secs_f32().ceil() as u64
            }
            _ => 0,
        }
    }

    fn start_forgot_wait(&mut self, seconds: u64) {
        let email = self.form_email.trim().to_lowercase();
        self.forgot_wait = Some((email, Instant::now() + Duration::from_secs(seconds)));
    }

    pub fn submit_forgot(&mut self) {
        self.clear_login_errors();
        self.forgot_sent = false;
        self.login_busy = true;
        let _ = self.cmd_tx.send(Cmd::PasswordForgot {
            base_url: self.auth_url.clone(),
            email: self.form_email.trim().to_string(),
        });
    }

    pub fn submit_password_login(&mut self) {
        self.clear_login_errors();
        self.login_busy = true;
        self.save_servers();
        let _ = self.cmd_tx.send(Cmd::PasswordLogin {
            base_url: self.auth_url.clone(),
            username: self.form_user.trim().to_string(),
            password: self.form_pass.clone(),
        });
    }

    /// Sign-in step two: the code (the e-mailed one, or the app's / a backup code)
    /// with the server's challenge.
    pub fn submit_two_factor_code(&mut self) {
        let Some(challenge) = self.login_challenge.clone() else { return };
        self.clear_login_errors();
        self.login_busy = true;
        let _ = self.cmd_tx.send(Cmd::PasswordLoginVerify {
            base_url: self.auth_url.clone(),
            challenge,
            code: self.form_code.clone(),
            username: self.form_user.trim().to_string(),
            // The e-mailed code makes this computer a known device of the account.
            trust_device: self.login_by_mail,
        });
    }

    /// Back from the code step. After a sign-up the account already exists (and only the
    /// code is missing), so the way back is the sign-in form, not the sign-up one.
    pub fn leave_two_factor_step(&mut self) {
        self.login_challenge = None;
        self.login_by_mail = false;
        self.login_use_backup = false;
        self.form_code.clear();
        self.form_pass.clear();
        self.form_confirm.clear();
        self.clear_login_errors();
        if self.auth_tab == AuthTab::Register {
            self.auth_tab = AuthTab::SignIn;
        }
    }

    /// A message command (react, edit, delete) for `msg_id`: to the open thread when
    /// the message is one of its own, else to the active chat.
    pub fn send_msg_cmd(&self, msg_id: &str, cmd: Cmd) {
        let in_thread = self.store.thread_key().is_some_and(|k| self.store.messages(&k).iter().any(|m| m.id == msg_id));
        let _ = self.cmd_tx.send(if in_thread { Cmd::InThread { cmd: Box::new(cmd) } } else { cmd });
    }

    pub fn submit_register(&mut self, with_invite: bool) {
        self.clear_login_errors();
        self.login_busy = true;
        self.save_servers();
        let display = self.form_display.trim();
        let _ = self.cmd_tx.send(Cmd::Register {
            base_url: self.auth_url.clone(),
            username: self.form_user.trim().to_string(),
            email: self.form_email.trim().to_string(),
            password: self.form_pass.clone(),
            password_confirmation: self.form_confirm.clone(),
            display_name: (!display.is_empty()).then(|| display.to_string()),
            invite_code: with_invite.then(|| {
                let typed = &self.form_invite;
                crate::start::server_invite_code(typed).map_or_else(|| typed.trim().to_uppercase(), str::to_string)
            }),
        });
    }

    pub fn start_browser_sign_in(&mut self) {
        self.signing_in = true;
        self.save_servers();
        let _ = self.cmd_tx.send(Cmd::BrowserSignIn { base_url: self.auth_url.clone() });
    }

    /// The brand mark as a texture. Its white strokes would vanish on light
    /// themes, so those get the theme's text color there (violet kept).
    pub fn logo(&mut self, ctx: &Context) -> egui::TextureHandle {
        let p = crate::theme::pal();
        let key = (p.light, p.text);
        if let Some((k, tex)) = &self.logo_tex {
            if *k == key {
                return tex.clone();
            }
        }
        let mut img = image::load_from_memory(include_bytes!("../../../assets/icon-256.png"))
            .expect("bundled logo")
            .to_rgba8();
        if p.light {
            for px in img.pixels_mut() {
                let [r, g, b, a] = px.0;
                let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
                // near-white and unsaturated → recolor, keep alpha
                if mn > 200 && mx - mn < 24 {
                    px.0 = [p.text.r(), p.text.g(), p.text.b(), a];
                }
            }
        }
        let size = [img.width() as usize, img.height() as usize];
        let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
        let tex = ctx.load_texture("dissonance-logo", color, egui::TextureOptions::LINEAR);
        self.logo_tex = Some((key, tex.clone()));
        tex
    }

    /// Saves and applies changed appearance settings.
    pub fn set_appearance(&mut self, ctx: &egui::Context, a: dissonance_core::config::AppearanceConfig) {
        if a.language != self.appearance.language {
            let language = crate::i18n::resolve(a.language.as_deref());
            crate::i18n::set_language(language);
            crate::theme::install_fonts_with(ctx, language, self.fonts_all_scripts);
        }
        // On the start page the dark look stays; the choice is saved for after sign-in.
        if !self.start_pinned {
            crate::theme::apply(ctx, &self.theme_lib, &a);
        } else {
            let mut look = a.clone();
            look.theme = "dark".into();
            look.accent = None;
            crate::theme::apply(ctx, &self.theme_lib, &look);
        }
        let saved = a.clone();
        dissonance_core::config::update(|c| c.appearance = saved);
        self.appearance = a;
    }

    /// A view painted remote video `sid` at `points_h` points tall: ask the
    /// server for the simulcast layer that size needs. Upgrades go out at
    /// once; a downgrade only after holding 2 s (several surfaces can show
    /// the same video at different sizes in one frame).
    pub fn tile_shown(&mut self, ctx: &egui::Context, sid: &str, local: bool, points_h: f32) {
        if local {
            return;
        }
        let px = (points_h * ctx.pixels_per_point()).round().max(0.0) as u32;
        let frame = ctx.cumulative_pass_nr();
        let e = self.video_shown.entry(sid.to_string()).or_insert(ShownTile {
            height: px,
            frame,
            sent: u8::MAX, // force the first send
            candidate: (0, Instant::now()),
        });
        e.height = if e.frame == frame { e.height.max(px) } else { px };
        e.frame = frame;
        let bucket = quality_bucket(e.height);
        let send = if e.sent == u8::MAX || bucket > e.sent {
            true
        } else if bucket < e.sent {
            if e.candidate.0 != bucket {
                e.candidate = (bucket, Instant::now());
            }
            e.candidate.1.elapsed() > Duration::from_secs(2)
        } else {
            e.candidate = (bucket, Instant::now());
            false
        };
        if send {
            e.sent = bucket;
            e.candidate = (bucket, Instant::now());
            let _ = self.cmd_tx.send(Cmd::VideoShown { sid: sid.to_string(), height: e.height });
        }
    }

    /// Once per version: a toast when an update is ready (or available),
    /// pointing at the green key in the rail.
    fn announce_update(&mut self) {
        use crate::updater::Status;
        let (version, title, detail) = match self.updater.status() {
            Status::Ready { version, .. } => (version, "update.readyTitle", "update.readyDetail"),
            Status::Available(r) => (r.version, "update.availableTitle", "update.availableDetail"),
            _ => return,
        };
        if self.update_announced.as_deref() == Some(version.as_str()) || !self.signed_in() {
            return;
        }
        let title = crate::i18n::tf(title, &[("version", &version)]);
        self.push_toast(ToastKind::Info, title, Some(crate::i18n::t(detail).to_string()), Duration::from_secs(12));
        self.update_announced = Some(version);
    }

    pub fn toast(&mut self, kind: ToastKind, message: impl Into<String>) {
        self.push_toast(kind, message.into(), None, TOAST_LIFE);
    }

    /// A toast with a title and a second, fainter line (the web's
    /// `toast.error(title, description)`).
    pub fn toast_detail(&mut self, kind: ToastKind, title: impl Into<String>, detail: impl Into<String>) {
        let detail = detail.into();
        let detail = (!detail.trim().is_empty()).then_some(detail);
        self.push_toast(kind, title.into(), detail, TOAST_LIFE);
    }

    fn push_toast(&mut self, kind: ToastKind, message: String, detail: Option<String>, life: Duration) {
        tracing::info!(kind = ?kind, "{message}{}", detail.as_deref().map(|d| format!(" — {d}")).unwrap_or_default());
        self.toasts.retain(|t| t.message != message || t.detail != detail);
        self.toasts.push(Toast { kind, message, detail, born: Instant::now(), until: Instant::now() + life, action: None });
    }

    /// A toast with a key on it (and a longer life, to leave time to use it).
    pub fn toast_action(&mut self, kind: ToastKind, title: impl Into<String>, detail: impl Into<String>, label: impl Into<String>, action: ToastAction) {
        let detail = detail.into();
        let detail = (!detail.trim().is_empty()).then_some(detail);
        self.push_toast(kind, title.into(), detail, Duration::from_secs(7));
        if let Some(t) = self.toasts.last_mut() {
            t.action = Some((label.into(), action));
        }
    }

    /// A toast's key was clicked.
    pub fn run_toast_action(&mut self, action: ToastAction) {
        match action {
            ToastAction::OpenCalendar(id) => crate::views::calendar::open(self, Some(id)),
            ToastAction::Rejoin(id) => {
                let _ = self.cmd_tx.send(Cmd::CalendarGoing { event_id: id, attend: true });
            }
        }
    }

    // -- event pump ----------------------------------------------------------

    /// Drain core events (single receiver, non-blocking) and reflect the ones
    /// that need the UI or OS notification surface.
    fn pump_events(&mut self, ctx: &Context) {
        loop {
            match self.evt_rx.try_recv() {
                // A message elsewhere: the badge, the sound and (when the
                // window is behind) the OS notification say it; no toast
                // on top (web: none either).
                Ok(CoreEvent::NotifyRequest { .. }) => {}
                // A moderator moved me to another room (web `followVoiceMove`):
                // join it as a click would; the call screen stays where it was.
                Ok(CoreEvent::VoiceMoved { channel_id, channel_name, by, by_team }) => {
                    let _ = self.cmd_tx.send(Cmd::VoiceJoin { channel_id });
                    if self.call_view {
                        self.open_call_view();
                    }
                    let by = if by_team {
                        crate::i18n::t("call.movedByTeam").to_string()
                    } else if by.is_empty() {
                        String::new()
                    } else {
                        crate::i18n::tf("call.movedBy", &[("name", &by)])
                    };
                    self.toast_detail(ToastKind::Info, crate::i18n::tf("call.movedTo", &[("channel", &channel_name)]), by);
                }
                Ok(CoreEvent::Error { message }) => {
                    self.profile_saving = false;
                    self.awaiting_deep_link = false;
                    self.call_join_pending = false;
                    match self.server_dialog.as_mut() {
                        // The dialog shows the reason inline instead of a toast.
                        Some(ServerDialog::Create { busy, error, .. }) | Some(ServerDialog::Join { busy, error, .. })
                            if *busy =>
                        {
                            *busy = false;
                            *error = Some(message);
                        }
                        _ => self.toast(ToastKind::Error, message),
                    }
                }
                Ok(CoreEvent::VoiceStateChanged) => self.call_join_pending = false,
                Ok(CoreEvent::FriendRequestSent { target, ok, message }) => {
                    // The Add-friend tab's draft/status only react to its own
                    // request (it sets `add_friend_busy`), not to one sent
                    // from a profile card.
                    if self.add_friend_busy {
                        self.add_friend_busy = false;
                        self.add_friend_status = Some((ok, message.clone()));
                        if ok {
                            self.add_friend_draft.clear();
                        }
                    }
                    if ok {
                        self.friend_requests_sent.insert(target);
                    } else {
                        // Roll back the optimistic "Request sent" button.
                        self.friend_requests_sent.remove(&target);
                        self.toast(ToastKind::Error, message);
                    }
                }
                Ok(CoreEvent::NudgeResult { user_id, ok, retry_after, message }) => {
                    let secs = if ok { NUDGE_COOLDOWN.as_secs() } else { retry_after.unwrap_or(0) };
                    if secs > 0 {
                        self.nudge_cooldown.insert(user_id, Instant::now() + Duration::from_secs(secs));
                    }
                    self.toast(if ok { ToastKind::Success } else { ToastKind::Error }, message);
                }
                Ok(CoreEvent::WowServersBack) => {
                    self.wow_back = true;
                }
                Ok(CoreEvent::NudgeReceived { from_name }) => {
                    self.toast(ToastKind::Info, crate::i18n::tf("notify.nudged", &[("name", &from_name)]));
                }
                Ok(CoreEvent::ProfileLoaded { user_id, ok }) => {
                    if ok {
                        self.profile_failed.remove(&user_id);
                    } else {
                        self.profile_failed.insert(user_id);
                    }
                }
                Ok(CoreEvent::ServersLoaded) => {
                    if let Some(st) = &self.server_settings {
                        if !self.store.servers().iter().any(|s| s.id == st.server_id) {
                            self.server_settings = None;
                        }
                    }
                }
                Ok(CoreEvent::ServerJoined { server_id }) => {
                    self.server_dialog = None;
                    self.call_view = false;
                    let _ = self.cmd_tx.send(Cmd::SelectServer { server_id, channel_id: None });
                }
                Ok(
                    ev @ (CoreEvent::BillingLoaded { .. }
                    | CoreEvent::CheckoutStarted { .. }
                    | CoreEvent::CheckoutFailed { .. }
                    | CoreEvent::PaymentChecked { .. }
                    | CoreEvent::RenewalCancelled { .. }
                    | CoreEvent::RenewalCancelFailed { .. }),
                ) => crate::views::seats::on_event(self, &ev),
                Ok(CoreEvent::InvitesLoaded { server_id }) => {
                    // The invite dialog wants one link to share: mint it if none.
                    if let Some(d) = self.invite_dialog.as_mut() {
                        if d.server_id == server_id && !d.minting && !self.store.invites(&server_id).iter().any(crate::views::usable_invite) {
                            d.minting = true;
                            let _ = self.cmd_tx.send(Cmd::CreateInvite { server_id });
                        }
                    }
                }
                Ok(CoreEvent::InviteMinted { .. }) => {
                    if let Some(d) = self.invite_dialog.as_mut() {
                        d.minting = false;
                    }
                }
                Ok(CoreEvent::InviteError { server_id }) => {
                    // Close instead of spinning forever; the Error toast says why.
                    if self.invite_dialog.as_ref().is_some_and(|d| d.server_id == server_id) {
                        self.invite_dialog = None;
                    }
                }
                Ok(CoreEvent::ServerSaved { server_id, ok, message }) => {
                    // The sidebar's new-channel form: done, or open again to retry.
                    if let Some(d) = self.channel_draft.as_mut().filter(|d| d.busy && d.server_id == server_id) {
                        d.busy = false;
                        if ok {
                            self.channel_draft = None;
                        }
                    }
                    crate::views::edit_channel::saved(self, &server_id, ok);
                    if let Some(st) = self.server_settings.as_mut().filter(|st| st.server_id == server_id) {
                        st.saving = false;
                        if ok {
                            st.loaded = false; // re-seed drafts from the saved server
                        }
                    }
                    if ok {
                        self.toast(ToastKind::Success, crate::i18n::t("common.saved"));
                    } else {
                        self.toast(ToastKind::Error, message);
                    }
                }
                Ok(CoreEvent::OpenChannel { server_id, channel_id }) => {
                    self.call_view = false;
                    let _ = self.cmd_tx.send(Cmd::SelectServer { server_id, channel_id: Some(channel_id) });
                }
                Ok(CoreEvent::RoleCreated { server_id, role_id }) => {
                    if let Some(st) = self.server_settings.as_mut().filter(|st| st.server_id == server_id) {
                        if let Some(role) = self.store.server_detail(&server_id).and_then(|d| d.roles.iter().find(|r| r.id == role_id).cloned()) {
                            st.tab = ServerTab::Roles;
                            st.role_editor = Some(RoleDraft::from(&role));
                        }
                    }
                }
                Ok(CoreEvent::PollCreated { ok, message }) => {
                    if ok {
                        self.poll_create = None;
                    } else if let Some(d) = self.poll_create.as_mut() {
                        d.busy = false;
                        d.error = Some(message);
                    }
                }
                Ok(CoreEvent::PollError { message }) => self.toast(ToastKind::Error, message),
                Ok(CoreEvent::PollLoadFailed { poll_id }) => {
                    self.polls_failed.insert(poll_id.clone());
                    if self.poll_open.as_deref() == Some(poll_id.as_str()) {
                        self.poll_open = None;
                        self.toast(ToastKind::Error, crate::i18n::t("poll.unavailable"));
                    }
                }
                Ok(CoreEvent::PollsChanged) | Ok(CoreEvent::FocusSummaryLoaded { .. }) => {}
                Ok(CoreEvent::MutedChanged) => self.focus_requested.clear(),
                Ok(ev @ (CoreEvent::MyThemes { .. } | CoreEvent::ThemeSaved { .. } | CoreEvent::ThemeDeleted { .. } | CoreEvent::ThemeError { .. } | CoreEvent::ThemeGallery { .. })) => {
                    crate::views::themes::on_event(self, ctx, &ev);
                }
                Ok(CoreEvent::CalendarNotice { kind, event, by }) => {
                    crate::views::calendar::on_notice(self, kind, &event, by.as_deref());
                }
                Ok(CoreEvent::CalendarCreated { event, problem }) => {
                    crate::views::calendar::on_created(self, event.map(|e| *e), problem);
                }
                Ok(CoreEvent::CalendarPeople { query, people }) => {
                    crate::views::calendar::on_people(self, &query, people);
                }
                Ok(CoreEvent::CalendarServers { servers }) => {
                    crate::views::calendar::on_servers(self, servers);
                }
                // Told by the events thread and shown from the clock itself.
                Ok(CoreEvent::Alarm(_)) => {}
                Ok(CoreEvent::ReminderDue { reminder }) => {
                    if self.reminders_seen.insert(reminder.id.clone()) {
                        let body = format!("{}: {}", reminder.author_name, reminder.preview);
                        self.toast(ToastKind::Info, crate::i18n::tf("app.reminder", &[("body", &body)]));
                        let _ = self.cmd_tx.send(Cmd::AckReminder { id: reminder.id });
                    }
                }
                Ok(CoreEvent::ReportSent { ok }) => {
                    if let Some(r) = &mut self.report_msg {
                        r.sending = false;
                    }
                    if ok {
                        self.report_msg = None;
                        self.toast_detail(ToastKind::Success, crate::i18n::t("report.sent"), crate::i18n::t("report.sentHint"));
                    } else {
                        self.toast(ToastKind::Error, crate::i18n::t("report.failed"));
                    }
                }
                Ok(CoreEvent::AdminReports { status, result }) => match result {
                    Ok(list) => {
                        if status == "open" {
                            self.admin_open_reports = list.len();
                        }
                        if status == self.admin_reports_status {
                            self.admin_reports = list;
                        }
                    }
                    Err(e) => self.toast(ToastKind::Error, e),
                },
                Ok(CoreEvent::AdminReport { resolved, result }) => {
                    self.admin_report_busy = false;
                    match result {
                        Ok(report) => {
                            if resolved {
                                self.toast(ToastKind::Success, crate::i18n::t("admin.reports.resolvedToast"));
                                // The lists and the badge change.
                                self.admin_reports_asked = None;
                                let _ = self.cmd_tx.send(Cmd::LoadAdminReports { status: "open".into() });
                            }
                            if self.admin_report_open.as_deref() == Some(report.id.as_str()) {
                                // The resolve answer has no copy: keep the one already shown.
                                let messages = match (&self.admin_report, report.messages.is_empty()) {
                                    (Some(old), true) if old.id == report.id => old.messages.clone(),
                                    _ => report.messages.clone(),
                                };
                                self.admin_report = Some(dissonance_core::models::AdminReport { messages, ..report });
                            }
                        }
                        Err(e) if resolved => self.toast_detail(ToastKind::Error, crate::i18n::t("admin.reports.resolveFailed"), e),
                        // Couldn't open it: back to the list instead of a spinner.
                        Err(e) => {
                            self.admin_report_open = None;
                            self.admin_report = None;
                            self.toast(ToastKind::Error, e);
                        }
                    }
                }
                Ok(CoreEvent::ReminderCreated { ok, message }) => {
                    self.toast(if ok { ToastKind::Success } else { ToastKind::Error }, message);
                }
                Ok(CoreEvent::AdminLoaded { ok, message }) => {
                    self.admin_loading = false;
                    if ok && !message.is_empty() {
                        // Dashboard is up, but part of it failed to load.
                        self.toast(ToastKind::Error, crate::i18n::tf("app.adminError", &[("error", &message)]));
                    }
                    self.admin_error = (!ok).then_some(message);
                }
                Ok(CoreEvent::AnalyticsServers { query, servers }) => {
                    // An answer to a query since edited is not shown.
                    if query == self.admin_bi.server_query.trim() {
                        self.admin_bi.servers_found = servers;
                    }
                }
                Ok(CoreEvent::GamesCleared { ok }) => {
                    self.toast(if ok { ToastKind::Success } else { ToastKind::Error }, crate::i18n::t(if ok { "app.gamesErased" } else { "app.gamesEraseFailed" }));
                }
                Ok(CoreEvent::DmSent { user_id, ok, message }) => {
                    if let Some(d) = self.invite_dialog.as_mut() {
                        d.busy.remove(&user_id);
                        if ok {
                            d.sent.insert(user_id);
                        }
                    }
                    if !ok {
                        self.toast(ToastKind::Error, message);
                    }
                }
                Ok(CoreEvent::Toast { message }) => self.toast(ToastKind::Info, message),
                // Out of a group DM that is open: back to the friends page.
                Ok(CoreEvent::ConversationRemoved { conversation_id }) => {
                    if self.store.active_channel().conversation_id.as_deref() == Some(conversation_id.as_str()) {
                        let _ = self.cmd_tx.send(Cmd::SelectHome);
                    }
                }
                Ok(CoreEvent::Limited { reason, seconds, returned }) => self.on_limited(&reason, seconds, returned),
                Ok(CoreEvent::UploadRejected { message }) => {
                    self.toast_detail(ToastKind::Error, crate::i18n::t("upload.tooBigTitle"), message);
                }
                Ok(ev @ (CoreEvent::GuestSession { .. } | CoreEvent::GuestFailed { .. } | CoreEvent::FederationConnections { .. })) => {
                    self.federation_event(&ev);
                }
                Ok(CoreEvent::MeLoaded) => {
                    // Home signed in: open again the instances this person connected to.
                    if self.store.guest_of().is_none() {
                        let _ = self.cmd_tx.send(Cmd::LoadFederationConnections);
                    }
                    // A new session (sign-in, reconnect, another account):
                    // the store may have been emptied, so what was asked of
                    // the old one has to be asked again. Otherwise the
                    // soundboard stayed on "Carregando sons…" for good.
                    self.sounds_requested.clear();
                    self.details_requested.clear();
                    if std::mem::take(&mut self.profile_saving) {
                        self.profile_saved_at = Some(Instant::now());
                    }
                    self.awaiting_deep_link = false;
                    self.signing_in = false;
                    self.login_busy = false;
                }
                Ok(CoreEvent::OpenUrl { url }) => {
                    self.last_login_url = Some(url.clone());
                    if let Err(e) = webbrowser::open(&url) {
                        self.signing_in = false;
                        self.toast(ToastKind::Error, crate::i18n::tf("app.browserFailed", &[("error", &e.to_string())]));
                    }
                }
                Ok(CoreEvent::LoginFinished { ok }) => {
                    if !ok {
                        self.signing_in = false;
                    } else {
                        // Don't keep secrets in memory longer than needed.
                        self.form_pass.clear();
                        self.form_confirm.clear();
                        self.form_invite.clear();
                        self.form_code.clear();
                        self.login_challenge = None;
                        self.login_by_mail = false;
                        self.login_use_backup = false;
                    }
                }
                Ok(CoreEvent::LoginError { message, fields, status }) => {
                    self.login_busy = false;
                    self.login_error = Some(message);
                    self.field_errors = fields;
                    // A failed sign-in with an e-mail may be an old Google account:
                    // the server has just mailed it a link (like the web).
                    self.legacy_hint = self.auth_tab == AuthTab::SignIn
                        && self.login_challenge.is_none()
                        && status == 401
                        && self.form_user.contains('@');
                    // A wrong code: the step stays, the field empties (like the web).
                    self.form_code.clear();
                }
                Ok(CoreEvent::ForgotResult { sent, retry_after }) => {
                    self.login_busy = false;
                    self.forgot_sent = sent;
                    self.start_forgot_wait(retry_after.unwrap_or(RESEND_LINK_SECONDS));
                }
                Ok(CoreEvent::LoginTwoFactor { challenge }) => {
                    self.login_busy = false;
                    self.clear_login_errors();
                    self.login_challenge = Some(challenge);
                    self.login_by_mail = false;
                    self.login_use_backup = false;
                    self.form_code.clear();
                }
                Ok(CoreEvent::LoginDeviceCode { challenge }) => {
                    self.login_busy = false;
                    self.clear_login_errors();
                    self.login_challenge = Some(challenge);
                    self.login_by_mail = true;
                    self.login_use_backup = false;
                    self.form_code.clear();
                }
                Ok(CoreEvent::LoginStepGone { message }) => {
                    // Over (expired, too many tries): back to the password.
                    self.login_busy = false;
                    self.login_challenge = None;
                    self.login_by_mail = false;
                    self.login_use_backup = false;
                    self.form_code.clear();
                    self.form_pass.clear();
                    self.form_confirm.clear();
                    // A new account only lacks its code: it signs in, it doesn't sign up again.
                    if self.auth_tab == AuthTab::Register {
                        self.auth_tab = AuthTab::SignIn;
                    }
                    self.login_error = Some(message);
                }
                Ok(CoreEvent::TwoFactor(ev)) => crate::views::two_factor::on_event(self, ev),
                Ok(CoreEvent::SessionsLoaded(list)) => self.sessions.list = Some(list),
                Ok(CoreEvent::OtherSessionsSignedOut { count }) => {
                    self.toast(ToastKind::Success, crate::i18n::tn("sessions.signedOutOthers", count as i64, &[]));
                }
                Ok(CoreEvent::InviteCreated { code }) => {
                    self.toast(ToastKind::Success, crate::i18n::tf("admin.invites.created", &[("code", &code)]));
                }
                Ok(CoreEvent::SoundsLoaded { server_id, ok }) => {
                    // A failure waits for "Try again" in the panel instead of
                    // being re-requested every frame.
                    if ok {
                        self.sounds_failed.remove(&server_id);
                    } else {
                        self.sounds_failed.insert(server_id);
                    }
                }
                Ok(CoreEvent::MemberOverviewLoaded { user_id, result }) => {
                    crate::views::moderation::overview_loaded(self, &user_id, result);
                }
                Ok(CoreEvent::MemberMessagesLoaded { user_id, query, before, result }) => {
                    crate::views::moderation::messages_loaded(self, &user_id, &query, before, result);
                }
                Ok(CoreEvent::StickerSaved { ok, message }) => {
                    if !ok {
                        self.toast(ToastKind::Error, crate::i18n::tf("app.stickerError", &[("error", &message)]));
                    }
                }
                Ok(CoreEvent::EmojiSaved { ok, message }) => {
                    if !ok {
                        self.toast(ToastKind::Error, crate::i18n::tf("app.emojiError", &[("error", &message)]));
                    }
                }
                Ok(CoreEvent::SoundUpdated { ok, message }) => {
                    if !ok {
                        self.toast(ToastKind::Error, crate::i18n::tf("app.soundboardError", &[("error", &message)]));
                    }
                }
                Ok(CoreEvent::GifFavoriteResult { ok, message }) => {
                    if !ok {
                        self.toast(ToastKind::Error, message);
                    }
                }
                Ok(CoreEvent::SoundSaved { ok, message }) => {
                    if ok {
                        let name = self.add_sound.take().map(|d| d.name).unwrap_or_default();
                        self.toast(ToastKind::Success, crate::i18n::tf("sound.added", &[("name", name.trim())]));
                    } else if let Some(d) = self.add_sound.as_mut() {
                        d.saving = false;
                        d.error = Some(message);
                    } else {
                        self.toast_detail(ToastKind::Error, crate::i18n::t("sound.addFailed"), message);
                    }
                }
                Ok(CoreEvent::AccountInvites { invites }) => {
                    self.account_invites = invites;
                }
                // Only the answer to the latest search counts.
                Ok(CoreEvent::AdminServers { query, result }) => {
                    if self.admin_server_asked.as_deref() == Some(query.as_str()) {
                        match result {
                            Ok(list) => self.admin_servers = list,
                            Err(e) => self.toast(ToastKind::Error, e),
                        }
                    }
                }
                // Entered hidden: open it, out of the admin panel.
                Ok(CoreEvent::AdminEntered { server_id, channel_id }) => {
                    self.admin_server_asked = None;
                    self.admin_logs_asked = false;
                    self.admin_open = false;
                    self.call_view = false;
                    let _ = self.cmd_tx.send(Cmd::SelectServer { server_id, channel_id });
                }
                Ok(CoreEvent::AdminLeft { .. }) => {
                    self.admin_server_asked = None;
                    self.admin_logs_asked = false;
                }
                Ok(CoreEvent::AdminLogs { result }) => match result {
                    Ok(list) => self.admin_logs = list,
                    Err(e) => self.toast(ToastKind::Error, e),
                },
                Ok(CoreEvent::AdminSecurity { result }) => match result {
                    Ok(data) => self.admin_security = Some(data),
                    Err(e) => self.toast(ToastKind::Error, e),
                },
                Ok(CoreEvent::AdminIpBlock { ip, blocked, result }) => {
                    match result {
                        Ok(()) => {
                            let key = if blocked { "admin.security.blockedToast" } else { "admin.security.unblockedToast" };
                            self.toast(ToastKind::Success, crate::i18n::tf(key, &[("ip", &ip)]));
                        }
                        Err(e) => self.toast(ToastKind::Error, crate::views::admin_security::block_error(&e)),
                    }
                    // Fresh at once.
                    self.admin_security_at = None;
                    self.admin_logs_asked = false;
                }
                Ok(CoreEvent::Federation { result }) => match result {
                    Ok(overview) => self.admin_federation = Some(overview),
                    Err(e) => self.toast(ToastKind::Error, e),
                },
                Ok(_) => {}
                Err(_) => break,
            }
        }
        // Soundboard rings and progress bars move smoothly; typing badges and toasts
        // expire on time. With none of that on screen, once a second is enough (times like
        // "há 5 min" move on; events from the server wake the window by themselves).
        // It used to be 4 frames a second always, idle included.
        let every = if self.store.any_sound_playing() {
            33
        } else if self.store.any_typing() || !self.toasts.is_empty() {
            250
        } else {
            1000
        };
        crate::widgets::repaint_in(ctx, Duration::from_millis(every));
    }

    // -- desktop shell: tray, close to tray, badge ----------------------------

    /// Native window handle on the first frame; close → tray; the tray's
    /// check marks and the taskbar badge kept current while we paint (the
    /// event thread covers the time we don't).
    fn desktop_shell(&mut self, ctx: &Context, frame: &eframe::Frame) {
        if self.hub.hwnd().is_none() {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(handle) = frame.window_handle() {
                #[allow(irrefutable_let_patterns, unreachable_patterns)]
                if let RawWindowHandle::Win32(w) = handle.as_raw() {
                    self.hub.set_hwnd(w.hwnd.get() as isize);
                }
            }
        }
        if let Some(key) = self.hub.take_conversation() {
            self.open_conversation(&key);
        }
        if self.hub.want_quit() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if ctx.input(|i| i.viewport().close_requested()) && self.hub.close_to_tray() && self.hub.can_hide() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hub.hide_window();
        }
        if let Some(tray) = self.tray.as_mut() {
            tray.sync(&self.hub, &self.store, &self.updater);
        }
        self.sync_live_thumbnail();
        if let Some(hwnd) = self.hub.hwnd() {
            crate::badge::sync(hwnd, crate::badge::state(&self.store));
        }
    }

    // -- focus ---------------------------------------------------------------

    fn sync_focus(&mut self, ctx: &Context) {
        // Input in our window counts as "here" (idle detection where the OS
        // can't tell about the whole computer: `dissonance_core::idle`).
        let input = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key { .. }
                        | egui::Event::Text(_)
                        | egui::Event::PointerMoved(_)
                        | egui::Event::PointerButton { .. }
                        | egui::Event::MouseWheel { .. }
                        | egui::Event::Touch { .. }
                )
            })
        });
        if input {
            self.store.note_input();
        }
        let focused = ctx.input(|i| i.viewport().focused == Some(true));
        if self.store.set_focused(focused) {
            if focused && self.store.me().is_some() {
                // Catch drift from time in the background (reads made on
                // another device, friend changes): resync badges + friends.
                let _ = self.cmd_tx.send(Cmd::RefreshActivityBadges);
                let _ = self.cmd_tx.send(Cmd::LoadFriends);
                // Back from the browser, maybe from paying for seats.
                crate::views::seats::on_focus(self);
            }
        }
    }

    // -- file drops ----------------------------------------------------------

    fn sync_drops(&mut self, ctx: &Context) {
        // Every dropped file joins the composer (web: several attachments).
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            if let Some((name, bytes)) = read_dropped(&file) {
                let content_type = (!file.mime.is_empty()).then(|| file.mime.clone()).or_else(|| crate::views::chat::guess_mime(&name));
                // Dropped on the thread panel: its box.
                let on_thread = self.thread_panel_rect.zip(ctx.pointer_latest_pos()).is_some_and(|(r, p)| r.contains(p));
                let add = Cmd::AddAttachment { name, content_type, bytes };
                let _ = self.cmd_tx.send(if on_thread { Cmd::InThread { cmd: Box::new(add) } } else { add });
            }
        }
    }

    // -- composer ------------------------------------------------------------

    /// Composer grew (or shrank): emit typing once per throttle window.
    pub fn on_draft_typed(&mut self) {
        if self.draft.trim().is_empty() {
            return;
        }
        if self.typing_active && self.last_typing_emit.elapsed() < TYPE_THROTTLE {
            return;
        }
        self.last_typing_emit = Instant::now();
        self.typing_active = true;
        self.composer_cmd(Cmd::Typing { typing: true });
    }

    /// Keeps the message box with its chat. Called every frame
    /// with the open chat: on a switch the text, reply and files of the old
    /// one are parked and the new one's come back. The text is written to the
    /// config per account, at most every 2 s, so it survives a restart.
    pub fn sync_draft(&mut self, key: &str) {
        let owner = self.store.me().map(|m| m.id);
        // Not signed in yet: drafts are per account, so wait (the box keeps
        // whatever it holds).
        if owner.is_none() {
            return;
        }
        if owner != self.drafts_owner {
            // Another account (or the first frame signed in): its saved drafts.
            // Nothing typed under the previous account carries over.
            if self.drafts_owner.is_some() {
                self.draft.clear();
            }
            self.drafts_owner = owner.clone();
            self.parked.clear();
            let saved = owner
                .as_ref()
                .and_then(|o| dissonance_core::config::Config::load().drafts.get(o).cloned())
                .unwrap_or_default();
            for (k, text) in &saved {
                self.parked.insert(k.clone(), ParkedDraft { text: text.clone(), ..Default::default() });
            }
            self.drafts_saved = saved;
            self.draft_key.clear();
        }
        if key != self.draft_key {
            let had_key = !self.draft_key.is_empty();
            if had_key {
                let parked = ParkedDraft {
                    text: std::mem::take(&mut self.draft),
                    reply: self.store.take_pending_reply(Slot::Chat),
                    files: self.store.take_pending_uploads(Slot::Chat),
                };
                self.parked.insert(std::mem::take(&mut self.draft_key), parked);
            }
            match self.parked.remove(key) {
                Some(p) => {
                    self.draft = p.text;
                    self.store.set_pending_reply(Slot::Chat, p.reply);
                    for f in p.files {
                        self.store.add_pending_upload(Slot::Chat, f);
                    }
                }
                // Nothing parked: an empty box, except the very first chat,
                // which keeps what was put there before (DISSONANCE_DRAFT).
                None if had_key => self.draft.clear(),
                None => {}
            }
            self.draft_key = key.to_string();
            self.save_drafts(true);
        } else {
            self.save_drafts(false);
        }
    }

    /// A command from the message box being drawn: the thread panel's goes to
    /// the thread (`Cmd::InThread`).
    pub fn composer_cmd(&self, cmd: Cmd) {
        let cmd = if self.composer_slot == Slot::Thread { Cmd::InThread { cmd: Box::new(cmd) } } else { cmd };
        let _ = self.cmd_tx.send(cmd);
    }

    /// Draws the thread panel's message box with `draw`: the shared box,
    /// holding the thread's own text (parked like any chat's, so it survives a
    /// restart too) while the chat's waits parked.
    pub fn with_thread_box(&mut self, thread_key: &str, draw: impl FnOnce(&mut Self)) {
        let chat_key = std::mem::take(&mut self.draft_key);
        let chat_text = std::mem::take(&mut self.draft);
        if !chat_key.is_empty() {
            self.parked.insert(chat_key.clone(), ParkedDraft { text: chat_text.clone(), ..Default::default() });
        }
        self.draft = self.parked.remove(thread_key).map(|p| p.text).unwrap_or_default();
        self.draft_key = thread_key.to_string();
        self.composer_slot = Slot::Thread;
        draw(self);
        self.composer_slot = Slot::Chat;
        let text = std::mem::take(&mut self.draft);
        if !text.trim().is_empty() {
            self.parked.insert(thread_key.to_string(), ParkedDraft { text, ..Default::default() });
        }
        self.draft = if chat_key.is_empty() { chat_text } else { self.parked.remove(&chat_key).map(|p| p.text).unwrap_or(chat_text) };
        self.draft_key = chat_key;
    }

    /// Unsent text by chat: the open one and the parked ones.
    fn draft_texts(&self) -> HashMap<String, String> {
        let mut texts: HashMap<String, String> =
            self.parked.iter().filter(|(_, p)| !p.text.trim().is_empty()).map(|(k, p)| (k.clone(), p.text.clone())).collect();
        if !self.draft_key.is_empty() && !self.draft.trim().is_empty() {
            texts.insert(self.draft_key.clone(), self.draft.clone());
        }
        texts
    }

    fn save_drafts(&mut self, now: bool) {
        let Some(owner) = self.drafts_owner.clone() else { return };
        if !now && self.drafts_saved_at.elapsed() < Duration::from_secs(2) {
            return;
        }
        let texts = self.draft_texts();
        if texts == self.drafts_saved {
            return;
        }
        self.drafts_saved_at = Instant::now();
        self.drafts_saved = texts.clone();
        dissonance_core::config::update(|c| {
            if texts.is_empty() {
                c.drafts.remove(&owner);
            } else {
                c.drafts.insert(owner, texts);
            }
        });
    }

    /// Whether a chat other than the open one has unsent text (the pencil in
    /// the channel and DM lists).
    pub fn has_draft(&self, key: &str) -> bool {
        key != self.draft_key && self.parked.get(key).is_some_and(|p| !p.text.trim().is_empty())
    }

    pub fn on_sent(&mut self) {
        self.draft.clear();
        if self.typing_active {
            self.typing_active = false;
            self.composer_cmd(Cmd::Typing { typing: false });
        }
        // A sent draft is gone from the config at once, not up to 2 s later.
        self.save_drafts(true);
    }

    /// The server refused something for going too fast. A refused message's
    /// text comes back to the composer, before anything typed since.
    fn on_limited(&mut self, reason: &str, seconds: u64, returned: Option<String>) {
        if let Some(text) = returned {
            self.draft = if self.draft.trim().is_empty() { text } else { format!("{text}
{}", self.draft) };
        }
        let quiet = self.limit_toast_at.get(reason).is_some_and(|at| at.elapsed() < LIMIT_TOAST_QUIET);
        if quiet {
            return;
        }
        self.limit_toast_at.insert(reason.to_string(), Instant::now());
        if reason == "timed_out" {
            let end = chrono::Utc::now() + chrono::Duration::seconds(seconds as i64);
            let until = crate::views::timeout::end_label(end);
            self.toast_detail(ToastKind::Warning, crate::i18n::t("chat.timedOutTitle"), crate::i18n::tf("chat.timedOutUntil", &[("time", &until)]));
            return;
        }
        let (title, detail) = if reason == "slowmode" { ("chat.slowmodeTitle", "chat.slowmodeWait") } else { ("chat.rateLimitedTitle", "chat.rateLimitedWait") };
        let seconds = seconds.to_string();
        self.toast_detail(ToastKind::Warning, crate::i18n::t(title), crate::i18n::tf(detail, &[("seconds", &seconds)]));
    }

    /// Opens someone's profile card (refetched every time: it's cheap and
    /// mutual friends/servers change).
    pub fn open_profile(&mut self, user_id: &str) {
        self.profile_open = Some(user_id.to_string());
        let _ = self.cmd_tx.send(Cmd::LoadProfile { user_id: user_id.to_string() });
    }

    /// Shows or hides the member list and remembers it for the next launch.
    /// Opens or closes a rail folder, remembered on this device.
    pub fn toggle_rail_folder(&mut self, folder: &str) {
        if !self.rail_open.remove(folder) {
            self.rail_open.insert(folder.to_string());
        }
        let open: Vec<String> = self.rail_open.iter().cloned().collect();
        dissonance_core::config::update(|c| c.layout.rail_open = open);
    }

    pub fn set_members_open(&mut self, open: bool) {
        self.members_open = open;
        dissonance_core::config::update(|c| c.layout.members_open = open);
    }

    pub fn open_invite(&mut self, server_id: &str) {
        self.invite_dialog = Some(InviteDialog {
            server_id: server_id.to_string(),
            search: String::new(),
            sent: Default::default(),
            busy: Default::default(),
            copied_at: None,
            minting: false,
        });
        let _ = self.cmd_tx.send(Cmd::LoadInvites { server_id: server_id.to_string() });
    }

    /// Opens the server settings on `tab` (Profile when allowed, else Roles).
    /// Shows the conversation a clicked notification is about
    /// (`channel:<id>` or `dm:<id>`), over whatever page was open: the
    /// settings pages close as Escape closes them.
    pub fn open_conversation(&mut self, key: &str) {
        let cmd = if let Some(id) = key.strip_prefix("dm:") {
            Cmd::SelectDm { conversation_id: id.to_string() }
        } else if let Some(id) = key.strip_prefix("channel:") {
            let Some(server_id) = self.store.server_of_channel(id) else { return };
            Cmd::SelectServer { server_id, channel_id: Some(id.to_string()) }
        } else {
            return;
        };
        if self.settings_open {
            crate::views::settings::close(self);
        }
        self.server_settings = None;
        self.admin_open = false;
        self.call_view = false;
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn open_server_settings(&mut self, server_id: &str, tab: Option<ServerTab>) {
        use dissonance_core::models::permissions as perm;
        let perms = self.store.my_permissions(server_id);
        let tab = tab.unwrap_or(if perm::has(perms, perm::MANAGE_SERVER) { ServerTab::Profile } else { ServerTab::Roles });
        self.server_settings = Some(ServerSettings {
            server_id: server_id.to_string(),
            tab,
            loaded: false,
            banner: None,
            name: String::new(),
            description: String::new(),
            saving: false,
            role_editor: None,
            role_filter: String::new(),
            member_filter: String::new(),
            member_sort: (false, false),
            member_page: 1,
            new_channel_name: String::new(),
            new_channel_kind: "text".into(),
            new_channel_category: None,
            new_category_name: String::new(),
            pending_role: screen_server_settings().and_then(|(_, _, role)| role),
            emoji_names: HashMap::new(),
            sticker_drafts: HashMap::new(),
            sound_names: HashMap::new(),
            sound_volumes: HashMap::new(),
            sound_emoji_open: None,
            transfer_filter: String::new(),
            transfer_to: None,
            plan_only: false,
        });
        let _ = self.cmd_tx.send(Cmd::LoadServerEmojis { server_id: server_id.to_string() });
        let _ = self.cmd_tx.send(Cmd::LoadServerStickers { server_id: server_id.to_string() });
        let _ = self.cmd_tx.send(Cmd::LoadSounds { server_id: server_id.to_string() });
        let _ = self.cmd_tx.send(Cmd::LoadRoles { server_id: server_id.to_string() });
        // Listing invites 403s without the manage-invites bit (owners hold ALL).
        if perm::has(perms, perm::MANAGE_INVITES) {
            let _ = self.cmd_tx.send(Cmd::LoadInvites { server_id: server_id.to_string() });
        }
        // The hosting plan, where the instance has them: its section, and whether the cover
        // can be changed (docs/hosting-plans.md).
        if self.store.server_detail(server_id).is_some_and(|d| d.plan.is_some()) {
            let _ = self.cmd_tx.send(Cmd::LoadPlan { server_id: server_id.to_string() });
            let _ = self.cmd_tx.send(Cmd::LoadBilling { server_id: server_id.to_string() });
        }
    }

    /// Seconds left before `user_id` can be nudged again (0 = now).
    pub fn nudge_wait(&self, user_id: &str) -> u64 {
        self.nudge_cooldown
            .get(user_id)
            .map(|t| t.saturating_duration_since(Instant::now()).as_secs())
            .unwrap_or(0)
    }

    /// Shows the call view now and keeps it while the join is in flight.
    /// While I'm live, a picture of it for the others' cards: 2 s after it
    /// starts, then every 30 s (web `startLiveThumbnails`); removed when it
    /// ends.
    fn sync_live_thumbnail(&mut self) {
        use dissonance_core::store::ShareState;
        let live = self.store.voice_session().is_some_and(|s| s.screen_share == ShareState::On);
        if !live {
            if self.thumb_since.take().is_some() && self.thumb_sent.take().is_some() {
                let _ = self.cmd_tx.send(Cmd::ClearLiveThumbnail);
            }
            return;
        }
        let since = *self.thumb_since.get_or_insert_with(Instant::now);
        let due = match self.thumb_sent {
            None => since.elapsed() >= Duration::from_secs(2),
            Some(at) => at.elapsed() >= Duration::from_secs(30),
        };
        if !due {
            return;
        }
        let Some(tile) = self.store.video.tiles().into_iter().find(|t| t.id == "local:screen") else { return };
        self.thumb_sent = Some(Instant::now());
        // Off the UI thread: scaling and JPEG take a moment on a big screen.
        let tx = self.cmd_tx.clone();
        std::thread::spawn(move || {
            if let Some(jpeg) = live_jpeg(tile.width, tile.height, &tile.rgba) {
                let _ = tx.send(Cmd::SendLiveThumbnail { jpeg });
            }
        });
    }

    /// `user_id`'s live picture as a texture (fetched every 30 s while
    /// shown), or `None` while there's none yet.
    pub fn live_thumbnail(&mut self, ctx: &Context, channel_id: &str, user_id: &str) -> Option<egui::TextureHandle> {
        let entry = self.store.live_thumb(user_id);
        if entry.as_ref().is_none_or(|(asked, _)| asked.elapsed() >= Duration::from_secs(30)) {
            let _ = self.cmd_tx.send(Cmd::LoadLiveThumbnail { channel_id: channel_id.to_string(), user_id: user_id.to_string() });
        }
        ctx.request_repaint_after(Duration::from_secs(5));
        let jpeg = entry.and_then(|(_, img)| img)?;
        let addr = Arc::as_ptr(&jpeg) as usize;
        if let Some((a, tex)) = self.live_thumb_tex.get(user_id) {
            if *a == addr {
                return Some(tex.clone());
            }
        }
        let img = image::load_from_memory(&jpeg).ok()?.to_rgba8();
        let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
        let tex = ctx.load_texture(format!("live-thumb:{user_id}"), ci, egui::TextureOptions::LINEAR);
        self.live_thumb_tex.insert(user_id.to_string(), (addr, tex.clone()));
        Some(tex)
    }

    /// A game picture as a texture (`key` names it in the store): asked for
    /// once; one the server doesn't have is asked again after 5 minutes.
    pub fn game_art(
        &mut self,
        ctx: &Context,
        key: &str,
        source: impl FnOnce() -> dissonance_core::cmd::GameArtSource,
    ) -> Option<egui::TextureHandle> {
        let entry = self.store.game_art(key);
        let ask = entry.as_ref().is_none_or(|(asked, img)| img.is_none() && asked.elapsed() >= Duration::from_secs(300));
        if ask {
            let _ = self.cmd_tx.send(Cmd::LoadGameArt { key: key.to_string(), source: source() });
        }
        let bytes = entry.and_then(|(_, img)| img)?;
        let addr = Arc::as_ptr(&bytes) as usize;
        if let Some((a, tex)) = self.game_art_tex.get(key) {
            if *a == addr {
                return Some(tex.clone());
            }
        }
        let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
        let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
        let tex = ctx.load_texture(format!("game-art:{key}"), ci, egui::TextureOptions::LINEAR);
        self.game_art_tex.insert(key.to_string(), (addr, tex.clone()));
        Some(tex)
    }

    /// The pictures of `user_id`'s game: the icon their app sent and the
    /// Steam cover (web `VoiceGameBadge`).
    pub fn game_pictures(
        &mut self,
        ctx: &Context,
        user_id: &str,
        game: &dissonance_core::models::PresenceGame,
    ) -> crate::views::game_card::Art {
        use dissonance_core::cmd::GameArtSource;
        let icon = if game.icon == Some(true) {
            let key = format!("icon:{}:{}", user_id.to_lowercase(), game.game.to_lowercase());
            self.game_art(ctx, &key, || GameArtSource::Icon { user_id: user_id.to_string(), game: game.game.clone() })
        } else {
            None
        };
        let cover = game
            .steam_app_id
            .and_then(|id| self.game_art(ctx, &format!("steam:{id}"), || GameArtSource::SteamCover { app_id: id }));
        crate::views::game_card::Art { icon, cover }
    }

    pub fn open_call_view(&mut self) {
        self.call_view = true;
        self.call_join_pending = true;
    }

    /// True once /api/me returned a user (drives login vs main layout).
    pub fn signed_in(&self) -> bool {
        matches!(self.store.conn(), ConnState::Online)
            || (self.store.me().is_some()
                && !matches!(self.store.conn(), ConnState::Offline))
    }
}

/// Screenshot runs: `DISSONANCE_SCREEN=server-settings:<id>[:<tab>[:<role id>[:display|permissions|members]]]`
/// with tab one of profile|welcome|channels|members|roles|invites|bans|automod|emojis|stickers|soundboard.
pub fn screen_server_settings() -> Option<(String, Option<ServerTab>, Option<(String, Option<RoleTab>)>)> {
    let v = std::env::var("DISSONANCE_SCREEN").ok()?;
    let rest = v.strip_prefix("server-settings:")?;
    let parts: Vec<&str> = rest.split(':').collect();
    let id = parts.first()?.to_string();
    let tab = match parts.get(1).copied() {
        Some("profile") => Some(ServerTab::Profile),
        Some("channels") => Some(ServerTab::Channels),
        Some("welcome") => Some(ServerTab::Welcome),
        Some("members") => Some(ServerTab::Members),
        Some("roles") => Some(ServerTab::Roles),
        Some("invites") => Some(ServerTab::Invites),
        Some("bans") => Some(ServerTab::Bans),
        Some("automod") => Some(ServerTab::AutoMod),
        Some("emojis") => Some(ServerTab::Emojis),
        Some("stickers") => Some(ServerTab::Stickers),
        Some("soundboard") => Some(ServerTab::Soundboard),
        Some("plan") => Some(ServerTab::Plan),
        Some("danger") => Some(ServerTab::Danger),
        _ => None,
    };
    let role_tab = match parts.get(3).copied() {
        Some("display") => Some(RoleTab::Display),
        Some("permissions") => Some(RoleTab::Permissions),
        Some("members") => Some(RoleTab::Members),
        _ => None,
    };
    let role = parts.get(2).map(|r| (r.to_string(), role_tab));
    Some((id, tab, role))
}

/// A squiggle for screenshot runs of the drawing overlay.
pub fn demo_stroke() -> dissonance_core::models::Stroke {
    use dissonance_core::models::{DrawPoint, Stroke};
    let points = (0..40)
        .map(|i| {
            let t = i as f32 / 39.0;
            DrawPoint { x: 0.25 + t * 0.5, y: 0.5 + (t * std::f32::consts::TAU).sin() * 0.12 }
        })
        .collect();
    Stroke { id: "demo".into(), points, color: "#f23f43".into(), width: 3.0, is_laser: false, created_at: dissonance_core::store::unix_ms(), author: String::new(), live: false }
}

/// `DISSONANCE_SCREEN == name` (screenshot runs).
fn screen_is(name: &str) -> bool {
    std::env::var("DISSONANCE_SCREEN").is_ok_and(|v| v == name)
}

fn read_dropped(file: &egui::DroppedFile) -> Option<(String, Vec<u8>)> {
    if let Some(bytes) = &file.bytes {
        return Some((dropped_name(file), bytes.to_vec()));
    }
    let path = file.path.as_ref()?;
    let bytes = std::fs::read(path).ok()?;
    Some((dropped_name(file), bytes))
}

/// A dropped file's name. egui-winit only fills `path` for a file dropped from the
/// desktop and leaves `name` empty: without the name taken from the path, the file
/// had no type (no thumbnail) and its upload failed.
fn dropped_name(file: &egui::DroppedFile) -> String {
    if !file.name.is_empty() {
        return file.name.clone();
    }
    file.path
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "file".to_string())
}

#[cfg(test)]
mod dropped_tests {
    use super::*;

    #[test]
    fn a_file_dropped_from_the_desktop_takes_its_name_from_the_path() {
        let file = egui::DroppedFile { path: Some(std::path::PathBuf::from("pictures").join("cat.png")), ..Default::default() };
        assert_eq!(dropped_name(&file), "cat.png");
        assert_eq!(crate::views::chat::guess_mime(&dropped_name(&file)).as_deref(), Some("image/png"));
    }

    #[test]
    fn a_name_given_by_the_platform_is_kept() {
        let file = egui::DroppedFile { name: "web.gif".into(), path: Some("x.png".into()), ..Default::default() };
        assert_eq!(dropped_name(&file), "web.gif");
    }
}

impl eframe::App for DissonanceApp {
    /// Nothing behind what is drawn: the overlay's window is see-through where it draws
    /// nothing. (One color for every window; the others cover theirs with panels.)
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn raw_input_hook(&mut self, _ctx: &Context, raw_input: &mut egui::RawInput) {
        // Screenshot runs: `DISSONANCE_POINTER` input.
        if let Some(shot) = self.shot.as_mut() {
            shot.inject(raw_input);
        }
    }

    /// eframe has just saved the window's size: not a minimized one.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.window_guard.save(storage);
    }

    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        crate::perf::tick(ctx, frame);
        self.window_guard.frame(ctx);
        crate::image_budget::sweep(ctx);
        // Before every other panel, so the page starts below it.
        crate::titlebar::show(ctx);
        self.desktop_shell(ctx, frame);
        // The overlay over games: its windows are declared here and then paint by themselves.
        let core = |store: &Arc<Store>, cmd_tx: &dissonance_core::CmdTx| crate::game_overlay::Core { store: store.clone(), cmd_tx: cmd_tx.clone() };
        let cores = std::iter::once(core(&self.store, &self.cmd_tx)).chain(self.federation.parked.iter().map(|p| core(&p.store, &p.cmd_tx))).collect();
        self.game_overlay.declare(ctx, cores);
        self.pump_events(ctx);
        self.federation_tick();
        self.announce_update();
        self.sync_focus(ctx);
        self.sync_drops(ctx);
        // A message in a script whose font isn't loaded (Japanese in a Portuguese
        // app, the faces of /tableflip): load every script's font, once.
        if !self.fonts_all_scripts && crate::theme::WANT_ALL_SCRIPTS.load(std::sync::atomic::Ordering::Relaxed) {
            self.fonts_all_scripts = true;
            crate::theme::install_fonts_with(ctx, crate::i18n::current(), true);
        }
        // Push-to-talk and the call's shortcuts, where only the window sees keys.
        crate::views::keybind::report_window_keys(self, ctx);
        // Leaving the chat stops its audio, as the web's player goes with the page.
        if let Some(st) = self.store.player.state() {
            if self.store.active_topic_key().unwrap_or_default() != st.chat || !self.signed_in() {
                self.store.player.stop();
            }
        }

        let signed_in = self.signed_in();
        // Like the web's landing, the start page is always dark: whatever theme
        // or accent the user picked applies once signed in.
        if self.start_pinned == signed_in {
            self.start_pinned = !signed_in;
            let mut look = self.appearance.clone();
            if self.start_pinned {
                look.theme = "dark".into();
                look.accent = None;
            }
            crate::theme::apply(ctx, &self.theme_lib, &look);
        }
        if signed_in {
            crate::ui::paint(self, ctx);
        } else {
            crate::start::page(self, ctx);
        }
        crate::views::alarms::ringing(ctx);
        crate::views::toasts(self, ctx);
        self.toasts.retain(Toast::alive);
        // Everything is painted: emoji in ordinary text become pictures (`emoji_text`).
        crate::emoji_text::paint_pictures(ctx);
        let select = self.shot.as_mut().and_then(|shot| shot.take_select(&self.store));
        if let Some(cmd) = select {
            let cmd = match cmd {
                // Demo stroke: on our own share, with the pen out.
                Cmd::VoiceDraw { target, stroke } if target.is_empty() => {
                    self.focused_tile = Some("local:screen".into());
                    self.draw_tool = DrawTool::Pen;
                    let me = self.store.me().map(|m| m.id).unwrap_or_default();
                    self.draw_target = Some(me.clone());
                    Cmd::VoiceDraw { target: me, stroke }
                }
                other => other,
            };
            match &cmd {
                // `live:` stays on the chat to show the floating live.
                Cmd::VoiceJoin { .. } if !std::env::var("DISSONANCE_SCREEN").is_ok_and(|v| v.starts_with("live:")) => {
                    self.open_call_view()
                }
                Cmd::LoadRoles { server_id } => {
                    let moderator = std::env::var("DISSONANCE_SCREEN").is_ok_and(|v| v.starts_with("moderator:"));
                    let tab = if moderator { Some(ServerTab::Members) } else { screen_server_settings().and_then(|(_, t, _)| t) };
                    self.open_server_settings(server_id, tab);
                    return;
                }
                // `open` sends the load itself.
                Cmd::LoadMemberOverview { server_id, user_id } => {
                    crate::views::moderation::open(self, server_id, user_id);
                    if std::env::var("DISSONANCE_SCREEN").is_ok_and(|v| v.ends_with(":messages")) {
                        crate::views::moderation::open_messages(self);
                    }
                    return;
                }
                Cmd::LoadProfile { user_id } => self.profile_open = Some(user_id.clone()),
                // `open_invite` sends the load itself.
                Cmd::LoadInvites { server_id } => {
                    self.open_invite(server_id);
                    return;
                }
                _ => {}
            }
            let _ = self.cmd_tx.send(cmd);
        }
        if let Some(shot) = self.shot.as_mut() {
            shot.tick(ctx);
        }
    }

    // On exit the process simply ends: the WS dies with it and the OS
    // credential store keeps the token, so the next launch silently
    // re-authenticates. (`Cmd::Logout` here would also end the *server*
    // session, which the user did not ask for.)
}

/// One remote video's reported size (see [`DissonanceApp::tile_shown`]).
struct ShownTile {
    /// Biggest height any view painted it at, this frame (physical px).
    height: u32,
    frame: u64,
    /// Bucket already sent to the core (2 high, 1 medium, 0 low).
    sent: u8,
    /// A smaller bucket must hold this long before we downgrade — two
    /// surfaces showing the same video at different sizes must not flap.
    candidate: (u8, Instant),
}

fn quality_bucket(px: u32) -> u8 {
    match px {
        h if h >= 340 => 2,
        h if h >= 170 => 1,
        _ => 0,
    }
}

/// Screenshots: `DISSONANCE_TOAST=kind:title[:description[>key]]|…` starts with
/// those toasts showing (and keeps them up long enough to capture). `>key` puts a key
/// with that label under the description (it opens the calendar, like a reminder's).
fn screenshot_toasts() -> Vec<Toast> {
    let Ok(spec) = std::env::var("DISSONANCE_TOAST") else { return Vec::new() };
    spec.split('|')
        .filter_map(|part| {
            let (kind, rest) = part.split_once(':')?;
            let (message, detail) = match rest.split_once(':') {
                Some((title, detail)) => (title, Some(detail.to_string())),
                None => (rest, None),
            };
            let (detail, key) = match detail.as_deref().and_then(|d| d.split_once('>')) {
                Some((detail, key)) => (Some(detail.to_string()), Some(key.to_string())),
                None => (detail, None),
            };
            let kind = match kind {
                "success" => ToastKind::Success,
                "warning" => ToastKind::Warning,
                "error" => ToastKind::Error,
                _ => ToastKind::Info,
            };
            // Born a while ago: a capture shows them settled, not half way in.
            let born = Instant::now().checked_sub(Duration::from_secs(5)).unwrap_or_else(Instant::now);
            let action = key.map(|label| (label, ToastAction::OpenCalendar(String::new())));
            Some(Toast { kind, message: message.to_string(), detail, born, until: Instant::now() + Duration::from_secs(120), action })
        })
        .collect()
}

/// A live's picture (web `capture`): at most 480 px wide, JPEG at 65%.
fn live_jpeg(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec())?;
    let w = width.min(480);
    let h = ((w as u64 * height as u64) / width.max(1) as u64).max(1) as u32;
    let small = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
    let rgb = image::DynamicImage::ImageRgba8(small).to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 65).encode_image(&rgb).ok()?;
    Some(out)
}
