//! Theme engine: Dissonance design tokens (`design/themes/*.json`, shared
//! with the web client) → a runtime palette + egui style.
//!
//! Built-in themes are compiled in; user themes are JSON files in the
//! config `themes/` folder (same format, may `extend` any other theme).
//! Views read colors through the accessor functions (`theme::accent()`…),
//! so switching theme/accent/size is a single `apply` call at runtime.

use dissonance_core::config::{AppearanceConfig, Density};
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, RichText, TextStyle, Vec2, Visuals};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

// ---------------------------------------------------------------------------
// Theme files
// ---------------------------------------------------------------------------

/// In the picker's order (the web's `themeList.ts`): dark ones, light ones, high contrast.
/// The generated ones come from `design/themes/generate.mjs`.
const BUILTIN: [&str; 14] = [
    include_str!("../../../../design/themes/dark.json"),
    include_str!("../../../../design/themes/amoled.json"),
    include_str!("../../../../design/themes/ocean.json"),
    include_str!("../../../../design/themes/forest.json"),
    include_str!("../../../../design/themes/plum.json"),
    include_str!("../../../../design/themes/ember.json"),
    include_str!("../../../../design/themes/pixel.json"),
    include_str!("../../../../design/themes/fortress.json"),
    include_str!("../../../../design/themes/frost.json"),
    include_str!("../../../../design/themes/light.json"),
    include_str!("../../../../design/themes/sand.json"),
    include_str!("../../../../design/themes/parchment.json"),
    include_str!("../../../../design/themes/lavender.json"),
    include_str!("../../../../design/themes/high-contrast.json"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeFile {
    pub id: String,
    pub name: String,
    /// "dark" | "light".
    #[serde(default)]
    pub base: Option<String>,
    #[serde(default)]
    pub extends: Option<String>,
    #[serde(default)]
    pub colors: HashMap<String, String>,
    #[serde(default)]
    pub radius: Option<f32>,
    /// Shown in the community gallery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Its typeface (`FONTS`); the app's own when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// How it is drawn besides its colors: `pixel` (crisp stepped corners, `crate::pixel_art`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// How the editor's generator made it (`dissonance_core::theme_gen`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<dissonance_core::theme_gen::Source>,
    /// Tokens changed by hand after generating.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<String>,
    /// A community theme I use: its author's name (`None`: mine, or a plain theme file).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Set for files loaded from the user's themes folder.
    #[serde(skip)]
    pub user: bool,
}

impl ThemeFile {
    /// A theme of the account or the gallery (`dissonance_core::themes`), as a file.
    pub fn from_custom(t: &dissonance_core::themes::CustomTheme) -> Self {
        Self {
            id: dissonance_core::themes::key(&t.id),
            name: t.name.clone(),
            base: Some(t.base.clone()),
            extends: None,
            colors: t.colors.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            radius: Some(t.radius),
            description: t.description.clone(),
            font: Some(t.font.clone()).filter(|f| !f.is_empty()),
            style: Some(t.style.clone()).filter(|s| s == "pixel" || s == "fantasy" || s == "frost" || s == "parchment"),
            source: t.source,
            overrides: t.overrides.clone(),
            author: None,
            user: true,
        }
    }

    fn file_name(id: &str) -> String {
        format!("{}.json", id.replace(':', "-"))
    }

    /// Keeps a custom theme in the themes folder (what the app shows before the server answers).
    pub fn save(&self) -> anyhow::Result<()> {
        let dir = dissonance_core::config::themes_dir()?;
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join(Self::file_name(&self.id)), serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    /// Removes a custom theme's file.
    pub fn remove(id: &str) {
        if let Ok(dir) = dissonance_core::config::themes_dir() {
            let _ = std::fs::remove_file(dir.join(Self::file_name(id)));
        }
    }
}

/// Every theme we know: built-ins first, then user files (a user file with a
/// built-in's id replaces it).
#[derive(Debug, Clone)]
pub struct ThemeLibrary {
    pub themes: Vec<ThemeFile>,
    /// Problems loading user files, shown in Settings.
    pub errors: Vec<String>,
}

impl ThemeLibrary {
    pub fn load() -> Self {
        let mut themes: Vec<ThemeFile> = BUILTIN
            .iter()
            .map(|s| serde_json::from_str(s).expect("built-in theme parses"))
            .collect();
        let mut errors = Vec::new();
        if let Ok(dir) = dissonance_core::config::themes_dir() {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
                paths.sort();
                for path in paths.into_iter().filter(|p| p.extension().is_some_and(|e| e == "json")) {
                    match std::fs::read_to_string(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|s| serde_json::from_str::<ThemeFile>(&s).map_err(|e| e.to_string()))
                    {
                        Ok(mut t) => {
                            t.user = true;
                            themes.retain(|x| x.id != t.id);
                            themes.push(t);
                        }
                        Err(e) => errors.push(format!(
                            "{}: {e}",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        )),
                    }
                }
            }
        }
        Self { themes, errors }
    }

    pub fn get(&self, id: &str) -> Option<&ThemeFile> {
        self.themes.iter().find(|t| t.id == id)
    }

    /// Flattens `extends` chains (child wins). Unknown ids fall back to dark.
    pub fn resolve(&self, id: &str) -> ResolvedTheme {
        let mut chain = Vec::new();
        let mut cur = self.get(id).or_else(|| self.get("dark"));
        while let Some(t) = cur {
            if chain.iter().any(|c: &&ThemeFile| c.id == t.id) || chain.len() > 8 {
                break; // cycle / runaway
            }
            chain.push(t);
            cur = t.extends.as_deref().and_then(|p| self.get(p));
        }
        let mut colors = HashMap::new();
        let mut base = None;
        let mut radius = None;
        let mut font = None;
        let mut style = None;
        for t in chain.iter().rev() {
            colors.extend(t.colors.iter().map(|(k, v)| (k.clone(), v.clone())));
            base = t.base.clone().or(base);
            radius = t.radius.or(radius);
            font = t.font.clone().or(font);
            style = t.style.clone().or(style);
        }
        // A user theme that extends nothing: what it lacks comes from the built-in of its base.
        if chain.last().is_some_and(|t| t.user && t.extends.is_none()) {
            let under = if base.as_deref() == Some("light") { "light" } else { "dark" };
            if let Some(b) = self.themes.iter().find(|t| t.id == under && !t.user) {
                let mut all: HashMap<String, String> = b.colors.clone();
                all.extend(colors);
                colors = all;
            }
        }
        ResolvedTheme {
            id: chain.first().map(|t| t.id.clone()).unwrap_or_else(|| "dark".into()),
            light: base.as_deref() == Some("light"),
            colors,
            radius: radius.unwrap_or(8.0),
            font: font.unwrap_or_else(|| "inter".into()),
            pixel: style.as_deref() == Some("pixel"),
            fantasy: style.as_deref() == Some("fantasy"),
            frost: style.as_deref() == Some("frost"),
            parchment: style.as_deref() == Some("parchment"),
        }
    }
}

pub struct ResolvedTheme {
    #[allow(dead_code)]
    pub id: String,
    pub light: bool,
    pub colors: HashMap<String, String>,
    pub radius: f32,
    /// The typeface (`FONTS`).
    pub font: String,
    /// Pixel art (`style: "pixel"`).
    pub pixel: bool,
    /// Fantasy (`style: "fantasy"`): gold frames, metal keys, painted backgrounds, serif titles.
    pub fantasy: bool,
    /// Frost (`style: "frost"`): stone, ice and iron (`crate::pixel_art::frost`).
    pub frost: bool,
    /// Parchment (`style: "parchment"`): old paper, leather and gold (`crate::parchment`).
    pub parchment: bool,
}


/// `c` at opacity `a` (0–255).
pub fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.trim().trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).ok()?;
    match h.len() {
        6 => Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)),
        8 => Some(Color32::from_rgba_unmultiplied((v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8)),
        _ => None,
    }
}

