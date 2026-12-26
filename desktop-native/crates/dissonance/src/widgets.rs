//! Shared building blocks for every screen: avatars, icon buttons, sidebar
//! rows, badges and section labels. Sizes follow the web client (Tailwind
//! spacing translated to px) so both clients feel like one product.

use crate::icons;
use crate::theme;
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2, Widget,
};

/// Repaints in `every` from now, for an animation's next step ("33 ms" = 30 frames a
/// second). egui's `request_repaint_after` takes a frame's predicted time (1/60 s) off the
/// delay, so 33 ms there came out as ~16 ms: everything meant to move at 30 frames a
/// second ran at 60, a call included (a game in front then shared the GPU with it).
pub fn repaint_in(ctx: &egui::Context, every: std::time::Duration) {
    let predicted = ctx.input(|i| i.predicted_dt).max(0.0);
    ctx.request_repaint_after(every + std::time::Duration::from_secs_f32(predicted));
}

/// While the window isn't in front (a game is, say), a decoration that moves (bars for who
/// is talking, my own share's preview) steps this often instead of 30 times a second.
pub const BACKGROUND_STEP: std::time::Duration = std::time::Duration::from_millis(250);

/// Repaints for a decoration that moves: in `every` with the window in front, every
/// [`BACKGROUND_STEP`] behind another one. What people watch (someone's video) uses
/// [`repaint_in`].
pub fn repaint_ambient(ctx: &egui::Context, every: std::time::Duration) {
    let front = ctx.input(|i| i.viewport().focused != Some(false));
    repaint_in(ctx, if front { every } else { every.max(BACKGROUND_STEP) });
}

/// Avatar colors for people without a picture (stable per user id).
const AVATAR_COLORS: [u32; 8] = [
    0x7667F5, 0x35C98A, 0xF4B942, 0xF04747, 0x28A9F5, 0xE667C8, 0xF2884B, 0x4FB8B0,
];

pub fn avatar_color(seed: &str) -> Color32 {
    // FNV-1a: tiny, stable across runs and platforms.
    let mut h: u32 = 0x811C9DC5;
    for b in seed.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x01000193);
    }
    let c = AVATAR_COLORS[(h as usize) % AVATAR_COLORS.len()];
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub fn initials(name: &str) -> String {
    let out: String = name
        .split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .collect::<String>()
        .to_uppercase();
    if out.is_empty() { "?".into() } else { out }
}

/// Absolute URL for server-relative paths (`/uploads/…`).
pub fn resolve_url(base: Option<&str>, url: &str) -> String {
    if url.starts_with("http://") || url.starts_with("https://") {
        return url.to_string();
    }
    match base {
        Some(b) => format!("{}/{}", b.trim_end_matches('/'), url.trim_start_matches('/')),
        None => url.to_string(),
    }
}

pub fn status_color(status: Option<&str>) -> Color32 {
    match status {
        Some("online") => theme::green(),
        Some("away") | Some("idle") => theme::yellow(),
        Some("dnd") => theme::dnd(),
        _ => theme::gray(),
    }
}

/// Paints `url` into `rect` using `object-cover` (aspect fill with centered crop) and `cr` corner radius.
/// False while it is still coming (or couldn't load): nothing was painted.
pub fn paint_cover(ui: &Ui, rect: Rect, url: &str, cr: impl Into<CornerRadius>) -> bool {
    let cr = cr.into();
    // Under the pictures' memory budget, like those in the chat.
    crate::image_budget::touch(ui.ctx(), url, rect);
    match egui::Image::new(url).load_for_size(ui.ctx(), rect.size()) {
        Ok(egui::load::TexturePoll::Ready { texture }) if texture.size.x > 0.0 && texture.size.y > 0.0 => {
            let (iw, ih) = (texture.size.x, texture.size.y);
            let scale = (rect.width() / iw).max(rect.height() / ih);
            let (vw, vh) = (rect.width() / scale / iw, rect.height() / scale / ih);
            let uv = Rect::from_center_size(egui::pos2(0.5, 0.5), Vec2::new(vw, vh));
            egui::Image::from_texture(texture)
                .uv(uv)
                .corner_radius(cr)
                .show_loading_spinner(false)
                .paint_at(ui, rect);
            true
        }
        Ok(_) => {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            false
        }
        Err(_) => false,
    }
}

/// [`paint_cover`] for a person's or a server's photo: one that moves stands still, and plays
/// while `playing` (they talk) or with the pointer over it, like the web's `PersonImage`.
pub fn paint_photo(ui: &Ui, rect: Rect, url: &str, cr: impl Into<CornerRadius>, playing: bool) -> bool {
    let cr = cr.into();
    let Some(still) = crate::image_loader::still(url) else { return paint_cover(ui, rect, url, cr) };
    if playing || ui.rect_contains_pointer(rect) {
        // Until it is ready to play, the still one.
        let moving = crate::image_loader::playable(url);
        if matches!(egui::Image::new(moving.as_ref()).load_for_size(ui.ctx(), rect.size()), Ok(egui::load::TexturePoll::Ready { .. })) {
            return paint_cover(ui, rect, &moving, cr);
        }
    }
    paint_cover(ui, rect, &still, cr)
}

// ---------------------------------------------------------------------------
// Avatar
// ---------------------------------------------------------------------------

pub struct Avatar<'a> {
    name: &'a str,
    seed: &'a str,
    url: Option<String>,
    size: f32,
    status: Option<Color32>,
    /// Color behind the avatar: the status dot is cut out of it.
    cutout: Color32,
    /// Playing a soundboard sound (accent ring).
    sound: bool,
    /// A photo that moves plays (the person is talking, or it is the subject).
    playing: bool,
    /// Rounded square instead of a circle (the redesigned lists).
    square: bool,
    /// Status mark as a phone (on a phone or tablet).
    mobile: bool,
    /// Without a picture: this icon on the accent instead of the initials (a group DM).
    glyph: Option<&'a str>,
}

impl<'a> Avatar<'a> {
    pub fn new(name: &'a str, seed: &'a str, size: f32) -> Self {
        Self {
            name,
            seed,
            url: None,
            size,
            status: None,
            cutout: theme::panel_bg(),
            sound: false,
            playing: false,
            // The web's photos are rounded squares everywhere.
            square: true,
            mobile: false,
            glyph: None,
        }
    }

    /// Picture URL, already absolute (see [`resolve_url`]).
    /// Without a picture, show this icon on the accent instead of initials.
    pub fn glyph(mut self, icon: &'a str) -> Self {
        self.glyph = Some(icon);
        self
    }

    pub fn url(mut self, url: Option<String>) -> Self {
        self.url = url.filter(|u| !u.is_empty());
        self
    }

    pub fn status(mut self, color: Color32, cutout: Color32) -> Self {
        self.status = Some(color);
        self.cutout = cutout;
        self
    }

    pub fn sound(mut self, on: bool) -> Self {
        self.sound = on;
        self
    }

    /// A photo that moves plays: the person is talking, or it is the subject.
    pub fn playing(mut self, on: bool) -> Self {
        self.playing = on;
        self
    }

    pub fn square(mut self) -> Self {
        self.square = true;
        self
    }

    /// A round photo (the web's `rounded-full`, e.g. the profile's mini avatars).
    pub fn circle(mut self) -> Self {
        self.square = false;
        self
    }

    /// On a phone or tablet: the status mark is a phone (see [`paint_status`]).
    pub fn mobile(mut self, on: bool) -> Self {
        self.mobile = on;
        self
    }



