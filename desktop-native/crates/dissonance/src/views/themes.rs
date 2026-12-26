//! Themes (web `components/settings/AppearanceSettings.tsx`, `components/theme/*`): my themes
//! and the community gallery under Settings → Appearance, the theme editor docked on the right
//! over the real app (everything changes live while editing), and the bar of a gallery theme
//! being tried.
//!
//! Custom themes live in the account (`dissonance_core::themes`); each one is also kept as a
//! file in the themes folder (`custom-<id>.json`), so the app paints it before the server
//! answers, and the theme library reads it like any user theme.

use crate::widgets::Tip as _;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use dissonance_core::theme_gen::{self, Colors, Source};
use dissonance_core::themes::{self, CustomTheme, GallerySort, ThemeBody};
use dissonance_core::{Cmd, CoreEvent};
use egui::{Align, Align2, Color32, Context, FontId, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};

use crate::app::{DissonanceApp, ToastKind};
use crate::i18n::{t, tf, tn};
use crate::icons;
use crate::theme::{self, ThemeFile};
use crate::widgets::{self, Btn, IconButton, Kind, MenuItem};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Mine,
    Community,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum GalleryState {
    #[default]
    Idle,
    Loading,
    Ready,
    Failed,
}

/// A theme being made or changed.
#[derive(Clone)]
pub struct Editor {
    /// The theme of mine being changed; `None` for a new one.
    editing_id: Option<String>,
    name: String,
    description: String,
    dark: bool,
    colors: Colors,
    radius: f32,
    /// The typeface (`theme::FONTS`).
    font: String,
    /// `default` or `pixel`.
    style: String,
    source: Source,
    overrides: Vec<String>,
    dirty: bool,
    confirm_discard: bool,
    saving: bool,
    /// The hex being typed per token.
    typing: HashMap<String, String>,
}

struct Publish {
    id: String,
    name: String,
    description: String,
}

/// What the themes keep between frames.
#[derive(Default)]
pub struct ThemesUi {
    pub tab: Tab,
    /// The account's and the gallery's themes I know, by id (who made it, uses, published).
    known: HashMap<String, CustomTheme>,
    asked_mine: bool,
    gallery: Vec<CustomTheme>,
    gallery_state: GalleryState,
    gallery_page: u32,
    gallery_more: bool,
    sort: GallerySort,
    base: Option<&'static str>,
    query: String,
    /// The query the gallery shows, and when typing last changed it.
    query_sent: String,
    typed_at: Option<Instant>,
    pub editor: Option<Editor>,
    trying: Option<CustomTheme>,
    publishing: Option<Publish>,
    confirm_delete: Option<String>,
    seed: u64,
    /// Screenshot runs: open the editor on the first frame.
    shot_editor: bool,
}

impl ThemesUi {
    /// Screenshot runs: `DISSONANCE_SCREEN=theme-editor` opens the editor (on the theme in use),
    /// `settings:appearance:community` shows the gallery.
    pub fn from_screen() -> Self {
        let screen = std::env::var("DISSONANCE_SCREEN").unwrap_or_default();
        Self {
            shot_editor: screen.starts_with("theme-editor"),
            tab: if screen.ends_with(":community") { Tab::Community } else { Tab::Mine },
            ..Default::default()
        }
    }
}

