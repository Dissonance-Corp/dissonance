//! Emoji as Discord shows them: Twemoji images instead of the fonts' glyphs
//! (egui can't draw color emoji from fonts).
//!
//! * Data: `design/emoji/emoji.json` (shared with the web; built by
//!   `design/emoji/build.py` from emojibase-data): categories in Discord's
//!   order, each emoji with its name, shortcodes, keywords and skin tones.
//! * Images: `assets/emoji/twemoji-72.bin`, the Twemoji 72 px PNGs packed
//!   with an index (graphics CC-BY 4.0, see `assets/emoji/LICENSE-twemoji.txt`).
//!
//! Text keeps the real characters; views paint the image over them
//! (`markdown.rs`), so copying a message still copies the emoji.

use std::collections::HashMap;
use std::sync::OnceLock;

const DATA: &str = include_str!("../../../../design/emoji/emoji.json");
const PACK: &[u8] = include_bytes!("../assets/emoji/twemoji-72.bin");

#[derive(serde::Deserialize)]
pub struct Emoji {
    /// The emoji, fully qualified (default skin).
    #[serde(rename = "u")]
    pub text: String,
    /// CLDR name ("grinning face").
    #[serde(rename = "n")]
    pub name: String,
    /// Shortcodes without colons ("grinning").
    #[serde(rename = "s", default)]
    pub shortcodes: Vec<String>,
    /// Extra search words.
    #[serde(rename = "t", default)]
    pub tags: Vec<String>,
    /// The five skin tones, light → dark.
    #[serde(rename = "k", default)]
    pub skins: Vec<String>,
}

impl Emoji {
    /// This emoji in skin tone `skin` (0 = default, 1–5 light → dark).
    pub fn with_skin(&self, skin: u8) -> &str {
        match skin {
            1..=5 => self.skins.get(skin as usize - 1).map(String::as_str).unwrap_or(&self.text),
            _ => &self.text,
        }
    }

    /// `:shortcode:` for the picker's footer.
    pub fn shortcode(&self) -> String {
        self.shortcodes.first().map(|s| format!(":{s}:")).unwrap_or_else(|| format!(":{}:", self.name.replace(' ', "_")))
    }

    fn matches(&self, needle: &str) -> bool {
        self.name.contains(needle)
            || self.shortcodes.iter().any(|s| s.contains(needle))
            || self.tags.iter().any(|t| t.starts_with(needle))
            || self.text == needle
    }
}

#[derive(serde::Deserialize)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub emojis: Vec<Emoji>,
}

#[derive(serde::Deserialize)]
struct Data {
    categories: Vec<Category>,
}

struct Index {
    categories: Vec<Category>,
    /// Emoji text without U+FE0F → its Twemoji image key.
    keys: HashMap<String, String>,
    /// Longest emoji, in chars (FE0F included), for the matcher.
    max_chars: usize,
    /// Twemoji key → PNG bytes in `PACK`.
    images: HashMap<&'static str, &'static [u8]>,
}

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let data: Data = serde_json::from_str(DATA).expect("built-in emoji data parses");
        let mut keys = HashMap::with_capacity(4000);
        let mut max_chars = 1;
        for e in data.categories.iter().flat_map(|c| &c.emojis) {
            for text in std::iter::once(&e.text).chain(&e.skins) {
                max_chars = max_chars.max(text.chars().count());
                keys.insert(strip_fe0f(text), twemoji_key(text));
            }
        }
        Index { categories: data.categories, keys, max_chars, images: unpack(PACK) }
    })
}

/// Preloads and indexes the emoji database and Twemoji assets in the background,
/// avoiding any UI thread pause when a text channel is first opened.
pub fn preload() {
    let _ = index();
}

/// Twemoji's file name for an emoji (its own rule): hex codepoints joined
/// by '-', with U+FE0F dropped unless the sequence has a ZWJ.
fn twemoji_key(text: &str) -> String {
    let zwj = text.contains('\u{200d}');
    text.chars().filter(|c| zwj || *c != '\u{fe0f}').map(|c| format!("{:x}", c as u32)).collect::<Vec<_>>().join("-")
}

fn strip_fe0f(text: &str) -> String {
    text.chars().filter(|c| *c != '\u{fe0f}').collect()
}

