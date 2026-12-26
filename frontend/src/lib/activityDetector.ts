/**
 * Local activity detection: tells when the person stops (or starts again) using the computer.
 *
 * It only *detects*. It knows nothing about statuses: what the idle flag means for the status
 * other people see is decided by the server (`Dissonance.PresenceStatus`), which also never
 * lets it override a status the user chose by hand.
 */

/** How long without any interaction until the person counts as away. The only place to change it. */
export const IDLE_TIMEOUT_MS = 5 * 60 * 1000

/** Interactions that count as "the person is here". */
const WINDOW_EVENTS = ['mousemove', 'mousedown', 'pointerdown', 'keydown', 'wheel', 'touchstart', 'focus'] as const

export interface ActivityDetector {
  start: () => void
  stop: () => void
  isIdle: () => boolean
}

interface Options {
  /** Called only when the state really changes. */
  onChange: (idle: boolean) => void
  timeoutMs?: number
  now?: () => number
}

export function createActivityDetector({ onChange, timeoutMs = IDLE_TIMEOUT_MS, now = Date.now }: Options): ActivityDetector {
  let idle = false
  let last = now()
  let timer: ReturnType<typeof setTimeout> | null = null
  let running = false

  function setIdle(next: boolean) {
    if (idle === next) return
    idle = next
    onChange(next)
  }

  // One timer that re-checks the clock instead of being restarted on every mouse move.
  function schedule() {
    if (timer) clearTimeout(timer)
    timer = setTimeout(check, Math.max(0, last + timeoutMs - now()))
  }

  function check() {
    timer = null
    if (last + timeoutMs - now() > 0) {
      schedule()
    } else {
      setIdle(true)
    }
  }

  function onActivity() {
    last = now()
    if (idle) {
      setIdle(false)
      schedule()
    }
  }

  function onVisibility() {
    if (document.visibilityState === 'visible') onActivity()
  }

  return {
    start() {
      if (running || typeof window === 'undefined') return
      running = true
      last = now()
      for (const event of WINDOW_EVENTS) window.addEventListener(event, onActivity, { passive: true })
      // `scroll` does not bubble, so it is captured.
      window.addEventListener('scroll', onActivity, { passive: true, capture: true })
      document.addEventListener('visibilitychange', onVisibility)
      schedule()
    },
    stop() {
      if (!running) return
      running = false
      for (const event of WINDOW_EVENTS) window.removeEventListener(event, onActivity)
      window.removeEventListener('scroll', onActivity, { capture: true })
      document.removeEventListener('visibilitychange', onVisibility)
      if (timer) clearTimeout(timer)
      timer = null
      idle = false
    },
    isIdle: () => idle,
  }
}
