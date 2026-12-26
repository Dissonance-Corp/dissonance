//! The tour of the app's main parts (web `components/tour/Tour.tsx`, same steps and words):
//! the window dims, a glowing cut-out slides to each part in turn, and a card beside it says
//! what it is. It goes into a server (the first one) to show what lives there, and cards in
//! the middle show what can't be pointed at (a call's tools, and more). Each part says where it
//! is as it's drawn (`mark`), so the cut-out follows the real layout; a part that doesn't show up
//! in a moment (no voice channel, say) is passed by, the way the tour was going.
//!
//! It opens by itself once per account on this computer (`maybe_start`, `Config::tour_seen`),
//! and again from the profile menu ("Fazer o tour"). Arrows move, Enter goes on, Esc closes;
//! clicks on the app wait until it's over.

use std::time::{Duration, Instant};

use egui::{epaint::Mesh, Align, Align2, Color32, Context, FontId, Frame, Id, Layout, Margin, Order, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};

use crate::app::DissonanceApp;
use crate::i18n::{t, tf};
use crate::icons;
use crate::theme;
use crate::widgets::Btn;

/// What a step lights up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    Home,
    AddFriend,
    Search,
    Servers,
    Channels,
    VoiceChannel,
    Invite,
    Members,
    Calendar,
    Voice,
    Settings,
    Me,
}

/// Where a step happens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Home,
    /// Inside the first server.
    Server,
}

/// A feature on a card in the middle: `tour.feature.<id>.title` / `.body`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Feature {
    pub id: &'static str,
    pub icon: &'static str,
}

const CALL: &[Feature] = &[
    Feature { id: "screen", icon: icons::MONITOR_UP },
    Feature { id: "draw", icon: icons::PEN_LINE },
    Feature { id: "camera", icon: icons::VIDEO },
    Feature { id: "soundboard", icon: icons::MUSIC },
    Feature { id: "callChat", icon: icons::MESSAGES_SQUARE },
    Feature { id: "tv", icon: icons::CAST },
];

const MORE: &[Feature] = &[
    Feature { id: "polls", icon: icons::CHART_COLUMN },
    Feature { id: "threads", icon: icons::MESSAGE_SQUARE_TEXT },
    Feature { id: "reminders", icon: icons::ALARM_CLOCK },
    Feature { id: "messageSearch", icon: icons::TEXT_SEARCH },
    Feature { id: "e2ee", icon: icons::LOCK },
    Feature { id: "games", icon: icons::GAMEPAD_2 },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// `tour.<id>.title` / `tour.<id>.body`.
    pub id: &'static str,
    pub target: Option<Target>,
    pub place: Option<Place>,
    pub icon: &'static str,
    pub features: &'static [Feature],
}

const fn step(id: &'static str, target: Option<Target>, place: Option<Place>, icon: &'static str) -> Step {
    Step { id, target, place, icon, features: &[] }
}

pub const STEPS: [Step; 16] = [
    step("welcome", None, Some(Place::Home), icons::SPARKLES),
    step("home", Some(Target::Home), Some(Place::Home), icons::MESSAGE_SQUARE),
    step("addFriend", Some(Target::AddFriend), Some(Place::Home), icons::USER_PLUS),
    step("search", Some(Target::Search), Some(Place::Home), icons::SEARCH),
    step("servers", Some(Target::Servers), Some(Place::Home), icons::SERVER),
    step("channels", Some(Target::Channels), Some(Place::Server), icons::HASH),
    step("voiceChannel", Some(Target::VoiceChannel), Some(Place::Server), icons::VOLUME_2),
    step("invite", Some(Target::Invite), Some(Place::Server), icons::USER_PLUS),
    step("members", Some(Target::Members), Some(Place::Server), icons::USERS),
    Step { id: "call", target: None, place: None, icon: icons::AUDIO_LINES, features: CALL },
    step("calendar", Some(Target::Calendar), None, icons::CALENDAR_DAYS),
    Step { id: "more", target: None, place: None, icon: icons::SPARKLES, features: MORE },
    step("voice", Some(Target::Voice), None, icons::HEADPHONES),
    step("settings", Some(Target::Settings), None, icons::PALETTE),
    step("me", Some(Target::Me), None, icons::USER),
    step("done", None, Some(Place::Home), icons::SPARKLES),
];

