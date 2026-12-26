//! "Seu Dissonance num arquivo" (Settings › Appearance): the way someone set the app up, in
//! one `.json` they keep or take to another computer, browser or account. Written and read on
//! the device only; the server never sees it. The web reads and writes the same format
//! (`frontend/src/lib/profileFile.ts`), so a file made in one app opens in the other.
//!
//! What goes in (each section optional; an app ignores what it doesn't have):
//! - `appearance`: the theme, text size, accent and density (desktop), language
//!   (`"system"` = follow the system's);
//! - `themes`: the custom themes this device knows (mine and the community ones I use), so a
//!   custom theme still shows where its account isn't signed in;
//! - `sounds`: the sounds' switch on this device, the account's sound settings
//!   (`crate::cues::SoundSettings`) and the user's own sounds (the files, keyed by sound id;
//!   base64);
//! - `voice`: mic processing, sensitivity, the soundboard's and the chat player's volumes, the
//!   call panel's wave, camera blur, and each person's volume (1 = as is);
//! - `live`: the screen share's choices both apps have (`fps`, `hint`, `drawPolicy`,
//!   `drawFade`, `drawOverlay`; the desktop adds its own);
//! - `desktop`: what only the desktop app has (shortcuts, push-to-talk, voice quality, gains).
//!
//! Never in it: devices (they are this computer's), the server, the session, drafts, keys.

use std::collections::{BTreeMap, HashMap};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::Config;

pub const FORMAT: &str = "dissonance-profile";
pub const VERSION: u32 = 1;
/// The largest file read (32 sounds of 1 MB, as base64, and some room).
pub const MAX_BYTES: u64 = 48 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub format: String,
    pub version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exported_at: Option<String>,
    /// "web" or "desktop": where it was made.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub appearance: Option<Appearance>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub themes: Vec<ProfileTheme>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sounds: Option<Sounds>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<Voice>,
    /// Screen share choices, as each app saves them (same key names).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desktop: Option<Desktop>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Appearance {
    pub theme: Option<String>,
    pub font_scale: Option<f32>,
    /// `#RRGGBB` over the theme's accent (desktop); none = the theme's own.
    pub accent: Option<String>,
    pub density: Option<crate::config::Density>,
    /// A language code, or `"system"`.
    pub language: Option<String>,
}

