//! The Armory's tabs besides the character (web `WowArmoryTabs.tsx`):
//! talents, professions and player vs. player.
//!
//! The talents are the ones with points, by specialization: what Blizzard's
//! Armory tells, in the app's language.

use crate::i18n::{t, tf};
use crate::theme;
use dissonance_core::models::{ArmoryCharacter, ArmoryProfession, ArmorySpec};
use egui::{Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, Ui, Vec2};

const GOLD: Color32 = Color32::from_rgb(0xF8, 0xB7, 0x00);
const WIN_GREEN: Color32 = Color32::from_rgb(0x1E, 0xFF, 0x00);
const LOSS_RED: Color32 = Color32::from_rgb(0xFF, 0x6B, 0x6B);

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// A centred line for an empty tab (web `px-5 py-10 text-center`).
fn empty(ui: &mut Ui, text: &str) {
    let d = theme::dark_pal();
    ui.add_space(40.0);
    ui.vertical_centered(|ui| ui.label(egui::RichText::new(text).font(theme::strong_font(14.0)).color(d.text_muted)));
}

/// A card on the dark background (web `rounded-xl border-white/10 bg-black/60`).
fn card_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(Color32::from_black_alpha(153))
        .stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(26)))
        .corner_radius(crate::theme::cr(12))
}

/// The talents the character has, a card per specialization side by side.
pub fn talents(ui: &mut Ui, c: &ArmoryCharacter) {
    let specs: Vec<&ArmorySpec> = c.specs.iter().filter(|s| !s.talents.is_empty()).collect();
    if specs.is_empty() {
        empty(ui, t("wow.armory.talents.none"));
        return;
    }
    let gap = 12.0;
    let w = (ui.available_width() - gap * (specs.len() - 1) as f32) / specs.len() as f32;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for spec in specs {
            ui.allocate_ui_with_layout(Vec2::new(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(w);
                spec_talents(ui, spec);
            });
        }
    });
}

/// A 36 px picture with a faint edge (web `size-9 rounded-md border-white/20`).
fn small_icon(ui: &mut Ui, url: Option<&str>) {
    let Some(url) = url else { return };
    let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
    egui::Image::new(url).corner_radius(crate::theme::cr(6)).paint_at(ui, r);
    ui.painter().rect_stroke(r, crate::theme::cr(6), Stroke::new(1.0_f32, Color32::from_white_alpha(51)), egui::StrokeKind::Inside);
}

/// One specialization (web `SpecTalents`): its icon, name and points, then
/// each talent with its rank and what it does.
fn spec_talents(ui: &mut Ui, spec: &ArmorySpec) {
    let d = theme::dark_pal();
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::Frame::NONE.fill(Color32::from_black_alpha(179)).corner_radius(CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 }).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                small_icon(ui, spec.icon.as_deref());
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(egui::RichText::new(&spec.name).font(theme::strong_font(13.5)).color(d.text)).truncate());
                    let points = tf("wow.armory.talents.points", &[("n", &spec.spent_points.to_string())]);
                    ui.label(egui::RichText::new(points).font(theme::strong_font(11.5)).color(d.text_muted));
                });
            });
        });
        for talent in &spec.talents {
            let top = ui.cursor().top();
            ui.painter().hline(ui.max_rect().x_range(), top, Stroke::new(1.0_f32, Color32::from_white_alpha(26)));
            egui::Frame::NONE.inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    small_icon(ui, talent.icon.as_deref());
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        // The rank keeps its place on the right; a long name wraps beside it.
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                            let rank = tf("wow.armory.talents.rank", &[("rank", &talent.rank.to_string())]);
                            ui.label(egui::RichText::new(rank).font(theme::strong_font(11.5)).color(GOLD));
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.add(egui::Label::new(egui::RichText::new(&talent.name).font(theme::strong_font(13.0)).color(d.text)).wrap());
                            });
                        });
                        if let Some(text) = talent.description.as_deref() {
                            ui.add(egui::Label::new(egui::RichText::new(text).size(11.5).color(d.text_muted)).wrap());
                        }
                    });
                });
            });
        }
    });
}

/// Primary and secondary professions side by side.
pub fn professions(ui: &mut Ui, c: &ArmoryCharacter) {
    let (primaries, secondaries) = (&c.professions.primaries, &c.professions.secondaries);
    if primaries.is_empty() && secondaries.is_empty() {
        empty(ui, t("wow.armory.professions.none"));
        return;
    }
    let gap = 16.0;
    let w = (ui.available_width() - gap) / 2.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (title, list) in [(t("wow.armory.professions.primary"), primaries), (t("wow.armory.professions.secondary"), secondaries)] {
            ui.allocate_ui_with_layout(Vec2::new(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(w);
                if !list.is_empty() {
                    profession_group(ui, title, list);
                }
            });
        }
    });
}

