//! Wire models for Dissonance's REST/Channels API (camelCase JSON).

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Account
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Me {
    pub id: String,
    /// Password accounts may have no email (null on the wire).
    #[serde(default, deserialize_with = "null_as_default")]
    pub email: String,
    #[serde(default)]
    pub username: Option<String>,
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub allow_nudges: bool,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(default)]
    pub banner_color: Option<String>,
    #[serde(default)]
    pub show_game_activity: bool,
    /// WoW Forever's status in the rail (opt-in, Settings > Games).
    #[serde(default)]
    pub show_wow_status: bool,
    /// Friend requests from other instances (docs/federation.md section 8).
    #[serde(default = "default_true")]
    pub federated_requests: bool,
    /// Status shown to friends on other instances (docs/federation.md section 10).
    #[serde(default = "default_true")]
    pub federated_presence: bool,
    /// Whether this instance talks to others: the federation settings show only then.
    #[serde(default)]
    pub federation: bool,
    /// The team's powers need it on (R9): without it a team account works as a member.
    #[serde(default)]
    pub two_factor_enabled: bool,
    /// Raw session token echoed back by the backend (used for the WS).
    #[serde(default)]
    pub token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateMe {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_nudges: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_game_activity: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_wow_status: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub federated_requests: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub federated_presence: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    #[serde(rename = "bannerColor", alias = "banner_color", skip_serializing_if = "Option::is_none")]
    pub banner_color: Option<String>,
}

/// Whether WoW Forever is up (`GET /api/wow/forever-status`; web `lib/wowForeverStatus`).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WowForeverStatus {
    /// online, offline, degraded or unknown.
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub rulesets: Vec<WowRuleset>,
    #[serde(default)]
    pub checked_at: Option<String>,
    #[serde(default)]
    pub tracker_url: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct WowRuleset {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status: String,
}

impl WowForeverStatus {
    /// Blizzard's page for it (never a link elsewhere).
    pub const TRACKER: &'static str = "https://worldofwarcraft.blizzard.com/en-us/forever/us/server-status";

    /// One of online, offline, degraded, unknown (anything else: unknown).
    pub fn kind(status: &str) -> &'static str {
        match status {
            "online" => "online",
            "offline" => "offline",
            "degraded" => "degraded",
            _ => "unknown",
        }
    }

    /// The servers came back: down (offline or unstable) before, online now (web `cameBack`).
    /// Nothing on the first answer, nor from "unknown", which may only mean the tracker was out.
    pub fn came_back(before: Option<&str>, now: &str) -> bool {
        matches!(before.map(Self::kind), Some("offline" | "degraded")) && Self::kind(now) == "online"
    }

    pub fn tracker(&self) -> &str {
        if self.tracker_url.starts_with("https://worldofwarcraft.blizzard.com/") {
            &self.tracker_url
        } else {
            Self::TRACKER
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wrapped<T> {
    pub data: T,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WrappedMessages {
    pub messages: Vec<Message>,
    pub has_more: bool,
    /// The history ends here because of the server's plan (docs/hosting-plans.md).
    #[serde(default)]
    pub older_hidden: bool,
}

// ---------------------------------------------------------------------------
// Servers / channels
// ---------------------------------------------------------------------------

/// One entry of my server rail (`GET/PUT /api/rail`): a server,
/// or a folder of servers. See `crate::rail`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RailItem {
    Server { server: String },
    Folder(RailFolder),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RailFolder {
    pub folder: String,
    pub name: Option<String>,
    /// Index in `rail::FOLDER_COLORS`; none = the first.
    pub color: Option<u8>,
    pub servers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerSummary {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub owner_id: Option<String>,
    /// I'm a platform admin inside without being seen (web: an eye on the server).
    #[serde(default)]
    pub hidden: bool,
    /// The hosting plan; `None` where hosting is not charged (docs/hosting-plans.md).
    #[serde(default)]
    pub plan: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerDetail {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub owner_id: Option<String>,
    #[serde(default)]
    pub roles: Vec<Role>,
    #[serde(default)]
    pub categories: Vec<Category>,
    #[serde(default)]
    pub channels: Vec<Channel>,
    #[serde(default)]
    pub members: Vec<Member>,
    /// Where welcome messages go; `None` = the default ("geral") channel.
    #[serde(default)]
    pub welcome_channel_id: Option<String>,
    /// Assisted moderation is on: members are told their messages are checked.
    #[serde(default)]
    pub auto_moderation: bool,
    /// People of other instances may join by invite, as guests (docs/federation.md section 7).
    #[serde(default = "default_true")]
    pub allow_guests: bool,
    /// Cover gradient ends (`#RRGGBB`); both `None` = the default cover.
    #[serde(default)]
    pub banner_from: Option<String>,
    #[serde(default)]
    pub banner_to: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    /// I'm a platform admin: every permission here, above the owner too.
    #[serde(default)]
    pub viewer_is_platform_admin: bool,
    /// The hosting plan; `None` where hosting is not charged (docs/hosting-plans.md).
    #[serde(default)]
    pub plan: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Role {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub permissions: i64,
    #[serde(default)]
    pub position: i64,
    #[serde(default, rename = "isDefault", alias = "is_default")]
    pub is_default: bool,
    /// `#RRGGBB` name color, if the role has one.
    #[serde(default)]
    pub color: Option<String>,
    /// Members with this role are listed in their own group.
    #[serde(default)]
    pub hoist: bool,
    /// Only `GET /api/servers/:id/roles` fills this.
    #[serde(default)]
    pub member_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub position: i64,
    #[serde(default)]
    pub channels: Vec<Channel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    pub id: String,
    pub name: String,
    #[serde(rename = "type", alias = "type")]
    pub channel_type: String, // "text" | "voice" | "polls"
    #[serde(default)]
    pub topic: Option<String>,
    #[serde(default)]
    pub position: i64,
    #[serde(default)]
    pub category_id: Option<String>,
    /// The server's "geral": always there, never renamed or deleted.
    #[serde(default)]
    pub is_default: bool,
    /// Text channels: seconds between two messages per person; 0 is off.
    #[serde(default)]
    pub slowmode_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleLite {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub user_id: String,
    #[serde(rename = "displayName", alias = "display_name")]
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub role: Option<RoleLite>,
    /// Every role the member holds (`role` is only the highest).
    #[serde(default)]
    pub role_ids: Vec<String>,
    /// Name color from the highest colored role.
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub joined_at: Option<String>,
    #[serde(default)]
    pub account_created_at: Option<String>,
    /// Muted in this server's calls by a moderator (for everyone).
    #[serde(rename = "voiceMuted", default)]
    pub voice_muted: Option<bool>,
    /// Timed out until then (ISO 8601; None when not, or already over):
    /// they read but can't send, react, vote or join calls.
    #[serde(rename = "timedOutUntil", default)]
    pub timed_out_until: Option<String>,
    /// Pays for seats of this server without being its owner (docs/hosting-plans.md).
    #[serde(default)]
    pub supporter: bool,
}

/// Moderator view of one member (`GET …/members/:id/overview`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberOverview {
    #[serde(default)]
    pub messages: u64,
    #[serde(default)]
    pub links: u64,
    #[serde(default)]
    pub media: u64,
    #[serde(default)]
    pub permissions: i64,
    /// The invite they joined with (`None`: created the server, or unknown).
    #[serde(default)]
    pub invite_code: Option<String>,
    #[serde(default)]
    pub invited_by: Option<InvitedBy>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvitedBy {
    pub id: String,
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

/// One of a member's messages, with the channel it was sent in.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberMessage {
    #[serde(flatten)]
    pub message: Message,
    #[serde(default)]
    pub channel_name: Option<String>,
}

// ---------------------------------------------------------------------------
// Messages
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, rename = "contentType", alias = "content_type", skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u64>,
    /// A clip of a live: the server deletes it after this (ISO time; only read).
    #[serde(default, skip_serializing)]
    pub expires_at: Option<String>,
    /// Sending: `"1d"` asks the server to keep it a day (a clip); never read.
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub expires: Option<String>,
    /// A file of an end-to-end encrypted message (docs/e2ee.md §7): `url` is the encrypted
    /// bytes, and this is what opens them. Filled in from what this device decrypted; never
    /// sent or read.
    #[serde(skip)]
    pub sealed: Option<SealedFile>,
}

/// The key of an encrypted file and the hash of its encrypted bytes, as its message carried
/// them (`dissonance_e2ee::attachment`).
#[derive(Clone, PartialEq, Eq, Default)]
pub struct SealedFile {
    pub key: [u8; 32],
    pub sha256: [u8; 32],
}

impl std::fmt::Debug for SealedFile {
    // Never the key, in a log or anywhere else.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SealedFile").field("sha256", &self.sha256_hex()).finish_non_exhaustive()
    }
}

impl SealedFile {
    pub fn sha256_hex(&self) -> String {
        self.sha256.iter().map(|b| format!("{b:02x}")).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Reaction {
    pub emoji: String,
    #[serde(default)]
    pub count: u64,
    #[serde(default, rename = "userIds", alias = "user_ids")]
    pub user_ids: Vec<String>,
}

impl Message {
    /// Something a person wrote (not a greeting, nor a line about a group).
    pub fn is_plain(&self) -> bool {
        matches!(self.kind.as_str(), "" | "user" | "default")
    }
}

/// Message shape used by both channel and DM hosts (either id may be absent).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    /// `null` for attachment-only messages.
    #[serde(default, deserialize_with = "null_as_default")]
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
    #[serde(rename = "authorId", alias = "author_id")]
    pub author_id: String,
    /// `null` when the author row couldn't be preloaded.
    #[serde(default, rename = "authorName", alias = "author_name", deserialize_with = "null_as_default")]
    pub author_name: String,
    #[serde(default, rename = "authorAvatar", alias = "author_avatar")]
    pub author_avatar: Option<String>,
    /// The author's instance when they are a guest from another one (docs/federation.md 7.4).
    #[serde(default, rename = "authorHome", alias = "author_home", skip_serializing_if = "Option::is_none")]
    pub author_home: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_at: Option<String>,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub pinned: bool,
    /// A channel's "user", "system" or "welcome"; a DM's "default", or a line
    /// about the group (`crate::group_dm::is_line`), with `meta` saying who or what.
    #[serde(default, deserialize_with = "null_as_default")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub meta: serde_json::Value,
    #[serde(default)]
    pub reactions: Vec<Reaction>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default, rename = "insertedAt", alias = "inserted_at")]
    pub inserted_at: Option<String>,
    /// Shown before the server confirmed it (web optimistic send): its id
    /// is `temp-…` until then.
    #[serde(skip)]
    pub pending: bool,
    /// The send failed: it stays, faded, marked "Failed to send".
    #[serde(skip)]
    pub failed: bool,
    /// Link previews the server built after saving (`message_embeds`).
    #[serde(default, deserialize_with = "null_as_default")]
    pub embeds: Vec<LinkEmbed>,
    /// Its image links through the server (`LinkPreviews.image_links`): the link as written →
    /// the server's address for its picture. Readers never fetch it from the site itself.
    #[serde(default, deserialize_with = "null_as_default")]
    pub images: std::collections::HashMap<String, String>,
    /// The thread started from this message, if any.
    #[serde(default)]
    pub thread: Option<ThreadSummary>,
    /// An end-to-end encrypted message (docs/e2ee.md): the server's copy has no text,
    /// and `content` is what this device decrypted (`crate::e2ee::glue`).
    #[serde(default)]
    pub encrypted: bool,
    /// This device has no text for it: `content` says why, and it is shown as a note.
    #[serde(skip)]
    pub undecrypted: bool,
}

/// A thread's summary (backend `Dissonance.Threads`). A thread is a channel:
/// `id` is its channel id, and its messages live under `channel:<id>`.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ThreadSummary {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub parent_channel_id: String,
    #[serde(default)]
    pub parent_message_id: String,
    #[serde(default)]
    pub starter_id: Option<String>,
    #[serde(default)]
    pub message_count: u64,
    #[serde(default)]
    pub last_message_at: Option<String>,
    #[serde(default)]
    pub archived: bool,
    /// Only from `GET /api/threads/:id` and the routes that change one.
    #[serde(default)]
    pub following: Option<bool>,
}

/// A link preview card (backend `Dissonance.LinkPreviews`); `image` is the
/// server's own route (relative), never the linked site.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LinkEmbed {
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub site_name: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
}

impl Message {
    /// Not on the server (yet): sending, or failed.
    pub fn is_local(&self) -> bool {
        self.pending || self.failed || self.id.starts_with("temp-")
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewMessage {
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelMessageIn {
    pub content: String,
    // The backend reads this one as snake_case (`params["reply_to_id"]`).
    #[serde(rename = "reply_to_id", skip_serializing_if = "Option::is_none")]
    pub reply_to_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<Attachment>>,
}

// ---------------------------------------------------------------------------
// DMs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DmUser {
    pub id: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(rename = "displayName", alias = "display_name")]
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub status: String,
    /// In a conversation across instances: how it names this person (docs/federation.md
    /// 9.3), which is what the encryption engine knows them by.
    #[serde(default)]
    pub person: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: String,
    /// "direct" (one-to-one; also empty, from a server before groups) or
    /// "group" (see `crate::group_dm`).
    #[serde(default, deserialize_with = "null_as_default")]
    pub kind: String,
    /// A group's name; `None` when it has none (it is called after its people).
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, rename = "iconUrl", alias = "icon_url")]
    pub icon_url: Option<String>,
    /// A group's owner: the only one who removes other people.
    #[serde(default, rename = "ownerId", alias = "owner_id")]
    pub owner_id: Option<String>,
    /// Everyone in it, me included, who has been there longest first.
    #[serde(default, deserialize_with = "null_as_default")]
    pub members: Vec<DmUser>,
    /// The other person of a one-to-one conversation; empty for a group.
    #[serde(default, deserialize_with = "null_as_default")]
    pub recipient: DmUser,
    #[serde(default, rename = "insertedAt", alias = "inserted_at")]
    pub inserted_at: Option<String>,
    /// The newest message when the list was fetched (the DM row's preview).
    #[serde(default, rename = "lastMessage", alias = "last_message")]
    pub last_message: Option<ConversationLastMessage>,
    /// When someone else last wrote in it (missing on an older server).
    #[serde(default, rename = "lastReceivedAt")]
    pub last_received_at: Option<String>,
    /// `Some(false)` when the two are no longer friends: messages need a
    /// friendship, so the message box locks. Missing (older server) = can send.
    #[serde(default, rename = "canSend", alias = "can_send")]
    pub can_send: Option<bool>,
    /// End-to-end encryption, once a member turned it on (docs/e2ee.md).
    #[serde(default)]
    pub e2ee: Option<ConversationE2ee>,
    /// With someone of another instance: encrypted from its first message
    /// (docs/federation.md 9.1).
    #[serde(default)]
    pub e2ee_required: bool,
    /// The instance that hosts it, when it is not this one.
    #[serde(default)]
    pub hub: Option<String>,
}

impl Conversation {
    /// A group, not a one-to-one conversation.
    pub fn is_group(&self) -> bool {
        self.kind == "group"
    }
}

/// A conversation's end-to-end encryption, as its summary says it.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct ConversationE2ee {
    #[serde(default)]
    pub protocol: String,
    /// Which group this is: +1 each time the encryption was reset.
    #[serde(default)]
    pub generation: u32,
}

