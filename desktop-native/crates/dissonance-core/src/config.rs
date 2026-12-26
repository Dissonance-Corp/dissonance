//! Application config and data paths, persisted locally (token goes to the OS
//! credential store instead — see [`crate::secrets`]).

use anyhow::Context;
use directories::ProjectDirs;
use std::path::PathBuf;

pub const DEFAULT_SERVER_URL: &str = "https://www.dissonance.com.br";
/// Addresses the official server had before. A saved config that still
/// points at one of them is moved to [`DEFAULT_SERVER_URL`] on load.
const RETIRED_SERVER_URLS: &[&str] = &["https://dissonance.arida.net.br"];
pub const APP_ID: &str = "br.net.arida.dissonance";
pub const KEYRING_SERVICE: &str = "dissonance";
pub const KEYRING_ENTRY: &str = "session";
pub const DEEP_LINK_SCHEME: &str = "dissonance";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Config {
    /// Deployment the client talks to (origin, e.g. https://...)
    pub server_url: String,
    /// Game detection on by default; the user can disable locally too.
    pub show_game_activity: bool,
    /// Keep the Dissonance addon in WoW: Forever and show my character
    /// (on by default, like the Electron app's tray switch; Windows).
    pub wow_addon: bool,
    /// Notify when the window is unfocused and messages arrive.
    pub notifications: bool,
    /// Mic encoding profile for voice channels.
    pub voice_quality: VoiceQuality,
    /// Devices, levels and processing for the voice pipeline.
    pub audio: AudioConfig,
    /// Voice channels with an E2EE passphrase (the passphrases themselves
    /// live in the OS credential store, never in this file).
    pub e2ee_channels: Vec<String>,
    /// Look & feel (theme, accent, text size, density).
    pub appearance: AppearanceConfig,
    /// Closing the window keeps the app in the tray (Windows).
    pub close_to_tray: bool,
    /// "Permitir que peçam o controle da minha tela" (`remote_control`). Off unless turned on.
    pub allow_remote_control: bool,
    /// The short note under your name (web "recado"; kept on this machine,
    /// like the web keeps it in the browser).
    pub custom_status: String,
    /// Screen share: quality, frame rate and the screen's sound.
    pub live: LiveSettings,
    /// Servers the user added on the start page (normalized origins).
    pub servers: Vec<String>,
    /// Emoji picker: recently used and the skin tone.
    pub emoji: EmojiPrefs,
    /// Panels the user opened or closed (the web keeps them in the browser).
    pub layout: LayoutPrefs,
    /// Unsent text per account, then per chat ("channel:<id>" / "dm:<id>"),
    /// so a draft survives closing the app (web `composerStore`).
    pub drafts: std::collections::HashMap<String, std::collections::HashMap<String, String>>,
    /// The backup's prompts this machine already showed (docs/e2ee.md §15), once each per
    /// account: "offered:<account id>" and "asked:<account id>".
    pub backup_prompted: Vec<String>,
    /// The accounts that saw the tour on this machine (it opens by itself once each).
    pub tour_seen: Vec<String>,
    /// The last release of "Novidades" each account saw on this machine, by account id.
    pub news_seen: std::collections::HashMap<String, u32>,
    /// The overlay over games (who is in the call, on top of whatever is in front).
    pub overlay: OverlayConfig,
    /// The sound wheel: which soundboard sounds it offers.
    pub sound_wheel: WheelConfig,
    /// The overlay's rules for one game or program each.
    pub overlay_rules: Vec<OverlayRule>,
    /// The text channel the overlay's chat shows, by server id ("channel:<id>").
    pub overlay_chats: std::collections::HashMap<String, String>,
    /// The overlay's key got its default on this machine (once: it can be taken away after).
    pub overlay_key_given: bool,
    /// The alarm clock (`crate::alarms`).
    pub alarms: Vec<crate::alarms::Alarm>,
}

/// A rule of the overlay for one game or program: over it the overlay shows whatever
/// "when to show" says (a program the app doesn't know as a game counts as one), or
/// never; and which of its pieces. Kept on this machine.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct OverlayRule {
    /// The game's name as the app knows it ("World of Warcraft"): the rule is for every
    /// program of that game. Empty for a program added by hand.
    pub game: String,
    /// The program's executable, as its file name in lowercase ("notepad.exe"): what a
    /// rule without a game is matched by.
    pub exe: String,
    /// What to call it in the list.
    pub name: String,
    /// The overlay shows over it. Off: nothing of the overlay does, whatever the rest says.
    pub show: bool,
    /// Who is in the call, and the notices: each can be left out for this one.
    pub call: bool,
    pub toasts: bool,
}

impl Default for OverlayRule {
    fn default() -> Self {
        Self { game: String::new(), exe: String::new(), name: String::new(), show: true, call: true, toasts: true }
    }
}

impl OverlayRule {
    /// Rules kept at most.
    pub const MAX: usize = 64;

    /// A rule for what is in front: for the game when the app knows it as one, else for
    /// the program itself. `name` is what to call a program (its window's title).
    pub fn of(game: Option<&str>, exe: &str, name: &str) -> Self {
        match game {
            Some(game) => Self { game: game.to_string(), exe: exe.to_string(), name: game.to_string(), ..Default::default() },
            None => Self { exe: exe.to_string(), name: if name.trim().is_empty() { exe.to_string() } else { name.trim().to_string() }, ..Default::default() },
        }
    }

    /// Whether this rule is about what is in front: the game `game` (when the app knows
    /// it as one), run by the executable `exe`.
    pub fn matches(&self, game: Option<&str>, exe: &str) -> bool {
        if self.game.is_empty() {
            !self.exe.is_empty() && self.exe == exe
        } else {
            game == Some(self.game.as_str())
        }
    }

    /// The rule about what is in front, if there is one. A rule for the program itself
    /// comes before one for its game.
    pub fn find<'a>(rules: &'a [OverlayRule], game: Option<&str>, exe: &str) -> Option<&'a OverlayRule> {
        rules.iter().filter(|r| r.matches(game, exe)).min_by_key(|r| !r.game.is_empty())
    }
}

/// What of the overlay may show over the window in front.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OverlayAllowed {
    /// Who is in the call.
    pub call: bool,
    /// The notices.
    pub toasts: bool,
    /// Who comes into the call.
    pub arrivals: bool,
    /// What a key opens: the sound wheel and the interactive mode.
    pub keys: bool,
}

/// What of the overlay may show over the window in front: the game `game` (when the app
/// knows it as one) run by the executable `exe`; `ours` when it is the app's own window;
/// `in_call` while in a call.
///
/// - Over the app's own window the call and the notices never show (they are right
///   there); what a key opens does.
/// - A rule that says "don't show" wins over everything.
/// - Otherwise the call and the notices show over a game, a program with a rule, or,
///   with "in every call", anything while in a call. A rule can leave either out.
/// - Who comes into the call shows over anything while in one, but where a rule leaves
///   the notices out.
pub fn overlay_allowed(cfg: &OverlayConfig, rules: &[OverlayRule], game: Option<&str>, exe: &str, ours: bool, in_call: bool) -> OverlayAllowed {
    if ours {
        return OverlayAllowed { keys: true, ..Default::default() };
    }
    let rule = OverlayRule::find(rules, game, exe);
    if rule.is_some_and(|r| !r.show) {
        return OverlayAllowed::default();
    }
    let here = (cfg.show == OverlayWhen::Call && in_call) || rule.is_some() || game.is_some();
    let notices = rule.is_none_or(|r| r.toasts);
    OverlayAllowed { call: here && rule.is_none_or(|r| r.call), toasts: here && notices, arrivals: in_call && notices, keys: true }
}

/// Whether the overlay's key opens the interactive mode over the window in front (the same
/// `game`, `exe` and `ours` as [`overlay_allowed`]): wherever keys work, or with
/// [`PanelConfig::games_only`], over a game or a program with a rule.
pub fn overlay_key_opens(cfg: &OverlayConfig, rules: &[OverlayRule], game: Option<&str>, exe: &str, ours: bool) -> bool {
    if !overlay_allowed(cfg, rules, game, exe, ours, true).keys {
        return false;
    }
    !cfg.panel.games_only || (!ours && (game.is_some() || OverlayRule::find(rules, game, exe).is_some()))
}