    pub fn paint_at(&self, ui: &Ui, rect: Rect) {
        let painter = ui.painter();
        let c = rect.center();
        let r = rect.width() / 2.0;
        // rounded-md on 24 px, scaling with the size.
        let fantasy = theme::pal().fantasy;
        let frost = theme::pal().frost;
        let parchment = theme::pal().parchment;
        let corner = if self.square && !fantasy && !frost && !parchment { (rect.width() * 0.25).round() } else { r };
        let cr = CornerRadius::same(corner.min(255.0) as u8);
        // The color and initials only without the photo (until it arrives, or when there is
        // none): under a photo they showed through it wherever it is see-through, and in a
        // faded message (sending, failed) the letter was plain to see.
        let photo = self.url.as_ref().is_some_and(|url| paint_photo(ui, rect, url.as_str(), cr, self.playing));
        if !photo {
            let (fill, text, font) = match self.glyph {
                Some(icon) => (theme::accent(), icon.to_string(), FontId::proportional((self.size * 0.5).max(10.0))),
                None => (avatar_color(self.seed), initials(self.name), theme::strong_font((self.size * 0.38).max(9.0))),
            };
            painter.rect_filled(rect, cr, fill);
            painter.text(c, Align2::CENTER_CENTER, text, font, Color32::WHITE);
        }
        let ring = |gap: f32, color: Color32| {
            let stroke = Stroke::new(2.0_f32, color);
            if self.square {
                painter.rect_stroke(rect.expand(gap), CornerRadius::same((corner + gap) as u8), stroke, StrokeKind::Middle);
            } else {
                painter.circle_stroke(c, r + gap, stroke);
            }
        };
        if self.sound {
            ring(1.0, theme::accent());
        }
        // Frost: a spiked iron ring.
        if frost && rect.width() >= 24.0 {
            crate::frost::ring(ui, rect);
        }
        // Parchment: a gold ring.
        if parchment && rect.width() >= 20.0 {
            crate::parchment::ring(ui, rect);
        }
        // Fantasy: a gold ring, with a dark one outside it.
        if fantasy && rect.width() >= 20.0 {
            painter.circle_stroke(c, r + 1.0, Stroke::new(2.0_f32, theme::GOLD));
            painter.circle_stroke(c, r + 3.0, Stroke::new(1.5_f32, Color32::from_rgb(0x2A, 0x1D, 0x10)));
        }
        if let Some(color) = self.status {
            paint_status(ui, rect, color, self.cutout, self.mobile);
        }
    }
}

/// The presence mark on a photo's bottom-right corner (web `StatusBadge`):
/// a rounded square in the status color, cut out of the background by a
/// border of `cutout`. Sized by the photo like the web's sm/md/lg/xl.
/// `mobile` (on a phone or tablet) draws a small phone in the status color
/// instead, like the web's `PHONE_SIZES`.
pub fn paint_status(ui: &Ui, photo: Rect, color: Color32, cutout: Color32, mobile: bool) {
    if mobile {
        paint_phone(ui, photo, color, cutout);
        return;
    }
    // (outer size, corner radius, border, offset past the corner)
    let (size, radius, border, out) = match photo.width() {
        w if w <= 32.0 => (12.0, 4.0, 2.0, 2.0),
        w if w <= 48.0 => (14.0, 5.0, 3.0, 4.0),
        w if w <= 80.0 => (20.0, 7.0, 3.0, 4.0),
        _ => (24.0, 8.0, 5.0, 4.0),
    };
    let outer = Rect::from_min_size(photo.right_bottom() + Vec2::splat(out - size), Vec2::splat(size));
    ui.painter().rect_filled(outer, CornerRadius::same(radius as u8), cutout);
    let inner = outer.shrink(border);
    ui.painter().rect_filled(inner, CornerRadius::same((radius - border / 2.0).max(1.0) as u8), color);
}

/// The web `StatusBadge`'s phone: a box of `cutout` past the photo's corner
/// holding the 10×16 phone outline (and its home button) in `color`.
fn paint_phone(ui: &Ui, photo: Rect, color: Color32, cutout: Color32) {
    // (width, height, corner radius, padding, past the right, past the bottom)
    let (w, h, radius, pad, right, bottom) = match photo.width() {
        x if x <= 32.0 => (12.0, 16.0, 4.0, 1.0, 4.0, 4.0),
        x if x <= 48.0 => (14.0, 18.0, 5.0, 2.0, 4.0, 6.0),
        x if x <= 80.0 => (20.0, 24.0, 7.0, 2.0, 6.0, 6.0),
        _ => (24.0, 32.0, 8.0, 4.0, 6.0, 6.0),
    };
    let painter = ui.painter();
    let outer = Rect::from_min_size(photo.right_bottom() + Vec2::new(right - w, bottom - h), Vec2::new(w, h));
    painter.rect_filled(outer, CornerRadius::same(radius as u8), cutout);
    // The SVG's viewBox, fitted (and centered) in the padded box.
    let content = outer.shrink(pad);
    let k = (content.width() / 10.0).min(content.height() / 16.0);
    let origin = content.center() - Vec2::new(5.0, 8.0) * k;
    let at = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(origin + Vec2::new(x, y) * k, Vec2::new(w, h) * k);
    let round = |r: f32| CornerRadius::same((r * k).round().max(1.0) as u8);
    painter.rect_stroke(at(1.25, 1.25, 7.5, 13.5), round(2.2), Stroke::new(2.5 * k, color), StrokeKind::Middle);
    painter.rect_filled(at(3.6, 11.2, 2.8, 1.6), round(0.8), color);
}

impl Widget for Avatar<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(self.size), Sense::hover());
        if ui.is_rect_visible(rect) {
            self.paint_at(ui, rect);
        }
        resp
    }
}

// ---------------------------------------------------------------------------
// Icon button
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Normal,
    /// Toggled on (accent tint).
    Active,
    /// Destructive action (red fill on hover).
    Danger,
    /// Destructive but secondary (web `text-muted hover:text-danger`): grey,
    /// red glyph on hover.
    QuietDanger,
    /// Positive action (green fill).
    Go,
}

pub struct IconButton<'a> {
    icon: &'a str,
    tip: &'a str,
    size: f32,
    glyph: f32,
    tone: Tone,
    filled: bool,
    /// The call bar's keys: rounded square, solid red when something is
    /// off (muted, sharing), solid accent when on.
    key: bool,
}

impl<'a> IconButton<'a> {
    pub fn new(icon: &'a str, tip: &'a str) -> Self {
        Self { icon, tip, size: 32.0, glyph: 18.0, tone: Tone::Normal, filled: false, key: false }
    }

    /// A key of the call bar (web "Palco": 44 px, radius 12).
    pub fn key(mut self) -> Self {
        self.key = true;
        self.filled = true;
        self.size = 44.0;
        self.glyph = 20.0;
        self
    }

    pub fn size(mut self, size: f32, glyph: f32) -> Self {
        self.size = size;
        self.glyph = glyph;
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Always show a background (call controls), not only on hover.
    pub fn filled(mut self) -> Self {
        self.filled = true;
        self
    }
}

impl Widget for IconButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(self.size), Sense::click());
        if ui.is_rect_visible(rect) {
            let hovered = resp.hovered();
            let p = theme::pal();
            let (bg, fg) = if self.key {
                let (bg, fg) = match self.tone {
                    Tone::Danger => (if hovered { p.red_hover } else { p.red }, Color32::WHITE),
                    Tone::Active | Tone::Go => (if hovered { p.accent_hover } else { p.accent }, p.accent_text),
                    Tone::Normal | Tone::QuietDanger => (if hovered { p.input_bg } else { p.surface }, if hovered { p.text } else { p.text_muted }),
                };
                (Some(bg), fg)
            } else {
                match self.tone {
                Tone::Normal => (
                    if hovered { Some(p.hover_bg) } else if self.filled { Some(p.input_bg) } else { None },
                    if hovered { p.text } else { p.text_muted },
                ),
                Tone::Active => (
                    Some(if hovered { p.accent_hover } else { p.accent }),
                    p.accent_text,
                ),
                Tone::Danger => (
                    if hovered { Some(p.red_hover) } else if self.filled { Some(p.red) } else { None },
                    if hovered || self.filled { Color32::WHITE } else { p.red },
                ),
                Tone::QuietDanger => (if hovered { Some(p.main_bg) } else { None }, if hovered { p.red } else { p.text_muted }),
                Tone::Go => (Some(if hovered { theme::shade(p.green, 0.88) } else { p.green }), Color32::WHITE),
                }
            };
            let radius = if self.key { 12.0 } else if self.filled { self.size / 2.0 } else { 6.0 };
            if let Some(bg) = bg {
                ui.painter().rect_filled(rect, CornerRadius::same(radius as u8), bg);
            }
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                self.icon,
                FontId::proportional(self.glyph),
                fg,
            );
        }
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        if self.tip.is_empty() { resp } else { resp.tip(self.tip) }
    }
}