/// A DM's newest message as `/api/dm` lists it.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct ConversationLastMessage {
    #[serde(default, deserialize_with = "null_as_default")]
    pub id: String,
    /// End-to-end encrypted: `content` is filled in from what this device decrypted.
    #[serde(default)]
    pub encrypted: bool,
    /// Empty for a line about the group.
    #[serde(default, deserialize_with = "null_as_default")]
    pub content: String,
    #[serde(default, rename = "authorId", alias = "author_id", deserialize_with = "null_as_default")]
    pub author_id: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub kind: String,
}

// ---------------------------------------------------------------------------
// Presence
// ---------------------------------------------------------------------------

/// One presence meta as the backend tracks it. Keys are snake_case
/// (`voice_channel_id`, `display_name`…): a camelCase rename here silently
/// dropped all of them (no voice rooms, everyone "online").
/// What someone is playing (a presence meta's `game`), with the World of
/// Warcraft character when their addon reports one. Keys are snake_case,
/// like the rest of the presence payload.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct PresenceGame {
    pub game: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub race: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub race_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    /// Unix seconds since this game started showing (play time).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<i64>,
    /// Unix seconds when the game last saved the WoW character (it only
    /// writes the addon's file on /reload and logout).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<i64>,
    /// The game's Steam app id, when it runs from a Steam library (its cover
    /// shows on the card).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steam_app_id: Option<u64>,
    /// The player's app sent the game's icon (`GET /api/users/:id/game-icon`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PresenceMeta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_channel_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_muted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_deafened: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_sharing: Option<bool>,
    /// Their camera is on in the call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_video: Option<bool>,
    /// Unix seconds when they entered their current voice room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_joined_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub online_at: Option<serde_json::Value>,
    /// Connected from a phone or tablet (the web sends it on join).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mobile: Option<bool>,
    /// What this connection is playing (see [`PresenceGame`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game: Option<PresenceGame>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VoiceChannelUse {
    pub channel_id: String,
    pub server_id: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ServerActivity {
    #[serde(default)]
    pub voice_channels: Vec<VoiceChannelUse>,
    #[serde(default)]
    pub unread: Vec<UnreadInfo>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnreadInfo {
    pub channel_id: String,
    pub server_id: String,
    #[serde(default)]
    pub count: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceToken {
    pub token: String,
    pub url: String,
    #[serde(default)]
    pub room: Option<String>,
    #[serde(default)]
    pub can_speak: bool,
    #[serde(default)]
    pub can_video: bool,
}

// ---------------------------------------------------------------------------
// Misc payloads
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadResult {
    pub id: Option<String>,
    pub url: String,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default, rename = "contentType", alias = "content_type")]
    pub content_type: Option<String>,
    #[serde(default)]
    pub width: Option<u64>,
    #[serde(default)]
    pub height: Option<u64>,
}