/// The sound wheel: hold its key (`AudioConfig::wheel_key`) during a call and the
/// soundboard's sounds show in a ring over whatever is in front; move the mouse towards
/// one and let go to play it. Kept on this machine.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WheelConfig {
    /// How many sounds the wheel holds (one of [`WheelConfig::SIZES`]).
    pub slots: u8,
    /// What fills the places the pinned sounds leave.
    pub fill: WheelFill,
    /// Sounds put on the wheel by hand, per server id, in their order on it.
    pub pinned: std::collections::HashMap<String, Vec<String>>,
    /// The number keys 1–8 play a sound at once while the wheel is open.
    pub numbers: bool,
}

impl WheelConfig {
    pub const SIZES: [u8; 3] = [4, 6, 8];
    pub const MAX_SLOTS: usize = 8;

    /// The saved values, brought into range (a hand-edited file).
    pub fn checked(mut self) -> Self {
        if !Self::SIZES.contains(&self.slots) {
            self.slots = 8;
        }
        for list in self.pinned.values_mut() {
            let mut seen = std::collections::HashSet::new();
            list.retain(|id| seen.insert(id.clone()));
            list.truncate(Self::MAX_SLOTS);
        }
        self.pinned.retain(|_, list| !list.is_empty());
        self
    }

    /// The sounds pinned for `server_id`, in order.
    pub fn pins(&self, server_id: &str) -> &[String] {
        self.pinned.get(server_id).map(Vec::as_slice).unwrap_or_default()
    }

    /// Puts `sound_id` on the wheel of `server_id`, or takes it off. False when it
    /// could not go on: the wheel is full of pinned sounds already.
    pub fn toggle_pin(&mut self, server_id: &str, sound_id: &str) -> bool {
        let list = self.pinned.entry(server_id.to_string()).or_default();
        let ok = match list.iter().position(|id| id == sound_id) {
            Some(i) => {
                list.remove(i);
                true
            }
            None if list.len() < Self::MAX_SLOTS => {
                list.push(sound_id.to_string());
                true
            }
            None => false,
        };
        if list.is_empty() {
            self.pinned.remove(server_id);
        }
        ok
    }
}

impl Default for WheelConfig {
    fn default() -> Self {
        Self { slots: 8, fill: WheelFill::Mine, pinned: Default::default(), numbers: true }
    }
}

/// Which sounds fill the wheel after the pinned ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WheelFill {
    /// The ones I play most.
    #[default]
    Mine,
    /// The ones everyone plays most.
    Popular,
    /// The ones I played last.
    Recent,
    /// Nothing: only what I pinned.
    Pinned,
}

/// The overlay over games: a small window of ours, always on top and click-through, that
/// shows the call while another window (a game) has the focus. Kept on this machine.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct OverlayConfig {
    /// Off until turned on in Settings › Overlay.
    pub enabled: bool,
    pub show: OverlayWhen,
    pub corner: OverlayCorner,
    /// Where the call was dragged to, when it was: across and down the screen, each
    /// from 0 (left, top) to 1 (right, bottom). None: in `corner`.
    pub at: Option<(f32, f32)>,
    pub who: OverlayWho,
    /// Names beside the photos (off: photos only).
    pub names: bool,
    pub size: OverlaySize,
    /// How solid it is, from [`OverlayConfig::MIN_OPACITY`] to 1.
    pub opacity: f32,
    /// Whoever watches a screen I share sees the overlay on it: the call, the sound
    /// wheel and the interactive mode. Off (as a new install is): the overlay's windows
    /// are kept out of screen capture, and only I see them. The notices have their own
    /// switch (`ToastConfig::in_lives`).
    pub in_lives: bool,
    /// Notices over the game: messages, who came and went, sounds played.
    pub toasts: ToastConfig,
    /// The interactive mode: its cards and when its key opens it.
    pub panel: PanelConfig,
}

/// A card of the interactive mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelPiece {
    /// The call's keys.
    Keys,
    /// Who is in the call, with their volumes.
    People,
    /// The small text chat.
    Chat,
    /// The server's soundboard.
    Sounds,
}

/// Where a card sits and whether it shows.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PanelCard {
    /// Where it was dragged to, like `OverlayConfig::at`. None: its own place.
    pub at: Option<(f32, f32)>,
    pub hidden: bool,
}

/// The overlay's interactive mode.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PanelConfig {
    pub keys: PanelCard,
    pub people: PanelCard,
    pub chat: PanelCard,
    pub sounds: PanelCard,
    /// Its key only opens it over a game (or a program with a rule): Ctrl+Tab also changes
    /// tabs in a browser.
    pub games_only: bool,
}

impl Default for PanelConfig {
    fn default() -> Self {
        let card = PanelCard::default();
        Self { keys: card, people: card, chat: card, sounds: card, games_only: true }
    }
}

impl PanelConfig {
    pub fn card(&self, piece: PanelPiece) -> &PanelCard {
        match piece {
            PanelPiece::Keys => &self.keys,
            PanelPiece::People => &self.people,
            PanelPiece::Chat => &self.chat,
            PanelPiece::Sounds => &self.sounds,
        }
    }

    pub fn card_mut(&mut self, piece: PanelPiece) -> &mut PanelCard {
        match piece {
            PanelPiece::Keys => &mut self.keys,
            PanelPiece::People => &mut self.people,
            PanelPiece::Chat => &mut self.chat,
            PanelPiece::Sounds => &mut self.sounds,
        }
    }

    /// Where a card sits, like [`OverlayConfig::spot`]: the keys on top, the people on the
    /// left, the chat on the right and the soundboard below, unless dragged elsewhere.
    pub fn spot(&self, piece: PanelPiece) -> (f32, f32) {
        self.card(piece).at.unwrap_or(match piece {
            PanelPiece::Keys => (0.5, 0.0),
            PanelPiece::People => (0.0, 0.5),
            PanelPiece::Chat => (1.0, 0.12),
            PanelPiece::Sounds => (0.5, 0.86),
        })
    }

    /// Every card back in its own place, and showing.
    pub fn reset(&mut self) {
        *self = Self { games_only: self.games_only, ..Self::default() };
    }

    /// The saved values, brought into range (a hand-edited file).
    pub fn checked(mut self) -> Self {
        for piece in [PanelPiece::Keys, PanelPiece::People, PanelPiece::Chat, PanelPiece::Sounds] {
            let card = self.card_mut(piece);
            card.at = card.at.filter(|(x, y)| x.is_finite() && y.is_finite()).map(|(x, y)| (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)));
        }
        // The way back to the game is among the keys.
        self.keys.hidden = false;
        self
    }
}

/// The overlay's notices: small cards that show for a few seconds over whatever is in
/// front. They share the overlay's size and opacity, and when it shows (`show`).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ToastConfig {
    /// Off until turned on in Settings › Overlay.
    pub enabled: bool,
    /// What the desktop notifications tell: messages that notify me, friend requests,
    /// nudges, reminders.
    pub notifications: bool,
    /// Someone joined or left the call I am in.
    pub calls: bool,
    /// Someone played a soundboard sound.
    pub sounds: bool,
    /// How long each one stays, in seconds (one of [`ToastConfig::SECONDS`]).
    pub seconds: u8,
    /// Where they were dragged to, like `OverlayConfig::at`. None: the top right corner.
    pub at: Option<(f32, f32)>,
    /// The notices show in a screen I share too. Apart from the rest of the overlay
    /// (`OverlayConfig::in_lives`), and only with it: a notice can carry the text of a
    /// private message.
    pub in_lives: bool,
}

impl ToastConfig {
    pub const SECONDS: [u8; 3] = [3, 5, 8];

    /// The saved values, brought into range (a hand-edited file).
    pub fn checked(mut self) -> Self {
        if !Self::SECONDS.contains(&self.seconds) {
            self.seconds = 5;
        }
        self.at = self.at.filter(|(x, y)| x.is_finite() && y.is_finite()).map(|(x, y)| (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)));
        self
    }

    /// Where the notices sit, like [`OverlayConfig::spot`].
    pub fn spot(&self) -> (f32, f32) {
        self.at.unwrap_or((1.0, 0.0))
    }
}

impl Default for ToastConfig {
    fn default() -> Self {
        Self { enabled: false, notifications: true, calls: true, sounds: true, seconds: 5, at: None, in_lives: false }
    }
}

