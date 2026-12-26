//! Color theory for themes, in OKLCH (lightness, chroma, hue), where equal steps of lightness
//! look equal. The same algorithm as `design/themes/generate.mjs` (the app's generated themes;
//! the tests check this makes them too) and the web's `theme/colorMath.ts`: the theme editor
//! builds a whole palette from a few choices, and checks (and fixes) that text reads on its
//! backgrounds.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub type Colors = BTreeMap<String, String>;

/// What the generator makes a theme from: the tint of the neutrals and the accent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    /// Hue of the backgrounds (0–360) and how tinted they are (0 gray … ~0.06 colorful).
    pub hue: f64,
    pub chroma: f64,
    /// Hue and chroma of the accent.
    pub accent_hue: f64,
    pub accent_chroma: f64,
}

// ---------------------------------------------------------------------------
// OKLCH ⇄ sRGB (Björn Ottosson's OKLab)
// ---------------------------------------------------------------------------

pub fn oklch_to_rgb(l: f64, c: f64, h: f64) -> [u8; 3] {
    let a = c * (h * std::f64::consts::PI / 180.0).cos();
    let b = c * (h * std::f64::consts::PI / 180.0).sin();
    let l_ = l + 0.3963377774 * a + 0.2158037573 * b;
    let m_ = l - 0.1055613458 * a - 0.0638541728 * b;
    let s_ = l - 0.0894841775 * a - 1.291485548 * b;
    let (l3, m3, s3) = (l_.powi(3), m_.powi(3), s_.powi(3));
    let lin = [
        4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3,
        -1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3,
        -0.0041960863 * l3 - 0.7034186147 * m3 + 1.707614701 * s3,
    ];
    lin.map(|c| {
        let v = if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.max(0.0).powf(1.0 / 2.4) - 0.055 };
        // JS `Math.round`: halves go up.
        (v.clamp(0.0, 1.0) * 255.0 + 0.5).floor() as u8
    })
}

