//! Message text formatting, matching the web client's `FormattedMessage`:
//! fenced code blocks, headings, quotes and lists (the block rules are
//! shared with the web: `design/markdown/cases.json`, run by the
//! `shared_cases` test), `inline code`, **bold**, *italic* / _italic_,
//! ~~strike~~, ||spoilers||, links (clickable, image links previewed),
//! @mentions.
//!
//! Each paragraph is one wrapped galley; link clicks are mapped back from
//! the glyph under the pointer, so text wraps exactly like plain text.

use crate::widgets::Tip as _;
use crate::{icons, theme};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Frame, Margin, RichText, Sense, Stroke, Ui};

#[derive(Debug, PartialEq)]
pub enum Block {
    Text(String),
    /// `# `, `## `, `### ` (the space is required: `#canal` is a mention).
    Heading { level: u8, text: String },
    /// `> ` lines (or a lone `>`), together.
    Quote(String),
    /// `- ` / `* ` (bullet) or `1. ` (ordered, from that number).
    List { ordered: bool, start: u32, items: Vec<String> },
    /// ``` fences, with the language right after them (web `(\w+)?`). The
    /// text is kept as written; drawing trims its last newline.
    Code { lang: String, body: String },
}

/// Splits a message into blocks (web `parseBlocks`). An unclosed fence is
/// text.
pub fn blocks(src: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(start) = rest.find("```") {
        let after = &rest[start + 3..];
        let lang_len = after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(after.len());
        let body_at = lang_len + usize::from(after[lang_len..].starts_with('\n'));
        let Some(end) = after[body_at..].find("```") else { break };
        out.extend(line_blocks(&rest[..start]));
        out.push(Block::Code { lang: after[..lang_len].to_string(), body: after[body_at..body_at + end].to_string() });
        rest = &after[body_at + end + 3..];
    }
    out.extend(line_blocks(rest));
    out
}

/// The non-code part of a message, line by line (web `parseLines`).
fn line_blocks(segment: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut text: Vec<&str> = Vec::new();
    // Blank lines at the edges of a text run belong to no one; inside, they stay.
    let flush = |out: &mut Vec<Block>, text: &mut Vec<&str>| {
        let first = text.iter().position(|l| !l.trim().is_empty());
        let last = text.iter().rposition(|l| !l.trim().is_empty());
        if let (Some(a), Some(b)) = (first, last) {
            out.push(Block::Text(text[a..=b].join("\n")));
        }
        text.clear();
    };
    for line in segment.split('\n') {
        if let Some((level, title)) = heading(line) {
            flush(&mut out, &mut text);
            out.push(Block::Heading { level, text: title.to_string() });
        } else if let Some(body) = quote(line) {
            flush(&mut out, &mut text);
            match out.last_mut() {
                Some(Block::Quote(q)) => {
                    q.push('\n');
                    q.push_str(body);
                }
                _ => out.push(Block::Quote(body.to_string())),
            }
        } else if let Some((ordered, number, item)) = list_item(line) {
            flush(&mut out, &mut text);
            match out.last_mut() {
                Some(Block::List { ordered: o, items, .. }) if *o == ordered => items.push(item.to_string()),
                _ => out.push(Block::List { ordered, start: number, items: vec![item.to_string()] }),
            }
        } else {
            // A blank line right after a block isn't text of its own.
            if text.is_empty() && line.trim().is_empty() && !out.is_empty() {
                continue;
            }
            text.push(line);
        }
    }
    flush(&mut out, &mut text);
    out
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    let title = line[hashes..].strip_prefix(' ')?;
    ((1..=3).contains(&hashes) && !title.is_empty()).then_some((hashes as u8, title))
}

fn quote(line: &str) -> Option<&str> {
    if line == ">" {
        return Some("");
    }
    line.strip_prefix("> ")
}

/// `(ordered, first number, item)`.
fn list_item(line: &str) -> Option<(bool, u32, &str)> {
    if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        return (!item.is_empty()).then_some((false, 1, item));
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=9).contains(&digits) {
        return None;
    }
    let item = line[digits..].strip_prefix(". ")?;
    (!item.is_empty()).then(|| (true, line[..digits].parse().unwrap_or(1), item))
}

/// Byte offsets of each `||spoiler||`'s opening and closing bars (web
/// `spoilerParts`): not inside `code`, never empty.
pub fn spoiler_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        if let Some(r) = rest.strip_prefix('`') {
            // Inline code: skipped whole, bars and all.
            i += r.find('`').map_or(rest.len(), |e| e + 2);
            continue;
        }
        if let Some(r) = rest.strip_prefix("||") {
            match r.find("||") {
                Some(e) if e > 0 => {
                    out.push((i, i + 2 + e));
                    i += e + 4;
                }
                _ => i += 2,
            }
            continue;
        }
        i += rest.chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// A message's text for a list preview (the DM list): each spoiler as one
/// bullet per character (web `hideSpoilers`).
pub fn hide_spoilers(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (open, close) in spoiler_ranges(text) {
        out.push_str(&text[at..open]);
        out.extend(std::iter::repeat_n('•', text[open + 2..close].chars().count()));
        at = close + 2;
    }
    out.push_str(&text[at..]);
    out
}

/// A line split into plain parts and spoilers (for the shared cases).
#[cfg(test)]
#[derive(Debug, PartialEq)]
pub enum Part {
    Plain(String),
    Spoiler(String),
}

#[cfg(test)]
pub fn spoiler_parts(text: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut at = 0;
    for (open, close) in spoiler_ranges(text) {
        if open > at {
            parts.push(Part::Plain(text[at..open].to_string()));
        }
        parts.push(Part::Spoiler(text[open + 2..close].to_string()));
        at = close + 2;
    }
    if at < text.len() {
        parts.push(Part::Plain(text[at..].to_string()));
    }
    parts
}

/// What a span of laid-out text is, for clicks.
#[derive(Debug, Clone, PartialEq)]
pub enum Span {
    Link(String),
    Mention(String),
    /// A hidden spoiler (its index in the paragraph): a click reveals it.
    Spoiler(usize),
}

pub struct Inline {
    pub job: LayoutJob,
    /// Char ranges in the galley → what they are.
    pub spans: Vec<(std::ops::Range<usize>, Span)>,
    pub images: Vec<String>,
    /// Emoji to paint: the job section holding each one's first character
    /// (drawn transparent, it reserves the room) → its image.
    pub emojis: Vec<(u32, EmojiImage)>,
    /// Their size, px.
    pub emoji_px: f32,
}

const IMAGE_EXT: [&str; 5] = [".png", ".jpg", ".jpeg", ".gif", ".webp"];

/// A message's image links through its server (`Message::images`): the link as written → the
/// server's address for its picture, and the server to resolve that against.
#[derive(Clone, Copy, Default)]
pub struct Images<'a> {
    pub links: Option<&'a std::collections::HashMap<String, String>>,
    pub base: Option<&'a str>,
}

impl Images<'_> {
    /// Where the picture of the link `written` is loaded from: a GIF provider's directly (the
    /// GIF picker loads from them anyway), anything else through the server. None when the
    /// server gave no address (an encrypted message): then only the link shows, and nothing is
    /// fetched from that site, which would learn this person's address.
    pub fn source(&self, written: &str) -> Option<String> {
        let href = if written.starts_with("www.") { format!("https://{written}") } else { written.to_string() };
        if gif_host(&href) {
            return Some(href);
        }
        let src = crate::widgets::resolve_url(self.base, self.links?.get(written)?);
        // The server's address has no file name: an animation gets the mark that makes it play
        // (`image_loader::playable`), from the link's own name.
        let name = written.split(['?', '#']).next().unwrap_or(written).to_ascii_lowercase();
        Some(match [".gif", ".webp"].iter().find(|e| name.ends_with(*e)) {
            Some(ext) => format!("{src}#{ext}"),
            None => src,
        })
    }
}

