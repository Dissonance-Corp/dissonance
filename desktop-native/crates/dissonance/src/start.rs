//! Start page: brand, saved servers with live status, sign-in.
//!
//! Dressed like the web's landing page (LandingPage.tsx): the starry
//! backdrop with a purple glow, the headline and lead on the left, and the
//! white "Entrar com Google" button. The card on the right is what only the
//! app has: the server list and the password forms.

use crate::app::{AuthTab, DissonanceApp};
use crate::i18n::{t, tf};
use crate::icons;
use crate::theme;
use dissonance_core::store::ServerHealth;
use dissonance_core::Cmd;
use egui::{
    Align, Align2, Button, Color32, Context, CornerRadius, FontId, Frame, Id, Layout, Margin, Pos2, Rect, RichText,
    Sense, Stroke, Ui, Vec2,
};
use std::time::{Duration, Instant};

/// Sign-in with Google in the system browser. Switched off for now: the card shows only
/// the password forms. (The flow itself is kept, in `app.start_browser_sign_in`.)
const GOOGLE_SIGN_IN: bool = false;

const CARD_WIDTH: f32 = 400.0;
/// The card with its inner margins.
const CARD_OUTER: f32 = CARD_WIDTH + 48.0;
/// Between the headline column and the card.
const GAP: f32 = 64.0;
const SIDE: f32 = 32.0;
const HERO_MIN: f32 = 300.0;
const HERO_MAX: f32 = 480.0;
/// Re-probe servers this often while the start page is open.
const RECHECK: Duration = Duration::from_secs(30);
/// And this often while the chosen one doesn't answer (a restart takes seconds).
const OFFLINE_RECHECK: Duration = Duration::from_secs(5);

pub fn page(app: &mut DissonanceApp, ctx: &Context) {
    refresh_health(app);
    egui::CentralPanel::default()
        .frame(Frame::NONE.fill(theme::main_bg()))
        .show(ctx, |ui| {
            backdrop(ui);
            let view = ui.available_size();
            let wide = view.x >= CARD_OUTER + GAP + HERO_MIN + 2.0 * SIDE;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                // Centered by last frame's height: egui lays out top-down,
                // so the content's height is only known afterwards.
                let id = Id::new("start-content-height");
                let last = ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(view.y * 0.8);
                ui.add_space(((view.y - last) / 2.0).max(SIDE));
                let h = ui
                    .scope(|ui| {
                        if wide {
                            two_columns(app, ui, view.x);
                        } else {
                            one_column(app, ui);
                        }
                    })
                    .response
                    .rect
                    .height();
                remember(ui, id, h);
                ui.add_space(SIDE);
            });
        });
    if app.signing_in {
        ctx.request_repaint_after(Duration::from_millis(100)); // spinner
    }
}

/// Store a measured height for the next frame; repaint once if it changed.
fn remember(ui: &Ui, id: Id, h: f32) {
    let old = ui.ctx().data(|d| d.get_temp::<f32>(id));
    if old.is_none_or(|o| (o - h).abs() > 0.5) {
        ui.ctx().data_mut(|d| d.insert_temp(id, h));
        ui.ctx().request_repaint();
    }
}

/// Headline on the left, card on the right, centered on each other.
fn two_columns(app: &mut DissonanceApp, ui: &mut Ui, width: f32) {
    let hero_w = (width - CARD_OUTER - GAP - 2.0 * SIDE).clamp(HERO_MIN, HERO_MAX);
    let left = ((width - hero_w - GAP - CARD_OUTER) / 2.0).max(SIDE);
    let (hero_id, card_id) = (Id::new("start-hero-height"), Id::new("start-card-height"));
    let (hero_h, card_h) = ui.ctx().data(|d| {
        (d.get_temp::<f32>(hero_id).unwrap_or(0.0), d.get_temp::<f32>(card_id).unwrap_or(0.0))
    });
    ui.horizontal_top(|ui| {
        ui.add_space(left);
        let pad = ((card_h - hero_h) / 2.0).max(0.0);
        let h = ui
            .vertical(|ui| {
                ui.set_width(hero_w);
                ui.add_space(pad);
                hero(app, ui);
            })
            .response
            .rect
            .height()
            - pad;
        ui.add_space(GAP);
        let c = ui
            .vertical(|ui| {
                ui.set_width(CARD_OUTER);
                card(app, ui);
                ui.add_space(14.0);
                footer(app, ui);
            })
            .response
            .rect
            .height();
        remember(ui, hero_id, h);
        remember(ui, card_id, c);
    });
}

/// A narrow window: a compact brand over the card.
fn one_column(app: &mut DissonanceApp, ui: &mut Ui) {
    ui.vertical_centered(|ui| {
        let logo = app.logo(ui.ctx());
        ui.add(egui::Image::new((logo.id(), Vec2::splat(56.0))));
        ui.add_space(4.0);
        ui.label(RichText::new("Dissonance").font(theme::strong_font(28.0)).color(theme::text()));
        ui.label(RichText::new(t("start.tagline")).color(theme::text_muted()));
        ui.add_space(22.0);
        ui.allocate_ui(Vec2::new(CARD_OUTER, 0.0), |ui| card(app, ui));
        ui.add_space(14.0);
        ui.allocate_ui(Vec2::new(CARD_OUTER, 0.0), |ui| footer(app, ui));
    });
}