/// The pack's index (`design/emoji/build.py`, `pack()`).
fn unpack(pack: &'static [u8]) -> HashMap<&'static str, &'static [u8]> {
    let mut out = HashMap::new();
    let u32_at = |i: usize| pack.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    if pack.get(..4) != Some(b"TWE1") {
        return out;
    }
    let Some(count) = u32_at(4) else { return out };
    let mut entries = Vec::with_capacity(count);
    let mut i = 8;
    for _ in 0..count {
        let Some(&len) = pack.get(i) else { return HashMap::new() };
        let key = pack.get(i + 1..i + 1 + len as usize).and_then(|k| std::str::from_utf8(k).ok());
        let (Some(key), Some(off), Some(size)) = (key, u32_at(i + 1 + len as usize), u32_at(i + 5 + len as usize)) else {
            return HashMap::new();
        };
        entries.push((key, off, size));
        i += 1 + len as usize + 8;
    }
    for (key, off, size) in entries {
        if let Some(bytes) = pack.get(i + off..i + off + size) {
            out.insert(key, bytes);
        }
    }
    out
}

pub fn categories() -> &'static [Category] {
    &index().categories
}

/// The emoji at the start of `s`, longest first: (its length in bytes, its
/// Twemoji key). Plain text is skipped fast.
pub fn match_at(s: &str) -> Option<(usize, &'static str)> {
    let first = s.chars().next()?;
    // Below U+00A9 nothing is an emoji, except keycaps (#, *, 0–9 + U+20E3).
    if (first as u32) < 0xA9 && !s[first.len_utf8()..].starts_with(['\u{fe0f}', '\u{20e3}']) {
        return None;
    }
    let idx = index();
    let ends: Vec<usize> = s.char_indices().map(|(i, c)| i + c.len_utf8()).take(idx.max_chars).collect();
    for &end in ends.iter().rev() {
        if let Some(key) = idx.keys.get(&strip_fe0f(&s[..end])) {
            // A trailing FE0F belongs to the emoji too.
            let end = if s[end..].starts_with('\u{fe0f}') { end + 3 } else { end };
            return Some((end, key.as_str()));
        }
    }
    None
}

/// Image for a Twemoji key, for `egui::Image` (decoded once by egui's
/// loader, then cached).
pub fn image(key: &str) -> Option<egui::ImageSource<'static>> {
    let bytes = *index().images.get(key)?;
    Some(egui::ImageSource::Bytes { uri: format!("bytes://twemoji/{key}.png").into(), bytes: egui::load::Bytes::Static(bytes) })
}

/// Image for an emoji typed as text (reactions, the picker).
pub fn image_for(text: &str) -> Option<egui::ImageSource<'static>> {
    let (len, key) = match_at(text)?;
    (len == text.len()).then(|| image(key)).flatten()
}

/// Every emoji in `text` with nothing else but spaces, and how many (the
/// chat shows those big, like Discord). Custom ones count too.
pub fn only_emoji(text: &str) -> Option<usize> {
    let mut rest = text.trim();
    let mut n = 0;
    while !rest.is_empty() {
        let len = match custom_at(rest) {
            Some((len, _)) => len,
            None => match_at(rest)?.0,
        };
        n += 1;
        rest = rest[len..].trim_start();
    }
    (n > 0).then_some(n)
}

/// A server's custom emoji as messages write it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomRef {
    pub name: String,
    pub id: String,
    pub animated: bool,
}

/// `<:name:id>` / `<a:name:id>` at the start of `s`: (its length, what it
/// names). Names are 2–32 of `[A-Za-z0-9_]`, ids UUIDs.
pub fn custom_at(s: &str) -> Option<(usize, CustomRef)> {
    let rest = s.strip_prefix('<')?;
    let (animated, rest) = match rest.strip_prefix("a:") {
        Some(r) => (true, r),
        None => (false, rest.strip_prefix(':')?),
    };
    let colon = rest.find(':')?;
    let name = &rest[..colon];
    if !(2..=32).contains(&name.len()) || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    let after = &rest[colon + 1..];
    let id = after.get(..36)?;
    if !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') || !after[36..].starts_with('>') {
        return None;
    }
    let len = s.len() - after.len() + 37;
    Some((len, CustomRef { name: name.to_string(), id: id.to_string(), animated }))
}

