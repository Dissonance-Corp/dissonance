//! Decodes images (avatars, attachments, GIFs, stickers, emojis) off the UI
//! thread.
//!
//! egui_extras 0.31 decodes inside `load`, that is, inside the frame that
//! first draws the picture: a channel full of photos and GIFs froze the
//! window until every one of them was decoded (a GIF, all its frames at
//! once). Here `load` only queues the bytes and answers `Pending`; worker
//! threads decode, shrink oversized pictures, and ask for a repaint when one
//! is ready. The newest request goes first, so what is on screen now comes
//! before what was scrolled past.
//!
//! Animated GIF/WebP keep working the way egui expects: it asks for
//! `"{uri}#{frame}"` and picks the frame from the `FrameDurations` stored
//! under `Id::new(uri)` (as egui_extras' own loaders do).
//!
//! They are decoded at the size they are shown (a moving profile photo is 48 px, not the 640 its
//! file has), again larger if they come to be shown larger, and played through one texture each
//! ([`AnimationTextures`]): egui's own loader makes a texture per frame and keeps them all.
//!
//! egui only does that for an address that ends in `.gif` or `.webp`. A
//! signed attachment link ends in its signature (`….gif?e=…&s=…`), so
//! [`playable`] puts a mark after it (`#.gif`) and `load` takes the mark off
//! before fetching.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

use egui::load::{Bytes, BytesPoll, ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint, SizedTexture, TextureLoadResult, TextureLoader, TexturePoll};
use egui::{decode_animated_image_uri, ColorImage, Context, FrameDurations, Id, TextureHandle, TextureOptions};
use image::{AnimationDecoder, DynamicImage, ImageFormat, RgbaImage};

/// A still picture larger than this (longest side) is shrunk: nothing in the
/// app shows one bigger, and a phone photo (4000×3000) is 48 MB of pixels.
const MAX_SIDE: u32 = 2048;
/// Animated pictures are shown small (chat, picker): each frame is shrunk to this.
const MAX_ANIMATED_SIDE: u32 = 640;
const MAX_FRAMES: usize = 300;
/// All frames of one animation together, in pixels (×4 bytes).
const MAX_ANIMATED_PIXELS: u64 = 40_000_000;
/// Browsers show GIF frames of 0–10 ms as 100 ms; so does this.
const MIN_FRAME: Duration = Duration::from_millis(20);
const SLOW_FRAME: Duration = Duration::from_millis(100);

/// The marks [`playable`] adds: what egui looks for at the end of an address.
const MARKS: [&str; 2] = [".gif", ".webp"];

/// `url` as an image source that plays when it is a GIF or WebP whose address doesn't end
/// in the file's name (a signed link, a link with a query): the same address with a mark
/// after it. Anything else comes back as it is.
pub fn playable(url: &str) -> std::borrow::Cow<'_, str> {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    match MARKS.iter().find(|ext| path.ends_with(*ext) && !url.ends_with(*ext)) {
        Some(ext) => std::borrow::Cow::Owned(format!("{url}#{ext}")),
        None => std::borrow::Cow::Borrowed(url),
    }
}

/// The address to fetch: `uri` without [`playable`]'s mark or [`full_size`]'s.
fn without_mark(uri: &str) -> &str {
    let uri = uri.strip_suffix(STILL).unwrap_or(uri);
    let uri = uri.strip_suffix(FULL).unwrap_or(uri);
    MARKS.iter().find_map(|ext| uri.strip_suffix(ext)?.strip_suffix('#')).unwrap_or(uri)
}

/// The mark of [`still`]: not one egui plays by (`.gif#…`).
const STILL: &str = "~still";

/// `url`'s first frame alone, when it may move: a person's photo stands still until they talk
/// (`widgets::paint_photo`). Anything else is none.
pub fn still(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    MARKS.iter().any(|ext| path.ends_with(ext)).then(|| format!("{url}{STILL}"))
}

/// The mark of [`full_size`].
const FULL: &str = "#full";

/// `url` decoded at full size (up to [`MAX_SIDE`]), for the image viewer. A picture in the chat
/// is decoded at the size it is shown, and egui keeps one texture per address: the viewer needs
/// its own address, or it would show the chat's small copy. It goes after [`playable`]'s mark
/// (`…#.webp#full`), which egui still plays by.
pub fn full_size(url: &str) -> String {
    format!("{url}{FULL}")
}

/// The box a still picture is decoded into: what it is drawn at (egui's size hint, in pixels),
/// rounded up to 128 px so a slightly different size reuses it; `None` for full size.
fn fit_of(uri: &str, hint: SizeHint) -> Option<(u32, u32)> {
    if uri.ends_with(FULL) {
        return None;
    }
    let up = |n: u32| (n.max(1).div_ceil(128) * 128).min(MAX_SIDE);
    match hint {
        SizeHint::Size(w, h) if w > 0 && h > 0 => Some((up(w), up(h))),
        _ => None,
    }
}