/// The web landing's left column: brand, headline, lead.
fn hero(app: &mut DissonanceApp, ui: &mut Ui) {
    // Only the logo: the name is the big title right below (web `LandingPage`).
    let logo = app.logo(ui.ctx());
    ui.add(egui::Image::new((logo.id(), Vec2::splat(40.0))));
    ui.add_space(28.0);
    ui.add(
        egui::Label::new(
            RichText::new(t("landing.headline").to_uppercase())
                .font(theme::strong_font(40.0))
                .line_height(Some(44.0))
                .color(theme::text()),
        )
        .wrap(),
    );
    ui.add_space(18.0);
    ui.add(
        egui::Label::new(RichText::new(t("landing.lead")).size(15.0).line_height(Some(23.0)).color(theme::text_muted()))
            .wrap(),
    );
    ui.add_space(18.0);
    ui.add(egui::Label::new(RichText::new(t("landing.inviteOnly")).small().color(theme::text_faint())).wrap());
}

/// The web landing's background: a few faint stars and a purple glow
/// (`radial-gradient` at 72% 38%), behind the card here.
fn backdrop(ui: &Ui) {
    let rect = ui.max_rect();
    let painter = ui.painter();
    let p = theme::pal();
    let center = rect.min + Vec2::new(rect.width() * 0.72, rect.height() * 0.38);
    let radius = Vec2::new(rect.width() * 0.5, rect.height() * 0.6);
    let tint = |a: u8| Color32::from_rgba_unmultiplied(p.accent.r(), p.accent.g(), p.accent.b(), a);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, tint(56));
    const N: u32 = 64;
    for i in 0..N {
        let a = i as f32 / N as f32 * std::f32::consts::TAU;
        let dir = Vec2::new(a.cos() * radius.x, a.sin() * radius.y);
        mesh.colored_vertex(center + dir * 0.45, tint(18));
        mesh.colored_vertex(center + dir, Color32::TRANSPARENT);
    }
    for i in 0..N {
        let (m0, o0) = (1 + 2 * i, 2 + 2 * i);
        let (m1, o1) = (1 + 2 * ((i + 1) % N), 2 + 2 * ((i + 1) % N));
        mesh.add_triangle(0, m0, m1);
        mesh.add_triangle(m0, o0, o1);
        mesh.add_triangle(m0, o1, m1);
    }
    painter.add(egui::Shape::mesh(mesh));
    // (x, y, radius, opacity): the web's star positions.
    const STARS: [(f32, f32, f32, f32); 8] = [
        (0.08, 0.12, 1.2, 0.35),
        (0.22, 0.70, 0.9, 0.30),
        (0.35, 0.28, 1.4, 0.25),
        (0.48, 0.85, 0.9, 0.30),
        (0.63, 0.15, 1.2, 0.30),
        (0.77, 0.62, 0.9, 0.25),
        (0.90, 0.35, 1.4, 0.30),
        (0.95, 0.88, 0.9, 0.30),
    ];
    for (x, y, r, o) in STARS {
        let pos = rect.min + Vec2::new(rect.width() * x, rect.height() * y);
        painter.circle_filled(pos, r, p.text.gamma_multiply(o));
    }
}

fn card(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    Frame::NONE
        .fill(p.panel_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same((p.radius * 1.5).clamp(0.0, 24.0) as u8))
        .inner_margin(Margin::same(24))
        .show(ui, |ui| {
            ui.set_width(CARD_WIDTH);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                sign_in(app, ui);
            });
        });
}

fn section_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().strong().color(theme::text_faint()));
    ui.add_space(4.0);
}

fn primary_button(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    let p = theme::pal();
    full_width(ui, |ui, w| {
        ui.add_enabled(
            enabled,
            Button::new(RichText::new(text).font(theme::strong_font(15.0)).color(p.accent_text))
                .fill(p.accent)
                .corner_radius(CornerRadius::same(p.radius as u8))
                .min_size(Vec2::new(w, 42.0)),
        )
    })
}

/// A full-width card button with its label centered: egui places a button's
/// text by the layout it sits in, and the card's is left-aligned.
fn full_width(ui: &mut Ui, add: impl FnOnce(&mut Ui, f32) -> egui::Response) -> egui::Response {
    let w = ui.available_width();
    ui.with_layout(Layout::top_down(Align::Center), |ui| add(ui, w)).inner
}

