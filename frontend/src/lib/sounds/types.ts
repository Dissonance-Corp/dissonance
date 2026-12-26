/** What the server keeps of a person's app sounds (`GET /api/me/sounds`, `Dissonance.AppSounds`). */

export interface EventSetting {
  /** `builtin:<id>` or `custom:<id of one of their sounds>`; absent = the pack's. */
  sound?: string
  /** 0..1; absent = 1. */
  volume?: number
  /** Absent = the event's default (on, except `OFF_BY_DEFAULT`). */
  enabled?: boolean
}

export interface SoundSettings {
  pack?: string
  /** Every sound, 0..1; absent = 1. */
  volume?: number
  events?: Partial<Record<string, EventSetting>>
}

export interface OwnSound {
  id: string
  name: string
  url: string
  size: number
  contentType: string
  createdAt: string
}

export interface SoundsView {
  settings: SoundSettings
  sounds: OwnSound[]
  limits: { maxSounds: number; maxBytes: number }
}

export const EMPTY_VIEW: SoundsView = { settings: {}, sounds: [], limits: { maxSounds: 32, maxBytes: 1024 * 1024 } }

/** Longest sound of one's own, in seconds (the server can't measure it; we do, before sending). */
export const OWN_SOUND_MAX_SECONDS = 5