impl OverlayConfig {
    pub const MIN_OPACITY: f32 = 0.3;

    /// The saved values, brought into range (a hand-edited file).
    pub fn checked(mut self) -> Self {
        self.opacity = if self.opacity.is_finite() { self.opacity.clamp(Self::MIN_OPACITY, 1.0) } else { 1.0 };
        self.at = self.at.filter(|(x, y)| x.is_finite() && y.is_finite()).map(|(x, y)| (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)));
        self.toasts = self.toasts.checked();
        self.panel = self.panel.checked();
        self
    }

    /// Where the call sits: across and down the screen, each from 0 to 1. Its own
    /// near edge is against the screen's at 0 and its far edge at 1, so in a corner it
    /// grows away from that corner as people join, and stays put.
    pub fn spot(&self) -> (f32, f32) {
        self.at.unwrap_or((if self.corner.right() { 1.0 } else { 0.0 }, if self.corner.bottom() { 1.0 } else { 0.0 }))
    }

    /// Whether the notices are part of what a screen I share shows: with the rest of the
    /// overlay, and their own switch on.
    pub fn toasts_in_lives(&self) -> bool {
        self.in_lives && self.toasts.in_lives
    }

    /// Whether the call is on the right half of the screen (its rows line up on that side).
    pub fn on_right(&self) -> bool {
        self.spot().0 > 0.5
    }
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            show: OverlayWhen::Game,
            corner: OverlayCorner::TopLeft,
            at: None,
            who: OverlayWho::Everyone,
            names: true,
            size: OverlaySize::Medium,
            opacity: 0.9,
            in_lives: false,
            toasts: ToastConfig::default(),
            panel: PanelConfig::default(),
        }
    }
}

/// When the overlay shows, during a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayWhen {
    /// While a game the app knows is the window in front.
    #[default]
    Game,
    /// Over any window that isn't Dissonance's own.
    Call,
}

/// The corner of the screen the overlay sits in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayCorner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl OverlayCorner {
    pub fn right(self) -> bool {
        matches!(self, Self::TopRight | Self::BottomRight)
    }

    pub fn bottom(self) -> bool {
        matches!(self, Self::BottomLeft | Self::BottomRight)
    }
}

/// Who of the call the overlay lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayWho {
    #[default]
    Everyone,
    /// Only whoever is speaking now.
    Speaking,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlaySize {
    Small,
    #[default]
    Medium,
    Large,
}

/// Layout choices kept on this machine.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LayoutPrefs {
    /// The member list on the right (web `isMembersPanelCollapsed`, inverted).
    pub members_open: bool,
    /// The server rail's open folders (the layout itself is on the server).
    pub rail_open: Vec<String>,
    /// When I last opened the calendar (RFC 3339): what came after is new (its key's badge).
    pub calendar_seen: Option<String>,
}

impl Default for LayoutPrefs {
    fn default() -> Self {
        Self { members_open: true, rail_open: Vec::new(), calendar_seen: None }
    }
}

/// The emoji picker's memory (kept on this machine).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct EmojiPrefs {
    /// Most recent first, as typed (with the skin tone applied).
    pub recent: Vec<String>,
    /// 0 = default yellow, 1–5 = light → dark.
    pub skin: u8,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    /// Theme id: a built-in (`dark`, `light`, `amoled`, `high-contrast`) or
    /// a user theme file's `id`.
    pub theme: String,
    /// `#RRGGBB` accent replacing the theme's.
    pub accent: Option<String>,
    /// Text size multiplier (0.8–1.4).
    pub font_scale: f32,
    pub density: Density,
    /// The app's language (`pt-BR`, `en`, …); `None` follows the system's.
    pub language: Option<String>,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self { theme: "dark".into(), accent: None, font_scale: 1.0, density: Density::Cozy, language: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    Compact,
    #[default]
    Cozy,
    Roomy,
}

/// Folder for user theme files (`*.json`, see `design/README.md`).
pub fn themes_dir() -> anyhow::Result<PathBuf> {
    Ok(project_dirs()?.config_dir().join("themes"))
}

/// Voice pipeline settings (see `audio.rs`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AudioConfig {
    /// cpal device id (`host:id`); `None` = system default.
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    /// Linear gain applied to the mic before processing (0.0–3.0).
    pub input_gain: f32,
    /// Linear master volume for everything we play (0.0–2.0).
    pub output_volume: f32,
    pub echo_cancellation: bool,
    /// The on/off switch from before [`NoiseMode`]; only read to pick the
    /// mode of configs saved back then (see [`AudioConfig::noise_mode`]).
    pub noise_suppression: bool,
    /// `None` in configs saved before the modes existed.
    #[serde(rename = "noise_mode")]
    pub noise_mode_choice: Option<NoiseMode>,
    pub auto_gain_control: bool,
    /// Noise gate ("input sensitivity"): `true` tracks the background noise
    /// and picks the threshold by itself.
    pub auto_sensitivity: bool,
    /// Manual gate threshold in dBFS (-100 = never cut, used when
    /// `auto_sensitivity` is off).
    pub sensitivity_db: f32,
    /// How loud soundboard sounds play for me (0.0–1.0), times each sound's
    /// own volume.
    pub soundboard_volume: f32,
    /// Per-user playback volume by user id (0.0–2.0; absent = 1.0).
    pub user_volumes: std::collections::HashMap<String, f32>,
    /// The sound of each person's live (screen share audio), by user id
    /// (0.0–1.0; absent = 1.0). Apart from their voice, like the web's
    /// "Som da transmissão".
    pub stream_volumes: std::collections::HashMap<String, f32>,
    /// Your voice as a moving strip behind the call panel's room name.
    pub show_voice_wave: bool,
    /// A small notice over the screen when someone comes into my call (never in the app's
    /// own window).
    pub arrival_notice: bool,
    /// Blur what is behind me on the camera (the model runs locally).
    pub camera_blur: bool,
    /// The app's sounds play on this computer (which ones, and how: the account's, `crate::cues`).
    pub ui_sounds: bool,
    /// Old, per computer: each group of cues' volume (0.0–1.0). Moved to the account once
    /// (`crate::cues::legacy_settings`), then emptied.
    pub cue_volumes: std::collections::HashMap<String, f32>,
    /// Audio attachments played in the chat (0.0–1.0; web `dissonance.mediaVolume`).
    pub media_volume: f32,
    /// Voice activity or push-to-talk (`crate::keys`).
    pub input_mode: crate::keys::InputMode,
    /// The key held to talk in push-to-talk.
    pub ptt_key: Option<crate::keys::Binding>,
    /// How long the mic stays open after that key goes up, in milliseconds.
    pub ptt_release_ms: u32,
    /// Shortcut that switches mute in a call.
    pub mute_key: Option<crate::keys::Binding>,
    /// Shortcut that switches deafen in a call.
    pub deafen_key: Option<crate::keys::Binding>,
    /// Held to open the sound wheel over whatever is in front (`WheelConfig`).
    pub wheel_key: Option<crate::keys::Binding>,
    /// Pressed to open the overlay for the mouse, and again to go back to the game.
    pub overlay_key: Option<crate::keys::Binding>,
    /// Keys that each play one soundboard sound to the call, per server id.
    pub sound_keys: std::collections::HashMap<String, Vec<SoundKey>>,
}

impl AudioConfig {
    /// Whether the mic waits for the push-to-talk key. Choosing the mode
    /// without a key changes nothing: the mic would never open.
    pub fn push_to_talk(&self) -> bool {
        self.input_mode == crate::keys::InputMode::PushToTalk && self.ptt_key.as_ref().is_some_and(|k| k.is_valid())
    }

    /// The keys to follow during a call.
    pub fn key_settings(&self) -> crate::keys::KeySettings {
        let valid = |b: &Option<crate::keys::Binding>| b.clone().filter(|b| b.is_valid());
        crate::keys::KeySettings {
            talk: if self.push_to_talk() { valid(&self.ptt_key) } else { None },
            mute: valid(&self.mute_key),
            deafen: valid(&self.deafen_key),
            wheel: valid(&self.wheel_key),
            overlay: valid(&self.overlay_key),
            sound_keys: self.sound_keys.values().flatten().any(|k| k.key.is_valid()),
            release: std::time::Duration::from_millis(self.ptt_release_ms.min(crate::keys::MAX_RELEASE_MS) as u64),
        }
    }

