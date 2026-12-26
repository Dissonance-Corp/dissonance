//! The game badge next to a voice seat and its pop-up card (the web's
//! `VoiceGameBadge.tsx`): the game's icon (our badge for World of
//! Warcraft, the icon the player's app sent, or a tile with the initial in the
//! game's colour), and on
//! hover a card beside the row with what is being played — for WoW, the
//! character, its level, class, race, zone, play time and when the game last
//! saved it. Also used by the profile (`GameIcon`, `game_color`).

use crate::icons;
use crate::theme;
use dissonance_core::models::PresenceGame;
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::sync::OnceLock;

/// Our badge for World of Warcraft, not the game's logo (shared with the web,
/// `frontend/scripts/make-wow-icons.mjs`).
const WOW_BADGE_PNG: &[u8] = include_bytes!("../../../../../frontend/src/images/wow_badge.png");

/// A WoW class as the web shows it (`WOW_CLASSES` in `wowCharacter.ts`).
pub struct WowClass {
    pub token: &'static str,
    /// The Portuguese name (the catalog has the others).
    label: &'static str,
    /// The class colour the game itself uses.
    pub color: Color32,
    pub icon: &'static str,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Keyed by the game's internal class name, the same in every language.
const WOW_CLASSES: &[WowClass] = &[
    WowClass { token: "WARRIOR", label: "Guerreiro", color: rgb(0xC79C6E), icon: icons::SWORD },
    WowClass { token: "PALADIN", label: "Paladino", color: rgb(0xF58CBA), icon: icons::SHIELD },
    WowClass { token: "HUNTER", label: "Caçador", color: rgb(0xABD473), icon: icons::CROSSHAIR },
    WowClass { token: "ROGUE", label: "Ladino", color: rgb(0xFFF569), icon: icons::SWORDS },
    WowClass { token: "PRIEST", label: "Sacerdote", color: rgb(0xFFFFFF), icon: icons::SPARKLES },
    WowClass { token: "SHAMAN", label: "Xamã", color: rgb(0x0070DE), icon: icons::ZAP },
    WowClass { token: "MAGE", label: "Mago", color: rgb(0x69CCF0), icon: icons::SPARKLES },
    WowClass { token: "WARLOCK", label: "Bruxo", color: rgb(0x9482C9), icon: icons::SKULL },
    WowClass { token: "DRUID", label: "Druida", color: rgb(0xFF7D0A), icon: icons::LEAF },
    WowClass { token: "DEATHKNIGHT", label: "Cavaleiro da Morte", color: rgb(0xC41F3B), icon: icons::SKULL },
    WowClass { token: "MONK", label: "Monge", color: rgb(0x00FF96), icon: icons::CAT },
    WowClass { token: "DEMONHUNTER", label: "Caçador de Demônios", color: rgb(0xA330C9), icon: icons::FLAME },
    WowClass { token: "EVOKER", label: "Evocador", color: rgb(0x33937F), icon: icons::FLAME },
];

pub fn wow_class(class_file: Option<&str>) -> Option<&'static WowClass> {
    let token = class_file?.to_uppercase();
    WOW_CLASSES.iter().find(|c| c.token == token)
}

/// The class name in the app's language (the table keeps the Portuguese one).
pub fn class_label(class_file: Option<&str>) -> Option<&'static str> {
    let class = wow_class(class_file)?;
    Some(crate::i18n::lookup(&format!("wow.class.{}", class.token)).unwrap_or(class.label))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Faction {
    Horde,
    Alliance,
}

const HORDE_RACES: &[&str] = &["ORC", "SCOURGE", "TAUREN", "TROLL", "BLOODELF", "GOBLIN", "NIGHTBORNE", "HIGHMOUNTAINTAUREN", "MAGHARORC", "ZANDALARITROLL", "VULPERA"];
const ALLIANCE_RACES: &[&str] = &["HUMAN", "DWARF", "NIGHTELF", "GNOME", "DRAENEI", "WORGEN", "VOIDELF", "LIGHTFORGEDDRAENEI", "DARKIRONDWARF", "KULTIRAN", "MECHAGNOME"];

