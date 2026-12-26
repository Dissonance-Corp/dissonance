import { useEffect, useState } from 'react'
import i18n, { dateLocale } from '@/i18n'

/**
 * Timeouts (backend `Servers.timeout_member/4`): for a while the member reads but can't
 * send, react, vote or join the server's calls. It ends on its own.
 */

/** The lengths the server accepts, in seconds: 60 s, 5 min, 10 min, 1 h, 1 day, 1 week. */
export const TIMEOUT_OPTIONS = [60, 300, 600, 3600, 86_400, 604_800] as const

/** "60 s", "5 min", "1 h", "1 day", "1 week" (only these lengths exist). */
export function timeoutLabel(seconds: number): string {
  if (seconds >= 604_800) return i18n.t('moderation.timeout.oneWeek')
  if (seconds >= 86_400) return i18n.t('moderation.timeout.oneDay')
  if (seconds >= 3600) return i18n.t('channel.slowmodeHours', { n: Math.round(seconds / 3600) })
  if (seconds > 60) return i18n.t('channel.slowmodeMinutes', { n: Math.round(seconds / 60) })
  return i18n.t('channel.slowmodeSeconds', { n: seconds })
}

/** The end of a timeout still running, or null (none, or already over). */
export function activeTimeout(until: string | null | undefined, now = Date.now()): Date | null {
  if (!until) return null
  const end = new Date(until)
  return Number.isNaN(end.getTime()) || end.getTime() <= now ? null : end
}

/** "14:32" today, otherwise "12/11 14:32" (in the UI language). */
export function timeoutEndLabel(end: Date, now = new Date()): string {
  const sameDay = end.toDateString() === now.toDateString()
  const time = end.toLocaleTimeString(dateLocale(), { hour: '2-digit', minute: '2-digit' })
  if (sameDay) return time
  return `${end.toLocaleDateString(dateLocale(), { day: '2-digit', month: '2-digit' })} ${time}`
}

/**
 * The end of a running timeout, re-rendering when it is over (so a locked message box
 * opens by itself).
 */
export function useActiveTimeout(until: string | null | undefined): Date | null {
  const [, setTick] = useState(0)
  const end = activeTimeout(until)
  const endMs = end?.getTime() ?? null
  useEffect(() => {
    if (endMs === null) return
    // setTimeout caps at ~24.8 days; a week is far below that.
    const id = window.setTimeout(() => setTick((n) => n + 1), endMs - Date.now() + 250)
    return () => window.clearTimeout(id)
  }, [endMs])
  return end
}