pub fn to_hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

pub fn shade(c: Color32, f: f32) -> Color32 {
    let m = |x: u8| ((x as f32) * f).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(m(c.r()), m(c.g()), m(c.b()))
}

// ---------------------------------------------------------------------------
// Runtime palette
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub rail_bg: Color32,
    pub panel_bg: Color32,
    /// Redesign: server rail, channel column and the lines around them.
    pub rail: Color32,
    pub column: Color32,
    pub line: Color32,
    /// Message box and other inputs of the redesign.
    pub field: Color32,
    pub main_bg: Color32,
    pub surface: Color32,
    pub input_bg: Color32,
    pub hover_bg: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_faint: Color32,
    /// Body text (between `text` and `text_muted`; web `text-normal`).
    pub text_normal: Color32,
    /// The brand color as text (mentions, links of the brand; web `text-brand`).
    pub text_brand: Color32,
    /// Red and yellow as text: readable on the theme's background (web `text-danger`, `text-warning`).
    pub text_danger: Color32,
    pub text_warning: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_text: Color32,
    pub green: Color32,
    /// Green used as text: darker in the light theme so it stays readable.
    pub text_success: Color32,
    pub yellow: Color32,
    pub red: Color32,
    pub pink: Color32,
    pub gray: Color32,
    pub link: Color32,
    pub border: Color32,
    pub border_subtle: Color32,
    pub dnd: Color32,
    pub red_hover: Color32,
    /// Single elements with a color of their own (web `theme/tokens.ts` `ELEMENT_TOKENS`); without
    /// one they follow their role: the send key the accent, the sidebar and the chat header the
    /// columns' background; my messages have none.
    pub el_send: Color32,
    pub el_mine: Option<Color32>,
    pub el_sidebar: Color32,
    pub el_header: Color32,
    /// The glass behind controls drawn over pictures and video.
    pub overlay: Color32,
    /// Moderation's color (timeout, kick).
    pub moderation: Color32,
    pub light: bool,
    pub radius: f32,
    /// Pixel art: crisp stepped corners (no smoothing of shapes) and `crate::pixel_art`.
    pub pixel: bool,
    /// Fantasy: gold frames, metal keys, round gold-ringed avatars, serif titles (`crate::pixel_art`).
    pub fantasy: bool,
    /// Frost: slate and a stone slab, iron frames with icicles, shields on the rail, spiked
    /// rings around avatars, the logo over the chat (`crate::pixel_art::frost`).
    pub frost: bool,
    /// Parchment: old paper and vellum, leather on the rail with gold medallions, gold frames,
    /// red buttons with a gold rim, gold rings around avatars (`crate::parchment`).
    pub parchment: bool,
}

impl Palette {
    fn from(t: &ResolvedTheme, accent_override: Option<&str>) -> Self {
        let c = |k: &str, fallback: u32| {
            t.colors
                .get(k)
                .and_then(|h| parse_hex(h))
                .unwrap_or(Color32::from_rgb((fallback >> 16) as u8, (fallback >> 8) as u8, fallback as u8))
        };
        let (accent, accent_hover) = match accent_override.and_then(parse_hex) {
            Some(a) => (a, shade(a, 0.86)),
            None => (c("accent", 0x7667F5), c("accent-hover", 0x6554E6)),
        };
        let column = c("bg-column", if t.light { 0xF2F3F5 } else { 0x141518 });
        let own = |k: &str| t.colors.get(k).and_then(|h| parse_hex(h));
        Self {
            el_send: own("el-send").unwrap_or(accent),
            el_mine: own("el-mine"),
            el_sidebar: own("el-sidebar").unwrap_or(column),
            el_header: own("el-header").unwrap_or(column),
            overlay: c("overlay", 0x111214),
            moderation: c("moderation", 0xE67E22),
            rail_bg: c("bg-primary", 0x1B1C20),
            panel_bg: c("bg-sidebar", 0x202127),
            // Themes without these (user files) get the redesign's dark ones.
            rail: c("bg-rail", if t.light { 0xE3E5E8 } else { 0x0E0F11 }),
            column,
            line: c("line", if t.light { 0xD4D7DC } else { 0x23252A }),
            field: c("bg-field", if t.light { 0xFFFFFF } else { 0x1E1F23 }),
            main_bg: c("bg-tertiary", 0x1B1C20),
            surface: c("bg-surface", 0x2B2D33),
            input_bg: c("bg-elevated", 0x34363E),
            hover_bg: c("bg-hover", 0x3B3E47),
            text: c("text-primary", 0xF2F3F5),
            text_muted: c("text-secondary", 0xB5BAC3),
            text_faint: c("text-muted", 0x858B98),
            text_normal: c("text-normal", 0xDBDEE1),
            text_brand: c("text-brand", 0xB9B1FF),
            text_danger: c("text-danger", 0xFF6B6E),
            text_warning: c("text-warning", 0xF4B942),
            accent,
            accent_hover,
            accent_text: c("accent-text", 0xFFFFFF),
            green: c("success", 0x35C98A),
            text_success: c("text-success", 0x35C98A),
            yellow: c("warning", 0xF4B942),
            red: c("danger", 0xF04747),
            pink: c("pink", 0xEB459E),
            gray: c("offline", 0x858B98),
            link: c("text-link", 0x28A9F5),
            border: c("border", 0x3C3F48),
            border_subtle: c("border-subtle", 0x2B2D33),
            dnd: c("dnd", 0xF04747),
            red_hover: c("danger-hover", 0xD93838),
            light: t.light,
            radius: t.radius,
            pixel: t.pixel,
            fantasy: t.fantasy,
            frost: t.frost,
            parchment: t.parchment,
        }
    }
}