/// Screenshot runs: the editor, once signed in.
pub fn shot(app: &mut DissonanceApp, ctx: &Context) {
    if std::mem::take(&mut app.themes.shot_editor) {
        create(app, ctx);
        // `theme-editor:demo`: a font and the elements' own colors, to see them.
        if std::env::var("DISSONANCE_SCREEN").is_ok_and(|v| v.ends_with(":demo")) {
            if let Some(e) = &mut app.themes.editor {
                e.font = "nunito".into();
                for (k, v) in [("el-sidebar", "#1D1340"), ("el-header", "#2A1B5C"), ("el-send", "#FF3D7F"), ("el-mine", "#1F2A1F")] {
                    e.set_color(k, v.into());
                }
                theme::set_preview(Some(e.file()));
                theme::apply(ctx, &app.theme_lib, &app.appearance);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The server's answers
// ---------------------------------------------------------------------------

fn reload(app: &mut DissonanceApp, ctx: &Context) {
    app.theme_lib = theme::ThemeLibrary::load();
    // The theme on screen is gone (deleted elsewhere): back to dark.
    if app.theme_lib.get(&app.appearance.theme).is_none() {
        let mut a = app.appearance.clone();
        a.theme = "dark".into();
        app.set_appearance(ctx, a);
    } else {
        theme::apply(ctx, &app.theme_lib, &app.appearance);
    }
}

/// Keeps a theme as a file (the community ones with their author's name).
fn keep(t: &CustomTheme) {
    let mut file = ThemeFile::from_custom(t);
    if !t.mine {
        file.author = t.author.as_ref().and_then(|a| a.name.clone()).or(Some(String::new()));
    }
    if let Err(e) = file.save() {
        tracing::warn!("theme file not saved: {e}");
    }
}

/// Puts a custom theme on screen.
fn select(app: &mut DissonanceApp, ctx: &Context, id: &str) {
    let mut a = app.appearance.clone();
    a.theme = themes::key(id);
    a.accent = None;
    app.set_appearance(ctx, a);
}

pub fn on_event(app: &mut DissonanceApp, ctx: &Context, ev: &CoreEvent) {
    match ev {
        CoreEvent::MyThemes { themes: list } => {
            let ids: HashSet<String> = list.iter().map(|t| themes::key(&t.id)).collect();
            // Mine deleted on another device go; the community ones I use stay.
            for f in app.theme_lib.themes.iter().filter(|f| f.id.starts_with("custom:") && f.author.is_none() && !ids.contains(&f.id)) {
                ThemeFile::remove(&f.id);
            }
            for t in list {
                keep(t);
                app.themes.known.insert(t.id.clone(), t.clone());
            }
            reload(app, ctx);
        }
        CoreEvent::ThemeSaved { theme: t, created } => {
            let was_published = app.themes.known.get(&t.id).map(|k| k.published);
            app.themes.known.insert(t.id.clone(), (**t).clone());
            keep(t);
            reload(app, ctx);
            if let Some(i) = app.themes.gallery.iter().position(|g| g.id == t.id) {
                app.themes.gallery[i] = (**t).clone();
            }
            if app.themes.editor.as_ref().is_some_and(|e| e.saving) {
                close_editor(app, ctx);
                select(app, ctx, &t.id);
                app.toast(ToastKind::Success, tf("themes.editor.saved", &[("name", &t.name)]));
            } else if *created {
                select(app, ctx, &t.id);
                app.toast(ToastKind::Success, tf("themes.imported", &[("name", &t.name)]));
            } else if t.mine && was_published != Some(t.published) {
                let key = if t.published { "themes.published" } else { "themes.unpublished" };
                app.toast(ToastKind::Info, tf(key, &[("name", &t.name)]));
            }
        }
        CoreEvent::ThemeDeleted { id } => {
            ThemeFile::remove(&themes::key(id));
            app.themes.known.remove(id);
            app.themes.gallery.retain(|g| &g.id != id);
            reload(app, ctx);
        }
        CoreEvent::ThemeError { code } => {
            if let Some(e) = &mut app.themes.editor {
                e.saving = false;
            }
            let key = match code.as_str() {
                "too_many_themes" => "themes.error.tooMany",
                "invalid_theme" => "themes.error.invalid",
                _ => "themes.error.save",
            };
            app.toast(ToastKind::Error, t(key));
        }
        CoreEvent::ThemeGallery { page, themes: list, more, failed } => {
            let ui = &mut app.themes;
            if *failed {
                ui.gallery_state = GalleryState::Failed;
                return;
            }
            if *page == 1 {
                ui.gallery = list.clone();
            } else {
                ui.gallery.extend(list.iter().cloned());
            }
            ui.gallery_page = *page;
            ui.gallery_more = *more;
            ui.gallery_state = GalleryState::Ready;
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// The miniature of a theme (web `ThemePreview`)
// ---------------------------------------------------------------------------

/// A little window of the app in a theme's colors.
pub fn mini(ui: &Ui, r: Rect, color: &dyn Fn(&str, Color32) -> Color32, radius: f32) {
    let p = ui.painter();
    let rr = |px: f32| egui::CornerRadius::same((px * radius.clamp(0.0, 24.0) / 8.0).round() as u8);
    let c = |k: &str, d: u32| color(k, Color32::from_rgb((d >> 16) as u8, (d >> 8) as u8, d as u8));
    p.rect_filled(r, rr(10.0), c("bg-primary", 0x1B1C20));
    let rail = Rect::from_min_size(r.min, Vec2::new((r.width() * 0.14).max(16.0), r.height()));
    p.rect_filled(rail, egui::CornerRadius { nw: rr(10.0).nw, sw: rr(10.0).sw, ne: 0, se: 0 }, c("bg-rail", 0x0E0F11));
    for (i, k) in ["accent", "bg-surface", "bg-surface"].iter().enumerate() {
        p.circle_filled(egui::pos2(rail.center().x, rail.top() + 13.0 + i as f32 * 18.0), 7.0, c(k, 0x2B2D33));
    }
    let column = Rect::from_min_max(egui::pos2(rail.right(), r.top()), egui::pos2(rail.right() + r.width() * 0.26, r.bottom()));
    p.rect_filled(column, 0.0, c("bg-column", 0x141518));
    p.vline(column.right(), column.y_range(), Stroke::new(1.0_f32, c("line", 0x23252A)));
    let bar = |y: f32, x: f32, w: f32, k: &str, d: u32| {
        p.rect_filled(Rect::from_min_size(egui::pos2(x, y), Vec2::new(w, 5.0)), rr(2.0), c(k, d));
    };
    let cx = column.left() + 6.0;
    let cw = column.width() - 12.0;
    bar(column.top() + 9.0, cx, cw * 0.75, "text-muted", 0x858B98);
    p.rect_filled(Rect::from_min_size(egui::pos2(cx - 2.0, column.top() + 19.0), Vec2::new(cw + 4.0, 12.0)), rr(3.0), c("bg-active", 0x34363E));
    bar(column.top() + 22.5, cx + 2.0, cw * 0.62, "text-primary", 0xF2F3F5);
    bar(column.top() + 37.0, cx, cw * 0.5, "text-secondary", 0xB5BAC3);
    bar(column.top() + 48.0, cx, cw * 0.66, "text-secondary", 0xB5BAC3);
    let chat = Rect::from_min_max(egui::pos2(column.right() + 8.0, r.top() + 8.0), r.max - Vec2::splat(8.0));
    for (i, dot) in ["success", "warning"].iter().enumerate() {
        let y = chat.top() + i as f32 * 22.0;
        p.circle_filled(egui::pos2(chat.left() + 7.0, y + 7.0), 7.0, c(dot, 0x35C98A));
        bar(y + 1.0, chat.left() + 19.0, chat.width() * 0.3, "text-primary", 0xF2F3F5);
        if i == 1 {
            p.rect_filled(Rect::from_min_size(egui::pos2(chat.left() + 19.0, y + 9.0), Vec2::new(22.0, 7.0)), rr(2.0), c("accent", 0x7667F5).gamma_multiply(0.4));
            bar(y + 10.0, chat.left() + 45.0, chat.width() * 0.45, "text-normal", 0xDBDEE1);
        } else {
            bar(y + 10.0, chat.left() + 19.0, chat.width() * 0.75, "text-normal", 0xDBDEE1);
        }
    }
    let field = Rect::from_min_max(egui::pos2(chat.left(), chat.bottom() - 16.0), chat.max);
    p.rect(field, rr(6.0), c("bg-field", 0x1E1F23), Stroke::new(1.0_f32, c("border-subtle", 0x2B2D33)), egui::StrokeKind::Inside);
    p.rect_filled(Rect::from_min_size(egui::pos2(field.left() + 6.0, field.center().y - 2.5), Vec2::new(field.width() - 40.0, 5.0)), rr(2.0), c("text-muted", 0x858B98).gamma_multiply(0.6));
    p.rect_filled(Rect::from_min_size(egui::pos2(field.right() - 26.0, field.center().y - 4.5), Vec2::new(20.0, 9.0)), rr(4.0), c("accent", 0x7667F5));
}

fn file_color(file: &ThemeFile) -> impl Fn(&str, Color32) -> Color32 + '_ {
    move |k: &str, d: Color32| file.colors.get(k).and_then(|h| theme::parse_hex(h)).unwrap_or(d)
}

fn custom_color(t: &CustomTheme) -> impl Fn(&str, Color32) -> Color32 + '_ {
    move |k: &str, d: Color32| t.colors.get(k).and_then(|h| theme::parse_hex(h)).unwrap_or(d)
}

// ---------------------------------------------------------------------------
// Settings → Appearance: mine and the community
// ---------------------------------------------------------------------------

pub fn section(app: &mut DissonanceApp, ui: &mut Ui) {
    if !app.themes.asked_mine {
        app.themes.asked_mine = true;
        let _ = app.cmd_tx.send(Cmd::LoadMyThemes);
    }
    let mut tab = app.themes.tab;
    let mine = format!("{}  {}", icons::PALETTE, t("themes.tabMine"));
    let community = format!("{}  {}", icons::USERS, t("themes.tabCommunity"));
    if widgets::segmented(ui, &mut tab, &[(Tab::Mine, mine.as_str()), (Tab::Community, community.as_str())]) {
        app.themes.tab = tab;
    }
    ui.add_space(14.0);
    match app.themes.tab {
        Tab::Mine => my_themes(app, ui),
        Tab::Community => gallery(app, ui),
    }
    publish_dialog(app, ui.ctx());
}

fn label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(theme::strong_font(12.0)).color(theme::pal().text_faint));
    ui.add_space(8.0);
}

/// A card's frame: the miniature, the radio and the name; returns (clicked, rect of the card).
fn card_shell(ui: &mut Ui, w: f32, selected: bool, name: &str, sub: Option<&str>, draw: &dyn Fn(&Ui, Rect)) -> (egui::Response, Rect) {
    let p = theme::pal();
    let h = 10.0 + 96.0 + 10.0 + 20.0 + if sub.is_some() { 18.0 } else { 0.0 } + 10.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let edge = if selected { p.accent } else if resp.hovered() { p.border } else { p.line };
    ui.painter().rect(r, theme::cr(12), p.column, Stroke::new(2.0_f32, edge), egui::StrokeKind::Inside);
    let m = Rect::from_min_size(r.min + Vec2::splat(10.0), Vec2::new(w - 20.0, 96.0));
    draw(ui, m);
    let ny = m.bottom() + 20.0;
    let c = egui::pos2(r.left() + 20.0, ny);
    if selected {
        ui.painter().circle_filled(c, 8.0, p.accent);
        ui.painter().text(c, Align2::CENTER_CENTER, icons::CHECK, FontId::proportional(11.0), p.accent_text);
    } else {
        ui.painter().circle_stroke(c, 7.0, Stroke::new(2.0_f32, p.border));
    }
    let g = widgets::elided(ui, name, theme::strong_font(14.0), p.text, w - 52.0);
    ui.painter().galley(egui::pos2(c.x + 16.0, ny - g.size().y / 2.0), g, p.text);
    if let Some(s) = sub {
        let g = widgets::elided(ui, s, FontId::proportional(11.0), p.text_faint, w - 24.0);
        ui.painter().galley(egui::pos2(r.left() + 12.0, ny + 12.0), g, p.text_faint);
    }
    (resp.on_hover_cursor(egui::CursorIcon::PointingHand), r)
}

fn grid<T>(ui: &mut Ui, items: &[T], per_row: usize, mut f: impl FnMut(&mut Ui, &T, f32)) {
    let gap = 12.0;
    let w = (ui.available_width() - gap * (per_row as f32 - 1.0)) / per_row as f32;
    for row in items.chunks(per_row) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for it in row {
                f(ui, it, w);
            }
        });
        ui.add_space(gap);
    }
}

#[derive(Clone)]
enum Item {
    Create,
    Custom(ThemeFile),
}

