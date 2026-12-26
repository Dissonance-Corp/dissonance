//! The pointer of whoever controls this Mac (`crate::overlay`, controle remoto):
//! a small panel that ignores the mouse, floats over every program and space,
//! and only moves as their mouse goes.
//!
//! Kept out of captures: the person controlling already has their own pointer
//! over the picture.

use crate::overlay::{ghost_target, render_ghost};
use dispatch2::DispatchQueue;
use dissonance_core::store::Store;
use objc2::rc::Retained;
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSBitmapImageRep, NSColor, NSDeviceRGBColorSpace, NSFont, NSImage, NSImageView, NSPanel, NSPopUpMenuWindowLevel, NSScreen,
    NSTextField, NSWindowCollectionBehavior, NSWindowSharingType, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

/// Drawn at two pixels a point, for the sharper screens; the others shrink it.
const SCALE: f32 = 2.0;
/// Seconds between looks at where the pointer is.
const FRAME: Duration = Duration::from_millis(16);

/// Name, color and the tip's place, in points of the global screen space.
type Look = (String, [u8; 3], (i32, i32));

/// Watches the controller from a thread of its own (the app may be hidden, not painting);
/// the panel itself belongs to the main one.
pub fn spawn(store: Arc<Store>) {
    let watch = move || {
        let mut shown: Option<Look> = None;
        loop {
            let look = ghost_target(&store).map(|(name, at)| {
                let accent = crate::theme::pal().accent;
                (name, [accent.r(), accent.g(), accent.b()], at)
            });
            if look != shown {
                shown = look.clone();
                DispatchQueue::main().exec_async(move || show(look));
            }
            std::thread::sleep(if shown.is_some() { FRAME } else { Duration::from_millis(150) });
        }
    };
    if let Err(e) = std::thread::Builder::new().name("ghost-pointer".into()).spawn(watch) {
        tracing::warn!("ghost pointer thread failed to start: {e}");
    }
}

struct Ghost {
    panel: Retained<NSPanel>,
    /// What it was drawn for.
    name: String,
    rgb: [u8; 3],
    /// The arrow's tip inside it, from its top left.
    tip: (f64, f64),
}

thread_local! {
    static GHOST: RefCell<Option<Ghost>> = const { RefCell::new(None) };
}

fn show(look: Option<Look>) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    GHOST.with_borrow_mut(|ghost| {
        let Some((name, rgb, (x, y))) = look else {
            if let Some(g) = ghost {
                g.panel.orderOut(None);
            }
            return;
        };
        if ghost.as_ref().is_none_or(|g| g.name != name || g.rgb != rgb) {
            if let Some(old) = ghost.take() {
                old.panel.orderOut(None);
            }
            *ghost = draw(name, rgb, mtm);
        }
        let Some(g) = ghost else { return };
        // AppKit measures up from the main screen's bottom.
        let Some(main) = NSScreen::screens(mtm).firstObject() else { return };
        g.panel.setFrameTopLeftPoint(NSPoint::new(x as f64 - g.tip.0, main.frame().size.height - (y as f64 - g.tip.1)));
        if !g.panel.isVisible() {
            g.panel.orderFrontRegardless();
        }
    });
}

/// A panel with the arrow and the pill by `render_ghost`, and the name in a label.
fn draw(name: String, rgb: [u8; 3], mtm: MainThreadMarker) -> Option<Ghost> {
    let short: String = name.chars().take(32).collect();
    let label = NSTextField::labelWithString(&NSString::from_str(&short), mtm);
    label.setFont(Some(&NSFont::boldSystemFontOfSize(12.0)));
    label.setTextColor(Some(&NSColor::whiteColor()));
    label.sizeToFit();
    let text = label.frame().size;

    let mut pixels = Vec::new();
    let shape = render_ghost(rgb, SCALE, (text.width * SCALE as f64).ceil() as usize, (text.height * SCALE as f64).ceil() as usize, &mut pixels);
    // BGRA (Windows' order) → RGBA.
    pixels.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    let points = |px: f64| px / SCALE as f64;
    let size = NSSize::new(points(shape.w as f64), points(shape.h as f64));
    // SAFETY: with no planes given it allocates its own, `h` rows of `w * 4` bytes, which is what is copied.
    let picture = unsafe {
        let picture = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            shape.w as isize,
            shape.h as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            (shape.w * 4) as isize,
            32,
        )?;
        let data = picture.bitmapData();
        if data.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), data, pixels.len());
        picture
    };
    let image = NSImage::initWithSize(NSImage::alloc(), size);
    image.addRepresentation(&picture);

    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        NSRect::new(NSPoint::ZERO, size),
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    // SAFETY: `Retained` holds it; closing must not free it too.
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    panel.setIgnoresMouseEvents(true);
    panel.setHidesOnDeactivate(false);
    panel.setLevel(NSPopUpMenuWindowLevel);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::IgnoresCycle,
    );
    panel.setSharingType(NSWindowSharingType::None);
    let content = panel.contentView()?;
    let view = NSImageView::imageViewWithImage(&image, mtm);
    view.setFrame(NSRect::new(NSPoint::ZERO, size));
    content.addSubview(&view);
    label.setFrameOrigin(NSPoint::new(points(shape.text.0 as f64), size.height - points(shape.text.1 as f64) - text.height));
    content.addSubview(&label);
    Some(Ghost { panel, name, rgb, tip: (points(shape.tip.0 as f64), points(shape.tip.1 as f64)) })
}