/// `null` → `T::default()` (fields older servers always filled).
fn null_as_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + serde::Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[cfg(test)]
mod me_tests {
    #[test]
    fn reads_the_analytics_v2_report_with_its_nulls() {
        use super::{Analytics, Kpi, Wrapped};
        let json = r#"{"data":{
            "generatedAt":"2026-11-13T15:00:00Z",
            "period":{"from":"2026-11-07","to":"2026-11-13","days":7},
            "previousPeriod":{"from":"2026-10-31","to":"2026-11-06"},
            "server":{"id":"s1","name":"Guilda","iconUrl":null},
            "rolledUpFrom":null,
            "kpis":{"messages":{"value":150,"previous":100},"activeUsers":{"value":9,"previous":12},
              "avgDailyActive":{"value":4.5,"previous":4.0},"newMembers":{"value":3,"previous":0},
              "directMessages":{"value":null,"previous":null},
              "voiceMinutes":{"value":125,"previous":60},"voiceUsers":{"value":2,"previous":1}},
            "daily":[{"date":"2026-11-13","messages":20,"activeUsers":5,"newMembers":1,"directMessages":null,"voiceMinutes":30,"voiceUsers":2}],
            "previousDaily":[],
            "heatmap":[{"weekday":5,"hour":21,"messages":12}],
            "voiceHeatmap":[{"weekday":3,"hour":22,"minutes":95}],
            "topVoiceUsers":[{"id":"u2","displayName":null,"deleted":true,"avatarUrl":null,"minutes":40,"activeDays":2}],
            "topChannels":[{"id":"c1","name":null,"server":null,"deleted":true,"messages":8}],
            "topVoiceChannels":[{"id":"v1","name":"Sala","server":"Guilda","deleted":false,"minutes":125,"people":3}],
            "topUsers":[{"id":"u1","displayName":"Ana","avatarUrl":null,"messages":50,"activeDays":6}],
            "topServers":[],
            "topGames":[],
            "totals":{"members":20,"textChannels":3,"voiceChannels":1,"storage":{"files":2,"bytes":2048}},
            "online":{"total":1,"inVoice":1,"byStatus":[{"status":"online","count":1}],
              "users":[{"id":"u1","displayName":null,"avatarUrl":null,"status":"online","inVoice":true}]}
        }}"#;
        let r: Wrapped<Analytics> = serde_json::from_str(json).unwrap();
        let a = r.data;
        assert_eq!(a.period.days, 7);
        assert_eq!(a.server.unwrap().name, "Guilda");
        assert_eq!(a.kpis.messages, Kpi { value: 150.0, previous: 100.0 });
        assert_eq!(a.kpis.avg_daily_active.value, 4.5);
        assert_eq!(a.daily[0].direct_messages, None);
        assert_eq!(a.daily[0].voice_minutes, 30);
        assert_eq!(a.daily[0].voice_users, 2);
        assert_eq!((a.voice_heatmap[0].weekday, a.voice_heatmap[0].hour, a.voice_heatmap[0].minutes), (3, 22, 95));
        let v = &a.top_voice_users[0];
        assert!(v.deleted && v.name.is_empty());
        assert_eq!((v.minutes, v.active_days), (40, 2));
        assert!(a.top_channels[0].deleted && a.top_channels[0].name.is_empty());
        assert_eq!(a.top_users[0].name, "Ana");
        assert_eq!(a.top_users[0].active_days, 6);
        assert_eq!(a.totals.members, Some(20));
        assert_eq!(a.totals.users, None);
        assert_eq!(a.online.users[0].display_name, "");
    }

    use super::Me;

    #[test]
    fn password_account_without_email_parses() {
        let me: Me = serde_json::from_str(
            r#"{"id":"u1","email":null,"username":"ana","displayName":"Ana"}"#,
        )
        .unwrap();
        assert_eq!(me.email, "");
        assert_eq!(me.username.as_deref(), Some("ana"));
    }
}

// ---------------------------------------------------------------------------
// Friends, profiles, invites, search
// ---------------------------------------------------------------------------

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Friend {
    pub id: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub status: String,
    #[serde(default = "default_true")]
    pub allow_nudges: bool,
    #[serde(default)]
    pub friendship_id: Option<String>,
    #[serde(default)]
    pub since: Option<String>,
}

/// A pending friendship; `id` is the friendship id (accept/decline use it).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendRequest {
    pub id: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub inserted_at: Option<String>,
    pub user: DmUser,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct FriendRequests {
    #[serde(default)]
    pub incoming: Vec<FriendRequest>,
    #[serde(default)]
    pub outgoing: Vec<FriendRequest>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameStat {
    pub name: String,
    #[serde(default)]
    pub total_seconds: u64,
    #[serde(default)]
    pub last_played_at: Option<String>,
    /// The character last seen in the game (World of Warcraft), when shared.
    #[serde(default)]
    pub character: Option<WowCharacter>,
    /// The person's app sent the game's icon (the one a voice channel shows): the server has
    /// it at `/api/users/:id/game-icon`.
    #[serde(default)]
    pub icon: bool,
}

/// A World of Warcraft character the desktop app read from the game's addon
/// (the backend checked every field). `at`: when the game saved it (epoch
/// seconds; it only writes on /reload and logout).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WowCharacter {
    pub name: String,
    pub race: Option<String>,
    pub race_file: Option<String>,
    pub class: Option<String>,
    pub class_file: String,
    pub level: i64,
    pub faction: Option<String>,
    pub zone: Option<String>,
    pub at: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MiniUser {
    pub id: String,
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MiniServer {
    pub id: String,
    pub name: String,
}

/// `GET /api/users/:id/profile` (only for yourself, friends and people
/// sharing a server with you).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(default)]
    pub banner_color: Option<String>,
    #[serde(default)]
    pub member_since: Option<String>,
    #[serde(default)]
    pub is_self: bool,
    #[serde(default)]
    pub is_friend: bool,
    #[serde(default)]
    pub friends_since: Option<String>,
    #[serde(default)]
    pub mutual_friends: Vec<MiniUser>,
    #[serde(default)]
    pub mutual_servers: Vec<MiniServer>,
    #[serde(default)]
    pub show_game_activity: bool,
    #[serde(default)]
    pub playing_now: Option<GameStat>,
    #[serde(default)]
    pub games: Vec<GameStat>,
    /// Every WoW character the addon saved, the most recent first (empty
    /// when the server predates the list: then `games[].character` only).
    #[serde(default)]
    pub wow_characters: Vec<ProfileWowCharacter>,
}

/// One entry of `Profile::wow_characters`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileWowCharacter {
    /// Picks this character in `/api/users/:id/wow-armory?character=`.
    pub key: String,
    pub character: WowCharacter,
    #[serde(default)]
    pub last_played_at: Option<String>,
    #[serde(default)]
    pub playing_now: bool,
}

/// A WoW character read from Blizzard's official Armory by the server
/// (`GET /api/users/:id/wow-armory`, web `lib/wowArmory.ts`). Item texts come
/// in the interface's language. Fields an older cached answer lacks default.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ArmoryCharacter {
    pub name: String,
    pub surname: String,
    pub level: i64,
    pub average_item_level: Option<i64>,
    pub race: String,
    pub race_enum: String,
    pub class: String,
    pub class_enum: String,
    /// HORDE or ALLIANCE.
    pub faction: String,
    pub faction_name: String,
    pub guild: Option<String>,
    /// E.g. "JxJ".
    pub ruleset: Option<String>,
    pub updated_at: Option<String>,
    /// The character's page on the official Armory.
    pub url: String,
    pub render: ArmoryRender,
    pub items: Vec<ArmoryItem>,
    pub specs: Vec<ArmorySpec>,
    pub professions: ArmoryProfessions,
    pub pvp: Option<ArmoryPvp>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ArmoryRender {
    pub background: Option<String>,
    pub foreground: Option<String>,
    pub shadow: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ArmoryItem {
    pub key: String,
    /// The game's slot: HEAD, NECK, CHEST, FINGER_1, MAIN_HAND…
    pub slot: String,
    pub slot_name: String,
    pub id: Option<i64>,
    pub name: String,
    /// POOR, COMMON, UNCOMMON, RARE, EPIC, LEGENDARY…
    pub quality: String,
    pub icon: Option<String>,
    pub item_level: Option<i64>,
    pub item_level_text: Option<String>,
    pub binding: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub subclass: Option<String>,
    pub armor: Option<i64>,
    pub weapon: Option<ArmoryWeapon>,
    pub stats: Vec<ArmoryStat>,
    pub spells: Vec<String>,
    pub enchantments: Vec<String>,
    pub requirement: Option<String>,
    pub durability: Option<String>,
    pub sell_price: Option<ArmoryPrice>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ArmoryWeapon {
    pub damage: Option<String>,
    pub speed: Option<String>,
    pub dps: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ArmoryStat {
    pub text: String,
    /// RGB as the game colours it.
    pub color: [u8; 3],
    pub equip: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ArmoryPrice {
    pub header: String,
    pub gold: String,
    pub silver: String,
    pub copper: String,
}

/// A talent with points.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ArmoryTalent {
    pub id: i64,
    pub name: String,
    pub rank: i64,
    pub description: Option<String>,
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ArmorySpec {
    pub id: String,
    pub name: String,
    pub active: bool,
    pub spent_points: i64,
    pub icon: Option<String>,
    pub talents: Vec<ArmoryTalent>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ArmoryProfession {
    pub id: Option<i64>,
    pub name: String,
    pub icon: Option<String>,
    pub description: Option<String>,
    pub skill: i64,
    pub max: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ArmoryProfessions {
    pub primaries: Vec<ArmoryProfession>,
    pub secondaries: Vec<ArmoryProfession>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ArmoryRating {
    /// 2v2, 3v3, battlegrounds, shuffle or blitz.
    pub bracket: String,
    pub rating: i64,
    pub wins: i64,
    pub losses: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ArmoryPvp {
    pub honorable_kills: i64,
    pub rank: i64,
    pub ratings: Vec<ArmoryRating>,
}

/// A server's custom emoji (`GET /api/me/emojis`, `/api/servers/:id/emojis`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomEmoji {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub animated: bool,
    #[serde(default)]
    pub server_id: String,
    /// Only in the "usable" list.
    #[serde(default)]
    pub server_name: Option<String>,
    /// `<:name:id>` / `<a:name:id>`, what a message carries.
    pub token: String,
}

/// A sound of a server's soundboard.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sound {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub emoji: Option<String>,
    /// `/uploads/<file>`.
    pub url: String,
    /// 0..1, chosen by whoever added it.
    #[serde(default = "one")]
    pub volume: f32,
    #[serde(default)]
    pub uploaded_by_id: Option<String>,
    /// Plays by everyone.
    #[serde(default)]
    pub plays: u64,
    /// My plays and the last one ("Recent").
    #[serde(default)]
    pub my_plays: u64,
    #[serde(default)]
    pub my_last_played_at: Option<String>,
}

fn one() -> f32 {
    1.0
}

/// An account invite (admin-minted; lets someone create an account).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountInvite {
    pub id: String,
    pub code: String,
    #[serde(default)]
    pub max_uses: Option<u64>,
    #[serde(default)]
    pub uses: u64,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub inserted_at: Option<String>,
    /// When and by whom it was used (single-use invites).
    #[serde(default)]
    pub used_at: Option<String>,
    #[serde(default)]
    pub used_by: Option<InvitePerson>,
    #[serde(default)]
    pub created_by: Option<InvitePerson>,
}

/// A server in the admin search (any server, with or without me in it).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminServer {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub owner: Option<InvitePerson>,
    /// Visible members (admins inside hidden don't count).
    #[serde(default)]
    pub member_count: u64,
    /// "member", "hidden" or none.
    #[serde(default)]
    pub inside: Option<String>,
    #[serde(default)]
    pub channels: Vec<AdminServerChannel>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminServerChannel {
    pub id: String,
    pub name: String,
    #[serde(rename = "type", default)]
    pub channel_type: String,
    #[serde(default)]
    pub is_default: bool,
}

/// A minute of the admin's "Ataques" tab (`GET /api/admin/security`): every request, and what
/// was refused or failed. `at`: Unix seconds.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SecurityMinute {
    pub at: i64,
    pub requests: u64,
    pub throttled: u64,
    pub login_failed: u64,
    pub blocked: u64,
    pub refused: u64,
    pub socket_refused: u64,
}

/// An address and what it caused in the last 10 minutes.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SecurityIp {
    pub ip: String,
    pub requests: u64,
    /// Refusals and failures it caused.
    pub bad: u64,
    pub blocked: bool,
}

/// How the backend is doing.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SecurityServer {
    pub memory_mb: u64,
    pub processes: u64,
    pub run_queue: u64,
    pub schedulers: u64,
    pub online: u64,
    pub uptime_seconds: u64,
}

/// An address an admin blocked: until a time (ISO), or until unblocked (`None`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SecurityBlock {
    pub ip: String,
    pub until: Option<String>,
    pub reason: String,
    pub blocked_by: Option<String>,
    pub at: Option<String>,
}

/// The admin's "Ataques" tab: `status` is "calm", "watch" or "attack" (the last 5 minutes
/// against the hour before them).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SecurityOverview {
    pub status: String,
    pub minutes: Vec<SecurityMinute>,
    pub top_ips: Vec<SecurityIp>,
    pub server: SecurityServer,
    pub blocks: Vec<SecurityBlock>,
    /// The admin's own address (it can't be blocked from the tab).
    pub my_ip: String,
}