/// GIPHY's and KLIPY's hosts (web `gifHost`). Read with `url::Url`, as the picture loader
/// (ureq) reads it: `https://media.giphy.com:x@evil.example/` connects to evil.example. A link
/// with a user name or password is never fetched directly.
fn gif_host(href: &str) -> bool {
    let Ok(url) = url::Url::parse(href) else { return false };
    let host = url.host_str().unwrap_or("");
    url.username().is_empty()
        && url.password().is_none()
        && ["giphy.com", "klipy.com"].iter().any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

pub fn is_image_url(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    IMAGE_EXT.iter().any(|e| path.ends_with(e))
}

#[derive(Clone, Copy, Default)]
struct Style {
    bold: bool,
    italic: bool,
    strike: bool,
    /// Inside a spoiler: `Some(hidden)`.
    spoiler: Option<bool>,
}

/// Where an emoji's picture comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum EmojiImage {
    /// Bundled Twemoji, by key.
    Twemoji(&'static str),
    /// A server's custom emoji, by id (`GET /api/emojis/:id`).
    Custom(String),
}

/// Lays out one paragraph of inline markdown (emoji ~1.35× the text, like
/// Discord's 22 px on 16 px).
pub fn inline(text: &str, size: f32, color: Color32) -> Inline {
    inline_with(text, size, color, (size * 1.35).round())
}

/// Plain text (no markdown) with its emoji as room for their pictures, for
/// a text field's layouter: every character is kept, so the cursor lines up.
/// Lay out with [`layout_fitted`], then [`paint_emojis`] at the galley.
pub fn plain_job(text: &str, font: FontId, color: Color32, emoji_px: f32) -> (LayoutJob, Vec<(u32, EmojiImage)>) {
    let mut job = LayoutJob::default();
    let mut emojis = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let custom = crate::emoji::custom_at(rest).map(|(len, r)| (len, EmojiImage::Custom(r.id)));
        let found = custom.or_else(|| crate::emoji::match_at(rest).map(|(len, key)| (len, EmojiImage::Twemoji(key))));
        let Some((len, image)) = found else {
            i += rest.chars().next().map_or(1, char::len_utf8);
            continue;
        };
        if start < i {
            job.append(&text[start..i], 0.0, TextFormat::simple(font.clone(), color));
        }
        let first = rest.chars().next().map_or(1, char::len_utf8);
        emojis.push((job.sections.len() as u32, image));
        job.append(&rest[..first], 0.0, TextFormat::simple(FontId::proportional(emoji_px), Color32::TRANSPARENT));
        job.append(&rest[first..len], 0.0, TextFormat::simple(FontId::proportional(1.0), Color32::TRANSPARENT));
        i += len;
        start = i;
    }
    if start < text.len() || job.sections.is_empty() {
        job.append(&text[start..], 0.0, TextFormat::simple(font, color));
    }
    (job, emojis)
}

/// One line of plain text (no markdown) with its emoji as pictures, cut
/// with "…" at `max_w`: window titles, names. Laid out, not painted yet.
pub fn line(ui: &Ui, text: &str, font: FontId, color: Color32, max_w: f32) -> Line {
    let px = (font.size * 1.25).round();
    let (mut job, emojis) = plain_job(&tame_marks(text, theme::draws_mark), font, color, px);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    let galley = layout_fitted(ui, job, &emojis, px);
    Line { galley, emojis, px }
}

/// A short text wrapped to the space left, its emoji as pictures (a heading, a sentence
/// with a name people typed in it). Takes its room in `ui`.
pub fn wrapped(ui: &mut Ui, text: &str, font: FontId, color: Color32) -> egui::Response {
    let px = (font.size * 1.25).round();
    let (mut job, emojis) = plain_job(&tame_marks(text, theme::draws_mark), font, color, px);
    job.wrap.max_width = ui.available_width();
    let galley = layout_fitted(ui, job, &emojis, px);
    let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::hover());
    ui.painter().galley(rect.min, galley.clone(), color);
    paint_emojis(ui, rect.min, &galley, &emojis, px);
    resp
}

/// A laid-out [`line`].
pub struct Line {
    pub galley: std::sync::Arc<egui::Galley>,
    emojis: Vec<(u32, EmojiImage)>,
    px: f32,
}

impl Line {
    pub fn size(&self) -> egui::Vec2 {
        self.galley.size()
    }

    /// Paints the text and its emoji with the top left at `pos`.
    pub fn paint(&self, ui: &Ui, pos: egui::Pos2, color: Color32) {
        ui.painter().galley(pos, self.galley.clone(), color);
        paint_emojis(ui, pos, &self.galley, &self.emojis, self.px);
    }

    /// Takes room in `ui` and paints there.
    pub fn show(self, ui: &mut Ui, color: Color32) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(self.size(), Sense::hover());
        self.paint(ui, rect.min, color);
        resp
    }
}

/// Where each emoji sits in `text`, in characters (a text field's cursor
/// units): sequences like `<:name:id>` or 👍🏽 are one picture.
pub fn emoji_char_ranges(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let (mut i, mut chars) = (0, 0);
    while i < text.len() {
        let rest = &text[i..];
        let len = crate::emoji::custom_at(rest).map(|(len, _)| len).or_else(|| crate::emoji::match_at(rest).map(|(len, _)| len));
        let len = len.unwrap_or_else(|| rest.chars().next().map_or(1, char::len_utf8));
        let n = rest[..len].chars().count();
        if n > 1 {
            out.push(chars..chars + n);
        }
        i += len;
        chars += n;
    }
    out
}

/// Keeps a text field's editing whole around emoji: the cursor never stops
/// inside one (it jumps past, in the direction it came from), and deleting
/// one character of one removes all of it. `before` is the text and cursor
/// of the previous frame. Returns true when it changed `text`.
pub fn keep_emoji_whole(ctx: &egui::Context, id: egui::Id, text: &mut String, before: &(String, usize)) -> bool {
    use egui::text::{CCursor, CCursorRange};
    let Some(mut state) = egui::TextEdit::load_state(ctx, id) else { return false };
    let Some(range) = state.cursor.char_range() else { return false };
    let mut changed = false;
    let mut cursor = range.primary.index;
    let (old, old_cursor) = before;
    let (old_n, new_n) = (old.chars().count(), text.chars().count());
    if old_n == new_n + 1 && *old != *text {
        // One character gone: if it was part of an emoji, take the rest too.
        let at = old.chars().zip(text.chars()).take_while(|(a, b)| a == b).count();
        if let Some(r) = emoji_char_ranges(old).into_iter().find(|r| r.contains(&at)) {
            *text = old.chars().take(r.start).chain(old.chars().skip(r.end)).collect();
            cursor = r.start;
            changed = true;
        }
    } else if range.primary == range.secondary {
        if let Some(r) = emoji_char_ranges(text).into_iter().find(|r| r.start < cursor && cursor < r.end) {
            cursor = if *old_cursor <= r.start { r.end } else { r.start };
        } else {
            return false;
        }
    } else {
        return false;
    }
    state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(cursor))));
    state.store(ctx, id);
    changed
}

/// [`inline`] with emoji at `emoji_px` (48 for emoji-only messages).
pub fn inline_with(text: &str, size: f32, color: Color32, emoji_px: f32) -> Inline {
    inline_full(text, size, color, emoji_px, false, &[])
}

