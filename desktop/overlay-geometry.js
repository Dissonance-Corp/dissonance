'use strict'

// Pure helpers for the on-screen drawing overlay (no Electron imports, so tests need no app).
const MAX_POINTS = 5000
const MAX_WIDTH = 24
/** The longest time a stroke may stay (the longest offered, 5 min). */
const MAX_LIFE_MS = 5 * 60 * 1000
const COLOR = /^#[0-9a-f]{3,8}$/i

/** What the page chose to share, from the capture source id: `window:<HWND>:<n>` or `screen:<n>:<m>`. */
function parseSourceId(id) {
  if (typeof id !== 'string') return null
  const window = /^window:(\d{1,20}):\d+$/.exec(id)
  if (window) return { kind: 'window', hwnd: window[1] }
  return /^screen:\d+:\d+$/.test(id) ? { kind: 'screen' } : null
}

/** The display a screen source captures; falls back to `primary` when its `display_id` is unknown. */
function findDisplay(displays, displayId, primary) {
  return displays.find((display) => displayId && String(display.id) === String(displayId)) || primary
}

const toRect = (left, top, right, bottom) => ({ x: left, y: top, width: right - left, height: bottom - top })
const usable = (rect) => rect.width > 0 && rect.height > 0 && rect.width < 100000 && rect.height < 100000

/**
 * One line from the window helper:
 *   `gone` | `iconic` | `rect <cl>,<ct>,<cr>,<cb> <fl>,<ft>,<fr>,<fb>` (client area, then DWM frame; physical pixels).
 */
function parseRectLine(line) {
  const text = String(line).trim()
  if (text === 'gone') return { state: 'gone' }
  if (text === 'iconic') return { state: 'iconic' }
  const match = /^rect (-?\d+),(-?\d+),(-?\d+),(-?\d+) (-?\d+),(-?\d+),(-?\d+),(-?\d+)$/.exec(text)
  if (!match) return null
  const n = match.slice(1).map(Number)
  const client = toRect(n[0], n[1], n[2], n[3])
  const frame = toRect(n[4], n[5], n[6], n[7])
  if (!usable(client) && !usable(frame)) return null
  return { state: 'rect', client, frame }
}

/**
 * The capture shows either a window's client area or its full frame, depending on the
 * app. The shared video's aspect ratio tells which one it is; the client area wins a tie.
 */
function chooseRect({ client, frame }, aspect) {
  if (!usable(frame)) return client
  if (!usable(client) || !(aspect > 0)) return usable(client) ? client : frame
  const off = (rect) => Math.abs(rect.width / rect.height - aspect)
  return off(frame) < off(client) ? frame : client
}

/**
 * The video is a hair different from the window's rectangle: encoders need even sizes, so
 * 624x361 becomes 624x360, anchored at the top-left. The overlay takes the video's exact
 * shape so a point at 0..1 lands on the same pixel in both. A bigger difference means the
 * rectangle is not what is being captured, and it is left alone.
 */
const ASPECT_TOLERANCE = 0.02
const SIZE_TOLERANCE = 2 // px: the encoder drops at most an odd pixel per side

/** `size` is the video's exact `{ width, height }` when known; `aspect` is all there may be otherwise. */
function matchAspect(rect, aspect, size) {
  if (!usable(rect)) return rect
  if (
    size &&
    size.width > 0 &&
    size.height > 0 &&
    Math.abs(rect.width - size.width) <= SIZE_TOLERANCE &&
    Math.abs(rect.height - size.height) <= SIZE_TOLERANCE
  ) {
    return { ...rect, width: size.width, height: size.height }
  }
  if (!(aspect > 0)) return rect
  const own = rect.width / rect.height
  if (Math.abs(own - aspect) / aspect > ASPECT_TOLERANCE) return rect
  return { ...rect, height: rect.width / aspect }
}

/**
 * Where the overlay goes, in DIPs: `{ show: true, bounds }` or `{ show: false }` when there is
 * nothing to draw on (no source, a minimised or closed window, an unreadable position).
 *  - screen: the whole display the source captures.
 *  - window: the captured area of the window, asked from the helper (`queryWindow`);
 *    `toDip` converts that physical-pixel rectangle.
 */
async function resolveOverlayBounds({ source, aspect, size, displays, primary, queryWindow, toDip }) {
  const parsed = source && parseSourceId(source.id)
  if (!parsed) return { show: false }
  if (parsed.kind === 'screen') {
    const display = findDisplay(displays, source.displayId, primary)
    return display ? { show: true, bounds: { ...display.bounds } } : { show: false }
  }
  const answer = parseRectLine(await queryWindow(parsed.hwnd))
  if (!answer || answer.state !== 'rect') return { show: false }
  const rect = matchAspect(chooseRect(answer, aspect), aspect, size)
  return usable(rect) ? { show: true, bounds: toDip(rect) } : { show: false }
}

const clamp01 = (value) => Math.min(Math.max(value, 0), 1)

/** A stroke from the data channel, or null. Anything else is rebuilt field by field, never passed through. */
function sanitizeStroke(raw) {
  if (!raw || typeof raw !== 'object' || !Array.isArray(raw.points)) return null
  const points = []
  for (const point of raw.points.slice(0, MAX_POINTS)) {
    if (!point || !Number.isFinite(point.x) || !Number.isFinite(point.y)) continue
    points.push({ x: clamp01(point.x), y: clamp01(point.y) })
  }
  if (points.length === 0) return null
  const width = Number.isFinite(raw.width) ? Math.min(Math.max(raw.width, 1), MAX_WIDTH) : 3
  const stroke = {
    points,
    color: typeof raw.color === 'string' && COLOR.test(raw.color) ? raw.color : '#f23f43',
    width,
    isLaser: raw.isLaser === true,
  }
  // Pen ink on a live with a time: how long it has left before it fades out and goes (ms).
  if (Number.isFinite(raw.lifeMs) && raw.lifeMs > 0) stroke.lifeMs = Math.min(raw.lifeMs, MAX_LIFE_MS)
  return stroke
}

/** `{ type: 'stroke', stroke }` or `{ type: 'clear' }`, or null for anything else. */
function sanitizeDrawEvent(raw) {
  if (!raw || typeof raw !== 'object') return null
  if (raw.type === 'clear') return { type: 'clear' }
  if (raw.type !== 'stroke') return null
  const stroke = sanitizeStroke(raw.stroke)
  return stroke ? { type: 'stroke', stroke } : null
}

module.exports = {
  MAX_POINTS,
  parseSourceId,
  findDisplay,
  parseRectLine,
  chooseRect,
  matchAspect,
  resolveOverlayBounds,
  sanitizeStroke,
  sanitizeDrawEvent,
}