// ---------------------------------------------------------------------------
// Sidebar rows
// ---------------------------------------------------------------------------

/// Leading visual of a [`NavRow`].
pub enum Lead<'a> {
    None,
    Icon(&'a str),
    Avatar(Avatar<'a>),
}

/// One clickable line in a sidebar (channel, DM, settings section).
/// Returns the row response and the rect left free on the right for
/// trailing controls, which callers `ui.put` after the row so they win
/// the hover.
pub struct NavRow<'a> {
    lead: Lead<'a>,
    label: &'a str,
    sub: Option<&'a str>,
    selected: bool,
    unread: bool,
    badge: u64,
    height: f32,
    trailing: f32,
    radius: u8,
}

impl<'a> NavRow<'a> {
    pub fn new(label: &'a str) -> Self {
        Self { lead: Lead::None, label, sub: None, selected: false, unread: false, badge: 0, height: 34.0, trailing: 0.0, radius: 6 }
    }

    /// Corner radius of the hover/selected fill (6; DM rows use 12).
    pub fn radius(mut self, r: u8) -> Self {
        self.radius = r;
        self
    }

    pub fn lead(mut self, lead: Lead<'a>) -> Self {
        self.lead = lead;
        self
    }

    pub fn sub(mut self, sub: Option<&'a str>) -> Self {
        self.sub = sub.filter(|s| !s.is_empty());
        self
    }

    pub fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }

    pub fn unread(mut self, on: bool) -> Self {
        self.unread = on;
        self
    }

    pub fn badge(mut self, n: u64) -> Self {
        self.badge = n;
        self
    }

    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }

    /// Room (px) to keep free on the right for trailing buttons.
    pub fn trailing(mut self, w: f32) -> Self {
        self.trailing = w;
        self
    }

    pub fn show(self, ui: &mut Ui) -> (Response, Rect) {
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, self.height), Sense::click());
        let hovered = resp.hovered() || resp.contains_pointer();
        let p = theme::pal();
        let trailing_rect = Rect::from_min_max(
            egui::pos2(rect.right() - self.trailing - 6.0, rect.top()),
            egui::pos2(rect.right() - 6.0, rect.bottom()),
        );
        if !ui.is_rect_visible(rect) {
            return (resp, trailing_rect);
        }
        // Selected and hovered must never look alike (web: hover is a faint
        // 50% wash, selected the elevated fill).
        if self.selected {
            ui.painter().rect_filled(rect, CornerRadius::same(self.radius), p.input_bg);
        } else if hovered {
            ui.painter().rect_filled(rect, CornerRadius::same(self.radius), p.hover_bg.gamma_multiply(0.5));
        }
        let mut x = rect.left() + 8.0;
        match &self.lead {
            Lead::None => {}
            Lead::Icon(icon) => {
                ui.painter().text(
                    egui::pos2(x + 10.0, rect.center().y),
                    Align2::CENTER_CENTER,
                    *icon,
                    FontId::proportional(18.0),
                    p.text_faint,
                );
                x += 26.0;
            }
            Lead::Avatar(a) => {
                let s = a.size;
                let r = Rect::from_min_size(egui::pos2(x, rect.center().y - s / 2.0), Vec2::splat(s));
                a.paint_at(ui, r);
                x += s + 10.0;
            }
        }
        let strong = self.selected || self.unread;
        let color = if strong || hovered { p.text } else { p.text_muted };
        let right = if self.badge > 0 { rect.right() - 34.0 } else { rect.right() - 8.0 }
            - if hovered || self.selected { self.trailing } else { 0.0 };
        let max_w = (right - x).max(10.0);
        let font = if strong { theme::strong_font(14.0) } else { FontId::proportional(14.0) };
        let name_galley = elided(ui, self.label, font, color, max_w);
        match self.sub {
            Some(sub) => {
                let sub_galley = elided(ui, sub, FontId::proportional(12.0), p.text_faint, max_w);
                let total = name_galley.size().y + sub_galley.size().y;
                let top = rect.center().y - total / 2.0;
                ui.painter().galley(egui::pos2(x, top), name_galley.clone(), color);
                ui.painter().galley(egui::pos2(x, top + name_galley.size().y), sub_galley, p.text_faint);
            }
            None => {
                let y = rect.center().y - name_galley.size().y / 2.0;
                ui.painter().galley(egui::pos2(x, y), name_galley, color);
            }
        }
        if self.unread && !self.selected {
            // Unread pip on the sidebar's left edge, like the web.
            let pip = Rect::from_center_size(egui::pos2(rect.left() - 6.0, rect.center().y), Vec2::new(4.0, 8.0));
            ui.painter().rect_filled(pip, crate::theme::cr(2), p.text);
        }
        if self.badge > 0 {
            paint_badge(ui, egui::pos2(rect.right() - 8.0, rect.center().y), self.badge, Align2::RIGHT_CENTER);
        }
        (resp.on_hover_cursor(CursorIcon::PointingHand), trailing_rect)
    }
}

/// Single-line galley cut with "…" to `max_w`.
pub fn elided(ui: &Ui, text: &str, font: FontId, color: Color32, max_w: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    ui.fonts(|f| f.layout_job(job))
}

/// Red count square (unread mentions/messages), the web's `rounded-[6px]`.
pub fn paint_badge(ui: &Ui, anchor: egui::Pos2, count: u64, align: Align2) -> Rect {
    paint_count(ui, anchor, count, align, theme::red(), 18.0)
}

/// A count in a rounded square of `color`, `h` tall.
pub fn paint_count(ui: &Ui, anchor: egui::Pos2, count: u64, align: Align2, color: Color32, h: f32) -> Rect {
    let text = if count > 99 { "99+".to_string() } else { count.to_string() };
    let font = theme::strong_font(if h < 19.0 { 10.0 } else { 11.0 });
    let galley = ui.fonts(|f| f.layout_no_wrap(text, font, Color32::WHITE));
    let size = Vec2::new((galley.size().x + 8.0).max(h), h);
    let rect = align.anchor_size(anchor, size);
    ui.painter().rect_filled(rect, crate::theme::cr(5), color);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, Color32::WHITE);
    rect
}

/// Uppercase heading above a group ("TEXT CHANNELS", "ONLINE — 3").
pub fn section_label(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Label::new(RichText::new(text.to_uppercase()).font(theme::strong_font(12.0)).color(theme::text_faint()))
            .selectable(false)
            .sense(Sense::click()),
    )
}



/// A thin horizontal line in the border color.
pub fn hline(ui: &mut Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, theme::border().gamma_multiply(0.5));
}