/// `inline_with`, bold throughout (`bold`, for headings), with the spoilers
/// whose index is in `revealed` shown and the others hidden.
pub fn inline_full(text: &str, size: f32, color: Color32, emoji_px: f32, bold: bool, revealed: &[usize]) -> Inline {
    theme::want_scripts_for(text);
    let p = theme::pal();
    let spoilers = spoiler_ranges(text);
    // (spoiler index, where it started in the job's chars and bytes)
    let mut open_spoiler: Option<(usize, usize, usize)> = None;
    // Byte ranges of the job's text that are hidden spoilers.
    let mut hidden: Vec<std::ops::Range<usize>> = Vec::new();
    let mut job = LayoutJob::default();
    let mut spans = Vec::new();
    let mut images = Vec::new();
    let mut emojis = Vec::new();
    let mut chars = 0usize;
    let mut style = Style { bold, ..Style::default() };
    let mut buf = String::new();
    // Combining marks kept on the current letter.
    let mut marks = 0usize;

    let fmt = |st: Style| {
        let font = if st.bold { theme::strong_font(size) } else { theme::prop_font(size) };
        let mut f = TextFormat::simple(font, if st.strike { p.text_faint } else { color });
        f.italics = st.italic;
        if st.strike {
            f.strikethrough = Stroke::new(1.0_f32, p.text_faint);
        }
        if st.spoiler == Some(false) {
            f.background = p.surface.gamma_multiply(0.6);
        }
        f
    };
    // Appends text and returns its char range.
    let push = |job: &mut LayoutJob, chars: &mut usize, s: &str, f: TextFormat| {
        let n = s.chars().count();
        job.append(s, 0.0, f);
        let r = *chars..*chars + n;
        *chars += n;
        r
    };

    let bytes = text.as_bytes();
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let prev = text[..i].chars().next_back();
        let at_word_start = prev.is_none_or(|c| !c.is_alphanumeric());
        // Flushes plain text collected so far.
        macro_rules! flush {
            () => {
                if !buf.is_empty() {
                    push(&mut job, &mut chars, &buf, fmt(style));
                    buf.clear();
                }
            };
        }
        // ||spoiler|| bars (positions from `spoiler_ranges`, the tested rule).
        if let Some(k) = spoilers.iter().position(|(open, _)| *open == i) {
            flush!();
            let shown = revealed.contains(&k);
            style.spoiler = Some(!shown);
            open_spoiler = Some((k, chars, job.text.len()));
            i += 2;
            continue;
        }
        if let Some((k, start_char, start_byte)) = open_spoiler.filter(|(k, _, _)| spoilers[*k].1 == i) {
            flush!();
            if style.spoiler == Some(true) {
                spans.push((start_char..chars, Span::Spoiler(k)));
                hidden.push(start_byte..job.text.len());
            }
            style.spoiler = None;
            open_spoiler = None;
            i += 2;
            continue;
        }
        if let Some(r) = rest.strip_prefix('`') {
            if let Some(end) = r.find('`').filter(|e| *e > 0) {
                flush!();
                // Web: `bg-[#1e1f22] font-mono text-xs` (a span can't have
                // the border or the rounded corners).
                let mut f = TextFormat::simple(theme::mono_font((size - 2.0).max(10.0)), p.text);
                f.background = p.field;
                push(&mut job, &mut chars, &format!(" {} ", &r[..end]), f);
                i += end + 2;
                continue;
            }
        }
        if rest.starts_with("**") && (style.bold || rest[2..].contains("**")) {
            flush!();
            style.bold = !style.bold;
            i += 2;
            continue;
        }
        if rest.starts_with("~~") && (style.strike || rest[2..].contains("~~")) {
            flush!();
            style.strike = !style.strike;
            i += 2;
            continue;
        }
        let c = bytes[i];
        if (c == b'*' || c == b'_') && !rest.starts_with("**") {
            let next = rest[1..].chars().next();
            let marker = c as char;
            // An underscore right after a backslash doesn't open them (¯\_(ツ)_/¯ stays as typed).
            let escaped = c == b'_' && prev == Some('\\');
            let opens = !style.italic && !escaped && at_word_start && next.is_some_and(|n| !n.is_whitespace()) && rest[1..].contains(marker);
            let closes = style.italic && next.is_none_or(|n| !n.is_alphanumeric());
            if opens || closes {
                flush!();
                style.italic = !style.italic;
                i += 1;
                continue;
            }
        }
        if at_word_start && (rest.starts_with("https://") || rest.starts_with("http://") || rest.starts_with("www.")) {
            flush!();
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let url = rest[..end].trim_end_matches(['.', ',', ')', '!', '?', ';', ':']);
            let mut f = fmt(style);
            f.color = p.link;
            let r = push(&mut job, &mut chars, url, f);
            // `www.` opens as https (web `href`).
            let href = if url.starts_with("www.") { format!("https://{url}") } else { url.to_string() };
            if is_image_url(&href) && style.spoiler != Some(true) {
                // As written: the server's `images` are keyed by it.
                images.push(url.to_string());
            }
            spans.push((r, Span::Link(href)));
            i += url.len();
            continue;
        }
        // `#channel` (web: a `#35373c` pill in `#dbdee1`).
        if c == b'#' && at_word_start {
            let end = rest[1..].find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')).map_or(rest.len(), |n| n + 1);
            if end > 1 {
                flush!();
                let mut f = TextFormat::simple(theme::strong_font(size), crate::theme::pal().text_normal);
                f.background = p.input_bg;
                if p.light {
                    f.color = p.text;
                    f.background = p.surface;
                }
                push(&mut job, &mut chars, &rest[..end], f);
                i += end;
                continue;
            }
        }
        if c == b'@' && at_word_start {
            let end = mention_len(&rest[1..]).map(|n| n + 1).unwrap_or(1);
            if end > 1 {
                flush!();
                let name = &rest[1..end];
                let everyone = name == "everyone" || name == "here";
                let mut f = TextFormat::simple(theme::strong_font(size), color);
                if everyone {
                    f.color = p.yellow;
                    f.background = p.yellow.gamma_multiply(0.2);
                } else {
                    f.color = if p.light { p.accent } else { p.text_brand };
                    f.background = p.accent.gamma_multiply(0.25);
                }
                // Web `px-1.5`: room on both sides of the pill (`paint_backs` widens it there).
                let plain = fmt(style);
                let r = push(&mut job, &mut chars, &rest[..end], f);
                if let Some(s) = job.sections.last_mut() {
                    s.leading_space = PILL_PAD_X;
                }
                job.append("", PILL_PAD_X, plain);
                spans.push((r, Span::Mention(name.to_string())));
                i += end;
                continue;
            }
        }
        // An emoji: its first character transparent at the emoji's size
        // (the room for the image), the rest of the sequence (skin tone,
        // ZWJ parts, FE0F) transparent and tiny. Copying keeps the text.
        // A server's custom emoji (`<:name:id>`): the same, the token kept.
        let custom = crate::emoji::custom_at(rest).map(|(len, r)| (len, EmojiImage::Custom(r.id)));
        let found = custom.or_else(|| crate::emoji::match_at(rest).map(|(len, key)| (len, EmojiImage::Twemoji(key))));
        if let Some((len, image)) = found {
            flush!();
            let first = rest.chars().next().expect("non-empty").len_utf8();
            emojis.push((job.sections.len() as u32, image));
            push(&mut job, &mut chars, &rest[..first], TextFormat::simple(theme::prop_font(emoji_px), Color32::TRANSPARENT));
            // Always pushed (even empty): its leading space pads the emoji
            // to its image's width (see `layout_fitted`).
            push(&mut job, &mut chars, &rest[first..len], TextFormat::simple(FontId::proportional(1.0), Color32::TRANSPARENT));
            i += len;
            continue;
        }
        let ch = rest.chars().next().expect("non-empty");
        if !is_variation_selector(ch) && keep_char(ch, &mut marks, theme::draws_mark) {
            buf.push(ch);
        }
        i += ch.len_utf8();
    }
    if !buf.is_empty() {
        push(&mut job, &mut chars, &buf, fmt(style));
    }
    // A hidden spoiler is a solid bar: everything in it (mentions, links,
    // code, emoji) takes the bar's colour, and its emoji aren't painted.
    if !hidden.is_empty() {
        // Web: `bg-bg-rail`, darker than the chat.
        let bar = if p.light { p.surface } else { p.field };
        let inside = |r: &std::ops::Range<usize>| hidden.iter().any(|h| h.start <= r.start && r.end <= h.end);
        let mut dropped = Vec::new();
        for (n, section) in job.sections.iter_mut().enumerate() {
            if inside(&section.byte_range) {
                section.format.color = bar;
                section.format.background = bar;
                section.format.strikethrough = Stroke::NONE;
                dropped.push(n as u32);
            }
        }
        emojis.retain(|(n, _)| !dropped.contains(n));
    }
    Inline { job, spans, images, emojis, emoji_px }
}

