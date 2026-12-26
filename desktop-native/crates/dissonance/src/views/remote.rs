//! Controle remoto in the UI (`dissonance_core::remote_control`): the
//! "Pedir controle" key on someone's live, the mouse and keyboard sent while
//! they allow it, and, on the computer being shared, the request to answer and
//! the notice that someone is in control (with "Retomar").

use crate::widgets::Tip as _;
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, RichText, Stroke, Vec2};

use crate::app::DissonanceApp;
use crate::i18n::{t, tf};
use crate::theme;
use dissonance_core::cmd::ControlCmd;
use dissonance_core::remote_control::{Asked, Button, InputEvent, MAX_CONTROL};
use dissonance_core::Cmd;

fn send(app: &DissonanceApp, c: ControlCmd) {
    let _ = app.cmd_tx.send(Cmd::Control(c));
}

/// Whether `user_id`'s app says it can be controlled (they share with the option on).
pub fn controllable(app: &DissonanceApp, user_id: &str) -> bool {
    app.store.voice_members().iter().any(|s| s.user_id == user_id && s.controllable) || demo_taken()
}

/// Screenshots: `DISSONANCE_CONTROL_DEMO=taken` shows the key of a watched live as taken by "Carla".
fn demo_taken() -> bool {
    std::env::var("DISSONANCE_CONTROL_DEMO").is_ok_and(|v| v == "taken")
}

/// Who controls `sharer`'s screen now (their name), when it is someone other than me:
/// one person at a time, so there is no asking until they give it back.
pub fn taken_by(app: &DissonanceApp, sharer: &str) -> Option<String> {
    if demo_taken() {
        return Some("Carla".into());
    }
    let seats = app.store.voice_members();
    let by = seats.iter().find(|s| s.user_id == sharer)?.controlled_by.clone()?;
    if app.store.me().is_some_and(|me| me.id == by) {
        return None;
    }
    Some(seats.iter().find(|s| s.user_id == by).map(|s| s.display_name.clone()).unwrap_or_default())
}

/// Where my request to `sharer` stands.
pub fn asked(app: &DissonanceApp, sharer: &str) -> Asked {
    app.store.control_view(|c| c.asked.get(sharer).copied().unwrap_or_default())
}

/// The corner key: asks, withdraws the request, or gives control back.
pub fn toggle_request(app: &mut DissonanceApp, sharer: &str) {
    match asked(app, sharer) {
        // Taken by someone else: nothing to ask.
        Asked::Idle if taken_by(app, sharer).is_some() => {}
        Asked::Idle => send(app, ControlCmd::Request { sharer: sharer.to_string() }),
        Asked::Pending | Asked::Granted => {
            send(app, ControlCmd::Release { sharer: sharer.to_string() });
            app.control_mods = egui::Modifiers::NONE;
        }
    }
}

/// The key's label and whether it shows as on.
pub fn key_label(app: &DissonanceApp, sharer: &str) -> (&'static str, bool) {
    match asked(app, sharer) {
        Asked::Idle => ("control.request", false),
        Asked::Pending => ("control.waiting", true),
        Asked::Granted => ("control.release", true),
    }
}