/// How long a step waits for its part before it's passed by.
const TARGET_WAIT: Duration = Duration::from_millis(1500);

/// The steps shown this time (web `stepsShown`), decided as it opens on the home screen: the
/// cards in the middle, the home screen's parts on screen, and the server's steps when there is
/// a server to show.
pub fn steps_shown(on_screen: impl Fn(Target) -> bool, has_server: bool) -> Vec<Step> {
    STEPS
        .iter()
        .copied()
        .filter(|s| if s.place == Some(Place::Server) { has_server } else { s.target.is_none_or(&on_screen) })
        .collect()
}

/// What the tour keeps between frames.
#[derive(Default)]
pub struct TourUi {
    pub(super) open: bool,
    step: usize,
    /// Decided on the first frame it's open, from the parts on screen.
    steps: Vec<Step>,
    user: String,
    /// Since when the home screen has been up (it opens a moment after).
    home_since: Option<Instant>,
    /// The account already checked this session (seen or not, it isn't asked again).
    checked: Option<String>,
    /// The server it shows (the first one), as it opened.
    server: Option<String>,
    /// When the step on screen began, and the way the tour was going (1 forward, -1 back).
    step_started: Option<Instant>,
    dir: i8,
    /// The step whose place was asked for (asked once).
    placed: Option<usize>,
}

/// Where a part is this frame: called as it's drawn.
pub fn mark(ui: &Ui, target: Target, rect: Rect) {
    let ctx = ui.ctx();
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(Id::new(("tour_target", target)), (rect, pass)));
}

/// [`mark`], unless another one was marked this frame already (the first voice channel).
pub fn mark_first(ui: &Ui, target: Target, rect: Rect) {
    let ctx = ui.ctx();
    let pass = ctx.cumulative_pass_nr();
    let id = Id::new(("tour_target", target));
    if ctx.data(|d| d.get_temp::<(Rect, u64)>(id)).is_none_or(|(_, p)| p != pass) {
        ctx.data_mut(|d| d.insert_temp(id, (rect, pass)));
    }
}

/// A part drawn this frame (or the last one: the tour is drawn after the panels).
fn marked(ctx: &Context, target: Target) -> Option<Rect> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(Rect, u64)>(Id::new(("tour_target", target))))
        .filter(|(r, p)| pass.saturating_sub(*p) <= 1 && r.width() > 0.0 && r.height() > 0.0)
        .map(|(r, _)| r)
}

/// Opens it (the profile menu, or by itself).
pub fn start(app: &mut DissonanceApp, user: &str) {
    app.tour.open = true;
    app.tour.step = 0;
    app.tour.steps.clear();
    app.tour.user = user.to_string();
    app.tour.server = app.store.servers().first().map(|s| s.id.clone());
    app.tour.step_started = None;
    app.tour.dir = 1;
    app.tour.placed = None;
}

/// Goes to the step's place, once per step: the home screen, or the server it shows.
fn go_to_place(app: &mut DissonanceApp, step: &Step) {
    if app.tour.placed == Some(app.tour.step) {
        return;
    }
    app.tour.placed = Some(app.tour.step);
    match step.place {
        Some(Place::Server) => {
            if let Some(id) = app.tour.server.clone() {
                if app.store.selection() != dissonance_core::store::Selection::Server(id.clone()) {
                    let _ = app.cmd_tx.send(dissonance_core::Cmd::SelectServer { server_id: id, channel_id: None });
                }
                super::calendar::close(app);
                app.call_view = false;
            }
        }
        Some(Place::Home) => {
            if app.store.selection() != dissonance_core::store::Selection::Home {
                let _ = app.cmd_tx.send(dissonance_core::Cmd::SelectHome);
            }
            super::calendar::close(app);
            app.call_view = false;
        }
        None => {}
    }
}

fn close(app: &mut DissonanceApp) {
    app.tour.open = false;
    let user = std::mem::take(&mut app.tour.user);
    if !user.is_empty() {
        dissonance_core::config::update(|c| {
            if !c.tour_seen.contains(&user) {
                c.tour_seen.push(user);
            }
        });
    }
}