/// The whole of `text` is one custom emoji token.
pub fn custom_token(text: &str) -> Option<CustomRef> {
    custom_at(text).filter(|(len, _)| *len == text.len()).map(|(_, r)| r)
}

thread_local! {
    /// The server's address, for custom emoji images (set each frame by
    /// the UI; UI thread only).
    static SERVER: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

pub fn set_server(base: &str) {
    SERVER.with(|s| {
        if *s.borrow() != base {
            *s.borrow_mut() = base.trim_end_matches('/').to_string();
        }
    });
}

/// A custom emoji's image (public, by id: `GET /api/emojis/:id`).
/// `path` on the signed-in server (stickers and other public images by id).
pub fn server_url(path: &str) -> String {
    SERVER.with(|s| format!("{}{path}", s.borrow()))
}

pub fn custom_url(id: &str) -> String {
    SERVER.with(|s| format!("{}/api/emojis/{id}", s.borrow()))
}

/// Search by name, shortcode, keyword (prefix) or the emoji itself.
pub fn search(query: &str) -> Vec<&'static Emoji> {
    let needle = query.trim().trim_matches(':').to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    categories().iter().flat_map(|c| &c.emojis).filter(|e| e.matches(&needle)).collect()
}

/// The data entry for an emoji typed as text (any skin tone).
pub fn lookup(text: &str) -> Option<&'static Emoji> {
    let t = strip_fe0f(text);
    categories()
        .iter()
        .flat_map(|c| &c.emojis)
        .find(|e| strip_fe0f(&e.text) == t || e.skins.iter().any(|k| strip_fe0f(k) == t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_and_images_load() {
        assert!(categories().len() == 8, "eight Discord categories");
        assert!(categories()[0].emojis.len() > 400);
        // Every emoji (and skin) has an image.
        for e in categories().iter().flat_map(|c| &c.emojis) {
            for t in std::iter::once(&e.text).chain(&e.skins) {
                assert!(image_for(t).is_some(), "no image for {t} ({})", e.name);
            }
        }
    }

    #[test]
    fn finds_sequences_longest_first() {
        // ZWJ family, skin tones, flags, keycaps, with or without FE0F.
        for (text, len) in [("👍🏽 nice", "👍🏽".len()), ("🏳️‍🌈!", "🏳️‍🌈".len()), ("🇧🇷🇧🇷", "🇧🇷".len()), ("1️⃣ one", "1️⃣".len()), ("❤️x", "❤️".len()), ("❤x", "❤".len())] {
            assert_eq!(match_at(text).map(|m| m.0), Some(len), "{text}");
        }
        assert_eq!(match_at("hello"), None);
        assert_eq!(match_at("1 thing"), None);
        assert_eq!(twemoji_key("🏳️‍🌈"), "1f3f3-fe0f-200d-1f308");
        assert_eq!(twemoji_key("❤️"), "2764");
    }

    #[test]
    fn custom_tokens() {
        let id = "3f2da94c-6087-4c21-8ef3-a7fa0d31eafa";
        let t = format!("<a:party_parrot:{id}> oi");
        let (len, r) = custom_at(&t).unwrap();
        assert_eq!(len, t.len() - 3);
        assert_eq!(r, CustomRef { name: "party_parrot".into(), id: id.into(), animated: true });
        assert!(custom_at(&format!("<:x:{id}>")).is_none(), "name too short");
        assert!(custom_at("<:blob:not-an-id>").is_none());
        assert_eq!(only_emoji(&format!("<:blob:{id}> 😂")), Some(2));
    }

    #[test]
    fn emoji_only_messages() {
        assert_eq!(only_emoji("😂😂 👍"), Some(3));
        assert_eq!(only_emoji("lol 😂"), None);
        assert_eq!(only_emoji("   "), None);
    }

    #[test]
    fn search_by_name_shortcode_and_tag() {
        assert!(search("thumbs").iter().any(|e| e.text == "👍"));
        assert!(search(":joy:").iter().any(|e| e.text == "😂"));
        assert!(search("laugh").iter().any(|e| e.text == "😀"));
        assert_eq!(lookup("👍🏿").map(|e| e.text.as_str()), Some("👍"));
    }
}
