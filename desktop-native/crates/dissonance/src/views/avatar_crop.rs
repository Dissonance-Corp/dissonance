//! Adjusting a photo before it is used (web `AvatarCropDialog.tsx`): the
//! picture is dragged and zoomed under a square with the photo's own rounded
//! corners. What is inside the square becomes the photo.

use crate::app::{DissonanceApp, ToastKind};
use crate::i18n::t;
use crate::widgets::{self, Btn, IconButton};
use crate::{icons, theme};
use dissonance_core::Cmd;
use egui::{Align, Align2, Color32, Context, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use image::{DynamicImage, ImageDecoder as _};

const MAX_ZOOM: f32 = 4.0;
/// The photo's side: nowhere in the app is it shown bigger.
const PHOTO_SIDE: u32 = 512;
/// The dialog's width, the square's side on screen and the room around it.
const W: f32 = 416.0;
const FRAME: f32 = 224.0;
const STAGE: f32 = 288.0;

/// Where the square is, in the picture's own pixels (web `lib/avatarCrop.ts`).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Crop {
    /// 1: the biggest square that fits.
    zoom: f32,
    /// The square's centre.
    cx: f32,
    cy: f32,
}

/// A square of the picture: its corner and side.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Square {
    x: f32,
    y: f32,
    side: f32,
}

impl Crop {
    fn start(w: f32, h: f32) -> Self {
        Self { zoom: 1.0, cx: w / 2.0, cy: h / 2.0 }
    }

    /// The same crop with its zoom in range and its square inside the picture.
    fn clamped(self, w: f32, h: f32) -> Self {
        let zoom = self.zoom.clamp(1.0, MAX_ZOOM);
        let half = w.min(h) / zoom / 2.0;
        // Not `clamp`: rounding can leave the two ends a hair apart the wrong way.
        let inside = |v: f32, size: f32| v.max(half).min((size - half).max(half));
        Self { zoom, cx: inside(self.cx, w), cy: inside(self.cy, h) }
    }

    fn square(self, w: f32, h: f32) -> Square {
        let c = self.clamped(w, h);
        let side = w.min(h) / c.zoom;
        Square { x: c.cx - side / 2.0, y: c.cy - side / 2.0, side }
    }

    /// The picture dragged by `d` points, with the square drawn `frame` wide.
    fn dragged(self, w: f32, h: f32, d: Vec2, frame: f32) -> Self {
        let per_point = w.min(h) / self.zoom / frame;
        Self { cx: self.cx - d.x * per_point, cy: self.cy - d.y * per_point, ..self }.clamped(w, h)
    }

    fn zoomed(self, w: f32, h: f32, zoom: f32) -> Self {
        Self { zoom, ..self }.clamped(w, h)
    }
}

/// The photo being adjusted.
pub struct AvatarCrop {
    image: DynamicImage,
    texture: Option<egui::TextureHandle>,
    crop: Crop,
}

/// The picture, upright (a phone's photo says how it was held).
fn decode(bytes: &[u8]) -> image::ImageResult<DynamicImage> {
    let mut decoder = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?.into_decoder()?;
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

/// The square, as a file to upload: its name, type and bytes.
fn cut_out(image: &DynamicImage, s: Square) -> image::ImageResult<(&'static str, &'static str, Vec<u8>)> {
    let (w, h) = (image.width(), image.height());
    let side = (s.side.round() as u32).clamp(1, w.min(h));
    let x = (s.x.round().max(0.0) as u32).min(w - side);
    let y = (s.y.round().max(0.0) as u32).min(h - side);
    let mut photo = image.crop_imm(x, y, side, side);
    if side > PHOTO_SIDE {
        photo = photo.resize_exact(PHOTO_SIDE, PHOTO_SIDE, image::imageops::FilterType::Lanczos3);
    }
    let mut out = std::io::Cursor::new(Vec::new());
    // The server re-encodes it anyway; a JPEG keeps the upload small.
    if photo.color().has_alpha() {
        DynamicImage::from(photo.to_rgba8()).write_to(&mut out, image::ImageFormat::Png)?;
        return Ok(("avatar.png", "image/png", out.into_inner()));
    }
    photo.to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92))?;
    Ok(("avatar.jpg", "image/jpeg", out.into_inner()))
}