fn sign_in(app: &mut DissonanceApp, ui: &mut Ui) {
    if app.signing_in {
        waiting_for_browser(app, ui);
        return;
    }

    let health = app.store.server_health(&app.auth_url);
    let offline = matches!(health, ServerHealth::Offline(_));
    // Older servers don't advertise methods: they only do Google. A probe that failed (the
    // server restarting, the network for a moment) keeps the methods last seen: the form stays,
    // greyed, under the reason, instead of a card with nothing but its title.
    let known = Id::new(("start-auth", app.auth_url.as_str()));
    let auth = match &health {
        ServerHealth::Online(info) => {
            ui.data_mut(|d| d.insert_temp(known, info.auth.clone()));
            info.auth.clone()
        }
        _ => ui.data(|d| d.get_temp::<Option<dissonance_core::store::AuthMethods>>(known)).flatten(),
    };
    if let ServerHealth::Offline(reason) = &health {
        server_offline(app, ui, reason);
    }
    // Two-factor on: the password was right, the app's code comes next.
    if app.login_challenge.is_some() {
        two_factor_step(app, ui, offline);
        return;
    }

    // Before the first answer nothing is known about the server. Showing a guess here is
    // what made the Google button flash in for a moment: wait with a quiet line instead.
    if auth.is_none() && matches!(health, ServerHealth::Unknown | ServerHealth::Checking) {
        ui.label(theme::faint(t("start.checking")));
        return;
    }

    let google = GOOGLE_SIGN_IN && auth.as_ref().is_none_or(|a| a.google);
    // Never heard from (offline from the start): the password form, which every server today has.
    let password = auth.as_ref().is_none_or(|a| a.password);
    let registration = auth.as_ref().and_then(|a| a.registration.clone()).unwrap_or_else(|| "invite".into());
    let bootstrap = auth.as_ref().is_some_and(|a| a.bootstrap);
    let server_invites = !bootstrap && auth.as_ref().is_some_and(|a| a.server_invites);

    if password {
        // Like the web, the tabs give way to the "forgot my password" view,
        // and only show when there is a second one to go to.
        if app.auth_tab != AuthTab::Forgot && (registration != "closed" || bootstrap) {
            let tabs = [(AuthTab::SignIn, t("start.signIn")), (AuthTab::Register, t("start.createAccount"))];
            if let Some(next) = segmented_tabs(ui, &tabs, app.auth_tab) {
                app.switch_auth_tab(next);
            }
            ui.add_space(14.0);
        }
        if bootstrap && app.auth_tab == AuthTab::SignIn {
            app.auth_tab = AuthTab::Register; // nobody can sign in yet
        }
        match app.auth_tab {
            AuthTab::SignIn => password_form(app, ui),
            AuthTab::Register => register_form(app, ui, offline, &registration, bootstrap, server_invites),
            AuthTab::Forgot => forgot_form(app, ui, offline),
        }
    } else {
        section_label(ui, &t("start.signIn").to_uppercase());
    }

    if google {
        if password {
            ui.add_space(14.0);
            or_divider(ui);
            ui.add_space(10.0);
            if google_button(ui, !offline).clicked() {
                app.start_browser_sign_in();
            }
        } else {
            if google_button(ui, !offline).clicked() {
                app.start_browser_sign_in();
            }
            ui.add_space(6.0);
            ui.label(theme::faint(t("start.browserHint")));
        }
    }
}

/// The chosen server didn't answer: why, and a key to ask again now (it also asks by itself).
fn server_offline(app: &mut DissonanceApp, ui: &mut Ui, reason: &str) {
    let p = theme::pal();
    notice(ui, &tf("start.offline", &[("reason", reason)]), p.red, p.red.gamma_multiply(0.15), p.red);
    let again = format!("{}  {}", icons::REFRESH_CW, t("start.retry"));
    if secondary_button(ui, &again, true).clicked() {
        app.health_checked.insert(app.auth_url.clone(), Instant::now());
        let _ = app.cmd_tx.send(Cmd::CheckServer { url: app.auth_url.clone() });
    }
    ui.add_space(14.0);
    // Ask again on time even when nothing moves on the screen.
    ui.ctx().request_repaint_after(OFFLINE_RECHECK);
}

/// Browser sign-in in progress: what's happening, how to get the page back,
/// how to give up.
fn waiting_for_browser(app: &mut DissonanceApp, ui: &mut Ui) {
    section_label(ui, &t("start.signIn").to_uppercase());
    ui.add_space(8.0);
    ui.vertical_centered(|ui| {
        ui.add(egui::Spinner::new().size(32.0).color(theme::accent()));
        ui.add_space(14.0);
        ui.label(RichText::new(t("start.waiting")).font(theme::strong_font(16.0)).color(theme::text()));
        ui.add_space(4.0);
        ui.label(
            RichText::new(t("start.finishHint"))
                .color(theme::text_muted()),
        );
    });
    ui.add_space(18.0);
    let reopen = format!("{}  {}", icons::EXTERNAL_LINK, t("start.openAgain"));
    if secondary_button(ui, &reopen, app.last_login_url.is_some()).clicked() {
        if let Some(url) = app.last_login_url.clone() {
            let _ = webbrowser::open(&url);
        }
    }
    ui.add_space(8.0);
    ui.vertical_centered(|ui| {
        let cancel = ui.add(
            Button::new(RichText::new(t("common.cancel")).color(theme::text_muted())).frame(false),
        );
        if cancel.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            let _ = app.cmd_tx.send(Cmd::CancelSignIn);
            app.signing_in = false;
        }
    });
}

