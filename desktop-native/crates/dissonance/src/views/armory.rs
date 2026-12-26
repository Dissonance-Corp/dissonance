//! World of Warcraft characters on the profile and their Armory (web
//! `WowCharacterList`, `WowArmoryButton`, `WowArmoryLoading`, `WowArmoryModal`).
//!
//! The profile lists every character the addon saved, the most recent open,
//! the others behind "Show other characters". Each one's "More details" opens
//! the Armory: what the server read from Blizzard's official Armory (race
//! background, the character in the middle, name, guild, item level). It stays
//! dark in any theme, like the web (`data-fixed-dark`).

use crate::widgets::Tip as _;
use crate::app::DissonanceApp;
use crate::i18n::{t, tf};
use crate::{icons, theme, widgets};
use dissonance_core::models::{ArmoryCharacter, ArmoryItem, ProfileWowCharacter};
use std::collections::HashMap;
use dissonance_core::store::ArmoryState;
use dissonance_core::Cmd;
use egui::{Align2, Color32, Context, CornerRadius, FontId, Frame, Rect, Sense, Stroke, Ui, Vec2};
use std::time::Instant;

use super::game_card;

/// The Armory window (web `sm:w-[min(96vw,56rem)]`, `sm:h-[min(92dvh,46rem)]`).
const WIDTH: f32 = 896.0;
const HEIGHT: f32 = 736.0;
/// Behind the Armory: `#0E0F13`.
const BG: Color32 = Color32::from_rgb(0x0E, 0x0F, 0x13);
/// The game interface's gold (web `WOW_GOLD`).
const GOLD: Color32 = Color32::from_rgb(0xF8, 0xB7, 0x00);
/// `text-normal` of the dark theme (not in the palette).
const TEXT_NORMAL: Color32 = Color32::from_rgb(0xDB, 0xDE, 0xE1);
/// The render is a 1600×1200 picture with the character small in the middle:
/// px of the window per px of the picture, and the area it is shown in.
const RENDER_SCALE: f32 = 0.0533 * 16.0;
const STAGE_H: f32 = 504.0;
/// Where the stage starts: under the header and the tab row.
const STAGE_TOP: f32 = 153.0;
/// The character's centre in the render when it can't be measured: an average model's.
const DEFAULT_CENTER: Vec2 = Vec2::new(714.0, 700.0);
/// The tab row, under the header (web `px-5 pb-4 pt-1`).
const TABS_TOP: f32 = 105.0;

/// The Armory's tabs (web `TABS`).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Character,
    Talents,
    Professions,
    Pvp,
}

fn tab_id() -> egui::Id {
    egui::Id::new("wow-armory-tab")
}

/// The equipment as the Armory lays it out: left column, right column, the
/// row under the character (web `ARMORY_LEFT/RIGHT/BOTTOM`).
const LEFT: [&str; 8] = ["HEAD", "NECK", "SHOULDER", "BACK", "CHEST", "SHIRT", "TABARD", "WRIST"];
const RIGHT: [&str; 8] = ["HANDS", "WAIST", "LEGS", "FEET", "FINGER_1", "FINGER_2", "TRINKET_1", "TRINKET_2"];
const BOTTOM: [&str; 3] = ["MAIN_HAND", "OFF_HAND", "RANGED"];
/// An item's square (web `sm:size-14`) and its column's width (`sm:w-[17rem]`).
const SLOT: f32 = 56.0;
const COLUMN_W: f32 = 272.0;
/// The empty slots' icons, 15 stacked squares (the web's sprite, `make-wow-icons.mjs`).
const EMPTY_SLOTS_PNG: &[u8] = include_bytes!("../../../../../frontend/src/images/armory_slots.png");
const EMPTY_ICON_COUNT: f32 = 15.0;
/// The item tooltip (web `bg-[#0b0b14]/95`, `border-[#4a4a5c]`).
const TIP_BG: Color32 = Color32::from_rgba_premultiplied(0x0A, 0x0A, 0x13, 242);
const TIP_BORDER: Color32 = Color32::from_rgb(0x4A, 0x4A, 0x5C);
/// The game's item-level yellow, and the colours of prices and effects.
const ITEM_YELLOW: Color32 = Color32::from_rgb(0xFF, 0xD1, 0x00);
const SILVER: Color32 = Color32::from_rgb(0xC0, 0xC0, 0xC0);
const COPPER: Color32 = Color32::from_rgb(0xCD, 0x7F, 0x32);
const SPELL_GREEN: Color32 = Color32::from_rgb(0x1E, 0xFF, 0x00);

