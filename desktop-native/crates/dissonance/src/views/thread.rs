//! Threads (the web's `ThreadPanel`, `ThreadChip`, `ThreadsButton`).
//!
//! A thread is a channel: its messages live under `channel:<thread id>` and the
//! core keeps that topic joined while the panel is open (`Cmd::OpenThread`).
//! The panel takes the member list's place: header (follow, the menu to rename,
//! archive and delete, close), the message it started from, its messages (the
//! chat's own list) and a composer of its own (text; `Cmd::InThread`).

use crate::widgets::Tip as _;
use crate::app::{Confirm, DissonanceApp};
use crate::i18n::{t, tf, time_ago, tn};
use crate::widgets::{self, IconButton};
use crate::{icons, theme};
use dissonance_core::models::{Message, ThreadSummary};
use dissonance_core::Cmd;
use egui::{Align, Align2, Color32, Context, CornerRadius, FontId, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};

/// A thread being named: started from `msg_id`, or the open one renamed (`None`).
#[derive(Clone)]
pub struct ThreadNaming {
    pub msg_id: Option<String>,
    pub name: String,
}

/// The default name: the message's first line, cut at 40 (as the server does).
pub fn default_name(content: &str) -> String {
    let first: String = content.lines().next().unwrap_or("").trim().chars().take(40).collect();
    if first.is_empty() {
        t("thread.defaultName").to_string()
    } else {
        first
    }
}

/// "{count} mensagens · última: 5min".
fn counts(t: &ThreadSummary) -> String {
    let mut s = tn("thread.messages", t.message_count as i64, &[]);
    match t.last_message_at.as_deref().and_then(parse_time) {
        Some(at) => s.push_str(&format!(" · {}", tf("thread.lastAt", &[("time", &time_ago(&at))]))),
        None => s.push_str(&format!(" · {}", crate::i18n::t("thread.noMessages"))),
    }
    s
}

fn parse_time(d: &str) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    let d = if d.ends_with('Z') || d.contains('+') { d.to_string() } else { format!("{d}Z") };
    chrono::DateTime::parse_from_rfc3339(&d).ok()
}

/// Whether the message's actions should offer threads: a saved message of a
/// server text channel (not in a thread).
pub fn threadable(app: &DissonanceApp, msg: &Message) -> bool {
    !msg.is_local()
        && !msg.deleted
        && msg.channel_id.as_deref().is_some_and(|c| app.store.thread_key().as_deref() != Some(&format!("channel:{c}")))
        && super::current_server(app).is_some_and(|d| d.channels.iter().any(|c| Some(&c.id) == msg.channel_id.as_ref() && c.channel_type == "text"))
}

/// The hover tool / menu action: open its thread, or name a new one.
pub fn act(app: &mut DissonanceApp, msg: &Message) {
    match &msg.thread {
        Some(th) => {
            let _ = app.cmd_tx.send(Cmd::OpenThread { thread_id: th.id.clone() });
        }
        None => app.thread_naming = Some(ThreadNaming { msg_id: Some(msg.id.clone()), name: default_name(&msg.content) }),
    }
}

/// The summary under the message it started from (web `ThreadChip`).
pub fn chip(app: &mut DissonanceApp, ui: &mut Ui, th: &ThreadSummary) {
    let p = theme::pal();
    ui.add_space(6.0);
    let line2 = if th.archived { format!("{} · {}", counts(th), t("thread.archived")) } else { counts(th) };
    let title = ui.painter().layout_no_wrap(th.name.clone(), theme::strong_font(14.0), p.text);
    let sub = ui.painter().layout_no_wrap(line2, FontId::proportional(12.0), p.text_faint);
    let w = (12.0 + 16.0 + 10.0 + title.size().x.max(sub.size().x) + 10.0 + 15.0 + 12.0).min(432.0_f32.min(ui.available_width()));
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 50.0), Sense::click());
    let hover = resp.hovered();
    ui.painter().rect(
        r,
        crate::theme::cr(8),
        if hover { p.surface } else { p.panel_bg },
        Stroke::new(1.0_f32, if hover { p.accent.gamma_multiply(0.5) } else { theme::line() }),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(egui::pos2(r.left() + 12.0 + 8.0, r.center().y), Align2::CENTER_CENTER, icons::MESSAGES_SQUARE, FontId::proportional(16.0), p.accent);
    let text_x = r.left() + 12.0 + 16.0 + 10.0;
    let clip = egui::Rect::from_min_max(egui::pos2(text_x, r.top()), egui::pos2(r.right() - 30.0, r.bottom()));
    ui.painter().with_clip_rect(clip).galley(egui::pos2(text_x, r.top() + 8.0), title, p.text);
    ui.painter().with_clip_rect(clip).galley(egui::pos2(text_x, r.top() + 27.0), sub, p.text_faint);
    ui.painter().text(egui::pos2(r.right() - 14.0, r.center().y), Align2::CENTER_CENTER, icons::CHEVRON_RIGHT, FontId::proportional(15.0), p.text_faint);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        let _ = app.cmd_tx.send(Cmd::OpenThread { thread_id: th.id.clone() });
    }
}