/// What a decoded animation weighs. The worker leaves it under `Id::new(uri)`, beside egui's
/// `FrameDurations`, for [`crate::image_budget`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Animation {
    pub frames: usize,
    /// All its decoded frames together.
    pub bytes: usize,
}

/// The animation decoded for `uri` (the address given to `egui::Image`); `None` for a still
/// picture, or one that hasn't arrived.
pub fn animation(ctx: &Context, uri: &str) -> Option<Animation> {
    ctx.data(|d| d.get_temp(Id::new(uri)))
}

/// Whether egui plays `uri` frame by frame (its own rule): each frame is then a texture of its
/// own, under `"{uri}#{frame}"`.
fn plays(uri: &str) -> bool {
    MARKS.iter().any(|ext| uri.ends_with(ext) || uri.contains(&format!("{ext}#")))
}

/// Forgets the picture at `uri` altogether: download, decoded copy and texture. `Context::forget_image`
/// alone only knows the address it is given, and the frames go by `"{uri}#{frame}"`.
pub fn forget(ctx: &Context, uri: &str) {
    if plays(uri) {
        // A still picture under such an address (a WebP photo) has one texture, at frame 0.
        let frames = animation(ctx, uri).map_or(1, |a| a.frames.max(1));
        for frame in 0..frames {
            ctx.forget_image(&format!("{uri}#{frame}"));
        }
        ctx.data_mut(|d| {
            d.remove::<FrameDurations>(Id::new(uri));
            d.remove::<Animation>(Id::new(uri));
        });
    }
    ctx.forget_image(uri);
}

/// One decoded picture.
#[derive(Debug)]
pub(crate) enum Decoded {
    Still(Arc<ColorImage>),
    Animated(Vec<Arc<ColorImage>>),
}

impl Decoded {
    fn frame(&self, index: usize) -> Arc<ColorImage> {
        match self {
            Decoded::Still(image) => image.clone(),
            Decoded::Animated(frames) => frames[index % frames.len()].clone(),
        }
    }

    fn byte_len(&self) -> usize {
        match self {
            Decoded::Still(image) => image.pixels.len() * 4,
            Decoded::Animated(frames) => frames.iter().map(|f| f.pixels.len() * 4).sum(),
        }
    }
}

enum Entry {
    Pending,
    Ready {
        decoded: Arc<Decoded>,
        /// The box it was decoded into (see [`fit_of`]).
        fit: Option<(u32, u32)>,
        /// Being decoded again, larger.
        growing: bool,
    },
    Failed(String),
}

/// Whether an animation decoded into `have` should be decoded again to be shown in `want`.
fn grows(have: Option<(u32, u32)>, want: Option<(u32, u32)>) -> bool {
    match (have, want) {
        (Some((w, h)), Some((nw, nh))) => nw > w || nh > h,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

struct Job {
    uri: String,
    bytes: Bytes,
    animated: bool,
    /// A still picture is shrunk to fit this box (see [`fit_of`]).
    fit: Option<(u32, u32)>,
    ctx: Context,
}

#[derive(Default)]
struct Queue {
    jobs: Mutex<Vec<Job>>,
    ready: Condvar,
}

pub struct BackgroundImageLoader {
    cache: Arc<Mutex<HashMap<String, Entry>>>,
    queue: Arc<Queue>,
    workers: std::sync::Once,
    /// For freeing the downloaded bytes of a marked address in [`ImageLoader::forget`].
    ctx: OnceLock<Context>,
}

impl Default for BackgroundImageLoader {
    fn default() -> Self {
        Self { cache: Arc::default(), queue: Arc::default(), workers: std::sync::Once::new(), ctx: OnceLock::new() }
    }
}

impl BackgroundImageLoader {
    pub const ID: &'static str = egui::generate_loader_id!(BackgroundImageLoader);

    fn start_workers(&self) {
        self.workers.call_once(|| {
            let n = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1)).clamp(1, 4);
            for i in 0..n {
                let (cache, queue) = (self.cache.clone(), self.queue.clone());
                let spawned = std::thread::Builder::new().name(format!("image-decode-{i}")).spawn(move || work(&cache, &queue));
                if let Err(e) = spawned {
                    tracing::warn!("image decoder thread did not start: {e}");
                }
            }
        });
    }
}

