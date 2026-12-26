/**
 * What plays for an event, from the person's settings: the event's own pick (a built-in
 * sound or one of theirs), else the pack's; at the overall volume × the event's volume × the
 * event's gain in the pack. Null when the event is off.
 */

import { builtinUrl, DEFAULT_PACK, isPack, packSound, type PackId } from './catalog'
import { OFF_BY_DEFAULT, type SoundEvent } from './events'
import type { OwnSound, SoundSettings } from './types'

export interface ResolvedSound {
  url: string
  /** Linear gain, already multiplied out. */
  volume: number
  /** One of the person's own files: brought to the app's loudness when played. */
  own: boolean
}

export function clamp01(v: unknown, fallback = 1): number {
  return typeof v === 'number' && Number.isFinite(v) ? Math.min(Math.max(v, 0), 1) : fallback
}

export function currentPack(settings: SoundSettings): PackId {
  return isPack(settings.pack) ? settings.pack : DEFAULT_PACK
}

export function eventEnabled(settings: SoundSettings, event: SoundEvent): boolean {
  const enabled = settings.events?.[event]?.enabled
  return typeof enabled === 'boolean' ? enabled : !OFF_BY_DEFAULT.has(event)
}

/** The sound reference in force for an event (`builtin:<id>` or `custom:<id>`), the pack's when none is picked. */
export function soundRef(settings: SoundSettings, sounds: OwnSound[], event: SoundEvent): string {
  const picked = settings.events?.[event]?.sound
  if (picked?.startsWith('builtin:') && builtinUrl(picked.slice(8))) return picked
  if (picked?.startsWith('custom:') && sounds.some((s) => s.id === picked.slice(7))) return picked
  return `builtin:${packSound(currentPack(settings), event).id}`
}

/** The file of a sound reference, or undefined. */
export function refUrl(ref: string, sounds: OwnSound[]): string | undefined {
  if (ref.startsWith('builtin:')) return builtinUrl(ref.slice(8))
  if (ref.startsWith('custom:')) return sounds.find((s) => s.id === ref.slice(7))?.url
  return undefined
}

/** What an event plays now; `ignoreOff` for the settings' play key. */
export function resolveSound(
  settings: SoundSettings,
  sounds: OwnSound[],
  event: SoundEvent,
  ignoreOff = false
): ResolvedSound | null {
  if (!ignoreOff && !eventEnabled(settings, event)) return null
  const ref = soundRef(settings, sounds, event)
  const url = refUrl(ref, sounds)
  if (!url) return null
  const { gainDb } = packSound(currentPack(settings), event)
  const volume = clamp01(settings.volume) * clamp01(settings.events?.[event]?.volume) * 10 ** (gainDb / 20)
  return { url, volume, own: ref.startsWith('custom:') }
}