/// The channel header's "Threads": the channel's threads, active then archived.
pub fn list_button(app: &mut DissonanceApp, ui: &mut Ui, channel_id: &str) {
    let p = theme::pal();
    let resp = ui.add(IconButton::new(icons::MESSAGES_SQUARE, t("thread.list")).size(32.0, 17.0));
    let popup = ui.make_persistent_id("threads_popup");
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
        let _ = app.cmd_tx.send(Cmd::LoadThreads);
    }
    egui::popup::popup_below_widget(ui, popup, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_width(300.0);
        ui.label(RichText::new(format!("{}  {}", icons::MESSAGES_SQUARE, t("thread.list"))).font(theme::strong_font(14.0)).color(p.text));
        ui.add_space(4.0);
        widgets::hline(ui);
        ui.add_space(6.0);
        let Some(list) = app.store.threads(channel_id) else {
            ui.label(theme::muted(t("common.loading")));
            return;
        };
        if list.is_empty() {
            ui.add(egui::Label::new(RichText::new(t("thread.none")).size(12.0).color(p.text_faint)).wrap());
            return;
        }
        let mut open: Option<String> = None;
        ScrollArea::vertical().max_height(300.0).auto_shrink([false, true]).show(ui, |ui| {
            let mut row = |ui: &mut Ui, th: &ThreadSummary| {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, crate::theme::cr(8), p.hover_bg);
                }
                ui.painter().text(egui::pos2(r.left() + 10.0, r.top() + 14.0), Align2::LEFT_CENTER, &th.name, theme::strong_font(14.0), p.text);
                ui.painter().text(egui::pos2(r.left() + 10.0, r.top() + 31.0), Align2::LEFT_CENTER, counts(th), FontId::proportional(12.0), p.text_faint);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    open = Some(th.id.clone());
                }
            };
            for th in list.iter().filter(|x| !x.archived) {
                row(ui, th);
            }
            if list.iter().any(|x| x.archived) {
                ui.add_space(6.0);
                ui.label(RichText::new(t("thread.archivedList").to_uppercase()).font(theme::strong_font(10.0)).color(p.text_faint));
                for th in list.iter().filter(|x| x.archived) {
                    row(ui, th);
                }
            }
        });
        if let Some(id) = open {
            let _ = app.cmd_tx.send(Cmd::OpenThread { thread_id: id });
            ui.memory_mut(|m| m.close_popup());
        }
    });
}

/// The open thread beside its channel, where the member list is.
pub fn panel(app: &mut DissonanceApp, ctx: &Context, th: &ThreadSummary) {
    let p = theme::pal();
    let key = format!("channel:{}", th.id);
    let width = 420.0_f32.min(ctx.screen_rect().width() * 0.45);
    egui::SidePanel::right("thread_panel")
        .exact_width(width)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(theme::main_bg()))
        .show(ctx, |ui| {
            let r = ui.max_rect();
            // Files dropped here go to the thread's box.
            app.thread_panel_rect = Some(r);
            ui.painter().vline(r.left() + 0.5, r.y_range(), Stroke::new(1.0_f32, theme::line()));
            header(app, ui, th);
            starter(app, ui, th);
            // The composer at the bottom first, the list takes the rest.
            egui::TopBottomPanel::bottom("thread_composer")
                .show_separator_line(false)
                .frame(Frame::NONE.inner_margin(Margin { left: 16, right: 16, top: 4, bottom: 16 }))
                .show_inside(ui, |ui| {
                    if th.archived {
                        ui.label(RichText::new(t("thread.archivedNote")).size(12.0).color(p.text_faint));
                        ui.add_space(4.0);
                    }
                    super::chat::thread_box(app, ui, &key);
                });
            super::chat::thread_messages(app, ui, &key);
        });
}

