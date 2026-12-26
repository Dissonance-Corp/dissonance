//! A memory budget for the pictures (the chat's, and the photos of people and servers). egui keeps every texture it has made until it is
//! told to forget it, so scrolling through a long channel (or opening many) only ever grew.
//! Each picture drawn is [`touch`]ed; every few seconds, while what is kept passes [`BUDGET`], the
//! ones not seen the longest are forgotten (texture, decoded copy and download). One scrolled back
//! into view loads again, at the size it is drawn.
//!
//! An animation (GIF, animated WebP) counts for what it really holds, every frame, and a big one
//! doesn't wait for the budget: long unseen, it goes.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// About 180 MB of pictures: a few screens of a channel full of photos.
const BUDGET: usize = 180 * 1024 * 1024;
/// How often the budget is checked.
const EVERY: Duration = Duration::from_secs(3);
/// An animation this big, unseen for this long, is forgotten whatever the budget.
const BIG: usize = 4 * 1024 * 1024;
const LONG: Duration = Duration::from_secs(60);
/// Never forget a picture drawn this recently (it is on screen).
const SEEN: Duration = Duration::from_secs(2);

struct Kept {
    seen: Instant,
    bytes: usize,
}

struct State {
    kept: HashMap<String, Kept>,
    checked: Instant,
    /// When the frame before this one began. "Recently" is counted from there: after a pause
    /// with nothing to draw (an idle or minimized window) what is on screen was still last drawn
    /// long ago by the clock.
    frame: Instant,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// The picture at `uri` (the address given to `egui::Image`) was drawn in `rect` (points) this frame.
pub fn touch(ctx: &egui::Context, uri: &str, rect: egui::Rect) {
    let ppp = ctx.pixels_per_point();
    let side = |n: f32| ((n * ppp).ceil().max(1.0) as usize).div_ceil(128) * 128;
    let bytes = side(rect.width()) * side(rect.height()) * 4;
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let state = guard.get_or_insert_with(|| State { kept: HashMap::new(), checked: now, frame: now });
    match state.kept.get_mut(uri) {
        Some(k) => {
            k.seen = now;
            // The texture keeps the size it was first made at.
            k.bytes = k.bytes.max(bytes);
        }
        None => {
            state.kept.insert(uri.to_owned(), Kept { seen: now, bytes });
        }
    }
}

/// Once a frame: forgets the pictures not seen the longest while over the budget.
pub fn sweep(ctx: &egui::Context) {
    let forget = {
        let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(state) = guard.as_mut() else { return };
        let last_frame = std::mem::replace(&mut state.frame, Instant::now());
        if state.checked.elapsed() < EVERY {
            return;
        }
        state.checked = Instant::now();
        let mut gone = Vec::new();
        for (uri, k) in state.kept.iter_mut() {
            // Decoded off the frame, maybe after it was last drawn: asked here, not in `touch`.
            if let Some(animation) = crate::image_loader::animation(ctx, uri) {
                k.bytes = k.bytes.max(animation_bytes(animation));
                if long_unseen(k, last_frame) {
                    gone.push(uri.clone());
                }
            }
        }
        for uri in &gone {
            state.kept.remove(uri);
        }
        gone.extend(over_budget(&mut state.kept, BUDGET, last_frame));
        gone
    };
    for uri in forget {
        crate::image_loader::forget(ctx, &uri);
    }
}

/// What an animation holds: its decoded frames (the loader keeps it whole while it plays) and
/// the texture it plays through.
fn animation_bytes(animation: crate::image_loader::Animation) -> usize {
    animation.bytes + animation.bytes / animation.frames.max(1)
}

/// A big animation nobody has seen for long.
fn long_unseen(k: &Kept, now: Instant) -> bool {
    k.bytes >= BIG && now.duration_since(k.seen) >= LONG
}

/// The addresses to forget (oldest first) so that what is left fits in `budget`; removed from `kept`.
fn over_budget(kept: &mut HashMap<String, Kept>, budget: usize, now: Instant) -> Vec<String> {
    let mut total: usize = kept.values().map(|k| k.bytes).sum();
    if total <= budget {
        return Vec::new();
    }
    let mut old: Vec<(&String, &Kept)> = kept.iter().filter(|(_, k)| now.duration_since(k.seen) >= SEEN).collect();
    old.sort_by_key(|(_, k)| k.seen);
    let mut out = Vec::new();
    for (uri, k) in old {
        if total <= budget {
            break;
        }
        total -= k.bytes;
        out.push(uri.clone());
    }
    for uri in &out {
        kept.remove(uri);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pictures_seen_longest_ago_go_first_and_never_one_on_screen() {
        let now = Instant::now() + Duration::from_secs(60);
        let mut kept = HashMap::new();
        kept.insert("old".to_string(), Kept { seen: now - Duration::from_secs(50), bytes: 100 });
        kept.insert("mid".to_string(), Kept { seen: now - Duration::from_secs(20), bytes: 100 });
        kept.insert("shown".to_string(), Kept { seen: now, bytes: 100 });
        assert_eq!(over_budget(&mut kept, 300, now), Vec::<String>::new());
        assert_eq!(over_budget(&mut kept, 150, now), vec!["old".to_string(), "mid".to_string()]);
        assert!(kept.contains_key("shown"));
        // On screen, even over the budget.
        assert_eq!(over_budget(&mut kept, 0, now), Vec::<String>::new());
        // Drawn in the last frame, however long ago that frame began.
        assert_eq!(over_budget(&mut kept, 0, now - Duration::from_secs(30)), Vec::<String>::new());
    }

    #[test]
    fn an_animation_counts_for_all_its_frames() {
        // 60 frames of 498×280: decoded, and the texture they play through.
        let gif = crate::image_loader::Animation { frames: 60, bytes: 60 * 498 * 280 * 4 };
        assert_eq!(animation_bytes(gif), 61 * 498 * 280 * 4);
        let now = Instant::now() + Duration::from_secs(90);
        let mut kept = HashMap::new();
        kept.insert("gif".to_string(), Kept { seen: now - Duration::from_secs(40), bytes: animation_bytes(gif) });
        kept.insert("photo".to_string(), Kept { seen: now - Duration::from_secs(50), bytes: 1024 * 1024 });
        // The photo alone doesn't bring it under: the GIF goes too.
        assert_eq!(over_budget(&mut kept, 30 * 1024 * 1024, now), vec!["photo".to_string(), "gif".to_string()]);
        // Unseen for a minute, a big one goes with room to spare; a small one stays.
        let unseen = |bytes, secs| long_unseen(&Kept { seen: now - Duration::from_secs(secs), bytes }, now);
        assert!(unseen(animation_bytes(gif), 60) && !unseen(animation_bytes(gif), 59) && !unseen(100_000, 80));
    }
}