/// A custom theme, in the shape the server and the web use (`lib/themesApi.ts`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProfileTheme {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    /// "dark" or "light".
    pub base: String,
    pub colors: BTreeMap<String, String>,
    pub radius: f32,
    pub font: Option<String>,
    pub style: Option<String>,
    pub source: Option<Value>,
    pub overrides: Vec<String>,
    /// The community author's name, for a theme I use but didn't make.
    pub author: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Sounds {
    pub ui_sounds: Option<bool>,
    /// As the account keeps them, with `custom:<key>` naming a file of `custom`.
    pub settings: Option<crate::cues::SoundSettings>,
    /// Files from before (no `settings`): each old group's volume, 0..1.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub cue_volumes: BTreeMap<String, f32>,
    /// The user's own sounds: by sound id, or (files from before) by old group.
    pub custom: BTreeMap<String, SoundFile>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SoundFile {
    pub name: String,
    /// The file, base64.
    pub data: String,
}

impl SoundFile {
    pub fn new(name: &str, bytes: &[u8]) -> Self {
        Self { name: name.to_string(), data: base64::engine::general_purpose::STANDARD.encode(bytes) }
    }

    pub fn bytes(&self) -> Option<Vec<u8>> {
        base64::engine::general_purpose::STANDARD.decode(self.data.trim()).ok()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Voice {
    /// "ai", "standard" or "off".
    pub noise_mode: Option<String>,
    pub echo_cancellation: Option<bool>,
    pub auto_gain_control: Option<bool>,
    pub auto_sensitivity: Option<bool>,
    pub sensitivity_db: Option<f32>,
    pub soundboard_volume: Option<f32>,
    pub media_volume: Option<f32>,
    pub show_voice_wave: Option<bool>,
    pub camera_blur: Option<bool>,
    /// Each person's voice, by user id (1 = as is).
    pub user_volumes: BTreeMap<String, f32>,
    /// The sound of each person's live, by user id (1 = as is).
    pub live_volumes: BTreeMap<String, f32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Desktop {
    pub input_mode: Option<Value>,
    pub ptt_key: Option<Value>,
    pub ptt_release_ms: Option<u32>,
    pub mute_key: Option<Value>,
    pub deafen_key: Option<Value>,
    pub voice_quality: Option<Value>,
    pub input_gain: Option<f32>,
    pub output_volume: Option<f32>,
}

/// What a file holds, as the import dialog lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Appearance,
    Themes,
    Sounds,
    Voice,
    Live,
    Desktop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileError {
    TooBig,
    /// Not JSON, or not a Dissonance profile.
    NotAProfile,
}

impl Profile {
    pub fn sections(&self) -> Vec<Section> {
        let mut out = Vec::new();
        if self.appearance.is_some() {
            out.push(Section::Appearance);
        }
        if !self.themes.is_empty() {
            out.push(Section::Themes);
        }
        if self.sounds.is_some() {
            out.push(Section::Sounds);
        }
        if self.voice.is_some() {
            out.push(Section::Voice);
        }
        if self.live.is_some() {
            out.push(Section::Live);
        }
        if self.desktop.is_some() {
            out.push(Section::Desktop);
        }
        out
    }

    /// How many sounds of the user's it brings.
    pub fn sound_count(&self) -> usize {
        self.sounds.as_ref().map_or(0, |s| s.custom.len())
    }
}

/// Reads a file. Newer versions are read too: what this app doesn't know is left out.
pub fn parse(bytes: &[u8]) -> Result<Profile, ProfileError> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(ProfileError::TooBig);
    }
    let p: Profile = serde_json::from_slice(bytes).map_err(|_| ProfileError::NotAProfile)?;
    if p.format != FORMAT || p.version == 0 {
        return Err(ProfileError::NotAProfile);
    }
    Ok(p)
}

/// The file of this app's settings, with the themes and sounds the caller found.
pub fn export(
    cfg: &Config,
    themes: Vec<ProfileTheme>,
    sound_settings: crate::cues::SoundSettings,
    custom_sounds: BTreeMap<String, SoundFile>,
    exported_at: &str,
) -> Profile {
    let a = &cfg.appearance;
    let audio = &cfg.audio;
    Profile {
        format: FORMAT.into(),
        version: VERSION,
        exported_at: Some(exported_at.to_string()),
        app: Some("desktop".into()),
        appearance: Some(Appearance {
            theme: Some(a.theme.clone()),
            font_scale: Some(a.font_scale),
            accent: a.accent.clone(),
            density: Some(a.density),
            language: Some(a.language.clone().unwrap_or_else(|| "system".into())),
        }),
        themes,
        sounds: Some(Sounds {
            ui_sounds: Some(audio.ui_sounds),
            settings: Some(sound_settings),
            cue_volumes: BTreeMap::new(),
            custom: custom_sounds,
        }),
        voice: Some(Voice {
            noise_mode: Some(noise_name(audio.noise_mode()).into()),
            echo_cancellation: Some(audio.echo_cancellation),
            auto_gain_control: Some(audio.auto_gain_control),
            auto_sensitivity: Some(audio.auto_sensitivity),
            sensitivity_db: Some(audio.sensitivity_db),
            soundboard_volume: Some(audio.soundboard_volume),
            media_volume: Some(audio.media_volume),
            show_voice_wave: Some(audio.show_voice_wave),
            camera_blur: Some(audio.camera_blur),
            user_volumes: audio.user_volumes.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            live_volumes: audio.stream_volumes.iter().map(|(k, v)| (k.clone(), *v)).collect(),
        }),
        live: serde_json::to_value(cfg.live).ok(),
        desktop: Some(Desktop {
            input_mode: serde_json::to_value(&audio.input_mode).ok(),
            ptt_key: serde_json::to_value(&audio.ptt_key).ok(),
            ptt_release_ms: Some(audio.ptt_release_ms),
            mute_key: serde_json::to_value(&audio.mute_key).ok(),
            deafen_key: serde_json::to_value(&audio.deafen_key).ok(),
            voice_quality: serde_json::to_value(&cfg.voice_quality).ok(),
            input_gain: Some(audio.input_gain),
            output_volume: Some(audio.output_volume),
        }),
    }
}

fn noise_name(mode: crate::config::NoiseMode) -> &'static str {
    match mode {
        crate::config::NoiseMode::Ai => "ai",
        crate::config::NoiseMode::Standard => "standard",
        crate::config::NoiseMode::Off => "off",
    }
}

/// Puts the file's settings into `cfg` (what the file has; the rest stays). The theme only
/// when `theme_known` says this app can show it (a built-in, or a custom one it has or the
/// file brought). Themes and sounds are files of their own: the caller keeps those.
pub fn apply(cfg: &mut Config, p: &Profile, theme_known: impl Fn(&str) -> bool) {
    if let Some(a) = &p.appearance {
        let ap = &mut cfg.appearance;
        if let Some(theme) = a.theme.as_deref().filter(|t| theme_known(t)) {
            ap.theme = theme.to_string();
        }
        if let Some(scale) = a.font_scale.filter(|s| s.is_finite()) {
            ap.font_scale = scale.clamp(0.8, 1.4);
        }
        // A file from the web has no accent: the theme's own then.
        ap.accent = a.accent.clone().filter(|c| c.len() == 7 && c.starts_with('#'));
        if let Some(d) = a.density {
            ap.density = d;
        }
        if let Some(lang) = &a.language {
            ap.language = if lang == "system" { None } else { Some(lang.clone()) };
        }
    }
    let audio = &mut cfg.audio;
    if let Some(s) = &p.sounds {
        if let Some(on) = s.ui_sounds {
            audio.ui_sounds = on;
        }
    }
    if let Some(v) = &p.voice {
        let mode = match v.noise_mode.as_deref() {
            Some("ai") => Some(crate::config::NoiseMode::Ai),
            Some("standard") => Some(crate::config::NoiseMode::Standard),
            Some("off") => Some(crate::config::NoiseMode::Off),
            _ => None,
        };
        if let Some(m) = mode {
            audio.set_noise_mode(m);
        }
        set(&mut audio.echo_cancellation, v.echo_cancellation);
        set(&mut audio.auto_gain_control, v.auto_gain_control);
        set(&mut audio.auto_sensitivity, v.auto_sensitivity);
        set(&mut audio.show_voice_wave, v.show_voice_wave);
        set(&mut audio.camera_blur, v.camera_blur);
        if let Some(db) = v.sensitivity_db.filter(|d| d.is_finite()) {
            audio.sensitivity_db = db.clamp(-100.0, 0.0);
        }
        if let Some(x) = v.soundboard_volume.filter(|x| x.is_finite()) {
            audio.soundboard_volume = x.clamp(0.0, 1.0);
        }
        if let Some(x) = v.media_volume.filter(|x| x.is_finite()) {
            audio.media_volume = x.clamp(0.0, 1.0);
        }
        audio.user_volumes = v.user_volumes.iter().filter(|(_, x)| x.is_finite()).map(|(k, x)| (k.clone(), x.clamp(0.0, 2.0))).collect::<HashMap<_, _>>();
        audio.stream_volumes = v.live_volumes.iter().filter(|(_, x)| x.is_finite()).map(|(k, x)| (k.clone(), x.clamp(0.0, 1.0))).collect::<HashMap<_, _>>();
    }
    if let Some(d) = &p.desktop {
        merge(&mut audio.input_mode, d.input_mode.as_ref());
        merge(&mut audio.ptt_key, d.ptt_key.as_ref());
        merge(&mut audio.mute_key, d.mute_key.as_ref());
        merge(&mut audio.deafen_key, d.deafen_key.as_ref());
        merge(&mut cfg.voice_quality, d.voice_quality.as_ref());
        if let Some(ms) = d.ptt_release_ms {
            audio.ptt_release_ms = ms.min(crate::keys::MAX_RELEASE_MS);
        }
        if let Some(g) = d.input_gain.filter(|g| g.is_finite()) {
            audio.input_gain = g.clamp(0.0, 3.0);
        }
        if let Some(v) = d.output_volume.filter(|v| v.is_finite()) {
            audio.output_volume = v.clamp(0.0, 2.0);
        }
    }
    // The live: the file's keys over mine (a web file has fewer; the rest stays).
    if let (Some(Value::Object(theirs)), Ok(Value::Object(mut mine))) = (&p.live, serde_json::to_value(cfg.live)) {
        for (k, v) in theirs {
            if mine.contains_key(k) {
                mine.insert(k.clone(), v.clone());
            }
        }
        if let Ok(live) = serde_json::from_value(Value::Object(mine)) {
            cfg.live = live;
        }
    }
}

fn set(slot: &mut bool, value: Option<bool>) {
    if let Some(v) = value {
        *slot = v;
    }
}

/// Replaces `slot` with the file's value when it reads as one.
fn merge<T: serde::de::DeserializeOwned>(slot: &mut T, value: Option<&Value>) {
    if let Some(v) = value.and_then(|v| serde_json::from_value(v.clone()).ok()) {
        *slot = v;
    }
}

/// The account's sound settings from a file, once its own sounds went up again
/// (`new_ids`: the file's key -> the new sound's id): only the events the app knows, values of
/// the right kind, references to sounds that didn't make it dropped. A file from before (no
/// `settings`) gives each old group's volume and sound to its events.
pub fn sound_settings(s: &Sounds, new_ids: &std::collections::HashMap<String, String>) -> crate::cues::SoundSettings {
    use crate::cues::{EventSetting, SoundEvent, SoundSettings};
    let Some(raw) = &s.settings else {
        let volumes = s.cue_volumes.iter().map(|(k, v)| (k.clone(), *v)).collect();
        return crate::cues::legacy_settings(&volumes, new_ids);
    };
    let unit = |v: Option<f32>| v.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0));
    let mut out = SoundSettings { pack: raw.pack.clone(), volume: unit(raw.volume), ..Default::default() };
    for (key, e) in &raw.events {
        let Some(event) = SoundEvent::from_key(key) else { continue };
        let sound = match e.sound.as_deref() {
            Some(r) if r.starts_with("builtin:") && crate::cues::builtin_file(&r[8..]).is_some() => Some(r.to_string()),
            Some(r) if r.starts_with("custom:") => new_ids.get(&r[7..]).map(|id| format!("custom:{id}")),
            _ => None,
        };
        out.set_event(event, Some(EventSetting { sound, volume: unit(e.volume), enabled: e.enabled }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Density, NoiseMode};

    fn mine() -> Config {
        let mut cfg = Config::default();
        cfg.appearance.theme = "custom:t1".into();
        cfg.appearance.font_scale = 1.2;
        cfg.appearance.accent = Some("#C44681".into());
        cfg.appearance.density = Density::Compact;
        cfg.appearance.language = Some("en".into());
        cfg.audio.ui_sounds = false;
        cfg.audio.set_noise_mode(NoiseMode::Standard);
        cfg.audio.user_volumes.insert("bruno".into(), 1.5);
        cfg.audio.ptt_release_ms = 300;
        cfg.audio.input_device = Some("my:mic".into());
        cfg.live.fps = 60;
        cfg
    }

    #[test]
    fn a_file_carries_my_settings_to_another_computer() {
        use crate::cues::{EventSetting, SoundEvent, SoundSettings};
        let mut settings = SoundSettings { pack: Some("ocean".into()), ..Default::default() };
        settings.set_event(SoundEvent::Dm, Some(EventSetting { sound: Some("custom:a1".into()), volume: Some(0.5), ..Default::default() }));
        let sounds = BTreeMap::from([("a1".to_string(), SoundFile::new("Sino", b"RIFF...."))]);
        let file = serde_json::to_vec(&export(&mine(), vec![], settings, sounds, "2026-11-17T18:00:00Z")).unwrap();
        let p = parse(&file).expect("reads back");
        assert_eq!(p.sound_count(), 1);
        let s = p.sounds.as_ref().unwrap();
        assert_eq!(s.custom["a1"].bytes().unwrap(), b"RIFF....");
        // There, the sound went up again as b2: the event follows it.
        let there_settings = sound_settings(s, &std::collections::HashMap::from([("a1".to_string(), "b2".to_string())]));
        assert_eq!(there_settings.pack.as_deref(), Some("ocean"));
        assert_eq!(there_settings.event(SoundEvent::Dm).unwrap().sound.as_deref(), Some("custom:b2"));
        assert_eq!(there_settings.event(SoundEvent::Dm).unwrap().volume, Some(0.5));
        // It didn't make it: the event keeps its volume and plays the pack's.
        let without = sound_settings(s, &std::collections::HashMap::new());
        assert_eq!(without.event(SoundEvent::Dm).unwrap().sound, None);

        let mut there = Config::default();
        there.audio.input_device = Some("their:mic".into());
        apply(&mut there, &p, |_| true);
        assert_eq!(there.appearance, mine().appearance);
        assert!(!there.audio.ui_sounds);
        assert_eq!(there.audio.noise_mode(), NoiseMode::Standard);
        assert_eq!(there.audio.user_volumes.get("bruno"), Some(&1.5));
        assert_eq!(there.audio.ptt_release_ms, 300);
        assert_eq!(there.live.fps, 60);
        // The devices are that computer's own.
        assert_eq!(there.audio.input_device.as_deref(), Some("their:mic"));
    }

    #[test]
    fn a_file_from_the_web_changes_only_what_it_has() {
        let web = br##"{"format":"dissonance-profile","version":1,"app":"web",
            "appearance":{"theme":"ocean","fontScale":1.1,"language":"system"},
            "sounds":{"uiSounds":true,"cueVolumes":{"message":0.25},"custom":{}},
            "voice":{"noiseMode":"off","userVolumes":{"carla":0.5},"liveVolumes":{}},
            "live":{"fps":15,"hint":"detail","drawPolicy":"laser","drawFade":10,"drawOverlay":false},
            "somethingNew":{"x":1}}"##;
        let p = parse(web).unwrap();
        assert_eq!(p.sections(), vec![Section::Appearance, Section::Sounds, Section::Voice, Section::Live]);
        let mut cfg = mine();
        cfg.live.audio = false;
        apply(&mut cfg, &p, |t| t == "ocean");
        assert_eq!(cfg.appearance.theme, "ocean");
        assert_eq!(cfg.appearance.language, None);
        assert_eq!(cfg.appearance.accent, None);
        assert_eq!(cfg.appearance.density, Density::Compact, "the web has no density: mine stays");
        assert_eq!(cfg.audio.noise_mode(), NoiseMode::Off);
        assert_eq!(cfg.live.fps, 15);
        assert_eq!(cfg.live.draw_fade, 10);
        assert!(!cfg.live.audio, "a desktop-only choice the web file lacks stays");
        assert_eq!(cfg.audio.ptt_release_ms, 300, "no desktop section: shortcuts stay");
        // A file from before: the old "messages" volume on every kind of message.
        let s = sound_settings(p.sounds.as_ref().unwrap(), &Default::default());
        assert_eq!(s.event(crate::cues::SoundEvent::Mention).unwrap().volume, Some(0.25));
        assert_eq!(s.event(crate::cues::SoundEvent::Dm).unwrap().volume, Some(0.25));
    }

    #[test]
    fn a_theme_this_app_cant_show_is_left_alone() {
        let p = parse(br#"{"format":"dissonance-profile","version":1,"appearance":{"theme":"custom:gone"}}"#).unwrap();
        let mut cfg = mine();
        apply(&mut cfg, &p, |t| t != "custom:gone");
        assert_eq!(cfg.appearance.theme, "custom:t1");
    }

    #[test]
    fn other_files_are_refused() {
        assert_eq!(parse(b"not json"), Err(ProfileError::NotAProfile));
        assert_eq!(parse(br#"{"format":"something-else","version":1}"#), Err(ProfileError::NotAProfile));
        assert_eq!(parse(&vec![b' '; (MAX_BYTES + 1) as usize]), Err(ProfileError::TooBig));
    }
}

/// A real file, by hand: `DISSONANCE_PROFILE_SAMPLE=<path> cargo test -p dissonance-core
/// profile_sample -- --ignored` (a file the web exported, say).
#[cfg(test)]
#[test]
#[ignore]
fn profile_sample() {
    let path = std::env::var("DISSONANCE_PROFILE_SAMPLE").expect("DISSONANCE_PROFILE_SAMPLE");
    let p = parse(&std::fs::read(path).unwrap()).expect("a profile");
    let mut cfg = Config::default();
    apply(&mut cfg, &p, |_| true);
    println!("sections {:?}, sounds {}, theme {}, noise {:?}", p.sections(), p.sound_count(), cfg.appearance.theme, cfg.audio.noise_mode());
    for (key, f) in &p.sounds.as_ref().unwrap().custom {
        let bytes = f.bytes().expect("base64");
        let ok = crate::cues::prepare_own(bytes).is_ok();
        println!("sound {key}: plays {ok}");
    }
}