fn work(cache: &Mutex<HashMap<String, Entry>>, queue: &Queue) {
    loop {
        let job = {
            let mut jobs = queue.jobs.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                // Newest first: the picture on screen now, not one scrolled past.
                if let Some(job) = jobs.pop() {
                    break job;
                }
                jobs = queue.ready.wait(jobs).unwrap_or_else(|e| e.into_inner());
            }
        };
        let result = decode(&job.bytes, job.animated, job.fit);
        if let Ok((decoded, Some(durations))) = &result {
            let id = Id::new(job.uri.as_str());
            let weight = Animation { frames: durations.len(), bytes: decoded.byte_len() };
            let durations = FrameDurations::new(durations.clone());
            job.ctx.data_mut(|d| {
                d.insert_temp(id, durations);
                d.insert_temp(id, weight);
            });
        }
        let entry = match result {
            Ok((decoded, _)) => Entry::Ready { decoded: Arc::new(decoded), fit: job.fit, growing: false },
            Err(e) => {
                tracing::debug!("image {} not decoded: {e}", job.uri);
                Entry::Failed(e)
            }
        };
        let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
        // Forgotten while it was decoding: stays forgotten.
        if let Some(slot @ (Entry::Pending | Entry::Ready { growing: true, .. })) = cache.get_mut(&job.uri) {
            *slot = entry;
        }
        drop(cache);
        job.ctx.request_repaint();
    }
}

impl ImageLoader for BackgroundImageLoader {
    fn id(&self) -> &str {
        Self::ID
    }

    fn load(&self, ctx: &Context, uri: &str, hint: SizeHint) -> ImageLoadResult {
        // `"{uri}#{frame}"`: an animated picture's frame (egui adds it for .gif/.webp).
        let _ = self.ctx.set(ctx.clone());
        let (image_uri, frame) = match decode_animated_image_uri(uri) {
            Ok((image_uri, frame)) => (image_uri, Some(frame)),
            Err(_) => (uri, None),
        };
        let fit = fit_of(image_uri, hint);
        {
            let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            match cache.get_mut(image_uri) {
                Some(Entry::Ready { decoded, fit: have, growing }) => {
                    let image = decoded.frame(frame.unwrap_or(0));
                    // Shown larger than it was decoded for: decoded again, playing meanwhile.
                    if !*growing && matches!(**decoded, Decoded::Animated(_)) && grows(*have, fit) {
                        if let Ok(BytesPoll::Ready { bytes, .. }) = ctx.try_load_bytes(without_mark(image_uri)) {
                            *growing = true;
                            drop(cache);
                            self.start_workers();
                            let job = Job { uri: image_uri.to_string(), bytes, animated: true, fit, ctx: ctx.clone() };
                            self.queue.jobs.lock().unwrap_or_else(|e| e.into_inner()).push(job);
                            self.queue.ready.notify_one();
                        }
                    }
                    return Ok(ImagePoll::Ready { image });
                }
                Some(Entry::Pending) => return Ok(ImagePoll::Pending { size: None }),
                Some(Entry::Failed(e)) => return Err(LoadError::Loading(e.clone())),
                None => {}
            }
        }
        match ctx.try_load_bytes(without_mark(image_uri)) {
            Ok(BytesPoll::Ready { bytes, .. }) => {
                if format_of(&bytes).is_none() {
                    // Another loader may know it (or nobody does).
                    return Err(LoadError::NotSupported);
                }
                let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
                if cache.contains_key(image_uri) {
                    return Ok(ImagePoll::Pending { size: None });
                }
                cache.insert(image_uri.to_string(), Entry::Pending);
                drop(cache);
                self.start_workers();
                let job = Job { uri: image_uri.to_string(), bytes, animated: frame.is_some(), fit, ctx: ctx.clone() };
                self.queue.jobs.lock().unwrap_or_else(|e| e.into_inner()).push(job);
                self.queue.ready.notify_one();
                Ok(ImagePoll::Pending { size: None })
            }
            Ok(BytesPoll::Pending { size }) => Ok(ImagePoll::Pending { size }),
            Err(e) => Err(e),
        }
    }

    fn forget(&self, uri: &str) {
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        // One frame (egui forgets each frame once its texture is made, see `reduce_texture_memory`).
        let (uri, frame) = match decode_animated_image_uri(uri) {
            Ok((image_uri, _)) => (image_uri, true),
            Err(_) => (uri, false),
        };
        // An animation stays whole, or every next frame would decode it again. A still picture
        // under an animation's address (a WebP photo, a one-frame GIF) has its only texture now,
        // and goes like any other.
        if frame && !matches!(cache.get(uri), Some(Entry::Ready { decoded, .. }) if matches!(**decoded, Decoded::Still(_))) {
            return;
        }
        cache.remove(uri);
        drop(cache);
        // egui forgets the bytes under the address it was given; they were fetched under the one
        // without a frame or a mark.
        let fetched = without_mark(uri);
        if frame || fetched != uri {
            if let Some(ctx) = self.ctx.get() {
                for loader in ctx.loaders().bytes.lock().iter() {
                    loader.forget(fetched);
                }
            }
        }
    }