/// Room each emoji takes in the line: its size plus 1 px each side.
const EMOJI_GAP: f32 = 2.0;

/// Lays out `job` so every emoji reserves exactly its image's width: the
/// first character's own glyph can be narrow (a keycap's digit, a custom
/// emoji's `<`) or wide, and the rest of the sequence (tiny, transparent)
/// still takes room (a custom emoji's `:name:id>` adds up). Lay out
/// once, then give the section after each emoji the leading space (or
/// overlap) that makes up the difference. Letter spacing wouldn't do: egui
/// adds it only between glyphs of one section.
/// Room on each side of a mention, inside its pill (web `px-1.5`).
const PILL_PAD_X: f32 = 6.0;

/// Web `leading-relaxed`: a message line is 1.625 × the text size tall.
const LEADING_TEXT: f32 = 1.625;
/// Web `leading-snug`, the headings'.
const LEADING_HEADING: f32 = 1.375;

/// A background behind some text (a mention's pill, `inline code`, a hidden
/// spoiler), taken out of the job by [`take_backs`].
struct Back {
    section: u32,
    color: Color32,
    /// Room the pill keeps on each side (a mention's); 0 hugs the letters.
    pad_x: f32,
}

/// Takes the backgrounds out of `job`: egui fills each line's whole height
/// from its top, which sits off the letters once lines are taller than the
/// font ([`set_leading`]). [`paint_backs`] draws them around the letters.
fn take_backs(job: &mut LayoutJob) -> Vec<Back> {
    job.sections
        .iter_mut()
        .enumerate()
        .filter(|(_, s)| s.format.background != Color32::TRANSPARENT)
        .map(|(n, s)| Back {
            section: n as u32,
            color: std::mem::replace(&mut s.format.background, Color32::TRANSPARENT),
            pad_x: s.leading_space,
        })
        .collect()
}

/// Rounded boxes behind the glyphs of [`take_backs`]'s sections, centred on
/// the letters: one box per run of the same colour on a row, `pad_x` wider
/// on each side, 2 px above and below a pill (web `py-0.5`), 1 px otherwise.
fn paint_backs(painter: &egui::Painter, origin: egui::Pos2, galley: &egui::Galley, backs: &[Back]) {
    if backs.is_empty() {
        return;
    }
    let paint = |run: Option<(Color32, egui::Rect, f32)>, right_pad: f32| {
        if let Some((color, r, left_pad)) = run {
            let r = egui::Rect::from_min_max(egui::pos2(r.left() - left_pad, r.top()), egui::pos2(r.right() + right_pad, r.bottom()));
            painter.rect_filled(r.translate(origin.to_vec2()), crate::theme::cr(4), color);
        }
    };
    for row in &galley.rows {
        let mut run: Option<(Color32, egui::Rect, f32)> = None;
        let mut last_pad = 0.0;
        for g in &row.glyphs {
            let Some(back) = backs.iter().find(|b| b.section == g.section_index) else {
                paint(run.take(), last_pad);
                continue;
            };
            let pad_y = if back.pad_x > 0.0 { 2.0 } else { 1.0 };
            let top = g.pos.y - g.font_ascent - pad_y;
            let r = egui::Rect::from_min_max(egui::pos2(g.pos.x, top), egui::pos2(g.pos.x + g.advance_width, top + g.font_height + 2.0 * pad_y));
            match &mut run {
                Some((color, rr, _)) if *color == back.color => *rr = rr.union(r),
                _ => {
                    paint(run.take(), last_pad);
                    run = Some((back.color, r, back.pad_x));
                }
            }
            last_pad = back.pad_x;
        }
        paint(run.take(), last_pad);
    }
}

/// Makes `job`'s lines `size × leading` tall (web `leading-*`). egui puts the
/// extra room under each line's letters: the text is painted half of it
/// lower, so it sits in the middle of its line. Returns that offset.
fn set_leading(ui: &Ui, job: &mut LayoutJob, size: f32, leading: f32) -> f32 {
    let natural = ui.fonts(|f| f.row_height(&theme::prop_font(size)));
    let extra = (size * leading - natural).max(0.0);
    if extra <= 0.0 {
        return 0.0;
    }
    // The same extra on every section keeps mixed sizes (an emoji, the faint
    // "(edited)") where they were against each other.
    for s in &mut job.sections {
        let h = ui.fonts(|f| f.row_height(&s.format.font_id));
        s.format.line_height = Some(h + extra);
    }
    (extra / 2.0).round()
}

pub fn layout_fitted(ui: &Ui, job: LayoutJob, emojis: &[(u32, EmojiImage)], px: f32) -> std::sync::Arc<egui::Galley> {
    layout_fitted_in(ui.ctx(), job, emojis, px)
}

/// [`layout_fitted`] where there is no `Ui` yet (a tip is measured before it is shown).
pub fn layout_fitted_in(ui: &egui::Context, mut job: LayoutJob, emojis: &[(u32, EmojiImage)], px: f32) -> std::sync::Arc<egui::Galley> {
    if emojis.is_empty() {
        return ui.fonts(|f| f.layout_job(job));
    }
    // Measure bare (a job laid out before carries the padding).
    for (sec, _) in emojis {
        if let Some(tail) = job.sections.get_mut(*sec as usize + 1) {
            tail.leading_space = 0.0;
        }
    }
    let galley = ui.fonts(|f| f.layout_job(job.clone()));
    let glyphs = || galley.rows.iter().flat_map(|r| &r.glyphs);
    let mut changed = false;
    for (sec, _) in emojis {
        let tail_sec = sec + 1;
        let Some(first) = glyphs().find(|g| g.section_index == *sec) else { continue };
        // Where the sequence really ends: glyphs snap to whole pixels, so
        // a long tail takes about a pixel per character.
        let end = glyphs()
            .filter(|g| g.section_index == tail_sec)
            .map(|g| g.pos.x + g.advance_width)
            .fold(first.pos.x + first.advance_width, f32::max);
        let pad = px + EMOJI_GAP - (end - first.pos.x);
        if let Some(section) = job.sections.get_mut(tail_sec as usize) {
            if pad.abs() > 0.25 {
                section.leading_space = pad;
                changed = true;
            }
        }
    }
    if changed { ui.fonts(|f| f.layout_job(job)) } else { galley }
}

