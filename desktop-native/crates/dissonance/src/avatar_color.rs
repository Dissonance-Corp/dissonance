//! The dominant colour of someone's photo, to tint their call card (the
//! web's `lib/avatarColor.ts`, like Discord mobile). The photo comes from
//! egui's image loaders; the result is cached per URL.

use egui::{Color32, Context, Id};

/// Edge of the square the photo is sampled on (the web draws it at 32×32).
const SAMPLE: usize = 32;
/// Bucket size per channel: 8 buckets per channel, 512 colour groups.
const BUCKET: u32 = 32;

/// The softened dominant colour of the photo at `url`; `None` until it has
/// loaded (or when it can't be read).
pub fn of_photo(ctx: &Context, url: &str) -> Option<Color32> {
    let id = Id::new(("avatar_color", url));
    if let Some(c) = ctx.data(|d| d.get_temp::<Option<Color32>>(id)) {
        return c;
    }
    match ctx.try_load_image(url, egui::SizeHint::default()) {
        Ok(egui::load::ImagePoll::Ready { image }) => {
            let color = dominant(&sample(&image)).map(tile_color);
            ctx.data_mut(|d| d.insert_temp(id, color));
            color
        }
        Ok(egui::load::ImagePoll::Pending { .. }) => None,
        Err(_) => {
            ctx.data_mut(|d| d.insert_temp(id, None::<Color32>));
            None
        }
    }
}

/// About 32×32 pixels picked evenly across the picture.
fn sample(image: &egui::ColorImage) -> Vec<[u8; 4]> {
    let [w, h] = image.size;
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(SAMPLE * SAMPLE);
    for sy in 0..SAMPLE.min(h) {
        for sx in 0..SAMPLE.min(w) {
            let x = (sx * w + w / 2) / SAMPLE.min(w);
            let y = (sy * h + h / 2) / SAMPLE.min(h);
            let c = image.pixels[y.min(h - 1) * w + x.min(w - 1)];
            out.push(c.to_srgba_unmultiplied());
        }
    }
    out
}

/// The most common colour (web `computeDominantColor`): pixels grouped in
/// coarse buckets, the biggest wins with its real average. Transparent
/// pixels don't count; near-white and near-black ones count a quarter, so
/// a white background doesn't beat the subject.
fn dominant(pixels: &[[u8; 4]]) -> Option<[f32; 3]> {
    let mut buckets: std::collections::HashMap<u32, [f32; 4]> = std::collections::HashMap::new();
    for &[r, g, b, a] in pixels {
        if a < 128 {
            continue;
        }
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let extreme = max - min < 24 && (max > 232 || max < 28);
        let w = if extreme { 0.25 } else { 1.0 };
        let key = (r as u32 / BUCKET) * 64 + (g as u32 / BUCKET) * 8 + b as u32 / BUCKET;
        let e = buckets.entry(key).or_insert([0.0; 4]);
        e[0] += w;
        e[1] += r as f32 * w;
        e[2] += g as f32 * w;
        e[3] += b as f32 * w;
    }
    let best = buckets.values().max_by(|a, b| a[0].total_cmp(&b[0]))?;
    (best[0] > 0.0).then(|| [best[1] / best[0], best[2] / best[0], best[3] / best[0]])
}

/// Softens it so white text stays readable (web `toTileColor`): brightness
/// capped at 190, very strong saturation trimmed, and lifted off black.
fn tile_color([r, g, b]: [f32; 3]) -> Color32 {
    let max = r.max(g).max(b);
    let scale = if max == 0.0 { 0.0 } else { max.min(190.0) / max };
    let mut out = [r * scale, g * scale, b * scale];
    let (hi, lo) = (out[0].max(out[1]).max(out[2]), out[0].min(out[1]).min(out[2]));
    if hi > 0.0 && (hi - lo) / hi > 0.7 {
        let mean = (out[0] + out[1] + out[2]) / 3.0;
        out = out.map(|c| mean + (c - mean) * 0.8);
    }
    const FLOOR: f32 = 46.0;
    let hi = out[0].max(out[1]).max(out[2]);
    if hi < FLOOR {
        out = if hi == 0.0 { [FLOOR; 3] } else { out.map(|c| c * FLOOR / hi) };
    }
    Color32::from_rgb(out[0].round() as u8, out[1].round() as u8, out[2].round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_subject_beats_a_white_background() {
        // 60% white, 40% red: white only counts a quarter.
        let mut px = vec![[255, 255, 255, 255]; 60];
        px.extend(vec![[200, 30, 30, 255]; 40]);
        let c = dominant(&px).unwrap();
        assert!(c[0] > 150.0 && c[1] < 60.0);
    }

    #[test]
    fn transparent_pixels_are_ignored() {
        assert!(dominant(&[[10, 200, 10, 0]; 10]).is_none());
    }

    #[test]
    fn colours_are_softened_and_lifted() {
        // Bright pure red: capped at 190, then desaturated (web: 165, 13, 13).
        assert_eq!(tile_color([255.0, 0.0, 0.0]), Color32::from_rgb(165, 13, 13));
        // Black: lifted to the floor.
        assert_eq!(tile_color([0.0, 0.0, 0.0]), Color32::from_rgb(46, 46, 46));
    }
}