// ---------------------------------------------------------------------------
// Form controls (web: buttons, segmented pickers, RangeSlider, VolumeSlider)
// ---------------------------------------------------------------------------
//
// egui's own selected button has square corners, a 45% accent fill and an
// outline, and a custom fill loses its hover state; these paint the web's
// look instead.

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Accent fill (main action).
    Primary,
    /// Neutral fill.
    Secondary,
    /// Red fill (destructive).
    Danger,
    /// No fill until hovered; red text (e.g. "Remove").
    DangerText,
}

/// A text button 32 px tall with a 6 px radius, like the web's.
pub struct Btn<'a> {
    text: &'a str,
    kind: Kind,
    small: bool,
    /// 36 px tall, 14 px text, 20 px each side, radius 8 (web `rounded-lg px-5 py-2 text-sm`).
    large: bool,
    wide: bool,
    enabled: bool,
}

impl<'a> Btn<'a> {
    pub fn new(text: &'a str, kind: Kind) -> Self {
        Self { text, kind, small: false, large: false, wide: false, enabled: true }
    }

    pub fn primary(text: &'a str) -> Self {
        Self::new(text, Kind::Primary)
    }

    pub fn secondary(text: &'a str) -> Self {
        Self::new(text, Kind::Secondary)
    }

    /// 28 px tall, 12 px text.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// 36 px tall, 14 px text (a dialog's main button, web `px-5 py-2 text-sm`).
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    /// As wide as there is room for, 36 px tall.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }

}

impl Widget for Btn<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = theme::pal();
        let (h, size, pad) = if self.small {
            (28.0, 12.0, 20.0)
        } else if self.large {
            (36.0, 14.0, 40.0)
        } else {
            (32.0, 13.0, 28.0)
        };
        // A dialog's main button is `font-bold` on the web.
        let font = if self.large { theme::bold_font(size) } else { theme::strong_font(size) };
        let galley = ui.painter().layout_no_wrap(self.text.to_owned(), font.clone(), p.text);
        let w = galley.size().x + pad;
        let radius = crate::theme::cr(if self.large { 8 } else { 6 });
        let (w, h) = if self.wide { (w.max(ui.available_width()), 36.0) } else { (w, h) };
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), sense);
        if ui.is_rect_visible(rect) {
            let hot = self.enabled && (resp.hovered() || resp.is_pointer_button_down_on());
            let (bg, fg) = match self.kind {
                Kind::Primary => (Some(if hot { p.accent_hover } else { p.accent }), p.accent_text),
                Kind::Secondary => (Some(if hot { p.hover_bg } else { p.input_bg }), p.text),
                Kind::Danger => (Some(if hot { p.red_hover } else { p.red }), Color32::WHITE),
                Kind::DangerText => (hot.then(|| p.red.gamma_multiply(0.12)), p.red),
            };
            let fade = if self.enabled { 1.0 } else { 0.45 };
            if let (Some(bg), Kind::Primary, true) = (bg, self.kind, p.parchment) {
                crate::parchment::button(ui.painter(), ui.ctx(), rect, bg.gamma_multiply(fade), hot);
            } else if let (Some(bg), Kind::Primary, true) = (bg, self.kind, p.fantasy) {
                theme::bevel_button(ui.painter(), rect, radius, bg.gamma_multiply(fade), hot);
            } else if let Some(bg) = bg {
                ui.painter().rect_filled(rect, radius, bg.gamma_multiply(fade));
            }
            let galley = ui.painter().layout_no_wrap(self.text.to_owned(), font, fg.gamma_multiply(fade));
            ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
        }
        if self.enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
    }
}

/// Equal-width options on a dark track; the chosen one is accent-filled.
/// Returns true when the choice changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let p = theme::pal();
    let w = ui.available_width();
    let (track, track_resp) = ui.allocate_exact_size(Vec2::new(w, 40.0), Sense::hover());
    ui.painter().rect_filled(track, crate::theme::cr(8), p.rail_bg);
    let inner = track.shrink(4.0);
    let gap = 4.0;
    let n = options.len().max(1) as f32;
    let cell = (inner.width() - gap * (n - 1.0)) / n;
    let mut changed = false;
    for (i, (opt, label)) in options.iter().enumerate() {
        let r = Rect::from_min_size(
            egui::pos2(inner.left() + i as f32 * (cell + gap), inner.top()),
            Vec2::new(cell, inner.height()),
        );
        let resp = ui.interact(r, track_resp.id.with(i), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let on = *value == *opt;
        let (bg, fg) = match (on, resp.hovered()) {
            (true, _) => (Some(p.accent), p.accent_text),
            (false, true) => (Some(p.surface), p.text),
            (false, false) => (None, p.text_muted),
        };
        if let Some(bg) = bg {
            ui.painter().rect_filled(r, crate::theme::cr(6), bg);
        }
        let galley = ui.painter().layout_no_wrap((*label).to_owned(), theme::strong_font(12.0), fg);
        ui.painter().galley(r.center() - galley.size() / 2.0, galley, fg);
        if resp.clicked() && !on {
            *value = *opt;
            changed = true;
        }
    }
    changed
}

/// Thin accent track with the web's grip handle (`RangeSlider`), optionally
/// with tick marks under it. Drag or click anywhere on it.
pub fn fader(ui: &mut Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, ticks: Option<usize>, enabled: bool) -> Response {
    let p = theme::pal();
    const THUMB: Vec2 = Vec2::new(18.0, 30.0);
    let grip = theme::pal().text_faint;
    let w = ui.available_width();
    let h = if ticks.is_some() { 46.0 } else { 34.0 };
    let sense = if enabled { Sense::click_and_drag() } else { Sense::hover() };
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(w, h), sense);
    let (lo, hi) = (*range.start(), *range.end());
    let (x0, x1) = (rect.left() + THUMB.x / 2.0, rect.right() - THUMB.x / 2.0);
    if enabled && (resp.dragged() || resp.clicked()) {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
            let v = lo + t * (hi - lo);
            if (v - *value).abs() > f32::EPSILON {
                *value = v;
                resp.mark_changed();
            }
        }
    }
    if ui.is_rect_visible(rect) {
        let fade = if enabled { 1.0 } else { 0.4 };
        let t = if hi > lo { ((*value - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.0 };
        let cy = rect.top() + 17.0;
        let x = x0 + t * (x1 - x0);
        let track = Rect::from_min_max(egui::pos2(x0, cy - 2.0), egui::pos2(x1, cy + 2.0));
        ui.painter().rect_filled(track, crate::theme::cr(2), p.border.gamma_multiply(fade));
        ui.painter().rect_filled(
            Rect::from_min_max(track.min, egui::pos2(x, track.max.y)),
            crate::theme::cr(2),
            p.accent.gamma_multiply(fade),
        );
        if let Some(n) = ticks.filter(|n| *n > 0) {
            for i in 0..=n {
                let tx = x0 + i as f32 / n as f32 * (x1 - x0);
                let th = if i % 5 == 0 || i == n { 10.0 } else { 6.0 };
                let r = Rect::from_min_size(egui::pos2(tx - 1.0, cy + 18.0), Vec2::new(2.0, th));
                ui.painter().rect_filled(r, crate::theme::cr(1), p.border.gamma_multiply(fade));
            }
        }
        let grow = if enabled && (resp.hovered() || resp.dragged()) { 1.08 } else { 1.0 };
        let thumb = Rect::from_center_size(egui::pos2(x, cy), THUMB * grow);
        ui.painter().rect_filled(
            thumb.translate(Vec2::new(0.0, 3.0)).expand(1.0),
            crate::theme::cr(6),
            Color32::from_black_alpha((90.0 * fade) as u8),
        );
        ui.painter().rect(
            thumb,
            crate::theme::cr(5),
            crate::theme::pal().text_normal.gamma_multiply(fade),
            Stroke::new(1.0_f32, Color32::WHITE.gamma_multiply(fade)),
            StrokeKind::Inside,
        );
        for (dy, c) in [(-4.0, grip), (0.0, p.accent), (4.0, grip)] {
            let bar = Rect::from_center_size(egui::pos2(x, cy + dy), Vec2::new(10.0, 2.0));
            ui.painter().rect_filled(bar, crate::theme::cr(1), c.gamma_multiply(fade));
        }
    }
    if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}

/// What a volume pill's icon shows, so a person's voice and their live's sound,
/// side by side in the same menu, don't look alike (web `VolumeSlider`'s `kind`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PillIcon {
    /// A speaker that follows the level (sounds, my own volumes).
    Speaker,
    /// A microphone: someone's voice.
    Voice,
    /// A screen: the sound of someone's live.
    Stream,
}