/// The faction, from the race (same in every language) or, failing that,
/// the faction text (the web's `wowFaction`).
pub fn faction(race_file: Option<&str>, faction: Option<&str>) -> Option<Faction> {
    let race = race_file.unwrap_or("").to_uppercase();
    if HORDE_RACES.contains(&race.as_str()) {
        return Some(Faction::Horde);
    }
    if ALLIANCE_RACES.contains(&race.as_str()) {
        return Some(Faction::Alliance);
    }
    match faction.unwrap_or("").to_lowercase().as_str() {
        "horde" | "horda" => Some(Faction::Horde),
        "alliance" | "aliança" | "alianca" => Some(Faction::Alliance),
        _ => None,
    }
}

fn bytes_image(uri: &'static str, bytes: &'static [u8]) -> egui::ImageSource<'static> {
    egui::ImageSource::Bytes { uri: uri.into(), bytes: egui::load::Bytes::Static(bytes) }
}

/// The class's icon in a dark box, with a 1 px ring in the class colour (web
/// `WowClassIcon`).
pub fn paint_class_icon(ui: &Ui, r: Rect, class_file: &str) {
    let p = theme::pal();
    let cr = crate::theme::cr(6);
    match wow_class(Some(class_file)) {
        Some(class) => {
            ui.painter().rect_filled(r, cr, rgb(0x1B1D22));
            ui.painter().text(r.center(), Align2::CENTER_CENTER, class.icon, FontId::proportional((r.height() * 0.65).round()), class.color);
            ui.painter().rect_stroke(r, cr, Stroke::new(1.0_f32, class.color), egui::StrokeKind::Outside);
        }
        None => {
            ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::GAMEPAD_2, FontId::proportional(r.height()), p.text_muted);
        }
    }
}

/// Our crest for the Horde or the Alliance (web `WowFactionIcon`).
pub fn paint_faction_icon(ui: &Ui, r: Rect, which: Faction) {
    let (uri, bytes): (&'static str, &'static [u8]) = match which {
        Faction::Horde => ("bytes://wow/horde.png", include_bytes!("../../../../../frontend/src/images/faction_horde.png")),
        Faction::Alliance => ("bytes://wow/alliance.png", include_bytes!("../../../../../frontend/src/images/faction_alliance.png")),
    };
    egui::Image::new(bytes_image(uri, bytes)).corner_radius(crate::theme::cr(6)).paint_at(ui, r);
}

pub fn is_wow(game: &str) -> bool {
    game.to_lowercase().starts_with("world of warcraft")
}

/// The WoW badge as an image source.
pub fn wow_badge() -> egui::ImageSource<'static> {
    bytes_image("bytes://wow/badge.png", WOW_BADGE_PNG)
}

/// The colour of the WoW badge (the web's `useWowAccent`), read
/// once; the icon's own blue if it can't be read.
pub fn wow_accent() -> Color32 {
    static ACCENT: OnceLock<Color32> = OnceLock::new();
    *ACCENT.get_or_init(|| {
        image::load_from_memory(WOW_BADGE_PNG)
            .ok()
            .map(|img| image::imageops::resize(&img.to_rgba8(), 32, 32, image::imageops::FilterType::Triangle))
            .and_then(|small| accent_from_pixels(small.as_raw()))
            .unwrap_or(Color32::from_rgb(0x4F, 0xB3, 0xD9))
    })
}

/// The most present vivid colour of an icon's RGBA pixels, at a lightness
/// that reads on the dark card (the web's `accentFromPixels`).
fn accent_from_pixels(data: &[u8]) -> Option<Color32> {
    const BUCKETS: usize = 12;
    let mut sum = [[0.0f32; 4]; BUCKETS];
    for px in data.chunks_exact(4) {
        if px[3] < 200 {
            continue;
        }
        let (h, s, l) = to_hsl(px[0] as f32, px[1] as f32, px[2] as f32);
        if s < 0.3 || !(0.2..=0.85).contains(&l) {
            continue;
        }
        let w = s * (1.0 - (2.0 * l - 1.0).abs());
        let b = ((h / (360.0 / BUCKETS as f32)) as usize).min(BUCKETS - 1);
        for (i, v) in [px[0] as f32 * w, px[1] as f32 * w, px[2] as f32 * w, w].into_iter().enumerate() {
            sum[b][i] += v;
        }
    }
    let best = (0..BUCKETS).max_by(|a, b| sum[*a][3].total_cmp(&sum[*b][3]))?;
    let [r, g, b, w] = sum[best];
    if w == 0.0 {
        return None;
    }
    let (h, s, _) = to_hsl(r / w, g / w, b / w);
    Some(hsl(h, s.clamp(0.55, 0.85), 0.58))
}

