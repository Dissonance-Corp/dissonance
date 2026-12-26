/**
 * Drawing over a live: the strokes and who may remove which (ScreenShareAnnotation, and the
 * desktop overlay over the sharer's own screen, lib/annotationOverlay).
 *
 * Messages travel on the LiveKit data channel as `{dissonance_draw: {type, targetSharerId, …}}`:
 *
 * - `stroke`: a finished stroke. It replaces the one of the same id that `live` drew.
 * - `live` (`from`): a stroke still being drawn, sent as it grows: its points from index
 *   `from` on. The others see it as it is drawn; an older app ignores it and waits for `stroke`.
 * - `erase` (`ids`): the sender removes some of their own strokes (eraser, undo, "erase mine").
 * - `clear`: from the person sharing, every stroke on their live goes; from anyone else (an
 *   older app's trash key), only that person's own strokes.
 * - `policy`: from the person sharing, who may draw on their live (`DrawPolicy`). Strokes it
 *   doesn't allow are dropped on arrival, so an older app that still sends them is ignored.
 *   With it, `fade`: how many seconds pen strokes stay before they go (`DrawFade`; 0 or
 *   missing, from an older app, = until someone erases them).
 *
 * Who drew a stroke is the participant who sent it, as LiveKit reports it, never a field in
 * the message: nobody can erase someone else's stroke by claiming to be them. When it was drawn
 * is when it arrived here: every computer's clock is a little different.
 */

export interface StrokePoint {
  x: number // Normalized 0..1 over the picture
  y: number
}

export interface DrawStroke {
  id: string
  points: StrokePoint[]
  color: string
  width: number
  isLaser: boolean // Disappearing ink, gone after LASER_MS
  createdAt: number // When it arrived here (ms; the sender's clock is replaced on arrival)
  /** Identity of the participant who drew it (set on arrival, not sent). */
  author?: string
  /** Still being drawn (`live` messages), until the finished stroke replaces it. Not sent. */
  live?: boolean
}

export type DrawMessage =
  | { type: 'stroke'; stroke: DrawStroke }
  | { type: 'live'; stroke: DrawStroke; from: number }
  | { type: 'erase'; ids: string[] }
  | { type: 'clear' }
  | { type: 'policy'; policy: DrawPolicy; fade?: DrawFade }

/** Who may draw on a live, as the person sharing chose: everyone, laser only, or nobody. */
export type DrawPolicy = 'all' | 'laser' | 'off'

export const DRAW_POLICIES: readonly DrawPolicy[] = ['all', 'laser', 'off']

export function isDrawPolicy(v: unknown): v is DrawPolicy {
  return DRAW_POLICIES.includes(v as DrawPolicy)
}

/** How long pen strokes stay on a live, in seconds, as the person sharing chose; 0 = until erased. */
export type DrawFade = 0 | 10 | 30 | 60 | 300

export const DRAW_FADES: readonly DrawFade[] = [0, 10, 30, 60, 300]

export function isDrawFade(v: unknown): v is DrawFade {
  return DRAW_FADES.includes(v as DrawFade)
}

/** Whether `policy` lets the pen (`laser` false) or the laser through. */
export function allows(policy: DrawPolicy, laser: boolean): boolean {
  return policy === 'all' || (policy === 'laser' && laser)
}

/** The strokes `policy` still allows. */
export function underPolicy(strokes: DrawStroke[], policy: DrawPolicy): DrawStroke[] {
  return policy === 'all' ? strokes : strokes.filter((s) => allows(policy, s.isLaser))
}

/**
 * A stroke being drawn that hears nothing more for this long went with its sender (they left,
 * or their app closed mid-stroke): it goes too.
 */
export const LIVE_STALE_MS = 15_000

/** How often the new points of a stroke being drawn go out: about once a frame. */
export const LIVE_EVERY_MS = 16

/** How long laser ink stays on screen. */
export const LASER_MS = 2000

/** The last part of a pen stroke's time, while it fades out (shorter strokes' time is all fade). */
export const FADE_OUT_MS = 1000

/** How long `stroke` stays on screen under `fade` (ms); Infinity for pen ink that stays. */
export function lifetime(stroke: DrawStroke, fade: DrawFade): number {
  if (stroke.isLaser) return LASER_MS
  return fade > 0 ? fade * 1000 : Infinity
}

/** The strokes still on screen at `now` (laser ink and, with a `fade`, pen ink go by themselves). */
export function stillShown(strokes: DrawStroke[], fade: DrawFade, now: number): DrawStroke[] {
  const kept = strokes.filter((s) => {
    const age = now - s.createdAt
    return age < lifetime(s, fade) && !(s.live && age >= LIVE_STALE_MS)
  })
  return kept.length === strokes.length ? strokes : kept
}

/** How visible `stroke` is at `now`: laser ink fades all along, pen ink over its last second. */
export function inkOpacity(stroke: DrawStroke, fade: DrawFade, now: number): number {
  const life = lifetime(stroke, fade)
  if (life === Infinity) return 1
  const left = life - (now - stroke.createdAt)
  const span = stroke.isLaser ? LASER_MS : Math.min(FADE_OUT_MS, life)
  return Math.max(0, Math.min(1, left / span))
}

function isPoint(p: unknown): p is StrokePoint {
  return typeof p === 'object' && p !== null && Number.isFinite((p as StrokePoint).x) && Number.isFinite((p as StrokePoint).y)
}