/// The rarity colour, the game's own (web `armoryQualityColor`).
fn quality_color(quality: &str) -> Color32 {
    let rgb: u32 = match quality.to_uppercase().as_str() {
        "POOR" => 0x9D9D9D,
        "UNCOMMON" => 0x1EFF00,
        "RARE" => 0x0070DD,
        "EPIC" => 0xA335EE,
        "LEGENDARY" => 0xFF8000,
        "ARTIFACT" => 0xE6CC80,
        "HEIRLOOM" => 0x00CCFF,
        _ => 0xFFFFFF,
    };
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// Which of the sprite's icons stands for an empty `slot` (web `armoryEmptyIconIndex`).
fn empty_icon_index(slot: &str) -> usize {
    match slot {
        "NECK" => 1,
        "SHOULDER" => 2,
        "BACK" | "CHEST" => 3,
        "TABARD" => 4,
        "SHIRT" => 5,
        "WRIST" => 6,
        "HANDS" => 7,
        "WAIST" => 8,
        "LEGS" => 9,
        "FEET" => 10,
        "FINGER_1" | "FINGER_2" => 11,
        "TRINKET_1" | "TRINKET_2" => 12,
        "MAIN_HAND" | "RANGED" => 13,
        "OFF_HAND" => 14,
        _ => 0,
    }
}

/// The catalog key of a slot's name (`t` takes static keys).
fn slot_key(slot: &str) -> &'static str {
    match slot {
        "HEAD" => "wow.armory.slot.HEAD",
        "NECK" => "wow.armory.slot.NECK",
        "SHOULDER" => "wow.armory.slot.SHOULDER",
        "BACK" => "wow.armory.slot.BACK",
        "CHEST" => "wow.armory.slot.CHEST",
        "SHIRT" => "wow.armory.slot.SHIRT",
        "TABARD" => "wow.armory.slot.TABARD",
        "WRIST" => "wow.armory.slot.WRIST",
        "HANDS" => "wow.armory.slot.HANDS",
        "WAIST" => "wow.armory.slot.WAIST",
        "LEGS" => "wow.armory.slot.LEGS",
        "FEET" => "wow.armory.slot.FEET",
        "FINGER_1" => "wow.armory.slot.FINGER_1",
        "FINGER_2" => "wow.armory.slot.FINGER_2",
        "TRINKET_1" => "wow.armory.slot.TRINKET_1",
        "TRINKET_2" => "wow.armory.slot.TRINKET_2",
        "MAIN_HAND" => "wow.armory.slot.MAIN_HAND",
        "OFF_HAND" => "wow.armory.slot.OFF_HAND",
        _ => "wow.armory.slot.RANGED",
    }
}

/// Each item in its slot; rings and trinkets the game only calls FINGER /
/// TRINKET take the first free one (web `armorySlots`).
fn slots(items: &[ArmoryItem]) -> HashMap<String, &ArmoryItem> {
    let mut map: HashMap<String, &ArmoryItem> = HashMap::new();
    let mut loose = Vec::new();
    for item in items {
        let slot = item.slot.to_uppercase();
        if slot == "FINGER" || slot == "TRINKET" {
            loose.push(item);
        } else {
            map.entry(slot).or_insert(item);
        }
    }
    for item in loose {
        let base = item.slot.to_uppercase();
        if let Some(free) = [format!("{base}_1"), format!("{base}_2")].into_iter().find(|s| !map.contains_key(s)) {
            map.insert(free, item);
        }
    }
    map
}

// ---------------------------------------------------------------------------
// On the profile
// ---------------------------------------------------------------------------

/// Every character, the most recent first and open; the others behind a
/// toggle. Each with its "More details".
pub fn character_list(app: &mut DissonanceApp, ui: &mut Ui, user_id: &str, list: &[ProfileWowCharacter]) {
    let Some((first, others)) = list.split_first() else { return };
    let p = theme::pal();
    let accent = game_card::wow_accent();
    entry(app, ui, user_id, first, !others.is_empty());
    if others.is_empty() {
        return;
    }
    let id = ui.id().with(("wow-characters-expanded", user_id));
    let mut expanded = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
    ui.add_space(12.0);
    let label = if expanded { t("wow.characters.showLess").to_string() } else { tf("wow.characters.showMore", &[("n", &others.len().to_string())]) };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(rect, crate::theme::cr(9), p.main_bg);
    }
    let color = if resp.hovered() { p.text } else { p.text_muted };
    let g = ui.fonts(|f| f.layout_no_wrap(label, theme::strong_font(12.0), color));
    let chevron = 14.0;
    let total = chevron + 6.0 + g.size().x;
    let left = rect.center().x - total / 2.0;
    let glyph = if expanded { icons::CHEVRON_UP } else { icons::CHEVRON_DOWN };
    ui.painter().text(egui::pos2(left + chevron / 2.0, rect.center().y), Align2::CENTER_CENTER, glyph, FontId::proportional(chevron), accent);
    ui.painter().galley(egui::pos2(left + chevron + 6.0, rect.center().y - g.size().y / 2.0), g, color);
    if resp.clicked() {
        expanded = !expanded;
        ui.data_mut(|d| d.insert_temp(id, expanded));
    }
    if expanded {
        for c in others {
            ui.add_space(12.0);
            entry(app, ui, user_id, c, true);
        }
    }
}