fn to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let (r, g, b) = (r / 255.0, g / 255.0, b / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d == 0.0 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if max == r {
        ((g - b) / d) % 6.0
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    ((h * 60.0 + 360.0) % 360.0, s, l)
}

/// The game's colour: the badge's for WoW, else a stable hue from
/// the name (the web's `gameColor`: `hsl(h 70% 58%)`).
pub fn game_color(game: &str) -> Color32 {
    if is_wow(game) {
        return wow_accent();
    }
    let mut h: u32 = 0;
    for ch in game.chars() {
        h = (h.wrapping_mul(31).wrapping_add(ch as u32)) % 360;
    }
    hsl(h as f32, 0.70, 0.58)
}

fn hsl(h: f32, s: f32, l: f32) -> Color32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color32::from_rgb(((r + m) * 255.0).round() as u8, ((g + m) * 255.0).round() as u8, ((b + m) * 255.0).round() as u8)
}

/// "menos de 1 min" / "42 min" / "2 h 5 min", like the web's
/// `formatPlayTime`.
fn play_time(since: Option<i64>) -> Option<String> {
    let since = since?;
    let minutes = ((chrono::Utc::now().timestamp() - since).max(0)) / 60;
    Some(match (minutes / 60, minutes % 60) {
        (0, 0) => crate::i18n::t("game.lessThanMinute").to_string(),
        (0, m) => crate::i18n::tf("game.minutes", &[("m", &m.to_string())]),
        (h, 0) => crate::i18n::tf("game.hours", &[("h", &h.to_string())]),
        (h, m) => crate::i18n::tf("game.hoursMinutes", &[("h", &h.to_string()), ("m", &m.to_string())]),
    })
}

/// "Atualizado há 12 min" / "Atualizado agora" (the web's
/// `formatUpdatedAgo`): when the game last saved the character.
pub fn updated_ago(at: Option<i64>) -> Option<String> {
    let at = at.filter(|a| *a > 0)?;
    let minutes = ((chrono::Utc::now().timestamp() - at).max(0)) / 60;
    if minutes < 1 {
        return Some(crate::i18n::t("wow.updatedNow").to_string());
    }
    let hours = minutes / 60;
    let ago = if hours == 0 {
        crate::i18n::tf("game.minutes", &[("m", &minutes.to_string())])
    } else if hours < 24 {
        crate::i18n::tf("game.hours", &[("h", &hours.to_string())])
    } else {
        crate::i18n::tf("wow.days", &[("d", &(hours / 24).to_string())])
    };
    Some(crate::i18n::tf("wow.updatedAgo", &[("ago", &ago)]))
}

