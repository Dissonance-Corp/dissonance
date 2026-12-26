/**
 * Periods and changes for the admin BI. Days are local days in America/Sao_Paulo, the same as the
 * server's aggregates (`Dissonance.Analytics.Rollup`), so "last 7 days" means the same thing on
 * both sides whatever the viewer's own time zone.
 */

export const BI_TIME_ZONE = 'America/Sao_Paulo'

export type PresetId = '7d' | '30d' | '90d' | 'month'

export const PRESETS: readonly PresetId[] = ['7d', '30d', '90d', 'month']

/** The longest period the server accepts, in days (`Report.max_days/0`). */
export const MAX_DAYS = 366

/** Today as yyyy-mm-dd in the BI's time zone. */
export function today(now: Date = new Date()): string {
  // en-CA formats as yyyy-mm-dd.
  return new Intl.DateTimeFormat('en-CA', { timeZone: BI_TIME_ZONE, year: 'numeric', month: '2-digit', day: '2-digit' }).format(now)
}

function toUtc(iso: string): Date {
  const [y, m, d] = iso.split('-').map(Number)
  return new Date(Date.UTC(y, m - 1, d))
}

function toIso(date: Date): string {
  return date.toISOString().slice(0, 10)
}

export function addDays(iso: string, days: number): string {
  const d = toUtc(iso)
  d.setUTCDate(d.getUTCDate() + days)
  return toIso(d)
}

/** Days from `from` to `to`, both included. */
export function daysBetween(from: string, to: string): number {
  return Math.round((toUtc(to).getTime() - toUtc(from).getTime()) / 86_400_000) + 1
}

export function isIsoDate(value: string): boolean {
  return /^\d{4}-\d{2}-\d{2}$/.test(value) && toIso(toUtc(value)) === value
}

/** The period a preset stands for, ending today (the month: from its first day). */
export function presetRange(preset: PresetId, now: Date = new Date()): { from: string; to: string } {
  const to = today(now)
  switch (preset) {
    case '7d':
      return { from: addDays(to, -6), to }
    case '30d':
      return { from: addDays(to, -29), to }
    case '90d':
      return { from: addDays(to, -89), to }
    case 'month':
      return { from: `${to.slice(0, 8)}01`, to }
  }
}

/** Which preset (if any) a period is. */
export function presetOf(from: string, to: string, now: Date = new Date()): PresetId | null {
  return PRESETS.find((p) => {
    const r = presetRange(p, now)
    return r.from === from && r.to === to
  }) ?? null
}

/** A typed-in period put in order and kept within what the server accepts. */
export function clampRange(from: string, to: string): { from: string; to: string } {
  const [a, b] = from <= to ? [from, to] : [to, from]
  return { from: daysBetween(a, b) > MAX_DAYS ? addDays(b, -(MAX_DAYS - 1)) : a, to: b }
}

export type Change =
  | { kind: 'up' | 'down'; percent: number }
  | { kind: 'same' }
  /** Nothing before to compare with. */
  | { kind: 'new' }
  | { kind: 'none' }

/** How `value` moved from `previous`, rounded to whole percent. */
export function change(value: number, previous: number): Change {
  if (previous === 0) return value === 0 ? { kind: 'none' } : { kind: 'new' }
  const percent = Math.round(((value - previous) / previous) * 100)
  if (percent === 0) return { kind: 'same' }
  return { kind: percent > 0 ? 'up' : 'down', percent: Math.abs(percent) }
}

/** "2 h 05 min" style for minutes in voice. */
export function formatMinutes(minutes: number, locale: string): string {
  const fmt = new Intl.NumberFormat(locale)
  if (minutes < 60) return `${fmt.format(minutes)} min`
  const h = Math.floor(minutes / 60)
  const m = minutes % 60
  return m === 0 ? `${fmt.format(h)} h` : `${fmt.format(h)} h ${String(m).padStart(2, '0')} min`
}

/** Averages and records of one daily series (the BI's "Médias e recordes"). */
export interface PeriodStats {
  /** Mean per day, days with zero included. */
  average: number
  /** The day with the most (the first one on a tie); null when every day is zero. */
  peak: { date: string; value: number } | null
  /** The weekday (1 = Monday … 7 = Sunday) with the highest mean; null when every day is zero. */
  bestWeekday: { weekday: number; average: number } | null
}

export function periodStats(points: { date: string; value: number }[]): PeriodStats {
  if (points.length === 0) return { average: 0, peak: null, bestWeekday: null }
  const total = points.reduce((sum, p) => sum + p.value, 0)
  const peak = points.reduce<{ date: string; value: number } | null>((best, p) => (p.value > 0 && (!best || p.value > best.value) ? p : best), null)
  const byWeekday = new Map<number, { sum: number; days: number }>()
  for (const p of points) {
    // getUTCDay: 0 = Sunday … 6 = Saturday; the BI counts Monday as 1.
    const weekday = ((toUtc(p.date).getUTCDay() + 6) % 7) + 1
    const w = byWeekday.get(weekday) ?? { sum: 0, days: 0 }
    byWeekday.set(weekday, { sum: w.sum + p.value, days: w.days + 1 })
  }
  let bestWeekday: PeriodStats['bestWeekday'] = null
  for (const [weekday, w] of [...byWeekday].sort((a, b) => a[0] - b[0])) {
    const average = w.sum / w.days
    if (average > 0 && (!bestWeekday || average > bestWeekday.average)) bestWeekday = { weekday, average }
  }
  return { average: total / points.length, peak, bestWeekday }
}