impl PillIcon {
    fn glyph(self, muted: bool, low: bool) -> &'static str {
        match (self, muted) {
            (PillIcon::Voice, true) => icons::MIC_OFF,
            (PillIcon::Voice, false) => icons::MIC,
            (PillIcon::Stream, true) => icons::MONITOR_OFF,
            (PillIcon::Stream, false) => icons::MONITOR_PLAY,
            (PillIcon::Speaker, true) => icons::VOLUME_X,
            (PillIcon::Speaker, false) if low => icons::VOLUME_1,
            (PillIcon::Speaker, false) => icons::VOLUME_2,
        }
    }
}

/// The web's volume pill: the fill is the value, the speaker icon on the
/// left mutes (and restores the previous value), the percent on the right.
/// `value` is in percent, 0..=`max`.
pub fn volume_pill(ui: &mut Ui, id: impl std::hash::Hash, value: &mut f32, max: f32, width: f32) -> Response {
    volume_pill_with(ui, id, value, max, width, PillIcon::Speaker)
}

/// A volume pill with its own icon (`PillIcon`).
pub fn volume_pill_with(ui: &mut Ui, id: impl std::hash::Hash, value: &mut f32, max: f32, width: f32, kind: PillIcon) -> Response {
    let p = theme::pal();
    let id = ui.make_persistent_id(("volume_pill", id));
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click_and_drag());
    let icon_rect = Rect::from_min_size(rect.min + Vec2::new(4.0, 4.0), Vec2::new(28.0, 24.0));
    let icon_resp = ui.interact(icon_rect, id.with("mute"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let muted = *value <= 0.0;
    if icon_resp.clicked() {
        if muted {
            *value = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(100.0_f32.min(max));
        } else {
            ui.data_mut(|d| d.insert_temp(id, *value));
            *value = 0.0;
        }
        resp.mark_changed();
    } else if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let v = (((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0) * max).round();
            if (v - *value).abs() > f32::EPSILON {
                *value = v;
                resp.mark_changed();
            }
        }
    }
    if ui.is_rect_visible(rect) {
        let f = (*value / max).clamp(0.0, 1.0);
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, crate::theme::cr(12), p.border);
        if f > 0.0 {
            let fill = Rect::from_min_max(rect.min, egui::pos2(rect.left() + rect.width() * f, rect.bottom()));
            painter.with_clip_rect(fill).rect_filled(rect, crate::theme::cr(12), p.accent);
        }
        let on_fill = |edge: f32| if f > edge { Color32::WHITE } else { p.text_muted };
        if icon_resp.hovered() {
            painter.rect_filled(icon_rect, crate::theme::cr(8), Color32::from_black_alpha(38));
        }
        let icon = kind.glyph(*value <= 0.0, f < 0.5);
        painter.text(icon_rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), on_fill(0.14));
        painter.text(
            egui::pos2(rect.right() - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            format!("{}%", value.round() as i32),
            theme::strong_font(12.0),
            on_fill(0.86),
        );
    }
    icon_resp.tip(crate::i18n::t(if muted { "userbar.unmute" } else { "userbar.mute" }));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// The compact search box of the lists (32 px, 12 px text, dark fill, a
/// thin border that turns accent on focus, a clear button once typed).
pub fn search_field(ui: &mut Ui, text: &mut String, hint: &str) -> Response {
    let p = theme::pal();
    // The fill goes in a slot reserved before the text, so it stays behind.
    let fill = ui.painter().add(egui::Shape::Noop);
    let resp = ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(RichText::new(hint).color(p.text_faint).size(12.0))
            .font(FontId::proportional(12.0))
            .desired_width(f32::INFINITY)
            .frame(false)
            .margin(egui::Margin { left: 34, right: 26, top: 9, bottom: 9 }),
    );
    // The response rect is the text area; the box includes the margins.
    let outer = Rect::from_min_max(resp.rect.min - Vec2::new(34.0, 9.0), resp.rect.max + Vec2::new(26.0, 9.0));
    let border = if resp.has_focus() { p.accent } else { p.border.gamma_multiply(0.4) };
    ui.painter().set(
        fill,
        egui::epaint::RectShape::new(outer, crate::theme::cr(6), p.rail, Stroke::new(1.0_f32, border), StrokeKind::Inside),
    );
    ui.painter().text(
        egui::pos2(outer.left() + 18.0, outer.center().y),
        Align2::CENTER_CENTER,
        icons::SEARCH,
        FontId::proportional(14.0),
        p.text_faint,
    );
    if !text.is_empty() {
        let x = Rect::from_center_size(egui::pos2(outer.right() - 14.0, outer.center().y), Vec2::splat(18.0));
        let clear = ui.interact(x, resp.id.with("clear"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let color = if clear.hovered() { p.text } else { p.text_faint };
        ui.painter().text(x.center(), Align2::CENTER_CENTER, icons::X, FontId::proportional(13.0), color);
        if clear.clicked() {
            text.clear();
        }
    }
    resp
}

/// A row of a popup menu, as the web's context menus (PersonContextMenu.tsx
/// `ITEM`): 32 px tall, full width, 12.5 px semibold text, a 15 px icon in
/// the faint color 10 px before it, a `#2B2D33` wash with radius 8 on hover,
/// faded to 40% when disabled. An optional square dot instead of the icon
/// (statuses), a check mark when chosen.
pub struct MenuItem<'a> {
    text: &'a str,
    icon: Option<&'a str>,
    dot: Option<Color32>,
    checked: bool,
    danger: bool,
    /// A box at the end: on or off, and round (one of a group) or square.
    mark: Option<(bool, bool)>,
    hint: Option<&'a str>,
}