/// Paints the emoji images of a laid-out [`Inline`] over their glyphs
/// (laid out with [`layout_fitted`]).
pub fn paint_emojis(ui: &Ui, origin: egui::Pos2, galley: &egui::Galley, emojis: &[(u32, EmojiImage)], px: f32) {
    if emojis.is_empty() {
        return;
    }
    for row in &galley.rows {
        // Centred on the row, not on the placeholder glyph: its box comes
        // from whichever font had the character (an emoji or CJK fallback
        // with other metrics), and could put the picture over the line
        // above. Never above the row's top either.
        let row_rect = row.rect.translate(origin.to_vec2());
        let y = (row_rect.center().y - px / 2.0).max(row_rect.top());
        for g in &row.glyphs {
            let Some((_, image)) = emojis.iter().find(|(s, _)| *s == g.section_index) else { continue };
            let r = g.logical_rect().translate(origin.to_vec2());
            let square = egui::Rect::from_min_size(egui::pos2(r.left() + EMOJI_GAP / 2.0, y), egui::Vec2::splat(px));
            if !ui.is_rect_visible(square) {
                continue;
            }
            match image {
                EmojiImage::Twemoji(key) => {
                    if let Some(src) = crate::emoji::image(key) {
                        egui::Image::new(src).paint_at(ui, square);
                    }
                }
                EmojiImage::Custom(id) => {
                    egui::Image::new(crate::emoji::custom_url(id)).show_loading_spinner(false).paint_at(ui, square);
                }
            }
        }
    }
}

/// A paragraph wrapped to the space left, selectable, with its emoji (for
/// short texts outside the chat: welcome cards, bios, moderation).
pub fn paint_inline(ui: &mut Ui, para: Inline) -> egui::Response {
    let Inline { mut job, emojis, emoji_px, .. } = para;
    job.wrap.max_width = ui.available_width();
    let backs = take_backs(&mut job);
    let galley = layout_fitted(ui, job, &emojis, emoji_px);
    let mut sense = Sense::click_and_drag();
    sense -= Sense::FOCUSABLE;
    let (rect, resp) = ui.allocate_exact_size(galley.size(), sense);
    paint_backs(ui.painter(), rect.min, &galley, &backs);
    egui::text_selection::LabelSelectionState::label_text_selection(ui, &resp, rect.min, galley.clone(), theme::text(), Stroke::NONE);
    paint_emojis(ui, rect.min, &galley, &emojis, emoji_px);
    resp
}

/// U+FE0E/U+FE0F pick the text/emoji presentation of the glyph before
/// them. egui's fonts have no glyph for them (they'd show as a box), and
/// its emoji are monochrome anyway.
fn is_variation_selector(c: char) -> bool {
    matches!(c, '\u{fe0e}' | '\u{fe0f}')
}

/// Combining marks drawn on one letter. The web stacks "Zalgo" text's
/// dozens of marks; egui has no text shaping and draws them all at the same
/// spot, so past a couple it is only a smudge.
const MAX_MARKS: usize = 2;

/// Whether to draw `c`, with `marks` combining marks already kept on the
/// current letter (updated): marks the fonts can't draw (`drawable`) and
/// those past [`MAX_MARKS`] are dropped.
fn keep_char(c: char, marks: &mut usize, drawable: impl Fn(char) -> bool) -> bool {
    if !theme::is_combining_mark(c) {
        *marks = 0;
        return true;
    }
    if *marks >= MAX_MARKS || !drawable(c) {
        return false;
    }
    *marks += 1;
    true
}

/// A name drawn as a plain label, its combining marks thinned (Zalgo
/// nicknames): those no font draws are blank anyway (`theme::install_fonts`),
/// but egui piles the drawable ones up on the letter.
pub fn shown_name(name: &str) -> std::borrow::Cow<'_, str> {
    tame_marks(name, theme::draws_mark)
}

/// `text` with combining marks thinned as in [`keep_char`], for display.
fn tame_marks(text: &str, drawable: impl Fn(char) -> bool) -> std::borrow::Cow<'_, str> {
    if !text.chars().any(theme::is_combining_mark) {
        return text.into();
    }
    let mut marks = 0;
    text.chars().filter(|&c| keep_char(c, &mut marks, &drawable)).collect::<String>().into()
}