/// One character: "Playing now" (only when there are several to tell apart),
/// its card and its "More details".
fn entry(app: &mut DissonanceApp, ui: &mut Ui, user_id: &str, c: &ProfileWowCharacter, show_playing: bool) {
    let p = theme::pal();
    if show_playing && c.playing_now {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(6.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.0, p.green);
            ui.label(egui::RichText::new(t("wow.characters.playingNow")).font(theme::strong_font(11.0)).color(p.text_success));
        });
        ui.add_space(8.0);
    }
    super::profile::character_card(ui, &c.character);
    ui.add_space(8.0);
    more_details(app, ui, user_id, Some(&c.key));
}

/// "More details" under a character card: opens its Armory (`key`: which one
/// of the list; none: the most recent).
pub fn more_details(app: &mut DissonanceApp, ui: &mut Ui, user_id: &str, key: Option<&str>) {
    let p = theme::pal();
    let accent = game_card::wow_accent();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let cr = crate::theme::cr(10);
    ui.painter().rect_filled(rect, cr, if resp.hovered() { p.line } else { p.main_bg });
    ui.painter().rect_stroke(rect, cr, Stroke::new(1.0_f32, accent.gamma_multiply(0x55 as f32 / 255.0)), egui::StrokeKind::Inside);
    let g = ui.fonts(|f| f.layout_no_wrap(t("wow.armory.moreDetails").to_string(), theme::strong_font(13.0), p.text));
    let total = 15.0 + 8.0 + g.size().x;
    let left = rect.center().x - total / 2.0;
    ui.painter().text(egui::pos2(left + 7.5, rect.center().y), Align2::CENTER_CENTER, icons::SCROLL_TEXT, FontId::proportional(15.0), accent);
    ui.painter().galley(egui::pos2(left + 23.0, rect.center().y - g.size().y / 2.0), g, p.text);
    if resp.clicked() {
        // A new Armory opens on the character, like the web's.
        ui.data_mut(|d| d.remove::<Tab>(tab_id()));
        open(app, user_id, key.map(str::to_string));
    }
}

/// Opens the Armory of (user, character), asking the server unless it already answered.
fn open(app: &mut DissonanceApp, user_id: &str, key: Option<String>) {
    let k = (user_id.to_string(), key);
    if !matches!(app.store.armory(&k), Some(ArmoryState::Ready(_) | ArmoryState::Loading)) {
        load(app, &k);
    }
    app.armory_open = Some(k);
}

fn load(app: &mut DissonanceApp, k: &(String, Option<String>)) {
    app.armory_since = Instant::now();
    let _ = app.cmd_tx.send(Cmd::LoadWowArmory { user_id: k.0.clone(), character_key: k.1.clone(), locale: crate::i18n::current().to_string() });
}

// ---------------------------------------------------------------------------
// The Armory
// ---------------------------------------------------------------------------

pub fn modal(app: &mut DissonanceApp, ctx: &Context) {
    let Some(k) = app.armory_open.clone() else { return };
    let state = app.store.armory(&k);
    let d = theme::dark_pal();
    let mut close = false;
    let mut retry = false;
    let screen = ctx.screen_rect();
    let size = Vec2::new(WIDTH.min(screen.width() * 0.96), HEIGHT.min(screen.height() * 0.92));
    let m = egui::Modal::new(egui::Id::new("wow_armory"))
        .backdrop_color(Color32::from_black_alpha(191))
        .frame(
            Frame::NONE
                .fill(BG)
                .corner_radius(crate::theme::cr(18))
                .stroke(Stroke::new(1.0_f32, d.surface))
                .shadow(egui::Shadow { offset: [0, 24], blur: 60, spread: 0, color: Color32::from_black_alpha(153) }),
        )
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            match &state {
                Some(ArmoryState::Ready(c)) => body(ui, rect, c),
                Some(ArmoryState::Failed(code)) => retry = failed(ui, rect, *code),
                _ => {
                    loading(ui, rect, app.armory_since);
                    crate::widgets::repaint_in(ctx, std::time::Duration::from_millis(50));
                }
            }
            // Close: a round glass key in the corner, over everything.
            let x = Rect::from_center_size(egui::pos2(rect.right() - 12.0 - 16.0, rect.top() + 12.0 + 16.0), Vec2::splat(32.0));
            let resp = ui.interact(x, ui.id().with("armory-close"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(t("common.close"));
            ui.painter().circle_filled(x.center(), 16.0, Color32::from_black_alpha(if resp.hovered() { 179 } else { 128 }));
            ui.painter().text(x.center(), Align2::CENTER_CENTER, icons::X, FontId::proportional(16.0), if resp.hovered() { Color32::WHITE } else { TEXT_NORMAL });
            close = resp.clicked();
        });
    if retry {
        load(app, &k);
    }
    if close || m.should_close() {
        app.armory_open = None;
    }
}

