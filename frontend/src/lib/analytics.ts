/**
 * Small formatting/maths helpers for the admin BI screen.
 */

import i18n, { dateLocale } from '@/i18n'

export function formatNumber(n: number): string {
  return new Intl.NumberFormat(dateLocale()).format(n)
}

/** `value` with exactly `digits` decimals, in the UI language's format ("1,5" in Portuguese). */
function fixed(value: number, digits: number): string {
  return new Intl.NumberFormat(dateLocale(), { minimumFractionDigits: digits, maximumFractionDigits: digits }).format(value)
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  const units = ['KB', 'MB', 'GB', 'TB']
  let value = bytes / 1024
  let i = 0
  while (value >= 1024 && i < units.length - 1) {
    value /= 1024
    i++
  }
  return `${fixed(value, value >= 100 ? 0 : 1)} ${units[i]}`
}

/** "12 de out." style label for a yyyy-mm-dd date (no timezone shifting). */
export function formatDay(iso: string): string {
  const [y, m, d] = iso.split('-').map(Number)
  if (!y || !m || !d) return iso
  return new Date(Date.UTC(y, m - 1, d)).toLocaleDateString(dateLocale(), {
    day: 'numeric',
    month: 'short',
    timeZone: 'UTC',
  })
}

export function formatPlayHours(totalSeconds: number): string {
  const hours = totalSeconds / 3600
  if (hours >= 1) return i18n.t('game.hours', { h: fixed(hours, hours >= 10 ? 0 : 1) })
  return i18n.t('game.minutes', { m: Math.max(1, Math.round(totalSeconds / 60)) })
}

export const STATUS_COLOR: Record<string, string> = {
  online: '#35C98A',
  away: '#F4B942',
  dnd: '#F04747',
}