/// One thing an admin did (`GET /api/admin/logs`, newest first).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminLogEntry {
    pub id: String,
    pub action: String,
    #[serde(default)]
    pub metadata: serde_json::Value,
    #[serde(default)]
    pub actor: Option<InvitePerson>,
    #[serde(default)]
    pub inserted_at: Option<String>,
}

/// Federation (docs/federation.md): this instance's key and the instances it talks to
/// (`GET /api/admin/federation`, web `FederationOverview`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FederationOverview {
    /// "off", "allowlist" or "open".
    pub mode: String,
    pub domain: String,
    /// The current key; none while federation is off.
    #[serde(default)]
    pub key: Option<FederationKey>,
    #[serde(default)]
    pub peers: Vec<FederationPeer>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FederationKey {
    pub id: String,
    /// SHA-256 of the public key, hex in groups of four: what other teams compare.
    pub fingerprint: String,
}

/// Another instance, as the team sees it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FederationPeer {
    pub domain: String,
    /// "allowed" (added by the team), "seen" (came by itself in open mode), "blocked", "paused".
    pub status: String,
    /// Why it is paused: "key_changed" (its key changed without a signature), or none.
    #[serde(default)]
    pub paused_reason: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    /// Fingerprints of the keys remembered for it.
    #[serde(default)]
    pub fingerprints: Vec<String>,
    #[serde(default)]
    pub last_seen_at: Option<String>,
    #[serde(default)]
    pub unreachable_since: Option<String>,
    #[serde(default)]
    pub last_error: Option<String>,
    /// Items waiting in the outbox for it.
    #[serde(default)]
    pub pending: u64,
}

impl FederationPeer {
    /// Paused because its key changed without being signed by the old one.
    pub fn key_changed(&self) -> bool {
        self.status == "paused" && self.paused_reason.as_deref() == Some("key_changed")
    }
}

/// A guest session on another instance (`POST /api/federation/guest-session`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestSession {
    pub token: String,
    /// RFC 3339; the app renews it before then.
    pub expires_at: String,
}

/// An instance this person connected to (`GET /api/federation/connections`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FederationConnection {
    pub domain: String,
    /// Its card's name, when it has one.
    #[serde(default)]
    pub name: Option<String>,
    /// Being mentioned there notifies this person from here (docs/federation.md section 10).
    #[serde(default)]
    pub notify: bool,
}

/// The answer of a ping: whether the other instance accepted a signed request now.
#[derive(Debug, Clone, Deserialize)]
pub struct FederationPing {
    pub ok: bool,
    #[serde(default)]
    pub status: Option<u16>,
    #[serde(default)]
    pub error: Option<String>,
}

/// A report of a direct message (`/api/admin/reports`, backend `Dissonance.Reports`).
/// `messages` (the copy of the conversation) only comes when one report is opened.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminReport {
    pub id: String,
    /// "open" or "resolved".
    pub status: String,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub message_id: String,
    #[serde(default)]
    pub reporter: Option<InvitePerson>,
    #[serde(default)]
    pub reported: Option<InvitePerson>,
    #[serde(default)]
    pub resolved_by: Option<InvitePerson>,
    #[serde(default)]
    pub resolved_at: Option<String>,
    #[serde(default)]
    pub inserted_at: Option<String>,
    #[serde(default)]
    pub messages: Vec<ReportedMessage>,
    /// Passed on by that instance's team (docs/federation.md section 11): no reporter here.
    #[serde(default)]
    pub source_domain: Option<String>,
    /// Passed on to that instance's team, and when.
    #[serde(default)]
    pub passed_to: Option<String>,
    #[serde(default)]
    pub passed_at: Option<String>,
    /// Where it can be passed on now (the reported person's instance).
    #[serde(default)]
    pub pass_on_to: Option<String>,
}

/// One message of a report's copy, as it was when the report was made.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportedMessage {
    pub id: String,
    #[serde(default)]
    pub author_id: Option<String>,
    #[serde(default)]
    pub author_name: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub attachments: Vec<ReportedAttachment>,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub edited_at: Option<String>,
    /// Without a zone (UTC).
    #[serde(default)]
    pub inserted_at: Option<String>,
    /// End-to-end encrypted: the server has no text of its own (docs/e2ee.md).
    #[serde(default)]
    pub encrypted: bool,
    /// Its text came from the reporter's app, not from the server.
    #[serde(default)]
    pub provided: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReportedAttachment {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
}

/// Who used or created an account invite.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvitePerson {
    pub id: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
}

/// The instance a person comes from, for a guest of another instance: their username is
/// `name@domain` (docs/federation.md 7.2). None for this instance's own accounts.
pub fn home_domain_of(username: &str) -> Option<&str> {
    username.rsplit_once('@').map(|(_, domain)| domain).filter(|d| !d.is_empty())
}

impl InvitePerson {
    /// Display name, else username.
    pub fn name(&self) -> &str {
        self.display_name.as_deref().or(self.username.as_deref()).unwrap_or("—")
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Invite {
    pub code: String,
    #[serde(default)]
    pub max_uses: Option<u64>,
    #[serde(default)]
    pub uses: u64,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub created_by: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub id: String,
    #[serde(default)]
    pub content: String,
    pub channel_id: String,
    #[serde(default)]
    pub channel_name: String,
    #[serde(default)]
    pub author_id: String,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub author_avatar: Option<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub attachment_count: u64,
    #[serde(default)]
    pub inserted_at: Option<String>,
}

/// `GET /api/servers/:id/search` — not wrapped in `data`, and `has_more`
/// is snake_case while the hits are camelCase.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct SearchPage {
    #[serde(default)]
    pub results: Vec<SearchHit>,
    #[serde(default)]
    pub has_more: bool,
}

/// The search box text, split the way the web client does it:
/// `from:name`, `has:link|image|file`, `is:pinned`, rest = words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchQuery {
    pub text: String,
    pub from: Option<String>,
    pub has: Option<String>,
    pub pinned: bool,
    pub channel_id: Option<String>,
}

impl SearchQuery {
    pub fn parse(raw: &str) -> Self {
        let mut q = Self::default();
        let mut words = Vec::new();
        for tok in raw.split_whitespace() {
            if let Some(v) = tok.strip_prefix("from:") {
                q.from = (!v.is_empty()).then(|| v.to_string());
            } else if let Some(v) = tok.strip_prefix("has:") {
                q.has = match v {
                    "link" | "image" => Some(v.to_string()),
                    "file" | "attachment" => Some("attachment".into()),
                    _ => None,
                };
            } else if tok == "is:pinned" || tok == "pinned:true" {
                q.pinned = true;
            } else {
                words.push(tok);
            }
        }
        q.text = words.join(" ");
        q
    }

    /// Nothing to send: the UI shows the filter hints instead.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty() && self.from.is_none() && self.has.is_none() && !self.pinned
    }

    pub fn to_query_string(&self, before: Option<&str>, limit: u32) -> String {
        let enc = |s: &str| url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
        let mut parts = vec![format!("limit={limit}")];
        if !self.text.is_empty() {
            parts.push(format!("q={}", enc(&self.text)));
        }
        if let Some(f) = &self.from {
            parts.push(format!("from={}", enc(f)));
        }
        if let Some(h) = &self.has {
            parts.push(format!("has={}", enc(h)));
        }
        if self.pinned {
            parts.push("pinned=true".into());
        }
        if let Some(c) = &self.channel_id {
            parts.push(format!("channel_id={}", enc(c)));
        }
        if let Some(b) = before {
            parts.push(format!("before={}", enc(b)));
        }
        parts.join("&")
    }
}

#[cfg(test)]
mod search_tests {
    use super::SearchQuery;