fn my_themes(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    let per_row = if ui.available_width() > 760.0 { 4 } else { 3 };
    ui.horizontal(|ui| {
        label(ui, t("themes.yours"));
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if ui.add(Btn::secondary(&format!("{}  {}", icons::UPLOAD, t("themes.import"))).small()).clicked() {
                import(app);
            }
        });
    });
    let customs: Vec<ThemeFile> = app.theme_lib.themes.iter().filter(|f| f.id.starts_with("custom:")).cloned().collect();
    let mut items = vec![Item::Create];
    items.extend(customs.iter().filter(|f| f.author.is_none()).cloned().map(Item::Custom));
    grid(ui, &items, per_row, |ui, it, w| match it {
        Item::Create => {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 146.0), Sense::click());
            let hot = resp.hovered();
            ui.painter().rect(r, theme::cr(12), p.column.gamma_multiply(0.5), Stroke::new(2.0_f32, if hot { p.accent } else { p.border }), egui::StrokeKind::Inside);
            let ic = Rect::from_center_size(egui::pos2(r.center().x, r.top() + 44.0), Vec2::splat(40.0));
            ui.painter().rect_filled(ic, theme::cr(12), p.accent.gamma_multiply(0.15));
            ui.painter().text(ic.center(), Align2::CENTER_CENTER, icons::PLUS, FontId::proportional(20.0), p.text_brand);
            ui.painter().text(egui::pos2(r.center().x, r.top() + 84.0), Align2::CENTER_CENTER, t("themes.create"), theme::strong_font(14.0), p.text);
            let g = ui.painter().layout(t("themes.createHint").to_string(), FontId::proportional(11.0), p.text_faint, w - 24.0);
            let gw = g.size().x;
            ui.painter().galley(egui::pos2(r.center().x - gw / 2.0, r.top() + 98.0), g, p.text_faint);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                create(app, ui.ctx());
            }
        }
        Item::Custom(f) => custom_card(app, ui, w, f),
    });
    let used: Vec<ThemeFile> = customs.into_iter().filter(|f| f.author.is_some()).collect();
    if !used.is_empty() {
        ui.add_space(6.0);
        label(ui, t("themes.fromCommunity"));
        grid(ui, &used, per_row, |ui, f, w| custom_card(app, ui, w, f));
    }
    ui.add_space(6.0);
    label(ui, t("themes.builtin"));
    let builtins: Vec<ThemeFile> = app.theme_lib.themes.iter().filter(|f| !f.user).cloned().collect();
    grid(ui, &builtins, if per_row == 4 { 5 } else { 3 }, |ui, f, w| builtin_card(app, ui, w, f));
    for e in app.theme_lib.errors.clone() {
        ui.label(RichText::new(format!("{} {e}", icons::TRIANGLE_ALERT)).small().color(p.yellow));
    }
}

fn builtin_card(app: &mut DissonanceApp, ui: &mut Ui, w: f32, f: &ThemeFile) {
    let resolved = app.theme_lib.resolve(&f.id);
    let name = crate::i18n::lookup(&format!("settings.appearance.themes.{}", f.id)).map_or_else(|| f.name.clone(), str::to_string);
    let selected = app.appearance.theme == f.id;
    let colors = resolved.colors.clone();
    let radius = resolved.radius;
    let color = move |k: &str, d: Color32| colors.get(k).and_then(|h| theme::parse_hex(h)).unwrap_or(d);
    let (resp, r) = card_shell(ui, w, selected, &name, None, &|ui, m| mini(ui, m, &color, radius));
    // "Customize": a copy of it in the editor.
    let key = Rect::from_min_size(egui::pos2(r.right() - 38.0, r.top() + 16.0), Vec2::splat(26.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(key));
    let hovered = ui.rect_contains_pointer(r);
    let copy = hovered && theme::fixed_dark(|| child.add(IconButton::new(icons::PENCIL, t("themes.customize")).size(26.0, 14.0)).clicked());
    if copy {
        let draft = Editor::from_resolved(&tf("themes.myVersion", &[("name", &name)]), &resolved, generated_source(&f.id));
        start_editor(app, ui.ctx(), draft);
    } else if resp.clicked() {
        let mut a = app.appearance.clone();
        a.theme = f.id.clone();
        app.set_appearance(ui.ctx(), a);
    }
}

fn custom_card(app: &mut DissonanceApp, ui: &mut Ui, w: f32, f: &ThemeFile) {
    let id = themes::id_of(&f.id).unwrap_or_default().to_string();
    let known = app.themes.known.get(&id).cloned();
    let mine = f.author.is_none();
    let sub = if mine {
        match &known {
            Some(k) if k.published => format!("{}  {}", icons::GLOBE, tn("themes.publishedUses", k.uses, &[])),
            _ => format!("{}  {}", icons::LOCK, t("themes.private")),
        }
    } else {
        format!("{}  {}", icons::USERS, tf("themes.by", &[("name", f.author.as_deref().unwrap_or(""))]))
    };
    let selected = app.appearance.theme == f.id;
    let radius = f.radius.unwrap_or(8.0);
    let color = file_color(f);
    let (resp, r) = card_shell(ui, w, selected, &f.name, Some(&sub), &|ui, m| mini(ui, m, &color, radius));
    let key = Rect::from_min_size(egui::pos2(r.right() - 38.0, r.top() + 16.0), Vec2::splat(26.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(key));
    let popup = ui.make_persistent_id(("theme_menu", &f.id));
    let open = ui.memory(|m| m.is_popup_open(popup));
    let more = (ui.rect_contains_pointer(r) || open).then(|| theme::fixed_dark(|| child.add(IconButton::new(icons::ELLIPSIS, t("common.moreOptions")).size(26.0, 14.0))));
    if let Some(more) = &more {
        if more.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        let mut action = None;
        egui::popup::popup_below_widget(ui, popup, more, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(200.0);
            if mine && ui.add(MenuItem::new(t("themes.edit")).icon(icons::PENCIL)).clicked() {
                action = Some("edit");
            }
            if ui.add(MenuItem::new(t("themes.duplicate")).icon(icons::COPY)).clicked() {
                action = Some("duplicate");
            }
            if ui.add(MenuItem::new(t("themes.export")).icon(icons::DOWNLOAD)).clicked() {
                action = Some("export");
            }
            if mine {
                let published = known.as_ref().is_some_and(|k| k.published);
                if published {
                    if ui.add(MenuItem::new(t("themes.unpublish")).icon(icons::LOCK)).clicked() {
                        action = Some("unpublish");
                    }
                } else if ui.add(MenuItem::new(t("themes.publish")).icon(icons::GLOBE)).clicked() {
                    action = Some("publish");
                }
            }
            ui.separator();
            if ui.add(MenuItem::new(t(if mine { "themes.delete" } else { "themes.removeFromMine" })).icon(icons::TRASH_2).danger()).clicked() {
                action = Some("delete");
            }
        });
        match action {
            Some("edit") => start_editor(app, ui.ctx(), Editor::from_file(Some(id.clone()), &f.name, f)),
            Some("duplicate") => {
                let name: String = tf("themes.copyOf", &[("name", &f.name)]).chars().take(40).collect();
                start_editor(app, ui.ctx(), Editor::from_file(None, &name, f));
            }
            Some("export") => export(app, f),
            Some("publish") => {
                app.themes.publishing = Some(Publish { id: id.clone(), name: f.name.clone(), description: f.description.clone().unwrap_or_default() });
            }
            Some("unpublish") => {
                let _ = app.cmd_tx.send(Cmd::PublishTheme { id: id.clone(), published: false, name: None, description: None });
            }
            Some("delete") => app.themes.confirm_delete = Some(f.id.clone()),
            _ => {}
        }
    }
    // Delete: a yes over the card.
    if app.themes.confirm_delete.as_deref() == Some(&f.id) {
        let p = theme::pal();
        ui.painter().rect_filled(r.shrink(2.0), theme::cr(10), p.column.gamma_multiply(0.96));
        let q = t(if mine { if known.as_ref().is_some_and(|k| k.published) { "themes.deletePublishedConfirm" } else { "themes.deleteConfirm" } } else { "themes.removeConfirm" });
        let g = ui.painter().layout(q.to_string(), theme::strong_font(12.0), p.text, r.width() - 24.0);
        let gh = g.size().y;
        let gw = g.size().x;
        ui.painter().galley(egui::pos2(r.center().x - gw / 2.0, r.center().y - gh - 6.0), g, p.text);
        let row = Rect::from_center_size(egui::pos2(r.center().x, r.center().y + 18.0), Vec2::new(r.width() - 24.0, 30.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)));
        if child.add(Btn::secondary(t("common.back")).small()).clicked() {
            app.themes.confirm_delete = None;
        }
        if child.add(Btn::new(t(if mine { "themes.delete" } else { "themes.removeFromMine" }), Kind::Danger).small()).clicked() {
            app.themes.confirm_delete = None;
            if mine {
                let _ = app.cmd_tx.send(Cmd::DeleteTheme { id: id.clone() });
            } else {
                ThemeFile::remove(&f.id);
                app.themes.known.remove(&id);
                reload(app, ui.ctx());
            }
        }
        return;
    }
    if resp.clicked() && !more.as_ref().is_some_and(|m| m.hovered()) {
        select(app, ui.ctx(), &id);
    }
}

fn export(app: &mut DissonanceApp, f: &ThemeFile) {
    let file = serde_json::json!({
        "dissonanceTheme": 1, "name": f.name, "description": f.description, "base": f.base,
        "colors": f.colors, "radius": f.radius.unwrap_or(8.0), "font": f.font.clone().unwrap_or_else(|| "inter".into()), "style": f.style.clone().unwrap_or_else(|| "default".into()),
        "source": f.source, "overrides": f.overrides,
    });
    let slug: String = f.name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    if let Some(dst) = rfd::FileDialog::new().set_file_name(format!("{slug}.dissonance-theme.json")).save_file() {
        if let Err(e) = std::fs::write(&dst, serde_json::to_string_pretty(&file).unwrap_or_default()) {
            app.toast(ToastKind::Error, tf("settings.appearance.exportFailed", &[("error", &e.to_string())]));
        }
    }
}

