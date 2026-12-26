//! Commands flow UI → core; CoreEvents flow core → UI.

pub use tokio::sync::mpsc::UnboundedReceiver as CoreEventRx;
pub use tokio::sync::mpsc::UnboundedSender as CmdTx;

/// What the admin BI shows: local days `from..=to` (`YYYY-MM-DD`) and, optionally, one server.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AnalyticsFilters {
    pub from: String,
    pub to: String,
    pub server_id: Option<String>,
}

impl std::fmt::Debug for Cmd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(<&'static str>::from(self))
    }
}

/// What the UI asks of the core.
///
/// A command carries what the person typed: message text, passwords, the recovery key of the
/// encrypted backup, a channel's passphrase. So its `Debug` is written by hand, below, and
/// prints the name of the variant and nothing of what is inside. A command can be put in a
/// log line or a panic message without thinking twice; never derive `Debug` here again.
#[derive(Clone, strum::IntoStaticStr)]
pub enum Cmd {
    /// Authenticate with a base URL + session token, fetch /api/me, servers,
    /// DMs and start the Channels session.
    Authenticate { base_url: String, token: String },
    Logout,
    /// Retry the current session (network drop).
    Reconnect,
    SelectServer { server_id: String, channel_id: Option<String> },
    /// Fetch a server's detail (channels, roles) without opening it: Active
    /// now names the voice rooms of servers not opened yet.
    LoadServerDetail { server_id: String },
    SelectHome,
    SelectDm { conversation_id: String },
    /// Turns end-to-end encryption on in a conversation (docs/e2ee.md). One way.
    EnableEncryption { conversation_id: String },
    RefreshActive,
    /// Older page for the active conversation.
    LoadOlder,
    Send { text: String },
    /// A clip of a live (`replay`), posted in a text channel with `text`, then its file deleted.
    SendClip { channel_id: String, channel_name: String, path: std::path::PathBuf, text: String },
    Typing { typing: bool },
    DeleteMessage { msg_id: String },
    EditMessage { msg_id: String, content: String },
    React { msg_id: String, emoji: String, added: bool },
    ReplyTo { msg_id: Option<String> },
    AddAttachment { name: String, content_type: Option<String>, bytes: Vec<u8> },
    SetStatus { status: String },
    UpdateProfile {
        display_name: Option<String>,
        bio: Option<String>,
        avatar_url: Option<String>,
        banner_color: Option<String>,
    },
    SetShowGameActivity { value: bool },
    /// WoW Forever's status in the rail (opt-in).
    SetShowWowStatus { value: bool },
    /// Ask WoW Forever's status again (`Store::wow_status_due`).
    LoadWowStatus,
    RefreshActivityBadges,
    /// Open (or preview) an invite code.
    JoinServer { code: String },
    /// Join a voice channel (fetches the token, then connects via LiveKit).
    VoiceJoin { channel_id: String },
    /// Disconnect from the current LiveKit room.
    VoiceLeave,
    /// Call the friend of a direct conversation (`answer`: answer their call instead), with the
    /// camera on once it is up when `video` (`crate::dm_call`).
    CallFriend { conversation_id: String, video: bool, answer: bool },
    /// Say no to a call ringing for me.
    DeclineCall { conversation_id: String },
    /// Mute/unmute our mic in the current room.
    VoiceMute { muted: bool },
    /// Share a screen/window (`None` stops sharing).
    VoiceScreenShare { source: Option<crate::media::ShareSource> },
    /// Send a line to the in-call chat (LiveKit text stream).
    VoiceChat { text: String },
    /// Stream a file to everyone in the call.
    VoiceSendFile { path: std::path::PathBuf },
    /// Start the loopback + PKCE browser sign-in against `base_url`.
    BrowserSignIn { base_url: String },
    /// Abandon an in-flight browser sign-in.
    CancelSignIn,
    /// Username + password sign-in.
    PasswordLogin { base_url: String, username: String, password: String },
    /// Sign-in, step two: the code for the `challenge` of `CoreEvent::LoginTwoFactor`
    /// (the authenticator app's, or a backup code) or of `CoreEvent::LoginDeviceCode`
    /// (the one e-mailed for a new device; then `trust_device` is set, and the secret
    /// the server answers with is kept for `username`).
    PasswordLoginVerify { base_url: String, challenge: String, code: String, username: String, trust_device: bool },
    /// Two-factor sign-in settings; answers come as `CoreEvent::TwoFactor`.
    LoadTwoFactor,
    /// Starts turning it on (`password`: none first, for accounts with only Google).
    TwoFactorSetup { password: Option<String> },
    /// Finishes turning it on with the app's first code.
    TwoFactorEnable { code: String },
    TwoFactorDisable { code: String },
    /// New backup codes (the old ones stop working).
    TwoFactorNewCodes { code: String },
    /// Settings › Sessions: the list (`CoreEvent::SessionsLoaded`), sign one out
    /// (`name` for the toast), sign out every other.
    LoadSessions,
    /// Threads. Open one beside its channel (history + its topic), close it.
    OpenThread { thread_id: String },
    CloseThread,
    /// Start a thread from a message of the active channel; it opens.
    StartThread { message_id: String, name: String },
    /// The open thread: rename, archive / unarchive, delete, follow / unfollow.
    RenameThread { name: String },
    ArchiveThread { archived: bool },
    DeleteThread,
    FollowThread { follow: bool },
    /// The active channel's threads (header list).
    LoadThreads,
    /// A message command (send, typing, edit, delete, react, older) for the open
    /// thread instead of the active chat.
    InThread { cmd: Box<Cmd> },
    /// The chat the overlay shows ("channel:<id>" or "dm:<id>"), kept live next to the one
    /// open in the app; None when it closes.
    OverlayChat { key: Option<String> },
    /// Sends `text` to a chat that isn't the open one (the overlay's).
    SendTo { key: String, text: String },
    /// Block or unblock `user_id` (`name` for the toast).
    SetBlocked { user_id: String, name: String, blocked: bool },
    SignOutSession { id: String, name: String },
    SignOutOtherSessions,
    /// Create a password account (invite code when the server wants one).
    Register {
        base_url: String,
        username: String,
        email: String,
        password: String,
        password_confirmation: String,
        display_name: Option<String>,
        invite_code: Option<String>,
    },
    /// "Forgot my password": mail a link to `email`; answered by
    /// `CoreEvent::ForgotResult`.
    PasswordForgot { base_url: String, email: String },
    /// Admin: mint an account invite (`max_uses`, `expires_in_hours`, an
    /// optional note saying who it is for).
    CreateAccountInvite { max_uses: u32, expires_in_hours: u32, note: Option<String> },
    /// Custom emoji: every one I can use (all my servers).
    LoadUsableEmojis,
    /// GIF picker: which provider searches (once per session).
    LoadGifStatus,
    LoadGifFavorites,
    /// Trending (empty query) or a search; `next` loads the following page.
    GifBrowse { query: String, next: Option<String> },
    LoadServerGifs { server_id: String, query: String },
    AddGifFavorite { gif: crate::models::Gif },
    RemoveGifFavorite { id: String },
    /// Fresh signed links for private attachments about to expire or refused (attachment_links).
    RefreshAttachmentLinks { urls: Vec<String> },
    /// The safety numbers of an encrypted conversation with each other person in it
    /// (`Store::safety_numbers`).
    LoadSafetyNumbers { conversation_id: String },
    /// The person compared the safety number with `user` and it matched (`verified`), or
    /// takes that back. The numbers are loaded again.
    VerifySafetyNumber { conversation_id: String, user: String, verified: bool },
    /// The backup of encrypted messages (docs/e2ee.md §15): where it stands
    /// (`Store::backup`), turn it on (the recovery key: `Store::take_recovery_key`), a new
    /// recovery key, open it with the key the person typed, turn it off.
    LoadBackup,
    EnableBackup,
    NewRecoveryKey,
    OpenBackup { recovery_key: String },
    DisableBackup,
    /// Downloads and decrypts a file of an encrypted message, to show it
    /// (`Store::encrypted_file`). `url` is absolute. Sent once per file: after
    /// `Store::want_encrypted_file` said yes.
    OpenEncryptedFile { url: String, file: crate::models::SealedFile },
    /// The same, then saves the file in the downloads folder under `name`.
    SaveEncryptedFile { url: String, file: crate::models::SealedFile, name: String },
    /// Upload an animated image straight into the favorites.
    UploadGifFavorite { file_name: String, bytes: Vec<u8> },
    /// One server's custom emoji (its settings page).
    LoadServerEmojis { server_id: String },
    /// Uploads `bytes` (`file_name` gives the type) and adds it as `name`
    /// (answered by `EmojiSaved`).
    CreateEmoji { server_id: String, name: String, file_name: String, bytes: Vec<u8> },
    RenameEmoji { server_id: String, emoji_id: String, name: String },
    DeleteEmoji { server_id: String, emoji_id: String },
    LoadUsableStickers,
    LoadServerStickers { server_id: String },
    /// Upload an image and add it as a sticker (answered by `StickerSaved`).
    CreateSticker { server_id: String, name: String, file_name: String, bytes: Vec<u8> },
    /// Name, emoji or description; `None` keeps the field.
    UpdateSticker { server_id: String, sticker_id: String, name: Option<String>, emoji: Option<String>, description: Option<String> },
    DeleteSticker { server_id: String, sticker_id: String },
    /// Soundboard of `server_id` (answered by `SoundsLoaded`).
    LoadSounds { server_id: String },
    /// Play a sound to everyone in the call (backend checks + counts it first).
    PlaySound { server_id: String, sound_id: String },
    /// Hear a sound yourself only (even while deafened); needs to be in a call.
    PreviewSound { url: String, volume: f32 },
    /// Stop the sound heard alone.
    StopPreview,
    /// Play an audio attachment in the chat (`url` in full; `chat`: the topic it's in).
    PlayAudio { url: String, chat: String },
    /// Play a video attachment in the chat (`url` in full; `chat`: the topic it's in).
    /// Without the video helper it opens in the system's player instead.
    PlayVideo { url: String, chat: String },
    /// Open a video attachment in the system's player.
    OpenVideo { url: String },
    /// Hear decoded samples yourself only (the add-sound trimmer).
    PreviewSamples { samples: std::sync::Arc<Vec<i16>>, volume: f32 },
    /// Upload `wav` (48 kHz mono) and add it to the soundboard.
    CreateSound { server_id: String, name: String, emoji: Option<String>, volume: f32, wav: Vec<u8> },
    DeleteSound { server_id: String, sound_id: String },
    /// Changes a sound's name, emoji or volume (`None` = keep; emoji
    /// `Some(None)` clears it). The file never changes.
    UpdateSound { server_id: String, sound_id: String, name: Option<String>, emoji: Option<Option<String>>, volume: Option<f32> },
    /// Admin: list every account invite (answered by `AccountInvites`).
    LoadAccountInvites,
    /// Admin: revoke an account invite by id.
    DeleteAccountInvite { id: String },
    /// Start/stop a standalone mic test (opens the input device and feeds
    /// the level meter without joining a call; ignored while in one).
    MicTest { on: bool },
    /// Probe `{url}/health` for the start page.
    CheckServer { url: String },
    /// Set (`Some`) or clear (`None`) a voice channel's E2EE passphrase.
    SetChannelKey { channel_id: String, passphrase: Option<String> },
    /// Deafen/undeafen in the current room.
    VoiceDeafen { deafened: bool },
    /// Replace audio settings (persisted; applied live).
    SetAudioConfig { config: crate::config::AudioConfig },
    /// My app sounds (`crate::cues`): the app shows them at once (`Store::set_app_sounds`),
    /// this saves them to the account.
    SetSoundSettings { settings: crate::cues::SoundSettings },
    /// Adds a sound of mine from a file's bytes (checked by the app first).
    AddAppSound { name: String, bytes: Vec<u8> },
    RenameAppSound { id: String, name: String },
    DeleteAppSound { id: String },
    /// A profile file's sounds (`crate::profile::Sounds`): its own files go to the account
    /// again and its settings follow them (`crate::profile::sound_settings`).
    ImportSounds { sounds: crate::profile::Sounds },
    /// A second launch asks for the window: answered by `CoreEvent::ShowWindow`.
    ShowWindow,
    /// Screen share quality / frame rate / sound; applies to a running live.
    SetLiveSettings { settings: crate::config::LiveSettings },
    /// Change the mic encoding profile (persisted; applied live).
    SetVoiceQuality { quality: crate::config::VoiceQuality },
    /// Camera on (`device` None = default) / off.
    VoiceCamera { enabled: bool, device: Option<crate::media::CameraDevice> },
    /// How big (physical px) a remote video is on screen right now; the
    /// matching simulcast layer is requested from the server.
    VideoShown { sid: String, height: u32 },
    /// Composer attachment state (upload happens at send time).
    /// Watch or stop watching someone's live in the call (web
    /// "Assistir live" / "Parar de assistir").
    WatchLive { user_id: String, watch: bool },
    /// Admin: a page of the user list (`after` None: the first, for a new `query`).
    AdminUsersPage { query: String, after: Option<String> },
    /// Controle remoto (`remote_control`).
    Control(ControlCmd),
    /// Cast `sharer_id`'s live in this call to the TV `device_id` (one of
    /// `Store::cast().devices`); `crate::cast`.
    CastStart { device_id: String, sharer_id: String },
    /// End the cast (the Receiver on the TV closes too).
    CastStop,
    /// My live's picture (a JPEG) for the others' cards.
    SendLiveThumbnail { jpeg: Vec<u8> },
    /// My live ended: remove its picture.
    ClearLiveThumbnail,
    /// Fetch `user_id`'s live picture in `channel_id` (into the store).
    LoadLiveThumbnail { channel_id: String, user_id: String },
    /// Fetch a game picture (into the store, under `key`).
    LoadGameArt { key: String, source: GameArtSource },
    /// Drops the composer's `index`th file.
    RemoveAttachment { index: usize },
    /// Marks the composer's `index`th file as a spoiler, or takes the mark off.
    ToggleSpoiler { index: usize },
    /// Refetch friends + pending requests.
    LoadFriends,
    /// `target`: email, username or user id.
    SendFriendRequest { target: String },
    AcceptFriendRequest { id: String },
    /// Declines an incoming request or cancels one we sent.
    DeclineFriendRequest { id: String },
    RemoveFriend { user_id: String },
    Nudge { user_id: String },
    /// Open (creating if needed) the DM with a user and select it.
    OpenDm { user_id: String },
    LoadProfile { user_id: String },
    /// Read `user_id`'s WoW character from the Armory (`character_key` from
    /// the profile list, none: the most recent) into `Store::armory`.
    LoadWowArmory { user_id: String, character_key: Option<String>, locale: String },
    /// `trial`: start with the trial of the paid plan, where the instance offers one
    /// (`None` elsewhere; docs/hosting-plans.md).
    CreateServer { name: String, trial: Option<bool> },
    /// The server's hosting plan, limits and usage into `Store::plan` (docs/hosting-plans.md).
    LoadPlan { server_id: String },
    /// What is on sale for the server and who pays for its seats, into `Store::billing`.
    LoadBilling { server_id: String },
    /// Starts a purchase of seats (`cycle`: "monthly" or "yearly"). Answered by
    /// `CoreEvent::CheckoutStarted`, with the page to pay on, or `CheckoutFailed`.
    StartCheckout { server_id: String, cycle: String, seats: u64 },
    /// Asks the server whether a checkout was paid; answered by `CoreEvent::PaymentChecked`.
    /// `quiet`: asked by the app on its own (one try, and nothing is said while unpaid).
    ConfirmPayment { server_id: String, subscription_id: String, quiet: bool },
    /// Stops the renewal of a subscription I pay.
    CancelSubscription { server_id: String, subscription_id: String },
    LoadInvites { server_id: String },
    CreateInvite { server_id: String },
    DeleteInvite { server_id: String, code: String },
    /// Server-wide message search; `before` pages (last hit id).
    Search { server_id: String, query: crate::models::SearchQuery, before: Option<String> },
    LeaveServer { server_id: String },
    DeleteServer { server_id: String },
    /// Pass the server to `user_id` (`name` is for the toast).
    TransferServer { server_id: String, user_id: String, name: String },
    /// Send one DM to a user without opening the conversation (invites).
    DmUser { user_id: String, text: String },
    /// Server profile. `icon`: `None` keeps it, `Some(None)` removes it.
    /// `banner`: `Some(None)` goes back to the default cover.
    UpdateServer {
        server_id: String,
        name: Option<String>,
        description: Option<String>,
        icon: Option<Option<String>>,
        banner: Option<Option<(String, String)>>,
    },
    /// Guests of other instances may join by invite (docs/federation.md section 7).
    SetServerAllowGuests { server_id: String, value: bool },
    /// Upload an image and make it the server icon.
    UploadServerIcon { server_id: String, name: String, content_type: Option<String>, bytes: Vec<u8> },
    /// `open`: once created, ask the app to open it ([`CoreEvent::OpenChannel`]).
    CreateChannel { server_id: String, name: String, kind: String, category_id: Option<String>, topic: Option<String>, open: bool },
    /// `topic`: `Some(None)` clears it.
    /// `slowmode`: seconds between messages (0 turns it off), when changed.
    UpdateChannel { server_id: String, channel_id: String, name: Option<String>, topic: Option<Option<String>>, slowmode: Option<u64> },
    DeleteChannel { server_id: String, channel_id: String },
    CreateCategory { server_id: String, name: String },
    /// Roles with member counts (the server detail has none).
    LoadRoles { server_id: String },
    CreateRole { server_id: String },
    /// One of the suggested roles (`permissions::SUGGESTIONS`), named in the
    /// viewer's language; stays on the list instead of opening the editor.
    CreateSuggestedRole { server_id: String, name: String, color: String, permissions: i64 },
    /// `color`: `Some(None)` clears it. Only `permissions` for @everyone.
    UpdateRole { server_id: String, role_id: String, name: Option<String>, color: Option<Option<String>>, hoist: Option<bool>, permissions: Option<i64> },
    DeleteRole { server_id: String, role_id: String },
    /// Top to bottom.
    ReorderRoles { server_id: String, role_ids: Vec<String> },
    /// A search hit was clicked: open its channel, or, when it's a thread
    /// (not one of the server's channels), its channel with the thread beside it.
    OpenSearchHit { server_id: String, channel_id: String },
    /// Saves my server rail: shown at once, put back if saving fails.
    SetRail { items: Vec<crate::models::RailItem> },
    SetMemberRole { server_id: String, user_id: String, role_id: String, add: bool },
    /// Moderator view of a member (answered by `MemberOverviewLoaded`).
    LoadMemberOverview { server_id: String, user_id: String },
    /// A page of a member's messages (answered by `MemberMessagesLoaded`).
    LoadMemberMessages { server_id: String, user_id: String, before: Option<String>, query: String },
    /// Where welcome messages go (`None` = the default channel).
    SetWelcomeChannel { server_id: String, channel_id: Option<String> },
    /// Remove a member from the server (needs `MANAGE_MEMBERS`).
    KickMember { server_id: String, user_id: String },
    /// Moderator: silence `user_id` in this server's calls for everyone
    /// (`muted: false` undoes it). `name` is only for the toast.
    SetMemberVoiceMute { server_id: String, user_id: String, name: String, muted: bool },
    /// Moderator: throw `user_id` out of the voice channel they are in.
    DisconnectMemberVoice { server_id: String, user_id: String, name: String },
    /// Moderator: move `user_id` to another voice channel of the server
    /// (`name`, `channel_name`: for the toast).
    MoveMemberVoice { server_id: String, user_id: String, name: String, channel_id: String, channel_name: String },
    /// Remove a member and keep them out for good (needs `MANAGE_MEMBERS`),
    /// with an optional reason for the list of bans.
    BanMember { server_id: String, user_id: String, reason: Option<String> },
    /// The server's list of bans (into the store; `BansLoaded`).
    LoadBans { server_id: String },
    /// Assisted moderation's settings and count (into the store).
    LoadAutoMod { server_id: String },
    /// Turn assisted moderation on or off, or set its banned words.
    UpdateAutoMod { server_id: String, enabled: Option<bool>, words: Option<Vec<String>> },
    /// The review queue: open flags, or the last reviewed (`closed`).
    LoadModFlags { server_id: String, closed: bool },
    /// A moderator's decision on a flag (`toast`: what to say when it's done).
    ResolveFlag { server_id: String, flag_id: String, action: String, toast: String },
    /// Lift a ban (`name` is for the toast).
    Unban { server_id: String, user_id: String, name: String },
    /// Time a member out for `seconds`, or lift it with 0 (`name` and `label`,
    /// the length as shown, are for the toast).
    TimeoutMember { server_id: String, user_id: String, name: String, seconds: u64, label: String },
    /// Pin/unpin a message of the active conversation (socket push).
    PinMessage { msg_id: String, pinned: bool },
    /// The author removes the link previews of their message.
    SuppressEmbeds { msg_id: String },
    LoadPolls { channel_id: String },
    LoadPoll { poll_id: String },
    /// `announce`: also post `[POLL:<id>] title` in the conversation (text
    /// channels and DMs; polls channels don't take messages).
    CreatePoll {
        scope: String,
        channel_id: String,
        title: String,
        /// Each option's text, and its moment (RFC 3339) when it is one: a date poll.
        options: Vec<(String, Option<String>)>,
        allow_suggestions: bool,
        multiple_choice: bool,
        allow_comments: bool,
        expires_at: Option<String>,
        announce: bool,
    },
    VotePoll { poll_id: String, option_id: String },
    /// "Não vou mais" (`attend: false`) or back in it, for an event of my calendar.
    CalendarGoing { event_id: String, attend: bool },
    /// The author cancels the event for everyone.
    CalendarCancel { event_id: String },
    /// A new event of mine (`starts_at` RFC 3339), inviting `invitees` (and all of `server`):
    /// `CoreEvent::CalendarCreated`.
    CalendarCreate { title: String, starts_at: String, description: Option<String>, invitees: Vec<String>, server: Option<String> },
    /// I accept an invite.
    CalendarAccept { event_id: String },
    /// Who I can invite whose name has `query` in it: `CoreEvent::CalendarPeople`.
    CalendarPeople { query: String },
    /// The servers I can invite whole: `CoreEvent::CalendarServers`.
    CalendarServers,
    /// The inbox (`crate::inbox`): the first page of `tab`, or the next one (`more`).
    InboxLoad { tab: crate::inbox::InboxTab, more: bool },
    /// Marks those items read (`None`: all of them).
    InboxRead { ids: Option<Vec<String>> },
    InboxRemove { id: String },
    /// Themes (`crate::themes`): mine from the account.
    LoadMyThemes,
    /// A page of the community gallery.
    LoadThemeGallery { sort: crate::themes::GallerySort, query: String, base: Option<String>, page: u32 },
    /// Saves a new theme (`id: None`) or changes mine.
    SaveTheme { id: Option<String>, body: crate::themes::ThemeBody },
    /// Into the gallery or back to private (with the name and description it shows with).
    PublishTheme { id: String, published: bool, name: Option<String>, description: Option<String> },
    /// Deletes mine (a platform admin: takes a published one down).
    DeleteTheme { id: String },
    /// I use this gallery theme (counts once per person).
    UseTheme { id: String },
    SuggestPollOption { poll_id: String, text: String },
    CommentPoll { poll_id: String, text: String },
    SetPollClosed { poll_id: String, closed: bool },
    DeletePoll { poll_id: String },
    /// Focus mode: silence a channel (no notifications, summary on return),
    /// for `minutes` or until turned back on; `muted: false` turns it on.
    MuteChannel { channel_id: String, muted: bool, minutes: Option<u32> },
    /// "all", "mentions" or "none".
    SetNotificationLevel { channel_id: String, level: String },
    /// Silence a whole server, for `minutes` or until turned back on.
    MuteServer { server_id: String, muted: bool, minutes: Option<u32> },
    /// Any of `level`, `suppressEveryone`, `muteEvents` and `mobilePush`.
    SetServerNotifications { server_id: String, choices: serde_json::Value },
    LoadFocusSummary { channel_id: String },
    /// `remind_at` RFC 3339.
    CreateReminder { scope: String, message_id: String, remind_at: String },
    /// Cancel a reminder, or acknowledge one that fired.
    AckReminder { id: String },
    SetAllowNudges { value: bool },
    /// Friend requests from other instances (docs/federation.md section 8).
    SetFederatedRequests { value: bool },
    /// Show (or not) my status to friends on other instances (docs/federation.md section 10).
    SetFederatedPresence { value: bool },
    /// Erase the play-time history on the server.
    ClearGames,
    /// Draw over `target`'s screen share (everyone in the call sees it).
    VoiceDraw { target: String, stroke: crate::models::Stroke },
    /// A stroke I am still drawing on `target`'s live: its points from `from` on, so the others
    /// see it as it goes (`VoiceDraw` with the same id finishes it).
    VoiceDrawLive { target: String, stroke: crate::models::Stroke, from: usize },
    VoiceDrawClear { target: String },
    /// Take back some of my own strokes on `target`'s live (eraser, undo, "erase mine").
    VoiceDrawErase { target: String, ids: Vec<String> },
    /// Who may draw on my running live and how long pen strokes stay
    /// (seconds; 0 = until erased), from its menu: told to everyone in the call.
    SetLiveDrawPolicy { policy: crate::models::DrawPolicy, fade: u32 },
    /// Settings › Voice & video: who may draw on my lives from their start,
    /// how long pen strokes stay, and whether drawings show over the screen I
    /// share. Saved; the running live keeps its own choice.
    SetDrawDefaults { policy: crate::models::DrawPolicy, fade: u32, overlay: bool },
    /// Admin panel: the BI for `filters`, the user list and (owners and admins) the allow-list.
    LoadAdmin { filters: AnalyticsFilters },
    /// Admin panel: servers for the BI's filter, by name (`CoreEvent::AnalyticsServers`).
    SearchAnalyticsServers { query: String },
    /// Admin: give `user_id` the platform role `role` (`crate::platform_role`).
    AdminSetRole { user_id: String, role: String },
    /// Admin: suspend `user_id` (or lift the suspension).
    AdminSetSuspended { user_id: String, suspended: bool },
    AdminRevoke { user_id: String },
    /// Admin: turn two-factor off for someone who lost the phone and the backup codes
    /// (logged, and the person is e-mailed). `name` is for the toast.
    AdminResetTwoFactor { user_id: String, name: String },
    AdminAddEmail { email: String },
    AdminRemoveEmail { email: String },
    /// Admin: search every server (answered by `AdminServers`).
    LoadAdminServers { query: String },
    /// Admin: enter a server hidden, then open it (`channel_id`: a channel to
    /// open, else the default one; answered by `AdminEntered`).
    AdminEnterServer { server_id: String, name: String, channel_id: Option<String> },
    /// Admin: leave a server entered hidden.
    AdminLeaveServer { server_id: String, name: String },
    /// Admin: the admins' log (answered by `AdminLogs`).
    LoadAdminLogs,
    /// The "Ataques" tab: the last hour, the addresses, the server, the blocks.
    LoadAdminSecurity,
    /// Blocks an address for `minutes` (None: until unblocked).
    AdminBlockIp { ip: String, minutes: Option<u32>, reason: String },
    AdminUnblockIp { ip: String },
    /// Admin: federation's key and instances (answered by `Federation`).
    LoadFederation,
    /// Home session: a guest session on another instance (answered by `GuestSession` or
    /// `GuestFailed`); `join_code`, an invite to use there once connected.
    ConnectGuest { domain: String, join_code: Option<String> },
    /// Home session: the instances this person connected to (answered by
    /// `FederationConnections`; nothing while federation is off at home).
    LoadFederationConnections,
    /// Being mentioned on `domain` notifies me (or not) from here (docs/federation.md section 10).
    SetFederationNotify { domain: String, notify: bool },
    /// Admin: add an instance, optionally with its key fingerprint.
    FederationAddPeer { domain: String, fingerprint: String },
    /// Admin: "allowed", "blocked" or "paused".
    FederationSetStatus { domain: String, status: String },
    /// Admin: trust the key an instance changed without a signature.
    FederationTrustKey { domain: String },
    FederationRemovePeer { domain: String },
    /// Admin: send a signed request now; the result comes as a toast.
    FederationPing { domain: String },
    /// Admin: a new key for this instance, signed by the old one.
    FederationRotateKey,
    /// Create a group DM with these friends (two or more) and open it.
    CreateGroupDm { user_ids: Vec<String>, name: String },
    /// Add friends of mine to a group DM.
    AddGroupMembers { conversation_id: String, user_ids: Vec<String> },
    /// Take someone out of a group DM: the owner removes another person; my own id leaves.
    RemoveGroupMember { conversation_id: String, user_id: String },
    /// Rename a group DM (empty clears the name).
    RenameGroupDm { conversation_id: String, name: String },
    /// Set a group DM's icon from an image file, or clear it (`None`).
    SetGroupIcon { conversation_id: String, path: Option<std::path::PathBuf> },
    /// Report someone else's direct message to the team (answered by `ReportSent`).
    /// `texts`: (message id, text) this app read of the encrypted messages before it.
    ReportDm { conversation_id: String, message_id: String, reason: String, texts: Vec<(String, String)> },
    /// Admin: reports with `status` "open" or "resolved" (answered by `AdminReports`).
    LoadAdminReports { status: String },
    /// Admin: one report with its copy of the conversation (answered by `AdminReport`).
    LoadAdminReport { id: String },
    /// Admin: mark a report resolved (answered by `AdminReport`).
    ResolveReport { id: String },
    /// Admin: pass a report on to the reported person's instance (docs/federation.md section 11).
    PassOnReport { id: String },
    /// Profile picture: `None` removes it.
    SetAvatar { url: Option<String> },
    /// Upload an image and make it the profile picture.
    UploadAvatar { name: String, content_type: Option<String>, bytes: Vec<u8> },
}

