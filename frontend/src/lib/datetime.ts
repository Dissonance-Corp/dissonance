/**
 * The backend stores and sends timestamps in UTC, but Ecto's default
 * `timestamps()` serialises them WITHOUT a zone designator
 * (e.g. "2026-10-29T20:06:48"). `new Date()` reads such a string as LOCAL time,
 * which shows the wrong hour (3h ahead in Brazil).
 *
 * parseServerDate treats a string with no zone designator as UTC, so the
 * browser then renders it in the user's own time zone.
 */
import i18n from '@/i18n'

const HAS_ZONE = /(Z|[+-]\d{2}:?\d{2})$/i

export function parseServerDate(iso: string): Date {
  return new Date(HAS_ZONE.test(iso) ? iso : `${iso}Z`)
}

// [below this many seconds, unit in seconds, translation key]; months and
// years are counted (plural forms), the short units are not.
const UNITS: [limitSeconds: number, seconds: number, key: string][] = [
  [60 * 60, 60, 'time.minutes'],
  [24 * 60 * 60, 60 * 60, 'time.hours'],
  [30 * 24 * 60 * 60, 24 * 60 * 60, 'time.days'],
  [365 * 24 * 60 * 60, 30 * 24 * 60 * 60, 'time.months'],
  [Infinity, 365 * 24 * 60 * 60, 'time.years'],
]

/** Compact elapsed time in the UI's language: "agora", "5min", "1h", "3d", "1 mês", "3 anos". */
export function timeAgo(iso: string, now: Date = new Date()): string {
  const seconds = Math.max(0, (now.getTime() - parseServerDate(iso).getTime()) / 1000)
  if (seconds < 60) return i18n.t('time.now')
  const [, unit, key] = UNITS.find(([limit]) => seconds < limit)!
  const n = Math.floor(seconds / unit)
  return i18n.t(key, { n, count: n })
}