/// A theme file (the web's export, or a native theme file) into my account.
fn import(app: &mut DissonanceApp) {
    let Some(src) = rfd::FileDialog::new().add_filter("theme", &["json"]).pick_file() else { return };
    let body = std::fs::read_to_string(&src).ok().and_then(|text| {
        let v: serde_json::Value = serde_json::from_str(&text).ok()?;
        let colors: Colors = v.get("colors")?.as_object()?.iter().filter_map(|(k, v)| {
            let hex = v.as_str()?.to_uppercase();
            (theme_gen::is_hex(&hex) && known_token(k)).then(|| (k.clone(), hex))
        }).collect();
        (!colors.is_empty()).then(|| ThemeBody {
            name: v.get("name").and_then(|n| n.as_str()).map(|n| n.trim().chars().take(40).collect()).filter(|n: &String| !n.is_empty()).unwrap_or_else(|| t("themes.newName").to_string()),
            description: v.get("description").and_then(|d| d.as_str()).map(|d| d.chars().take(200).collect()),
            base: if v.get("base").and_then(|b| b.as_str()) == Some("light") { "light".into() } else { "dark".into() },
            colors,
            radius: v.get("radius").and_then(|r| r.as_f64()).unwrap_or(8.0).clamp(0.0, 24.0).round() as f32,
            font: v.get("font").and_then(|f| f.as_str()).filter(|f| theme::FONTS.iter().any(|x| x.0 == *f)).unwrap_or("inter").to_string(),
            style: match v.get("style").and_then(|s| s.as_str()) {
                Some(s @ ("pixel" | "fantasy")) => s.to_string(),
                _ => "default".into(),
            },
            source: None,
            overrides: vec![],
        })
    });
    match body {
        Some(body) => {
            let _ = app.cmd_tx.send(Cmd::SaveTheme { id: None, body });
        }
        None => app.toast(ToastKind::Error, t("themes.importFailed")),
    }
}

fn known_token(k: &str) -> bool {
    theme_gen::TOKEN_GROUPS.iter().any(|(_, ts)| ts.contains(&k)) || ["brand", "brand-hover", "bg-tertiary", "accent-link"].contains(&k)
}

fn publish_dialog(app: &mut DissonanceApp, ctx: &Context) {
    let Some(pb) = &mut app.themes.publishing else { return };
    let p = theme::pal();
    let me = app.store.me().map(|m| m.display_name).unwrap_or_default();
    let mut close = false;
    let mut send = false;
    let m = egui::Modal::new(egui::Id::new("theme_publish"))
        .frame(Frame::NONE.fill(p.main_bg).corner_radius(theme::cr(16)).stroke(Stroke::new(1.0_f32, p.border)).inner_margin(Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new(format!("{}  {}", icons::GLOBE, t("themes.publishTitle"))).font(theme::strong_font(16.0)).color(p.text));
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(tf("themes.publishHint", &[("name", &me)])).size(12.0).color(p.text_faint)).wrap());
            ui.add_space(12.0);
            ui.label(RichText::new(t("themes.editor.name")).size(11.0).strong().color(p.text_muted));
            ui.add(egui::TextEdit::singleline(&mut pb.name).char_limit(40).desired_width(f32::INFINITY));
            ui.add_space(8.0);
            ui.label(RichText::new(t("themes.editor.description")).size(11.0).strong().color(p.text_muted));
            ui.add(egui::TextEdit::multiline(&mut pb.description).char_limit(200).desired_rows(2).desired_width(f32::INFINITY).hint_text(t("themes.editor.descriptionPlaceholder")));
            ui.add_space(16.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(Btn::primary(t("themes.publish"))).clicked() {
                    send = true;
                }
                if ui.add(Btn::secondary(t("common.cancel"))).clicked() {
                    close = true;
                }
            });
        });
    if send {
        let _ = app.cmd_tx.send(Cmd::PublishTheme {
            id: pb.id.clone(),
            published: true,
            name: Some(pb.name.trim().to_string()).filter(|n| !n.is_empty()),
            description: Some(pb.description.trim().to_string()),
        });
        close = true;
    }
    if close || m.should_close() {
        app.themes.publishing = None;
    }
}

// ---------------------------------------------------------------------------
// The gallery
// ---------------------------------------------------------------------------

fn load_gallery(app: &mut DissonanceApp, page: u32) {
    let ui = &mut app.themes;
    ui.gallery_state = GalleryState::Loading;
    let _ = app.cmd_tx.send(Cmd::LoadThemeGallery { sort: ui.sort, query: ui.query_sent.clone(), base: ui.base.map(str::to_string), page });
}

/// "Share a theme of yours", over the gallery (web `ShareBanner`): publishing lives on my
/// themes' cards, so it is said (and offered) here too. Built-in themes are everyone's
/// already; mine that are private can go out from here, and with none, a new one starts.
fn share_banner(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    let mine: Vec<ThemeFile> = app.theme_lib.themes.iter().filter(|f| f.id.starts_with("custom:") && f.author.is_none()).cloned().collect();
    let unpublished: Vec<(String, ThemeFile)> = mine
        .iter()
        .filter_map(|f| {
            let id = themes::id_of(&f.id)?.to_string();
            (!app.themes.known.get(&id).is_some_and(|k| k.published)).then(|| (id, f.clone()))
        })
        .collect();
    let hint = t(if mine.is_empty() { "themes.shareHintEmpty" } else if unpublished.is_empty() { "themes.allPublished" } else { "themes.shareHint" });
    let mut publish = None;
    let mut create_one = false;
    Frame::NONE.fill(p.column).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(theme::cr(12)).inner_margin(Margin::same(14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let (ic, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
            ui.painter().rect_filled(ic, theme::cr(12), p.accent.gamma_multiply(0.15));
            ui.painter().text(ic.center(), Align2::CENTER_CENTER, icons::GLOBE, FontId::proportional(18.0), p.text_brand);
            let button_w = if unpublished.is_empty() && !mine.is_empty() { 0.0 } else { 170.0 };
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - button_w).max(120.0));
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(t("themes.shareTitle")).font(theme::strong_font(14.0)).color(p.text));
                ui.add(egui::Label::new(RichText::new(hint).size(12.0).color(p.text_faint)).wrap());
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !unpublished.is_empty() {
                    let btn = ui.add(Btn::primary(&format!("{}  {}", icons::GLOBE, t("themes.publishOne"))).small());
                    let popup = ui.make_persistent_id("theme_share_menu");
                    if btn.clicked() {
                        ui.memory_mut(|m| m.toggle_popup(popup));
                    }
                    egui::popup::popup_below_widget(ui, popup, &btn, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                        ui.set_min_width(200.0);
                        for (id, f) in &unpublished {
                            if ui.add(MenuItem::new(&f.name).icon(icons::LOCK)).clicked() {
                                publish = Some((id.clone(), f.clone()));
                            }
                        }
                    });
                } else if mine.is_empty() && ui.add(Btn::primary(&format!("{}  {}", icons::PLUS, t("themes.create"))).small()).clicked() {
                    create_one = true;
                }
            });
        });
    });
    ui.add_space(12.0);
    if let Some((id, f)) = publish {
        app.themes.publishing = Some(Publish { id, name: f.name.clone(), description: f.description.clone().unwrap_or_default() });
    }
    if create_one {
        create(app, ui.ctx());
    }
}