    /// The key that plays `sound_id` of `server_id`, if it has one.
    pub fn sound_key(&self, server_id: &str, sound_id: &str) -> Option<&crate::keys::Binding> {
        self.sound_keys.get(server_id)?.iter().find(|k| k.sound_id == sound_id).map(|k| &k.key)
    }

    /// Gives `sound_id` of `server_id` a key, or takes its key away (`None`). A key
    /// plays one sound: another sound of the server that had this key loses it. False
    /// when the server already has [`SoundKey::MAX`] keys.
    pub fn set_sound_key(&mut self, server_id: &str, sound_id: &str, name: &str, key: Option<crate::keys::Binding>) -> bool {
        let list = self.sound_keys.entry(server_id.to_string()).or_default();
        list.retain(|k| k.sound_id != sound_id);
        let mut ok = true;
        if let Some(key) = key {
            list.retain(|k| k.key != key);
            if list.len() < SoundKey::MAX {
                list.push(SoundKey { sound_id: sound_id.to_string(), name: name.to_string(), key });
            } else {
                ok = false;
            }
        }
        if list.is_empty() {
            self.sound_keys.remove(server_id);
        }
        ok
    }

    /// What the chat's audio player plays at: its volume times the app's.
    pub fn media_gain(&self) -> f32 {
        self.media_volume.clamp(0.0, 1.0) * self.output_volume
    }

    /// The mixer's gains: voices by user id, lives by [`stream_key`].
    pub fn mixer_volumes(&self) -> std::collections::HashMap<String, f32> {
        let mut v = self.user_volumes.clone();
        v.extend(self.stream_volumes.iter().map(|(user, gain)| (stream_key(user), *gain)));
        v
    }
}

/// A key that plays one soundboard sound to the call, while in a call in its server,
/// also with another window in front (`crate::keys`). Kept on this machine.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SoundKey {
    pub sound_id: String,
    /// The sound's name when the key was given, to list it without the soundboard at hand.
    #[serde(default)]
    pub name: String,
    pub key: crate::keys::Binding,
}

impl SoundKey {
    /// Keys a server's sounds can have at most.
    pub const MAX: usize = 32;
}

/// The mixer key of someone's live sound (their voice uses the user id).
pub fn stream_key(user_id: &str) -> String {
    format!("live:{user_id}")
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            input_device: None,
            output_device: None,
            input_gain: 1.0,
            output_volume: 1.0,
            echo_cancellation: true,
            noise_suppression: true,
            noise_mode_choice: None,
            auto_gain_control: true,
            auto_sensitivity: true,
            sensitivity_db: -50.0,
            soundboard_volume: 0.7,
            user_volumes: Default::default(),
            stream_volumes: Default::default(),
            show_voice_wave: true,
            arrival_notice: true,
            camera_blur: false,
            ui_sounds: true,
            cue_volumes: Default::default(),
            media_volume: 1.0,
            input_mode: Default::default(),
            ptt_key: None,
            ptt_release_ms: crate::keys::DEFAULT_RELEASE_MS,
            mute_key: None,
            deafen_key: None,
            wheel_key: None,
            overlay_key: None,
            sound_keys: Default::default(),
        }
    }
}

/// What the camera sends at most: 720p at 30 fps (the web's `VIDEO_LIMITS`).
/// A picture that fits 1280x720 in either orientation. The screen share has
/// its own sizes (`LiveQuality`), 720p by default.
pub const VIDEO_LONG_SIDE: u32 = 1280;
pub const VIDEO_SHORT_SIDE: u32 = 720;
pub const VIDEO_MAX_FPS: u32 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LiveHint {
    #[default]
    Motion,
    Detail,
}

/// How big the screen share is sent. 720p is the default: with the same bits
/// a game in motion stays much cleaner than at 1080p. 1080p and
/// Original are for whoever wants them, with more bits (`max_bitrate`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum LiveQuality {
    #[default]
    #[serde(rename = "720p")]
    P720,
    #[serde(rename = "1080p")]
    P1080,
    #[serde(rename = "original")]
    Original,
}

impl LiveQuality {
    pub const ALL: [LiveQuality; 3] = [LiveQuality::P720, LiveQuality::P1080, LiveQuality::Original];

    /// The biggest picture sent, as (long side, short side) in either
    /// orientation; `None` sends the screen at its own size.
    pub fn limit(self) -> Option<(u32, u32)> {
        match self {
            LiveQuality::P720 => Some((1280, 720)),
            LiveQuality::P1080 => Some((1920, 1080)),
            LiveQuality::Original => None,
        }
    }

    /// Top layer bitrate at 30 fps (the web's `liveMaxBitrate`).
    fn bitrate_30fps(self) -> u64 {
        match self {
            LiveQuality::P720 => 5_000_000,
            LiveQuality::P1080 => 8_000_000,
            LiveQuality::Original => 12_000_000,
        }
    }
}

/// Screen share options (the web's `LiveSettings`): size, frame rate, what
/// to favour, and whether the screen's sound goes along.
///
/// Native only, for now: the web stays at 720p30 until the team
/// settles it. The size is saved as `screenQuality`, not `quality`: configs
/// from before 0.8.0 still hold `"quality": "1080p"` (the old default), and
/// nobody should come back at 1080p without choosing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LiveSettings {
    #[serde(rename = "screenQuality")]
    pub quality: LiveQuality,
    pub fps: u32,
    pub hint: LiveHint,
    /// Send the screen's sound along (where the system can capture it).
    pub audio: bool,
    /// Who may draw on my lives, from the start of each one (Settings ›
    /// Voice & video; the live's menu changes it while it runs).
    #[serde(rename = "drawPolicy")]
    pub draw_policy: crate::models::DrawPolicy,
    /// How long pen strokes stay on my lives (seconds, one of `DRAW_FADES`;
    /// 0 = until erased), from the start of each one.
    #[serde(rename = "drawFade")]
    pub draw_fade: u32,
    /// Show what viewers draw over the screen I share (Windows overlay).
    #[serde(rename = "drawOverlay")]
    pub draw_overlay: bool,
}

impl Default for LiveSettings {
    fn default() -> Self {
        Self {
            quality: LiveQuality::P720,
            fps: 30,
            hint: LiveHint::Motion,
            audio: true,
            draw_policy: crate::models::DrawPolicy::All,
            draw_fade: 0,
            draw_overlay: true,
        }
    }
}

impl LiveSettings {
    pub const FPS: [u32; 3] = [15, 30, 60];

    /// Frames captured and encoded per second (one of `FPS`).
    pub fn fps(&self) -> u32 {
        if Self::FPS.contains(&self.fps) { self.fps } else { 30 }
    }

    /// Top layer bitrate, the web's (`liveMaxBitrate`): it follows the size
    /// and the frame rate (x0.6 at 15 fps, x1.5 at 60), because a fixed
    /// ceiling smeared a game in motion into blocks (2 Mbps at 720p, 5 Mbps
    /// at 1080p). "Detail" trades frames for a crisper picture, so it gets a
    /// little more. A ceiling: a weaker upload sends less.
    pub fn max_bitrate(&self) -> u64 {
        let at_30 = self.quality.bitrate_30fps();
        let base = match self.fps() {
            15 => at_30 * 3 / 5,
            60 => at_30 * 3 / 2,
            _ => at_30,
        };
        match self.hint {
            LiveHint::Motion => base,
            LiveHint::Detail => base * 5 / 4,
        }
    }
}
/// How the mic's background noise is removed (same choices as the web).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoiseMode {
    /// GTCRN then RNNoise (`audio::AiDenoise`): neural networks that also
    /// remove keyboard and mouse clicks while you talk.
    Ai,
    /// WebRTC's suppressor: steady noise only (hum, fan).
    Standard,
    /// The mic goes out as it is.
    Off,
}

impl NoiseMode {
    pub const ALL: [NoiseMode; 3] = [NoiseMode::Ai, NoiseMode::Standard, NoiseMode::Off];
}

impl AudioConfig {
    /// The chosen mode. Configs from before the modes keep "off" for whoever
    /// had turned suppression off, and get AI otherwise (the web does the same).
    pub fn noise_mode(&self) -> NoiseMode {
        self.noise_mode_choice.unwrap_or(if self.noise_suppression { NoiseMode::Ai } else { NoiseMode::Off })
    }