/// Connection lifecycle shown in the UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnState {
    Offline,
    Connecting,
    Online,
    Reloading(String),
    Failed(String),
}

/// Snapshot updates for the UI thread.
#[derive(Debug, Clone)]
pub enum CoreEvent {
    /// Bring the window back (second launch while running or hidden).
    ShowWindow,
    ConnectionChanged,
    MeLoaded,
    /// WoW Forever's servers came back online (only with its status on): a popup in the
    /// window and, while it isn't in front, a system notification.
    WowServersBack,
    ServersLoaded,
    ServerLoaded { server_id: String },
    /// A channel created with `open: true` is ready: the app selects it.
    OpenChannel { server_id: String, channel_id: String },
    DmsLoaded,
    MessagesLoaded { key: String },
    MessageArrived { key: String },
    PresenceChanged,
    /// A message landed in a non-focused channel — the app may notify.
    NotifyRequest { title: String, body: String, channel_key: String },
    GameActivityChanged,
    /// LiveKit voice session/participants changed.
    VoiceStateChanged,
    Error { message: String },
    Toast { message: String },
    /// I am no longer in this group DM (removed, or I left, here or elsewhere).
    ConversationRemoved { conversation_id: String },
    /// A server's list of bans arrived in the store (or failed: `ok` false).
    BansLoaded { server_id: String, ok: bool },
    /// The server refused an action for going too fast: a per-user limit
    /// (`reason` "rate_limited") or the channel's slow mode ("slowmode").
    /// `seconds` until the next try is let through. `returned` is the text of
    /// a refused message to put back in the composer (nothing was saved).
    Limited { reason: String, seconds: u64, returned: Option<String> },
    /// A file too big to send (before attaching, or the server's 413):
    /// names the file and the limit.
    UploadRejected { message: String },
    /// Open this URL in the system browser (browser sign-in).
    OpenUrl { url: String },
    /// The browser sign-in ended (`ok` = token obtained).
    LoginFinished { ok: bool },
    /// Password sign-in / registration refused; `fields` = per-field hints,
    /// `status` = the HTTP status (0: no answer).
    LoginError { message: String, fields: std::collections::HashMap<String, String>, status: u16 },
    /// "Forgot my password" answered. `sent`: the server took the request (it
    /// never says whether the address has an account); otherwise it asked to
    /// wait `retry_after` seconds.
    ForgotResult { sent: bool, retry_after: Option<u64> },
    /// The password was right and two-factor is on: ask for the app's code
    /// and send it with this `challenge` (`Cmd::PasswordLoginVerify`).
    LoginTwoFactor { challenge: String },
    /// The password was right on a device the account doesn't know yet: a 6-digit code
    /// was e-mailed to it. Ask for it and send it with this `challenge`.
    LoginDeviceCode { challenge: String },
    /// The code step is over (expired, too many tries): back to the password.
    LoginStepGone { message: String },
    /// An answer of the two-factor settings.
    TwoFactor(TwoFactorEvent),
    /// Settings › Sessions (`None`: couldn't load).
    SessionsLoaded(Option<Vec<crate::models::UserSession>>),
    /// "Sign out of all others" ended this many sessions.
    OtherSessionsSignedOut { count: u64 },
    /// Admin minted an account invite code.
    InviteCreated { code: String },
    /// The current list of account invites (after `LoadAccountInvites`,
    /// `CreateAccountInvite` or `DeleteAccountInvite`).
    AccountInvites { invites: Vec<crate::models::AccountInvite> },
    SoundsLoaded { server_id: String, ok: bool },
    /// `Err` = what went wrong.
    MemberOverviewLoaded { user_id: String, result: Result<crate::models::MemberOverview, String> },
    /// `before` echoes the request (`None` = first page, replace the list).
    MemberMessagesLoaded {
        user_id: String,
        query: String,
        before: Option<String>,
        result: Result<Vec<crate::models::MemberMessage>, String>,
    },
    /// Outcome of `CreateEmoji` / `RenameEmoji` (`message` = what went wrong).
    EmojiSaved { ok: bool, message: String },
    /// Outcome of `CreateSticker` / `UpdateSticker`.
    StickerSaved { ok: bool, message: String },
    /// Outcome of `CreateSound` (`message` = what went wrong).
    SoundSaved { ok: bool, message: String },
    /// A GIF favorite change finished (`message` set on failure).
    GifFavoriteResult { ok: bool, message: String },
    /// Outcome of `UpdateSound`.
    SoundUpdated { ok: bool, message: String },
    FriendsLoaded,
    /// Outcome of `SendFriendRequest` (`message` is shown either way).
    FriendRequestSent { target: String, ok: bool, message: String },
    /// Outcome of `Nudge`; `retry_after` = seconds left of the cooldown.
    NudgeResult { user_id: String, ok: bool, retry_after: Option<u64>, message: String },
    /// Someone nudged us (`from_name`).
    NudgeReceived { from_name: String },
    /// A moderator moved me from the call I'm in (`from`) to another room of
    /// the server (web `voice_move`): the app joins `channel_id` itself.
    /// `by_team`: the Dissonance team did it (shown as "Equipe Dissonance", `by` is empty).
    VoiceMoved { channel_id: String, channel_name: String, by: String, by_team: bool },
    /// A friend request came in, from `from` (empty when unknown).
    FriendRequestReceived { from: String },
    ProfileLoaded { user_id: String, ok: bool },
    InvitesLoaded { server_id: String },
    /// Who pays for the server's seats was read (again) into the store.
    BillingLoaded { server_id: String },
    /// A purchase of seats was started: `url` is the provider's page to pay on.
    CheckoutStarted { server_id: String, subscription_id: String, url: String },
    CheckoutFailed { server_id: String, message: String },
    /// What the server says about a checkout, after asking the provider; `None`: it
    /// could not be asked. `quiet` as in `Cmd::ConfirmPayment`.
    PaymentChecked { server_id: String, subscription_id: String, subscription: Option<crate::billing::Subscription>, quiet: bool },
    /// The renewal of a subscription was stopped; its seats last until `paid_until`.
    RenewalCancelled { server_id: String, paid_until: Option<String> },
    RenewalCancelFailed { server_id: String, message: String },
    /// A new invite was minted (also in the store's list).
    InviteMinted { server_id: String, code: String },
    /// Listing or minting invites failed (the Error toast carries the reason).
    InviteError { server_id: String },
    SearchResults,
    /// We created or joined a server; the list is already refreshed.
    ServerJoined { server_id: String },
    /// `DmUser` finished (`ok` false → `message` says why).
    DmSent { user_id: String, ok: bool, message: String },
    /// A server-settings change finished (the detail is already refreshed).
    ServerSaved { server_id: String, ok: bool, message: String },
    /// A role was created (`role_id`): the editor opens it.
    RoleCreated { server_id: String, role_id: String },
    /// Polls of some channel changed (store has them).
    PollsChanged,
    /// My themes, from the account.
    MyThemes { themes: Vec<crate::themes::CustomTheme> },
    /// A gallery page came (`failed` when it couldn't).
    ThemeGallery { page: u32, themes: Vec<crate::themes::CustomTheme>, more: bool, failed: bool },
    /// A theme was saved, published or used: as the server has it now. `created` for a new one.
    ThemeSaved { theme: Box<crate::themes::CustomTheme>, created: bool },
    ThemeDeleted { id: String },
    /// A theme action failed: the server's error code (`too_many_themes`, `invalid_theme`…).
    ThemeError { code: String },
    /// Something for me about the calendar (`crate::calendar`): a new event in it, someone
    /// declined or came back, an event canceled, or one coming up. `by` is who did it.
    CalendarNotice { kind: CalendarNoticeKind, event: Box<crate::calendar::CalendarEvent>, by: Option<String> },
    /// `CalendarCreate` finished: the event (already in my calendar), or what the server
    /// refused (`title`, `starts_at`, `description`, `invitees`, `not_invitable`, `failed`).
    CalendarCreated { event: Option<Box<crate::calendar::CalendarEvent>>, problem: Option<String> },
    /// The people `CalendarPeople` found for `query`.
    CalendarPeople { query: String, people: Vec<crate::calendar::Person> },
    /// The servers `CalendarServers` found (I own or manage them).
    CalendarServers { servers: Vec<crate::calendar::InvitedServer> },
    /// `CreatePoll` finished.
    PollCreated { ok: bool, message: String },
    /// A poll action failed (vote, suggest, comment…).
    PollError { message: String },
    /// A single poll couldn't be fetched (deleted, or no access).
    PollLoadFailed { poll_id: String },
    FocusSummaryLoaded { channel_id: String },
    MutedChanged,
    /// The alarm clock: one rang, stopped or was missed.
    Alarm(crate::alarms::Event),
    /// A reminder fired (or was already due at sign-in).
    ReminderDue { reminder: crate::models::Reminder },
    ReminderCreated { ok: bool, message: String },
    GamesCleared { ok: bool },
    /// Admin server search (`query` echoes the request). `Err` = what went wrong.
    AdminServers { query: String, result: Result<Vec<crate::models::AdminServer>, String> },
    /// Admin entered a server hidden: the app opens it (`channel_id` or its default).
    AdminEntered { server_id: String, channel_id: Option<String> },
    /// Admin left a server entered hidden (the search refreshes).
    AdminLeft { server_id: String },
    /// The admins' log. `Err` = what went wrong.
    AdminLogs { result: Result<Vec<crate::models::AdminLogEntry>, String> },
    AdminSecurity { result: Result<crate::models::SecurityOverview, String> },
    /// An address blocked (`blocked`) or unblocked, or why not (the server's code or text).
    AdminIpBlock { ip: String, blocked: bool, result: Result<(), String> },
    /// Federation's key and instances (after loading or any change). `Err` = what went wrong.
    Federation { result: Result<crate::models::FederationOverview, String> },
    /// A guest session on `domain` (at `base_url`) to start or renew; `expires_at` RFC 3339.
    GuestSession { domain: String, base_url: String, token: String, expires_at: String, join_code: Option<String> },
    /// The guest session on `domain` could not be had (`joining`: an invite was being used).
    GuestFailed { domain: String, message: String, joining: bool },
    /// The instances this person connected to, most recent first.
    FederationConnections { domains: Vec<String> },
    /// A DM report went through (`ok`) or not.
    ReportSent { ok: bool },
    /// Reports with `status` (echoes the request). `Err` = what went wrong.
    AdminReports { status: String, result: Result<Vec<crate::models::AdminReport>, String> },
    /// One report, opened or just resolved (`resolved`). `Err` = what went wrong.
    AdminReport { resolved: bool, result: Result<crate::models::AdminReport, String> },
    /// Admin data arrived (or failed: `ok` false).
    AdminLoaded { ok: bool, message: String },
    /// The servers found for the BI's filter (`Cmd::SearchAnalyticsServers`).
    AnalyticsServers { query: String, servers: Vec<crate::models::AnalyticsServer> },
}