/// The web landing's Google button: white, the four-color "G", dark text.
fn google_button(ui: &mut Ui, enabled: bool) -> egui::Response {
    let p = theme::pal();
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), sense);
    if ui.is_rect_visible(rect) {
        let hot = enabled && resp.hovered();
        let fade = if enabled { 1.0 } else { 0.5 };
        let fill = if hot { Color32::from_rgb(0xF1, 0xF3, 0xF4) } else { Color32::WHITE };
        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(p.radius as u8),
            fill.gamma_multiply(fade),
            Stroke::new(1.0_f32, Color32::from_rgb(0xDA, 0xDC, 0xE0).gamma_multiply(fade)),
            egui::StrokeKind::Inside,
        );
        let text = Color32::from_rgb(0x3C, 0x40, 0x43).gamma_multiply(fade);
        let galley = painter.layout_no_wrap(t("landing.google").to_owned(), theme::strong_font(14.0), text);
        let total = 18.0 + 12.0 + galley.size().x;
        let x0 = rect.center().x - total / 2.0;
        google_g(painter, Pos2::new(x0 + 9.0, rect.center().y), 9.0, fade);
        painter.galley(Pos2::new(x0 + 30.0, rect.center().y - galley.size().y / 2.0), galley, text);
    }
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// Google's "G", drawn: four colored arcs and the blue bar.
fn google_g(painter: &egui::Painter, c: Pos2, r: f32, fade: f32) {
    let w = r * 0.42;
    let arc_r = r - w / 2.0;
    let blue = Color32::from_rgb(0x42, 0x85, 0xF4);
    // Degrees, clockwise from the right (screen y points down).
    let arcs: [(f32, f32, Color32); 4] = [
        (0.0, 45.0, blue),
        (45.0, 135.0, Color32::from_rgb(0x34, 0xA8, 0x53)),
        (135.0, 215.0, Color32::from_rgb(0xFB, 0xBC, 0x05)),
        (215.0, 318.0, Color32::from_rgb(0xEA, 0x43, 0x35)),
    ];
    for (a0, a1, color) in arcs {
        let steps = 12;
        let pts: Vec<Pos2> = (0..=steps)
            .map(|i| {
                let a = (a0 + (a1 - a0) * i as f32 / steps as f32).to_radians();
                c + Vec2::new(a.cos(), a.sin()) * arc_r
            })
            .collect();
        painter.add(egui::Shape::line(pts, Stroke::new(w, color.gamma_multiply(fade))));
    }
    painter.line_segment([c, c + Vec2::new(r, 0.0)], Stroke::new(w, blue.gamma_multiply(fade)));
}

fn secondary_button(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    let p = theme::pal();
    full_width(ui, |ui, w| {
        ui.add_enabled(
            enabled,
            Button::new(RichText::new(text).color(p.text))
                .fill(p.input_bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(p.radius as u8))
                .min_size(Vec2::new(w, 38.0)),
        )
    })
}

/// `──── or ────` across the card.
fn or_divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), Sense::hover());
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(crate::i18n::t("login.or").into(), FontId::proportional(12.0), theme::text_faint());
    let gap = galley.size().x / 2.0 + 10.0;
    let (c, y) = (rect.center().x, rect.center().y);
    let stroke = Stroke::new(1.0_f32, theme::pal().border);
    painter.hline(rect.left()..=c - gap, y, stroke);
    painter.hline(c + gap..=rect.right(), y, stroke);
    painter.galley(rect.center() - galley.size() / 2.0, galley, theme::text_faint());
}

/// The web's tab strip: a dark rounded track, the current tab filled with the
/// accent. Returns the tab clicked, if it isn't the current one.
fn segmented_tabs(ui: &mut Ui, tabs: &[(AuthTab, &str)], current: AuthTab) -> Option<AuthTab> {
    let p = theme::pal();
    let (track, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
    ui.painter().rect_filled(track, crate::theme::cr(12), p.column);
    let inner = track.shrink(4.0);
    let w = inner.width() / tabs.len() as f32;
    let mut picked = None;
    for (i, (tab, label)) in tabs.iter().enumerate() {
        let rect = Rect::from_min_size(inner.min + Vec2::new(w * i as f32, 0.0), Vec2::new(w, inner.height()));
        let resp = ui.interact(rect, ui.id().with(("auth-tab", i)), Sense::click());
        let on = *tab == current;
        if on {
            ui.painter().rect_filled(rect, crate::theme::cr(8), p.accent);
        } else if resp.hovered() {
            ui.painter().rect_filled(rect, crate::theme::cr(8), p.hover_bg.gamma_multiply(0.5));
        }
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            theme::strong_font(14.0),
            if on { p.accent_text } else { p.text_muted },
        );
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
            picked = Some(*tab);
        }
    }
    picked
}

/// Labeled single-line field in the web's input style: dark fill, a border
/// that turns accent on focus, rounded corners. Under it: the server's error
/// for the field, or else a line of help (the web form's hint).
fn field(
    ui: &mut Ui,
    label: &str,
    value: &mut String,
    password: bool,
    placeholder: &str,
    help: &str,
    error: Option<&String>,
) -> egui::Response {
    let p = theme::pal();
    ui.label(RichText::new(label).size(13.5).color(p.text_muted));
    ui.add_space(2.0);
    let mut frame = Frame::new()
        .fill(p.column)
        .stroke(Stroke::new(1.0_f32, if error.is_some() { p.red } else { p.border }))
        .corner_radius(crate::theme::cr(12))
        .inner_margin(Margin::symmetric(14, 10))
        .begin(ui);
    let resp = frame.content_ui.add(
        egui::TextEdit::singleline(value)
            .password(password)
            .frame(false)
            .font(FontId::proportional(15.0))
            .hint_text(RichText::new(placeholder).color(p.text_faint))
            .desired_width(f32::INFINITY)
            .margin(Margin::ZERO),
    );
    if resp.has_focus() && error.is_none() {
        frame.frame.stroke = Stroke::new(1.0_f32, p.accent);
    }
    frame.end(ui);
    if let Some(e) = error {
        ui.label(RichText::new(e).small().color(p.red));
    } else if !help.is_empty() {
        ui.add(egui::Label::new(RichText::new(help).small().color(p.text_faint)).wrap());
    }
    ui.add_space(10.0);
    resp
}