/// A wash of colour over `rect`, inside its rounded corners: `f(u, v)`
/// (0..1 across the rect) gives the premultiplied colour laid on top. Built
/// as a mesh of vertex colours, which blend like CSS gradients and don't
/// band (a texture would, at these faint opacities).
pub fn wash(rect: Rect, cr: CornerRadius, f: impl Fn(f32, f32) -> Color32) -> egui::Shape {
    let (w, h) = (rect.width(), rect.height());
    let radius = |c: u8| (c as f32).min(w / 2.0).min(h / 2.0);
    let (nw, ne, sw, se) = (radius(cr.nw), radius(cr.ne), radius(cr.sw), radius(cr.se));
    // How far in the edge is at `d` from the top (or bottom) under a corner of radius `r`.
    let inset = |r: f32, d: f32| if d < r { r - (r * r - (r - d).powi(2)).max(0.0).sqrt() } else { 0.0 };
    let (top_r, bottom_r) = (nw.max(ne), sw.max(se));
    let mut ys = Vec::new();
    let mut y = 0.0;
    while y < h {
        ys.push(y);
        // 1 px rows along the corners' curves, 4 px elsewhere.
        y += if y < top_r || y + 4.0 > h - bottom_r { 1.0 } else { 4.0 };
    }
    ys.push(h);
    const COLS: u32 = 32;
    let mut mesh = egui::Mesh::default();
    for (row, &y) in ys.iter().enumerate() {
        let left = inset(nw, y).max(inset(sw, h - y));
        let right = inset(ne, y).max(inset(se, h - y));
        for c in 0..=COLS {
            let x = left + (w - left - right) * c as f32 / COLS as f32;
            mesh.colored_vertex(rect.min + Vec2::new(x, y), f(x / w, y / h));
        }
        if row > 0 {
            let (a, b) = ((row as u32 - 1) * (COLS + 1), row as u32 * (COLS + 1));
            for c in 0..COLS {
                mesh.add_triangle(a + c, a + c + 1, b + c);
                mesh.add_triangle(a + c + 1, b + c + 1, b + c);
            }
        }
    }
    egui::Shape::mesh(mesh)
}

/// The game's square tile (web `GameTile`): a radial gradient of its colour
/// (lighter at 35%/30%, darker at the edge), a lighter inner ring and the
/// initial with a soft shadow.
fn tile(ui: &Ui, r: Rect, game: &str, radius: f32) {
    let color = game_color(game);
    let cr = CornerRadius::same(radius.round() as u8);
    ui.painter().rect_filled(r, cr, color);
    // `radial-gradient(circle at 35% 30%, color+25% white, color 55%, color+35% black)`;
    // the circle reaches the farthest corner (0.955 of the side).
    ui.painter().add(wash(r, cr, |u, v| {
        let d = ((u - 0.35).powi(2) + (v - 0.30).powi(2)).sqrt() / 0.955;
        if d < 0.55 {
            Color32::from_white_alpha((0.25 * (1.0 - d / 0.55) * 255.0) as u8)
        } else {
            Color32::from_black_alpha((0.35 * ((d - 0.55) / 0.45).min(1.0) * 255.0) as u8)
        }
    }));
    let ring = if r.height() > 24.0 { 2.0_f32 } else { 1.0 };
    ui.painter().rect_stroke(r, cr, Stroke::new(ring, color.lerp_to_gamma(Color32::WHITE, 0.4)), egui::StrokeKind::Inside);
    let initial = game.trim().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
    let font = theme::strong_font((r.height() * 0.5).round());
    ui.painter().text(r.center() + Vec2::new(0.0, 1.0), Align2::CENTER_CENTER, &initial, font.clone(), Color32::from_black_alpha(115));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, initial, font, Color32::WHITE);
}

/// A game's pictures (web: `gameIconUrl`, `steamHeaderUrl`), once loaded.
#[derive(Default, Clone)]
pub struct Art {
    /// The icon the player's app sent (the game's executable icon).
    pub icon: Option<egui::TextureHandle>,
    /// The game's Steam cover (460×215).
    pub cover: Option<egui::TextureHandle>,
}

/// The game's icon (web `GameIcon`): the WoW: Forever icon for WoW; for
/// other games the icon the player's app sent, or a tile with the initial.
pub fn icon(ui: &Ui, r: Rect, game: &str, radius: f32, sent: Option<&egui::TextureHandle>) {
    if is_wow(game) {
        egui::Image::new(wow_badge()).fit_to_exact_size(r.size()).paint_at(ui, r);
    } else if let Some(tex) = sent {
        egui::Image::from_texture((tex.id(), r.size()))
            .corner_radius(CornerRadius::same(radius.round() as u8))
            .paint_at(ui, r);
    } else {
        tile(ui, r, game, radius);
    }
}