/// The loading screen (web `WowArmoryLoading`): the WoW badge, dim,
/// filling with colour from the bottom as the progress goes. The server says
/// nothing about its progress, so it rises fast at first and slows near 92%.
fn loading(ui: &mut Ui, rect: Rect, since: Instant) {
    let d = theme::dark_pal();
    let steps = since.elapsed().as_secs_f32() / 0.1;
    let progress = 92.0 - 88.0 * (1.0 - 0.045f32).powf(steps);
    let pct = progress.round() as i32;
    let size = 112.0;
    let block_h = size + 20.0 + 6.0 + 20.0 + 20.0;
    let top = rect.center().y - block_h / 2.0;
    let icon = Rect::from_min_size(egui::pos2(rect.center().x - size / 2.0, top), Vec2::splat(size));
    // A gold glow growing with the progress (web drop-shadow).
    let glow = egui::Shadow { offset: [0, 0], blur: (6.0 + progress * 0.22) as u8 * 2, spread: 0, color: GOLD.gamma_multiply((40.0 + progress * 1.4) / 255.0 * 0.6) };
    ui.painter().add(glow.as_shape(icon.shrink(size * 0.22), crate::theme::cr(24)));
    egui::Image::new(game_card::wow_badge()).tint(Color32::from_rgba_unmultiplied(110, 110, 110, 90)).paint_at(ui, icon);
    let filled = Rect::from_min_max(egui::pos2(icon.left(), icon.bottom() - size * progress / 100.0), icon.max);
    let clipped = ui.new_child(egui::UiBuilder::new().max_rect(icon));
    let mut clipped = clipped;
    clipped.set_clip_rect(filled);
    egui::Image::new(game_card::wow_badge()).paint_at(&clipped, icon);

    let bar = Rect::from_min_size(egui::pos2(rect.center().x - 88.0, icon.bottom() + 20.0), Vec2::new(176.0, 6.0));
    ui.painter().rect_filled(bar, crate::theme::cr(3), Color32::from_white_alpha(26));
    ui.painter().rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * progress / 100.0, bar.height())), crate::theme::cr(3), GOLD);

    let font = theme::strong_font(14.0);
    let text = ui.fonts(|f| f.layout_no_wrap(format!("{} ", t("wow.armory.loading")), font.clone(), d.text_muted));
    let num = ui.fonts(|f| f.layout_no_wrap(format!("{pct}%"), font, GOLD));
    let y = bar.bottom() + 20.0;
    let x = rect.center().x - (text.size().x + num.size().x) / 2.0;
    let w = text.size().x;
    ui.painter().galley(egui::pos2(x, y), text, d.text_muted);
    ui.painter().galley(egui::pos2(x + w, y), num, GOLD);
}