/// KeyboardEvent.code for an egui key (the codes the other side knows), or None.
fn key_code(key: egui::Key) -> Option<String> {
    use egui::Key as K;
    let name = key.name();
    if name.len() == 1 && name.as_bytes()[0].is_ascii_uppercase() {
        return Some(format!("Key{name}"));
    }
    if name.len() == 1 && name.as_bytes()[0].is_ascii_digit() {
        return Some(format!("Digit{name}"));
    }
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
        return Some(format!("F{n}"));
    }
    Some(
        match key {
            K::ArrowDown => "ArrowDown",
            K::ArrowLeft => "ArrowLeft",
            K::ArrowRight => "ArrowRight",
            K::ArrowUp => "ArrowUp",
            K::Escape => "Escape",
            K::Tab => "Tab",
            K::Backspace => "Backspace",
            K::Enter => "Enter",
            K::Space => "Space",
            K::Insert => "Insert",
            K::Delete => "Delete",
            K::Home => "Home",
            K::End => "End",
            K::PageUp => "PageUp",
            K::PageDown => "PageDown",
            K::Minus => "Minus",
            K::Equals => "Equal",
            K::Comma => "Comma",
            K::Period => "Period",
            K::Slash => "Slash",
            K::Backslash => "Backslash",
            K::Semicolon => "Semicolon",
            K::Quote => "Quote",
            K::OpenBracket => "BracketLeft",
            K::CloseBracket => "BracketRight",
            K::Backtick => "Backquote",
            _ => return None,
        }
        .to_string(),
    )
}

/// Whether `sharer` said just now that they are using their mouse
/// (screenshots: `DISSONANCE_CONTROL_DEMO=busy`).
fn owner_busy(app: &DissonanceApp, sharer: &str) -> bool {
    app.store.control_view(|c| c.owner_busy(sharer)) || demo_busy()
}

fn demo_busy() -> bool {
    std::env::var("DISSONANCE_CONTROL_DEMO").is_ok_and(|v| v == "busy")
}

/// "Ana está usando o mouse", over the top of their picture.
fn busy_note(app: &DissonanceApp, ui: &egui::Ui, img: Rect, sharer: &str) {
    let name = app.store.voice_members().iter().find(|s| s.user_id == sharer).map(|s| s.display_name.clone()).unwrap_or_default();
    let text = tf("control.ownerBusy", &[("name", &name)]);
    let painter = ui.painter().with_clip_rect(img);
    let icon = painter.layout_no_wrap(crate::icons::MOUSE_POINTER_CLICK.to_string(), egui::FontId::proportional(14.0), Color32::WHITE);
    let label = painter.layout_no_wrap(text, theme::strong_font(12.0), Color32::WHITE);
    let size = Vec2::new(12.0 + icon.size().x + 8.0 + label.size().x + 12.0, 30.0);
    let pill = Rect::from_center_size(Pos2::new(img.center().x, img.top() + 12.0 + size.y / 2.0), size);
    painter.rect_filled(pill, crate::theme::cr(15), Color32::from_black_alpha(200));
    painter.galley(Pos2::new(pill.left() + 12.0, pill.center().y - icon.size().y / 2.0), icon.clone(), Color32::WHITE);
    painter.galley(Pos2::new(pill.left() + 12.0 + icon.size().x + 8.0, pill.center().y - label.size().y / 2.0), label, Color32::WHITE);
}