/// Every frame: on the home screen, signed in, the first time for this account here, it opens
/// a moment after the screen is up (`DISSONANCE_SCREEN=tour[:<step>]` opens it for screenshots).
pub fn maybe_start(app: &mut DissonanceApp) {
    let Some(me) = app.store.me().map(|m| m.id) else { return };
    if app.tour.checked.as_deref() == Some(me.as_str()) {
        return;
    }
    let at_home = app.store.selection() == dissonance_core::store::Selection::Home && !app.calendar.is_open() && !app.settings_open && !app.call_view;
    if app.tour.open || !at_home {
        app.tour.home_since = None;
        return;
    }
    let since = *app.tour.home_since.get_or_insert_with(Instant::now);
    if since.elapsed() < Duration::from_millis(900) {
        return;
    }
    app.tour.checked = Some(me.clone());
    if crate::shot::Shot::active() {
        // Screenshots: only when asked for, on the step asked for, and never marked seen.
        let screen = std::env::var("DISSONANCE_SCREEN").unwrap_or_default();
        if let Some(rest) = screen.strip_prefix("tour") {
            start(app, "");
            app.tour.step = rest.trim_start_matches(':').parse::<usize>().unwrap_or(1).saturating_sub(1);
        }
        return;
    }
    if !dissonance_core::config::Config::load().tour_seen.contains(&me) {
        start(app, &me);
    }
}

/// Where the card goes beside the lit part (web `placeCard`): on its right, else its left,
/// else below or above; in the middle without one.
pub fn place_card(target: Option<Rect>, screen: Rect, card: Vec2) -> Pos2 {
    const GAP: f32 = 16.0;
    const MARGIN: f32 = 12.0;
    let clamp_y = |y: f32| y.clamp(screen.top() + MARGIN, (screen.bottom() - card.y - MARGIN).max(screen.top() + MARGIN));
    let clamp_x = |x: f32| x.clamp(screen.left() + MARGIN, (screen.right() - card.x - MARGIN).max(screen.left() + MARGIN));
    let Some(r) = target else { return screen.center() - card / 2.0 };
    if r.right() + GAP + card.x + MARGIN <= screen.right() {
        return Pos2::new(r.right() + GAP, clamp_y(r.center().y - card.y / 2.0));
    }
    if r.left() - GAP - card.x >= screen.left() + MARGIN {
        return Pos2::new(r.left() - GAP - card.x, clamp_y(r.center().y - card.y / 2.0));
    }
    let below = r.bottom() + GAP;
    let y = if below + card.y + MARGIN <= screen.bottom() { below } else { r.top() - GAP - card.y };
    Pos2::new(clamp_x(r.center().x - card.x / 2.0), clamp_y(y))
}

