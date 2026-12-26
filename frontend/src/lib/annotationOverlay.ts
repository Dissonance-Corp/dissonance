/**
 * In the desktop app, what the viewers draw on a screen share is also shown over the
 * screen (or window) being shared, so the person sharing sees it without looking at their
 * own stream. In a browser, or with an older desktop build, none of this exists.
 */

import type { DesktopBridge } from '@/lib/gameActivity'
import { applyDraw, parseDraw, stillShown, underPolicy, withoutAuthor, type DrawFade, type DrawPolicy, type DrawStroke } from '@/lib/drawStrokes'

type OverlayBridge = Required<Pick<DesktopBridge, 'startAnnotationOverlay' | 'stopAnnotationOverlay' | 'sendAnnotation'>>

function overlayBridge(): OverlayBridge | null {
  const bridge = typeof window !== 'undefined' ? window.dissonanceDesktop : undefined
  return bridge &&
    typeof bridge.startAnnotationOverlay === 'function' &&
    typeof bridge.stopAnnotationOverlay === 'function' &&
    typeof bridge.sendAnnotation === 'function'
    ? (bridge as OverlayBridge)
    : null
}

const SIZE_POLL_MS = 1000
let sizeTimer: ReturnType<typeof setInterval> | null = null
/** What is on my live now: the overlay only knows "stroke" and "clear", so an erase is a
 *  clear followed by the strokes that are left. */
let strokes: DrawStroke[] = []
/** Who may draw on my live (my live's menu); what it doesn't allow never reaches the overlay. */
let policy: DrawPolicy = 'all'
/** How long pen strokes stay on my live (seconds; 0 = until erased). */
let fade: DrawFade = 0
const SWEEP_MS = 1000
let sweepTimer: ReturnType<typeof setInterval> | null = null
/** Settings › Voice & video: show the drawings over my screen at all. */
let enabled = true
/** The running share's video, while there is one (to bring the overlay back when re-enabled). */
let running: { track: MediaStreamTrack | undefined } | null = null

function sizeOf(track: MediaStreamTrack | undefined) {
  const { width = 0, height = 0 } = track?.getSettings() ?? {}
  return { width, height, aspect: width && height ? width / height : 0 }
}

/**
 * Shows the overlay for the running share. `track` is the shared video: its exact size tells
 * the desktop app which part of a window is being captured, and it changes when that window
 * is resized, so it is re-read while the share runs.
 */
export function startAnnotationOverlay(track: MediaStreamTrack | undefined) {
  running = { track }
  if (enabled) show(track)
}

function show(track: MediaStreamTrack | undefined) {
  const bridge = overlayBridge()
  if (!bridge) return
  if (sizeTimer) clearInterval(sizeTimer)
  const send = (s: ReturnType<typeof sizeOf>) => bridge.startAnnotationOverlay(s.aspect, s.width, s.height).catch(() => {})
  let sent = sizeOf(track)
  send(sent)
  sizeTimer = setInterval(() => {
    const now = sizeOf(track)
    if (now.width === sent.width && now.height === sent.height) return
    sent = now
    send(now)
  }, SIZE_POLL_MS)
}

export function stopAnnotationOverlay() {
  running = null
  hide()
}

function hide() {
  if (sizeTimer) clearInterval(sizeTimer)
  sizeTimer = null
  stopSweep()
  strokes = []
  overlayBridge()?.stopAnnotationOverlay()
}

/** Turns the overlay off (it goes at once) or back on (over the running share, if any). */
export function setOverlayEnabled(on: boolean) {
  if (on === enabled) return
  enabled = on
  if (!running) return
  if (on) show(running.track)
  else hide()
}

/**
 * Who may draw on my live, or how long strokes stay, changed: what it no longer allows leaves
 * my screen, and so does what has been there longer than the new time.
 */
export function setOverlayPolicy(next: DrawPolicy, nextFade: DrawFade = 0) {
  const timeChanged = nextFade !== fade
  policy = next
  fade = nextFade
  const bridge = overlayBridge()
  const kept = stillShown(underPolicy(strokes, policy), fade, Date.now())
  // A new time is sent along with the pen ink still there, so it fades out on the new one.
  const penLeft = kept.some((s) => !s.isLaser)
  if (bridge && enabled && (kept.length !== strokes.length || (timeChanged && penLeft))) redraw(bridge, kept)
  sweepWhileNeeded()
}

/** With a time set and ink on my screen, strokes past their time leave it every second. */
function sweepWhileNeeded() {
  if (fade === 0 || !strokes.some((s) => !s.isLaser)) return stopSweep()
  if (sweepTimer) return
  sweepTimer = setInterval(() => {
    // Laser ink fades out on the overlay by itself, and so does pen ink sent with its time
    // (`lifeMs`); an older desktop app drops that time, so its pen ink is swept here.
    const pen = strokes.filter((s) => !s.isLaser)
    const kept = stillShown(pen, fade, Date.now())
    const bridge = overlayBridge()
    if (bridge && enabled && kept.length !== pen.length) redraw(bridge, kept)
    sweepWhileNeeded()
  }, SWEEP_MS)
}

function stopSweep() {
  if (sweepTimer) clearInterval(sweepTimer)
  sweepTimer = null
}

/** I cleared my own live: nothing stays on my screen. */
export function clearOverlay() {
  const bridge = overlayBridge()
  if (bridge && enabled && strokes.length) redraw(bridge, [])
}

/** The overlay shows exactly `next` (pen ink only: laser ink has faded by now). */
function redraw(bridge: OverlayBridge, next: DrawStroke[]) {
  strokes = next.filter((s) => !s.isLaser)
  bridge.sendAnnotation({ type: 'clear' })
  for (const s of strokes) bridge.sendAnnotation({ type: 'stroke', stroke: forOverlay(s) })
}

/**
 * A stroke as the overlay takes it: no author, and pen ink on a live with a time carries the
 * time it has left (`lifeMs`), so the overlay fades it out over its last second like the
 * viewers see it.
 */
function forOverlay(s: DrawStroke) {
  const lifeMs = !s.isLaser && fade > 0 ? fade * 1000 - (Date.now() - s.createdAt) : undefined
  return { ...s, author: undefined, ...(lifeMs !== undefined && { lifeMs: Math.max(1, lifeMs) }) }
}

/**
 * Passes a data-channel message from `sender` to the overlay when it is a drawing meant for
 * our own share. Anything else is ignored; the desktop app validates what it receives.
 */
export function forwardDrawToOverlay(payload: Uint8Array, localIdentity: string, sender: string | undefined) {
  const bridge = overlayBridge()
  if (!bridge || !sender || !enabled || !running) return
  const draw = parseDraw(payload)
  // A stroke still being drawn: the overlay shows it once it is finished, as before.
  if (!draw || draw.target !== localIdentity || draw.message.type === 'policy' || draw.message.type === 'live') return
  const next = applyDraw(strokes, draw.message, sender, localIdentity, policy)
  if (draw.message.type === 'stroke') {
    if (next.length === strokes.length) return // not allowed on my live
    strokes = next
    bridge.sendAnnotation({ type: 'stroke', stroke: forOverlay(next[next.length - 1]) })
    sweepWhileNeeded()
  } else if (next.length !== strokes.length) {
    redraw(bridge, next)
  }
}

/** Someone left the call: their strokes leave my screen too. */
export function dropOverlayAuthor(identity: string) {
  const bridge = overlayBridge()
  if (!bridge || !enabled) return
  const next = withoutAuthor(strokes, identity)
  if (next.length !== strokes.length) redraw(bridge, next)
}