/// A notice box like the web's: tinted fill and a border of the same color.
fn notice(ui: &mut Ui, text: &str, color: Color32, fill: Color32, stroke: Color32) {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke))
        .corner_radius(crate::theme::cr(8))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
        });
    ui.add_space(10.0);
}

fn login_error(app: &DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    if let Some(e) = &app.login_error {
        // rgba(240,71,71,0.15) over the card, red border and text.
        notice(ui, e, p.red, p.red.gamma_multiply(0.15), p.red);
    }
    // An e-mail that failed may be an old Google account: the server mailed it a link.
    if app.legacy_hint {
        notice(ui, t("landing.form.legacyHint"), p.text_muted, p.column, p.column);
    }
}

/// A plain text link under a form (the web's "Forgot my password" and friends).
fn link_button(ui: &mut Ui, text: &str) -> bool {
    ui.add_space(8.0);
    ui.vertical_centered(|ui| {
        ui.add(Button::new(RichText::new(text).color(theme::text_muted())).frame(false))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    })
    .inner
}

/// The invite field's mask (web `formatInviteCode`): upper case, letters and
/// digits only, groups of four joined by dashes, at most 12 characters. The dash
/// shows only once a fifth character is typed, so backspace never sticks on it.
fn format_invite_code(raw: &str) -> String {
    let chars: Vec<char> = raw
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        .take(12)
        .collect();
    chars.chunks(4).map(|g| g.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

/// The code in a chat server's invite link (".../app/invite/aBcD_123"), like the web's
/// `serverInviteCode`. Unlike an account invite's, its case matters.
pub fn server_invite_code(text: &str) -> Option<&str> {
    let link = text.trim();
    let code = link.strip_suffix('/').unwrap_or(link).rsplit_once("/app/invite/")?.1;
    let valid = (6..=20).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    valid.then_some(code)
}

/// Where the cursor goes after `format_invite_code` rewrote `raw`: just after the same
/// number of code characters it had to its left (dashes don't count), so the dash the
/// mask adds never pushes the cursor behind the character just typed.
fn invite_cursor(raw: &str, cursor: usize) -> usize {
    let typed = raw
        .chars()
        .take(cursor)
        .filter(|c| c.is_ascii_alphanumeric())
        .count()
        .min(12);
    if typed == 0 { 0 } else { typed + (typed - 1) / 4 }
}

/// Applies the invite mask to `value` and keeps the cursor of the field `id` in place.
fn mask_invite(ctx: &egui::Context, id: Id, value: &mut String) {
    let formatted = format_invite_code(value);
    if formatted == *value {
        return;
    }
    if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
        if let Some(range) = state.cursor.char_range() {
            let at = invite_cursor(value, range.primary.index);
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at))));
            state.store(ctx, id);
            ctx.request_repaint();
        }
    }
    *value = formatted;
}

/// Not held back while the server looks offline: the probe can fail where signing in works
/// (a slow network), and a sign-in that fails says why.
fn password_form(app: &mut DissonanceApp, ui: &mut Ui) {
    field(ui, t("landing.form.identifier"), &mut app.form_user, false, "", "", None);
    let pw = field(ui, t("start.password"), &mut app.form_pass, true, "", "", None);
    login_error(app, ui);
    let enter = pw.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let ready = !app.form_user.trim().is_empty() && !app.form_pass.is_empty() && !app.login_busy;
    let label = t(if app.login_busy { "start.signingIn" } else { "start.signIn" });
    if primary_button(ui, label, ready).clicked() || (enter && ready) {
        app.submit_password_login();
    }
    if link_button(ui, t("landing.form.forgot")) {
        app.switch_auth_tab(AuthTab::Forgot);
    }
}

/// "Forgot my password" (web mode `forgot`): the account's e-mail, a link by mail.
/// The answer never says whether the address has an account; the button counts
/// down the wait the server asks between two requests.
fn forgot_form(app: &mut DissonanceApp, ui: &mut Ui, offline: bool) {
    ui.vertical_centered(|ui| {
        code_step_art(ui, true);
        ui.add_space(8.0);
        if app.forgot_sent {
            ui.label(RichText::new(t("landing.form.forgotSentTitle")).font(theme::strong_font(20.0)).color(theme::text()));
            ui.add_space(6.0);
            ui.add(egui::Label::new(RichText::new(t("landing.form.forgotSent")).color(theme::text_muted())).halign(Align::Center).wrap());
        } else {
            ui.label(RichText::new(t("landing.form.forgot")).font(theme::strong_font(20.0)).color(theme::text()));
            ui.add_space(6.0);
            ui.add(egui::Label::new(RichText::new(t("landing.form.forgotLead")).color(theme::text_muted())).halign(Align::Center).wrap());
        }
    });
    ui.add_space(14.0);
    let email = field(ui, t("landing.form.email"), &mut app.form_email, false, "", "", None);
    login_error(app, ui);
    let wait = app.forgot_seconds_left();
    if wait > 0 {
        ui.ctx().request_repaint_after(Duration::from_millis(500));
    }
    let enter = email.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let ready = !app.form_email.trim().is_empty() && wait == 0 && !app.login_busy;
    let label = if app.login_busy {
        t("landing.form.forgotSending").to_string()
    } else if wait > 0 {
        tf("landing.form.forgotWait", &[("seconds", &wait.to_string())])
    } else {
        t("landing.form.forgotSend").to_string()
    };
    if (primary_button(ui, &label, ready && !offline).clicked() || (enter && ready)) && !offline {
        app.submit_forgot();
    }
    if link_button(ui, t("landing.form.backToSignIn")) {
        app.switch_auth_tab(AuthTab::SignIn);
    }
}