/// The dim around a rounded cut-out: four bands and the corners outside its rounding.
fn paint_dim(painter: &egui::Painter, screen: Rect, spot: Rect, radius: f32, color: Color32) {
    let s = spot;
    for band in [
        Rect::from_min_max(screen.min, Pos2::new(screen.right(), s.top())),
        Rect::from_min_max(Pos2::new(screen.left(), s.bottom()), screen.max),
        Rect::from_min_max(Pos2::new(screen.left(), s.top()), Pos2::new(s.left(), s.bottom())),
        Rect::from_min_max(Pos2::new(s.right(), s.top()), Pos2::new(screen.right(), s.bottom())),
    ] {
        if band.is_positive() {
            painter.rect_filled(band, 0.0, color);
        }
    }
    let r = radius.min(s.width() / 2.0).min(s.height() / 2.0);
    if r < 0.5 {
        return;
    }
    use std::f32::consts::{FRAC_PI_2, PI};
    // (the square corner, the rounding's center, where its arc starts)
    let corners = [
        (s.left_top(), Pos2::new(s.left() + r, s.top() + r), PI),
        (s.right_top(), Pos2::new(s.right() - r, s.top() + r), 1.5 * PI),
        (s.right_bottom(), Pos2::new(s.right() - r, s.bottom() - r), 0.0),
        (s.left_bottom(), Pos2::new(s.left() + r, s.bottom() - r), FRAC_PI_2),
    ];
    let mut mesh = Mesh::default();
    for (corner, center, start) in corners {
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(corner, color);
        const N: u32 = 8;
        for i in 0..=N {
            let a = start + FRAC_PI_2 * i as f32 / N as f32;
            mesh.colored_vertex(center + r * Vec2::new(a.cos(), a.sin()), color);
        }
        for i in 0..N {
            mesh.add_triangle(base, base + 1 + i, base + 2 + i);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Draws the tour over everything, while it's open.
pub fn show(app: &mut DissonanceApp, ctx: &Context) {
    if !app.tour.open {
        return;
    }
    if app.tour.steps.is_empty() {
        let has_server = app.tour.server.is_some();
        app.tour.steps = steps_shown(|target| marked(ctx, target).is_some(), has_server);
        app.tour.step = app.tour.step.min(app.tour.steps.len().saturating_sub(1));
    }
    let total = app.tour.steps.len();
    let Some(step) = app.tour.steps.get(app.tour.step).copied() else {
        close(app);
        return;
    };
    go_to_place(app, &step);
    let started = *app.tour.step_started.get_or_insert_with(Instant::now);
    // A part that doesn't show up in a moment is passed by, the way the tour was going.
    if step.target.is_some_and(|t| marked(ctx, t).is_none()) && started.elapsed() > TARGET_WAIT {
        if app.tour.dir < 0 && app.tour.step > 0 {
            app.tour.step -= 1;
        } else if app.tour.step + 1 < total {
            app.tour.step += 1;
        } else {
            close(app);
        }
        app.tour.step_started = None;
        return;
    }
    let first = app.tour.step == 0;
    let last = app.tour.step + 1 == total;
    let (mut go_next, mut go_back, mut go_close) = (false, false, false);
    ctx.input_mut(|i| {
        go_next = i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) || i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
        go_back = i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft);
        go_close = i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
    });

    let p = theme::pal();
    let screen = ctx.screen_rect();
    // Only what shows: a panel at the window's edge (the members) stays inside it.
    let target = step.target.and_then(|t| marked(ctx, t)).map(|r| r.expand(6.0).intersect(screen.shrink(4.0)));
    let spot = target.unwrap_or_else(|| Rect::from_center_size(screen.center(), Vec2::ZERO));
    let anim = |n: u8, v: f32| ctx.animate_value_with_time(Id::new(("tour_spot", n)), v, 0.38);
    let spot = Rect::from_min_max(Pos2::new(anim(0, spot.left()), anim(1, spot.top())), Pos2::new(anim(2, spot.right()), anim(3, spot.bottom())));
    let radius = anim(4, if target.is_some() { 14.0 } else { 0.0 });
    let time = ctx.input(|i| i.time) as f32;

    // The dim and the cut-out's glow; it takes every click on the app.
    egui::Area::new(Id::new("tour_dim")).order(Order::Foreground).fixed_pos(screen.min).interactable(true).show(ctx, |ui| {
        let _ = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
        let painter = ui.painter();
        paint_dim(painter, screen, spot, radius, Color32::from_rgba_unmultiplied(4, 5, 9, 174));
        if target.is_some() && spot.width() > 1.0 {
            for i in 1..=6 {
                let grow = i as f32 * 2.5;
                let alpha = 0.16 * (1.0 - i as f32 / 7.0);
                painter.rect_stroke(spot.expand(grow), theme::crf(radius + grow), Stroke::new(2.5_f32, p.accent.gamma_multiply(alpha)), egui::StrokeKind::Outside);
            }
            painter.rect_stroke(spot, theme::crf(radius), Stroke::new(2.0_f32, p.accent), egui::StrokeKind::Outside);
            // The ring that breathes.
            let breath = (time * std::f32::consts::TAU / 2.2).sin() * 0.5 + 0.5;
            let ring = spot.expand(5.0 + breath * 3.0);
            painter.rect_stroke(ring, theme::crf(radius + 5.0), Stroke::new(2.0_f32, p.accent.gamma_multiply(0.3 + 0.55 * (1.0 - breath))), egui::StrokeKind::Outside);
        }
    });
    crate::widgets::repaint_in(ctx, std::time::Duration::from_millis(33));

    // The card, beside the part (its size from the last frame).
    let middle = step.target.is_none() || target.is_none();
    let features = step.features;
    let width = if middle { (if features.is_empty() { 440.0_f32 } else { 560.0 }).min(screen.width() - 24.0) } else { 340.0 };
    let size_id = Id::new("tour_card_size");
    let size = ctx.data(|d| d.get_temp::<Vec2>(size_id)).unwrap_or(Vec2::new(width, 220.0));
    let at = place_card(if middle { None } else { target }, screen, Vec2::new(width, size.y));
    let at = Pos2::new(anim(5, at.x), anim(6, at.y));
    // Its part isn't on screen yet (a server's page coming in): only the dim, until it shows (or
    // the step is passed by), so the card never flashes in the middle first.
    let waiting = step.target.is_some() && target.is_none();
    let shown = egui::Area::new(Id::new("tour_card")).order(Order::Tooltip).fixed_pos(at).sense(if waiting { Sense::hover() } else { Sense::click() }).show(ctx, |ui| {
        if waiting {
            ui.set_invisible();
        }
        ui.set_width(width);
        Frame::NONE
            .fill(p.main_bg)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(theme::cr(16))
            .shadow(ui.visuals().popup_shadow)
            .show(ui, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                if middle {
                    // The welcome and the end: the app's mark over a glow of the theme's color.
                    let (head, _) = ui.allocate_exact_size(Vec2::new(width, if features.is_empty() { 104.0 } else { 80.0 }), Sense::hover());
                    // Web: `radial-gradient(120% 140% at 50% 0%, brand 55%, transparent 70%)`: an
                    // ellipse from the top's middle, fading out (the vertices' colors blend).
                    let c = Pos2::new(head.center().x, head.top());
                    let (rx, ry) = (width * 0.62, head.height() * 1.25);
                    let mut glow = Mesh::default();
                    glow.colored_vertex(c, p.accent.gamma_multiply(0.55));
                    const N: u32 = 48;
                    for i in 0..=N {
                        let a = std::f32::consts::TAU * i as f32 / N as f32;
                        glow.colored_vertex(c + Vec2::new(rx * a.cos(), ry * a.sin()), Color32::TRANSPARENT);
                    }
                    for i in 0..N {
                        glow.add_triangle(0, 1 + i, 2 + i);
                    }
                    ui.painter().with_clip_rect(head.shrink2(Vec2::new(1.0, 0.0))).add(egui::Shape::mesh(glow));
                    if features.is_empty() {
                        let logo = Rect::from_center_size(Pos2::new(head.center().x, head.center().y + 6.0), Vec2::splat(60.0));
                        egui::Image::from_bytes("bytes://tour-logo.png", include_bytes!("../../../../assets/icon-256.png").as_slice())
                            .corner_radius(theme::cr(14))
                            .paint_at(ui, logo);
                    } else {
                        // A card of features: the step's icon instead of the logo.
                        let tile = Rect::from_center_size(Pos2::new(head.center().x, head.center().y + 6.0), Vec2::splat(48.0));
                        ui.painter().rect_filled(tile, theme::cr(16), p.accent);
                        ui.painter().text(tile.center(), Align2::CENTER_CENTER, step.icon, FontId::proportional(24.0), p.accent_text);
                    }
                }
                Frame::NONE.inner_margin(Margin { left: 20, right: 20, top: if middle { 4 } else { 20 }, bottom: 18 }).show(ui, |ui| {
                    ui.set_width(width - 40.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        if !middle {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                            ui.painter().rect_filled(r, theme::cr(12), p.accent);
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, step.icon, FontId::proportional(20.0), p.accent_text);
                        }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let count = tf("tour.step", &[("n", &(app.tour.step + 1).to_string()), ("total", &total.to_string())]);
                            ui.label(RichText::new(count.to_uppercase()).font(theme::strong_font(11.0)).color(p.accent));
                            ui.label(RichText::new(t(title_key(step.id))).font(theme::strong_font(if middle { 20.0 } else { 16.0 })).color(p.text));
                        });
                        if !last {
                            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                if ui.add(crate::widgets::IconButton::new(icons::X, t("tour.skip")).size(28.0, 15.0)).clicked() {
                                    go_close = true;
                                }
                            });
                        }
                    });
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(t(body_key(step.id))).size(13.5).color(p.text_muted)).wrap());
                    if !features.is_empty() {
                        ui.add_space(10.0);
                        feature_grid(ui, features, app.tour.step_started.map_or(0.0, |s| s.elapsed().as_secs_f32()));
                    }
                    ui.add_space(10.0);
                    // How far along: one bar per step.
                    let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), Sense::hover());
                    let gap = 4.0;
                    let seg = (bar.width() - gap * (total.saturating_sub(1)) as f32) / total.max(1) as f32;
                    for i in 0..total {
                        let r = Rect::from_min_size(Pos2::new(bar.left() + i as f32 * (seg + gap), bar.top()), Vec2::new(seg, 4.0));
                        ui.painter().rect_filled(r, theme::cr(2), if i <= app.tour.step { p.accent } else { p.hover_bg });
                    }
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let quiet = |ui: &mut Ui, text: &str| {
                            ui.add(egui::Button::new(RichText::new(text).font(theme::strong_font(13.0)).color(p.text_muted)).frame(false).min_size(Vec2::new(0.0, 32.0)))
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                        };
                        if first {
                            go_close |= quiet(ui, t("tour.later"));
                        } else if !last {
                            go_close |= quiet(ui, t("tour.skip"));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let main = t(if first { "tour.start" } else if last { "tour.finish" } else { "tour.next" });
                            if ui.add(Btn::primary(main)).clicked() {
                                go_next = true;
                            }
                            if !first && !last && quiet(ui, t("tour.back")) {
                                go_back = true;
                            }
                        });
                    });
                });
            });
    });
    ctx.data_mut(|d| d.insert_temp(size_id, shown.response.rect.size()));

    if go_close {
        close(app);
    } else if go_next {
        if last {
            close(app);
        } else {
            app.tour.step += 1;
            app.tour.dir = 1;
            app.tour.step_started = None;
        }
    } else if go_back && app.tour.step > 0 {
        app.tour.step -= 1;
        app.tour.dir = -1;
        app.tour.step_started = None;
    }
}