fn header(app: &mut DissonanceApp, ui: &mut Ui, th: &ThreadSummary) {
    let p = theme::pal();
    let manage = can_manage(app, th);
    Frame::NONE.fill(theme::column()).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(icons::MESSAGES_SQUARE).size(18.0).color(p.accent));
            ui.allocate_ui(Vec2::new(ui.available_width() - 110.0, 32.0), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    crate::widgets::cut_label(ui, egui::Label::new(RichText::new(&th.name).font(theme::strong_font(15.0)).color(p.text)).truncate());
                    let mut sub = tn("thread.messages", th.message_count as i64, &[]);
                    if th.archived {
                        sub.push_str(&format!(" · {}", t("thread.archived")));
                    }
                    ui.label(RichText::new(sub).size(11.0).color(p.text_faint));
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(IconButton::new(icons::X, t("common.close")).size(32.0, 18.0)).clicked() {
                    let _ = app.cmd_tx.send(Cmd::CloseThread);
                }
                if manage {
                    let more = ui.add(IconButton::new(icons::ELLIPSIS, t("thread.more")).size(32.0, 17.0));
                    let popup = ui.make_persistent_id("thread_menu");
                    if more.clicked() {
                        ui.memory_mut(|m| m.toggle_popup(popup));
                    }
                    egui::popup::popup_below_widget(ui, popup, &more, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                        ui.set_min_width(180.0);
                        if ui.add(widgets::MenuItem::new(t("thread.rename")).icon(icons::PENCIL)).clicked() {
                            app.thread_naming = Some(ThreadNaming { msg_id: None, name: th.name.clone() });
                        }
                        let (label, icon) = if th.archived { (t("thread.unarchive"), icons::ARCHIVE_RESTORE) } else { (t("thread.archive"), icons::ARCHIVE) };
                        if ui.add(widgets::MenuItem::new(label).icon(icon)).clicked() {
                            let _ = app.cmd_tx.send(Cmd::ArchiveThread { archived: !th.archived });
                        }
                        widgets::menu_separator(ui);
                        if ui.add(widgets::MenuItem::new(t("thread.delete")).icon(icons::TRASH_2).danger()).clicked() {
                            app.confirm = Some(Confirm::DeleteThread(th.name.clone()));
                        }
                    });
                }
                let following = th.following.unwrap_or(false);
                let (icon, tip) = if following { (icons::BELL, t("thread.unfollow")) } else { (icons::BELL_OFF, t("thread.follow")) };
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, crate::theme::cr(8), p.surface);
                }
                ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(17.0), if following { p.accent } else { p.text_faint });
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip).clicked() {
                    let _ = app.cmd_tx.send(Cmd::FollowThread { follow: !following });
                }
            });
        });
    });
    let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(line, CornerRadius::ZERO, theme::line());
}

/// "Começou em": the message it started from, formatted, kept short.
fn starter(app: &mut DissonanceApp, ui: &mut Ui, th: &ThreadSummary) {
    let p = theme::pal();
    let parent = format!("channel:{}", th.parent_channel_id);
    let Some(msg) = app.store.messages(&parent).iter().cloned().find(|m| m.id == th.parent_message_id && !m.deleted) else { return };
    let base = app.store.base_url();
    Frame::NONE.inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(t("thread.startedFrom").to_uppercase()).font(theme::strong_font(10.0)).color(p.text_faint));
        ui.label(RichText::new(&msg.author_name).font(theme::strong_font(14.0)).color(p.text));
        // At most ~6 lines: the whole message is in the channel.
        let max = 140.0;
        let inner = egui::ScrollArea::vertical()
            .id_salt(("thread_starter", &th.id))
            .max_height(max)
            .enable_scrolling(false)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                super::markdown::show(ui, &msg.content, None, super::markdown::Images { links: Some(&msg.images), base: base.as_deref() });
            });
        if inner.content_size.y > max {
            let r = inner.inner_rect;
            let fade = egui::Rect::from_min_max(egui::pos2(r.left(), r.bottom() - 18.0), r.max);
            let mesh = gradient(fade, theme::main_bg());
            ui.painter().add(mesh);
        }
    });
    let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(line, CornerRadius::ZERO, theme::line());
}