    #[test]
    fn parses_filters_like_the_web() {
        let q = SearchQuery::parse("from:ana has:file is:pinned hello world");
        assert_eq!(q.from.as_deref(), Some("ana"));
        assert_eq!(q.has.as_deref(), Some("attachment"));
        assert!(q.pinned);
        assert_eq!(q.text, "hello world");
        assert!(SearchQuery::parse("   ").is_empty());
        assert_eq!(SearchQuery::parse("a b").to_query_string(Some("m1"), 20), "limit=20&q=a+b&before=m1");
    }
}

/// Permission bits (`backend/lib/dissonance/servers/permissions.ex`).
pub mod permissions {
    pub const MANAGE_SERVER: i64 = 1 << 0;
    pub const MANAGE_CHANNELS: i64 = 1 << 1;
    pub const MANAGE_INVITES: i64 = 1 << 2;
    pub const MANAGE_MEMBERS: i64 = 1 << 3;
    pub const DELETE_MESSAGES: i64 = 1 << 4;
    pub const SEND_MESSAGES: i64 = 1 << 5;
    pub const ATTACH_FILES: i64 = 1 << 6;
    pub const CONNECT_VOICE: i64 = 1 << 7;
    pub const SPEAK_VOICE: i64 = 1 << 8;
    pub const VIDEO: i64 = 1 << 9;
    pub const MANAGE_ROLES: i64 = 1 << 10;
    pub const MANAGE_SOUNDS: i64 = 1 << 11;
    pub const MANAGE_EMOJIS: i64 = 1 << 12;
    pub const MUTE_MEMBERS: i64 = 1 << 13;
    pub const MOVE_MEMBERS: i64 = 1 << 14;
    pub const ALL: i64 = (1 << 15) - 1;
    /// Acting on other people: never on @everyone (R8). Same as the
    /// backend's `Permissions.moderation_permissions`.
    pub const MODERATION: i64 = MANAGE_MEMBERS | DELETE_MESSAGES | MUTE_MEMBERS | MOVE_MEMBERS;

    /// (bit, name key, what-it-allows key) in the translation catalogs,
    /// grouped like the web's role editor (`lib/permissions.ts`).
    pub const GENERAL: &[(i64, &str, &str)] = &[
        (MANAGE_SERVER, "permissions.manageServer", "permissions.manageServerHint"),
        (MANAGE_ROLES, "permissions.manageRoles", "permissions.manageRolesHint"),
        (MANAGE_CHANNELS, "permissions.manageChannels", "permissions.manageChannelsHint"),
        (MANAGE_INVITES, "permissions.manageInvites", "permissions.manageInvitesHint"),
        (MANAGE_MEMBERS, "permissions.manageMembers", "permissions.manageMembersHint"),
    ];
    pub const TEXT: &[(i64, &str, &str)] = &[
        (SEND_MESSAGES, "permissions.sendMessages", "permissions.sendMessagesHint"),
        (ATTACH_FILES, "permissions.attachFiles", "permissions.attachFilesHint"),
        (DELETE_MESSAGES, "permissions.deleteMessages", "permissions.deleteMessagesHint"),
    ];
    pub const VOICE: &[(i64, &str, &str)] = &[
        (CONNECT_VOICE, "permissions.connectVoice", "permissions.connectVoiceHint"),
        (SPEAK_VOICE, "permissions.speakVoice", "permissions.speakVoiceHint"),
        (MUTE_MEMBERS, "permissions.muteMembers", "permissions.muteMembersHint"),
        (MOVE_MEMBERS, "permissions.moveMembers", "permissions.moveMembersHint"),
        (VIDEO, "permissions.video", "permissions.videoHint"),
        (MANAGE_SOUNDS, "permissions.manageSounds", "permissions.manageSoundsHint"),
        (MANAGE_EMOJIS, "permissions.manageEmojis", "permissions.manageEmojisHint"),
    ];

    /// Roles the roles screen suggests (R7): new servers only get @everyone.
    /// (name key, what-it-does key, English name a server from before R7
    /// already has, color, permissions): same as the web's `ROLE_SUGGESTIONS`.
    pub const SUGGESTIONS: &[(&str, &str, &str, &str, i64)] = &[
        ("serverSettings.roles.suggest.admin", "serverSettings.roles.suggest.adminHint", "Admin", "#E74C3C", ALL & !MANAGE_SERVER),
        (
            "serverSettings.roles.suggest.moderator",
            "serverSettings.roles.suggest.moderatorHint",
            "Moderator",
            "#3498DB",
            DELETE_MESSAGES | MANAGE_INVITES | SEND_MESSAGES | ATTACH_FILES | CONNECT_VOICE | SPEAK_VOICE | MUTE_MEMBERS | MOVE_MEMBERS,
        ),
    ];

    pub fn has(perms: i64, bit: i64) -> bool {
        perms & bit == bit
    }
}

impl ServerDetail {
    /// Effective permissions of `user_id` here: everything for the owner,
    /// else @everyone plus every role they hold.
    pub fn permissions_of(&self, user_id: &str) -> i64 {
        if self.owner_id.as_deref() == Some(user_id) {
            return permissions::ALL;
        }
        let Some(member) = self.members.iter().find(|m| m.user_id == user_id) else { return 0 };
        let mut held: Vec<&str> = member.role_ids.iter().map(String::as_str).collect();
        if let Some(r) = &member.role {
            held.push(r.id.as_str());
        }
        self.roles
            .iter()
            .filter(|r| r.is_default || held.contains(&r.id.as_str()))
            .fold(0, |acc, r| acc | r.permissions)
    }
}

#[cfg(test)]
mod permission_tests {
    use super::*;

    fn role(id: &str, perms: i64, default: bool) -> Role {
        Role { id: id.into(), name: id.into(), permissions: perms, position: 0, is_default: default, color: None, hoist: false, member_count: 0 }
    }

    #[test]
    fn permissions_add_up_and_owner_has_all() {
        let detail = ServerDetail {
            id: "s".into(),
            name: "s".into(),
            description: None,
            icon_url: None,
            owner_id: Some("owner".into()),
            roles: vec![role("everyone", 480, true), role("mod", permissions::MANAGE_CHANNELS, false)],
            categories: vec![],
            channels: vec![],
            members: vec![
                Member { user_id: "a".into(), display_name: "a".into(), avatar_url: None, role: None, role_ids: vec!["mod".into()], color: None, username: None, joined_at: None, account_created_at: None, voice_muted: None, timed_out_until: None, supporter: false },
                Member { user_id: "b".into(), display_name: "b".into(), avatar_url: None, role: None, role_ids: vec![], color: None, username: None, joined_at: None, account_created_at: None, voice_muted: None, timed_out_until: None, supporter: false },
            ],
            welcome_channel_id: None,
            auto_moderation: false,
            allow_guests: true,
            plan: None,
            banner_from: None,
            banner_to: None,
            created_at: None,
            viewer_is_platform_admin: false,
        };
        assert_eq!(detail.permissions_of("owner"), permissions::ALL);
        assert_eq!(detail.permissions_of("a"), 480 | permissions::MANAGE_CHANNELS);
        assert_eq!(detail.permissions_of("b"), 480);
        assert_eq!(detail.permissions_of("nobody"), 0);
        assert!(permissions::has(480, permissions::SEND_MESSAGES));
        assert!(!permissions::has(480, permissions::MANAGE_SERVER));
    }

    #[test]
    fn moderator_payloads_parse() {
        let m: MemberMessage = serde_json::from_value(serde_json::json!({
            "id": "m1", "content": "oi", "channelId": "c1", "authorId": "u1", "authorName": "Ana",
            "insertedAt": "2026-11-02T12:00:00Z", "reactions": [], "attachments": [], "channelName": "geral"
        }))
        .unwrap();
        assert_eq!((m.message.id.as_str(), m.channel_name.as_deref()), ("m1", Some("geral")));
        let o: MemberOverview = serde_json::from_value(serde_json::json!({
            "messages": 12, "links": 1, "media": 0, "permissions": 480,
            "inviteCode": "abc", "invitedBy": { "id": "u2", "displayName": "Bia", "avatarUrl": null }
        }))
        .unwrap();
        assert_eq!((o.messages, o.invite_code.as_deref(), o.invited_by.map(|b| b.display_name)), (12, Some("abc"), Some("Bia".into())));
    }

    #[test]
    fn role_editor_rows_cover_every_permission_once() {
        use permissions::*;
        let bits: Vec<i64> = GENERAL.iter().chain(TEXT).chain(VOICE).map(|(b, _, _)| *b).collect();
        assert_eq!(bits.iter().fold(0, |a, b| a | b), ALL, "a permission has no row in the role editor");
        assert_eq!(bits.iter().map(|b| b.count_ones()).sum::<u32>(), ALL.count_ones(), "a permission has two rows");
    }
}

#[cfg(test)]
mod admin_tests {
    use super::*;

    #[test]
    fn reads_a_report_with_its_copy() {
        let json = r#"{"id":"r1","status":"open","reason":null,"messageId":"m2","conversationId":"c1",
            "reporter":{"id":"a","displayName":"Ana","username":"ana"},"reported":{"id":"b","displayName":null,"username":"beto"},
            "resolvedBy":null,"resolvedAt":null,"insertedAt":"2026-11-09T15:42:10.123456Z",
            "messages":[{"id":"m1","authorId":"a","authorName":"Ana","content":"oi","attachments":[],"deleted":false,"editedAt":null,"insertedAt":"2026-11-09T15:30:00"},
                        {"id":"m2","authorId":"b","authorName":null,"content":null,"attachments":[{"url":"/u/x.png","filename":"x.png"}],"deleted":true,"editedAt":null,"insertedAt":"2026-11-09T15:31:00"}]}"#;
        let r: AdminReport = serde_json::from_str(json).unwrap();
        assert_eq!(r.status, "open");
        assert_eq!(r.reported.as_ref().unwrap().name(), "beto");
        assert_eq!(r.messages.len(), 2);
        assert!(r.messages[1].deleted);
        assert_eq!(r.messages[1].attachments[0].filename.as_deref(), Some("x.png"));
        // The list leaves the copy out.
        let list: Vec<AdminReport> = serde_json::from_str(r#"[{"id":"r1","status":"resolved","messageId":"m2"}]"#).unwrap();
        assert!(list[0].messages.is_empty());
    }