fn gallery(app: &mut DissonanceApp, ui: &mut Ui) {
    let p = theme::pal();
    if app.themes.gallery_state == GalleryState::Idle {
        load_gallery(app, 1);
    }
    share_banner(app, ui);
    // Filters: search (settles while typing), order, dark/light.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        let search = ui.add(egui::TextEdit::singleline(&mut app.themes.query).hint_text(format!("{}  {}", icons::SEARCH, t("themes.search"))).desired_width(280.0));
        if search.changed() {
            app.themes.typed_at = Some(Instant::now());
        }
        let mut sort = app.themes.sort;
        if widgets::segmented(ui, &mut sort, &[(GallerySort::Popular, t("themes.sort.popular")), (GallerySort::New, t("themes.sort.new"))]) {
            app.themes.sort = sort;
            load_gallery(app, 1);
        }
        let mut base = app.themes.base;
        if widgets::segmented(ui, &mut base, &[(None, t("themes.all")), (Some("dark"), t("themes.darks")), (Some("light"), t("themes.lights"))]) {
            app.themes.base = base;
            load_gallery(app, 1);
        }
    });
    if let Some(at) = app.themes.typed_at {
        if at.elapsed() >= Duration::from_millis(300) {
            app.themes.typed_at = None;
            app.themes.query_sent = app.themes.query.clone();
            load_gallery(app, 1);
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
    }
    ui.add_space(12.0);
    let state = app.themes.gallery_state;
    let items = app.themes.gallery.clone();
    if state == GalleryState::Failed {
        ui.label(RichText::new(t("themes.galleryError")).color(p.text_faint));
        return;
    }
    if items.is_empty() && state == GalleryState::Ready {
        Frame::NONE.stroke(Stroke::new(1.0_f32, p.border_subtle)).corner_radius(theme::cr(12)).inner_margin(Margin::same(24)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(icons::SPARKLES).size(24.0).color(p.text_brand));
                ui.label(RichText::new(t(if app.themes.query_sent.is_empty() { "themes.galleryEmpty" } else { "themes.noResults" })).font(theme::strong_font(14.0)).color(p.text));
                ui.label(RichText::new(t("themes.galleryEmptyHint")).size(12.0).color(p.text_faint));
            });
        });
        return;
    }
    let admin = app.store.me().is_some_and(|m| dissonance_core::platform_role::is_platform_admin(&m.role));
    let top = app.themes.sort == GallerySort::Popular && app.themes.query_sent.is_empty() && app.themes.base.is_none();
    let per_row = if ui.available_width() > 760.0 { 3 } else { 2 };
    let indexed: Vec<(usize, CustomTheme)> = items.into_iter().enumerate().collect();
    grid(ui, &indexed, per_row, |ui, (i, g), w| gallery_card(app, ui, w, g, top.then_some(*i), admin));
    if state == GalleryState::Loading {
        ui.horizontal(|ui| {
            ui.spinner();
        });
    } else if app.themes.gallery_more && ui.add(Btn::secondary(t("themes.loadMore"))).clicked() {
        let next = app.themes.gallery_page + 1;
        load_gallery(app, next);
    }
}

fn gallery_card(app: &mut DissonanceApp, ui: &mut Ui, w: f32, g: &CustomTheme, rank: Option<usize>, admin: bool) {
    let p = theme::pal();
    let in_use = app.appearance.theme == themes::key(&g.id) && !theme::previewing();
    let trying = app.themes.trying.as_ref().is_some_and(|x| x.id == g.id);
    Frame::NONE
        .fill(p.column)
        .stroke(Stroke::new(2.0_f32, if trying { p.accent } else { p.line }))
        .corner_radius(theme::cr(12))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| ui.vertical(|ui| {
            ui.set_width(w - 20.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(w - 20.0, 128.0), Sense::hover());
            let color = custom_color(g);
            mini(ui, r, &color, g.radius);
            if let Some(i) = rank.filter(|i| *i < 3) {
                let tag = Rect::from_min_size(r.min + Vec2::splat(8.0), Vec2::new(26.0, 16.0));
                ui.painter().rect_filled(tag, theme::cr(255), Color32::from_black_alpha(140));
                ui.painter().text(tag.center(), Align2::CENTER_CENTER, format!("#{}", i + 1), theme::strong_font(10.0), Color32::WHITE);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    crate::widgets::cut_label(ui, egui::Label::new(RichText::new(&g.name).font(theme::strong_font(14.0)).color(p.text)).truncate());
                    let author = if g.mine { t("themes.byYou").to_string() } else { g.author.as_ref().and_then(|a| a.name.clone()).unwrap_or_default() };
                    ui.horizontal(|ui| {
                        let url = super::media_url(app, g.author.as_ref().and_then(|a| a.avatar_url.as_deref()));
                        let seed = g.author.as_ref().map(|a| a.id.as_str()).unwrap_or("");
                        ui.add(widgets::Avatar::new(&author, seed, 16.0).circle().url(url));
                        ui.label(RichText::new(&author).size(11.0).color(p.text_faint));
                    });
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    Frame::NONE.fill(p.surface).corner_radius(theme::cr(255)).inner_margin(Margin::symmetric(8, 2)).show(ui, |ui| {
                        ui.label(RichText::new(format!("{} {}", icons::USERS, g.uses)).size(11.0).strong().color(p.text_muted));
                    })
                    .response
                    .tip(tn("themes.uses", g.uses, &[]));
                });
            });
            if let Some(d) = g.description.as_deref().filter(|d| !d.is_empty()) {
                ui.add(egui::Label::new(RichText::new(d).size(11.0).color(p.text_faint)).wrap());
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if in_use {
                    ui.label(RichText::new(format!("{}  {}", icons::CHECK, t("themes.inUse"))).font(theme::strong_font(12.0)).color(p.text_success));
                } else {
                    if ui.add(Btn::secondary(t("themes.try")).small()).clicked() {
                        try_theme(app, ui.ctx(), g.clone());
                    }
                    if ui.add(Btn::primary(t("themes.use")).small()).clicked() {
                        adopt(app, ui.ctx(), g.clone());
                    }
                }
                if admin && !g.mine && ui.add(IconButton::new(icons::TRASH_2, t("themes.takeDown")).size(28.0, 14.0).tone(crate::widgets::Tone::Danger)).clicked() {
                    let _ = app.cmd_tx.send(Cmd::DeleteTheme { id: g.id.clone() });
                    app.toast(ToastKind::Info, tf("themes.takenDown", &[("name", &g.name)]));
                }
            });
        }));
}

/// Shows a gallery theme on the whole app, with a bar to keep it or go back.
fn try_theme(app: &mut DissonanceApp, ctx: &Context, g: CustomTheme) {
    theme::set_preview(Some(ThemeFile::from_custom(&g)));
    theme::apply(ctx, &app.theme_lib, &app.appearance);
    app.themes.trying = Some(g);
    app.settings_open = false;
}

fn stop_trying(app: &mut DissonanceApp, ctx: &Context) {
    app.themes.trying = None;
    theme::set_preview(None);
    theme::apply(ctx, &app.theme_lib, &app.appearance);
}

/// Uses a gallery theme: kept with the ones I use, on screen, and counted.
fn adopt(app: &mut DissonanceApp, ctx: &Context, g: CustomTheme) {
    if !g.mine {
        let _ = app.cmd_tx.send(Cmd::UseTheme { id: g.id.clone() });
    }
    keep(&g);
    app.themes.known.insert(g.id.clone(), g.clone());
    app.themes.trying = None;
    theme::set_preview(None);
    app.theme_lib = theme::ThemeLibrary::load();
    select(app, ctx, &g.id);
}

/// The bar of a theme being tried (web `TryThemeBar`).
pub fn try_bar(app: &mut DissonanceApp, ctx: &Context) {
    let Some(g) = app.themes.trying.clone() else { return };
    let p = theme::pal();
    egui::Area::new(egui::Id::new("try_theme_bar"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -18.0))
        .show(ctx, |ui| {
            Frame::NONE
                .fill(p.column)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(theme::cr(16))
                .inner_margin(Margin::same(12))
                .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(110) })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        ui.label(RichText::new(icons::SPARKLES).size(18.0).color(p.text_brand));
                        ui.vertical(|ui| {
                            ui.label(RichText::new(tf("themes.trying", &[("name", &g.name)])).font(theme::strong_font(13.0)).color(p.text));
                            if let Some(a) = g.author.as_ref().and_then(|a| a.name.as_deref()) {
                                ui.label(RichText::new(tf("themes.by", &[("name", a)])).size(11.0).color(p.text_faint));
                            }
                        });
                        ui.add_space(12.0);
                        if ui.add(Btn::secondary(t("themes.goBack")).small()).clicked() {
                            stop_trying(app, ctx);
                        }
                        if ui.add(Btn::primary(t("themes.useThis")).small()).clicked() {
                            adopt(app, ctx, g.clone());
                        }
                    });
                });
        });
}

// ---------------------------------------------------------------------------
// The editor
// ---------------------------------------------------------------------------

/// The generator's choices behind the app's generated themes (design/themes/generate.mjs).
fn generated_source(id: &str) -> Option<Source> {
    let s = |hue, chroma, accent_hue, accent_chroma| Some(Source { hue, chroma, accent_hue, accent_chroma });
    match id {
        "ocean" => s(245.0, 0.03, 215.0, 0.13),
        "forest" => s(160.0, 0.022, 162.0, 0.13),
        "plum" => s(325.0, 0.03, 355.0, 0.17),
        "ember" => s(50.0, 0.018, 42.0, 0.16),
        "sand" => s(80.0, 0.02, 205.0, 0.11),
        "lavender" => s(290.0, 0.025, 285.0, 0.18),
        _ => None,
    }
}