/// The features of a card in the middle, three to a row, coming in one after the other.
fn feature_grid(ui: &mut Ui, features: &[Feature], since: f32) {
    let p = theme::pal();
    let cols = if ui.available_width() < 420.0 { 2 } else { 3 };
    let gap = 8.0;
    let w = (ui.available_width() - gap * (cols - 1) as f32) / cols as f32;
    let h = 100.0;
    let rows = features.len().div_ceil(cols);
    let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), rows as f32 * h + (rows - 1) as f32 * gap), Sense::hover());
    for (i, f) in features.iter().enumerate() {
        let (row, col) = (i / cols, i % cols);
        // Each one fades in a little after the one before (web `tour-in` with a delay).
        let shown = ((since - 0.06 - i as f32 * 0.045) / 0.3).clamp(0.0, 1.0);
        let lift = (1.0 - shown) * 6.0;
        let r = Rect::from_min_size(Pos2::new(area.left() + col as f32 * (w + gap), area.top() + row as f32 * (h + gap) + lift), Vec2::new(w, h));
        let fade = |c: Color32| c.gamma_multiply(shown);
        ui.painter().rect(r, theme::cr(12), fade(p.surface), Stroke::new(1.0_f32, fade(p.line)), egui::StrokeKind::Inside);
        let tile = Rect::from_min_size(r.min + Vec2::new(12.0, 12.0), Vec2::splat(32.0));
        ui.painter().rect_filled(tile, theme::cr(8), fade(p.accent.gamma_multiply(0.15)));
        ui.painter().text(tile.center(), Align2::CENTER_CENTER, f.icon, FontId::proportional(16.0), fade(p.accent));
        let title = crate::widgets::elided(ui, t(feature_title(f.id)), theme::strong_font(13.0), fade(p.text), w - 24.0);
        ui.painter().galley(Pos2::new(r.left() + 12.0, tile.bottom() + 8.0), title, fade(p.text));
        let body = ui.painter().layout(t(feature_body(f.id)).to_string(), FontId::proportional(11.0), fade(p.text_faint), w - 24.0);
        ui.painter().galley(Pos2::new(r.left() + 12.0, tile.bottom() + 26.0), body, fade(p.text_faint));
    }
    if since < 1.0 {
        ui.ctx().request_repaint();
    }
}