/// Shown instead of the theme while the editor is open or a gallery theme is tried (nothing saved).
static PREVIEW: LazyLock<RwLock<Option<ThemeFile>>> = LazyLock::new(|| RwLock::new(None));

/// What shows instead of the chosen theme (`None`: the chosen one). Call [`apply`] after.
pub fn set_preview(theme: Option<ThemeFile>) {
    *PREVIEW.write().expect("preview lock") = theme;
}

pub fn previewing() -> bool {
    PREVIEW.read().expect("preview lock").is_some()
}

/// A corner radius `px` (at the default theme radius of 8) scaled by the theme's corners;
/// pills (≥ 100) stay pills.
pub fn cr(px: u8) -> CornerRadius {
    CornerRadius::same(crf(px as f32) as u8)
}

/// [`cr`] as a number.
pub fn crf(px: f32) -> f32 {
    if px >= 100.0 {
        return px;
    }
    let r = PALETTE.read().map(|p| p.radius).unwrap_or(8.0);
    (px * r.clamp(0.0, 24.0) / 8.0).round().min(99.0)
}

static PALETTE: LazyLock<RwLock<Palette>> = LazyLock::new(|| {
    let dark: ThemeFile = serde_json::from_str(BUILTIN[0]).expect("dark theme");
    let t = ResolvedTheme { id: dark.id, light: false, colors: dark.colors, radius: dark.radius.unwrap_or(8.0), font: "inter".into(), pixel: false, fantasy: false, frost: false, parchment: false };
    RwLock::new(Palette::from(&t, None))
});

pub fn pal() -> Palette {
    let theme = *PALETTE.read().expect("palette lock");
    if !FIXED_DARK.with(|d| d.get()) {
        return theme;
    }
    // Dark whatever the theme, in the theme's own accent.
    Palette {
        accent: theme.accent,
        accent_hover: theme.accent_hover,
        accent_text: theme.accent_text,
        radius: theme.radius,
        pixel: theme.pixel,
        fantasy: theme.fantasy,
        frost: theme.frost,
        parchment: theme.parchment,
        // The glass over pictures and moderation's color are the theme's own, even here.
        overlay: theme.overlay,
        moderation: theme.moderation,
        el_send: theme.el_send,
        ..dark_pal()
    }
}

thread_local! {
    /// What is being drawn right now keeps the dark palette whatever the theme.
    static FIXED_DARK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn with_fixed_dark<R>(on: bool, f: impl FnOnce() -> R) -> R {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) {
            FIXED_DARK.with(|d| d.set(self.0));
        }
    }
    let _back = Back(FIXED_DARK.with(|d| d.replace(on)));
    f()
}

/// Draws `f` with the dark palette whatever the theme (web `data-fixed-dark`): the
/// controls over a picture sit on dark glass, where a light theme's dark text and
/// icons could not be seen. [`pal`] and everything that reads it follow, inside `f`.
pub fn fixed_dark<R>(f: impl FnOnce() -> R) -> R {
    with_fixed_dark(true, f)
}

/// Back to the theme's own palette inside a [`fixed_dark`]: a menu or panel opened from
/// one of those controls is drawn on the theme's surface, like any other.
pub fn themed<R>(f: impl FnOnce() -> R) -> R {
    with_fixed_dark(false, f)
}

/// The built-in dark palette whatever the theme: for what stays dark in any
/// theme (web `data-fixed-dark`: the WoW Armory, controls over video).
pub fn dark_pal() -> Palette {
    static DARK: LazyLock<Palette> = LazyLock::new(|| {
        let dark: ThemeFile = serde_json::from_str(BUILTIN[0]).expect("dark theme");
        let t = ResolvedTheme { id: dark.id, light: false, colors: dark.colors, radius: dark.radius.unwrap_or(8.0), font: "inter".into(), pixel: false, fantasy: false, frost: false, parchment: false };
        Palette::from(&t, None)
    });
    *DARK
}

