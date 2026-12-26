import i18n from '@/i18n'

/**
 * Slow mode choices for a text channel, in seconds (0 is off). The server allows up to
 * 6 hours (`Channel.slowmode_seconds`) and enforces it (backend `Dissonance.RateLimit`).
 */
export const SLOWMODE_OPTIONS = [0, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 21600] as const

/** "Off", "30 s", "5 min", "2 h". */
export function slowmodeLabel(seconds: number): string {
  if (!seconds) return i18n.t('channel.slowmodeOff')
  if (seconds < 60) return i18n.t('channel.slowmodeSeconds', { n: seconds })
  if (seconds < 3600) return i18n.t('channel.slowmodeMinutes', { n: Math.round(seconds / 60) })
  return i18n.t('channel.slowmodeHours', { n: Math.round(seconds / 3600) })
}
