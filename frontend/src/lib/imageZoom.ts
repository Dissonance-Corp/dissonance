// Zoom in the image preview: the same math as the native app's viewer
// (desktop-native views/image_viewer.rs). The picture is fitted to the window at
// zoom 1, grows with the zoom until it fills the room it has, and from then on is
// cropped. `center` is the point of the picture (0–1 on each side) in the middle
// of the view.

export interface Size {
  w: number
  h: number
}

export interface Point {
  x: number
  y: number
}

/** The part of the picture shown (0–1 on each side). */
export interface View {
  x: number
  y: number
  w: number
  h: number
}

export const MAX_ZOOM = 8
/** Where a double click takes a fitted picture. */
export const DOUBLE_CLICK_ZOOM = 3

/**
 * A picture of `natural` size fitted to `max`, keeping its shape: a large one is
 * shrunk and a small one enlarged, so it always takes the room the window has.
 */
export function fit(natural: Size, max: Size): Size {
  const s = Math.min(max.w / natural.w, max.h / natural.h)
  return { w: natural.w * s, h: natural.h * s }
}

/** Keeps a view of `size` inside the picture. */
export function clampCenter(center: Point, size: Size): Point {
  const clamp = (v: number, half: number) => Math.min(Math.max(v, half), 1 - half)
  return { x: clamp(center.x, size.w / 2), y: clamp(center.y, size.h / 2) }
}

/** The part shown and the size it takes on screen. */
export function visible(fitted: Size, max: Size, zoom: number, center: Point): { view: View; shown: Size } {
  const content = { w: fitted.w * zoom, h: fitted.h * zoom }
  const shown = { w: Math.min(content.w, max.w), h: Math.min(content.h, max.h) }
  const size = { w: shown.w / content.w, h: shown.h / content.h }
  const c = clampCenter(center, size)
  return { view: { x: c.x - size.w / 2, y: c.y - size.h / 2, w: size.w, h: size.h }, shown }
}

/** Zooms by `factor`, keeping the picture's point under `at` (0–1 across what is shown) still. */
export function zoomAt(
  state: { zoom: number; center: Point },
  fitted: Size,
  max: Size,
  factor: number,
  at: Point
): { zoom: number; center: Point } {
  const { view } = visible(fitted, max, state.zoom, state.center)
  const point = { x: view.x + view.w * at.x, y: view.y + view.h * at.y }
  const zoom = Math.min(Math.max(state.zoom * factor, 1), MAX_ZOOM)
  const next = visible(fitted, max, zoom, state.center).view
  // The same point under the pointer: the view's corner moves with it.
  const center = clampCenter(
    { x: point.x - next.w * at.x + next.w / 2, y: point.y - next.h * at.y + next.h / 2 },
    { w: next.w, h: next.h }
  )
  return { zoom, center }
}