/// Sign-in step two (web `LandingAuthForm`): the six digits e-mailed to a new device
/// (`verification: "code"`), or the authenticator app's six digits (`"totp"`), with a
/// way out for people without the phone: a backup code. A picture says which app or
/// inbox to open, and the code goes in six boxes.
fn two_factor_step(app: &mut DissonanceApp, ui: &mut Ui, offline: bool) {
    let by_mail = app.login_by_mail;
    let backup = !by_mail && app.login_use_backup;
    let (title, hint) = match (by_mail, backup) {
        (true, _) => ("landing.form.codeTitle", "landing.form.codeHint"),
        (false, false) => ("landing.form.totpTitle", "landing.form.totpHint"),
        (false, true) => ("landing.form.totpBackupTitle", "landing.form.totpBackupHint"),
    };
    ui.vertical_centered(|ui| {
        if !backup {
            code_step_art(ui, by_mail);
            ui.add_space(8.0);
        }
        ui.label(RichText::new(t(title)).font(theme::strong_font(20.0)).color(theme::text()));
        ui.add_space(6.0);
        ui.add(egui::Label::new(RichText::new(t(hint)).color(theme::text_muted())).halign(Align::Center).wrap());
        if !by_mail && !backup {
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(RichText::new(t("landing.form.totpApps")).small().color(theme::text_faint()))
                    .halign(Align::Center)
                    .wrap(),
            );
        }
    });
    ui.add_space(14.0);

    let invalid = app.login_error.is_some() && app.form_code.is_empty();
    let resp = if backup {
        ui.label(RichText::new(t("landing.form.totpBackupLabel")).size(13.5).color(theme::text_muted()));
        ui.add_space(2.0);
        let r = backup_input(ui, &mut app.form_code, invalid);
        app.form_code = crate::views::two_factor::clean_code(&app.form_code, true);
        r
    } else {
        let r = code_boxes(ui, &mut app.form_code, invalid, app.login_busy);
        app.form_code = crate::views::two_factor::clean_code(&app.form_code, false);
        r
    };
    if !resp.has_focus() && app.form_code.is_empty() && !app.login_busy {
        resp.request_focus();
    }
    ui.add_space(10.0);
    login_error(app, ui);
    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let ready = crate::views::two_factor::code_complete(&app.form_code, backup) && !app.login_busy;
    let label = t(if app.login_busy { "landing.form.codeChecking" } else { "landing.form.codeSubmit" });
    if (primary_button(ui, label, ready && !offline).clicked() || (enter && ready)) && !offline {
        app.submit_two_factor_code();
    }
    if !by_mail {
        let text = t(if backup { "landing.form.totpAppLink" } else { "landing.form.totpBackupLink" });
        ui.add_space(8.0);
        let toggle = ui.vertical_centered(|ui| {
            ui.add(Button::new(RichText::new(text).color(theme::pal().text_brand)).frame(false))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        });
        if toggle.inner {
            app.login_use_backup = !backup;
            app.form_code.clear();
            app.clear_login_errors();
        }
    }
    ui.add_space(4.0);
    ui.vertical_centered(|ui| {
        let back = ui.add(Button::new(RichText::new(t("landing.form.codeBack")).color(theme::text_muted())).frame(false));
        if back.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            app.leave_two_factor_step();
        }
    });
}

/// The picture over the code step (the web's `CodeStepArt`): a phone showing a code and
/// its 30-second ring for the authenticator app, an e-mail with a check for the mailed code.
fn code_step_art(ui: &mut Ui, mail: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(120.0, 112.0), Sense::hover());
    let painter = ui.painter();
    let accent = theme::pal().accent;
    let at = |x: f32, y: f32| rect.min + Vec2::new(x, y);
    let body = crate::theme::pal().rail_bg;
    let edge = Stroke::new(2.0_f32, theme::pal().text_faint);
    let line = crate::theme::pal().border;
    painter.circle_filled(at(60.0, 56.0), 52.0, accent.gamma_multiply(0.14));
    if mail {
        let env = Rect::from_min_max(at(21.0, 30.0), at(99.0, 84.0));
        painter.rect(env, crate::theme::cr(9), body, edge, egui::StrokeKind::Inside);
        painter.add(egui::Shape::line(vec![at(23.0, 34.0), at(60.0, 62.0), at(97.0, 34.0)], edge));
        painter.circle(at(90.0, 82.0), 15.0, accent, Stroke::new(3.0_f32, theme::pal().panel_bg));
        painter.add(egui::Shape::line(
            vec![at(83.0, 82.0), at(88.0, 87.0), at(97.0, 77.0)],
            Stroke::new(3.0_f32, Color32::WHITE),
        ));
    } else {
        let phone = Rect::from_min_max(at(33.0, 8.0), at(87.0, 104.0));
        painter.rect(phone, crate::theme::cr(11), body, edge, egui::StrokeKind::Inside);
        painter.line_segment([at(52.0, 15.0), at(68.0, 15.0)], Stroke::new(3.0_f32, line));
        painter.text(at(60.0, 50.0), Align2::CENTER_CENTER, "482 915", FontId::monospace(11.0), Color32::WHITE);
        let centre = at(60.0, 78.0);
        painter.circle_stroke(centre, 10.0, Stroke::new(3.5_f32, line));
        // About 70% of the ring, from the top: the seconds left of the 30.
        let arc: Vec<egui::Pos2> = (0..=36)
            .map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 / 36.0 * std::f32::consts::TAU * 0.71;
                centre + Vec2::new(a.cos(), a.sin()) * 10.0
            })
            .collect();
        painter.add(egui::Shape::line(arc, Stroke::new(3.5_f32, accent)));
    }
}