/// The Armory said no: why, and "Try again". `true` when asked to try again.
fn failed(ui: &mut Ui, rect: Rect, code: u16) -> bool {
    let d = theme::dark_pal();
    let text = match code {
        404 => t("wow.armory.notFound"),
        429 => t("wow.armory.rateLimited"),
        _ => t("wow.armory.unavailable"),
    };
    // Centred lines, like the web's `text-center`: the galley anchors at its centre.
    let mut job = egui::text::LayoutJob::simple(text.to_string(), theme::strong_font(14.0), TEXT_NORMAL, 384.0);
    job.halign = egui::Align::Center;
    let g = ui.fonts(|f| f.layout_job(job));
    let block_h = 28.0 + 12.0 + g.size().y + 12.0 + 36.0;
    let top = rect.center().y - block_h / 2.0;
    ui.painter().text(egui::pos2(rect.center().x, top + 14.0), Align2::CENTER_CENTER, icons::SWORDS, FontId::proportional(28.0), d.text_faint);
    let gy = top + 28.0 + 12.0;
    let gsize = g.size();
    ui.painter().galley(egui::pos2(rect.center().x, gy), g, TEXT_NORMAL);
    let label = format!("{}  {}", icons::REFRESH_CW, t("wow.armory.retry"));
    let lg = ui.fonts(|f| f.layout_no_wrap(label, theme::strong_font(13.0), d.text));
    let b = Rect::from_center_size(egui::pos2(rect.center().x, gy + gsize.y + 12.0 + 18.0), Vec2::new(lg.size().x + 28.0, 36.0));
    let resp = ui.interact(b, ui.id().with("armory-retry"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().rect_filled(b, crate::theme::cr(8), if resp.hovered() { d.input_bg } else { d.surface });
    ui.painter().galley(b.center() - lg.size() / 2.0, lg, d.text);
    resp.clicked()
}

/// The character: the race's background, the header, the character in the middle.
fn body(ui: &mut Ui, rect: Rect, c: &ArmoryCharacter) {
    let d = theme::dark_pal();
    let cr = crate::theme::cr(18);
    if let Some(bg) = c.render.background.as_deref() {
        paint_cover(ui, rect, bg, cr);
    }
    // Darker at the top and the bottom so the text reads (web gradient black/70 → /25 → /70).
    ui.painter().add(game_card::wash(rect, cr, |_, y| {
        let a = if y < 0.5 { 0.7 - (0.7 - 0.25) * (y / 0.5) } else { 0.25 + (0.7 - 0.25) * ((y - 0.5) / 0.5) };
        Color32::from_black_alpha((a * 255.0) as u8)
    }));

    // Header: crest, name in the class colour, level line, guild · ruleset · item level.
    let class_color = game_card::wow_class(Some(&c.class_enum.replace('_', ""))).map(|w| w.color).unwrap_or(d.text);
    let crest = Rect::from_min_size(egui::pos2(rect.left() + 20.0, rect.top() + 20.0), Vec2::splat(44.0));
    let text_left = if let Some(f) = game_card::faction(None, Some(&c.faction)) {
        game_card::paint_faction_icon(ui, crest, f);
        crest.right() + 12.0
    } else {
        crest.left()
    };
    let max_w = rect.right() - 56.0 - text_left;
    let full_name = format!("{} {}", c.name, c.surname).trim().to_string();
    let name = widgets::elided(ui, &full_name, theme::strong_font(22.0), class_color, max_w);
    let mut y = rect.top() + 22.0;
    let name_h = name.size().y;
    ui.painter().galley(egui::pos2(text_left, y), name, class_color);
    y += name_h + 4.0;
    let sub = tf("wow.armory.levelLine", &[("level", &c.level.to_string()), ("race", &c.race), ("class", &c.class)]);
    let sub = widgets::elided(ui, &sub, theme::strong_font(13.0), d.text, max_w);
    let sub_h = sub.size().y;
    ui.painter().galley(egui::pos2(text_left, y), sub, d.text);
    y += sub_h + 4.0;
    let mut x = text_left;
    let line_font = theme::strong_font(12.0);
    if let Some(guild) = c.guild.as_deref().filter(|g| !g.is_empty()) {
        let g = ui.fonts(|f| f.layout_no_wrap(format!("<{guild}>"), line_font.clone(), d.text_muted));
        let w = g.size().x;
        ui.painter().galley(egui::pos2(x, y), g, d.text_muted);
        x += w + 8.0;
    }
    if let Some(rules) = c.ruleset.as_deref().filter(|r| !r.is_empty()) {
        let g = ui.fonts(|f| f.layout_no_wrap(rules.to_uppercase(), theme::strong_font(10.5), GOLD));
        let pill = Rect::from_min_size(egui::pos2(x, y), g.size() + Vec2::new(12.0, 2.0));
        ui.painter().rect_filled(pill, crate::theme::cr(6), GOLD.gamma_multiply(0x22 as f32 / 255.0));
        ui.painter().galley(pill.center() - g.size() / 2.0, g, GOLD);
        x = pill.right() + 8.0;
    }
    if let Some(n) = c.average_item_level {
        let g = ui.fonts(|f| f.layout_no_wrap(tf("wow.armory.avgItemLevel", &[("n", &n.to_string())]), line_font, d.text_muted));
        ui.painter().galley(egui::pos2(x, y), g, d.text_muted);
    }

    // The tabs: the open one white, the others on dark glass.
    let mut tab = ui.data(|d| d.get_temp::<Tab>(tab_id()).unwrap_or_default());
    let mut x = rect.left() + 20.0;
    for (id, key) in [
        (Tab::Character, "wow.armory.tab.character"),
        (Tab::Talents, "wow.armory.tab.talents"),
        (Tab::Professions, "wow.armory.tab.professions"),
        (Tab::Pvp, "wow.armory.tab.pvp"),
    ] {
        let on = tab == id;
        let color = if on { BG } else { TEXT_NORMAL };
        let g = ui.fonts(|f| f.layout_no_wrap(t(key).to_string(), theme::strong_font(13.0), color));
        let b = Rect::from_min_size(egui::pos2(x, rect.top() + TABS_TOP), Vec2::new(g.size().x + 28.0, 32.0));
        let resp = ui.interact(b, ui.id().with(("armory-tab", key)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let fill = if on { Color32::from_white_alpha(230) } else { Color32::from_black_alpha(if resp.hovered() { 179 } else { 128 }) };
        ui.painter().rect_filled(b, crate::theme::cr(8), fill);
        ui.painter().galley(b.center() - g.size() / 2.0, g, color);
        if resp.clicked() {
            tab = id;
            ui.data_mut(|d| d.insert_temp(tab_id(), tab));
        }
        x = b.right() + 6.0;
    }
    if tab != Tab::Character {
        // The other tabs scroll in the area under the tab row (same height: switching never resizes).
        let area = Rect::from_min_max(egui::pos2(rect.left(), rect.top() + STAGE_TOP), rect.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(area);
        egui::ScrollArea::vertical().id_salt(("armory-tab-scroll", tab as u8)).auto_shrink([false, false]).show(&mut child, |ui| {
            egui::Frame::NONE.inner_margin(egui::Margin { left: 20, right: 20, top: 0, bottom: 16 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                match tab {
                    Tab::Talents => super::armory_tabs::talents(ui, c),
                    Tab::Professions => super::armory_tabs::professions(ui, c),
                    _ => super::armory_tabs::pvp(ui, c),
                }
            });
        });
        return;
    }

    // The character, centred and nearly as tall as the stage, which starts
    // under the tab row (web: header, tabs, then the stage).
    let stage = Rect::from_min_size(egui::pos2(rect.left(), rect.top() + STAGE_TOP), Vec2::new(rect.width(), STAGE_H.min(rect.height() - STAGE_TOP)));
    match c.render.foreground.as_deref() {
        Some(url) => {
            if let Ok(egui::load::TexturePoll::Ready { texture }) = egui::Image::new(url).load_for_size(ui.ctx(), Vec2::new(1600.0, 1200.0)) {
                let size = Vec2::new(1600.0, 1200.0) * RENDER_SCALE;
                let min = egui::pos2(stage.center().x - DEFAULT_CENTER.x * RENDER_SCALE, stage.center().y - DEFAULT_CENTER.y * RENDER_SCALE);
                let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter().with_clip_rect(stage).image(texture.id, Rect::from_min_size(min, size), uv, Color32::WHITE);
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        None => {
            ui.painter().text(stage.center(), Align2::CENTER_CENTER, icons::SWORDS, FontId::proportional(64.0), Color32::from_white_alpha(51));
        }
    }

    // The equipment: two columns spread over the stage, the weapons below.
    let by_slot = slots(&c.items);
    let column_h = stage.height() - 12.0;
    let gap = (column_h - SLOT * LEFT.len() as f32) / (LEFT.len() as f32 - 1.0);
    for (i, slot) in LEFT.iter().enumerate() {
        let at = egui::pos2(stage.left() + 20.0, stage.top() + i as f32 * (SLOT + gap));
        item_slot(ui, slot, by_slot.get(*slot).copied(), at, Side::Left);
    }
    for (i, slot) in RIGHT.iter().enumerate() {
        let at = egui::pos2(stage.right() - 20.0 - COLUMN_W, stage.top() + i as f32 * (SLOT + gap));
        item_slot(ui, slot, by_slot.get(*slot).copied(), at, Side::Right);
    }
    let bottom: Vec<&str> = BOTTOM.iter().copied().filter(|s| *s != "RANGED" || by_slot.contains_key(*s)).collect();
    let row_w = bottom.len() as f32 * SLOT + (bottom.len() as f32 - 1.0) * 12.0;
    for (i, slot) in bottom.iter().enumerate() {
        let at = egui::pos2(rect.center().x - row_w / 2.0 + i as f32 * (SLOT + 12.0), stage.bottom());
        item_slot(ui, slot, by_slot.get(*slot).copied(), at, Side::Bottom);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Right,
    Bottom,
}

/// One equipment slot (web `ItemSlot`): the icon framed in the rarity colour,
/// the name and item level beside it (columns), the tooltip on hover. Empty:
/// the slot's icon.
fn item_slot(ui: &mut Ui, slot: &str, item: Option<&ArmoryItem>, at: egui::Pos2, side: Side) {
    let d = theme::dark_pal();
    // The square sits at the column's outer edge (right column: mirrored).
    let square = match side {
        Side::Right => Rect::from_min_size(egui::pos2(at.x + COLUMN_W - SLOT, at.y), Vec2::splat(SLOT)),
        _ => Rect::from_min_size(at, Vec2::splat(SLOT)),
    };
    let Some(item) = item else {
        let i = empty_icon_index(slot) as f32;
        let uv = Rect::from_min_max(egui::pos2(0.0, i / EMPTY_ICON_COUNT), egui::pos2(1.0, (i + 1.0) / EMPTY_ICON_COUNT));
        ui.painter().rect_filled(square, CornerRadius::ZERO, Color32::BLACK);
        // Loaded at the whole strip's size: at the square's, the loader shrinks all 15 into it.
        let strip = egui::Image::new(egui::ImageSource::Bytes { uri: "bytes://wow/armory_slots.png".into(), bytes: EMPTY_SLOTS_PNG.into() });
        if let Ok(egui::load::TexturePoll::Ready { texture }) = strip.load_for_size(ui.ctx(), Vec2::new(SLOT, SLOT * EMPTY_ICON_COUNT)) {
            egui::Image::from_texture(texture).uv(uv).tint(Color32::from_white_alpha(230)).paint_at(ui, square);
        }
        ui.painter().rect_stroke(square, CornerRadius::ZERO, Stroke::new(1.0_f32, Color32::from_rgb(0x33, 0x33, 0x33)), egui::StrokeKind::Inside);
        let name = t(slot_key(slot)).to_string();
        let label = tf("wow.armory.emptySlot", &[("slot", &name)]);
        ui.interact(square, ui.id().with(("armory-slot", slot)), Sense::hover()).tip(label);
        return;
    };
    let color = quality_color(&item.quality);
    let cr = crate::theme::cr(8);
    // A glow in the rarity colour, the icon, a 2 px frame on top.
    let glow = egui::Shadow { offset: [0, 0], blur: 10, spread: 0, color: color.gamma_multiply(0x55 as f32 / 255.0) };
    ui.painter().add(glow.as_shape(square, cr));
    ui.painter().rect_filled(square, cr, Color32::from_black_alpha(153));
    if let Some(icon) = item.icon.as_deref() {
        egui::Image::new(icon).corner_radius(cr).paint_at(ui, square);
    }
    ui.painter().rect_stroke(square, cr, Stroke::new(2.0_f32, color), egui::StrokeKind::Inside);

    // Name and item level beside the square, towards the character.
    let mut hit = square;
    if side != Side::Bottom {
        let text_w = COLUMN_W - SLOT - 10.0;
        let name = widgets::elided(ui, &item.name, theme::strong_font(12.5), color, text_w);
        let level = item.item_level.map(|n| ui.fonts(|f| f.layout_no_wrap(n.to_string(), theme::strong_font(11.0), d.text_muted)));
        let h = name.size().y + level.as_ref().map_or(0.0, |g| g.size().y);
        let top = square.center().y - h / 2.0;
        let (name_w, level_w) = (name.size().x, level.as_ref().map_or(0.0, |g| g.size().x));
        let x = |w: f32| if side == Side::Left { square.right() + 10.0 } else { square.left() - 10.0 - w };
        let name_h = name.size().y;
        hit = hit.union(Rect::from_min_size(egui::pos2(x(name_w), top), egui::vec2(name_w, h)));
        ui.painter().galley(egui::pos2(x(name_w), top), name, color);
        if let Some(g) = level {
            ui.painter().galley(egui::pos2(x(level_w), top + name_h), g, d.text_muted);
        }
    }
    let resp = ui.interact(hit, ui.id().with(("armory-slot", slot)), Sense::hover());
    if resp.hovered() {
        item_tooltip(ui.ctx(), item, color, square, side);
    }
}

/// The item's tooltip in the game's order (web `ItemTooltip`): beside the
/// item, towards the character; above it for the weapons row.
fn item_tooltip(ctx: &Context, item: &ArmoryItem, color: Color32, anchor: Rect, side: Side) {
    let (pos, pivot) = match side {
        Side::Left => (egui::pos2(anchor.right() + 10.0, anchor.top()), Align2::LEFT_TOP),
        Side::Right => (egui::pos2(anchor.left() - 10.0, anchor.top()), Align2::RIGHT_TOP),
        Side::Bottom => (egui::pos2(anchor.center().x, anchor.top() - 10.0), Align2::CENTER_BOTTOM),
    };
    egui::Area::new(egui::Id::new(("armory-tip", &item.key)))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos)
        .pivot(pivot)
        .constrain(true)
        .interactable(false)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(TIP_BG)
                .stroke(Stroke::new(1.0_f32, TIP_BORDER))
                .corner_radius(crate::theme::cr(6))
                .inner_margin(egui::Margin::symmetric(12, 8))
                .shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(140) })
                .show(ui, |ui| {
                    ui.set_max_width(296.0);
                    tooltip_lines(ui, item, color);
                });
        });
}

fn tooltip_lines(ui: &mut Ui, item: &ArmoryItem, color: Color32) {
    ui.spacing_mut().item_spacing.y = 2.0;
    let font = FontId::proportional(12.5);
    let line = |ui: &mut Ui, text: &str, c: Color32| {
        ui.add(egui::Label::new(egui::RichText::new(text).font(font.clone()).color(c)).wrap());
    };
    // Two texts at the two ends of one line (type and subclass, damage and speed).
    let ends = |ui: &mut Ui, a: &str, b: &str| {
        // As tall as its text (a row is otherwise at least a button's height).
        ui.spacing_mut().interact_size.y = 0.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 24.0;
            ui.label(egui::RichText::new(a).font(font.clone()).color(Color32::WHITE));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(b).font(font.clone()).color(Color32::WHITE));
            });
        });
    };
    ui.add(egui::Label::new(egui::RichText::new(&item.name).font(theme::strong_font(14.0)).color(color)).wrap());
    if let Some(t) = item.item_level_text.as_deref() {
        line(ui, t, ITEM_YELLOW);
    }
    if let Some(b) = item.binding.as_deref() {
        line(ui, b, Color32::WHITE);
    }
    if item.kind.is_some() || item.subclass.is_some() {
        ends(ui, item.kind.as_deref().unwrap_or(""), item.subclass.as_deref().unwrap_or(""));
    }
    if let Some(w) = &item.weapon {
        ends(ui, w.damage.as_deref().unwrap_or(""), w.speed.as_deref().unwrap_or(""));
        if let Some(dps) = w.dps.as_deref() {
            line(ui, dps, Color32::WHITE);
        }
    }
    if let Some(armor) = item.armor.filter(|a| *a > 0) {
        line(ui, &tf("wow.armory.armor", &[("n", &armor.to_string())]), Color32::WHITE);
    }
    for s in &item.stats {
        line(ui, &s.text, Color32::from_rgb(s.color[0], s.color[1], s.color[2]));
    }
    for e in item.enchantments.iter().chain(&item.spells) {
        line(ui, e, SPELL_GREEN);
    }
    if let Some(dur) = item.durability.as_deref() {
        line(ui, dur, Color32::WHITE);
    }
    if let Some(req) = item.requirement.as_deref() {
        line(ui, req, Color32::WHITE);
    }
    if let Some(price) = &item.sell_price {
        let coins: Vec<(String, Color32)> = [(&price.gold, "g", ITEM_YELLOW), (&price.silver, "s", SILVER), (&price.copper, "c", COPPER)]
            .into_iter()
            .filter(|(v, _, _)| !v.is_empty() && v.as_str() != "0")
            .map(|(v, unit, c)| (format!("{v}{unit}"), c))
            .collect();
        if !coins.is_empty() {
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(egui::RichText::new(&price.header).font(font.clone()).color(Color32::WHITE));
                for (text, c) in coins {
                    ui.label(egui::RichText::new(text).font(font.clone()).color(c));
                }
            });
        }
    }
}