macro_rules! accessors {
    ($($name:ident),*) => { $( #[allow(dead_code)] pub fn $name() -> Color32 { pal().$name } )* };
}
accessors!(rail_bg, panel_bg, rail, column, line, field, main_bg, surface, input_bg, hover_bg, text, text_muted, text_faint,
           accent, accent_hover, accent_text, green, yellow, red, pink, gray, link, border,
           border_subtle, dnd, red_hover);

// ---------------------------------------------------------------------------
// Fonts + style
// ---------------------------------------------------------------------------

/// Fonts the OS already has for scripts Inter lacks (CJK, Devanagari), per
/// language, first found wins — instead of bundling ~40 MB of Noto.
fn script_font_candidates(language: &str) -> &'static [&'static str] {
    match language {
        "zh-CN" => &[
            "C:/Windows/Fonts/msyh.ttc",
            "C:/Windows/Fonts/Deng.ttf",
            "C:/Windows/Fonts/simhei.ttf",
            "C:/Windows/Fonts/simsun.ttc",
            "/System/Library/Fonts/PingFang.ttc",
            "/System/Library/Fonts/STHeiti Medium.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        ],
        "ja" => &[
            "C:/Windows/Fonts/YuGothM.ttc",
            "C:/Windows/Fonts/meiryo.ttc",
            "C:/Windows/Fonts/msgothic.ttc",
            "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
        ],
        "ko" => &[
            "C:/Windows/Fonts/malgun.ttf",
            "/System/Library/Fonts/AppleSDGothicNeo.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/nanum/NanumGothic.ttf",
        ],
        "hi" => &[
            "C:/Windows/Fonts/Nirmala.ttc",
            "C:/Windows/Fonts/Nirmala.ttf",
            "/System/Library/Fonts/Kohinoor.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansDevanagari-Regular.ttf",
            "/usr/share/fonts/noto/NotoSansDevanagari-Regular.ttf",
            "/usr/share/fonts/truetype/lohit-devanagari/Lohit-Devanagari.ttf",
        ],
        _ => &[],
    }
}

/// The OS's symbols font, for what Inter and the emoji fonts lack: box
/// drawing and geometric shapes (`┻━┻`, `□`). A few MB, so always loaded.
const SYMBOL_FONT_CANDIDATES: [&str; 6] = [
    "C:/Windows/Fonts/seguisym.ttf",
    "/System/Library/Fonts/Apple Symbols.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
];

/// Text in a script whose font only loads on demand (CJK, kana, hangul,
/// Devanagari, CJK punctuation and forms): a message showing it asks for
/// every script's font once ([`want_scripts_for`]).
pub fn needs_script_font(c: char) -> bool {
    matches!(c,
        '\u{0900}'..='\u{097F}'     // Devanagari
        | '\u{1100}'..='\u{11FF}'   // Hangul Jamo
        | '\u{2E80}'..='\u{9FFF}'   // CJK radicals, punctuation, kana, ideographs
        | '\u{AC00}'..='\u{D7AF}'   // Hangul syllables
        | '\u{F900}'..='\u{FAFF}'   // CJK compatibility ideographs
        | '\u{FE30}'..='\u{FE4F}'   // CJK compatibility forms (`︵`)
        | '\u{FF00}'..='\u{FFEF}'   // half- and full-width forms
    )
}

/// Set when drawn text needs a script font that isn't loaded; the app
/// loads them all on its next frame.
pub static WANT_ALL_SCRIPTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Marks `text` as needing every script's font when it has such characters.
pub fn want_scripts_for(text: &str) {
    if !WANT_ALL_SCRIPTS.load(std::sync::atomic::Ordering::Relaxed) && text.chars().any(needs_script_font) {
        WANT_ALL_SCRIPTS.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The typefaces a theme can use (web `theme/fonts.ts`; SIL OFL, in `assets/fonts`): (id, regular, semibold).
pub const FONTS: [(&str, &[u8], &[u8]); 5] = [
    ("inter", include_bytes!("../../../assets/fonts/Inter-Regular.ttf"), include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf")),
    ("nunito", include_bytes!("../../../assets/fonts/Nunito-Regular.ttf"), include_bytes!("../../../assets/fonts/Nunito-SemiBold.ttf")),
    ("atkinson", include_bytes!("../../../assets/fonts/AtkinsonHyperlegible-Regular.ttf"), include_bytes!("../../../assets/fonts/AtkinsonHyperlegible-SemiBold.ttf")),
    ("space-grotesk", include_bytes!("../../../assets/fonts/SpaceGrotesk-Regular.ttf"), include_bytes!("../../../assets/fonts/SpaceGrotesk-SemiBold.ttf")),
    ("jetbrains-mono", include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf"), include_bytes!("../../../assets/fonts/JetBrainsMono-SemiBold.ttf")),
];

/// Inter's heavier weights, each a family of its own (web `font-bold`, `font-extrabold`,
/// `font-black`). The other typefaces have only SemiBold, which the web also uses for every
/// weight from 500 up, so with them these families are their SemiBold.
const HEAVY: [(&str, &[u8]); 3] = [
    ("bold", include_bytes!("../../../assets/fonts/Inter-Bold.ttf")),
    ("extrabold", include_bytes!("../../../assets/fonts/Inter-ExtraBold.ttf")),
    ("black", include_bytes!("../../../assets/fonts/Inter-Black.ttf")),
];

fn font_files(id: &str) -> (&'static [u8], &'static [u8]) {
    let f = FONTS.iter().find(|f| f.0 == id).unwrap_or(&FONTS[0]);
    (f.1, f.2)
}

/// The theme's typeface now, and the language / scripts the fonts were last installed for.
static UI_FONT: LazyLock<RwLock<String>> = LazyLock::new(|| RwLock::new("inter".into()));
static LAST_FONTS: LazyLock<RwLock<(String, bool)>> = LazyLock::new(|| RwLock::new(("en".into(), false)));

/// Switches the typeface (a theme's `font`): the fonts are installed again when it changes.
fn set_ui_font(ctx: &egui::Context, id: &str) {
    let id = if FONTS.iter().any(|f| f.0 == id) { id } else { "inter" };
    if *UI_FONT.read().expect("font lock") == id {
        return;
    }
    *UI_FONT.write().expect("font lock") = id.to_string();
    let (language, all) = LAST_FONTS.read().expect("fonts lock").clone();
    install_fonts_with(ctx, &language, all);
}

/// Titles and names: the fantasy style's serif, otherwise the bold face.
pub fn title_font(size: f32) -> FontId {
    if pal().fantasy {
        FontId::new(size * font_scale() * 1.08, FontFamily::Name("title".into()))
    } else {
        strong_font(size)
    }
}

/// The fantasy style's gold: a frame's bright edge.
pub const GOLD: Color32 = Color32::from_rgb(0xC9, 0xA2, 0x4A);

/// An ornate frame around `r` (web `frame.svg`, the game's windows): a dark outline, a gold
/// edge, a band of dark iron with a fine gold line inside, and in each corner a gold
/// cornerpiece holding a red gem.
pub fn ornate_frame(painter: &egui::Painter, r: egui::Rect) {
    use egui::{pos2, Stroke, StrokeKind};
    let light = Color32::from_rgb(0xF4, 0xDF, 0xA4);
    painter.rect_stroke(r.expand(1.0), egui::CornerRadius::ZERO, Stroke::new(1.0_f32, Color32::from_rgb(11, 7, 5)), StrokeKind::Outside);
    painter.rect_stroke(r, egui::CornerRadius::ZERO, Stroke::new(2.0_f32, GOLD), StrokeKind::Inside);
    painter.rect_stroke(r.shrink(2.0), egui::CornerRadius::ZERO, Stroke::new(2.0_f32, Color32::from_rgb(0x23, 0x1A, 0x12)), StrokeKind::Inside);
    painter.rect_stroke(r.shrink(4.0), egui::CornerRadius::ZERO, Stroke::new(1.0_f32, Color32::from_rgb(0x8C, 0x6A, 0x2E)), StrokeKind::Inside);
    for (cx, cy, sx, sy) in [(r.left(), r.top(), 1.0, 1.0), (r.right(), r.top(), -1.0, 1.0), (r.left(), r.bottom(), 1.0, -1.0), (r.right(), r.bottom(), -1.0, -1.0)] {
        let p = |x: f32, y: f32| pos2(cx + x * sx, cy + y * sy);
        // The L of the cornerpiece (two bars), lit on its outer edge.
        painter.rect_filled(egui::Rect::from_two_pos(p(0.0, 0.0), p(14.0, 4.0)), 0.0, GOLD);
        painter.rect_filled(egui::Rect::from_two_pos(p(0.0, 0.0), p(4.0, 14.0)), 0.0, GOLD);
        painter.line_segment([p(0.5, 0.5), p(14.0, 0.5)], Stroke::new(1.0_f32, light));
        painter.line_segment([p(0.5, 0.5), p(0.5, 14.0)], Stroke::new(1.0_f32, light));
        // The gem: a dark setting, the red stone, a glint.
        let gem = |k: f32| vec![p(8.0, 8.0 - k), p(8.0 + k, 8.0), p(8.0, 8.0 + k), p(8.0 - k, 8.0)];
        painter.add(egui::Shape::convex_polygon(gem(5.0), Color32::from_rgb(0x2A, 0x1C, 0x0E), Stroke::NONE));
        painter.add(egui::Shape::convex_polygon(gem(3.6), Color32::from_rgb(0xC4, 0x23, 0x1A), Stroke::NONE));
        painter.circle_filled(p(7.0, 7.0), 1.0, Color32::from_rgb(0xFF, 0xC8, 0xB8));
    }
}

/// A button in the accent, the game's way (web `button.bg-brand` in the fantasy style): lit
/// from above, dark below, in a gold rim.
pub fn bevel_button(painter: &egui::Painter, r: egui::Rect, radius: egui::CornerRadius, fill: Color32, hovered: bool) {
    use egui::{Stroke, StrokeKind};
    painter.rect_filled(r, radius, fill);
    let mut mesh = egui::Mesh::default();
    let stops = [(0.0, Color32::from_white_alpha(51)), (0.48, Color32::from_white_alpha(10)), (0.52, Color32::from_black_alpha(31)), (1.0, Color32::from_black_alpha(89))];
    let inner = r.shrink(1.0);
    for (i, (y, c)) in stops.iter().enumerate() {
        let py = inner.top() + inner.height() * y;
        mesh.colored_vertex(egui::pos2(inner.left(), py), *c);
        mesh.colored_vertex(egui::pos2(inner.right(), py), *c);
        if i > 0 {
            let k = (i * 2) as u32;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k, k + 1);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
    painter.rect_stroke(r.shrink(1.0), radius, Stroke::new(1.0_f32, Color32::from_black_alpha(115)), StrokeKind::Inside);
    let rim = if hovered { Color32::from_rgb(0xF4, 0xDF, 0xA4) } else { GOLD };
    painter.rect_stroke(r, radius, Stroke::new(1.0_f32, rim), StrokeKind::Inside);
}

/// A key of dark metal with a gold rim (the fantasy style's buttons).
pub fn metal_key(painter: &egui::Painter, r: egui::Rect, radius: egui::CornerRadius, hovered: bool) {
    use egui::{Stroke, StrokeKind};
    let (top, bottom) = if hovered { (Color32::from_rgb(0x4A, 0x39, 0x26), Color32::from_rgb(0x20, 0x17, 0x0F)) } else { (Color32::from_rgb(0x3B, 0x2D, 0x1F), Color32::from_rgb(0x1A, 0x13, 0x0D)) };
    painter.rect_filled(r, radius, bottom);
    painter.rect_filled(egui::Rect::from_min_max(r.min, egui::pos2(r.max.x, r.center().y)), radius, top);
    painter.hline(r.shrink(3.0).x_range(), r.top() + 1.5, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 225, 160, 56)));
    painter.rect_stroke(r, radius, Stroke::new(1.0_f32, GOLD.gamma_multiply(0.75)), StrokeKind::Inside);
}

/// Writes `text` in font `id` (registered as `sample-<id>`), centered in `r`: the font picker's samples.
pub fn font_sample(ui: &egui::Ui, r: egui::Rect, id: &str, text: &str, size: f32, color: Color32) {
    let family = FontFamily::Name(format!("sample-{id}").into());
    let known = ui.fonts(|f| f.families().contains(&family));
    let font = if known { FontId::new(size, family) } else { strong_font(size) };
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, text, font, color);
}

/// Inter (the web client's typeface, SIL OFL) as the proportional font,
/// with egui's defaults kept as fallbacks for emoji/symbols, and the OS's
/// font for `language`'s script when Inter can't draw it.
pub fn install_fonts(ctx: &egui::Context, language: &str) {
    install_fonts_with(ctx, language, false);
}

/// [`install_fonts`], plus with `all_scripts` every other script's font (the
/// language picker names each language in its own script). Those weigh
/// ~50 MB, so only on demand.
pub fn install_fonts_with(ctx: &egui::Context, language: &str, all_scripts: bool) {
    *LAST_FONTS.write().expect("fonts lock") = (language.to_string(), all_scripts);
    let mut fonts = FontDefinitions::default();
    // The theme's typeface (`FONTS`), under the names the rest of this uses ("inter", "inter-semibold").
    let (regular, semibold) = font_files(&UI_FONT.read().expect("font lock"));
    fonts.font_data.insert("inter".into(), Arc::new(FontData::from_static(regular)));
    fonts.font_data.insert("inter-semibold".into(), Arc::new(FontData::from_static(semibold)));
    // Lucide's glyphs live in the Private Use Area, so they never shadow a
    // real character: any text can mix icons and words. It goes first:
    // Inter and egui's icon font also define some PUA codepoints.
    fonts.font_data.insert(
        "lucide".into(),
        Arc::new(FontData::from_static(include_bytes!("../../../assets/fonts/lucide.ttf"))),
    );
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "inter".into());
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "lucide".into());
    fonts.families.insert(
        FontFamily::Name("strong".into()),
        vec!["lucide".into(), "inter-semibold".into(), "inter".into()],
    );
    let inter = *UI_FONT.read().expect("font lock") == "inter";
    for (family, file) in HEAVY {
        let mut list = vec!["lucide".to_string()];
        if inter {
            fonts.font_data.insert(format!("inter-{family}"), Arc::new(FontData::from_static(file)));
            list.push(format!("inter-{family}"));
        }
        list.extend(["inter-semibold".into(), "inter".into()]);
        fonts.families.insert(FontFamily::Name(family.into()), list);
    }
    // The fantasy style's titles (Marcellus, SIL OFL).
    fonts.font_data.insert("marcellus".into(), Arc::new(FontData::from_static(include_bytes!("../../../assets/fonts/Marcellus-Regular.ttf"))));
    fonts.families.insert(FontFamily::Name("title".into()), vec!["lucide".into(), "marcellus".into(), "inter-semibold".into(), "inter".into()]);
    // Each typeface on its own, for the picker's samples.
    for (id, _, semibold) in FONTS {
        fonts.font_data.insert(format!("sample-{id}"), Arc::new(FontData::from_static(semibold)));
        fonts.families.insert(FontFamily::Name(format!("sample-{id}").into()), vec![format!("sample-{id}")]);
    }
    // Script fonts right after Inter (before egui's own fallbacks): the
    // language's first, so shared Han characters take its regional style,
    // then (when asked) the others'.
    let mut wanted = vec![language];
    if all_scripts {
        wanted.extend(["zh-CN", "ja", "ko", "hi"].into_iter().filter(|l| *l != language));
    }
    let mut added = 0;
    for lang in wanted {
        let candidates = script_font_candidates(lang);
        match candidates.iter().find_map(|path| std::fs::read(path).ok().map(|b| (path, b))) {
            Some((path, bytes)) => {
                tracing::info!("script font for {lang}: {path}");
                let name = format!("script-{lang}");
                fonts.font_data.insert(name.clone(), Arc::new(FontData::from_owned(bytes)));
                let named = std::iter::once("strong").chain(HEAVY.map(|h| h.0)).map(|f| FontFamily::Name(f.into()));
                for family in std::iter::once(FontFamily::Proportional).chain(named) {
                    let list = fonts.families.get_mut(&family).expect("family");
                    let at = list.iter().position(|f| f == "inter").map_or(list.len(), |i| i + 1 + added);
                    list.insert(at, name.clone());
                }
                added += 1;
            }
            None if !candidates.is_empty() => tracing::warn!("no system font found for {lang}; its text may show as boxes"),
            None => {}
        }
    }
    // Emoji as text (names, fields, titles; messages draw Twemoji images
    // instead): a current Noto Emoji ahead of egui's own, a trimmed 2017
    // copy without newer emoji (a channel named with a sloth showed a box).
    fonts.font_data.insert(
        "noto-emoji".into(),
        Arc::new(FontData::from_static(include_bytes!("../../../assets/fonts/NotoEmoji-Regular.ttf"))),
    );
    {
        let list = fonts.families.get_mut(&FontFamily::Proportional).expect("family");
        let at = list.iter().position(|f| f == "NotoEmoji-Regular").unwrap_or(list.len());
        list.insert(at, "noto-emoji".into());
    }
    // The OS's symbols font, after the emoji ones (so emoji keep their look).
    if let Some((path, bytes)) = SYMBOL_FONT_CANDIDATES.iter().find_map(|p| std::fs::read(p).ok().map(|b| (p, b))) {
        tracing::info!("symbols font: {path}");
        fonts.font_data.insert("os-symbols".into(), Arc::new(FontData::from_owned(bytes)));
        fonts.families.get_mut(&FontFamily::Proportional).expect("family").push("os-symbols".into());
    }
    // Fallbacks (emoji, symbols) after the named family's own fonts.
    let fallbacks = fonts.families[&FontFamily::Proportional].clone();
    for family in std::iter::once("strong").chain(HEAVY.map(|h| h.0)) {
        fonts.families.get_mut(&FontFamily::Name(family.into())).expect("family").extend(fallbacks.clone());
    }
    record_drawn_marks(&fonts);
    // Last of all, a blank zero-width glyph for every combining mark, so
    // those no font draws vanish instead of showing as boxes ("Zalgo"
    // nicknames, drawn as plain labels all over).
    fonts.font_data.insert(
        BLANK_MARKS.into(),
        Arc::new(FontData::from_static(include_bytes!("../../../assets/fonts/blank-marks.ttf"))),
    );
    for list in fonts.families.values_mut() {
        list.push(BLANK_MARKS.into());
    }
    ctx.set_fonts(fonts);
}

/// See `assets/fonts/make_blank_marks.py`.
const BLANK_MARKS: &str = "blank-marks";

/// The generic combining-diacritic blocks: accents that sit on the letter
/// before them, and what "Zalgo" text piles up dozens of. Script-specific
/// marks (Devanagari vowel signs…) are left alone.
const MARK_BLOCKS: [(char, char); 6] = [
    ('\u{0300}', '\u{036F}'),
    ('\u{0483}', '\u{0489}'),
    ('\u{1AB0}', '\u{1AFF}'),
    ('\u{1DC0}', '\u{1DFF}'),
    ('\u{20D0}', '\u{20FF}'),
    ('\u{FE20}', '\u{FE2F}'),
];

pub fn is_combining_mark(c: char) -> bool {
    MARK_BLOCKS.iter().any(|&(a, b)| (a..=b).contains(&c))
}

/// Combining marks some proportional font has a glyph for (see
/// [`draws_mark`]).
static DRAWN_MARKS: LazyLock<RwLock<std::collections::HashSet<char>>> = LazyLock::new(Default::default);

fn record_drawn_marks(fonts: &FontDefinitions) {
    use ab_glyph::Font as _;
    let parsed: Vec<ab_glyph::FontRef> = fonts.families[&FontFamily::Proportional]
        .iter()
        .filter_map(|name| fonts.font_data.get(name))
        .filter_map(|data| ab_glyph::FontRef::try_from_slice_and_index(&data.font, data.index).ok())
        .collect();
    let drawn = MARK_BLOCKS
        .iter()
        .flat_map(|&(a, b)| a..=b)
        .filter(|&c| parsed.iter().any(|f| f.glyph_id(c).0 != 0))
        .collect();
    *DRAWN_MARKS.write().expect("marks lock") = drawn;
}

/// Whether the installed fonts can draw combining mark `c`. egui has no
/// glyph fallback for the rest: each would be a "◻" after its letter.
pub fn draws_mark(c: char) -> bool {
    DRAWN_MARKS.read().expect("marks lock").contains(&c)
}

static FONT_SCALE: LazyLock<RwLock<f32>> = LazyLock::new(|| RwLock::new(1.0));

/// Current text/font scaling factor (between 0.8 and 1.4, default 1.0).
pub fn font_scale() -> f32 {
    *FONT_SCALE.read().unwrap_or_else(|p| p.into_inner())
}

pub fn set_font_scale(scale: f32) {
    *FONT_SCALE.write().unwrap_or_else(|p| p.into_inner()) = scale.clamp(0.8, 1.4);
}

/// Proportional text in Inter Regular, scaled by `font_scale()`.
pub fn prop_font(size: f32) -> FontId {
    FontId::proportional(size * font_scale())
}

/// Monospace text, scaled by `font_scale()`.
pub fn mono_font(size: f32) -> FontId {
    FontId::monospace(size * font_scale())
}

/// Heading/brand text in Inter SemiBold, scaled by `font_scale()`.
pub fn strong_font(size: f32) -> FontId {
    FontId::new(size * font_scale(), FontFamily::Name("strong".into()))
}

/// Inter Bold, 700 (web `font-bold`), scaled by `font_scale()`.
pub fn bold_font(size: f32) -> FontId {
    FontId::new(size * font_scale(), FontFamily::Name("bold".into()))
}

/// Inter ExtraBold, 800 (web `font-extrabold`), scaled by `font_scale()`.
pub fn extrabold_font(size: f32) -> FontId {
    FontId::new(size * font_scale(), FontFamily::Name("extrabold".into()))
}

/// Inter Black, 900 (web `font-black`), scaled by `font_scale()`.
pub fn black_font(size: f32) -> FontId {
    FontId::new(size * font_scale(), FontFamily::Name("black".into()))
}

/// Applies `appearance` from `lib` to the palette and egui style.
pub fn apply(ctx: &egui::Context, lib: &ThemeLibrary, appearance: &AppearanceConfig) {
    let preview = PREVIEW.read().expect("preview lock").clone();
    let (resolved, accent) = match preview {
        // Over the built-in of its base: any token it lacks comes from there.
        Some(t) => {
            let base = lib.resolve(if t.base.as_deref() == Some("light") { "light" } else { "dark" });
            let mut colors = base.colors;
            colors.extend(t.colors.clone());
            (ResolvedTheme { id: t.id.clone(), light: t.base.as_deref() == Some("light"), colors, radius: t.radius.unwrap_or(8.0), font: t.font.clone().unwrap_or_else(|| "inter".into()), pixel: t.style.as_deref() == Some("pixel"), fantasy: t.style.as_deref() == Some("fantasy"), frost: t.style.as_deref() == Some("frost"), parchment: t.style.as_deref() == Some("parchment") }, None)
        }
        None => (lib.resolve(&appearance.theme), appearance.accent.as_deref()),
    };
    let p = Palette::from(&resolved, accent);
    set_ui_font(ctx, &resolved.font);
    // Pixel art: shapes drawn without smoothing, so small corners come out as pixel steps.
    ctx.tessellation_options_mut(|o| o.feathering = !p.pixel);
    *PALETTE.write().expect("palette lock") = p;

    // Pin egui's theme to the palette's: left on "follow the system", the OS
    // theme swaps in egui's stock style (white inputs on a dark theme) after
    // this runs.
    ctx.set_theme(if p.light { egui::Theme::Light } else { egui::Theme::Dark });
    let mut style = (*ctx.style()).clone();
    let mut v = if p.light { Visuals::light() } else { Visuals::dark() };
    v.panel_fill = p.panel_bg;
    // Popups (menus, tooltips, dropdowns): the web's menu frame, `#141518`
    // with a `#2B2D33` line (PersonContextMenu.tsx `CONTENT`). Dialogs set
    // their own frames, so this only reaches popups.
    v.window_fill = p.column;
    v.extreme_bg_color = p.input_bg;
    v.faint_bg_color = p.hover_bg;
    v.code_bg_color = p.input_bg;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.link;
    v.warn_fg_color = p.yellow;
    v.error_fg_color = p.red;
    v.selection.bg_fill = p.accent.linear_multiply(0.45);
    v.selection.stroke = egui::Stroke::new(1.0_f32, p.accent);
    v.window_stroke = egui::Stroke::new(1.0_f32, p.border_subtle);
    let r = CornerRadius::same(p.radius.clamp(0.0, 24.0) as u8);
    v.window_corner_radius = CornerRadius::same((p.radius * 1.5).clamp(0.0, 24.0) as u8);
    // rounded-[14px] at the default radius (8), following the theme's.
    v.menu_corner_radius = CornerRadius::same((p.radius * 1.75).clamp(0.0, 24.0) as u8);
    // shadow-[0_18px_44px_rgba(0,0,0,0.6)]
    v.popup_shadow = egui::Shadow { offset: [0, 18], blur: 44, spread: 0, color: egui::Color32::from_black_alpha(if p.light { 60 } else { 153 }) };
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = r;
    }
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, p.border);
    // Weak text (hints, disabled) fades toward this; keep it the panel color.
    v.widgets.noninteractive.weak_bg_fill = p.panel_bg;
    v.widgets.noninteractive.bg_fill = p.panel_bg;
    v.widgets.inactive.bg_fill = p.input_bg;
    v.widgets.inactive.weak_bg_fill = p.input_bg;
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, p.text_muted);
    v.widgets.hovered.bg_fill = p.hover_bg;
    v.widgets.hovered.weak_bg_fill = p.hover_bg;
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, p.text);
    v.widgets.active.bg_fill = p.accent_hover;
    v.widgets.active.weak_bg_fill = p.accent_hover;
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, p.accent_text);
    style.visuals = v;

    // Scale font/text sizes directly without zooming window geometry/panels.
    let s = appearance.font_scale.clamp(0.8, 1.4);
    set_font_scale(s);
    ctx.set_zoom_factor(1.0);
    for (ts, size) in [
        (TextStyle::Body, 14.0 * s),
        (TextStyle::Button, 14.0 * s),
        (TextStyle::Small, 12.0 * s),
        (TextStyle::Monospace, 13.0 * s),
    ] {
        style.text_styles.insert(ts, FontId::proportional(size));
    }
    style.text_styles.insert(TextStyle::Monospace, FontId::monospace(13.0 * s));
    style.text_styles.insert(TextStyle::Heading, strong_font(18.0));

    let d = match appearance.density {
        Density::Compact => 0.7,
        Density::Cozy => 1.0,
        Density::Roomy => 1.35,
    };
    style.spacing.item_spacing = Vec2::new(6.0 * d, 4.0 * d);
    style.spacing.button_padding = Vec2::new(10.0 * d, 5.0 * d);
    style.spacing.menu_margin = Margin::same((6.0 * d) as i8);
    // min-w-[208px]
    style.spacing.menu_width = 208.0;
    style.spacing.window_margin = Margin::same((12.0 * d) as i8);
    style.spacing.interact_size.y = 20.0 * d.max(0.85);
    ctx.style_mut(|st| *st = style.clone());
}