/// Six digit boxes (the web's `CodeBoxes`). A real, see-through text field sits over them,
/// so typing, pasting and backspace work as in any field; the boxes only show what it
/// holds. The box where the next digit goes is lit, and typing stays at the end.
fn code_boxes(ui: &mut Ui, code: &mut String, invalid: bool, busy: bool) -> egui::Response {
    const N: usize = 6;
    let p = theme::pal();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::hover());
    let id = ui.id().with("code_boxes");

    // The field first, so its focus state is known when the boxes are drawn.
    let ctx = ui.ctx().clone();
    let mut out = ui
        .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            let v = ui.visuals_mut();
            v.text_cursor.stroke = Stroke::NONE;
            v.selection.bg_fill = Color32::TRANSPARENT;
            v.selection.stroke = Stroke::NONE;
            egui::TextEdit::singleline(code)
                .id(id)
                .frame(false)
                .text_color(Color32::TRANSPARENT)
                .desired_width(rect.width())
                .min_size(rect.size())
                .interactive(!busy)
                .show(ui)
        })
        .inner;
    let focused = out.response.has_focus();
    if focused {
        let end = code.chars().count();
        out.state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(end))));
        out.state.store(&ctx, id);
    }

    let gap = 8.0;
    let w = (rect.width() - gap * (N as f32 - 1.0)) / N as f32;
    let active = if focused { code.chars().count().min(N - 1) } else { usize::MAX };
    let digits: Vec<char> = code.chars().collect();
    let blink = (ctx.input(|i| i.time) * 1.6) as i64 % 2 == 0;
    if focused {
        ctx.request_repaint_after(Duration::from_millis(300));
    }
    let painter = ui.painter();
    for i in 0..N {
        let x = rect.left() + i as f32 * (w + gap);
        let cell = Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(w, rect.height()));
        let lit = i == active && !invalid;
        if lit {
            painter.rect_filled(cell.expand(3.0), crate::theme::cr(14), p.accent.gamma_multiply(0.28));
        }
        let border = if invalid { p.red } else if lit { p.accent } else { p.border };
        painter.rect(cell, crate::theme::cr(12), p.column, Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
        if let Some(d) = digits.get(i) {
            painter.text(cell.center(), Align2::CENTER_CENTER, d, FontId::monospace(24.0), p.text);
        } else if i == active && blink {
            painter.line_segment(
                [cell.center() - Vec2::new(0.0, 12.0), cell.center() + Vec2::new(0.0, 12.0)],
                Stroke::new(2.0_f32, p.accent),
            );
        }
    }
    out.response
}

/// The backup code field: one wide monospace box, like the web's.
fn backup_input(ui: &mut Ui, code: &mut String, invalid: bool) -> egui::Response {
    let p = theme::pal();
    let mut frame = Frame::new()
        .fill(p.column)
        .stroke(Stroke::new(1.0_f32, if invalid { p.red } else { p.border }))
        .corner_radius(crate::theme::cr(12))
        .inner_margin(Margin::symmetric(14, 12))
        .begin(ui);
    let resp = frame.content_ui.add(
        egui::TextEdit::singleline(code)
            .frame(false)
            .font(FontId::monospace(22.0))
            .horizontal_align(Align::Center)
            .hint_text(RichText::new("xxxx-xxxx").color(p.text_faint))
            .desired_width(f32::INFINITY)
            .margin(Margin::ZERO),
    );
    if resp.has_focus() && !invalid {
        frame.frame.stroke = Stroke::new(1.0_f32, p.accent);
    }
    frame.end(ui);
    resp
}

