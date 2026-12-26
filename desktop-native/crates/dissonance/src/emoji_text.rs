//! Emoji as pictures in every text the app draws.
//!
//! egui draws text with fonts, and a font only has emoji as plain symbols of
//! one color. The messages lay their emoji out as pictures themselves
//! (`views::markdown`); everything else (a name in a list, a header, a
//! button, a toast, a field being typed in) is ordinary text, and showed the
//! symbol. Rather than teach every one of those places, this goes over what
//! was painted at the end of the frame: where a text has an emoji, its glyphs
//! are made invisible and the picture (Twemoji) is put over them, in the same
//! place in the painting order.
//!
//! The text itself is not laid out again, so the picture takes the room the
//! symbol had. What `views::markdown` already drew as a picture is left alone
//! (its glyphs are transparent).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use egui::epaint::{TextShape, Vertex};
use egui::{Color32, Context, Galley, LayerId, Pos2, Rect, Shape, TextureId, Vec2};

/// One emoji in a galley: which glyphs of which row it is, and where its picture goes
/// (relative to the galley).
struct Hit {
    key: &'static str,
    row: usize,
    glyphs: std::ops::Range<usize>,
    rect: Rect,
}

/// Emoji that show as pictures by themselves; the others of the lower planes (©, ↔, ▶, ❤…)
/// are text unless a variation selector asks for the picture (Unicode's Emoji_Presentation).
fn picture_by_default(c: char) -> bool {
    let c = c as u32;
    c >= 0x1F000
        || matches!(
            c,
            0x231A..=0x231B
                | 0x23E9..=0x23EC
                | 0x23F0
                | 0x23F3
                | 0x25FD..=0x25FE
                | 0x2614..=0x2615
                | 0x2648..=0x2653
                | 0x267F
                | 0x2693
                | 0x26A1
                | 0x26AA..=0x26AB
                | 0x26BD..=0x26BE
                | 0x26C4..=0x26C5
                | 0x26CE
                | 0x26D4
                | 0x26EA
                | 0x26F2..=0x26F3
                | 0x26F5
                | 0x26FA
                | 0x26FD
                | 0x2705
                | 0x270A..=0x270B
                | 0x2728
                | 0x274C
                | 0x274E
                | 0x2753..=0x2755
                | 0x2757
                | 0x2795..=0x2797
                | 0x27B0
                | 0x27BF
                | 0x2B1B..=0x2B1C
                | 0x2B50
                | 0x2B55
        )
}

/// Whether `text` can have an emoji at all: most texts stop here.
fn may_have_emoji(text: &str) -> bool {
    text.chars().any(|c| c as u32 >= 0x2000 || c == '\u{a9}' || c == '\u{ae}')
}

/// The emoji of a laid-out text.
fn hits(galley: &Galley) -> Vec<Hit> {
    let mut out = Vec::new();
    if !may_have_emoji(galley.text()) {
        return out;
    }
    for (r, row) in galley.rows.iter().enumerate() {
        // What the row really shows (a cut text ends in "…", not in what was cut).
        let text: String = row.glyphs.iter().map(|g| g.chr).collect();
        let starts: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
        let mut i = 0;
        while i < starts.len() {
            let rest = &text[starts[i]..];
            let Some((len, key)) = crate::emoji::match_at(rest) else {
                i += 1;
                continue;
            };
            let matched = &rest[..len];
            let n = matched.chars().count();
            let first = &row.glyphs[i];
            let wanted = matched.chars().next().is_some_and(picture_by_default) || matched.contains(['\u{fe0f}', '\u{20e3}']);
            // Drawn as a picture already (`views::markdown` leaves its glyphs transparent).
            let done = galley.job.sections.get(first.section_index as usize).is_some_and(|s| s.format.color == Color32::TRANSPARENT);
            if wanted && !done {
                let last = &row.glyphs[i + n - 1];
                let (left, right) = (first.pos.x, last.pos.x + last.advance_width);
                let size = galley.job.sections.get(first.section_index as usize).map_or(14.0, |s| s.format.font_id.size);
                // A little taller than the letters, but no wider than the room the symbol had.
                let side = (size * 1.2).round().min((right - left).max(size * 0.9));
                let center = Pos2::new((left + right) / 2.0, row.rect.center().y);
                out.push(Hit { key, row: r, glyphs: i..i + n, rect: Rect::from_center_size(center, Vec2::splat(side)) });
            }
            i += n;
        }
    }
    out
}

