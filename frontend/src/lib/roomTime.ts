import i18n from '@/i18n'

/**
 * How long a voice room has had people in it, written short for the channel list:
 * "agora", "12 min", "1h02", "1d 3h". Never more than a few characters, and it only
 * changes once a minute.
 */
export function formatRoomTime(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds))
  const minutes = Math.floor(total / 60)
  const hours = Math.floor(total / 3600)
  if (minutes < 1) return i18n.t('time.now')
  if (hours < 1) return i18n.t('game.minutes', { m: minutes })
  if (hours < 24) return `${hours}h${String(minutes % 60).padStart(2, '0')}`
  return i18n.t('time.dayHours', { d: Math.floor(hours / 24), h: hours % 24 })
}

/** Time left on a channel's silence, rounded up: "12min", "1h02", "1d 3h". */
export function formatMuteLeft(ms: number): string {
  const minutes = Math.max(1, Math.ceil(ms / 60_000))
  const hours = Math.floor(minutes / 60)
  if (hours < 1) return i18n.t('time.minutes', { n: minutes })
  if (hours < 24) return `${hours}h${String(minutes % 60).padStart(2, '0')}`
  return i18n.t('time.dayHours', { d: Math.floor(hours / 24), h: hours % 24 })
}

/**
 * Since when a room has had people: the earliest join among those in it (Unix
 * seconds), or null when nobody's join time is known.
 */
export function roomOpenSince(joinedAt: (number | null | undefined)[]): number | null {
  const known = joinedAt.filter((t): t is number => typeof t === 'number' && t > 0)
  return known.length ? Math.min(...known) : null
}