impl<'a> MenuItem<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { text, icon: None, dot: None, checked: false, danger: false, mark: None, hint: None }
    }

    /// One choice of a group, with a round mark at the end.
    pub fn radio(mut self, on: bool) -> Self {
        self.mark = Some((on, true));
        self
    }

    /// Something to turn on and off, with a square mark at the end.
    pub fn tick(mut self, on: bool) -> Self {
        self.mark = Some((on, false));
        self
    }

    /// A smaller line under the text.
    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = Some(hint);
        self
    }

    pub fn icon(mut self, icon: &'a str) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A 10 px rounded square in `color` where the icon goes (a status).
    pub fn dot(mut self, color: Color32) -> Self {
        self.dot = Some(color);
        self
    }

    #[allow(dead_code)] // for menus that mark a choice
    pub fn checked(mut self, on: bool) -> Self {
        self.checked = on;
        self
    }

    /// Red text and icon, red wash on hover (delete, leave).
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

/// Text, icon and hover colors of a menu row.
fn menu_row_colors(danger: bool, enabled: bool) -> (Color32, Color32, Color32) {
    let p = theme::pal();
    let (fg, icon, wash) = if danger {
        (p.red, p.red, p.red.gamma_multiply(0.12))
    } else {
        (p.text, p.text_faint, p.surface)
    };
    if enabled {
        (fg, icon, wash)
    } else {
        (fg.gamma_multiply(0.4), icon.gamma_multiply(0.4), wash)
    }
}

const MENU_ROW_H: f32 = 32.0;
const MENU_ICON: f32 = 15.0;
const MENU_HINT: f32 = 11.0;

fn menu_font() -> FontId {
    theme::strong_font(12.5)
}

impl Widget for MenuItem<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = theme::pal();
        // The menu grows to its longest label (up to 360 px) instead of
        // cutting it: menus size themselves from their rows.
        let lead = if self.icon.is_some() || self.dot.is_some() { MENU_ICON + 10.0 } else { 0.0 };
        let text_w = ui.fonts(|f| f.layout_no_wrap(self.text.to_string(), menu_font(), p.text).size().x);
        let hint_w = self.hint.map_or(0.0, |h| ui.fonts(|f| f.layout_no_wrap(h.to_string(), FontId::proportional(MENU_HINT), p.text).size().x));
        let end = if self.checked || self.mark.is_some() { 36.0 } else { 10.0 };
        let needed = 10.0 + lead + text_w.max(hint_w) + end;
        ui.set_min_width(needed.min(360.0));
        let h = if self.hint.is_some() { MENU_ROW_H + 10.0 } else { MENU_ROW_H };
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
        if ui.is_rect_visible(rect) {
            let (fg, icon_fg, wash) = menu_row_colors(self.danger, ui.is_enabled());
            if resp.hovered() {
                ui.painter().rect_filled(rect, crate::theme::cr(8), wash);
            }
            let mut x = rect.left() + 10.0;
            if let Some(dot) = self.dot {
                let r = Rect::from_center_size(egui::pos2(x + MENU_ICON / 2.0, rect.center().y), Vec2::splat(10.0));
                ui.painter().rect_filled(r, crate::theme::cr(3), dot);
                x += MENU_ICON + 10.0;
            } else if let Some(icon) = self.icon {
                ui.painter().text(
                    egui::pos2(x + MENU_ICON / 2.0, rect.center().y),
                    Align2::CENTER_CENTER,
                    icon,
                    FontId::proportional(MENU_ICON),
                    icon_fg,
                );
                x += MENU_ICON + 10.0;
            }
            let right = rect.right() - end;
            let galley = elided(ui, self.text, menu_font(), fg, (right - x).max(10.0));
            let mut top = rect.center().y - galley.size().y / 2.0;
            if let Some(hint) = self.hint {
                let under = elided(ui, hint, FontId::proportional(MENU_HINT), p.text_muted, (right - x).max(10.0));
                top = rect.center().y - (galley.size().y + under.size().y) / 2.0;
                ui.painter().galley(egui::pos2(x, top + galley.size().y), under, p.text_muted);
            }
            ui.painter().galley(egui::pos2(x, top), galley, fg);
            if let Some((on, round)) = self.mark {
                let r = Rect::from_center_size(egui::pos2(rect.right() - 18.0, rect.center().y), Vec2::splat(16.0));
                let corner = crate::theme::cr(if round { 8 } else { 5 });
                let (fill, line) = if on { (p.accent, p.accent) } else { (Color32::TRANSPARENT, p.border) };
                ui.painter().rect(r, corner, fill, Stroke::new(2.0_f32, line), egui::StrokeKind::Inside);
                if on && round {
                    ui.painter().circle_filled(r.center(), 3.0, p.accent_text);
                } else if on {
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::CHECK, FontId::proportional(11.0), p.accent_text);
                }
            }
            if self.checked {
                ui.painter().text(
                    egui::pos2(rect.right() - 10.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    icons::CHECK,
                    FontId::proportional(MENU_ICON),
                    p.accent,
                );
            }
        }
        resp.on_hover_cursor(CursorIcon::PointingHand)
    }
}

/// The line between groups of a popup menu: 1 px in the `line` color, 6 px
/// above and below, 4 px in from the sides (web `my-1.5 mx-1 h-px bg-[#23252A]`).
pub fn menu_separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 13.0), Sense::hover());
    let y = rect.center().y.round() + 0.5;
    ui.painter().hline(rect.left() + 4.0..=rect.right() - 4.0, y, Stroke::new(1.0_f32, theme::line()));
}

/// A menu row that opens a submenu on hover, with a ChevronRight at the end
/// (web `ContextMenu.SubTrigger`). Inside a menu only; elsewhere it is a plain
/// menu button.
pub fn submenu<R>(ui: &mut Ui, icon: &str, text: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<Option<R>> {
    submenu_with(ui, icon, text, None, add_contents)
}

/// [`submenu`] with a smaller line under the text (the current choice).
pub fn submenu_with<R>(ui: &mut Ui, icon: &str, text: &str, hint: Option<&str>, add_contents: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<Option<R>> {
    let p = theme::pal();
    let (fg, icon_fg, _) = menu_row_colors(false, ui.is_enabled());
    // egui draws the trigger (and its "⏵" arrow, in the text color); dress it
    // as a MenuItem: our icon and label in a layout job, the arrow hidden
    // behind a transparent text color and a Lucide chevron painted over.
    let mut job = egui::text::LayoutJob::default();
    let icon_fmt = egui::TextFormat { font_id: FontId::proportional(MENU_ICON), color: icon_fg, valign: egui::Align::Center, ..Default::default() };
    job.append(icon, 0.0, icon_fmt);
    let text_fmt = egui::TextFormat { font_id: menu_font(), color: fg, valign: egui::Align::Center, ..Default::default() };
    job.append(text, 10.0, text_fmt.clone());
    if let Some(hint) = hint {
        job.append("\n", 0.0, text_fmt);
        let hint_fmt = egui::TextFormat { font_id: FontId::proportional(MENU_HINT), color: p.text_muted, ..Default::default() };
        job.append(hint, MENU_ICON + 10.0, hint_fmt);
    }
    let out = ui.scope(|ui| {
        let st = ui.style_mut();
        st.spacing.button_padding = Vec2::new(10.0, 0.0);
        st.spacing.interact_size.y = if hint.is_some() { MENU_ROW_H + 10.0 } else { MENU_ROW_H };
        st.visuals.override_text_color = Some(Color32::TRANSPARENT);
        st.visuals.button_frame = true;
        for (w, fill) in [
            (&mut st.visuals.widgets.inactive, Color32::TRANSPARENT),
            (&mut st.visuals.widgets.hovered, p.surface),
            (&mut st.visuals.widgets.active, p.surface),
            (&mut st.visuals.widgets.open, p.surface),
        ] {
            w.weak_bg_fill = fill;
            w.corner_radius = crate::theme::cr(8);
            w.expansion = 0.0;
        }
        ui.menu_button(job, add_contents)
    });
    let r = out.inner;
    let rect = r.response.rect;
    if ui.is_rect_visible(rect) {
        ui.painter().text(
            egui::pos2(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            icons::CHEVRON_RIGHT,
            FontId::proportional(14.0),
            icon_fg,
        );
    }
    egui::InnerResponse::new(r.inner, r.response.on_hover_cursor(CursorIcon::PointingHand))
}

/// Small uppercase heading inside a popup menu ("CAMERA", "SCREENS").
/// One choice of a [`dropdown`]: optional icon, label, whether it's current.
pub struct Choice<'a> {
    pub icon: Option<&'a str>,
    pub label: String,
    pub current: bool,
}

/// The web's select (WelcomeSettings trigger): a dark field `width`×`height`
/// with a 1 px border (accent while open), an optional icon, the current
/// choice and a chevron; opens the choices below it. Returns the index
/// picked. Replaces egui's ComboBox, which looks nothing like the app.
pub fn dropdown(ui: &mut Ui, id: impl std::hash::Hash, width: f32, height: f32, icon: Option<&str>, current: &str, choices: &[Choice], enabled: bool) -> Option<usize> {
    let p = theme::pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), if enabled { Sense::click() } else { Sense::hover() });
    let popup = ui.make_persistent_id(("dropdown", id));
    let open = ui.memory(|m| m.is_popup_open(popup));
    let border = if open { p.accent } else if resp.hovered() && enabled { p.border } else { p.line };
    ui.painter().rect(rect, crate::theme::cr(8), p.rail, Stroke::new(1.0_f32, border), StrokeKind::Inside);
    let mut x = rect.left() + 12.0;
    let faint = if enabled { p.text_faint } else { p.text_faint.gamma_multiply(0.5) };
    if let Some(icon) = icon {
        ui.painter().text(egui::pos2(x + 8.0, rect.center().y), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), faint);
        x += 26.0;
    }
    let chevron_x = rect.right() - 20.0;
    let g = elided(ui, current, FontId::proportional(13.0), if enabled { p.text } else { p.text_faint }, chevron_x - 10.0 - x);
    ui.painter().galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, p.text);
    let chevron = if open { icons::CHEVRON_UP } else { icons::CHEVRON_DOWN };
    ui.painter().text(egui::pos2(chevron_x, rect.center().y), Align2::CENTER_CENTER, chevron, FontId::proportional(15.0), faint);
    if enabled && resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    let anchor = ui.interact(rect, popup.with("anchor"), Sense::hover());
    let mut picked = None;
    egui::popup::popup_below_widget(ui, popup, &anchor, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_width(width - 12.0);
        egui::ScrollArea::vertical().max_height(288.0).show(ui, |ui| {
            for (i, c) in choices.iter().enumerate() {
                let mut item = MenuItem::new(&c.label).checked(c.current);
                if let Some(icon) = c.icon {
                    item = item.icon(icon);
                }
                if ui.add(item).clicked() {
                    picked = Some(i);
                }
            }
        });
    });
    picked
}

