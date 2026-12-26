//! The windows on a Mac's screen, as its window server lists them. Their titles are left
//! out: those need the Screen Recording permission, nothing here does.

use objc2_core_foundation::{CFDictionary, CFNumber, CFString, CFType, CGRect};
use objc2_core_graphics::{
    kCGWindowBounds, kCGWindowIsOnscreen, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerPID, CGRectMakeWithDictionaryRepresentation,
    CGWindowListCopyWindowInfo, CGWindowListOption,
};

/// x, y, width and height in points of the global screen space (from the main screen's top left).
pub type Bounds = (i32, i32, i32, i32);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub id: u32,
    pub pid: u32,
    /// 0 is an ordinary window; menus, the Dock and what floats are above it.
    pub layer: i64,
    pub place: Bounds,
}

pub fn bounds(r: CGRect) -> Bounds {
    (r.origin.x.round() as i32, r.origin.y.round() as i32, r.size.width.round() as i32, r.size.height.round() as i32)
}

/// Every window on screen now, front to back.
pub fn on_screen() -> Vec<Window> {
    list(CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements, 0)
}

/// The window `id`, if it is on screen (not minimized or closed).
pub fn window(id: u32) -> Option<Window> {
    list(CGWindowListOption::OptionIncludingWindow, id).pop()
}

fn list(which: CGWindowListOption, id: u32) -> Vec<Window> {
    let Some(list) = CGWindowListCopyWindowInfo(which, id) else { return Vec::new() };
    // SAFETY: the list holds dictionaries, with these values under these names.
    unsafe {
        let list = list.cast_unchecked::<CFDictionary<CFString, CFType>>();
        list.iter()
            .filter_map(|w| {
                // Only there for a window on screen.
                w.get(kCGWindowIsOnscreen)?;
                let number = |key| w.get(key)?.downcast_ref::<CFNumber>()?.as_i64();
                let mut rect = CGRect::default();
                let place = w.get(kCGWindowBounds)?;
                CGRectMakeWithDictionaryRepresentation(place.downcast_ref::<CFDictionary>(), &mut rect).then_some(())?;
                Some(Window {
                    id: number(kCGWindowNumber)? as u32,
                    pid: number(kCGWindowOwnerPID)? as u32,
                    layer: number(kCGWindowLayer)?,
                    place: bounds(rect),
                })
            })
            .collect()
    }
}