// ---------------------------------------------------------------------------
// Text helpers
// ---------------------------------------------------------------------------

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(text_muted()).small()
}

pub fn faint(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(text_faint()).small()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_font_is_installed_and_draws_differently() {
        let ctx = egui::Context::default();
        install_fonts(&ctx, "pt-BR");
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let widths: Vec<f32> = FONTS
            .iter()
            .map(|(id, _, _)| {
                let family = FontFamily::Name(format!("sample-{id}").into());
                assert!(ctx.fonts(|f| f.families().contains(&family)), "{id} not installed");
                ctx.fonts(|f| f.layout_no_wrap("Aagjy".into(), FontId::new(20.0, family.clone()), Color32::WHITE).size().x)
            })
            .collect();
        // JetBrains Mono (monospaced) is wider than Inter.
        assert!((widths[4] - widths[0]).abs() > 1.0, "{widths:?}");
        // A theme's font replaces the app's.
        set_ui_font(&ctx, "jetbrains-mono");
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let w = ctx.fonts(|f| f.layout_no_wrap("Aagjy".into(), prop_font(20.0), Color32::WHITE).size().x);
        assert!((w - widths[4]).abs() < 1.0, "{w} vs {widths:?}");
        set_ui_font(&ctx, "inter");
    }

    /// `design/themes` must match the web client's CSS variables (generated from these
    /// files by `frontend/scripts/gen-theme-css.mjs`).
    #[test]
    fn tokens_match_web_css() {
        let css = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/src/theme/themes.css"))
            .expect("frontend/src/theme/themes.css");
        let block = |selector: &str| -> HashMap<String, String> {
            let start = css.find(selector).unwrap_or_else(|| panic!("{selector} in index.css"));
            let body = &css[start..start + css[start..].find('}').unwrap()];
            body.lines()
                .filter_map(|l| {
                    let l = l.trim();
                    let rest = l.strip_prefix("--color-")?;
                    let (k, v) = rest.split_once(':')?;
                    let v = v.split(';').next()?.trim();
                    Some((k.trim().to_string(), v.to_uppercase()))
                })
                .collect()
        };
        let lib = ThemeLibrary {
            themes: BUILTIN.iter().map(|s| serde_json::from_str(s).unwrap()).collect(),
            errors: vec![],
        };
        for (selector, id) in [("@theme static {", "dark"), ("[data-theme=\"light\"]", "light"), ("[data-theme=\"amoled\"]", "amoled")] {
            let web = block(selector);
            assert!(!web.is_empty(), "{selector} has no colors");
            let own = &lib.resolve(id).colors;
            for (k, v) in &web {
                let mine = own.get(k).map(|x| x.to_uppercase());
                assert_eq!(mine.as_deref(), Some(v.as_str()), "{id}: --color-{k} differs from the web");
            }
        }
    }

    #[test]
    fn extends_chain_resolves_and_overrides() {
        let lib = ThemeLibrary {
            themes: BUILTIN.iter().map(|s| serde_json::from_str(s).unwrap()).collect(),
            errors: vec![],
        };
        let hc = lib.resolve("high-contrast");
        assert_eq!(hc.colors["bg-primary"], "#000000", "from amoled");
        assert_eq!(hc.colors["text-primary"], "#FFFFFF", "own");
        assert_eq!(hc.colors["online"], "#35C98A", "from dark");
        assert!(!hc.light);
        assert!(lib.resolve("light").light);
        assert_eq!(lib.resolve("nope").id, "dark");
    }

    #[test]
    fn hex_roundtrip() {
        assert_eq!(to_hex(parse_hex("#7667f5").unwrap()), "#7667F5");
        assert!(parse_hex("nothex").is_none());
    }
}