/// Opens the dialog on the picked file. A GIF would stop moving if it were
/// cropped: it is used whole.
pub fn open(app: &mut DissonanceApp, name: String, bytes: Vec<u8>) {
    if bytes.starts_with(b"GIF8") {
        let _ = app.cmd_tx.send(Cmd::UploadAvatar { content_type: super::chat::guess_mime(&name), name, bytes });
        return;
    }
    match decode(&bytes) {
        Ok(image) if image.width() > 0 && image.height() > 0 => {
            let crop = Crop::start(image.width() as f32, image.height() as f32);
            app.avatar_crop = Some(AvatarCrop { image, texture: None, crop });
        }
        Ok(_) => app.toast(ToastKind::Error, t("settings.account.crop.failed")),
        Err(e) => {
            tracing::debug!("photo not opened: {e}");
            app.toast(ToastKind::Error, t("settings.account.crop.failed"));
        }
    }
}

pub fn dialog(app: &mut DissonanceApp, ctx: &Context) {
    let Some(mut c) = app.avatar_crop.take() else { return };
    let p = theme::pal();
    let (w, h) = (c.image.width() as f32, c.image.height() as f32);
    let texture = c.texture.get_or_insert_with(|| {
        // Big photos: enough pixels for the closest zoom, within what a texture takes.
        let shown = if w.max(h) > 2048.0 { c.image.thumbnail(2048, 2048) } else { c.image.clone() }.to_rgba8();
        let pixels = egui::ColorImage::from_rgba_unmultiplied([shown.width() as usize, shown.height() as usize], shown.as_raw());
        ctx.load_texture("avatar_crop", pixels, egui::TextureOptions::LINEAR)
    });
    let (mut close, mut apply) = (false, false);
    let mut crop = c.crop;

    let m = egui::Modal::new(egui::Id::new("avatar_crop"))
        .frame(Frame::NONE.fill(p.column).corner_radius(theme::cr(18)).stroke(Stroke::new(1.0_f32, p.border)))
        .show(ctx, |ui| {
            ui.set_width(W);
            ui.spacing_mut().item_spacing.y = 0.0;
            Frame::NONE.inner_margin(Margin::same(16)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(W - 32.0 - 36.0);
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.label(RichText::new(t("settings.account.crop.title")).font(theme::strong_font(15.0)).color(p.text));
                        ui.add(egui::Label::new(RichText::new(t("settings.account.crop.hint")).size(11.5).color(p.text_muted)).wrap());
                    });
                    if ui.add(IconButton::new(icons::X, t("common.close")).size(28.0, 15.0)).clicked() {
                        close = true;
                    }
                });
            });

            // The picture under the square.
            let (stage, resp) = ui.allocate_exact_size(Vec2::new(W, STAGE), Sense::drag());
            if resp.dragged() {
                crop = crop.dragged(w, h, resp.drag_delta(), FRAME);
            }
            if resp.hovered() {
                let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
                let factor = (scroll / 300.0).exp() * pinch;
                if factor != 1.0 {
                    crop = crop.zoomed(w, h, crop.zoom * factor);
                }
            }
            let frame = Rect::from_center_size(stage.center(), Vec2::splat(FRAME));
            let s = crop.square(w, h);
            let scale = FRAME / s.side;
            let picture = Rect::from_min_size(frame.min - Vec2::new(s.x, s.y) * scale, Vec2::new(w, h) * scale);
            let painter = ui.painter().with_clip_rect(stage.intersect(ui.clip_rect()));
            painter.rect_filled(stage, CornerRadius::ZERO, p.rail);
            painter.image(texture.id(), picture, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
            // Everything outside the square, darker. The corners are the photo's (22 of 100).
            let corners = CornerRadius::same((FRAME * 0.22) as u8);
            painter.rect_stroke(frame, corners, Stroke::new(W, Color32::from_black_alpha(153)), StrokeKind::Outside);
            painter.rect_stroke(frame, corners, Stroke::new(2.0_f32, Color32::WHITE), StrokeKind::Outside);
            let cursor = if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab };
            resp.on_hover_cursor(cursor);

            Frame::NONE.inner_margin(Margin::same(16)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let label = |ui: &mut egui::Ui, text: &str| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(16.0, 34.0), Sense::hover());
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(16.0), p.text_muted);
                    };
                    label(ui, icons::ZOOM_OUT);
                    let mut pct = crop.zoom * 100.0;
                    ui.allocate_ui(Vec2::new(ui.available_width() - 28.0, 34.0), |ui| {
                        if widgets::fader(ui, &mut pct, 100.0..=MAX_ZOOM * 100.0, None, true).changed() {
                            crop = crop.zoomed(w, h, pct / 100.0);
                        }
                    });
                    label(ui, icons::ZOOM_IN);
                });
                ui.add_space(14.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    apply = ui.add(Btn::primary(t("settings.account.crop.apply"))).clicked();
                    close |= ui.add(Btn::secondary(t("common.cancel"))).clicked();
                });
            });
        });

    c.crop = crop;
    if apply {
        match cut_out(&c.image, crop.square(w, h)) {
            Ok((name, content_type, bytes)) => {
                let _ = app.cmd_tx.send(Cmd::UploadAvatar { name: name.into(), content_type: Some(content_type.into()), bytes });
            }
            Err(e) => {
                tracing::warn!("photo not cropped: {e}");
                app.toast(ToastKind::Error, t("settings.account.crop.failed"));
            }
        }
    } else if !close && !m.should_close() {
        app.avatar_crop = Some(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sq(x: f32, y: f32, side: f32) -> Square {
        Square { x, y, side }
    }

    // The same cases as the web's `avatarCrop.test.ts`.
    #[test]
    fn starts_on_the_biggest_square_in_the_middle() {
        assert_eq!(Crop::start(800.0, 400.0).square(800.0, 400.0), sq(200.0, 0.0, 400.0));
        assert_eq!(Crop::start(300.0, 900.0).square(300.0, 900.0), sq(0.0, 300.0, 300.0));
    }

    #[test]
    fn zooms_around_the_same_centre_within_its_range() {
        let start = Crop::start(800.0, 400.0);
        assert_eq!(start.zoomed(800.0, 400.0, 2.0).square(800.0, 400.0), sq(300.0, 100.0, 200.0));
        assert_eq!(start.zoomed(800.0, 400.0, 9.0).zoom, 4.0);
        assert_eq!(start.zoomed(800.0, 400.0, 0.2).zoom, 1.0);
    }

    #[test]
    fn follows_the_pointer_and_never_leaves_the_picture() {
        let drag = |x: f32, y: f32| Crop::start(800.0, 400.0).dragged(800.0, 400.0, Vec2::new(x, y), 200.0).square(800.0, 400.0);
        assert_eq!(drag(50.0, 0.0), sq(100.0, 0.0, 400.0));
        assert_eq!(drag(-20.0, 30.0), sq(240.0, 0.0, 400.0));
        assert_eq!(drag(9999.0, 9999.0), sq(0.0, 0.0, 400.0));
        assert_eq!(drag(-9999.0, 0.0), sq(400.0, 0.0, 400.0));
        let corner = Crop { zoom: 4.0, cx: 0.0, cy: 0.0 }.clamped(800.0, 400.0);
        assert_eq!(corner.square(800.0, 400.0), sq(0.0, 0.0, 100.0));
        assert_eq!(corner.zoomed(800.0, 400.0, 1.0).square(800.0, 400.0), sq(0.0, 0.0, 400.0));
    }

    #[test]
    fn cuts_the_square_and_keeps_transparency() {
        // Left half red, right half blue.
        let rgb = image::RgbImage::from_fn(1600, 800, |x, _| if x < 800 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) });
        let (name, mime, bytes) = cut_out(&DynamicImage::from(rgb), sq(800.0, 0.0, 800.0)).unwrap();
        assert_eq!((name, mime), ("avatar.jpg", "image/jpeg"));
        let out = decode(&bytes).unwrap().to_rgb8();
        assert_eq!(out.dimensions(), (512, 512));
        assert!(out.get_pixel(256, 256)[2] > 200 && out.get_pixel(256, 256)[0] < 60);

        let clear = image::RgbaImage::from_pixel(40, 40, image::Rgba([0, 255, 0, 0]));
        let (_, mime, bytes) = cut_out(&DynamicImage::from(clear), sq(0.0, 0.0, 40.0)).unwrap();
        assert_eq!(mime, "image/png");
        let out = decode(&bytes).unwrap().to_rgba8();
        // A small picture is not scaled up.
        assert_eq!((out.dimensions(), out.get_pixel(5, 5)[3]), ((40, 40), 0));
    }

    #[test]
    fn a_broken_picture_is_an_error() {
        assert!(decode(b"not a picture").is_err());
    }
}