pub fn hex(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

pub fn color(l: f64, c: f64, h: f64) -> String {
    hex(oklch_to_rgb(l, c, h))
}

pub fn is_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn rgb_of(hex: &str) -> [u8; 3] {
    let p = |i: usize| u8::from_str_radix(hex.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    [p(1), p(3), p(5)]
}

/// A `#RRGGBB` as OKLCH (lightness, chroma, hue).
pub fn hex_to_oklch(hex: &str) -> (f64, f64, f64) {
    let lin = rgb_of(hex).map(|c| {
        let v = c as f64 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    let [r, g, b] = lin;
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let ll = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
    let aa = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
    let bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
    let c = (aa * aa + bb * bb).sqrt();
    let h = (bb.atan2(aa).to_degrees() + 360.0) % 360.0;
    (ll, c, h)
}

// ---------------------------------------------------------------------------
// WCAG contrast
// ---------------------------------------------------------------------------

fn luminance(hex: &str) -> f64 {
    let lin = |c: u8| {
        let v = c as f64 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let [r, g, b] = rgb_of(hex);
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

pub fn contrast(a: &str, b: &str) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The color of hue `h`, chroma `c`, from lightness `l` stepping by `step` until it reads on
/// `bg` at `min`:1 (the closest it gets, when none does).
fn readable(l: f64, c: f64, h: f64, bg: &str, min: f64, step: f64) -> String {
    let mut l = l;
    let mut best = color(l, c, h);
    for _ in 0..100 {
        let col = color(l, c, h);
        if contrast(&col, bg) >= min {
            return col;
        }
        if contrast(&col, bg) > contrast(&best, bg) {
            best = col;
        }
        l += step;
    }
    best
}

// ---------------------------------------------------------------------------
// A theme from its choices (generate.mjs `buildTheme`)
// ---------------------------------------------------------------------------

const SUCCESS: f64 = 155.0;
const WARNING: f64 = 75.0;
const DANGER: f64 = 25.0;
const LINK: f64 = 240.0;
const WHITE: &str = "#FFFFFF";

pub fn build_colors(dark: bool, src: Source) -> Colors {
    let (hue, chroma) = (src.hue, src.chroma);
    let n = |l: f64| color(l, chroma, hue);
    // rail, column, primary, field, secondary, line, surface, active, hover, border
    let s = if dark {
        [0.155, 0.18, 0.2, 0.215, 0.22, 0.25, 0.275, 0.31, 0.335, 0.36]
    } else {
        [0.9, 0.955, 0.975, 0.995, 0.955, 0.895, 0.93, 0.905, 0.885, 0.86]
    };
    let [rail, column, primary, field, secondary, line, surface, active, hover, border] = s;
    let bg = n(primary);
    let away = if dark { 0.01 } else { -0.01 };
    let text_primary = readable(if dark { 0.97 } else { 0.22 }, chroma * 0.4, hue, &bg, 12.0, away);
    let text_normal = readable(if dark { 0.9 } else { 0.3 }, chroma * 0.5, hue, &bg, 7.0, away);
    let text_secondary = readable(if dark { 0.79 } else { 0.42 }, chroma * 0.6, hue, &bg, 4.5, away);
    let text_muted = readable(if dark { 0.68 } else { 0.5 }, chroma * 0.7, hue, &bg, 4.5, away);

    let (ah, ac) = (src.accent_hue, src.accent_chroma);
    let brand = readable(0.72, ac, ah, WHITE, 4.6, -0.005);
    let mut brand_l = 0.5;
    let mut l = 0.72;
    while l > 0.0 {
        if color(l, ac, ah) == brand {
            brand_l = l;
            break;
        }
        l -= 0.005;
    }
    let brand_hover = color(brand_l - 0.06, ac, ah);
    let brand_text = readable(if dark { 0.82 } else { 0.45 }, ac * 0.7, ah, &bg, 4.5, away);

    let fill = |h: f64, c: f64| readable(0.7, c, h, WHITE, 3.2, -0.005);
    let as_text = |h: f64, c: f64| readable(if dark { 0.78 } else { 0.5 }, c, h, &bg, 4.5, away);
    let success = fill(SUCCESS, 0.15);
    let warning = if dark { color(0.8, 0.15, WARNING) } else { color(0.72, 0.16, WARNING) };
    let danger = fill(DANGER, 0.19);
    let link = as_text(LINK, 0.14);

    let pairs: Vec<(&str, String)> = vec![
        ("bg-rail", n(rail)),
        ("bg-column", n(column)),
        ("bg-field", n(field)),
        ("line", n(line)),
        ("bg-primary", bg.clone()),
        ("bg-sidebar", n(secondary)),
        ("bg-secondary", n(secondary)),
        ("bg-tertiary", bg.clone()),
        ("bg-surface", n(surface)),
        ("bg-elevated", n(active)),
        ("bg-hover", n(hover)),
        ("bg-active", n(active)),
        ("bg-card", n(secondary)),
        ("text-primary", text_primary),
        ("text-normal", text_normal),
        ("text-secondary", text_secondary),
        ("text-muted", text_muted.clone()),
        ("text-link", link.clone()),
        ("text-brand", brand_text),
        ("text-danger", as_text(DANGER, 0.17)),
        ("text-success", as_text(SUCCESS, 0.14)),
        ("text-warning", as_text(WARNING, 0.15)),
        ("brand", brand.clone()),
        ("brand-hover", brand_hover.clone()),
        ("accent", brand),
        ("accent-hover", brand_hover),
        ("accent-text", WHITE.into()),
        ("accent-link", link),
        ("online", success.clone()),
        ("idle", warning.clone()),
        ("dnd", danger.clone()),
        ("offline", text_muted),
        ("danger", danger),
        ("danger-hover", color(0.52, 0.19, DANGER)),
        ("warning", warning),
        ("success", success),
        ("success-hover", color(0.55, 0.14, SUCCESS)),
        ("border", n(border)),
        ("border-subtle", n(surface)),
    ];
    pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

/// The generator's choices closest to a background and an accent picked as colors.
pub fn source_from_colors(background: &str, accent: &str) -> Source {
    let (_, bc, bh) = hex_to_oklch(background);
    let (_, ac, ah) = hex_to_oklch(accent);
    let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
    Source { hue: bh.round(), chroma: r3(bc.min(0.06)), accent_hue: ah.round(), accent_chroma: r3(ac.clamp(0.04, 0.3)) }
}

/// Accent hues that go with a background hue: (i18n id, hue).
pub fn harmonies(hue: f64) -> [(&'static str, f64); 4] {
    let at = |d: f64| ((hue + d + 360.0) % 360.0).round();
    [("analogous", at(-30.0)), ("complementary", at(180.0)), ("triadic", at(120.0)), ("split", at(150.0))]
}

/// A surprise from a seed: a hue for the backgrounds and a harmony of it for the accent.
pub fn random_source(seed: u64) -> Source {
    // xorshift: enough for picking colors.
    let mut x = seed | 1;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % 10_000) as f64 / 10_000.0
    };
    let hue = (next() * 360.0).floor();
    let turns = [-30.0, 30.0, 150.0, 180.0, 210.0, 120.0];
    let turn = turns[(next() * turns.len() as f64) as usize % turns.len()];
    let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
    Source { hue, chroma: r3(0.01 + next() * 0.035), accent_hue: ((hue + turn + 360.0) % 360.0).round(), accent_chroma: r3(0.11 + next() * 0.1) }
}

// ---------------------------------------------------------------------------
// Reading checks
// ---------------------------------------------------------------------------

/// (foreground, background, minimum ratio, i18n key `themes.check.<what>`).
pub const PAIRS: [(&str, &str, f64, &str); 11] = [
    ("text-primary", "bg-primary", 7.0, "titles"),
    ("text-normal", "bg-primary", 7.0, "messages"),
    ("text-secondary", "bg-primary", 4.5, "secondary"),
    ("text-muted", "bg-primary", 4.5, "muted"),
    ("text-normal", "bg-surface", 4.5, "cards"),
    ("text-link", "bg-primary", 4.5, "links"),
    ("text-brand", "bg-primary", 4.5, "mentions"),
    ("text-danger", "bg-primary", 4.5, "errors"),
    ("text-success", "bg-primary", 4.5, "success"),
    ("text-warning", "bg-primary", 4.5, "warnings"),
    ("accent-text", "accent", 4.5, "button"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub fg: &'static str,
    pub bg: &'static str,
    pub min: f64,
    pub what: &'static str,
    pub ratio: f64,
}

impl Check {
    pub fn ok(&self) -> bool {
        self.ratio >= self.min
    }
}

pub fn checks(colors: &Colors) -> Vec<Check> {
    PAIRS
        .iter()
        .filter_map(|&(fg, bg, min, what)| {
            let (f, b) = (colors.get(fg)?, colors.get(bg)?);
            (is_hex(f) && is_hex(b)).then(|| Check { fg, bg, min, what, ratio: contrast(f, b) })
        })
        .collect()
}

/// `fg` moved in lightness (never in hue) until it reads on `bg` at `min`:1.
pub fn fix_contrast(fg: &str, bg: &str, min: f64) -> String {
    if contrast(fg, bg) >= min {
        return fg.to_string();
    }
    let (l, c, h) = hex_to_oklch(fg);
    let dark_bg = luminance(bg) < 0.18;
    for dir in if dark_bg { [1.0, -1.0] } else { [-1.0, 1.0] } {
        let mut x = l;
        while (0.0..=1.0).contains(&x) {
            let col = color(x, c, h);
            if contrast(&col, bg) >= min {
                return col;
            }
            x += 0.01 * dir;
        }
    }
    if dark_bg { "#FFFFFF".into() } else { "#000000".into() }
}

/// Every failing pair fixed.
pub fn fix_all(colors: &Colors) -> Colors {
    let mut out = colors.clone();
    for (fg, bg, min, _) in PAIRS {
        if let (Some(f), Some(b)) = (out.get(fg).cloned(), out.get(bg).cloned()) {
            if is_hex(&f) && is_hex(&b) {
                out.insert(fg.to_string(), fix_contrast(&f, &b, min));
            }
        }
    }
    out
}

/// Twin tokens: changing the key changes these too (web `theme/tokens.ts` `ALIASES`).
pub fn aliases(token: &str) -> &'static [&'static str] {
    match token {
        "accent" => &["brand"],
        "accent-hover" => &["brand-hover"],
        "bg-primary" => &["bg-tertiary"],
        "text-link" => &["accent-link"],
        _ => &[],
    }
}

/// Single elements with a color of their own, optional (web `ELEMENT_TOKENS`): (token, the
/// role it follows without one, its fixed default). The generator never makes these.
pub const ELEMENTS: [(&str, Option<&str>, Option<&str>); 6] = [
    ("el-send", Some("accent"), None),
    ("el-mine", None, None),
    ("el-sidebar", Some("bg-column"), None),
    ("el-header", Some("bg-column"), None),
    ("overlay", None, Some("#111214")),
    ("moderation", None, Some("#E67E22")),
];

pub fn is_element(token: &str) -> bool {
    ELEMENTS.iter().any(|e| e.0 == token)
}

/// The tokens the editor shows, by group (web `TOKEN_GROUPS`): (i18n id, tokens).
pub const TOKEN_GROUPS: [(&str, &[&str]); 5] = [
    ("backgrounds", &["bg-rail", "bg-column", "bg-primary", "bg-secondary", "bg-sidebar", "bg-card", "bg-field", "bg-surface", "bg-elevated", "bg-hover", "bg-active"]),
    ("text", &["text-primary", "text-normal", "text-secondary", "text-muted", "text-link", "text-brand", "text-danger", "text-success", "text-warning"]),
    ("accent", &["accent", "accent-hover", "accent-text"]),
    ("status", &["online", "idle", "dnd", "offline", "success", "success-hover", "warning", "danger", "danger-hover"]),
    ("lines", &["line", "border", "border-subtle"]),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn file(json: &str) -> Colors {
        let v: serde_json::Value = serde_json::from_str(json).unwrap();
        serde_json::from_value(v["colors"].clone()).unwrap()
    }

    #[test]
    fn makes_the_generated_themes_exactly_as_design_themes_does() {
        let specs: [(&str, bool, Source); 6] = [
            (include_str!("../../../../design/themes/ocean.json"), true, Source { hue: 245.0, chroma: 0.03, accent_hue: 215.0, accent_chroma: 0.13 }),
            (include_str!("../../../../design/themes/forest.json"), true, Source { hue: 160.0, chroma: 0.022, accent_hue: 162.0, accent_chroma: 0.13 }),
            (include_str!("../../../../design/themes/plum.json"), true, Source { hue: 325.0, chroma: 0.03, accent_hue: 355.0, accent_chroma: 0.17 }),
            (include_str!("../../../../design/themes/ember.json"), true, Source { hue: 50.0, chroma: 0.018, accent_hue: 42.0, accent_chroma: 0.16 }),
            (include_str!("../../../../design/themes/sand.json"), false, Source { hue: 80.0, chroma: 0.02, accent_hue: 205.0, accent_chroma: 0.11 }),
            (include_str!("../../../../design/themes/lavender.json"), false, Source { hue: 290.0, chroma: 0.025, accent_hue: 285.0, accent_chroma: 0.18 }),
        ];
        for (json, dark, src) in specs {
            let colors = build_colors(dark, src);
            assert_eq!(colors, file(json));
            assert!(checks(&colors).iter().all(Check::ok));
        }
    }

    #[test]
    fn reads_a_color_back_and_fixes_unreadable_text() {
        let (l, c, h) = hex_to_oklch(&color(0.6, 0.08, 200.0));
        assert!((l - 0.6).abs() < 0.01 && (c - 0.08).abs() < 0.01 && (h - 200.0).abs() < 1.5);
        let fixed = fix_contrast("#333333", "#1B1C20", 4.5);
        assert!(contrast(&fixed, "#1B1C20") >= 4.5);
        let mut colors = Colors::new();
        colors.insert("text-primary".into(), "#222222".into());
        colors.insert("bg-primary".into(), "#111111".into());
        colors.insert("accent".into(), "#FFE066".into());
        colors.insert("accent-text".into(), "#FFFFFF".into());
        assert!(checks(&fix_all(&colors)).iter().all(Check::ok));
    }

    #[test]
    fn a_surprise_stays_in_range() {
        for seed in 1..50 {
            let s = random_source(seed * 7919);
            assert!((0.0..360.0).contains(&s.hue) && (0.0..360.0).contains(&s.accent_hue));
            assert!(s.chroma <= 0.06 && s.accent_chroma <= 0.3);
        }
    }
}