/// While `sharer` lets me control: the pointer, the buttons, the wheel and the keys over their
/// picture (`img`) go to their computer. True when it took the input (nothing else reacts to it).
pub fn capture(app: &mut DissonanceApp, ui: &mut egui::Ui, img: Rect, sharer: &str) -> bool {
    if (asked(app, sharer) != Asked::Granted && !demo_busy()) || img.width() < 2.0 || img.height() < 2.0 {
        return false;
    }
    let resp = ui.interact(img, ui.id().with(("remote_control", sharer)), egui::Sense::click_and_drag());
    let over = resp.hovered() || resp.is_pointer_button_down_on();
    // A thin accent frame says the picture is live under my mouse.
    ui.painter().rect_stroke(img, CornerRadius::ZERO, Stroke::new(2.0_f32, theme::pal().accent), egui::StrokeKind::Inside);
    // The person sharing is using their mouse: mine waits (they come first), and it says so.
    let waits = owner_busy(app, sharer);
    if waits {
        busy_note(app, ui, img, sharer);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
    }
    if !over {
        return false;
    }
    ui.ctx().set_cursor_icon(if waits { egui::CursorIcon::NotAllowed } else { egui::CursorIcon::Crosshair });
    let to_unit = |p: Pos2| (((p.x - img.left()) / img.width()).clamp(0.0, 1.0), ((p.y - img.top()) / img.height()).clamp(0.0, 1.0));
    let typing_elsewhere = ui.ctx().wants_keyboard_input();
    let mut events = Vec::new();
    let mut last_move = None;
    let mods = ui.input(|i| i.modifiers);
    ui.input(|i| {
        for e in &i.events {
            match e {
                egui::Event::PointerMoved(p) => last_move = Some(to_unit(*p)),
                egui::Event::PointerButton { pos, button, pressed, .. } => {
                    let b = match button {
                        egui::PointerButton::Primary => Button::Left,
                        egui::PointerButton::Secondary => Button::Right,
                        egui::PointerButton::Middle => Button::Middle,
                        _ => continue,
                    };
                    let (x, y) = to_unit(*pos);
                    if let Some((mx, my)) = last_move.take() {
                        events.push(InputEvent::Move { x: mx, y: my });
                    }
                    events.push(InputEvent::Button { button: b, down: *pressed, x, y });
                }
                egui::Event::MouseWheel { unit, delta, .. } => {
                    let scale = match unit {
                        egui::MouseWheelUnit::Point => 1.0,
                        egui::MouseWheelUnit::Line => 40.0,
                        egui::MouseWheelUnit::Page => 400.0,
                    };
                    // egui's wheel is "content moves", the browser's is "scroll by": opposite signs.
                    events.push(InputEvent::Wheel { dx: (-delta.x * scale) as i32, dy: (-delta.y * scale) as i32 });
                }
                egui::Event::Key { key, physical_key, pressed, repeat, .. } if !typing_elsewhere && !*repeat => {
                    if let Some(code) = key_code(physical_key.unwrap_or(*key)) {
                        events.push(InputEvent::Key { code, down: *pressed });
                    }
                }
                _ => {}
            }
        }
    });
    if let Some((x, y)) = last_move {
        events.push(InputEvent::Move { x, y });
    }
    // Shift, Ctrl and Alt are not key events in egui: their changes are sent as keys.
    if !typing_elsewhere {
        let before = app.control_mods;
        for (now, was, code) in [(mods.shift, before.shift, "ShiftLeft"), (mods.ctrl, before.ctrl, "ControlLeft"), (mods.alt, before.alt, "AltLeft")] {
            if now != was {
                events.insert(0, InputEvent::Key { code: code.to_string(), down: now });
            }
        }
        app.control_mods = mods;
    }
    if !events.is_empty() {
        send(app, ControlCmd::Input { sharer: sharer.to_string(), events });
    }
    true
}

/// The notice's white key: "Retomar" and, beside it, the shortcut that does the same from
/// anywhere (`dissonance_core::remote_control::take_back_keys`), so it is learned by seeing it.
fn take_back_key(ui: &mut egui::Ui) -> egui::Response {
    let p = theme::pal();
    let keys = super::keybind::label(&dissonance_core::remote_control::take_back_keys());
    let label = ui.painter().layout_no_wrap(t("control.takeBack").to_string(), theme::strong_font(12.0), p.red);
    let keys = ui.painter().layout_no_wrap(keys, egui::FontId::proportional(11.0), p.red);
    const PAD: f32 = 10.0;
    const CHIP_PAD: f32 = 6.0;
    const INSET: f32 = 4.0;
    let width = PAD + label.size().x + 8.0 + CHIP_PAD * 2.0 + keys.size().x + INSET;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 28.0), egui::Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, crate::theme::cr(8), if resp.hovered() { Color32::from_gray(0xEC) } else { Color32::WHITE });
    painter.galley(Pos2::new(rect.left() + PAD, rect.center().y - label.size().y / 2.0), label, p.red);
    let chip = Rect::from_min_max(Pos2::new(rect.right() - INSET - CHIP_PAD * 2.0 - keys.size().x, rect.top() + INSET), Pos2::new(rect.right() - INSET, rect.bottom() - INSET));
    painter.rect_filled(chip, crate::theme::cr(5), p.red.gamma_multiply(0.14));
    painter.galley(Pos2::new(chip.left() + CHIP_PAD, chip.center().y - keys.size().y / 2.0), keys, p.red);
    resp
}