#[cfg(test)]
mod tests {
    use super::*;

    // A command can end up in a log line (a dropped command did, whole, up to 0.25.0), and it
    // carries what the person typed.
    #[test]
    fn a_command_prints_as_its_name_and_nothing_it_carries() {
        let secret = "ZEBRA-secret-42";
        let cases = [
            (Cmd::Send { text: secret.into() }, "Send"),
            (Cmd::EditMessage { msg_id: "m1".into(), content: secret.into() }, "EditMessage"),
            (Cmd::OpenBackup { recovery_key: secret.into() }, "OpenBackup"),
            (Cmd::SetChannelKey { channel_id: "c1".into(), passphrase: Some(secret.into()) }, "SetChannelKey"),
            (
                Cmd::PasswordLogin { base_url: "https://x".into(), username: "ana".into(), password: secret.into() },
                "PasswordLogin",
            ),
            (Cmd::AddAttachment { name: secret.into(), content_type: None, bytes: secret.as_bytes().to_vec() }, "AddAttachment"),
            (Cmd::CancelSignIn, "CancelSignIn"),
        ];
        for (cmd, name) in cases {
            assert_eq!(format!("{cmd:?}"), name);
            assert_eq!(format!("{cmd:#?}"), name);
            // As the line that logged them was written.
            assert!(!format!("dropping command while disconnected: {cmd:?}").contains("ZEBRA"));
        }
    }

}