fn feature_title(id: &str) -> &'static str {
    match id {
        "screen" => "tour.feature.screen.title",
        "draw" => "tour.feature.draw.title",
        "camera" => "tour.feature.camera.title",
        "soundboard" => "tour.feature.soundboard.title",
        "callChat" => "tour.feature.callChat.title",
        "tv" => "tour.feature.tv.title",
        "polls" => "tour.feature.polls.title",
        "threads" => "tour.feature.threads.title",
        "reminders" => "tour.feature.reminders.title",
        "messageSearch" => "tour.feature.messageSearch.title",
        "e2ee" => "tour.feature.e2ee.title",
        _ => "tour.feature.games.title",
    }
}

fn feature_body(id: &str) -> &'static str {
    match id {
        "screen" => "tour.feature.screen.body",
        "draw" => "tour.feature.draw.body",
        "camera" => "tour.feature.camera.body",
        "soundboard" => "tour.feature.soundboard.body",
        "callChat" => "tour.feature.callChat.body",
        "tv" => "tour.feature.tv.body",
        "polls" => "tour.feature.polls.body",
        "threads" => "tour.feature.threads.body",
        "reminders" => "tour.feature.reminders.body",
        "messageSearch" => "tour.feature.messageSearch.body",
        "e2ee" => "tour.feature.e2ee.body",
        _ => "tour.feature.games.body",
    }
}