fn register_form(app: &mut DissonanceApp, ui: &mut Ui, offline: bool, registration: &str, bootstrap: bool, server_invites: bool) {
    if bootstrap {
        ui.label(
            RichText::new(t("start.firstUser"))
                .small()
                .color(theme::accent()),
        );
        ui.add_space(6.0);
    } else if registration == "closed" {
        ui.label(theme::muted(t("start.closed")));
        return;
    }
    let fe = app.field_errors.clone();
    // Same order as the web form: username, e-mail, password, confirmation,
    // display name, invite code.
    field(ui, t("start.username"), &mut app.form_user, false, "", "", fe.get("username"));
    field(ui, t("landing.form.email"), &mut app.form_email, false, "", "", fe.get("email"));
    field(ui, t("start.password"), &mut app.form_pass, true, "", "", fe.get("password"));
    field(ui, t("landing.form.confirmPassword"), &mut app.form_confirm, true, "", "", fe.get("password_confirmation"));
    let mismatch = !app.form_confirm.is_empty() && app.form_pass != app.form_confirm;
    if mismatch {
        ui.label(RichText::new(t("landing.form.passwordMismatch")).small().color(theme::red()));
        ui.add_space(6.0);
    }
    let mut last = field(ui, t("start.displayName"), &mut app.form_display, false, "", "", fe.get("display_name"));
    // The first account (empty server) types the setup code from the server log in the same field.
    let needs_invite = registration == "invite" || bootstrap;
    if needs_invite {
        let invite = field(
            ui,
            t(if bootstrap { "start.setupCode" } else { "start.inviteCode" }),
            &mut app.form_invite,
            false,
            "XXXX-XXXX-XXXX",
            if server_invites { t("start.inviteLinkHint") } else { "" },
            fe.get("invite_code"),
        );
        // A server's invite link stays as pasted; anything else is an account code.
        if !server_invites || server_invite_code(&app.form_invite).is_none() {
            mask_invite(ui.ctx(), invite.id, &mut app.form_invite);
        }
        last = invite;
    }
    login_error(app, ui);
    let enter = last.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let ready = !app.form_user.trim().is_empty()
        && !app.form_email.trim().is_empty()
        && !app.form_pass.is_empty()
        && !app.form_confirm.is_empty()
        && !mismatch
        && (!needs_invite || !app.form_invite.trim().is_empty())
        && !app.login_busy;
    let label = t(if app.login_busy { "start.creatingAccount" } else { "start.createAccount" });
    if (primary_button(ui, label, ready && !offline).clicked() || (enter && ready)) && !offline {
        app.submit_register(needs_invite);
    }
}

/// Under the card: the build. (No theme pill: like the web landing, this page
/// is always dark, so a theme switch would change nothing here.)
fn footer(_app: &mut DissonanceApp, ui: &mut Ui) {
    ui.label(theme::faint(format!("v{}", crate::build_info::label())));
}

/// Probes every listed server now and then.
fn refresh_health(app: &mut DissonanceApp) {
    let now = Instant::now();
    for url in app.servers.clone() {
        let every = if matches!(app.store.server_health(&url), ServerHealth::Offline(_)) { OFFLINE_RECHECK } else { RECHECK };
        let due = app.health_checked.get(&url).is_none_or(|t| now.duration_since(*t) > every);
        if due && !matches!(app.store.server_health(&url), ServerHealth::Checking) {
            app.health_checked.insert(url.clone(), now);
            let _ = app.cmd_tx.send(Cmd::CheckServer { url });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{format_invite_code, invite_cursor, server_invite_code};

    #[test]
    fn takes_the_code_of_a_server_invite_link() {
        assert_eq!(server_invite_code(" https://chat.example.com/app/invite/aBc_-123/ "), Some("aBc_-123"));
        assert_eq!(server_invite_code("/app/invite/aBcDeFgH"), Some("aBcDeFgH"));
        for text in ["", "K7QH-M3XP-9TWD", "aBcDeFgH", "/app/invite/", "/app/invite/a/../../x", "/app/admin"] {
            assert_eq!(server_invite_code(text), None);
        }
    }

    #[test]
    fn the_cursor_stays_after_what_was_just_typed() {
        // The fifth character is typed ("AAABC", cursor 5) and the mask turns it into
        // "AAAB-C": the cursor must end at 6, after the C (it used to stay at 5, before it).
        assert_eq!(invite_cursor("AAABC", 5), 6);
        assert_eq!(invite_cursor("AAAB-C", 6), 6);
        // Typing on: every new character lands at the end.
        assert_eq!(invite_cursor("AAAB-CD", 7), 7);
        assert_eq!(invite_cursor("AAAB-CDEF", 9), 9);
        // The sixth group opens: "AAAB-CDEFG" -> after the G.
        assert_eq!(invite_cursor("AAAB-CDEFG", 10), 11);
        // Before the dash it stays put; pasting a whole code goes to its end.
        assert_eq!(invite_cursor("AAAB", 4), 4);
        assert_eq!(invite_cursor("k7qh m3xp 9twd", 14), 14);
        assert_eq!(invite_cursor("", 0), 0);
        // Too long a paste can't leave the cursor past the mask.
        assert_eq!(invite_cursor("K7QHM3XP9TWDEXTRA", 17), 14);
    }

    #[test]
    fn invite_mask_matches_the_web() {
        assert_eq!(format_invite_code("k7qh m3xp 9twd"), "K7QH-M3XP-9TWD");
        assert_eq!(format_invite_code("K7QH-M3XP-9TWD"), "K7QH-M3XP-9TWD");
        // The dash only shows with a fifth character, so backspace never sticks on it.
        assert_eq!(format_invite_code("K7QH"), "K7QH");
        assert_eq!(format_invite_code("K7QHM"), "K7QH-M");
        assert_eq!(format_invite_code("K7QHM3XP9TWDEXTRA"), "K7QH-M3XP-9TWD");
    }
}