#[cfg(test)]
mod marks_tests {
    use egui::FontId;

    #[test]
    fn script_text_asks_for_the_fonts() {
        // /tableflip and /shrug: katakana and a CJK form need them; box drawing doesn't.
        assert!("(╯°□°)╯︵ ┻━┻".chars().any(super::needs_script_font));
        assert!("¯\\_(ツ)_/¯".chars().any(super::needs_script_font));
        assert!(!"┻━┻ □ ° º".chars().any(super::needs_script_font));
        assert!(!"Olá, você está aí?".chars().any(super::needs_script_font));
        assert!("नमस्ते".chars().any(super::needs_script_font));
        assert!("안녕".chars().any(super::needs_script_font));
    }

    #[test]
    fn undrawn_marks_are_blank_not_boxes() {
        let ctx = egui::Context::default();
        super::install_fonts(&ctx, "pt-BR");
        // Inter has the acute accent.
        assert!(super::draws_mark('\u{301}'));
        // Which other marks a real font draws depends on the OS's symbols font
        // (Segoe UI Symbol has the overline): the blank font never counts, and
        // every mark has a glyph either way.
        let undrawn: Vec<char> = super::MARK_BLOCKS.iter().flat_map(|&(a, b)| a..=b).filter(|&c| !super::draws_mark(c)).collect();
        assert!(!undrawn.is_empty(), "the blank font doesn't count as drawing");
        let _ = ctx.run(Default::default(), |ctx| {
            ctx.fonts(|f| {
                for font in [FontId::proportional(14.0), super::strong_font(14.0), FontId::monospace(14.0)] {
                    for c in ['\u{305}', undrawn[0]] {
                        assert!(f.has_glyph(&font, c), "{font:?} would draw a box for {c:?}");
                    }
                }
            });
        });
    }
}