    pub fn set_noise_mode(&mut self, mode: NoiseMode) {
        self.noise_mode_choice = Some(mode);
        self.noise_suppression = mode != NoiseMode::Off;
    }
}

/// Mic encoding profile: Opus bitrate plus loss/silence handling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceQuality {
    /// 64 kbps, DTX (silence costs ~nothing), RED (resilient to loss).
    #[default]
    Standard,
    /// 96 kbps, RED, no DTX: fuller voice, constant bitrate.
    High,
    /// 128 kbps, RED, no DTX: instruments / music over the mic path. The
    /// mic is mono, where Opus is transparent around here; going higher
    /// would also push RED packets past the MTU and silently drop the
    /// redundancy (measured in `tests/audio_e2e.rs`).
    Music,
}

impl VoiceQuality {
    pub const ALL: [VoiceQuality; 3] = [Self::Standard, Self::High, Self::Music];

    /// Opus max bitrate in bits per second.
    pub fn bitrate(self) -> u64 {
        match self {
            Self::Standard => 64_000,
            Self::High => 96_000,
            Self::Music => 128_000,
        }
    }

    /// Discontinuous transmission: stop sending during silence. Great for
    /// speech, but it clips quiet musical tails.
    pub fn dtx(self) -> bool {
        matches!(self, Self::Standard)
    }

    /// RED: each packet carries the previous frame too, so single losses on
    /// Wi-Fi are concealed perfectly. Costs ~2x audio bitrate; cheap at
    /// these rates and worth it among friends on home links.
    pub fn red(self) -> bool {
        true
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard — 64 kbps, saves bandwidth in silence",
            Self::High => "High — 96 kbps",
            Self::Music => "Music — 128 kbps, no silence suppression",
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            drafts: Default::default(),
            backup_prompted: Vec::new(),
            tour_seen: Vec::new(),
            news_seen: Default::default(),
            custom_status: String::new(),
            close_to_tray: cfg!(windows),
            allow_remote_control: false,
            live: LiveSettings::default(),
            server_url: std::env::var("DISSONANCE_URL").unwrap_or_else(|_| DEFAULT_SERVER_URL.into()),
            show_game_activity: true,
            wow_addon: true,
            notifications: true,
            voice_quality: VoiceQuality::default(),
            audio: AudioConfig::default(),
            e2ee_channels: Vec::new(),
            appearance: AppearanceConfig::default(),
            servers: Vec::new(),
            emoji: EmojiPrefs::default(),
            layout: LayoutPrefs::default(),
            overlay: OverlayConfig::default(),
            sound_wheel: WheelConfig::default(),
            overlay_rules: Vec::new(),
            overlay_chats: Default::default(),
            overlay_key_given: false,
            alarms: Vec::new(),
        }
    }
}

/// Stable per-user directories (config/, data/, cache/).
/// Optional profile (`DISSONANCE_PROFILE=name`): its own config/data dirs,
/// keychain entries and single-instance lock, so several accounts can run
/// side by side on one machine (testing calls, separate identities).
pub fn profile() -> Option<String> {
    std::env::var("DISSONANCE_PROFILE")
        .ok()
        .map(|p| p.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect::<String>())
        .filter(|p| !p.is_empty())
}

/// "Dissonance" or "Dissonance-<profile>": directories, lock and the
/// instance pipe are named after it.
pub fn instance_name() -> String {
    match profile() {
        Some(p) => format!("Dissonance-{p}"),
        None => "Dissonance".to_string(),
    }
}

pub fn project_dirs() -> anyhow::Result<ProjectDirs> {
    let app = instance_name();
    ProjectDirs::from("br", "arida", &app).context("cannot determine user config/data directories")
}

/// Keychain service name (per profile).
pub fn keyring_service() -> String {
    match profile() {
        Some(p) => format!("{KEYRING_SERVICE}-{p}"),
        None => KEYRING_SERVICE.to_string(),
    }
}

pub fn config_path() -> anyhow::Result<PathBuf> {
    let dirs = project_dirs()?;
    Ok(dirs.config_dir().join("config.json"))
}