/// The 18 px badge, left edge at `at`; hovering it opens the card beside the
/// whole row (`row_right`), so it never covers what follows the icon.
pub fn badge(ui: &Ui, at: Pos2, row_right: f32, game: &PresenceGame, id_salt: &str, art: &Art) {
    let r = Rect::from_min_size(Pos2::new(at.x, at.y - 9.0), Vec2::splat(18.0));
    icon(ui, r, &game.game, 5.0, art.icon.as_ref());
    let resp = ui.interact(r, ui.id().with(("game_badge", id_salt)), Sense::hover());
    if resp.hovered() {
        let anchor = Pos2::new(row_right.max(r.right()) + 12.0, r.center().y);
        egui::Area::new(ui.id().with(("game_card", id_salt)))
            .order(egui::Order::Tooltip)
            .fixed_pos(anchor)
            .pivot(Align2::LEFT_CENTER)
            .interactable(false)
            .constrain(true)
            .show(ui.ctx(), |ui| card(ui, game, art));
    }
}

/// Uppercase text with letter spacing (the web's `tracking-[…em]` eyebrows),
/// cut with "…" at `max_w`.
pub fn tracked(ui: &Ui, text: &str, font: FontId, color: Color32, tracking_em: f32, max_w: f32) -> std::sync::Arc<egui::Galley> {
    let spacing = font.size * tracking_em;
    let mut job = egui::text::LayoutJob::single_section(
        text.to_uppercase(),
        egui::TextFormat { font_id: font, color, extra_letter_spacing: spacing, ..Default::default() },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    ui.fonts(|f| f.layout_job(job))
}

const CARD_W: f32 = 280.0;

/// The card (web `GameCard`): a Steam game's cover on top; "JOGANDO {GAME}"
/// in the game's colour over a glow from the top right (no glow under a
/// cover), the character (or the game), level, class and race, the game's
/// icon in the corner; then zone and play time pills and, for WoW, when the
/// game last saved the character.
pub fn card(ui: &mut Ui, g: &PresenceGame, art: &Art) {
    let p = theme::pal();
    let color = game_color(&g.game);
    let frame = egui::Frame::NONE
        .fill(p.column)
        .corner_radius(crate::theme::cr(14))
        .shadow(egui::Shadow { offset: [0, 16], blur: 40, spread: 0, color: Color32::from_black_alpha(140) });
    let shown = frame.show(ui, |ui| {
        ui.set_width(CARD_W);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        if let Some(cover) = &art.cover {
            // `aspect-[460/215]`, fading into the card at the bottom.
            let (r, _) = ui.allocate_exact_size(Vec2::new(CARD_W, (CARD_W * 215.0 / 460.0).round()), Sense::hover());
            egui::Image::from_texture((cover.id(), r.size()))
                .corner_radius(CornerRadius { nw: 14, ne: 14, sw: 0, se: 0 })
                .paint_at(ui, r);
            let fade = Rect::from_min_max(Pos2::new(r.left(), r.center().y), r.max);
            ui.painter().add(wash(fade, CornerRadius::ZERO, |_, v| p.column.gamma_multiply(v)));
        }
        let top = ui.cursor().min;
        let cover = art.cover.is_some();
        // The glow goes under the header, sized once the header is laid out.
        let glow = ui.painter().add(egui::Shape::Noop);
        let text_w = CARD_W - 24.0 - 48.0;
        let at = |ui: &mut Ui, galley: std::sync::Arc<egui::Galley>, color: Color32| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(CARD_W, galley.size().y), Sense::hover());
            ui.painter().galley(Pos2::new(rect.left() + 12.0, rect.top()), galley, color);
        };

        ui.add_space(14.0);
        let title = tracked(ui, &crate::i18n::tf("game.playing", &[("game", &g.game)]), theme::strong_font(10.0), color, 0.08, text_w);
        at(ui, title, color);
        ui.add_space(6.0);
        let name = g.name.clone().unwrap_or_else(|| g.game.clone());
        let name = crate::widgets::elided(ui, &name, theme::strong_font(20.0), p.text, text_w);
        at(ui, name, p.text);
        let class_race = [class_label(g.class_file.as_deref()).map(str::to_string), g.race.clone()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        let subtitle = [g.level.map(|l| crate::i18n::tf("game.level", &[("n", &l.to_string())])), (!class_race.is_empty()).then_some(class_race)]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
        if !subtitle.is_empty() {
            ui.add_space(2.0);
            let sub = crate::widgets::elided(ui, &subtitle, FontId::proportional(12.0), p.text_muted, CARD_W - 24.0);
            at(ui, sub, p.text_muted);
        }
        ui.add_space(12.0);
        let header = Rect::from_min_max(top, Pos2::new(top.x + CARD_W, ui.cursor().min.y));

        // `radial-gradient(120% 90% at 100% 0%, color 25%, transparent 60%)`.
        let shape = wash(header, CornerRadius { nw: 14, ne: 14, sw: 0, se: 0 }, |u, v| {
            let d = (((1.0 - u) / 1.2).powi(2) + (v / 0.9).powi(2)).sqrt();
            color.gamma_multiply((0.25 * (1.0 - d / 0.6)).max(0.0))
        });
        if !cover {
            ui.painter().set(glow, shape);
        }
        icon(
            ui,
            Rect::from_min_size(Pos2::new(header.right() - 12.0 - 36.0, top.y + 12.0), Vec2::splat(36.0)),
            &g.game,
            10.0,
            art.icon.as_ref(),
        );

        // Zone and play time, as small bordered pills.
        let time = play_time(g.since);
        if g.zone.is_some() || time.is_some() {
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.spacing_mut().item_spacing.x = 6.0;
                // The time pill keeps its width; the zone gets what is left.
                let time_w = time.as_ref().map(|t| pill_width(ui, t) + 6.0).unwrap_or(0.0);
                if let Some(zone) = &g.zone {
                    pill(ui, icons::MAP_PIN, p.accent, zone, CARD_W - 24.0 - time_w);
                }
                if let Some(time) = &time {
                    pill(ui, icons::CLOCK, p.text_faint, time, CARD_W - 24.0);
                }
            });
            ui.add_space(12.0);
        }

        // Level and map come from the game's last save (/reload or logout).
        let updated = if is_wow(&g.game) { updated_ago(g.updated_at) } else { None };
        if let Some(updated) = updated {
            let (line, _) = ui.allocate_exact_size(Vec2::new(CARD_W, 1.0), Sense::hover());
            ui.painter().hline(line.x_range(), line.center().y, Stroke::new(1.0_f32, p.line));
            ui.add_space(8.0);
            let mut job = egui::text::LayoutJob::default();
            let font = FontId::proportional(10.5);
            job.append(&updated, 0.0, egui::TextFormat { font_id: theme::strong_font(10.5), color: p.text_muted, ..Default::default() });
            job.append(
                &format!(" · {}", crate::i18n::t("wow.updatedHint")),
                0.0,
                egui::TextFormat { font_id: font, color: p.text_faint, ..Default::default() },
            );
            job.wrap.max_width = CARD_W - 24.0 - 18.0;
            let galley = ui.fonts(|f| f.layout_job(job));
            let (rect, _) = ui.allocate_exact_size(Vec2::new(CARD_W, galley.size().y), Sense::hover());
            ui.painter().text(
                Pos2::new(rect.left() + 12.0, rect.top() + 1.0),
                Align2::LEFT_TOP,
                icons::HISTORY,
                FontId::proportional(12.0),
                p.text_faint,
            );
            ui.painter().galley(Pos2::new(rect.left() + 12.0 + 18.0, rect.top()), galley, p.text_faint);
            ui.add_space(8.0);
        }
    });
    // The border over the glow (the frame's own would sit under it).
    ui.painter().rect_stroke(shown.response.rect, crate::theme::cr(14), Stroke::new(1.0_f32, p.surface), egui::StrokeKind::Inside);
}