/// Notes the emoji of every text in `shape`.
fn wanted_keys(shape: &Shape, keys: &mut HashSet<&'static str>) {
    match shape {
        Shape::Text(t) if t.angle == 0.0 => keys.extend(hits(&t.galley).into_iter().map(|h| h.key)),
        Shape::Vec(shapes) => shapes.iter().for_each(|s| wanted_keys(s, keys)),
        _ => {}
    }
}

/// Makes the glyphs `range` of a row invisible: each one that draws anything is four
/// vertices of the row's mesh, in order.
fn hide_glyphs(row: &mut egui::epaint::text::Row, range: std::ops::Range<usize>) {
    let quads_before = |upto: usize| row.glyphs[..upto].iter().filter(|g| !g.uv_rect.is_nothing()).count();
    let (from, to) = (quads_before(range.start), quads_before(range.end));
    let base = row.visuals.glyph_vertex_range.start;
    let limit = row.visuals.glyph_vertex_range.end.min(row.visuals.mesh.vertices.len());
    for v in (base + 4 * from)..(base + 4 * to).min(limit) {
        let Vertex { color, .. } = &mut row.visuals.mesh.vertices[v];
        *color = Color32::TRANSPARENT;
    }
}

/// Puts the pictures over the emoji of every text in `shape`.
fn put_pictures(shape: &mut Shape, pictures: &HashMap<&'static str, TextureId>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter_mut().for_each(|s| put_pictures(s, pictures)),
        Shape::Text(t) if t.angle == 0.0 => {
            let found: Vec<Hit> = hits(&t.galley).into_iter().filter(|h| pictures.contains_key(h.key)).collect();
            if found.is_empty() {
                return;
            }
            let mut galley: Galley = (*t.galley).clone();
            for hit in &found {
                if let Some(row) = galley.rows.get_mut(hit.row) {
                    hide_glyphs(row, hit.glyphs.clone());
                }
            }
            let tint = Color32::WHITE.gamma_multiply(t.opacity_factor);
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            let mut both = Vec::with_capacity(found.len() + 1);
            both.push(Shape::Text(TextShape { galley: Arc::new(galley), ..t.clone() }));
            both.extend(found.iter().map(|hit| Shape::image(pictures[hit.key], hit.rect.translate(t.pos.to_vec2()), uv, tint)));
            *shape = Shape::Vec(both);
        }
        _ => {}
    }
}