impl Editor {
    fn from_resolved(name: &str, r: &theme::ResolvedTheme, source: Option<Source>) -> Self {
        let colors: Colors = r.colors.iter().map(|(k, v)| (k.clone(), v.to_uppercase())).collect();
        let source = source.unwrap_or_else(|| theme_gen::source_from_colors(colors.get("bg-primary").map_or("#1B1C20", String::as_str), colors.get("accent").map_or("#7667F5", String::as_str)));
        Self {
            editing_id: None,
            name: name.chars().take(40).collect(),
            description: String::new(),
            dark: !r.light,
            colors,
            radius: r.radius,
            font: r.font.clone(),
            style: if r.pixel { "pixel".into() } else if r.fantasy { "fantasy".into() } else if r.frost { "frost".into() } else if r.parchment { "parchment".into() } else { "default".into() },
            source,
            overrides: vec![],
            dirty: false,
            confirm_discard: false,
            saving: false,
            typing: HashMap::new(),
        }
    }

    fn from_file(editing_id: Option<String>, name: &str, f: &ThemeFile) -> Self {
        let colors: Colors = f.colors.iter().map(|(k, v)| (k.clone(), v.to_uppercase())).collect();
        let source = f.source.unwrap_or_else(|| theme_gen::source_from_colors(colors.get("bg-primary").map_or("#1B1C20", String::as_str), colors.get("accent").map_or("#7667F5", String::as_str)));
        Self {
            editing_id,
            name: name.to_string(),
            description: f.description.clone().unwrap_or_default(),
            dark: f.base.as_deref() != Some("light"),
            colors,
            radius: f.radius.unwrap_or(8.0),
            font: f.font.clone().unwrap_or_else(|| "inter".into()),
            style: f.style.clone().unwrap_or_else(|| "default".into()),
            source,
            overrides: f.overrides.clone(),
            dirty: false,
            confirm_discard: false,
            saving: false,
            typing: HashMap::new(),
        }
    }

    fn file(&self) -> ThemeFile {
        ThemeFile {
            id: "custom:editing".into(),
            name: self.name.clone(),
            base: Some(if self.dark { "dark" } else { "light" }.into()),
            extends: None,
            colors: self.colors.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            radius: Some(self.radius),
            description: None,
            font: Some(self.font.clone()),
            style: Some(self.style.clone()).filter(|s| s == "pixel" || s == "fantasy"),
            source: Some(self.source),
            overrides: self.overrides.clone(),
            author: None,
            user: true,
        }
    }

    /// New generator choices (or base): the colors follow, keeping the ones changed by hand.
    fn generate(&mut self, source: Source, dark: bool) {
        if dark != self.dark {
            self.overrides.clear();
        }
        let mut colors = theme_gen::build_colors(dark, source);
        for k in &self.overrides {
            if let Some(v) = self.colors.get(k) {
                colors.insert(k.clone(), v.clone());
                for twin in theme_gen::aliases(k) {
                    colors.insert(twin.to_string(), v.clone());
                }
            }
        }
        // The elements: the generator never makes them, they stay as set.
        for (token, _, _) in theme_gen::ELEMENTS {
            if let Some(v) = self.colors.get(token) {
                colors.insert(token.to_string(), v.clone());
            }
        }
        self.colors = colors;
        self.source = source;
        self.dark = dark;
        self.dirty = true;
    }

    fn set_color(&mut self, token: &str, hex: String) {
        if !self.overrides.iter().any(|o| o == token) {
            self.overrides.push(token.to_string());
        }
        for twin in theme_gen::aliases(token) {
            self.colors.insert(twin.to_string(), hex.clone());
        }
        self.colors.insert(token.to_string(), hex);
        self.dirty = true;
    }

    fn reset_color(&mut self, token: &str) {
        self.overrides.retain(|o| o != token);
        // An element back to following its role: it simply has no color of its own.
        if theme_gen::is_element(token) {
            self.colors.remove(token);
            self.dirty = true;
            return;
        }
        let src = self.source;
        let dark = self.dark;
        self.generate(src, dark);
    }
}

/// Opens the editor (Settings get out of the way: the editor shows the real app).
pub fn start_editor(app: &mut DissonanceApp, ctx: &Context, editor: Editor) {
    app.themes.trying = None;
    theme::set_preview(Some(editor.file()));
    theme::apply(ctx, &app.theme_lib, &app.appearance);
    app.themes.editor = Some(editor);
    app.settings_open = false;
}

fn create(app: &mut DissonanceApp, ctx: &Context) {
    let name = t("themes.newName").to_string();
    let current = app.appearance.theme.clone();
    let editor = match app.theme_lib.get(&current) {
        Some(f) if f.user => Editor::from_file(None, &name, f),
        _ => Editor::from_resolved(&name, &app.theme_lib.resolve(&current), generated_source(&current)),
    };
    start_editor(app, ctx, editor);
}

fn close_editor(app: &mut DissonanceApp, ctx: &Context) {
    app.themes.editor = None;
    theme::set_preview(None);
    theme::apply(ctx, &app.theme_lib, &app.appearance);
}

/// A hue slider whose track shows the hues at that chroma; true when moved.
fn hue_slider(ui: &mut Ui, value: &mut f64, chroma: f64, lightness: f64) -> bool {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 18.0), Sense::click_and_drag());
    let track = Rect::from_center_size(r.center(), Vec2::new(w, 10.0));
    let steps = 36;
    let seg = track.width() / steps as f32;
    for i in 0..steps {
        let h = i as f64 * 360.0 / steps as f64;
        let c = theme::parse_hex(&theme_gen::color(lightness, chroma.max(0.08), h)).unwrap_or(Color32::GRAY);
        let x = track.left() + seg * i as f32;
        let rounding = if i == 0 {
            egui::CornerRadius { nw: 5, sw: 5, ne: 0, se: 0 }
        } else if i == steps - 1 {
            egui::CornerRadius { nw: 0, sw: 0, ne: 5, se: 5 }
        } else {
            egui::CornerRadius::ZERO
        };
        ui.painter().rect_filled(Rect::from_min_size(egui::pos2(x, track.top()), Vec2::new(seg + 0.5, track.height())), rounding, c);
    }
    let mut changed = false;
    if let Some(pos) = resp.interact_pointer_pos() {
        let v = (((pos.x - track.left()) / track.width()).clamp(0.0, 1.0) * 360.0).round() as f64;
        if (v - *value).abs() > f64::EPSILON {
            *value = v;
            changed = true;
        }
    }
    let kx = track.left() + track.width() * (*value as f32 / 360.0);
    ui.painter().circle(egui::pos2(kx, track.center().y), 8.0, Color32::WHITE, Stroke::new(2.0_f32, Color32::from_black_alpha(90)));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    changed
}

fn slider_label(ui: &mut Ui, text: &str, value: String) {
    let p = theme::pal();
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).size(11.0).strong().color(p.text_muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(value).size(11.0).color(p.text_faint)));
    });
}

/// A swatch that opens a color picker; the picked color, when one was.
fn swatch(ui: &mut Ui, hex: &str) -> Option<String> {
    let mut c = theme::parse_hex(hex).unwrap_or(Color32::BLACK);
    let before = c;
    ui.spacing_mut().interact_size = Vec2::new(32.0, 32.0);
    egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque);
    (c != before).then(|| theme::to_hex(c).to_uppercase())
}