/// On the computer being shared: a request to answer, and while someone controls, the notice
/// with "Retomar" and the time left. Called every frame.
pub fn prompts(app: &mut DissonanceApp, ctx: &egui::Context) {
    let (mut request, mut controller) = app.store.control_view(|c| (c.requests.first().cloned(), c.controller.clone()));
    // Screenshots: `DISSONANCE_CONTROL_DEMO=request|notice` shows the request or the notice.
    match std::env::var("DISSONANCE_CONTROL_DEMO").as_deref() {
        Ok("request") => request = Some(("demo".into(), "Bruno".into())),
        Ok("notice") => {
            controller = Some(dissonance_core::remote_control::Controller { identity: "demo".into(), name: "Bruno".into(), since: std::time::Instant::now() })
        }
        _ => {}
    }
    let p = theme::pal();

    if let Some(c) = &controller {
        let left = MAX_CONTROL.saturating_sub(c.since.elapsed());
        if left.is_zero() {
            send(app, ControlCmd::TakeBack);
        }
        // Under the app's own title bar (Windows), which covered it at the very top, and
        // under the chat's 48 px header, so it hides none of the header's keys.
        let top = if crate::titlebar::enabled() { crate::titlebar::HEIGHT } else { 0.0 } + 48.0 + 8.0;
        egui::Area::new(egui::Id::new("control_notice"))
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, top))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::NONE.fill(p.red).corner_radius(crate::theme::cr(12)).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        ui.label(RichText::new(crate::icons::MOUSE_POINTER_CLICK).size(15.0).color(Color32::WHITE));
                        let minutes = (left.as_secs() + 59) / 60;
                        let text = tf("control.controlling", &[("name", &c.name), ("minutes", &minutes.to_string())]);
                        ui.label(RichText::new(text).font(theme::strong_font(13.0)).color(Color32::WHITE));
                        if take_back_key(ui).tip(t("control.takeBackTip")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            send(app, ControlCmd::TakeBack);
                        }
                    });
                });
            });
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    }

    let Some((identity, name)) = request else { return };
    let mut answer = None;
    egui::Modal::new(egui::Id::new("control_request"))
        .frame(Frame::NONE.fill(p.surface).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(crate::theme::cr(16)).inner_margin(Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(420.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new(tf("control.askTitle", &[("name", &name)])).font(theme::strong_font(16.0)).color(p.text));
            ui.add_space(8.0);
            ui.add(egui::Label::new(RichText::new(t("control.askBody")).size(12.0).color(p.text_muted)).wrap_mode(egui::TextWrapMode::Wrap));
            ui.add_space(20.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let allow = egui::Button::new(RichText::new(t("control.allow")).font(theme::strong_font(12.0)).color(Color32::WHITE))
                    .fill(p.accent)
                    .stroke(Stroke::NONE)
                    .corner_radius(crate::theme::cr(12))
                    .min_size(Vec2::new(0.0, 32.0));
                if ui.add(allow).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    answer = Some(true);
                }
                let deny = egui::Button::new(RichText::new(t("control.deny")).font(theme::strong_font(12.0)).color(p.text_muted))
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .corner_radius(crate::theme::cr(12))
                    .min_size(Vec2::new(0.0, 32.0));
                if ui.add(deny).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    answer = Some(false);
                }
            });
        });
    match answer {
        Some(true) => send(app, ControlCmd::Grant { identity }),
        Some(false) => send(app, ControlCmd::Deny { identity }),
        None => {}
    }
}