/// Call once at the end of a frame (and of each extra window's), after everything is painted.
pub fn paint_pictures(ctx: &Context) {
    let layers: Vec<LayerId> = ctx.memory(|m| m.layer_ids().collect::<Vec<_>>()).into_iter().chain([LayerId::background()]).collect();
    // What is needed, and where.
    let mut keys = HashSet::new();
    let mut places: Vec<(LayerId, usize)> = Vec::new();
    ctx.graphics(|g| {
        for layer in &layers {
            let Some(list) = g.get(*layer) else { continue };
            for (at, clipped) in list.all_entries().enumerate() {
                let mut here = HashSet::new();
                wanted_keys(&clipped.shape, &mut here);
                if !here.is_empty() {
                    places.push((*layer, at));
                    keys.extend(here);
                }
            }
        }
    });
    if places.is_empty() {
        return;
    }
    // The pictures (not while the painting is held: loading asks the context too). One that
    // is still being decoded leaves its symbol for a frame.
    let mut pictures = HashMap::new();
    for key in keys {
        let Some(source) = crate::emoji::image(key) else { continue };
        match egui::Image::new(source).load_for_size(ctx, Vec2::splat(72.0)) {
            Ok(egui::load::TexturePoll::Ready { texture }) => {
                pictures.insert(key, texture.id);
            }
            Ok(egui::load::TexturePoll::Pending { .. }) => ctx.request_repaint(),
            Err(_) => {}
        }
    }
    if pictures.is_empty() {
        return;
    }
    ctx.graphics_mut(|g| {
        for (layer, at) in places {
            if let Some(list) = g.get_mut(layer) {
                list.mutate_shape(egui::layers::ShapeIdx(at), |clipped| put_pictures(&mut clipped.shape, &pictures));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn galley(ctx: &Context, text: &str) -> Arc<Galley> {
        ctx.fonts(|f| f.layout_no_wrap(text.to_owned(), egui::FontId::proportional(14.0), Color32::WHITE))
    }

    fn laid_out(text: &str) -> (Context, Arc<Galley>) {
        let ctx = Context::default();
        let mut g = None;
        let _ = ctx.run(Default::default(), |ctx| g = Some(galley(ctx, text)));
        (ctx, g.expect("laid out"))
    }

    #[test]
    fn finds_the_emoji_of_a_name_and_nothing_in_plain_text() {
        let (_ctx, g) = laid_out("TchumeP\u{e1}Tchumi\u{1F435}");
        let found = hits(&g);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].glyphs, 14..15);
        assert_eq!(found[0].row, 0);
        let (_ctx, plain) = laid_out("Ol\u{e1}, tudo bem? \u{a9} 2026 \u{2192} \u{25b6}");
        assert!(hits(&plain).is_empty(), "accents, the copyright sign and arrows stay text");
    }

    #[test]
    fn a_sequence_is_one_picture() {
        // A flag (two letters), a thumbs up with a skin tone, a heart asked as a picture.
        let (_ctx, g) = laid_out("a \u{1F1E7}\u{1F1F7} b \u{1F44D}\u{1F3FD} c \u{2764}\u{fe0f}");
        let found = hits(&g);
        let spans: Vec<_> = found.iter().map(|h| h.glyphs.clone()).collect();
        assert_eq!(spans, [2..4, 7..9, 12..14]);
        // The same heart without the selector is a text heart.
        let (_ctx, plain) = laid_out("c \u{2764}");
        assert!(hits(&plain).is_empty());
    }

    #[test]
    fn what_the_messages_already_drew_is_left_alone() {
        let (ctx, _) = laid_out("x");
        let mut job = egui::text::LayoutJob::default();
        job.append("oi ", 0.0, egui::TextFormat::simple(egui::FontId::proportional(14.0), Color32::WHITE));
        job.append("\u{1F389}", 0.0, egui::TextFormat::simple(egui::FontId::proportional(14.0), Color32::TRANSPARENT));
        let mut g = None;
        let _ = ctx.run(Default::default(), |ctx| g = Some(ctx.fonts(|f| f.layout_job(job.clone()))));
        assert!(hits(&g.unwrap()).is_empty());
    }

    #[test]
    fn hidden_glyphs_stop_drawing_and_the_others_stay() {
        let (_ctx, g) = laid_out("ab\u{1F389}c");
        let mut galley: Galley = (*g).clone();
        let row = &mut galley.rows[0];
        let visible = |row: &egui::epaint::text::Row| row.visuals.mesh.vertices[row.visuals.glyph_vertex_range.clone()].iter().filter(|v| v.color != Color32::TRANSPARENT).count();
        let before = visible(row);
        hide_glyphs(row, 2..3);
        let drawn = if row.glyphs[2].uv_rect.is_nothing() { 0 } else { 4 };
        assert_eq!(visible(row), before - drawn);
    }
}
