/**
 * Keeps a voice call alive when the phone is locked, the app is in the background or the
 * network drops for a while.
 *
 * The LiveKit defaults suit a browser tab: the room hangs up on `pagehide`/`freeze` and gives
 * up reconnecting after ~45 s. In the Android app the call is held by a foreground service,
 * so the page going to the background must not end it, and a long tunnel or lift should be
 * waited out.
 */
import { DisconnectReason, type ReconnectContext, type ReconnectPolicy } from 'livekit-client'

/** True inside the Capacitor Android app (not in the browser, nor in the desktop app). */
export function isAndroidApp(win: { Capacitor?: unknown } = window): boolean {
  const cap = win.Capacitor as { isNativePlatform?: () => boolean; getPlatform?: () => string } | undefined
  return cap?.isNativePlatform?.() === true && cap.getPlatform?.() === 'android'
}

/** How long LiveKit keeps trying to resume the same session before giving up. */
export const APP_RECONNECT_WINDOW_MS = 10 * 60_000
export const WEB_RECONNECT_WINDOW_MS = 2 * 60_000

// Same shape as LiveKit's default (quick first retries, then every ~7 s) but it keeps going
// until the window is over instead of stopping after ten attempts.
const RETRY_DELAYS_MS = [0, 300, 1200, 2700, 4800, 7000]

export function createReconnectPolicy(windowMs: number): ReconnectPolicy {
  return {
    nextRetryDelayInMs({ retryCount, elapsedMs }: ReconnectContext): number | null {
      if (elapsedMs >= windowMs) return null
      // A brief blip recovers fast, and clients that dropped together do not retry together.
      if (retryCount === 0) return Math.random() * 500
      const base = RETRY_DELAYS_MS[Math.min(retryCount, RETRY_DELAYS_MS.length - 1)]
      return Math.round(base * (0.5 + Math.random()))
    },
  }
}

// Reasons that mean "you are not meant to be in this room any more": coming back would only
// kick another device of the same account (a tug of war) or re-enter a room that was closed.
const FINAL_REASONS = new Set<DisconnectReason | undefined>([
  DisconnectReason.CLIENT_INITIATED,
  DisconnectReason.DUPLICATE_IDENTITY,
  DisconnectReason.PARTICIPANT_REMOVED,
  DisconnectReason.ROOM_DELETED,
  DisconnectReason.ROOM_CLOSED,
  DisconnectReason.JOIN_FAILURE,
])

/** Whether a call that LiveKit ended should be re-joined on its own (the user did not leave). */
export function shouldAutoRejoin(reason?: DisconnectReason): boolean {
  return !FINAL_REASONS.has(reason)
}

/** Automatic re-joins in a row before the call is given up for good. */
export const MAX_AUTO_REJOINS = 4
/** The count starts over when the last automatic re-join was this long ago. */
export const REJOIN_RESET_MS = 2 * 60_000

/** Wait before the n-th (1-based) automatic re-join. */
export function rejoinDelayMs(attempt: number): number {
  return Math.min(1000 * Math.max(attempt, 1), 5000)
}

/**
 * LiveKit also hangs up on the page's `freeze` event, whatever `disconnectOnPageLeave` says.
 * In the Android app the page can be frozen while the call is held by the foreground service,
 * so this swallows the event before LiveKit sees it. Returns the function that undoes it.
 */
export function keepCallOnPageFreeze(win: Window = window): () => void {
  if (!isAndroidApp(win)) return () => {}
  const swallow = (event: Event) => event.stopImmediatePropagation()
  win.addEventListener('freeze', swallow, true)
  return () => win.removeEventListener('freeze', swallow, true)
}