    #[test]
    fn reads_the_admin_server_search_and_log() {
        let json = r#"[{"id":"s1","name":"Casa Azul","iconUrl":null,"owner":{"id":"u1","displayName":"Dona"},
            "memberCount":3,"inside":"hidden",
            "channels":[{"id":"c1","name":"geral","type":"text","isDefault":true},{"id":"c2","name":"Voz","type":"voice","isDefault":false}]}]"#;
        let list: Vec<AdminServer> = serde_json::from_str(json).unwrap();
        assert_eq!(list[0].inside.as_deref(), Some("hidden"));
        assert_eq!(list[0].owner.as_ref().unwrap().name(), "Dona");
        assert_eq!(list[0].channels[1].channel_type, "voice");
        assert!(list[0].channels[0].is_default);

        let json = r#"[{"id":"l1","action":"server.enter_hidden","targetType":"server","targetId":"s1",
            "metadata":{"name":"Casa Azul","ip":"10.0.0.1"},"actor":{"id":"a","displayName":"Staff","username":"staff"},
            "insertedAt":"2026-11-09T14:26:48.123456Z"}]"#;
        let log: Vec<AdminLogEntry> = serde_json::from_str(json).unwrap();
        assert_eq!(log[0].metadata["name"], "Casa Azul");
        assert_eq!(log[0].actor.as_ref().unwrap().name(), "Staff");
    }

    #[test]
    fn the_server_lists_say_hidden_and_platform_admin() {
        let summary: ServerSummary = serde_json::from_str(r#"{"id":"s1","name":"A","hidden":true}"#).unwrap();
        assert!(summary.hidden);
        let old: ServerSummary = serde_json::from_str(r#"{"id":"s1","name":"A"}"#).unwrap();
        assert!(!old.hidden);
        let detail: ServerDetail = serde_json::from_str(r#"{"id":"s1","name":"A","viewerIsPlatformAdmin":true}"#).unwrap();
        assert!(detail.viewer_is_platform_admin);
    }
}

// ---------------------------------------------------------------------------
// Polls, focus mode, reminders
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedBy {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PollOption {
    pub id: String,
    pub text: String,
    /// User ids.
    #[serde(default)]
    pub votes: Vec<String>,
    #[serde(default)]
    pub is_community_suggestion: bool,
    #[serde(default)]
    pub suggested_by: Option<SuggestedBy>,
    /// A moment ("Sábado, 21/11 às 18:00"): the most voted one goes into calendars when the
    /// poll ends (`crate::calendar`).
    #[serde(default)]
    pub starts_at: Option<String>,
}

/// The calendar event a date poll's winner became (`Poll::event`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PollEvent {
    pub id: String,
    pub option_id: Option<String>,
    pub starts_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PollComment {
    pub id: String,
    #[serde(default)]
    pub author_id: String,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub author_avatar: Option<String>,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub inserted_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Poll {
    pub id: String,
    /// "channel" | "dm"
    #[serde(default)]
    pub scope: String,
    /// Channel id, or the conversation id for DM polls.
    #[serde(default)]
    pub channel_id: String,
    #[serde(default)]
    pub author_id: String,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub author_avatar: Option<String>,
    pub title: String,
    #[serde(default)]
    pub options: Vec<PollOption>,
    #[serde(default)]
    pub allow_suggestions: bool,
    #[serde(default)]
    pub multiple_choice: bool,
    #[serde(default = "default_true")]
    pub allow_comments: bool,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub comments: Vec<PollComment>,
    #[serde(default)]
    pub inserted_at: Option<String>,
    /// Once it ended: the calendar event its most voted date became.
    #[serde(default)]
    pub event: Option<PollEvent>,
}

impl Poll {
    /// Closed by the author, or past its deadline (`now` as RFC 3339 UTC).
    pub fn is_closed_at(&self, now_rfc3339: &str) -> bool {
        self.closed || self.expires_at.as_deref().is_some_and(|e| e <= now_rfc3339)
    }

    pub fn total_votes(&self) -> usize {
        self.options.iter().map(|o| o.votes.len()).sum()
    }

    /// Distinct people who voted on anything.
    pub fn voters(&self) -> usize {
        let mut ids: Vec<&str> = self.options.iter().flat_map(|o| o.votes.iter().map(String::as_str)).collect();
        ids.sort_unstable();
        ids.dedup();
        ids.len()
    }

    pub fn voted(&self, user_id: &str, option_id: &str) -> bool {
        self.options.iter().any(|o| o.id == option_id && o.votes.iter().any(|v| v == user_id))
    }
}

/// `[POLL:<id>] title` — how a poll is announced in a text channel.
pub fn poll_tag(content: &str) -> Option<(&str, &str)> {
    let rest = content.strip_prefix("[POLL:")?;
    let (id, title) = rest.split_once(']')?;
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return None;
    }
    Some((id, title.trim()))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusAuthor {
    #[serde(default)]
    pub author_id: String,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub count: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusLink {
    pub url: String,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub message_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusMention {
    #[serde(default)]
    pub message_id: String,
    #[serde(default)]
    pub author_name: String,
    /// "user" | "everyone"
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub preview: String,
}

/// What happened in a muted channel since you muted it / last read.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FocusSummary {
    #[serde(default)]
    pub since: Option<String>,
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub authors: Vec<FocusAuthor>,
    #[serde(default)]
    pub links: Vec<FocusLink>,
    #[serde(default)]
    pub mentions: Vec<FocusMention>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: String,
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub server_id: Option<String>,
    #[serde(default)]
    pub channel_id: String,
    #[serde(default)]
    pub message_id: String,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub preview: String,
    #[serde(default)]
    pub remind_at: Option<String>,
    #[serde(default)]
    pub due: bool,
}

#[cfg(test)]
mod poll_tests {
    use super::*;

    #[test]
    fn poll_tags_parse() {
        assert_eq!(poll_tag("[POLL:abc-1] When?"), Some(("abc-1", "When?")));
        assert_eq!(poll_tag("[POLL:] x"), None);
        assert_eq!(poll_tag("hello [POLL:x]"), None);
    }
}

// ---------------------------------------------------------------------------
// Drawing over screen shares
// ---------------------------------------------------------------------------

/// A point in the shared video, 0..1 on both axes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DrawPoint {
    pub x: f32,
    pub y: f32,
}

/// One stroke, as the web client's `ScreenShareAnnotation` sends it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stroke {
    pub id: String,
    pub points: Vec<DrawPoint>,
    /// `#rrggbb`
    pub color: String,
    pub width: f32,
    /// Laser ink fades out after two seconds.
    pub is_laser: bool,
    /// Unix ms: when it arrived here (every computer's clock is a little
    /// different, so the sender's is replaced on arrival).
    pub created_at: u64,
    /// Who drew it (LiveKit identity = user id): the participant who sent it,
    /// set on arrival and never taken from the packet.
    #[serde(default, skip)]
    pub author: String,
    /// Still being drawn: it grows with each `live` message and the finished stroke replaces
    /// it. Set on arrival, never sent.
    #[serde(default, skip)]
    pub live: bool,
}

/// A stroke still being drawn that hears nothing more for this long went with its sender
/// (they left, or their app closed mid-stroke): it goes too.
pub const LIVE_STALE_MS: u64 = 15_000;

/// How long laser strokes stay visible.
pub const LASER_LIFE_MS: u64 = 2000;

/// How long pen strokes may stay on a live, in seconds, as the person sharing
/// chose (the web's `DRAW_FADES`); 0 = until someone erases them.
pub const DRAW_FADES: [u32; 5] = [0, 10, 30, 60, 300];

/// The last part of a pen stroke's time, while it fades out.
pub const FADE_OUT_MS: u64 = 1000;

/// A time from the wire: anything not offered (an older app sends none) is
/// "until erased".
pub fn draw_fade(v: Option<u32>) -> u32 {
    v.filter(|f| DRAW_FADES.contains(f)).unwrap_or(0)
}

impl Stroke {
    /// How long it stays on screen under `fade` (ms); None for pen ink that stays.
    pub fn life_ms(&self, fade: u32) -> Option<u64> {
        if self.is_laser {
            Some(LASER_LIFE_MS)
        } else if fade > 0 {
            Some(u64::from(fade) * 1000)
        } else {
            None
        }
    }

    /// Whether it is still on screen at `now`.
    pub fn shown_at(&self, fade: u32, now: u64) -> bool {
        if self.live && now.saturating_sub(self.created_at) >= LIVE_STALE_MS {
            return false;
        }
        self.life_ms(fade).map_or(true, |life| now.saturating_sub(self.created_at) < life)
    }

    /// How visible it is at `now`: laser ink fades all along, pen ink over
    /// its last second.
    pub fn opacity(&self, fade: u32, now: u64) -> f32 {
        let Some(life) = self.life_ms(fade) else { return 1.0 };
        let left = life.saturating_sub(now.saturating_sub(self.created_at)) as f32;
        let span = if self.is_laser { LASER_LIFE_MS } else { FADE_OUT_MS.min(life) } as f32;
        (left / span).clamp(0.0, 1.0)
    }
}

/// Who may draw on a live, as the person sharing chose (the web's
/// `DrawPolicy`): everyone, the laser only, or nobody.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DrawPolicy {
    #[default]
    All,
    Laser,
    Off,
}

impl DrawPolicy {
    pub const ALL: [DrawPolicy; 3] = [DrawPolicy::All, DrawPolicy::Laser, DrawPolicy::Off];

    /// Whether a stroke (`laser` or pen) may be drawn under this choice.
    pub fn allows(self, laser: bool) -> bool {
        match self {
            DrawPolicy::All => true,
            DrawPolicy::Laser => laser,
            DrawPolicy::Off => false,
        }
    }
}

/// Wire form: `{"dissonance_draw": {type, targetSharerId, stroke?, ids?}}`
/// (the web's `lib/drawStrokes.ts`):
///
/// - `stroke`: a finished stroke. It replaces the one of the same id that `live` drew.
/// - `live` (`from`): a stroke still being drawn, sent as it grows: its points from index
///   `from` on. An older app ignores it and waits for `stroke`, as before.
/// - `erase` (`ids`): the sender removes some of their own strokes.
/// - `clear`: from the person sharing, everything on their live goes; from
///   anyone else (an older app's trash key), only that person's strokes.
/// - `policy`: from the person sharing, who may draw on their live; strokes it
///   doesn't allow are dropped on arrival. With it, `fade`: how many seconds
///   pen strokes stay (`DRAW_FADES`; none = until erased).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawEvent {
    #[serde(rename = "type")]
    pub kind: String,
    pub target_sharer_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<Stroke>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<DrawPolicy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade: Option<u32>,
    /// `live`: where in the stroke its points start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<usize>,
}

impl DrawEvent {
    /// A message about `target`'s live with nothing but its kind.
    pub fn bare(kind: &str, target: String) -> Self {
        Self { kind: kind.into(), target_sharer_id: target, stroke: None, ids: Vec::new(), policy: None, fade: None, from: None }
    }
}

impl DrawEvent {
    /// A stroke still being drawn: `points` are the ones from index `from` on.
    pub fn live(target: String, mut stroke: Stroke, from: usize) -> Self {
        stroke.live = false;
        Self { stroke: Some(stroke), from: Some(from), ..Self::bare("live", target) }
    }

    pub fn to_packet(&self) -> Vec<u8> {
        serde_json::json!({ "dissonance_draw": self }).to_string().into_bytes()
    }

    /// `None` for packets that aren't ours (call chat etc. use streams).
    pub fn from_packet(bytes: &[u8]) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
        serde_json::from_value(v.get("dissonance_draw")?.clone()).ok()
    }
}