thread_local! {
    /// Names that can be mentioned in the conversation on screen, longest
    /// first (see [`set_mention_names`]).
    static MENTION_NAMES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Names (display names, usernames) of who can be mentioned where messages are
/// being drawn, so `@Paulo Gabriel` highlights whole instead of stopping at
/// the space. Set once per frame by the chat view (UI thread only).
pub fn set_mention_names(names: impl IntoIterator<Item = String>) {
    MENTION_NAMES.with(|m| {
        let mut curr = m.borrow_mut();
        let mut v: Vec<String> = names.into_iter().filter(|n| !n.trim().is_empty()).collect();
        v.sort_by_key(|n| std::cmp::Reverse(n.chars().count()));
        v.dedup();
        if *curr != v {
            *curr = v;
        }
    });
}

/// Bytes of `after` (the text right after an `@`) that `name` matches,
/// ignoring case, when it ends on a word boundary.

/// One word, the shape of a username (`ana.b`, `joao_2`).
fn word_len(after: &str) -> usize {
    after.find(|ch: char| !(ch.is_alphanumeric() || ch == '_' || ch == '.' || ch == '-')).unwrap_or(after.len())
}

/// Length of the mention right after an `@`: the longest known name that fits,
/// else a single word. `None` when nothing follows.
fn mention_len(after: &str) -> Option<usize> {
    let known = MENTION_NAMES.with(|m| m.borrow().iter().find_map(|n| match_name(after, n)));
    known.or_else(|| Some(word_len(after)).filter(|n| *n > 0))
}

pub use dissonance_core::mentions::mentions_me;
use dissonance_core::mentions::match_name;

fn clicked_mention_id() -> egui::Id {
    egui::Id::new("markdown_clicked_mention")
}

/// The name (without its `@`) of the mention clicked in a message this frame, once.
pub fn take_clicked_mention(ctx: &egui::Context) -> Option<String> {
    ctx.data_mut(|d| {
        let name = d.get_temp::<String>(clicked_mention_id());
        d.remove::<String>(clicked_mention_id());
        name
    })
}

/// What a drawn message body reports back to the chat.
pub struct Shown {
    /// The text's response (the union of its paragraphs), so the caller can
    /// put its context menu on the text too: the selectable text sits above
    /// the row and takes its right-clicks.
    pub text: Option<egui::Response>,
    /// An inline image (a linked GIF or picture) was clicked: the caller
    /// opens it in the image viewer, like an attachment.
    pub open_image: Option<String>,
}

/// Renders a message body. `suffix` (e.g. "(edited)") is appended to the
/// last paragraph in faint text.
pub fn show(ui: &mut Ui, text: &str, suffix: Option<&str>, images: Images) -> Shown {
    // A message that is nothing but a GIF link shows the GIF alone, without
    // the link (web `hideGifLink`); one with no address to load it from is a link.
    if let Some(url) = gif_only(text).and_then(|_| images.source(text.trim())) {
        ui.add_space(2.0);
        let playable = crate::image_loader::playable(&url);
        let img = egui::Image::new(playable.as_ref())
            .fit_to_original_size(1.0)
            .max_size(egui::vec2(384.0_f32.min(ui.available_width()), 320.0))
            .corner_radius(crate::theme::cr(8))
            .sense(Sense::click());
        let room = super::media_room(ui);
        let resp = super::image_or_skeleton(ui, img, room, 8).on_hover_cursor(egui::CursorIcon::PointingHand);
        let open_image = resp.clicked().then(|| url.clone());
        if let Some(sfx) = suffix {
            ui.label(RichText::new(sfx).size(11.0).color(theme::text_faint()));
        }
        return Shown { text: Some(resp), open_image };
    }
    let p = theme::pal();
    let all = blocks(text);
    let last = all.len().saturating_sub(1);
    // Only emoji (up to 27, like Discord): big.
    let jumbo = crate::emoji::only_emoji(text).is_some_and(|n| n <= 27);
    // Revealed spoilers are remembered per paragraph of this message.
    let base = ui.id().with(("message_body", egui::Id::new(text)));
    let mut out: Option<egui::Response> = None;
    let mut open_image = None;
    let mut add = |r: egui::Response, clicked: Option<String>, out: &mut Option<egui::Response>| {
        open_image = open_image.take().or(clicked);
        *out = Some(match out.take() {
            Some(o) => o | r,
            None => r,
        });
    };
    let with_suffix = |para: &mut Inline, is_last: bool| {
        if let (true, Some(sfx)) = (is_last, suffix) {
            para.job.append(&format!(" {sfx}"), 0.0, TextFormat::simple(FontId::proportional(11.0), theme::text_faint()));
        }
    };
    for (i, block) in all.into_iter().enumerate() {
        let is_last = i == last;
        match block {
            Block::Text(t) => {
                let id = base.with((i, 0usize));
                let mut para = if jumbo { inline_with(&t, 14.0, theme::text(), 48.0) } else { inline_full(&t, 14.0, theme::text(), EMOJI_PX, false, &revealed(ui, id)) };
                with_suffix(&mut para, is_last);
                let (r, clicked) = paragraph(ui, para, id, 14.0, LEADING_TEXT, images);
                add(r, clicked, &mut out);
            }
            Block::Heading { level, text: title } => {
                // Web: text-2xl / text-xl / text-base, extra bold.
                let size = match level {
                    1 => 24.0,
                    2 => 20.0,
                    _ => 16.0,
                };
                let id = base.with((i, 0usize));
                let mut para = inline_full(&title, size, theme::text(), (size * 1.35_f32).round(), true, &revealed(ui, id));
                with_suffix(&mut para, is_last);
                ui.add_space(4.0);
                let (r, clicked) = paragraph(ui, para, id, size, LEADING_HEADING, images);
                ui.add_space(2.0);
                add(r, clicked, &mut out);
            }
            Block::Quote(body) => {
                // A 4 px bar on the left, the text 10 px after it.
                let id = base.with((i, 0usize));
                let mut para = inline_full(&body, 14.0, theme::text(), EMOJI_PX, false, &revealed(ui, id));
                with_suffix(&mut para, is_last);
                ui.add_space(2.0);
                let inner = ui.horizontal_top(|ui| {
                    ui.add_space(14.0);
                    paragraph(ui, para, id, 14.0, LEADING_TEXT, images)
                });
                let r = inner.inner.0.rect;
                let bar = egui::Rect::from_min_max(egui::pos2(r.left() - 14.0, r.top()), egui::pos2(r.left() - 10.0, r.bottom()));
                ui.painter().rect_filled(bar, crate::theme::cr(2), p.border);
                ui.add_space(2.0);
                add(inner.inner.0, inner.inner.1, &mut out);
            }
            Block::List { ordered, start, items } => {
                let n = items.len();
                for (j, item) in items.into_iter().enumerate() {
                    let id = base.with((i, j));
                    let mut para = inline_full(&item, 14.0, theme::text(), EMOJI_PX, false, &revealed(ui, id));
                    with_suffix(&mut para, is_last && j + 1 == n);
                    let marker = if ordered { format!("{}.", start as usize + j) } else { "•".to_string() };
                    let inner = ui.horizontal_top(|ui| {
                        // Web: pl-6 with the marker in the gutter.
                        // In the middle of the item's first line.
                        let (m, _) = ui.allocate_exact_size(egui::vec2(24.0, 14.0 * LEADING_TEXT), Sense::hover());
                        ui.painter().text(egui::pos2(m.right() - 6.0, m.center().y), egui::Align2::RIGHT_CENTER, marker, theme::prop_font(14.0), theme::text());
                        paragraph(ui, para, id, 14.0, LEADING_TEXT, images)
                    });
                    add(inner.inner.0, inner.inner.1, &mut out);
                }
            }
            Block::Code { lang, body } => {
                code_block(ui, &lang, body.trim_end_matches('\n'));
                if let (true, Some(sfx)) = (is_last, suffix) {
                    ui.label(RichText::new(sfx).size(11.0).color(theme::text_faint()));
                }
            }
        }
    }
    Shown { text: out, open_image }
}

/// The GIF's address when the whole message is one GIF link (web: a single
/// link that ends in `.gif` or is a giphy.com/media one); `www.` opens as https.
pub fn gif_only(text: &str) -> Option<String> {
    let t = text.trim();
    if !(t.starts_with("https://") || t.starts_with("http://") || t.starts_with("www.")) || t.contains(char::is_whitespace) {
        return None;
    }
    let path = t.split(['?', '#']).next().unwrap_or(t).to_ascii_lowercase();
    (path.ends_with(".gif") || t.contains("giphy.com/media")).then(|| if t.starts_with("www.") { format!("https://{t}") } else { t.to_string() })
}

/// Emoji size in message text (`inline`'s 1.35 × 14 px).
const EMOJI_PX: f32 = 19.0;

/// The spoilers already revealed in the paragraph `id`.
fn revealed(ui: &Ui, id: egui::Id) -> Vec<usize> {
    ui.data(|d| d.get_temp::<Vec<usize>>(id)).unwrap_or_default()
}

/// Draws a paragraph as selectable text (drag to select, Ctrl+C copies,
/// across messages too), like the web's `select-text` on messages. Also
/// returns the URL of an inline image that was clicked.
fn paragraph(ui: &mut Ui, para: Inline, id: egui::Id, size: f32, leading: f32, sources: Images) -> (egui::Response, Option<String>) {
    let Inline { mut job, spans, images, emojis, emoji_px } = para;
    job.wrap.max_width = ui.available_width();
    let backs = take_backs(&mut job);
    let lift = set_leading(ui, &mut job, size, leading);
    let galley = layout_fitted(ui, job, &emojis, emoji_px);
    // Click for links, drag for selecting; TAB doesn't stop on text.
    let mut sense = Sense::click_and_drag();
    sense -= Sense::FOCUSABLE;
    let (rect, resp) = ui.allocate_exact_size(galley.size(), sense);
    // Where the letters are painted: in the middle of their lines.
    let text_at = rect.min + egui::vec2(0.0, lift);
    // Which span is under the pointer?
    // A hidden spoiler wins over a link inside it.
    let hovered_span = resp.hover_pos().and_then(|pos| {
        let idx = galley.cursor_from_pos(pos - text_at).ccursor.index;
        let under = spans.iter().filter(|(r, _)| r.contains(&idx));
        let mut under: Vec<_> = under.map(|(_, s)| s.clone()).collect();
        under.sort_by_key(|s| !matches!(s, Span::Spoiler(_)));
        under.into_iter().next()
    });
    paint_backs(ui.painter(), text_at, &galley, &backs);
    // Paints the galley, with the selection highlighted.
    egui::text_selection::LabelSelectionState::label_text_selection(
        ui,
        &resp,
        text_at,
        galley.clone(),
        theme::text(),
        Stroke::NONE,
    );
    // Emoji are centred on each line's whole height, so not lifted.
    paint_emojis(ui, rect.min, &galley, &emojis, emoji_px);
    if let Some(Span::Spoiler(k)) = &hovered_span {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let resp = resp.clone().tip(crate::i18n::t("chat.spoiler"));
        if resp.clicked() {
            let k = *k;
            ui.data_mut(|d| d.get_temp_mut_or_default::<Vec<usize>>(id).push(k));
        }
    } else if let Some(Span::Link(url)) = &hovered_span {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let resp = resp.clone().tip(url);
        if resp.clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
    } else if let Some(Span::Mention(name)) = &hovered_span {
        // A person's mention opens their profile (the chat finds who it is: `take_clicked_mention`).
        if name != "everyone" && name != "here" {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(clicked_mention_id(), name.clone()));
            }
        }
    }
    let mut clicked = None;
    for url in images.iter().filter_map(|written| sources.source(written)) {
        ui.add_space(4.0);
        let playable = crate::image_loader::playable(&url);
        let img = egui::Image::new(playable.as_ref())
            // Original size, capped: a bare max_size fits the space left in
            // the scroll view and shrinks images near the bottom.
            .fit_to_original_size(1.0)
            .max_size(egui::vec2(384.0_f32.min(ui.available_width()), 320.0))
            .corner_radius(crate::theme::cr(8))
            .sense(Sense::click());
        let room = super::media_room(ui);
        if super::image_or_skeleton(ui, img, room, 8).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            clicked = Some(url);
        }
    }
    (resp, clicked)
}