/// The editor, docked on the right (web `ThemeEditor`).
pub fn editor_panel(app: &mut DissonanceApp, ctx: &Context) {
    let Some(mut e) = app.themes.editor.clone() else { return };
    let p = theme::pal();
    let mut changed = false;
    let mut save = false;
    let mut close = false;
    egui::SidePanel::right("theme_editor")
        .exact_width(400.0)
        .resizable(false)
        .frame(Frame::NONE.fill(p.column).stroke(Stroke::new(1.0_f32, p.line)))
        .show(ctx, |ui| {
            // Header.
            Frame::NONE.inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icons::PALETTE).size(18.0).color(p.text_brand));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(RichText::new(t(if e.editing_id.is_some() { "themes.editor.editTitle" } else { "themes.editor.title" })).font(theme::strong_font(14.0)).color(p.text));
                        ui.label(RichText::new(t("themes.editor.live")).size(11.0).color(p.text_faint));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(IconButton::new(icons::X, t("common.close")).size(30.0, 18.0)).clicked() {
                            if e.dirty { e.confirm_discard = true } else { close = true }
                        }
                    });
                });
            });
            widgets::hline(ui);
            // Footer first (bottom), so the scroll takes what's between.
            egui::TopBottomPanel::bottom("theme_editor_footer").frame(Frame::NONE.fill(p.column).inner_margin(Margin::same(12))).show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    if e.confirm_discard {
                        ui.label(RichText::new(t("themes.editor.discardConfirm")).size(12.0).color(p.text_muted));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(Btn::new(t("themes.editor.discard"), Kind::Danger).small()).clicked() {
                                close = true;
                            }
                            if ui.add(Btn::secondary(t("common.back")).small()).clicked() {
                                e.confirm_discard = false;
                            }
                        });
                    } else {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let label = t(if e.saving { "themes.editor.saving" } else { "themes.editor.save" });
                            if ui.add(Btn::primary(label)).clicked() && !e.saving {
                                save = true;
                            }
                            if ui.add(Btn::secondary(t("common.cancel"))).clicked() {
                                if e.dirty { e.confirm_discard = true } else { close = true }
                            }
                        });
                    }
                });
            });
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                Frame::NONE.inner_margin(Margin::same(16)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 8.0;
                    // Name, description, kind.
                    ui.label(RichText::new(t("themes.editor.name")).size(11.0).strong().color(p.text_muted));
                    if ui.add(egui::TextEdit::singleline(&mut e.name).char_limit(40).hint_text(t("themes.editor.namePlaceholder")).desired_width(f32::INFINITY)).changed() {
                        e.dirty = true;
                    }
                    ui.label(RichText::new(t("themes.editor.description")).size(11.0).strong().color(p.text_muted));
                    if ui.add(egui::TextEdit::multiline(&mut e.description).char_limit(200).desired_rows(2).hint_text(t("themes.editor.descriptionPlaceholder")).desired_width(f32::INFINITY)).changed() {
                        e.dirty = true;
                    }
                    let mut dark = e.dark;
                    let dark_label = format!("{}  {}", icons::MOON, t("themes.dark"));
                    let light_label = format!("{}  {}", icons::SUN, t("themes.light"));
                    if widgets::segmented(ui, &mut dark, &[(true, dark_label.as_str()), (false, light_label.as_str())]) {
                        let src = e.source;
                        e.generate(src, dark);
                        changed = true;
                    }
                    ui.add_space(6.0);
                    widgets::hline(ui);

                    // The generator.
                    egui::CollapsingHeader::new(RichText::new(format!("{}  {}", icons::WAND_SPARKLES, t("themes.editor.generator").to_uppercase())).font(theme::strong_font(11.0)).color(p.text_faint))
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(RichText::new(t("themes.editor.generatorHint")).size(11.0).color(p.text_faint)).wrap());
                            let mut src = e.source;
                            // Backgrounds.
                            ui.horizontal(|ui| {
                                let sample = theme_gen::color(if e.dark { 0.3 } else { 0.92 }, src.chroma.max(0.03), src.hue);
                                if let Some(hex) = swatch(ui, &sample) {
                                    let (_, c, h) = theme_gen::hex_to_oklch(&hex);
                                    src.hue = h.round();
                                    src.chroma = (c.min(0.06) * 1000.0).round() / 1000.0;
                                }
                                ui.label(RichText::new(t("themes.editor.background")).font(theme::strong_font(12.0)).color(p.text));
                            });
                            slider_label(ui, t("themes.editor.hue"), format!("{}°", src.hue as i64));
                            hue_slider(ui, &mut src.hue, src.chroma, if e.dark { 0.35 } else { 0.85 });
                            let mut tint = (src.chroma / 0.06 * 100.0) as f32;
                            slider_label(ui, t("themes.editor.tint"), format!("{}%", tint.round() as i32));
                            if widgets::fader(ui, &mut tint, 0.0..=100.0, None, true).changed() {
                                src.chroma = ((tint as f64 / 100.0 * 0.06) * 1000.0).round() / 1000.0;
                            }
                            ui.add_space(6.0);
                            // Accent.
                            ui.horizontal(|ui| {
                                let sample = theme_gen::color(0.6, src.accent_chroma, src.accent_hue);
                                if let Some(hex) = swatch(ui, &sample) {
                                    let (_, c, h) = theme_gen::hex_to_oklch(&hex);
                                    src.accent_hue = h.round();
                                    src.accent_chroma = (c.clamp(0.04, 0.3) * 1000.0).round() / 1000.0;
                                }
                                ui.label(RichText::new(t("themes.editor.accent")).font(theme::strong_font(12.0)).color(p.text));
                            });
                            slider_label(ui, t("themes.editor.hue"), format!("{}°", src.accent_hue as i64));
                            hue_slider(ui, &mut src.accent_hue, src.accent_chroma, 0.6);
                            let mut vivid = ((src.accent_chroma - 0.04) / 0.26 * 100.0) as f32;
                            slider_label(ui, t("themes.editor.vividness"), format!("{}%", vivid.round() as i32));
                            if widgets::fader(ui, &mut vivid, 0.0..=100.0, None, true).changed() {
                                src.accent_chroma = ((0.04 + vivid as f64 / 100.0 * 0.26) * 1000.0).round() / 1000.0;
                            }
                            ui.label(RichText::new(t("themes.editor.harmony")).size(11.0).strong().color(p.text_muted));
                            ui.horizontal_wrapped(|ui| {
                                for (id, hue) in theme_gen::harmonies(src.hue) {
                                    let dot = theme::parse_hex(&theme_gen::color(0.6, src.accent_chroma.max(0.1), hue)).unwrap_or(p.accent);
                                    let text = RichText::new(format!("●  {}", crate::i18n::lookup(&format!("themes.harmony.{id}")).unwrap_or(id))).size(11.0).color(p.text_muted);
                                    let b = ui.add(egui::Button::new(text).fill(p.field).corner_radius(theme::cr(255)));
                                    // The dot in the harmony's color.
                                    let r = b.rect;
                                    ui.painter().circle_filled(egui::pos2(r.left() + 11.0, r.center().y), 4.0, dot);
                                    if b.clicked() {
                                        src.accent_hue = hue;
                                    }
                                }
                            });
                            if ui.add(Btn::secondary(&format!("{}  {}", icons::DICES, t("themes.editor.surprise")))).clicked() {
                                app.themes.seed = app.themes.seed.wrapping_add(0x9E3779B97F4A7C15) ^ (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1));
                                src = theme_gen::random_source(app.themes.seed);
                            }
                            if src != e.source {
                                let dark = e.dark;
                                e.generate(src, dark);
                                changed = true;
                            }
                        });

                    // Shape.
                    egui::CollapsingHeader::new(RichText::new(t("themes.editor.shape").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint)).default_open(true).show(ui, |ui| {
                        slider_label(ui, t("themes.editor.radius"), format!("{} px", e.radius as i32));
                        let mut r = e.radius;
                        if widgets::fader(ui, &mut r, 0.0..=24.0, Some(24), true).changed() {
                            e.radius = r.round();
                            e.dirty = true;
                            changed = true;
                        }
                    });

                    // How it is drawn: as usual, or pixel art.
                    egui::CollapsingHeader::new(RichText::new(t("themes.editor.style").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint)).default_open(true).show(ui, |ui| {
                        let mut style = match e.style.as_str() {
                            "pixel" => 1,
                            "fantasy" => 2,
                            "frost" => 3,
                            "parchment" => 4,
                            _ => 0,
                        };
                        if widgets::segmented(ui, &mut style, &[(0, t("themes.style.default")), (1, t("themes.style.pixel")), (2, t("themes.style.fantasy")), (3, t("themes.style.frost")), (4, t("themes.style.parchment"))]) {
                            e.style = ["default", "pixel", "fantasy", "frost", "parchment"][style].into();
                            e.dirty = true;
                            changed = true;
                        }
                        let hint = t(["themes.style.defaultHint", "themes.style.pixelHint", "themes.style.fantasyHint", "themes.style.frostHint", "themes.style.parchmentHint"][style]);
                        ui.add(egui::Label::new(RichText::new(hint).size(11.0).color(p.text_faint)).wrap());
                    });

                    // Typeface: each written in itself.
                    egui::CollapsingHeader::new(RichText::new(t("themes.editor.font").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint)).default_open(true).show(ui, |ui| {
                        for (id, _, _) in theme::FONTS {
                            let on = e.font == id;
                            let label = crate::i18n::lookup(&format!("themes.font.{id}")).unwrap_or(id).to_string();
                            let note = crate::i18n::lookup(&format!("themes.fontNote.{id}")).unwrap_or("").to_string();
                            let fill = if on { p.accent.gamma_multiply(0.12) } else { Color32::TRANSPARENT };
                            let r = Frame::NONE
                                .fill(fill)
                                .stroke(Stroke::new(1.0_f32, if on { p.accent } else { p.line }))
                                .corner_radius(theme::cr(8))
                                .inner_margin(Margin::symmetric(12, 6))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        // "Aa" in the font itself.
                                        let (r, _) = ui.allocate_exact_size(Vec2::new(40.0, 28.0), Sense::hover());
                                        theme::font_sample(ui, r, id, "Aa", 20.0, p.text);
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 0.0;
                                            ui.label(RichText::new(&label).font(theme::strong_font(13.0)).color(p.text));
                                            ui.label(RichText::new(&note).size(11.0).color(p.text_faint));
                                        });
                                        if on {
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(icons::CHECK).color(p.text_brand)));
                                        }
                                    });
                                })
                                .response
                                .interact(Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if r.clicked() && !on {
                                e.font = id.to_string();
                                e.dirty = true;
                                changed = true;
                            }
                        }
                    });

                    // Single elements, each following its role until changed.
                    egui::CollapsingHeader::new(RichText::new(t("themes.group.elements").to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint)).default_open(true).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(t("themes.editor.elementsHint")).size(11.0).color(p.text_faint)).wrap());
                        for (token, inherits, fallback) in theme_gen::ELEMENTS {
                            if element_row(ui, &mut e, token, inherits, fallback) {
                                changed = true;
                            }
                        }
                    });

                    // Every color.
                    for (group, tokens) in theme_gen::TOKEN_GROUPS {
                        egui::CollapsingHeader::new(RichText::new(crate::i18n::lookup(&format!("themes.group.{group}")).unwrap_or(group).to_uppercase()).font(theme::strong_font(11.0)).color(p.text_faint))
                            .default_open(false)
                            .show(ui, |ui| {
                                for token in tokens {
                                    if token_row(ui, &mut e, token) {
                                        changed = true;
                                    }
                                }
                            });
                    }

                    // Reading.
                    let checks = theme_gen::checks(&e.colors);
                    let failing: Vec<_> = checks.into_iter().filter(|c| !c.ok()).collect();
                    let head = if failing.is_empty() { icons::CHECK } else { icons::TRIANGLE_ALERT };
                    egui::CollapsingHeader::new(RichText::new(format!("{head}  {}", t("themes.editor.readability").to_uppercase())).font(theme::strong_font(11.0)).color(p.text_faint))
                        .default_open(true)
                        .show(ui, |ui| {
                            if failing.is_empty() {
                                ui.label(RichText::new(t("themes.editor.allReadable")).size(12.0).color(p.text_success));
                                return;
                            }
                            ui.add(egui::Label::new(RichText::new(t("themes.editor.readabilityHint")).size(11.0).color(p.text_faint)).wrap());
                            for c in &failing {
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                                    let bg = e.colors.get(c.bg).and_then(|h| theme::parse_hex(h)).unwrap_or(p.main_bg);
                                    let fg = e.colors.get(c.fg).and_then(|h| theme::parse_hex(h)).unwrap_or(p.text);
                                    ui.painter().rect_filled(r, theme::cr(4), bg);
                                    ui.painter().text(r.center(), Align2::CENTER_CENTER, "Aa", theme::strong_font(11.0), fg);
                                    let what = crate::i18n::lookup(&format!("themes.check.{}", c.what)).unwrap_or(c.what);
                                    ui.label(RichText::new(what).size(11.0).color(p.text_muted));
                                    ui.label(RichText::new(format!("{:.1}:1 / {}:1", c.ratio, c.min)).size(11.0).color(p.text_danger));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.add(Btn::new(t("themes.editor.fix"), Kind::Secondary).small()).clicked() {
                                            let fixed = theme_gen::fix_contrast(&e.colors[c.fg], &e.colors[c.bg], c.min);
                                            e.set_color(c.fg, fixed);
                                            changed = true;
                                        }
                                    });
                                });
                            }
                            if ui.add(Btn::secondary(t("themes.editor.fixAll"))).clicked() {
                                let fixed = theme_gen::fix_all(&e.colors);
                                for (k, v) in fixed {
                                    if e.colors.get(&k) != Some(&v) {
                                        e.set_color(&k, v);
                                    }
                                }
                                changed = true;
                            }
                        });
                });
            });
        });

    if close {
        close_editor(app, ctx);
        return;
    }
    if save {
        if e.name.trim().is_empty() {
            app.toast(ToastKind::Error, t("themes.editor.needName"));
        } else {
            e.saving = true;
            let body = ThemeBody {
                name: e.name.trim().to_string(),
                description: Some(e.description.trim().to_string()).filter(|d| !d.is_empty()),
                base: if e.dark { "dark".into() } else { "light".into() },
                colors: e.colors.clone(),
                radius: e.radius,
                font: e.font.clone(),
                style: e.style.clone(),
                source: Some(e.source),
                overrides: e.overrides.clone(),
            };
            let _ = app.cmd_tx.send(Cmd::SaveTheme { id: e.editing_id.clone(), body });
        }
    }
    if changed {
        theme::set_preview(Some(e.file()));
        theme::apply(ctx, &app.theme_lib, &app.appearance);
    }
    app.themes.editor = Some(e);
}