    fn forget_all(&self) {
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    fn byte_size(&self) -> usize {
        let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        cache
            .values()
            .map(|e| match e {
                Entry::Ready { decoded, .. } => decoded.byte_len(),
                Entry::Failed(e) => e.len(),
                Entry::Pending => 0,
            })
            .sum()
    }
}

/// The formats decoded here (the `image` crate's features), from the bytes.
fn format_of(bytes: &[u8]) -> Option<ImageFormat> {
    match image::guess_format(bytes).ok()? {
        f @ (ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::WebP) => Some(f),
        _ => None,
    }
}

/// Decodes `bytes`; with `animated`, every frame of a GIF/WebP animation and
/// how long each one shows (`None` for a still picture).
/// A still picture is shrunk to fit `fit` (keeping its shape) when given, [`MAX_SIDE`] otherwise.
fn decode(bytes: &[u8], animated: bool, fit: Option<(u32, u32)>) -> Result<(Decoded, Option<Vec<Duration>>), String> {
    let format = format_of(bytes).ok_or("unsupported image format")?;
    if animated {
        let frames = match format {
            ImageFormat::Gif => {
                let decoder = image::codecs::gif::GifDecoder::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
                Some(collect_frames(decoder.into_frames(), fit)?)
            }
            ImageFormat::WebP => {
                let decoder = image::codecs::webp::WebPDecoder::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
                if decoder.has_animation() {
                    Some(collect_frames(decoder.into_frames(), fit)?)
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some((frames, durations)) = frames {
            // A one-frame "animation" is a still picture: no repaints for it.
            if frames.len() > 1 {
                return Ok((Decoded::Animated(frames), Some(durations)));
            }
            if let Some(only) = frames.into_iter().next() {
                return Ok((Decoded::Still(only), None));
            }
        }
    }
    let image = image::load_from_memory_with_format(bytes, format).map_err(|e| e.to_string())?;
    let image = match fit {
        Some((w, h)) if image.width() > w || image.height() > h => image.resize(w, h, image::imageops::FilterType::Triangle),
        _ => shrink(image, MAX_SIDE),
    };
    Ok((Decoded::Still(Arc::new(to_color_image(image.into_rgba8()))), None))
}

fn collect_frames(frames: image::Frames<'_>, fit: Option<(u32, u32)>) -> Result<(Vec<Arc<ColorImage>>, Vec<Duration>), String> {
    let mut images = Vec::new();
    let mut durations = Vec::new();
    let mut pixels = 0u64;
    for frame in frames {
        let frame = frame.map_err(|e| e.to_string())?;
        let delay: Duration = frame.delay().into();
        let image = cover(DynamicImage::ImageRgba8(frame.into_buffer()), fit);
        let buffer = shrink(image, MAX_ANIMATED_SIDE).into_rgba8();
        pixels += u64::from(buffer.width()) * u64::from(buffer.height());
        images.push(Arc::new(to_color_image(buffer)));
        durations.push(if delay < MIN_FRAME { SLOW_FRAME } else { delay });
        // A huge animation plays its start rather than eat the memory.
        if images.len() >= MAX_FRAMES || pixels >= MAX_ANIMATED_PIXELS {
            break;
        }
    }
    if images.is_empty() {
        return Err("animation without frames".into());
    }
    Ok((images, durations))
}

/// `image` scaled down to just cover `fit` (never up): a photo's box is filled, and what
/// sticks out of it cropped when drawn.
fn cover(image: DynamicImage, fit: Option<(u32, u32)>) -> DynamicImage {
    let Some((w, h)) = fit else { return image };
    let (iw, ih) = (image.width().max(1) as f32, image.height().max(1) as f32);
    let scale = (w as f32 / iw).max(h as f32 / ih);
    if scale >= 1.0 {
        return image;
    }
    let side = |n: f32| ((n * scale).round() as u32).max(1);
    image.resize_exact(side(iw), side(ih), image::imageops::FilterType::Triangle)
}

/// Plays each animation through one texture, changed as its frames go by. Without it egui
/// keeps a texture for every frame, and some drivers a copy of each in memory.
#[derive(Default)]
pub struct AnimationTextures {
    playing: Mutex<HashMap<(String, TextureOptions), (TextureHandle, Arc<ColorImage>)>>,
}

impl TextureLoader for AnimationTextures {
    fn id(&self) -> &str {
        egui::generate_loader_id!(AnimationTextures)
    }

    fn load(&self, ctx: &Context, uri: &str, options: TextureOptions, hint: SizeHint) -> TextureLoadResult {
        let Ok((base, _)) = decode_animated_image_uri(uri) else { return Err(LoadError::NotSupported) };
        // Only what turned out to move: a still picture under such an address is egui's.
        if !plays(base) || animation(ctx, base).is_none() {
            return Err(LoadError::NotSupported);
        }
        let image = match ctx.try_load_image(uri, hint)? {
            ImagePoll::Ready { image } => image,
            ImagePoll::Pending { size } => return Ok(TexturePoll::Pending { size }),
        };
        let mut playing = self.playing.lock().unwrap_or_else(|e| e.into_inner());
        match playing.get_mut(&(base.to_string(), options)) {
            Some((texture, shown)) => {
                if !Arc::ptr_eq(shown, &image) {
                    texture.set(image.clone(), options);
                    *shown = image;
                }
                Ok(TexturePoll::Ready { texture: SizedTexture::from_handle(texture) })
            }
            None => {
                let texture = ctx.load_texture(base, image.clone(), options);
                let sized = SizedTexture::from_handle(&texture);
                playing.insert((base.to_string(), options), (texture, image));
                Ok(TexturePoll::Ready { texture: sized })
            }
        }
    }

    fn forget(&self, uri: &str) {
        let base = decode_animated_image_uri(uri).map_or(uri, |(base, _)| base);
        self.playing.lock().unwrap_or_else(|e| e.into_inner()).retain(|(u, _), _| u != base && u != uri);
    }

    fn forget_all(&self) {
        self.playing.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    fn byte_size(&self) -> usize {
        self.playing.lock().unwrap_or_else(|e| e.into_inner()).values().map(|(t, _)| t.byte_size()).sum()
    }
}

/// `image` scaled down so its longest side is at most `max` (never up).
fn shrink(image: DynamicImage, max: u32) -> DynamicImage {
    if image.width().max(image.height()) <= max {
        return image;
    }
    image.resize(max, max, image::imageops::FilterType::Triangle)
}

fn to_color_image(buffer: RgbaImage) -> ColorImage {
    let size = [buffer.width() as usize, buffer.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, buffer.as_raw())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Frame, ImageEncoder, Rgba};

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = RgbaImage::from_pixel(w, h, Rgba([10, 20, 30, 255]));
        let mut out = Vec::new();
        image::codecs::png::PngEncoder::new(&mut out).write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgba8).unwrap();
        out
    }

    fn gif(frames: usize, side: u32, delay_ms: u32) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = GifEncoder::new(&mut out);
            enc.set_repeat(Repeat::Infinite).unwrap();
            for i in 0..frames {
                let img = RgbaImage::from_pixel(side, side, Rgba([(i * 40 % 255) as u8, 0, 0, 255]));
                enc.encode_frame(Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(delay_ms, 1))).unwrap();
            }
        }
        out
    }

    #[test]
    fn a_small_picture_keeps_its_size() {
        let (decoded, durations) = decode(&png(300, 200), false, None).unwrap();
        assert!(durations.is_none());
        match decoded {
            Decoded::Still(img) => assert_eq!(img.size, [300, 200]),
            Decoded::Animated(_) => panic!("still expected"),
        }
    }

    #[test]
    fn a_huge_photo_is_shrunk_keeping_its_shape() {
        let (decoded, _) = decode(&png(4000, 3000), false, None).unwrap();
        match decoded {
            Decoded::Still(img) => assert_eq!(img.size, [2048, 1536]),
            Decoded::Animated(_) => panic!("still expected"),
        }
    }

    #[test]
    fn a_gif_asked_as_animation_has_its_frames_and_timing() {
        let (decoded, durations) = decode(&gif(3, 32, 70), true, None).unwrap();
        match decoded {
            Decoded::Animated(frames) => assert_eq!(frames.len(), 3),
            Decoded::Still(_) => panic!("animation expected"),
        }
        assert_eq!(durations.unwrap(), vec![Duration::from_millis(70); 3]);
    }

    #[test]
    fn too_fast_frames_play_like_in_a_browser() {
        let (_, durations) = decode(&gif(2, 16, 0), true, None).unwrap();
        assert_eq!(durations.unwrap(), vec![SLOW_FRAME; 2]);
    }

    #[test]
    fn a_gif_asked_as_still_is_its_first_frame() {
        let (decoded, durations) = decode(&gif(3, 32, 70), false, None).unwrap();
        assert!(matches!(decoded, Decoded::Still(_)));
        assert!(durations.is_none());
    }

    #[test]
    fn a_one_frame_gif_is_a_still_picture() {
        let (decoded, durations) = decode(&gif(1, 32, 70), true, None).unwrap();
        assert!(matches!(decoded, Decoded::Still(_)));
        assert!(durations.is_none());
    }

    #[test]
    fn big_animations_are_shrunk_and_cut_short() {
        let (decoded, durations) = decode(&gif(4, 1280, 50), true, None).unwrap();
        match decoded {
            Decoded::Animated(frames) => assert!(frames.iter().all(|f| f.size == [640, 640])),
            Decoded::Still(_) => panic!("animation expected"),
        }
        assert_eq!(durations.unwrap().len(), 4);

        let many = decode(&gif(MAX_FRAMES + 20, 8, 50), true, None).unwrap().1.unwrap();
        assert_eq!(many.len(), MAX_FRAMES);
    }

    #[test]
    fn a_picture_is_decoded_at_the_size_it_is_shown() {
        // Shown at 512×320 (×2 on a high-density screen): decoded into 1024×640, not 2048.
        let fit = fit_of("https://x/p.png", SizeHint::Size(1024, 640));
        assert_eq!(fit, Some((1024, 640)));
        let (decoded, _) = decode(&png(4000, 2500), false, fit).unwrap();
        match decoded {
            Decoded::Still(img) => assert_eq!(img.size, [1024, 640]),
            _ => panic!("still"),
        }
        // The viewer's address, and a hint with no box, decode at full size.
        assert_eq!(fit_of(&full_size("https://x/p.png"), SizeHint::Size(100, 100)), None);
        assert_eq!(fit_of("https://x/p.png", SizeHint::Scale(1.0.into())), None);
        assert_eq!(without_mark(&full_size("https://x/p.png")), "https://x/p.png");
        // Slightly different sizes share one decode.
        assert_eq!(fit_of("u", SizeHint::Size(1000, 630)), Some((1024, 640)));
    }

    #[test]
    fn a_picture_behind_a_signed_link_opens_at_full_size() {
        // A pasted screenshot: a still WebP whose link ends in its signature.
        let signed = "bytes://uploads/a/shot.webp?e=1794787200&s=abc";
        let img = RgbaImage::from_pixel(1600, 900, Rgba([10, 20, 30, 255]));
        let mut file = Vec::new();
        image::codecs::webp::WebPEncoder::new_lossless(&mut file).write_image(img.as_raw(), 1600, 900, image::ExtendedColorType::Rgba8).unwrap();
        let ctx = Context::default();
        let loader = BackgroundImageLoader::default();
        ctx.include_bytes(signed, file);
        let poll = |uri: &str, hint| {
            for _ in 0..3000 {
                match loader.load(&ctx, uri, hint) {
                    Ok(ImagePoll::Ready { image }) => return image.size,
                    Ok(ImagePoll::Pending { .. }) => std::thread::sleep(Duration::from_millis(10)),
                    Err(e) => panic!("{uri}: {e}"),
                }
            }
            panic!("{uri} never got ready");
        };
        // The chat's copy, at the size it is drawn there.
        let chat = playable(signed);
        assert_eq!(poll(&format!("{chat}#0"), SizeHint::Size(512, 288)), [512, 288]);
        // The viewer's: another address, so not that copy, and the file is fetched from the link itself.
        let viewer = full_size(&chat);
        assert_eq!(viewer, "bytes://uploads/a/shot.webp?e=1794787200&s=abc#.webp#full");
        assert!(plays(&viewer), "an animated one plays in the viewer too");
        assert_eq!(without_mark(&viewer), signed);
        assert_eq!(poll(&format!("{viewer}#0"), SizeHint::Size(512, 288)), [1600, 900]);
    }

    #[test]
    fn what_is_not_a_picture_is_left_to_other_loaders() {
        assert!(format_of(b"<svg xmlns='http://www.w3.org/2000/svg'/>").is_none());
        assert!(decode(b"not an image", false, None).is_err());
    }

    /// Polls `uri` until the workers are done. The limit (30 s) is only a safety net: a debug
    /// build on a slow CI runner takes seconds to decode, and that is not what is tested.
    fn load_until_ready(loader: &BackgroundImageLoader, ctx: &Context, uri: &str) -> Arc<ColorImage> {
        for _ in 0..3000 {
            match loader.load(ctx, uri, SizeHint::default()) {
                Ok(ImagePoll::Ready { image }) => return image,
                Ok(ImagePoll::Pending { .. }) => std::thread::sleep(Duration::from_millis(10)),
                Err(e) => panic!("{uri}: {e}"),
            }
        }
        panic!("{uri} never got ready");
    }

    #[test]
    fn the_first_load_does_not_decode_in_the_frame() {
        let ctx = Context::default();
        let loader = BackgroundImageLoader::default();
        // Over the 2048 px limit, so it is also shrunk on the worker (a 4000×3000 one took over the
        // poll's old 5 s in debug builds on the release runners).
        ctx.include_bytes("bytes://photo.png", png(2200, 1650));
        // Answers at once, without decoding: the frame goes on.
        assert!(matches!(loader.load(&ctx, "bytes://photo.png", SizeHint::default()), Ok(ImagePoll::Pending { .. })));
        assert_eq!(load_until_ready(&loader, &ctx, "bytes://photo.png").size, [2048, 1536]);
    }

    #[test]
    fn an_animation_plays_through_egui_frame_uris() {
        let ctx = Context::default();
        let loader = BackgroundImageLoader::default();
        ctx.include_bytes("bytes://dance.gif", gif(3, 16, 80));
        load_until_ready(&loader, &ctx, "bytes://dance.gif#0");
        // egui reads the timing from here to pick the frame.
        let durations: Option<FrameDurations> = ctx.data(|d| d.get_temp(Id::new("bytes://dance.gif")));
        assert_eq!(durations.unwrap().all().count(), 3);
        let first = load_until_ready(&loader, &ctx, "bytes://dance.gif#0");
        let second = load_until_ready(&loader, &ctx, "bytes://dance.gif#1");
        assert_ne!(first.pixels[0], second.pixels[0]);
    }

    #[test]
    fn a_signed_gif_link_plays_too() {
        let signed = "bytes://uploads/a/dance.gif?e=1794787200&s=abc";
        // The mark goes after the signature, and only where it is needed.
        let shown = playable(signed);
        assert_eq!(shown, "bytes://uploads/a/dance.gif?e=1794787200&s=abc#.gif");
        assert_eq!(playable("https://x/uploads/a/p.WEBP?e=1&s=2"), "https://x/uploads/a/p.WEBP?e=1&s=2#.webp");
        assert_eq!(playable("https://x/uploads/dance.gif"), "https://x/uploads/dance.gif");
        assert_eq!(playable("https://x/uploads/a/photo.png?e=1&s=2"), "https://x/uploads/a/photo.png?e=1&s=2");
        assert_eq!(playable("https://x/page?file=dance.gif"), "https://x/page?file=dance.gif", "already ends as egui wants");
        assert_eq!(without_mark(&shown), signed);
        assert_eq!(without_mark("https://x/uploads/dance.gif"), "https://x/uploads/dance.gif");

        // The bytes are fetched from the signed link itself; the frames and the timing go by the marked one.
        let ctx = Context::default();
        let loader = BackgroundImageLoader::default();
        ctx.include_bytes(signed, gif(3, 16, 80));
        let first = load_until_ready(&loader, &ctx, &format!("{shown}#0"));
        let durations: Option<FrameDurations> = ctx.data(|d| d.get_temp(Id::new(shown.as_ref())));
        assert_eq!(durations.unwrap().all().count(), 3);
        let second = load_until_ready(&loader, &ctx, &format!("{shown}#1"));
        assert_ne!(first.pixels[0], second.pixels[0]);
    }

    #[test]
    fn an_animation_says_what_it_weighs() {
        let ctx = Context::default();
        let loader = BackgroundImageLoader::default();
        ctx.include_bytes("bytes://weigh.gif", gif(3, 16, 80));
        assert_eq!(animation(&ctx, "bytes://weigh.gif"), None);
        load_until_ready(&loader, &ctx, "bytes://weigh.gif#0");
        assert_eq!(animation(&ctx, "bytes://weigh.gif"), Some(Animation { frames: 3, bytes: 3 * 16 * 16 * 4 }));
        // A still picture has none.
        ctx.include_bytes("bytes://still.png", png(10, 10));
        load_until_ready(&loader, &ctx, "bytes://still.png");
        assert_eq!(animation(&ctx, "bytes://still.png"), None);
    }

    #[test]
    fn a_frame_forgotten_keeps_the_animation_but_frees_a_still_picture() {
        let ctx = Context::default();
        let loader = BackgroundImageLoader::default();
        // egui forgets each frame once its texture is made: the other frames are still needed.
        ctx.include_bytes("bytes://keep.gif", gif(3, 16, 80));
        load_until_ready(&loader, &ctx, "bytes://keep.gif#0");
        loader.forget("bytes://keep.gif#0");
        assert_eq!(loader.byte_size(), 3 * 16 * 16 * 4);
        loader.forget("bytes://keep.gif");
        assert_eq!(loader.byte_size(), 0);
        // One frame under an animation's address is a still picture: its texture made, it goes.
        ctx.include_bytes("bytes://one.gif", gif(1, 16, 80));
        load_until_ready(&loader, &ctx, "bytes://one.gif#0");
        assert_eq!(loader.byte_size(), 16 * 16 * 4);
        loader.forget("bytes://one.gif#0");
        assert_eq!(loader.byte_size(), 0);
    }

    #[test]
    fn which_addresses_egui_plays() {
        assert!(plays("https://x/dance.gif"));
        assert!(plays("https://x/uploads/a/dance.gif?e=1&s=2#.gif"));
        assert!(plays(&full_size("https://x/photo.webp")));
        assert!(!plays("https://x/photo.png"));
        assert!(!plays("https://x/uploads/a/dance.gif?e=1&s=2"));
    }

    /// Draws `uri` (or nothing) for one frame at `time` seconds, the way the app does.
    fn frame(ctx: &Context, uri: Option<&str>, time: f64) {
        let input = egui::RawInput { time: Some(time), ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if let Some(uri) = uri {
                    ui.add(egui::Image::new(uri));
                }
            });
        });
    }

    fn textures(ctx: &Context) -> usize {
        ctx.tex_manager().read().allocated().count()
    }

    #[test]
    fn forgetting_an_animation_frees_every_frame() {
        let signed = "bytes://uploads/a/loop.gif?e=1794787200&s=abc";
        for uri in ["bytes://loop.gif".to_string(), playable(signed).into_owned()] {
            let ctx = Context::default();
            let loader = Arc::new(BackgroundImageLoader::default());
            ctx.add_image_loader(loader.clone());
            ctx.add_texture_loader(Arc::new(AnimationTextures::default()));
            ctx.options_mut(|o| o.reduce_texture_memory = true);
            ctx.include_bytes(without_mark(&uri).to_string(), gif(4, 16, 100));
            frame(&ctx, None, 0.0);
            let before = textures(&ctx);

            // Until it is decoded, then once through: one texture for its four frames.
            let mut time = 0.0;
            for _ in 0..3000 {
                frame(&ctx, Some(&uri), time);
                if textures(&ctx) > before {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            for _ in 0..8 {
                time += 0.1;
                frame(&ctx, Some(&uri), time);
            }
            assert_eq!(textures(&ctx), before + 1, "{uri}");
            assert_eq!(loader.byte_size(), 4 * 16 * 16 * 4, "{uri}: the animation stays decoded while it plays");

            forget(&ctx, &uri);
            assert_eq!(textures(&ctx), before, "{uri}");
            assert_eq!(loader.byte_size(), 0, "{uri}");
            assert_eq!(animation(&ctx, &uri), None, "{uri}");
            assert!(ctx.try_load_bytes(without_mark(&uri)).is_err(), "{uri}: the download is gone too");
        }
    }

    #[test]
    fn a_photo_that_moves_has_a_still_of_its_own() {
        assert_eq!(still("https://x/a.gif").as_deref(), Some("https://x/a.gif~still"));
        assert_eq!(still("https://x/a.GIF?e=1&s=2").as_deref(), Some("https://x/a.GIF?e=1&s=2~still"));
        assert_eq!(still("https://x/a.png"), None);
        let uri = still("bytes://photo.gif").unwrap();
        assert_eq!(without_mark(&uri), "bytes://photo.gif");
        assert!(!plays(&uri), "egui must not play it");
        let ctx = Context::default();
        let loader = BackgroundImageLoader::default();
        ctx.include_bytes("bytes://photo.gif", gif(5, 64, 80));
        load_until_ready(&loader, &ctx, &uri);
        assert_eq!(animation(&ctx, &uri), None);
        assert_eq!(loader.byte_size(), 64 * 64 * 4, "one frame, not five");
    }

    #[test]
    fn an_animation_is_decoded_for_where_it_shows_and_again_when_that_grows() {
        let frames = |fit| match decode(&gif(3, 640, 50), true, fit).unwrap().0 {
            Decoded::Animated(f) => f[0].size,
            Decoded::Still(_) => panic!("animation expected"),
        };
        // A profile photo: 16 KB a frame instead of 1.6 MB.
        assert_eq!(frames(Some((128, 128))), [128, 128]);
        assert_eq!(frames(None), [640, 640]);
        // It covers its box, whatever its shape, and is never made larger.
        assert_eq!(cover(DynamicImage::new_rgba8(640, 450), Some((384, 128))).width(), 384);
        assert_eq!(cover(DynamicImage::new_rgba8(64, 64), Some((128, 128))).width(), 64);

        assert!(grows(Some((128, 128)), Some((256, 128))) && grows(Some((128, 128)), None));
        assert!(!grows(Some((256, 256)), Some((128, 128))) && !grows(None, Some((128, 128))));

        let ctx = Context::default();
        let loader = Arc::new(BackgroundImageLoader::default());
        ctx.include_bytes("bytes://grow.gif", gif(3, 400, 80));
        let at = |side: u32, wanted: usize| {
            for _ in 0..3000 {
                match loader.load(&ctx, "bytes://grow.gif#0", SizeHint::Size(side, side)) {
                    Ok(ImagePoll::Ready { image }) if image.size == [wanted, wanted] => return,
                    Ok(_) => std::thread::sleep(Duration::from_millis(10)),
                    Err(e) => panic!("{e}"),
                }
            }
            panic!("never {wanted}");
        };
        at(40, 128);
        at(300, 384);
        // Small again: what is here will do.
        at(40, 384);
    }

    #[test]
    fn a_broken_picture_fails_once_and_is_not_retried() {
        let ctx = Context::default();
        let loader = BackgroundImageLoader::default();
        let mut bytes = png(10, 10);
        bytes.truncate(40);
        ctx.include_bytes("bytes://broken.png", bytes);
        let mut last = None;
        for _ in 0..500 {
            match loader.load(&ctx, "bytes://broken.png", SizeHint::default()) {
                Ok(ImagePoll::Pending { .. }) => std::thread::sleep(Duration::from_millis(10)),
                other => {
                    last = Some(other);
                    break;
                }
            }
        }
        assert!(matches!(last, Some(Err(LoadError::Loading(_)))));
    }

    #[test]
    fn frames_wrap_around() {
        let a = Arc::new(ColorImage::new([1, 1], egui::Color32::RED));
        let b = Arc::new(ColorImage::new([1, 1], egui::Color32::BLUE));
        let anim = Decoded::Animated(vec![a.clone(), b.clone()]);
        assert!(Arc::ptr_eq(&anim.frame(0), &a));
        assert!(Arc::ptr_eq(&anim.frame(3), &b));
    }
}