fn code_block(ui: &mut Ui, lang: &str, body: &str) {
    let p = theme::pal();
    ui.add_space(4.0);
    Frame::NONE
        .fill(p.rail_bg)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(crate::theme::cr(6))
        .show(ui, |ui| {
            ui.set_max_width(672.0_f32.min(ui.available_width()));
            Frame::NONE.fill(p.rail_bg.gamma_multiply(0.7)).inner_margin(Margin::symmetric(12, 4)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let label = if lang.is_empty() { "CODE".to_string() } else { lang.to_uppercase() };
                    ui.label(RichText::new(label).size(11.0).color(p.text_faint));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Web: "Copy", then a green check and "Copied!" for 2 s.
                        let id = egui::Id::new(("code_copied", body));
                        let copied = ui.ctx().data(|d| d.get_temp::<f64>(id)).is_some_and(|at| ui.input(|i| i.time) - at < 2.0);
                        let (glyph, label, color) = if copied {
                            (icons::CHECK, crate::i18n::t("invite.copiedShort"), p.green)
                        } else {
                            (icons::COPY, crate::i18n::t("common.copy"), p.text_faint)
                        };
                        let mut job = egui::text::LayoutJob::default();
                        job.append(glyph, 0.0, TextFormat::simple(FontId::proportional(12.0), color));
                        job.append(label, 4.0, TextFormat::simple(FontId::proportional(11.0), p.text_faint));
                        let copy = ui.add(egui::Label::new(job).sense(Sense::click()));
                        if copy.on_hover_cursor(egui::CursorIcon::PointingHand).tip(crate::i18n::t("msg.copyCode")).clicked() {
                            ui.ctx().copy_text(body.to_string());
                            let now = ui.input(|i| i.time);
                            ui.ctx().data_mut(|d| d.insert_temp(id, now));
                        }
                        if copied {
                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
                        }
                    });
                });
            });
            Frame::NONE.inner_margin(Margin { left: 12, right: 12, top: 8, bottom: 10 }).show(ui, |ui| {
                // Keywords, strings, comments and numbers coloured (views/highlight.rs,
                // the web's lib/highlight.ts); comments in italics, like the web.
                let mut job = LayoutJob::default();
                for (kind, text) in super::highlight::highlight(body, lang) {
                    let mut f = TextFormat::simple(theme::mono_font(12.0), kind.color(p.light).unwrap_or(p.text));
                    f.italics = kind == super::highlight::Kind::Comment;
                    job.append(&text, 0.0, f);
                }
                ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Wrap));
            });
        });
    ui.add_space(4.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(i: &Inline) -> String {
        i.job.text.clone()
    }

    #[test]
    fn zalgo_marks_are_thinned() {
        // U+0360 stands for a mark the fonts lack.
        let drawable = |c: char| c != '\u{360}';
        let zalgo = "S\u{301}\u{302}\u{303}\u{304}e\u{360}\u{301}u \u{93f}";
        assert_eq!(tame_marks(zalgo, drawable), "S\u{301}\u{302}e\u{301}u \u{93f}", "Devanagari signs kept");
        assert!(matches!(tame_marks("plain é", drawable), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn emoji_ranges_in_chars() {
        // "a " = 2 chars, the token 42 chars, " " then 👍🏽 (2 chars).
        let text = "a <:ok:ca71b1e1-768e-4e5a-8a66-8dde81289e38> 👍🏽 x 😀";
        let r = emoji_char_ranges(text);
        assert_eq!(r, vec![2..44, 45..47], "single-char emoji need no guarding");
        let (job, emojis) = plain_job(text, FontId::proportional(15.0), Color32::WHITE, 20.0);
        assert_eq!(job.text, text, "a text field's job keeps every character");
        assert_eq!(emojis.len(), 3);
    }

    #[test]
    fn fences_split_into_blocks() {
        let b = blocks("hi\n```rust\nfn x() {}\n```\nbye");
        assert_eq!(
            b,
            vec![
                Block::Text("hi".into()),
                Block::Code { lang: "rust".into(), body: "fn x() {}\n".into() },
                Block::Text("bye".into()),
            ]
        );
        assert_eq!(blocks("```open"), vec![Block::Text("```open".into())]);
    }

    #[test]
    fn markers_are_removed_only_when_closed() {
        let i = inline("a **b** c *d* ~~e~~", 14.0, Color32::WHITE);
        assert_eq!(plain(&i), "a b c d e");
        let i = inline("2 * 3 = 6 and snake_case_name", 14.0, Color32::WHITE);
        assert_eq!(plain(&i), "2 * 3 = 6 and snake_case_name");
        let i = inline("**unclosed", 14.0, Color32::WHITE);
        assert_eq!(plain(&i), "**unclosed");
    }

    #[test]
    fn an_underscore_after_a_backslash_is_text() {
        // /shrug: the arms stay, nothing turns italic.
        let i = inline("ok ¯\\_(ツ)_/¯", 14.0, Color32::WHITE);
        assert_eq!(plain(&i), "ok ¯\\_(ツ)_/¯");
        assert!(i.job.sections.iter().all(|s| !s.format.italics));
        let i = inline("_acena_", 14.0, Color32::WHITE);
        assert_eq!(plain(&i), "acena");
    }

    #[test]
    fn links_and_mentions_become_spans() {
        let i = inline("see https://x.y/a.png, @ana!", 14.0, Color32::WHITE);
        assert_eq!(i.images, vec!["https://x.y/a.png".to_string()]);
        // Only through the server, or a GIF provider's directly; nothing else is fetched.
        let links = std::collections::HashMap::from([("https://x.y/a.png".to_string(), "/api/link-previews/image?u=a&s=b".to_string())]);
        let images = Images { links: Some(&links), base: Some("https://chat.example") };
        assert_eq!(images.source("https://x.y/a.png").as_deref(), Some("https://chat.example/api/link-previews/image?u=a&s=b"));
        assert_eq!(images.source("https://tracker.example/p.png"), None);
        // A GIF through the server still plays.
        let gif = std::collections::HashMap::from([("https://x.y/a.GIF".to_string(), "/api/link-previews/image?u=g&s=h".to_string())]);
        let gifs = Images { links: Some(&gif), base: Some("https://chat.example") };
        assert_eq!(gifs.source("https://x.y/a.GIF").as_deref(), Some("https://chat.example/api/link-previews/image?u=g&s=h#.gif"));
        assert_eq!(Images::default().source("https://x.y/a.png"), None);
        assert_eq!(Images::default().source("https://media2.giphy.com/media/x/giphy.gif").as_deref(), Some("https://media2.giphy.com/media/x/giphy.gif"));
        assert_eq!(Images::default().source("https://static.klipy.com/ii/x.gif").as_deref(), Some("https://static.klipy.com/ii/x.gif"));
        assert_eq!(Images::default().source("https://notgiphy.com.evil/x.gif"), None);
        assert!(i.spans.iter().any(|(_, s)| *s == Span::Link("https://x.y/a.png".into())));
        assert!(i.spans.iter().any(|(_, s)| *s == Span::Mention("ana".into())));
        // Char ranges point at the visible text.
        let (r, _) = &i.spans[0];
        let shown: String = plain(&i).chars().skip(r.start).take(r.len()).collect();
        assert_eq!(shown, "https://x.y/a.png");
    }

    #[test]
    fn gif_links_are_fetched_directly_only_from_the_host_the_loader_connects_to() {
        // The picture loader (ureq, `url::Url`) connects to evil.example for both.
        for u in ["https://media.giphy.com:x@evil.example/a.gif", r"https://evil.example\.giphy.com/a.gif"] {
            let i = inline(&format!("olha {u}"), 14.0, Color32::WHITE);
            assert_eq!(i.images, vec![u.to_string()], "the link is shown as an image");
            assert_eq!(Images::default().source(u), None, "{u}");
        }
        // A user name or password is never sent to a GIF provider either.
        assert_eq!(Images::default().source("https://a:b@media.giphy.com/a.gif"), None);
        assert!(Images::default().source("https://MEDIA.giphy.com/a.gif").is_some());
    }

    #[test]
    fn www_links_open_as_https() {
        let i = inline("veja www.exemplo.com.br, ok", 14.0, Color32::WHITE);
        assert_eq!(plain(&i), "veja www.exemplo.com.br, ok");
        assert!(i.spans.iter().any(|(_, s)| *s == Span::Link("https://www.exemplo.com.br".into())));
    }

    #[test]
    fn channel_names_keep_their_text() {
        let i = inline("olha o #geral e o #dev-talk", 14.0, Color32::WHITE);
        assert_eq!(plain(&i), "olha o #geral e o #dev-talk");
        // Their own sections (the pill), not part of the plain run.
        assert!(i.job.sections.iter().any(|s| &i.job.text[s.byte_range.clone()] == "#dev-talk"));
        // A lone "#" stays text.
        assert_eq!(plain(&inline("nota # 1", 14.0, Color32::WHITE)), "nota # 1");
    }

    #[test]
    fn mentions_take_the_longest_known_name() {
        let mention = |text: &str| {
            inline(text, 14.0, Color32::WHITE).spans.into_iter().find_map(|(_, s)| match s {
                Span::Mention(n) => Some(n),
                _ => None,
            })
        };
        set_mention_names(["Paulo".to_string(), "Paulo Gabriel Oliveira".to_string(), "ana".to_string()]);
        assert_eq!(mention("oi @Paulo Gabriel Oliveira!").as_deref(), Some("Paulo Gabriel Oliveira"));
        assert_eq!(mention("oi @paulo, beleza").as_deref(), Some("paulo"));
        // A known name inside a longer word is not a match: falls back to the word.
        assert_eq!(mention("oi @anabela").as_deref(), Some("anabela"));
        // Unknown names (e.g. DMs, nobody set) still take one word.
        set_mention_names([]);
        assert_eq!(mention("oi @antonio wagner").as_deref(), Some("antonio"));
    }

    #[test]
    fn variation_selectors_are_not_drawn() {
        // In an emoji the whole sequence stays (drawn transparent under the
        // Twemoji image), so copying gives the exact emoji back.
        let para = inline("a \u{2764}\u{fe0f} b", 14.0, Color32::WHITE);
        assert_eq!(plain(&para), "a \u{2764}\u{fe0f} b");
        assert_eq!(para.emojis.len(), 1);
        // A stray selector outside any emoji is still dropped.
        assert_eq!(plain(&inline("a\u{fe0f} b", 14.0, Color32::WHITE)), "a b");
    }

    #[test]
    fn mention_detection() {
        assert!(mentions_me("hey @Ana!", &["ana"]));
        assert!(mentions_me("@everyone look", &[]));
        assert!(!mentions_me("email a@b.c", &["b"]));
        // Names with spaces, and not inside a longer word.
        assert!(mentions_me("oi @Paulo Gabriel, tudo bem?", &["Paulo Gabriel"]));
        assert!(mentions_me("@paulo gabriel", &["Paulo Gabriel"]));
        assert!(!mentions_me("oi @anabela", &["ana"]));
        assert!(!mentions_me("@everyoneelse", &[]));
    }

    /// The cases the web runs too (design/markdown/cases.json).
    #[test]
    fn shared_cases() {
        let cases: serde_json::Value = serde_json::from_str(include_str!("../../../../../design/markdown/cases.json")).expect("cases.json");
        let as_json = |b: &Block| match b {
            Block::Text(t) => serde_json::json!({ "text": t }),
            Block::Heading { level, text } => serde_json::json!({ "heading": level, "text": text }),
            Block::Quote(t) => serde_json::json!({ "quote": t }),
            Block::List { ordered: false, items, .. } => serde_json::json!({ "list": "bullet", "items": items }),
            Block::List { ordered: true, start, items } => serde_json::json!({ "list": "ordered", "start": start, "items": items }),
            Block::Code { lang, body } => serde_json::json!({ "code": lang, "text": body }),
        };
        for c in cases["blocks"].as_array().expect("blocks") {
            let got: Vec<_> = blocks(c["input"].as_str().unwrap()).iter().map(as_json).collect();
            assert_eq!(serde_json::Value::Array(got), c["blocks"], "blocks: {}", c["name"]);
        }
        for c in cases["spoilers"].as_array().expect("spoilers") {
            let got: Vec<_> = spoiler_parts(c["input"].as_str().unwrap())
                .into_iter()
                .map(|p| match p {
                    Part::Plain(t) => serde_json::json!(t),
                    Part::Spoiler(t) => serde_json::json!({ "spoiler": t }),
                })
                .collect();
            assert_eq!(serde_json::Value::Array(got), c["parts"], "spoilers: {}", c["name"]);
        }
        for c in cases["previews"].as_array().expect("previews") {
            assert_eq!(hide_spoilers(c["input"].as_str().unwrap()), c["preview"].as_str().unwrap(), "previews: {}", c["name"]);
        }
    }

    #[test]
    fn a_lone_gif_link_is_shown_as_the_gif() {
        assert_eq!(gif_only(" https://static.klipy.com/ii/x/po5D.gif "), Some("https://static.klipy.com/ii/x/po5D.gif".into()));
        assert_eq!(gif_only("https://media.giphy.com/media/abc/giphy.webp"), Some("https://media.giphy.com/media/abc/giphy.webp".into()));
        assert_eq!(gif_only("www.x.com/a.GIF?w=1"), Some("https://www.x.com/a.GIF?w=1".into()));
        // A caption, a picture or a page keep the link.
        assert_eq!(gif_only("olha https://x.com/a.gif"), None);
        assert_eq!(gif_only("https://x.com/a.png"), None);
        assert_eq!(gif_only("https://x.com/page"), None);
    }
}