/// Regular files the app owns (single-instance lock, scheme handler spool).
pub fn data_dir() -> anyhow::Result<PathBuf> {
    let dirs = project_dirs()?;
    let dir = dirs.data_local_dir().join("runtime");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Where this account's end-to-end encryption store lives (`crate::e2ee::vault`): the
/// device's keys and the messages it decrypted, encrypted with a key from the keychain.
/// One file per account, so two people using the same computer share nothing.
pub fn e2ee_store_path(user_id: &str) -> anyhow::Result<PathBuf> {
    let dirs = project_dirs()?;
    let name: String = user_id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    Ok(dirs.data_local_dir().join("e2ee").join(format!("{name}.db")))
}

/// The voice assistant's speech models (up to 190 MB), downloaded by the versions that had it.
/// It is gone, so they are too.
pub fn remove_old_speech_models() {
    if let Ok(dirs) = project_dirs() {
        let dir = dirs.data_local_dir().join("speech");
        if dir.exists() {
            match std::fs::remove_dir_all(&dir) {
                Ok(()) => tracing::info!("removed the old speech models"),
                Err(e) => tracing::warn!("could not remove the old speech models: {e}"),
            }
        }
    }
}

/// Log directory.
pub fn log_dir() -> anyhow::Result<PathBuf> {
    let dirs = project_dirs()?;
    Ok(dirs.data_local_dir().join("logs"))
}

impl Config {
    pub fn load() -> Self {
        let mut cfg = match std::fs::read_to_string(config_path().unwrap_or_default()) {
            Ok(json) => serde_json::from_str::<Config>(&json).unwrap_or_default(),
            Err(_) => Config::default(),
        };
        cfg.move_off_retired_urls();
        cfg.give_overlay_key();
        // A set env var always wins (handy for pointing dev builds at
        // localhost without editing the saved config).
        if let Ok(url) = std::env::var("DISSONANCE_URL") {
            if !url.trim().is_empty() {
                cfg.server_url = url;
            }
        }
        cfg
    }

    /// The overlay's key is Ctrl+Tab unless the person chose one. Someone who already had a
    /// key keeps it, working over any program as it did.
    fn give_overlay_key(&mut self) {
        if std::mem::replace(&mut self.overlay_key_given, true) {
            return;
        }
        if self.audio.overlay_key.is_some() {
            self.overlay.panel.games_only = false;
        } else if cfg!(any(windows, target_os = "linux")) {
            self.audio.overlay_key = Some(crate::keys::Binding { key: "Tab".into(), ctrl: true, ..Default::default() });
        }
    }

    /// The official server changed address: point the saved server (and the
    /// start page's list) at the new one, so the app keeps working without
    /// the user retyping anything. The session token isn't tied to the
    /// address, so the user stays signed in.
    fn move_off_retired_urls(&mut self) {
        let retired = |url: &str| {
            normalize_server_url(url).is_ok_and(|u| RETIRED_SERVER_URLS.contains(&u.as_str()))
        };
        if retired(&self.server_url) {
            self.server_url = DEFAULT_SERVER_URL.to_string();
        }
        let mut servers: Vec<String> = Vec::with_capacity(self.servers.len());
        for s in self.servers.drain(..) {
            let s = if retired(&s) { DEFAULT_SERVER_URL.to_string() } else { s };
            if !servers.contains(&s) {
                servers.push(s);
            }
        }
        self.servers = servers;
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = config_path()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}

/// Load → edit → save, for settings changed at runtime. Errors are logged:
/// a read-only config dir must not break the running app.
pub fn update(f: impl FnOnce(&mut Config)) {
    let mut cfg = Config::load();
    f(&mut cfg);
    if let Err(e) = cfg.save() {
        tracing::warn!("could not save config: {e}");
    }
}

/// Normalize a user-entered server address into an origin URL.
pub fn normalize_server_url(input: &str) -> anyhow::Result<String> {
    let raw = input.trim();
    if raw.is_empty() {
        anyhow::bail!("empty server address");
    }
    let candidate = if raw.starts_with("http://") || raw.starts_with("https://") {
        raw.to_string()
    } else {
        format!("https://{raw}")
    };
    let parsed = url::Url::parse(&candidate)?;
    let mut out = String::from(parsed.scheme());
    out.push_str("://");
    out.push_str(parsed.host_str().context("URL has no host")?);
    if let Some(port) = parsed.port() {
        if !(parsed.scheme() == "http" && port == 80)
            && !(parsed.scheme() == "https" && port == 443)
        {
            out.push_str(&format!(":{port}"));
        }
    }
    out.push('/');
    Ok(out.trim_end_matches('/').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_to_talk_needs_the_mode_and_a_key() {
        use crate::keys::{Binding, InputMode};
        // A config saved before push-to-talk existed: voice activity, nothing bound.
        let old: AudioConfig = serde_json::from_str(r#"{"input_gain":1.5}"#).unwrap();
        assert_eq!(old.input_mode, InputMode::VoiceActivity);
        assert_eq!(old.ptt_release_ms, 150);
        assert!(!old.push_to_talk() && !old.key_settings().any());

        // The mode alone changes nothing: without a key the mic would never open.
        let mut c = AudioConfig { input_mode: InputMode::PushToTalk, ..Default::default() };
        assert!(!c.push_to_talk());
        c.ptt_key = Some(Binding::key("NotAKey"));
        assert!(!c.push_to_talk());
        c.ptt_key = Some(Binding::key("V"));
        assert!(c.push_to_talk());
        assert_eq!(c.key_settings().talk, Some(Binding::key("V")));

        // Back to voice activity: the key stays saved but isn't followed; shortcuts are.
        c.input_mode = InputMode::VoiceActivity;
        c.mute_key = Some(Binding { key: "M".into(), ctrl: true, ..Default::default() });
        c.ptt_release_ms = 99_999;
        let k = c.key_settings();
        assert!(k.talk.is_none() && k.mute.is_some() && k.deafen.is_none());
        assert_eq!(k.release, std::time::Duration::from_secs(2), "capped");
        // It all survives a save.
        assert_eq!(serde_json::from_str::<AudioConfig>(&serde_json::to_string(&c).unwrap()).unwrap(), c);
    }

    #[test]
    fn a_live_has_its_own_volume() {
        let mut c = AudioConfig::default();
        c.user_volumes.insert("bob".into(), 1.5);
        c.stream_volumes.insert("bob".into(), 0.2);
        let v = c.mixer_volumes();
        assert_eq!(v.get("bob"), Some(&1.5), "voice");
        assert_eq!(v.get(&stream_key("bob")), Some(&0.2), "live");
        // Old configs (no stream volumes) still load.
        let old: AudioConfig = serde_json::from_value(serde_json::json!({ "user_volumes": { "bob": 0.5 } })).unwrap();
        assert!(old.stream_volumes.is_empty());
    }

    #[test]
    fn noise_mode_migrates_old_configs_and_round_trips() {
        let old = |ns: bool| serde_json::from_value::<AudioConfig>(serde_json::json!({ "noise_suppression": ns })).unwrap();
        assert_eq!(old(true).noise_mode(), NoiseMode::Ai, "had suppression on: gets the better one");
        assert_eq!(old(false).noise_mode(), NoiseMode::Off, "had turned it off: stays off");
        assert_eq!(AudioConfig::default().noise_mode(), NoiseMode::Ai);

        let mut c = AudioConfig::default();
        c.set_noise_mode(NoiseMode::Standard);
        let back: AudioConfig = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back.noise_mode(), NoiseMode::Standard);
        assert!(serde_json::to_string(&c).unwrap().contains(r#""noise_mode":"standard""#));
    }

    #[test]
    fn moves_off_the_old_server_address() {
        let mut c = Config {
            server_url: "https://dissonance.arida.net.br/".into(),
            servers: vec![
                "https://dissonance.arida.net.br".into(),
                "https://other.example".into(),
                DEFAULT_SERVER_URL.into(),
            ],
            ..Config::default()
        };
        c.move_off_retired_urls();
        assert_eq!(c.server_url, DEFAULT_SERVER_URL);
        assert_eq!(c.servers, vec![DEFAULT_SERVER_URL.to_string(), "https://other.example".into()]);

        // Someone else's server is left alone.
        let mut c = Config { server_url: "http://localhost:4000".into(), ..Config::default() };
        c.move_off_retired_urls();
        assert_eq!(c.server_url, "http://localhost:4000");
    }

    #[test]
    fn normalizes_user_urls() {
        assert_eq!(
            normalize_server_url("localhost:4000").unwrap(),
            "https://localhost:4000"
        );
        assert_eq!(
            normalize_server_url("http://localhost:4000/").unwrap(),
            "http://localhost:4000"
        );
        assert_eq!(
            normalize_server_url(" https://example.com/sub/ ").unwrap(),
            "https://example.com"
        );
        assert!(normalize_server_url("").is_err());
    }

    #[test]
    fn live_quality_starts_at_720p_even_from_old_configs() {
        use super::{LiveQuality, LiveSettings};
        assert_eq!(LiveSettings::default().quality, LiveQuality::P720);
        assert_eq!(LiveSettings::default().fps(), 30);
        // Saved before 0.8.0, with the old default: stays at 720p.
        let old: LiveSettings = serde_json::from_str(r#"{"quality":"1080p","fps":60,"hint":"motion","audio":true}"#).unwrap();
        assert_eq!(old.quality, LiveQuality::P720);
        assert_eq!(old.fps(), 60);
        // Chosen now: kept.
        let saved = serde_json::to_string(&LiveSettings { quality: LiveQuality::P1080, ..LiveSettings::default() }).unwrap();
        assert!(saved.contains(r#""screenQuality":"1080p""#), "{saved}");
        let back: LiveSettings = serde_json::from_str(&saved).unwrap();
        assert_eq!(back.quality, LiveQuality::P1080);
    }

    #[test]
    fn live_bitrate_follows_size_and_frame_rate() {
        use super::{LiveHint, LiveQuality, LiveSettings};
        let at = |quality, fps| LiveSettings { quality, fps, hint: LiveHint::Motion, audio: true, ..Default::default() }.max_bitrate();
        assert_eq!(at(LiveQuality::P720, 30), 5_000_000);
        assert_eq!(at(LiveQuality::P720, 15), 3_000_000);
        assert_eq!(at(LiveQuality::P1080, 30), 8_000_000);
        assert_eq!(at(LiveQuality::P1080, 60), 12_000_000);
        assert_eq!(at(LiveQuality::Original, 30), 12_000_000);
    }

    #[test]
    fn a_rule_makes_a_program_count_as_a_game_or_keeps_the_overlay_off_it() {
        let game_mode = OverlayConfig::default();
        let call_mode = OverlayConfig { show: OverlayWhen::Call, ..game_mode };
        let all = OverlayAllowed { call: true, toasts: true, arrivals: true, keys: true };
        let only_keys = OverlayAllowed { keys: true, ..Default::default() };
        // In a call, over something that is not a game: who comes in, and no more.
        let only_arrivals = OverlayAllowed { arrivals: true, ..only_keys };
        let none = OverlayAllowed::default();
        // No rules: as before. A game shows it; another program only with "in every call", in a call.
        assert_eq!(overlay_allowed(&game_mode, &[], Some("World of Warcraft"), "wow.exe", false, true), all);
        assert_eq!(overlay_allowed(&game_mode, &[], Some("World of Warcraft"), "wow.exe", false, false), OverlayAllowed { arrivals: false, ..all }, "the notices show over a game with no call");
        assert_eq!(overlay_allowed(&game_mode, &[], None, "chrome.exe", false, true), only_arrivals);
        assert_eq!(overlay_allowed(&call_mode, &[], None, "chrome.exe", false, true), all);
        assert_eq!(overlay_allowed(&call_mode, &[], None, "chrome.exe", false, false), only_keys);
        // The app's own window: nothing of the call or the notices, whatever the mode.
        assert_eq!(overlay_allowed(&call_mode, &[], None, "dissonance.exe", true, true), only_keys);

        // A program added by hand counts as a game.
        let emulator = OverlayRule::of(None, "emulator.exe", "  My Emulator  ");
        assert_eq!((emulator.name.as_str(), emulator.exe.as_str(), emulator.game.as_str()), ("My Emulator", "emulator.exe", ""));
        assert!(emulator.show && emulator.call && emulator.toasts);
        assert_eq!(overlay_allowed(&game_mode, &[emulator.clone()], None, "emulator.exe", false, true), all);
        assert_eq!(overlay_allowed(&game_mode, &[emulator.clone()], None, "other.exe", false, true), only_arrivals);
        assert_eq!(OverlayRule::of(None, "tool.exe", " ").name, "tool.exe", "no title: the file's name");

        // A game turned off: nothing shows over it, not even what a key opens, in either mode.
        let wow = OverlayRule { show: false, ..OverlayRule::of(Some("World of Warcraft"), "wow.exe", "ignored") };
        assert_eq!(wow.name, "World of Warcraft");
        assert_eq!(overlay_allowed(&game_mode, &[wow.clone()], Some("World of Warcraft"), "wow.exe", false, true), none);
        assert_eq!(overlay_allowed(&call_mode, &[wow.clone()], Some("World of Warcraft"), "wowclassic.exe", false, true), none, "every program of that game");
        assert_eq!(overlay_allowed(&call_mode, &[wow.clone()], Some("Other Game"), "other.exe", false, true), all);

        // One piece left out for one game.
        let quiet = OverlayRule { toasts: false, ..OverlayRule::of(Some("Chess"), "chess.exe", "") };
        assert_eq!(overlay_allowed(&game_mode, &[quiet], Some("Chess"), "chess.exe", false, true), OverlayAllowed { toasts: false, arrivals: false, ..all });

        // A rule for the program itself comes before the one for its game.
        let launcher = OverlayRule { show: false, ..OverlayRule::of(None, "launcher.exe", "Launcher") };
        let game = OverlayRule::of(Some("Big Game"), "biggame.exe", "");
        let rules = [game, launcher];
        assert_eq!(overlay_allowed(&game_mode, &rules, Some("Big Game"), "launcher.exe", false, true), none);
        assert_eq!(overlay_allowed(&game_mode, &rules, Some("Big Game"), "biggame.exe", false, true), all);
        // A program the app can't read the name of (run as administrator) matches no rule.
        assert_eq!(overlay_allowed(&game_mode, &rules, None, "", false, true), only_arrivals);
        assert!(!OverlayRule::default().matches(None, ""));

        // Saved and read back; a config from before the rules has none.
        let old: Config = serde_json::from_str("{}").unwrap();
        assert!(old.overlay_rules.is_empty());
        let json = serde_json::to_string(&rules).unwrap();
        assert_eq!(serde_json::from_str::<Vec<OverlayRule>>(&json).unwrap(), rules);
        let partial: OverlayRule = serde_json::from_str(r#"{"exe": "x.exe", "name": "X"}"#).unwrap();
        assert!(partial.show && partial.call && partial.toasts, "what a file leaves out is on");
    }

    #[test]
    fn a_sound_gets_a_key_and_a_key_plays_one_sound() {
        use crate::keys::Binding;
        // A config from before: no sound keys, and nothing to watch because of them.
        let old: Config = serde_json::from_str("{}").unwrap();
        assert!(old.audio.sound_keys.is_empty());
        assert!(!old.audio.key_settings().sound_keys);

        let mut a = AudioConfig::default();
        let f6 = Binding::key("F6");
        let ctrl_1 = Binding { key: "1".into(), ctrl: true, ..Default::default() };
        assert!(a.set_sound_key("s1", "boom", "Vine boom", Some(f6.clone())));
        assert!(a.set_sound_key("s1", "horn", "Air horn", Some(ctrl_1.clone())));
        assert!(a.set_sound_key("s2", "boom2", "Boom", Some(f6.clone())), "another server may use the same key");
        assert_eq!(a.sound_key("s1", "boom"), Some(&f6));
        assert_eq!(a.sound_key("s1", "horn"), Some(&ctrl_1));
        assert_eq!(a.sound_key("s1", "none"), None);
        assert_eq!(a.sound_key("other", "boom"), None);
        assert!(a.key_settings().sound_keys && a.key_settings().any(), "a sound key alone is something to watch");
        // Giving F6 to another sound of the same server takes it from the first.
        assert!(a.set_sound_key("s1", "horn", "Air horn", Some(f6.clone())));
        assert_eq!(a.sound_key("s1", "boom"), None);
        assert_eq!(a.sound_key("s1", "horn"), Some(&f6));
        assert_eq!(a.sound_keys["s1"].len(), 1, "one entry per sound");
        // Taking the key away; a server with none is forgotten.
        assert!(a.set_sound_key("s1", "horn", "Air horn", None));
        assert!(!a.sound_keys.contains_key("s1"));
        assert_eq!(a.sound_key("s2", "boom2"), Some(&f6));
        // Saved and read back, with the name it had.
        let json = serde_json::to_string(&a).unwrap();
        let back: AudioConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.sound_keys, a.sound_keys);
        assert_eq!(back.sound_keys["s2"][0].name, "Boom");
        // A server takes so many keys and no more; changing one of them still works.
        let mut full = AudioConfig::default();
        for i in 0..SoundKey::MAX {
            assert!(full.set_sound_key("s", &format!("sound{i}"), "x", Some(Binding { key: format!("F{}", i % 24 + 1), ctrl: i >= 24, ..Default::default() })));
        }
        assert!(!full.set_sound_key("s", "one-more", "x", Some(Binding { key: "A".into(), alt: true, ..Default::default() })));
        assert_eq!(full.sound_keys["s"].len(), SoundKey::MAX);
        assert!(full.set_sound_key("s", "sound0", "x", Some(Binding { key: "B".into(), alt: true, ..Default::default() })));
        // A key the app doesn't know (a hand-edited file) is not watched.
        let mut odd = AudioConfig::default();
        odd.set_sound_key("s", "a", "A", Some(Binding::key("Semicolon")));
        assert!(!odd.key_settings().sound_keys);
    }

    #[test]
    fn the_overlays_key_is_ctrl_tab_over_games_unless_it_was_chosen_before() {
        let mut fresh = Config::default();
        fresh.give_overlay_key();
        assert!(fresh.overlay.panel.games_only && fresh.overlay_key_given);
        if cfg!(any(windows, target_os = "linux")) {
            let key = fresh.audio.overlay_key.clone().expect("a key");
            assert_eq!((key.key.as_str(), key.ctrl, key.shift, key.alt), ("Tab", true, false, false));
        }
        // Taken away afterwards: it stays away.
        fresh.audio.overlay_key = None;
        fresh.give_overlay_key();
        assert_eq!(fresh.audio.overlay_key, None);
        // Someone with a key of their own keeps it, over any program.
        let mut own = Config::default();
        own.audio.overlay_key = Some(crate::keys::Binding::key("F8"));
        own.give_overlay_key();
        assert_eq!(own.audio.overlay_key, Some(crate::keys::Binding::key("F8")));
        assert!(!own.overlay.panel.games_only);

        let games = OverlayConfig::default();
        let anywhere = OverlayConfig { panel: PanelConfig { games_only: false, ..Default::default() }, ..games };
        let rule = OverlayRule { exe: "emulator.exe".into(), ..Default::default() };
        let opens = |cfg: &OverlayConfig, game: Option<&str>, exe: &str, ours: bool| overlay_key_opens(cfg, std::slice::from_ref(&rule), game, exe, ours);
        assert!(opens(&games, Some("World of Warcraft"), "wow.exe", false));
        assert!(opens(&games, None, "emulator.exe", false));
        assert!(!opens(&games, None, "chrome.exe", false) && !opens(&games, None, "dissonance.exe", true));
        assert!(opens(&anywhere, None, "chrome.exe", false) && opens(&anywhere, None, "dissonance.exe", true));
        let off = OverlayRule { exe: "wow.exe".into(), show: false, ..Default::default() };
        assert!(!overlay_key_opens(&anywhere, &[off], Some("World of Warcraft"), "wow.exe", false), "a rule that keeps the overlay off wins");
    }

    #[test]
    fn the_interactive_modes_cards_keep_their_places() {
        let old: OverlayConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(old.panel, PanelConfig::default());
        let mut panel = PanelConfig::default();
        assert_eq!((panel.spot(PanelPiece::People).0, panel.spot(PanelPiece::Keys).1), (0.0, 0.0));
        panel.card_mut(PanelPiece::Chat).at = Some((0.4, 7.0));
        panel.card_mut(PanelPiece::Sounds).at = Some((f32::NAN, 0.0));
        panel.card_mut(PanelPiece::People).hidden = true;
        panel.keys.hidden = true;
        let panel = panel.checked();
        assert_eq!(panel.spot(PanelPiece::Chat), (0.4, 1.0));
        assert_eq!(panel.sounds.at, None);
        assert!(panel.people.hidden && !panel.keys.hidden);
        let mut back = PanelConfig { games_only: false, ..panel };
        back.reset();
        assert_eq!(back, PanelConfig { games_only: false, ..PanelConfig::default() });
    }

    #[test]
    fn the_overlay_stays_out_of_my_lives_unless_i_say_so_and_the_notices_apart() {
        // A config from before the choice: out of capture, all of it.
        let old: OverlayConfig = serde_json::from_str(r#"{"enabled": true, "toasts": {"enabled": true}}"#).unwrap();
        assert!(!old.in_lives && !old.toasts.in_lives && !old.toasts_in_lives());
        // The overlay in my lives: the notices still are not.
        let shown: OverlayConfig = serde_json::from_str(r#"{"in_lives": true}"#).unwrap();
        assert!(shown.in_lives && !shown.toasts_in_lives());
        // The notices too, when both say so; their switch alone does nothing.
        let both: OverlayConfig = serde_json::from_str(r#"{"in_lives": true, "toasts": {"in_lives": true}}"#).unwrap();
        assert!(both.toasts_in_lives());
        let alone: OverlayConfig = serde_json::from_str(r#"{"in_lives": false, "toasts": {"in_lives": true}}"#).unwrap();
        assert!(!alone.toasts_in_lives());
    }

    #[test]
    fn the_overlays_notices_are_off_until_turned_on_with_every_kind_ready() {
        // A config from before the notices: off; turned on, all three kinds for 5 seconds,
        // in the top right corner.
        let old: OverlayConfig = serde_json::from_str(r#"{"enabled": true}"#).unwrap();
        assert_eq!(old.toasts, ToastConfig::default());
        assert!(!old.toasts.enabled);
        assert!(old.toasts.notifications && old.toasts.calls && old.toasts.sounds);
        assert_eq!((old.toasts.seconds, old.toasts.spot()), (5, (1.0, 0.0)));
        let saved: OverlayConfig =
            serde_json::from_str(r#"{"toasts": {"enabled": true, "calls": false, "seconds": 8, "at": [0.5, 2.0]}}"#).unwrap();
        assert!(saved.toasts.enabled && !saved.toasts.calls && saved.toasts.sounds);
        // Out of range in the file: brought back in, by the overlay's own check too.
        assert_eq!(saved.checked().toasts.spot(), (0.5, 1.0));
        assert_eq!(ToastConfig { seconds: 60, ..Default::default() }.checked().seconds, 5);
        assert_eq!(ToastConfig { seconds: 3, ..Default::default() }.checked().seconds, 3);
    }

    #[test]
    fn the_sound_wheel_has_no_key_until_one_is_chosen_and_pins_per_server() {
        // A config from before the wheel: no key (so no wheel), eight places, my most played.
        let old: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(old.sound_wheel, WheelConfig::default());
        assert_eq!(old.audio.key_settings().wheel, None);
        assert_eq!((old.sound_wheel.slots, old.sound_wheel.fill, old.sound_wheel.numbers), (8, WheelFill::Mine, true));

        let mut audio = AudioConfig::default();
        audio.wheel_key = Some(crate::keys::Binding::key("G"));
        assert_eq!(audio.key_settings().wheel, Some(crate::keys::Binding::key("G")));
        assert!(audio.key_settings().any(), "the wheel's key alone is something to watch");
        audio.wheel_key = Some(crate::keys::Binding::key("NotAKey"));
        assert_eq!(audio.key_settings().wheel, None);

        let mut w = WheelConfig::default();
        assert!(w.toggle_pin("s1", "a") && w.toggle_pin("s1", "b") && w.toggle_pin("s2", "z"));
        assert_eq!(w.pins("s1"), ["a", "b"]);
        assert_eq!(w.pins("s2"), ["z"]);
        assert!(w.pins("other").is_empty());
        // Again takes it off; a server with nothing pinned is forgotten.
        assert!(w.toggle_pin("s1", "a") && w.toggle_pin("s2", "z"));
        assert_eq!(w.pins("s1"), ["b"]);
        assert!(!w.pinned.contains_key("s2"));
        // A full wheel takes no more, and still lets one go.
        for i in 0..WheelConfig::MAX_SLOTS {
            w.toggle_pin("full", &i.to_string());
        }
        assert!(!w.toggle_pin("full", "one-more"));
        assert_eq!(w.pins("full").len(), WheelConfig::MAX_SLOTS);
        assert!(w.toggle_pin("full", "0"));

        // A hand-edited file: odd size, repeats and too many pins.
        let saved: WheelConfig = serde_json::from_str(
            r#"{"slots": 5, "fill": "popular", "numbers": false, "pinned": {"s": ["a", "a", "b", "c", "d", "e", "f", "g", "h", "i"], "empty": []}}"#,
        )
        .unwrap();
        let saved = saved.checked();
        assert_eq!((saved.slots, saved.fill, saved.numbers), (8, WheelFill::Popular, false));
        assert_eq!(saved.pins("s"), ["a", "b", "c", "d", "e", "f", "g", "h"]);
        assert!(!saved.pinned.contains_key("empty"));
    }

    #[test]
    fn the_game_overlay_is_off_until_turned_on_and_keeps_what_was_saved() {
        // A config from before the overlay: off, top left, everyone, with names.
        let old: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(old.overlay, OverlayConfig::default());
        assert!(!old.overlay.enabled);
        let saved: OverlayConfig =
            serde_json::from_str(r#"{"enabled": true, "show": "call", "corner": "bottom_right", "who": "speaking", "names": false, "size": "large", "opacity": 7.0}"#).unwrap();
        assert!(saved.enabled && !saved.names);
        assert_eq!((saved.show, saved.corner, saved.who, saved.size), (OverlayWhen::Call, OverlayCorner::BottomRight, OverlayWho::Speaking, OverlaySize::Large));
        assert!(saved.corner.right() && saved.corner.bottom());
        // Out of range in the file: brought back in.
        assert_eq!(saved.checked().opacity, 1.0);
        assert_eq!(OverlayConfig { opacity: 0.0, ..saved }.checked().opacity, OverlayConfig::MIN_OPACITY);
        assert_eq!(OverlayConfig { opacity: f32::NAN, ..saved }.checked().opacity, 1.0);
        // Not dragged anywhere: it sits in its corner, rows against that side.
        assert_eq!(saved.at, None);
        assert_eq!(saved.spot(), (1.0, 1.0));
        assert!(saved.on_right());
        assert_eq!(OverlayConfig::default().spot(), (0.0, 0.0));
        // Dragged: that place wins over the corner, and a broken file is brought into the screen.
        let dragged: OverlayConfig = serde_json::from_str(r#"{"corner": "bottom_right", "at": [0.25, 0.5]}"#).unwrap();
        assert_eq!(dragged.spot(), (0.25, 0.5));
        assert!(!dragged.on_right());
        assert_eq!(OverlayConfig { at: Some((7.0, -2.0)), ..saved }.checked().at, Some((1.0, 0.0)));
        assert_eq!(OverlayConfig { at: Some((f32::NAN, 0.5)), ..saved }.checked().at, None);
        // The key of the interactive mode is one more of the call's keys.
        let mut audio = AudioConfig::default();
        assert_eq!(audio.key_settings().overlay, None);
        audio.overlay_key = Some(crate::keys::Binding { key: "Tab".into(), shift: true, ..Default::default() });
        assert!(audio.key_settings().overlay.is_some() && audio.key_settings().any());
    }

    #[test]
    fn who_may_draw_is_everyone_with_the_overlay_on_unless_saved_otherwise() {
        use super::LiveSettings;
        use crate::models::DrawPolicy;
        let old: LiveSettings = serde_json::from_str(r#"{"fps": 30}"#).unwrap();
        assert_eq!((old.draw_policy, old.draw_fade, old.draw_overlay), (DrawPolicy::All, 0, true));
        let saved: LiveSettings = serde_json::from_str(r#"{"drawPolicy": "laser", "drawFade": 30, "drawOverlay": false}"#).unwrap();
        assert_eq!((saved.draw_policy, saved.draw_fade, saved.draw_overlay), (DrawPolicy::Laser, 30, false));
    }
}