/// Transparent at the top to `color` at the bottom.
fn gradient(r: egui::Rect, color: Color32) -> egui::Shape {
    let mut mesh = egui::Mesh::default();
    let clear = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0);
    mesh.colored_vertex(r.left_top(), clear);
    mesh.colored_vertex(r.right_top(), clear);
    mesh.colored_vertex(r.left_bottom(), color);
    mesh.colored_vertex(r.right_bottom(), color);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    egui::Shape::mesh(mesh)
}

fn can_manage(app: &DissonanceApp, th: &ThreadSummary) -> bool {
    let me = app.store.me().map(|m| m.id.to_lowercase());
    me.is_some() && th.starter_id.as_ref().map(|s| s.to_lowercase()) == me || super::chat::can_pin_public(app)
}

/// The thread name dialog: start one from a message, or rename the open one.
pub fn naming_dialog(app: &mut DissonanceApp, ctx: &Context) {
    // Screenshot runs: `DISSONANCE_OPEN=thread:<id>` opens it once the channel is shown.
    if crate::shot::Shot::active() {
        static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Some(id) = std::env::var("DISSONANCE_OPEN").ok().and_then(|v| v.strip_prefix("thread:").map(str::to_string)) {
            if app.store.active_topic_key().is_some_and(|k| !app.store.messages(&k).is_empty()) && !DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
                let _ = app.cmd_tx.send(Cmd::OpenThread { thread_id: id });
            }
        }
    }
    let Some(mut naming) = app.thread_naming.take() else { return };
    let p = theme::pal();
    let mut close = false;
    let mut submit = false;
    let title = t(if naming.msg_id.is_some() { "thread.create" } else { "thread.rename" });
    let m = egui::Modal::new(egui::Id::new("thread_naming"))
        .frame(Frame::NONE.fill(p.column).corner_radius(crate::theme::cr(14)).stroke(Stroke::new(1.0_f32, p.border)).inner_margin(Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(360.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(icons::MESSAGES_SQUARE).size(17.0).color(p.accent));
                ui.label(RichText::new(title).font(theme::strong_font(16.0)).color(p.text));
            });
            ui.add_space(12.0);
            ui.label(RichText::new(t("thread.name").to_uppercase()).font(theme::strong_font(10.0)).color(p.text_faint));
            let r = ui.add(egui::TextEdit::singleline(&mut naming.name).char_limit(100).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
            if !r.has_focus() && ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            submit |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let ok = !naming.name.trim().is_empty();
                    let label = t(if naming.msg_id.is_some() { "thread.createAction" } else { "common.save" });
                    let b = egui::Button::new(RichText::new(label).font(theme::strong_font(14.0)).color(Color32::WHITE))
                        .fill(if ok { p.accent } else { p.accent.gamma_multiply(0.5) })
                        .corner_radius(crate::theme::cr(8))
                        .min_size(Vec2::new(90.0, 36.0));
                    if ui.add_enabled(ok, b).clicked() {
                        submit = true;
                    }
                    if ui.add(egui::Button::new(RichText::new(t("common.cancel")).size(14.0).color(p.text)).frame(false)).clicked() {
                        close = true;
                    }
                });
            });
        });
    if m.should_close() {
        close = true;
    }
    if submit && !naming.name.trim().is_empty() {
        let name = naming.name.trim().to_string();
        let _ = app.cmd_tx.send(match naming.msg_id.take() {
            Some(message_id) => Cmd::StartThread { message_id, name },
            None => Cmd::RenameThread { name },
        });
        close = true;
    }
    if !close {
        app.thread_naming = Some(naming);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_the_first_line_like_the_server() {
        // The blank case reads text in the current language, which other tests switch.
        let _turn = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(default_name("linha um\nlinha dois"), "linha um");
        assert_eq!(default_name(&"x".repeat(60)).chars().count(), 40);
        assert!(!default_name("   ").trim().is_empty());
    }
}