/// An element's own color; without one, what it follows (or that it has none). True when changed.
fn element_row(ui: &mut Ui, e: &mut Editor, token: &str, inherits: Option<&str>, fallback: Option<&str>) -> bool {
    let p = theme::pal();
    let name = crate::i18n::lookup(&format!("themes.token.{token}")).unwrap_or(token).to_string();
    let own = e.colors.get(token).cloned();
    let shown = own.clone().or_else(|| inherits.and_then(|i| e.colors.get(i).cloned())).or_else(|| fallback.map(str::to_string));
    let state = match (&own, inherits, fallback) {
        (Some(hex), _, _) => hex.clone(),
        (None, Some(i), _) => tf("themes.editor.inherits", &[("name", crate::i18n::lookup(&format!("themes.token.{i}")).unwrap_or(i))]),
        (None, None, Some(_)) => t("themes.editor.appDefault").to_string(),
        _ => t("themes.editor.noColor").to_string(),
    };
    let mut changed = false;
    ui.horizontal(|ui| {
        let picked = swatch(ui, shown.as_deref().unwrap_or("#2B2D33"));
        if let Some(hex) = picked {
            e.set_color(token, hex);
            changed = true;
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.set_width(220.0);
            crate::widgets::cut_label(ui, egui::Label::new(RichText::new(&name).size(12.0).strong().color(p.text)).truncate());
            ui.label(RichText::new(&state).size(10.0).color(p.text_faint));
        });
        if own.is_some() && ui.add(IconButton::new(icons::ROTATE_CCW, t("themes.editor.reset")).size(26.0, 14.0)).clicked() {
            e.reset_color(token);
            changed = true;
        }
    });
    changed
}

/// One token: swatch, name, hex, reset. True when its color changed.
fn token_row(ui: &mut Ui, e: &mut Editor, token: &str) -> bool {
    let p = theme::pal();
    let value = e.colors.get(token).cloned().unwrap_or_else(|| "#000000".into());
    let edited = e.overrides.iter().any(|o| o == token);
    let name = crate::i18n::lookup(&format!("themes.token.{token}")).unwrap_or(token).to_string();
    let mut changed = false;
    ui.horizontal(|ui| {
        if let Some(hex) = swatch(ui, &value) {
            e.set_color(token, hex);
            e.typing.remove(token);
            changed = true;
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.set_width(170.0);
            crate::widgets::cut_label(ui, egui::Label::new(RichText::new(&name).size(12.0).strong().color(p.text)).truncate());
            ui.label(RichText::new(token).monospace().size(10.0).color(p.text_faint));
        });
        let text = e.typing.entry(token.to_string()).or_insert_with(|| value.clone());
        if !text.eq_ignore_ascii_case(&value) && !ui.memory(|m| m.has_focus(ui.id().with(("hex", token)))) && theme_gen::is_hex(text) {
            *text = value.clone();
        }
        let resp = ui.add(egui::TextEdit::singleline(text).id(ui.id().with(("hex", token))).desired_width(74.0).font(egui::TextStyle::Monospace));
        if resp.changed() {
            let hex = if text.starts_with('#') { text.to_uppercase() } else { format!("#{}", text.to_uppercase()) };
            if theme_gen::is_hex(&hex) {
                e.set_color(token, hex);
                changed = true;
            }
        }
        if resp.lost_focus() {
            e.typing.remove(token);
        }
        if edited && ui.add(IconButton::new(icons::ROTATE_CCW, t("themes.editor.reset")).size(26.0, 14.0)).clicked() {
            e.reset_color(token);
            e.typing.remove(token);
            changed = true;
        }
    });
    changed
}