pub fn menu_heading(ui: &mut Ui, text: &str) {
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(RichText::new(text.to_uppercase()).font(theme::strong_font(11.0)).color(theme::text_faint()));
    });
}

/// The web's switch (UserSettingsModal `Toggle`): 40×24, a 20 px white knob
/// 2 px in, green when on and `#3C3F48` when off; faded to half when
/// disabled.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    switch(ui, on, false)
}

/// The roles editor's switch (RolesSettings `Switch`): the same shape, off
/// in `#4E5058`, with a check or an ✗ inside the knob.
pub fn toggle_marked(ui: &mut Ui, on: &mut bool) -> Response {
    switch(ui, on, true)
}

fn switch(ui: &mut Ui, on: &mut bool, marked: bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(40.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let p = theme::pal();
    let fade = |c: Color32| if ui.is_enabled() { c } else { c.gamma_multiply(0.5) };
    let off = if marked && !p.light { crate::theme::pal().border } else { p.border };
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.15);
    let bg = if *on { p.green } else { off };
    ui.painter().rect_filled(rect, crate::theme::cr(12), fade(bg));
    let x = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), t);
    let knob = egui::pos2(x, rect.center().y);
    ui.painter().circle_filled(knob, 10.0, fade(Color32::WHITE));
    if marked {
        let glyph = if *on { icons::CHECK } else { icons::X };
        ui.painter().text(knob, Align2::CENTER_CENTER, glyph, FontId::proportional(12.0), fade(bg));
    }
    if ui.is_enabled() {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp.on_hover_cursor(CursorIcon::NotAllowed)
    }
}

/// A single-line text field on the web's dark input fill, with an optional
/// leading icon.
pub fn text_field(ui: &mut Ui, text: &mut String, hint: &str, icon: Option<&str>) -> Response {
    let p = theme::pal();
    let lead = if icon.is_some() { 32 } else { 10 };
    let resp = ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(RichText::new(hint).color(p.text_faint))
            .desired_width(f32::INFINITY)
            .margin(egui::Margin { left: lead, right: 10, top: 8, bottom: 8 })
            .background_color(p.rail_bg),
    );
    if let Some(icon) = icon {
        // The response rect is the text area, inside the margin.
        ui.painter().text(
            egui::pos2(resp.rect.left() - 16.0, resp.rect.center().y),
            Align2::CENTER_CENTER,
            icon,
            FontId::proportional(15.0),
            p.text_faint,
        );
    }
    resp
}

/// Signal bars for a LiveKit connection quality.
pub fn quality_icon(q: dissonance_core::store::Quality) -> Option<(&'static str, Color32, &'static str)> {
    use dissonance_core::store::Quality;
    Some(match q {
        Quality::Unknown => return None,
        Quality::Excellent => (icons::SIGNAL, theme::green(), crate::i18n::t("net.excellent")),
        Quality::Good => (icons::SIGNAL_MEDIUM, theme::green(), crate::i18n::t("net.good")),
        Quality::Poor => (icons::SIGNAL_LOW, theme::yellow(), crate::i18n::t("net.poor")),
        Quality::Lost => (icons::WIFI_OFF, theme::red(), crate::i18n::t("call.connectionLost")),
    })
}

// ---------------------------------------------------------------------------
// Tips
// ---------------------------------------------------------------------------

/// The label that shows while the pointer rests on a control, in the web's look
/// (`Tooltip.Content`: `rounded-md border border-border bg-bg-rail px-2.5 py-1.5 text-xs
/// font-bold text-text-primary shadow-lg`, 8 px from the control and centered on it), with
/// a small arrow pointing at the control and a short fade as it comes.
///
/// These stand in for egui's `on_hover_text` and its relatives: when a tip shows, where
/// it fits on the screen and that only one shows at a time are still egui's doing.
/// A label made with `.truncate()`: cut with "…" to the room left, and its whole text
/// in the app's tip when cut. egui's own `Label` shows the cut text in a tooltip of the
/// menus' style (their frame and big shadow) and can't be told not to, so this paints the
/// label as `Label::ui` does.
pub fn cut_label(ui: &mut Ui, label: egui::Label) -> Response {
    let (pos, galley, resp) = label.layout_in_ui(ui);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, ui.is_enabled(), galley.text()));
    if ui.is_rect_visible(resp.rect) {
        let selectable = ui.style().interaction.selectable_labels;
        let color = if resp.sense.senses_click() && !selectable { ui.style().interact(&resp).text_color() } else { ui.style().visuals.text_color() };
        if selectable {
            egui::text_selection::LabelSelectionState::label_text_selection(ui, &resp, pos, galley.clone(), color, Stroke::NONE);
        } else {
            ui.painter().galley(pos, galley.clone(), color);
        }
    }
    if galley.elided {
        resp.tip(galley.text().to_string())
    } else {
        resp
    }
}

/// `ui.put` without moving `ui`'s cursor: a widget at `rect` inside a row that was already
/// allocated. egui's `put` moves the cursor under what it placed, so the next row of a
/// list started under the last button of this one and the rows overlapped.
pub fn place(ui: &mut Ui, rect: Rect, widget: impl egui::Widget) -> Response {
    ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::centered_and_justified(egui::Direction::TopDown)))
        .add(widget)
}

pub trait Tip: Sized {
    /// The tip of a control.
    fn tip(self, text: impl Into<egui::WidgetText>) -> Self;
    /// The tip of a control that is disabled (why it is).
    fn tip_disabled(self, text: impl Into<egui::WidgetText>) -> Self;
    /// A tip with other things than plain text in it.
    fn tip_ui(self, contents: impl FnOnce(&mut Ui)) -> Self;
}

impl Tip for Response {
    fn tip(self, text: impl Into<egui::WidgetText>) -> Self {
        text_tip(&self, TipAt::Control, text.into());
        self
    }