fn profession_group(ui: &mut Ui, title: &str, list: &[ArmoryProfession]) {
    let d = theme::dark_pal();
    ui.label(egui::RichText::new(title.to_uppercase()).font(theme::strong_font(12.0)).color(d.text_muted));
    ui.add_space(8.0);
    for p in list {
        card_frame().inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if let Some(icon) = p.icon.as_deref() {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                    egui::Image::new(icon).corner_radius(crate::theme::cr(8)).paint_at(ui, r);
                    ui.painter().rect_stroke(r, crate::theme::cr(8), Stroke::new(1.0_f32, Color32::from_white_alpha(51)), egui::StrokeKind::Inside);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(&p.name).font(theme::strong_font(14.0)).color(d.text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(format!("{}/{}", p.skill, p.max)).font(theme::strong_font(12.5)).color(GOLD));
                        });
                    });
                    let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::hover());
                    ui.painter().rect_filled(bar, crate::theme::cr(4), Color32::from_white_alpha(26));
                    let frac = if p.max > 0 { (p.skill as f32 / p.max as f32).clamp(0.0, 1.0) } else { 0.0 };
                    ui.painter().rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * frac, bar.height())), crate::theme::cr(4), GOLD);
                    if let Some(text) = p.description.as_deref() {
                        // Two lines at most (web `line-clamp-2`).
                        let mut job = egui::text::LayoutJob::simple(text.to_string(), FontId::proportional(11.5), d.text_muted, ui.available_width());
                        job.wrap.max_rows = 2;
                        job.wrap.overflow_character = Some('…');
                        let g = ui.fonts(|f| f.layout_job(job));
                        let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                        ui.painter().galley(r.min, g, d.text_muted);
                    }
                });
            });
        });
        ui.add_space(8.0);
    }
}

/// Honorable kills and rank, then the rating of each bracket.
pub fn pvp(ui: &mut Ui, c: &ArmoryCharacter) {
    let d = theme::dark_pal();
    let (kills, rank, ratings) = c.pvp.as_ref().map_or((0, 0, &[][..]), |p| (p.honorable_kills, p.rank, p.ratings.as_slice()));
    let gap = 12.0;
    let w = (ui.available_width() - gap) / 2.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (label, value) in [(t("wow.armory.pvp.honorableKills"), kills), (t("wow.armory.pvp.rank"), rank)] {
            card_frame().inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.set_width(w - 32.0);
                // Label above the number (the row around is horizontal).
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(egui::RichText::new(label.to_uppercase()).font(theme::strong_font(11.5)).color(d.text_muted));
                    ui.label(egui::RichText::new(value.to_string()).font(theme::strong_font(22.0)).color(d.text));
                });
            });
        }
    });
    if ratings.is_empty() {
        return;
    }
    ui.add_space(12.0);
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        let width = ui.available_width();
        // A row: the bracket on the left, three numbers right-aligned in fixed columns.
        let row = |ui: &mut Ui, cells: [(String, Color32, FontId); 4], top_line: bool| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::hover());
            if top_line {
                ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, Color32::from_white_alpha(26)));
            }
            let col_w = 96.0;
            for (i, (text, color, font)) in cells.into_iter().enumerate() {
                let (pos, align) = if i == 0 {
                    (egui::pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER)
                } else {
                    (egui::pos2(r.right() - 12.0 - col_w * (3 - i) as f32, r.center().y), Align2::RIGHT_CENTER)
                };
                ui.painter().text(pos, align, text, font, color);
            }
        };
        let head = theme::strong_font(11.5);
        row(
            ui,
            [
                (String::new(), d.text_muted, head.clone()),
                (t("wow.armory.pvp.rating").to_uppercase(), d.text_muted, head.clone()),
                (t("wow.armory.pvp.wins").to_uppercase(), d.text_muted, head.clone()),
                (t("wow.armory.pvp.losses").to_uppercase(), d.text_muted, head),
            ],
            false,
        );
        for r in ratings {
            row(
                ui,
                [
                    (t(bracket_key(&r.bracket)).to_string(), d.text, theme::strong_font(13.0)),
                    (r.rating.to_string(), GOLD, theme::strong_font(13.0)),
                    (r.wins.to_string(), WIN_GREEN, FontId::proportional(13.0)),
                    (r.losses.to_string(), LOSS_RED, FontId::proportional(13.0)),
                ],
                true,
            );
        }
    });
}

fn bracket_key(bracket: &str) -> &'static str {
    match bracket {
        "2v2" => "wow.armory.pvp.bracket.2v2",
        "3v3" => "wow.armory.pvp.bracket.3v3",
        "battlegrounds" => "wow.armory.pvp.bracket.battlegrounds",
        "shuffle" => "wow.armory.pvp.bracket.shuffle",
        _ => "wow.armory.pvp.bracket.blitz",
    }
}