function isStroke(s: unknown): s is DrawStroke {
  if (typeof s !== 'object' || s === null) return false
  const v = s as DrawStroke
  return (
    typeof v.id === 'string' &&
    Array.isArray(v.points) &&
    v.points.every(isPoint) &&
    typeof v.color === 'string' &&
    typeof v.width === 'number' &&
    typeof v.isLaser === 'boolean' &&
    typeof v.createdAt === 'number'
  )
}

/** A drawing message out of a data-channel packet, with the live it is for; null otherwise. */
export function parseDraw(payload: Uint8Array): { target: string; message: DrawMessage } | null {
  try {
    const draw = JSON.parse(new TextDecoder().decode(payload))?.dissonance_draw
    if (!draw || typeof draw.targetSharerId !== 'string') return null
    const target: string = draw.targetSharerId
    if (draw.type === 'stroke' && isStroke(draw.stroke)) return { target, message: { type: 'stroke', stroke: { ...draw.stroke, live: undefined } } }
    if (draw.type === 'live' && isStroke(draw.stroke) && Number.isInteger(draw.from) && draw.from >= 0) {
      return { target, message: { type: 'live', stroke: { ...draw.stroke, live: undefined }, from: draw.from } }
    }
    if (draw.type === 'erase' && Array.isArray(draw.ids)) {
      return { target, message: { type: 'erase', ids: draw.ids.filter((id: unknown): id is string => typeof id === 'string') } }
    }
    if (draw.type === 'clear') return { target, message: { type: 'clear' } }
    if (draw.type === 'policy' && isDrawPolicy(draw.policy)) {
      return { target, message: { type: 'policy', policy: draw.policy, fade: isDrawFade(draw.fade) ? draw.fade : 0 } }
    }
    return null
  } catch {
    return null
  }
}

/** A coordinate as sent: four decimals are a fraction of a pixel, and a much smaller packet. */
const short = (v: number) => Math.round(v * 10_000) / 10_000

/** The packet for `message` on `target`'s live. */
export function drawPacket(target: string, message: DrawMessage): Uint8Array {
  const body =
    message.type === 'stroke' || message.type === 'live'
      ? {
          ...message,
          stroke: { ...message.stroke, author: undefined, live: undefined, points: message.stroke.points.map((p) => ({ x: short(p.x), y: short(p.y) })) },
        }
      : message
  return new TextEncoder().encode(JSON.stringify({ dissonance_draw: { ...body, targetSharerId: target } }))
}

/**
 * The strokes over `target`'s live after `sender` sent `message`, while the person sharing
 * allows `policy` (a stroke it doesn't allow is dropped). A new stroke is stamped `now`.
 */
export function applyDraw(
  strokes: DrawStroke[],
  message: DrawMessage,
  sender: string,
  target: string,
  policy: DrawPolicy = 'all',
  now: number = Date.now(),
): DrawStroke[] {
  switch (message.type) {
    case 'stroke': {
      if (!allows(policy, message.stroke.isLaser)) return strokes
      // It replaces what came of it while it was being drawn.
      const rest = strokes.filter((s) => !(s.live && s.author === sender && s.id === message.stroke.id))
      return [...rest, { ...message.stroke, author: sender, createdAt: now, live: undefined }]
    }
    case 'live': {
      if (!allows(policy, message.stroke.isLaser)) return strokes
      const at = strokes.findIndex((s) => s.author === sender && s.id === message.stroke.id)
      if (at < 0) return [...strokes, { ...message.stroke, author: sender, createdAt: now, live: true }]
      const was = strokes[at]
      // Finished already: a late piece changes nothing.
      if (!was.live) return strokes
      const grown = { ...was, points: [...was.points.slice(0, message.from), ...message.stroke.points], createdAt: now }
      return strokes.map((s, i) => (i === at ? grown : s))
    }
    case 'erase': {
      const ids = new Set(message.ids)
      return strokes.filter((s) => !(s.author === sender && ids.has(s.id)))
    }
    case 'clear':
      return sender === target ? [] : strokes.filter((s) => s.author !== sender)
    case 'policy':
      return sender === target ? underPolicy(strokes, message.policy) : strokes
  }
}

/** Someone left the call: their strokes go with them. */
export function withoutAuthor(strokes: DrawStroke[], author: string): DrawStroke[] {
  return strokes.filter((s) => s.author !== author)
}

/** My pen strokes (laser ink goes away by itself), oldest first. */
export function myInk(strokes: DrawStroke[], me: string): DrawStroke[] {
  return strokes.filter((s) => s.author === me && !s.isLaser)
}

/**
 * Ids of `me`'s pen strokes that pass within `radius` pixels of `at` (all in pixels over the
 * picture, through `toPx`).
 */
export function inkUnder(
  strokes: DrawStroke[],
  me: string,
  at: { x: number; y: number },
  radius: number,
  toPx: (p: StrokePoint) => { x: number; y: number },
): string[] {
  return myInk(strokes, me)
    .filter((s) =>
      s.points.some((p, i) => {
        const a = toPx(p)
        const b = toPx(s.points[i + 1] ?? p)
        return distanceToSegment(at, a, b) <= radius
      }),
    )
    .map((s) => s.id)
}

function distanceToSegment(p: { x: number; y: number }, a: { x: number; y: number }, b: { x: number; y: number }) {
  const dx = b.x - a.x
  const dy = b.y - a.y
  const len = dx * dx + dy * dy
  const t = len === 0 ? 0 : Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / len))
  return Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy))
}
