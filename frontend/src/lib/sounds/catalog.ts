/**
 * The built-in sounds and the packs (`catalog.json` and `assets/sounds/library`, both made by
 * `design/sounds/library/make_library.py`; credits in that folder). The desktop app bakes in
 * the same files.
 *
 * A pack gives every event a sound and a gain in dB: the gain belongs to the event (a
 * push-to-talk tick stays quieter than a mention), so a sound picked by hand for that event
 * plays at the same gain.
 */

import catalog from './catalog.json'
import type { SoundEvent } from './events'

const FILES = import.meta.glob('../../assets/sounds/library/*.mp3', {
  eager: true,
  query: '?url',
  import: 'default',
}) as Record<string, string>

/** Sound id (`oc-completion-success`) -> its file's URL. */
const URLS: Record<string, string> = Object.fromEntries(
  Object.entries(FILES).map(([path, url]) => [path.slice(path.lastIndexOf('/') + 1, -'.mp3'.length), url])
)

export const PACKS = ['dissonance', 'ocean', 'material', 'minimal', 'classic'] as const
export type PackId = (typeof PACKS)[number]
export const DEFAULT_PACK: PackId = 'dissonance'

/** Where a built-in sound comes from (`settings.sounds.sources.<source>`), in the order the picker shows them. */
export const SOURCES = ['dissonance', 'celesta', 'ocean', 'android', 'akx', 'kenney', 'elementary'] as const
export type SoundSource = (typeof SOURCES)[number]

export interface BuiltinSound {
  id: string
  source: SoundSource
  seconds: number
  /** The source's own name for it ("Wireless charging started"); ours are named in the translations. */
  name?: string
}

type Catalog = {
  sounds: Record<string, { source: string; seconds: number; name?: string }>
  packs: Record<string, Record<string, [string, number]>>
}

const CATALOG = catalog as unknown as Catalog

export const BUILTIN_SOUNDS: BuiltinSound[] = Object.entries(CATALOG.sounds).map(([id, s]) => ({
  id,
  source: s.source as SoundSource,
  seconds: s.seconds,
  name: s.name,
}))

const BY_ID = new Map(BUILTIN_SOUNDS.map((s) => [s.id, s]))

export function isPack(id: unknown): id is PackId {
  return typeof id === 'string' && (PACKS as readonly string[]).includes(id)
}

/** The file of a built-in sound, or undefined for an id the app doesn't have. */
export function builtinUrl(id: string): string | undefined {
  return URLS[id]
}

/** A pack's sound for an event and the event's gain in that pack. */
export function packSound(pack: PackId, event: SoundEvent): { id: string; gainDb: number } {
  const [id, gainDb] = CATALOG.packs[pack][event]
  return { id, gainDb }
}

/**
 * A built-in sound's name: the source's own (an asset name, like a font's), or for the app's
 * own sounds (Celesta, the first cues) `settings.sounds.names.<id>` in the catalog.
 */
export function soundLabel(id: string, t: (key: string) => string): string {
  const sound = BY_ID.get(id)
  return sound?.name ?? t(`settings.sounds.names.${id}`)
}
