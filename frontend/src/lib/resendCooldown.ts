import { useEffect, useState } from 'react'

/** Least time between two "send me the link" requests for the same address. */
export const RESEND_LINK_SECONDS = 60

const KEY = 'dissonance.forgotLink'

type Stored = { email: string; until: number }

function normalize(email: string): string {
  return email.trim().toLowerCase()
}

function read(): Stored | null {
  try {
    const raw = sessionStorage.getItem(KEY)
    if (!raw) return null
    const v = JSON.parse(raw) as Partial<Stored>
    return typeof v.email === 'string' && typeof v.until === 'number' ? { email: v.email, until: v.until } : null
  } catch {
    return null
  }
}

/** Starts the wait for `email`. It survives a page refresh (tab storage), not a new tab. */
export function startResendCooldown(email: string, seconds = RESEND_LINK_SECONDS, now = Date.now()): void {
  try {
    sessionStorage.setItem(KEY, JSON.stringify({ email: normalize(email), until: now + seconds * 1000 }))
  } catch {
    // Storage blocked: the countdown still runs in memory.
  }
}

/** Whole seconds left before `email` may be asked for again; 0 when it may. */
export function resendSecondsLeft(email: string, now = Date.now()): number {
  const stored = read()
  if (!stored || stored.email !== normalize(email)) return 0
  return Math.max(0, Math.ceil((stored.until - now) / 1000))
}

/**
 * Live countdown for `email`. `restart()` begins a new wait (call it right after the
 * request goes out). Typing a different address shows that address's own state, so a
 * typo can be fixed without waiting.
 */
export function useResendCooldown(email: string): { secondsLeft: number; restart: (seconds?: number) => void } {
  // `tick` only forces a re-render each half second; the value is always read fresh, so
  // switching address (or coming back to the page) is right on the very next render.
  const [, setTick] = useState(0)
  const secondsLeft = resendSecondsLeft(email)
  const waiting = secondsLeft > 0

  useEffect(() => {
    if (!waiting) return
    const id = setInterval(() => setTick((n) => n + 1), 500)
    return () => clearInterval(id)
  }, [waiting])

  const restart = (seconds = RESEND_LINK_SECONDS) => {
    startResendCooldown(email, seconds)
    setTick((n) => n + 1)
  }

  return { secondsLeft, restart }
}