    fn tip_disabled(self, text: impl Into<egui::WidgetText>) -> Self {
        text_tip(&self, TipAt::DisabledControl, text.into());
        self
    }

    fn tip_ui(self, contents: impl FnOnce(&mut Ui)) -> Self {
        show_tip(&self, TipAt::Control, None, contents);
        self
    }
}

#[derive(Clone, Copy, PartialEq)]
enum TipAt {
    Control,
    DisabledControl,
}

/// A tip's text wraps at this width.
const TIP_MAX_WIDTH: f32 = 260.0;
/// Between the control and its tip (web `sideOffset={8}`).
const TIP_GAP: f32 = 8.0;
/// Inside the tip: `px-2.5 py-1.5`.
const TIP_PAD: Vec2 = Vec2::new(10.0, 6.0);

/// Whether the pointer is on `resp` in the way its tip asks for. Every control with a tip
/// comes through here every frame: all but the one under the pointer stop at this.
fn tip_wanted(resp: &Response, at: TipAt) -> bool {
    if (at == TipAt::DisabledControl) == resp.enabled() {
        return false;
    }
    if resp.enabled() {
        resp.hovered()
    } else {
        resp.ctx.rect_contains_pointer(resp.layer_id, resp.rect)
    }
}

fn text_tip(resp: &Response, at: TipAt, text: egui::WidgetText) {
    if text.is_empty() || !tip_wanted(resp, at) {
        return;
    }
    // Emoji as pictures, as in the messages ("Ana reacted with …", a room's name): the
    // fonts only have them as plain symbols.
    let (font, color) = (theme::strong_font(12.0), theme::pal().text);
    let px = (font.size * 1.25).round();
    let (mut job, emojis) = crate::views::markdown::plain_job(text.text(), font, color, px);
    job.wrap.max_width = TIP_MAX_WIDTH;
    let galley = crate::views::markdown::layout_fitted_in(&resp.ctx, job, &emojis, px);
    // The whole tip: the text, its padding and the 1 px line around.
    let size = galley.size() + 2.0 * TIP_PAD + Vec2::splat(2.0);
    show_tip(resp, at, Some(size), |ui| {
        let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
        ui.painter().galley(rect.min, galley.clone(), color);
        crate::views::markdown::paint_emojis(ui, rect.min, &galley, &emojis, px);
    });
}

/// Shows `contents` as the tip of `resp`. `size`: how big the tip will be, when known
/// (it is then centered on the control).
fn show_tip(resp: &Response, at: TipAt, size: Option<Vec2>, contents: impl FnOnce(&mut Ui)) {
    if !tip_wanted(resp, at) {
        return;
    }
    let ctx = resp.ctx.clone();
    let p = theme::pal();
    let control = resp.rect;
    // egui puts a tooltip under its control's left edge, 4 px away. Ours goes under its
    // middle, 8 px away: egui is told of a strip as wide as the tip, centered on the control.
    let mut anchor = resp.clone();
    anchor.rect = Rect::from_center_size(control.center(), Vec2::new(size.map_or(control.width(), |s| s.x), control.height() + 2.0 * (TIP_GAP - 4.0)));
    let id = resp.id;
    let draw = |ui: &mut Ui| {
        ui.set_opacity(tip_fade(ui.ctx(), id));
        let frame = egui::Frame::NONE
            .fill(p.rail)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(crate::theme::cr(6))
            .inner_margin(egui::Margin::symmetric(TIP_PAD.x as i8, TIP_PAD.y as i8))
            // shadow-lg, in one layer; narrower than the smallest tip is tall (a wider blur is drawn with seams).
            .shadow(egui::Shadow { offset: [0, 6], blur: 14, spread: 0, color: Color32::from_black_alpha(if p.light { 36 } else { 110 }) })
            .show(ui, contents);
        tip_arrow(ui, frame.response.rect, control, &p);
    };
    // egui frames every tooltip from the one style its menus use too. For the length of
    // this call that frame is nothing at all, and ours is drawn inside it.
    let style = ctx.style();
    ctx.style_mut(|s| {
        s.visuals.window_fill = Color32::TRANSPARENT;
        s.visuals.window_stroke = Stroke::NONE;
        s.visuals.popup_shadow = egui::Shadow::NONE;
        s.visuals.menu_corner_radius = CornerRadius::ZERO;
        s.spacing.menu_margin = egui::Margin::ZERO;
    });
    match at {
        TipAt::Control => anchor.on_hover_ui(draw),
        TipAt::DisabledControl => anchor.on_disabled_hover_ui(draw),
    };
    ctx.set_style(style);
}

/// How much of the tip of `id` shows yet: it fades in over a moment each time it comes.
fn tip_fade(ctx: &egui::Context, id: egui::Id) -> f32 {
    const FADE: f64 = 0.12;
    let key = egui::Id::new("tip_fade");
    let (pass, now) = (ctx.cumulative_pass_nr(), ctx.input(|i| i.time));
    let before: Option<(egui::Id, u64, f64)> = ctx.data(|d| d.get_temp(key));
    // Still the same tip as on the last pass: it goes on from when it came.
    let since = before.filter(|(owner, last, _)| *owner == id && pass <= last + 1).map_or(now, |(_, _, since)| since);
    ctx.data_mut(|d| d.insert_temp(key, (id, pass, since)));
    let shown = ((now - since) / FADE).clamp(0.0, 1.0) as f32;
    if shown < 1.0 {
        ctx.request_repaint();
    }
    shown
}

/// The little arrow from the tip (`frame`) to its `control`, when the tip is above or below it.
fn tip_arrow(ui: &Ui, frame: Rect, control: Rect, p: &theme::Palette) {
    const HALF: f32 = 6.0;
    const HEIGHT: f32 = 5.0;
    let below = frame.top() >= control.bottom() - 1.0;
    let above = frame.bottom() <= control.top() + 1.0;
    if !(below || above) || frame.width() < 4.0 * HALF {
        return;
    }
    let x = control.center().x.clamp(frame.left() + 2.0 * HALF, frame.right() - 2.0 * HALF);
    // `edge`: the tip's side that faces the control; `inside`: just past its 1 px line.
    let (edge, inside, point) = if below { (frame.top(), frame.top() + 1.5, frame.top() - HEIGHT) } else { (frame.bottom(), frame.bottom() - 1.5, frame.bottom() + HEIGHT) };
    let (left, right, tip) = (egui::pos2(x - HALF, inside), egui::pos2(x + HALF, inside), egui::pos2(x, point));
    // Clockwise, as the tessellator wants; it covers the frame's line where the arrow leaves it.
    let points = if below { vec![left, tip, right] } else { vec![left, right, tip] };
    let painter = ui.painter();
    painter.add(egui::Shape::convex_polygon(points, p.rail, Stroke::NONE));
    let line = Stroke::new(1.0_f32, p.border);
    let half_line = if below { 0.5 } else { -0.5 };
    painter.line_segment([egui::pos2(x - HALF, edge + half_line), tip], line);
    painter.line_segment([egui::pos2(x + HALF, edge + half_line), tip], line);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_skip_punctuation() {
        assert_eq!(initials("founder (e2e)"), "FE");
        assert_eq!(initials("Gaming Night"), "GN");
        assert_eq!(initials("((("), "?");
        assert_eq!(initials("ana"), "A");
    }

    #[test]
    fn urls_resolve_against_the_server() {
        assert_eq!(resolve_url(Some("https://a.b/"), "/uploads/x.png"), "https://a.b/uploads/x.png");
        assert_eq!(resolve_url(Some("https://a.b"), "https://cdn/x"), "https://cdn/x");
    }

    #[test]
    fn avatar_colors_are_stable() {
        assert_eq!(avatar_color("abc"), avatar_color("abc"));
    }
}