/// A pill's natural width: padding, icon, gap, text.
fn pill_width(ui: &Ui, text: &str) -> f32 {
    ui.painter().layout_no_wrap(text.to_string(), theme::strong_font(11.5), Color32::WHITE).size().x + 10.0 + 13.0 + 6.0 + 10.0
}

/// A 28 px bordered pill with an icon and a short text (web: `h-7 rounded-lg`).
fn pill(ui: &mut Ui, icon: &str, icon_color: Color32, text: &str, max_w: f32) {
    let p = theme::pal();
    let font = theme::strong_font(11.5);
    let w = pill_width(ui, text).min(max_w);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::hover());
    ui.painter().rect(rect, crate::theme::cr(8), p.main_bg, Stroke::new(1.0_f32, p.line), egui::StrokeKind::Inside);
    ui.painter().text(
        Pos2::new(rect.left() + 10.0 + 6.5, rect.center().y),
        Align2::CENTER_CENTER,
        icon,
        FontId::proportional(13.0),
        icon_color,
    );
    let text = crate::widgets::elided(ui, text, font, p.text, rect.width() - 39.0);
    ui.painter().galley(Pos2::new(rect.left() + 10.0 + 13.0 + 6.0, rect.center().y - text.size().y / 2.0), text, p.text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_labels_and_colors() {
        let _turn = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        crate::i18n::set_language("pt-BR");
        assert_eq!(class_label(Some("WARRIOR")), Some("Guerreiro"));
        assert_eq!(class_label(Some("warrior")), Some("Guerreiro"));
        assert_eq!(class_label(Some("UNKNOWN")), None);
        assert_eq!(class_label(None), None);
        assert!(is_wow("World of Warcraft Classic"));
        assert!(!is_wow("Stardew Valley"));
        // Same name, same colour; WoW takes the icon's colour.
        assert_eq!(game_color("Stardew Valley"), game_color("Stardew Valley"));
        assert_eq!(game_color("World of Warcraft"), wow_accent());
    }

    #[test]
    fn factions_and_classes() {
        assert_eq!(faction(Some("Scourge"), None), Some(Faction::Horde));
        assert_eq!(faction(Some("NightElf"), Some("Horde")), Some(Faction::Alliance));
        assert_eq!(faction(None, Some("Aliança")), Some(Faction::Alliance));
        assert_eq!(faction(Some(""), Some("")), None);
        assert!(wow_class(Some("monk")).is_some_and(|c| c.icon == icons::CAT));
    }

    #[test]
    fn profile_games_carry_the_character() {
        let g: dissonance_core::models::GameStat = serde_json::from_str(
            r#"{"name":"World of Warcraft","totalSeconds":44640,"character":{"name":"Merma","classFile":"WARRIOR","level":13,"race":"Morto-vivo","raceFile":"Scourge","zone":"Clareiras de Tirisfal","at":1793980308}}"#,
        )
        .unwrap();
        let c = g.character.unwrap();
        assert_eq!((c.name.as_str(), c.level, c.class_file.as_str()), ("Merma", 13, "WARRIOR"));
        assert_eq!(c.race_file.as_deref(), Some("Scourge"));
        assert_eq!(c.at, Some(1793980308));
    }

    #[test]
    fn wow_accent_is_read_from_the_icon() {
        // A vivid colour, not the fallback grey/none, at the web's lightness.
        let a = wow_accent();
        let (_, s, l) = to_hsl(a.r() as f32, a.g() as f32, a.b() as f32);
        assert!(s > 0.5, "{a:?}");
        assert!((l - 0.58).abs() < 0.02, "{a:?}");
        // Greys have no accent.
        assert_eq!(accent_from_pixels(&[128, 128, 128, 255].repeat(16)), None);
    }

    #[test]
    fn play_time_reads_like_the_web() {
        let _turn = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        crate::i18n::set_language("pt-BR");
        let now = chrono::Utc::now().timestamp();
        assert_eq!(play_time(Some(now)).as_deref(), Some("menos de 1 min"));
        assert_eq!(play_time(Some(now - 5 * 60)).as_deref(), Some("5 min"));
        assert_eq!(play_time(Some(now - 60 * 60)).as_deref(), Some("1 h"));
        assert_eq!(play_time(Some(now - 125 * 60)).as_deref(), Some("2 h 5 min"));
        assert_eq!(play_time(None), None);
        assert_eq!(updated_ago(Some(now - 12 * 60)).as_deref(), Some("Atualizado há 12 min"));
        assert_eq!(updated_ago(Some(now - 3 * 3600 - 600)).as_deref(), Some("Atualizado há 3 h"));
        assert_eq!(updated_ago(Some(now - 2 * 86_400)).as_deref(), Some("Atualizado há 2 d"));
        assert_eq!(updated_ago(None), None);
    }
}