/// Where a game picture comes from (`Cmd::LoadGameArt`).
#[derive(Debug, Clone)]
pub enum GameArtSource {
    /// The icon `user_id`'s app sent for `game`.
    Icon { user_id: String, game: String },
    /// The game's Steam cover.
    SteamCover { app_id: u64 },
}

/// What the two-factor settings hear back (see `Cmd::LoadTwoFactor` and the rest).
#[derive(Debug, Clone, PartialEq)]
pub enum TwoFactorEvent {
    Status { enabled: bool, backup_codes_left: u32 },
    /// The setup's QR code (PNG) and the key to type by hand (base32).
    Setup { secret: String, qr_png: Vec<u8> },
    /// This account has a password: ask for it to start the setup.
    NeedsPassword,
    /// Backup codes to show once (turned on, or new ones).
    BackupCodes(Vec<String>),
    Disabled,
    Failed { message: String },
}

/// What the UI asks of the controle remoto.
#[derive(Debug, Clone)]
pub enum ControlCmd {
    /// As a viewer: ask `sharer` for control, give it back, send input.
    Request { sharer: String },
    Release { sharer: String },
    Input { sharer: String, events: Vec<crate::remote_control::InputEvent> },
    /// As the one sharing: answer a request, take control back, turn the option on or off.
    Grant { identity: String },
    Deny { identity: String },
    TakeBack,
    SetAllowed(bool),
}

/// What a `CoreEvent::CalendarNotice` is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalendarNoticeKind {
    /// A poll I voted on put an event into my calendar.
    Added,
    /// Someone invited me to an event of theirs (`by`).
    Invited,
    /// Someone accepted my invite.
    Accepted,
    /// Someone refused my invite.
    Refused,
    /// Someone took my event out of their calendar.
    Declined,
    /// …and put it back.
    Back,
    /// The poll's author canceled it.
    Canceled,
    /// It is tomorrow.
    Tomorrow,
    /// It starts in a few minutes.
    Soon,
    /// My "não vou mais" (or my undo) failed.
    Failed,
    /// My "Aceitar" failed.
    AcceptFailed,
}