#[cfg(test)]
mod draw_tests {
    use super::*;

    #[test]
    fn draw_packets_round_trip_in_the_web_format() {
        let ev = DrawEvent {
            kind: "stroke".into(),
            target_sharer_id: "u1".into(),
            stroke: Some(Stroke { id: "s1".into(), points: vec![DrawPoint { x: 0.1, y: 0.2 }], color: "#f23f43".into(), width: 3.0, is_laser: false, created_at: 5, author: "me".into(), live: false }),
            ids: Vec::new(),
            policy: None,
            fade: None,
            from: None,
        };
        let bytes = ev.to_packet();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("\"targetSharerId\":\"u1\"") && text.contains("\"isLaser\":false") && text.contains("\"createdAt\":5"));
        // The author never travels: whoever sent it is.
        assert!(!text.contains("author") && !text.contains("\"ids\""));
        let back = DrawEvent::from_packet(&bytes).unwrap();
        let stroke = back.stroke.unwrap();
        assert_eq!(stroke.points[0].x, 0.1);
        assert_eq!(stroke.author, "");
        assert!(DrawEvent::from_packet(br#"{"other":1}"#).is_none());

        let erase = DrawEvent { ids: vec!["s1".into()], ..DrawEvent::bare("erase", "u1".into()) };
        let text = String::from_utf8(erase.to_packet()).unwrap();
        assert!(text.contains("\"ids\":[\"s1\"]"));
        assert_eq!(DrawEvent::from_packet(text.as_bytes()).unwrap().ids, vec!["s1".to_string()]);

        let policy = DrawEvent { policy: Some(DrawPolicy::Laser), ..DrawEvent::bare("policy", "u1".into()) };
        let text = String::from_utf8(policy.to_packet()).unwrap();
        assert!(text.contains("\"policy\":\"laser\""));
        assert_eq!(DrawEvent::from_packet(text.as_bytes()).unwrap().policy, Some(DrawPolicy::Laser));
        assert!(DrawPolicy::Laser.allows(true) && !DrawPolicy::Laser.allows(false) && !DrawPolicy::Off.allows(true));
    }

    #[test]
    fn a_stroke_being_drawn_travels_in_pieces() {
        let part = Stroke { id: "s1".into(), points: vec![DrawPoint { x: 0.5, y: 0.25 }], color: "#fff".into(), width: 3.0, is_laser: false, created_at: 0, author: "me".into(), live: true };
        let text = String::from_utf8(DrawEvent::live("u1".into(), part, 7).to_packet()).unwrap();
        assert!(text.contains("\"type\":\"live\"") && text.contains("\"from\":7"));
        assert!(!text.contains("author") && !text.contains("\"live\":true"));
        let back = DrawEvent::from_packet(text.as_bytes()).unwrap();
        assert_eq!((back.kind.as_str(), back.from), ("live", Some(7)));
        assert!(!back.stroke.unwrap().live);
        // A finished stroke carries no `from`.
        let done = DrawEvent { stroke: Some(Stroke { id: "s".into(), points: vec![], color: "#fff".into(), width: 3.0, is_laser: false, created_at: 0, author: String::new(), live: false }), ..DrawEvent::bare("stroke", "u1".into()) };
        assert!(!String::from_utf8(done.to_packet()).unwrap().contains("from"));
    }

    #[test]
    fn how_long_pen_strokes_stay_travels_with_the_policy() {
        let ev = DrawEvent { policy: Some(DrawPolicy::All), fade: Some(30), ..DrawEvent::bare("policy", "u1".into()) };
        let text = String::from_utf8(ev.to_packet()).unwrap();
        assert!(text.contains("\"fade\":30"));
        assert_eq!(draw_fade(DrawEvent::from_packet(text.as_bytes()).unwrap().fade), 30);
        // An older app sends none; a time we don't offer means the same: until erased.
        let old = DrawEvent::from_packet(br#"{"dissonance_draw":{"type":"policy","policy":"all","targetSharerId":"u1"}}"#).unwrap();
        assert_eq!(draw_fade(old.fade), 0);
        assert_eq!(draw_fade(Some(7)), 0);
    }

    #[test]
    fn pen_ink_goes_after_its_time_and_fades_over_the_last_second() {
        let pen = Stroke { id: "p".into(), points: vec![], color: "#fff".into(), width: 3.0, is_laser: false, created_at: 0, author: String::new(), live: false };
        let laser = Stroke { is_laser: true, ..pen.clone() };
        assert!(pen.shown_at(0, 1_000_000) && pen.opacity(0, 1_000_000) == 1.0);
        assert!(pen.shown_at(10, 9_999) && !pen.shown_at(10, 10_000));
        assert_eq!(pen.opacity(10, 8_000), 1.0);
        assert!((pen.opacity(10, 9_500) - 0.5).abs() < 1e-6);
        assert!(!laser.shown_at(0, LASER_LIFE_MS) && (laser.opacity(0, 1_000) - 0.5).abs() < 1e-6);
    }
}

// ---------------------------------------------------------------------------
// Admin
// ---------------------------------------------------------------------------

/// A number of the period and the same number in the period right before it.
#[derive(Debug, Clone, Copy, Deserialize, Default, PartialEq)]
pub struct Kpi {
    #[serde(default, deserialize_with = "null_as_default")]
    pub value: f64,
    #[serde(default, deserialize_with = "null_as_default")]
    pub previous: f64,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AnalyticsKpis {
    #[serde(default)]
    pub messages: Kpi,
    #[serde(default)]
    pub active_users: Kpi,
    #[serde(default)]
    pub avg_daily_active: Kpi,
    #[serde(default)]
    pub new_members: Kpi,
    /// Only for the whole platform (`value` null with a server filter).
    #[serde(default)]
    pub direct_messages: Option<Kpi>,
    #[serde(default)]
    pub voice_minutes: Kpi,
    #[serde(default)]
    pub voice_users: Kpi,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DailyPoint {
    /// `YYYY-MM-DD` (a local day in America/Sao_Paulo).
    #[serde(default)]
    pub date: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub messages: u64,
    #[serde(default, deserialize_with = "null_as_default")]
    pub active_users: u64,
    #[serde(default, deserialize_with = "null_as_default")]
    pub new_members: u64,
    #[serde(default)]
    pub direct_messages: Option<u64>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub voice_minutes: u64,
    /// Different people in voice that day (0 from an older server).
    #[serde(default, deserialize_with = "null_as_default")]
    pub voice_users: u64,
}

/// A cell of the voice heatmap: minutes in voice at that weekday and local hour.
#[derive(Debug, Clone, Deserialize)]
pub struct VoiceHeatCell {
    /// 1 = Monday … 7 = Sunday.
    #[serde(default)]
    pub weekday: u32,
    #[serde(default)]
    pub hour: u32,
    #[serde(default)]
    pub minutes: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HeatCell {
    /// 1 = Monday … 7 = Sunday.
    #[serde(default)]
    pub weekday: u32,
    #[serde(default)]
    pub hour: u32,
    #[serde(default)]
    pub messages: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusCount {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub count: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineUser {
    pub id: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub in_voice: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AdminOnline {
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub in_voice: u64,
    #[serde(default)]
    pub by_status: Vec<StatusCount>,
    #[serde(default)]
    pub users: Vec<OnlineUser>,
}

/// A row of a ranking: channels, voice channels, people, servers.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RankRow {
    #[serde(default)]
    pub id: String,
    /// Channel or server name; a person's display name. Empty when deleted.
    #[serde(default, alias = "displayName", deserialize_with = "null_as_default")]
    pub name: String,
    /// The channel's server.
    #[serde(default, deserialize_with = "null_as_default")]
    pub server: String,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub messages: u64,
    #[serde(default, deserialize_with = "null_as_default")]
    pub minutes: u64,
    #[serde(default, deserialize_with = "null_as_default")]
    pub people: u64,
    #[serde(default, deserialize_with = "null_as_default")]
    pub active_days: u64,
    #[serde(default, deserialize_with = "null_as_default")]
    pub active_users: u64,
    #[serde(default, deserialize_with = "null_as_default")]
    pub members: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopGame {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub total_seconds: u64,
    #[serde(default)]
    pub players: u64,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct StorageStat {
    #[serde(default)]
    pub files: u64,
    #[serde(default)]
    pub bytes: u64,
}

/// What exists now (people or members, servers, channels, files).
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AnalyticsTotals {
    #[serde(default)]
    pub users: Option<u64>,
    #[serde(default)]
    pub servers: Option<u64>,
    #[serde(default)]
    pub members: Option<u64>,
    #[serde(default)]
    pub text_channels: u64,
    #[serde(default)]
    pub voice_channels: u64,
    #[serde(default)]
    pub storage: StorageStat,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnalyticsServer {
    pub id: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct AnalyticsPeriod {
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub days: u32,
}

/// `GET /api/admin/analytics/v2` (docs/analytics.md): the BI read from the daily aggregates.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Analytics {
    #[serde(default)]
    pub generated_at: Option<String>,
    #[serde(default)]
    pub period: AnalyticsPeriod,
    #[serde(default)]
    pub server: Option<AnalyticsServer>,
    /// Days before this one may still read zero: the history is being rolled up.
    #[serde(default)]
    pub rolled_up_from: Option<String>,
    #[serde(default)]
    pub kpis: AnalyticsKpis,
    #[serde(default)]
    pub daily: Vec<DailyPoint>,
    #[serde(default)]
    pub previous_daily: Vec<DailyPoint>,
    #[serde(default)]
    pub heatmap: Vec<HeatCell>,
    /// The same grid for minutes in voice (empty from an older server).
    #[serde(default)]
    pub voice_heatmap: Vec<VoiceHeatCell>,
    #[serde(default)]
    pub top_channels: Vec<RankRow>,
    #[serde(default)]
    pub top_voice_channels: Vec<RankRow>,
    #[serde(default)]
    pub top_users: Vec<RankRow>,
    /// Most minutes in voice (empty from an older server).
    #[serde(default)]
    pub top_voice_users: Vec<RankRow>,
    #[serde(default)]
    pub top_servers: Vec<RankRow>,
    #[serde(default)]
    pub top_games: Vec<TopGame>,
    #[serde(default)]
    pub totals: AnalyticsTotals,
    #[serde(default)]
    pub online: AdminOnline,
}

/// Someone I blocked (Settings › Blocked).
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BlockedUser {
    pub user_id: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub blocked_at: Option<String>,
}

/// One signed-in session of the account (Settings › Sessions). The server
/// describes the device from its user agent; no IP or place.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UserSession {
    pub id: String,
    /// "desktop", "mobile", "browser" or "unknown".
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub os: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub last_seen_at: Option<String>,
    #[serde(default)]
    pub current: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminUser {
    pub id: String,
    /// `null` for password accounts without an e-mail.
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub role: String,
    /// Set while the account is suspended (it can't sign in).
    #[serde(default)]
    pub suspended_at: Option<String>,
    /// Two-factor sign-in is on (never the secret).
    #[serde(default)]
    pub two_factor: bool,
    #[serde(default)]
    pub inserted_at: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggested_roles_match_what_servers_used_to_get() {
        let admin = permissions::SUGGESTIONS.iter().find(|s| s.2 == "Admin").unwrap();
        assert_eq!(admin.4 & permissions::MANAGE_SERVER, 0);
        assert!(permissions::has(admin.4, permissions::MANAGE_ROLES));
        let moderator = permissions::SUGGESTIONS.iter().find(|s| s.2 == "Moderator").unwrap();
        assert_eq!(moderator.4, 0b110000111110100);
        assert!(!permissions::has(moderator.4, permissions::MANAGE_ROLES));
    }

    #[test]
    fn channel_message_in_uses_backend_field_names() {
        let body = ChannelMessageIn {
            content: "hi".into(),
            reply_to_id: Some("abc".into()),
            attachments: None,
        };
        let json = serde_json::to_value(&body).unwrap();
        // The backend reads `params["reply_to_id"]` (snake_case), not `replyToId`.
        assert_eq!(json["reply_to_id"], "abc");
        assert!(json.get("replyToId").is_none());
        assert_eq!(json["content"], "hi");
    }

    #[test]
    fn presence_meta_reads_the_backend_snake_case_keys() {
        // A real `presence_diff` join from the backend.
        let m: PresenceMeta = serde_json::from_value(serde_json::json!({
            "avatar_url": null, "display_name": "Ana Souza", "online_at": 1793663243,
            "phx_ref": "GORfN6yw", "status": "away", "user_id": "u1",
            "voice_channel_id": "c1", "voice_deafened": false, "voice_joined_at": 1793663244,
            "voice_muted": true, "voice_sharing": false
        }))
        .unwrap();
        assert_eq!(m.display_name.as_deref(), Some("Ana Souza"));
        assert_eq!(m.status.as_deref(), Some("away"));
        assert_eq!(m.voice_channel_id.as_deref(), Some("c1"));
        assert_eq!(m.voice_muted, Some(true));
        assert_eq!(m.voice_joined_at, Some(1793663244));
    }

    #[test]
    fn attachment_only_message_with_null_content_decodes() {
        // The backend sends `content: null` when a message is just an
        // attachment; one such message used to fail the whole history page.
        let m: Message = serde_json::from_value(serde_json::json!({
            "id": "m1",
            "content": null,
            "channelId": "c1",
            "authorId": "u1",
            "authorName": null,
            "kind": null,
            "attachments": [{
                "id": "a1", "url": "/uploads/a.png", "filename": "a.png",
                "size": 10, "contentType": "image/png", "width": null, "height": null
            }],
            "insertedAt": "2026-11-02T21:37:32Z"
        }))
        .unwrap();
        assert_eq!(m.content, "");
        assert_eq!(m.author_name, "");
        assert_eq!(m.attachments.len(), 1);
    }
}

/// A GIF as the picker's backend returns it (`Dissonance.Gifs`): from the
/// provider search, the favorites or the server's own library. `url` is
/// what gets sent in a message; `preview` is the light grid rendition.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Gif {
    /// Favorites: the favorite's id (removal); search: the provider's id.
    pub id: Option<String>,
    pub url: String,
    pub preview: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub title: String,
    /// Server library only: who posted it.
    pub author: Option<String>,
}

/// A server's sticker (`Dissonance.Stickers`): sent alone as `<sticker:id>`,
/// shown big; usable by members of its server anywhere.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Sticker {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    /// A related emoji (search, the picker's footer).
    pub emoji: Option<String>,
    pub url: String,
    pub animated: bool,
    pub server_id: String,
    /// Only in the "usable" list.
    pub server_name: Option<String>,
    /// `<sticker:id>`, what a message carries.
    pub token: String,
}

/// Assisted moderation of a server (`GET /api/servers/:id/automod`, backend
/// `Dissonance.AutoMod`): nothing is deleted or punished by itself.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoModSettings {
    #[serde(default)]
    pub enabled: bool,
    /// The owner's banned words and phrases.
    #[serde(default)]
    pub words: Vec<String>,
    /// The Dissonance server has an Anthropic key: suspect messages are read by Claude.
    #[serde(default)]
    pub ai_available: bool,
    /// Flags waiting for a moderator.
    #[serde(default)]
    pub open: u32,
}

/// A message assisted moderation flagged, as the moderators review it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModFlag {
    pub id: String,
    #[serde(default)]
    pub channel_id: String,
    #[serde(default)]
    pub channel_name: Option<String>,
    #[serde(default)]
    pub message_id: Option<String>,
    #[serde(default)]
    pub author: Option<ModFlagPerson>,
    /// The message as it was when flagged.
    #[serde(default)]
    pub content: String,
    /// The messages before it in the channel, oldest first.
    #[serde(default)]
    pub context: Vec<ModFlagLine>,
    /// words, scam, spam, mentions, hate, harassment, threat, sexual, self_harm, minors,
    /// other, unclassified.
    #[serde(default)]
    pub categories: Vec<String>,
    /// low, medium, high.
    #[serde(default)]
    pub severity: String,
    /// Claude's one-sentence reason (none for the rules).
    #[serde(default)]
    pub reason: Option<String>,
    /// rules or ai.
    #[serde(default)]
    pub source: String,
    /// open, dismissed or actioned.
    #[serde(default)]
    pub status: String,
    /// dismiss, delete, timeout, kick or ban.
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub reviewed_by: Option<ModFlagPerson>,
    #[serde(default)]
    pub reviewed_at: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModFlagPerson {
    pub id: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModFlagLine {
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub content: String,
}

/// One entry of a server's list of bans (`GET /api/servers/:id/bans`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerBan {
    pub user_id: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub banned_at: Option<String>,
    #[serde(default)]
    pub banned_by: Option<BanActor>,
}

/// Who banned someone.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BanActor {
    pub id: String,
    #[serde(default)]
    pub display_name: String,
}

/// When `timed_out_until` (ISO 8601) is still ahead: the end, else None.
pub fn active_timeout(until: Option<&str>) -> Option<chrono::DateTime<chrono::Utc>> {
    let end = chrono::DateTime::parse_from_rfc3339(until?).ok()?.with_timezone(&chrono::Utc);
    (end > chrono::Utc::now()).then_some(end)
}

#[cfg(test)]
mod wow_status_tests {
    use super::WowForeverStatus as S;

    #[test]
    fn came_back_only_from_down_to_online() {
        assert!(S::came_back(Some("offline"), "online"));
        assert!(S::came_back(Some("degraded"), "online"));
        // The first answer, an unknown one, or still down: nothing to say.
        assert!(!S::came_back(None, "online"));
        assert!(!S::came_back(Some("unknown"), "online"));
        assert!(!S::came_back(Some("online"), "online"));
        assert!(!S::came_back(Some("offline"), "degraded"));
        assert!(!S::came_back(Some("offline"), "weird"));
    }
}