/// `url` filling `rect` like CSS `background-size: cover`, centred.
fn paint_cover(ui: &Ui, rect: Rect, url: &str, cr: CornerRadius) {
    match egui::Image::new(url).load_for_size(ui.ctx(), rect.size()) {
        Ok(egui::load::TexturePoll::Ready { texture }) if texture.size.x > 0.0 && texture.size.y > 0.0 => {
            let (iw, ih) = (texture.size.x, texture.size.y);
            let scale = (rect.width() / iw).max(rect.height() / ih);
            let (vw, vh) = (rect.width() / scale / iw, rect.height() / scale / ih);
            let uv = Rect::from_center_size(egui::pos2(0.5, 0.5), Vec2::new(vw, vh));
            egui::Image::from_texture(texture).uv(uv).corner_radius(cr).paint_at(ui, rect);
        }
        Ok(_) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)),
        Err(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(slot: &str, name: &str) -> ArmoryItem {
        ArmoryItem { slot: slot.into(), name: name.into(), ..Default::default() }
    }

    #[test]
    fn loose_rings_and_trinkets_take_the_first_free_slot() {
        let items = vec![
            item("FINGER_1", "a"),
            item("FINGER", "b"),
            item("TRINKET", "c"),
            item("TRINKET", "d"),
            item("TRINKET", "e"),
            item("HEAD", "h"),
            item("HEAD", "h2"),
        ];
        let s = slots(&items);
        assert_eq!(s["FINGER_1"].name, "a");
        assert_eq!(s["FINGER_2"].name, "b");
        assert_eq!((s["TRINKET_1"].name.as_str(), s["TRINKET_2"].name.as_str()), ("c", "d"));
        // No third trinket slot; a repeated slot keeps the first.
        assert_eq!(s["HEAD"].name, "h");
        assert_eq!(s.len(), 5);
    }

    #[test]
    fn rarity_colours_and_empty_icons_match_the_web() {
        assert_eq!(quality_color("epic"), Color32::from_rgb(0xA3, 0x35, 0xEE));
        assert_eq!(quality_color("whatever"), Color32::WHITE);
        assert_eq!(empty_icon_index("HEAD"), 0);
        assert_eq!(empty_icon_index("CHEST"), empty_icon_index("BACK"));
        assert_eq!(empty_icon_index("OFF_HAND"), 14);
    }
}