/// The static key of a step's words (the catalog is looked up by `&'static str`).
fn title_key(id: &str) -> &'static str {
    match id {
        "welcome" => "tour.welcome.title",
        "home" => "tour.home.title",
        "addFriend" => "tour.addFriend.title",
        "search" => "tour.search.title",
        "servers" => "tour.servers.title",
        "channels" => "tour.channels.title",
        "voiceChannel" => "tour.voiceChannel.title",
        "invite" => "tour.invite.title",
        "members" => "tour.members.title",
        "call" => "tour.call.title",
        "more" => "tour.more.title",
        "calendar" => "tour.calendar.title",
        "voice" => "tour.voice.title",
        "settings" => "tour.settings.title",
        "me" => "tour.me.title",
        _ => "tour.done.title",
    }
}

fn body_key(id: &str) -> &'static str {
    match id {
        "welcome" => "tour.welcome.body",
        "home" => "tour.home.body",
        "addFriend" => "tour.addFriend.body",
        "search" => "tour.search.body",
        "servers" => "tour.servers.body",
        "channels" => "tour.channels.body",
        "voiceChannel" => "tour.voiceChannel.body",
        "invite" => "tour.invite.body",
        "members" => "tour.members.body",
        "call" => "tour.call.body",
        "more" => "tour.more.body",
        "calendar" => "tour.calendar.body",
        "voice" => "tour.voice.body",
        "settings" => "tour.settings.body",
        "me" => "tour.me.body",
        _ => "tour.done.body",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_without_their_part_are_left_out() {
        let all: Vec<&str> = steps_shown(|_| true, true).iter().map(|s| s.id).collect();
        assert_eq!(all, STEPS.map(|s| s.id));
        // The same order as the web's `TOUR_STEPS`.
        assert_eq!(all[..6], ["welcome", "home", "addFriend", "search", "servers", "channels"]);
        // No server: none of its steps.
        let no_server: Vec<&str> = steps_shown(|_| true, false).iter().map(|s| s.id).collect();
        assert_eq!(no_server.len(), STEPS.len() - 4);
        assert!(!no_server.contains(&"members"));
        let none: Vec<&str> = steps_shown(|_| false, false).iter().map(|s| s.id).collect();
        assert_eq!(none, ["welcome", "call", "more", "done"]);
        // Every step and feature has its words.
        for s in STEPS {
            assert!(title_key(s.id).ends_with(".title") && title_key(s.id).contains(s.id), "{}", s.id);
            assert!(body_key(s.id).contains(s.id), "{}", s.id);
            for f in s.features {
                assert!(feature_title(f.id).contains(f.id) && feature_body(f.id).contains(f.id), "{}", f.id);
            }
        }
    }

    #[test]
    fn the_card_goes_beside_the_part_and_stays_on_screen() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
        let card = Vec2::new(340.0, 200.0);
        // A part on the left (the rail): on its right, centred on it.
        let at = place_card(Some(Rect::from_min_size(Pos2::new(10.0, 100.0), Vec2::splat(60.0))), screen, card);
        assert_eq!(at, Pos2::new(86.0, 30.0));
        // Low on the screen (the user panel): pulled up inside it.
        let at = place_card(Some(Rect::from_min_size(Pos2::new(10.0, 740.0), Vec2::new(300.0, 50.0))), screen, card);
        assert_eq!(at.y, 800.0 - 200.0 - 12.0);
        // Nothing lit: in the middle.
        assert_eq!(place_card(None, screen, card), Pos2::new(470.0, 300.0));
        // A part as wide as the screen: below it.
        let at = place_card(Some(Rect::from_min_size(Pos2::new(0.0, 50.0), Vec2::new(1280.0, 40.0))), screen, card);
        assert_eq!(at.y, 106.0);
    }
}
