/**
 * "Seu Dissonance num arquivo" (Settings › Aparência): the way someone set the app up, in one
 * `.json` they keep or take to another computer, browser or account. Made and read in the
 * browser only; the server never sees it. The desktop app reads and writes the same format
 * (`desktop-native/crates/dissonance-core/src/profile.rs`, where each section is described),
 * so a file made in one opens in the other: each app takes what it has and leaves the rest.
 *
 * Never in it: devices, the server, the session, drafts, keys.
 */

import { useAudioSettingsStore, type NoiseSuppressionMode } from '@/stores/audioSettingsStore'
import { useThemeStore, isCustomTheme, customThemeId } from '@/stores/themeStore'
import { useLiveStore } from '@/stores/liveStore'
import { useVoiceVolumeStore } from '@/stores/voiceVolumeStore'
import { THEME_LIST } from '@/theme/themeList'
import { sanitizeLiveSettings } from '@/lib/liveSettings'
import { chooseLanguage } from '@/i18n'
import { matchLanguage, storedChoice } from '@/i18n/languages'
import { useSoundSettingsStore } from '@/stores/soundSettingsStore'
import { isSoundEvent } from '@/lib/sounds/events'
import { isLegacyGroup, LEGACY_CUSTOM_EVENTS, LEGACY_GROUP_EVENTS } from '@/lib/sounds/legacy'
import type { EventSetting, SoundSettings } from '@/lib/sounds/types'
import type { CustomTheme } from '@/lib/themesApi'

export const PROFILE_FORMAT = 'dissonance-profile'
export const PROFILE_VERSION = 1
/** The largest file read (32 sounds of 1 MB, as base64, and some room). */
export const PROFILE_MAX_BYTES = 48 * 1024 * 1024

const MEDIA_VOLUME_KEY = 'dissonance.mediaVolume'

export interface ProfileTheme {
  id: string
  name: string
  description?: string | null
  base: 'dark' | 'light'
  colors: Record<string, string>
  radius: number
  font?: string | null
  style?: string | null
  source?: unknown
  overrides?: string[]
  /** The community author's name, for a theme I use but didn't make. */
  author?: string | null
}

export interface ProfileSound {
  name: string
  /** The file, base64. */
  data: string
}

export interface ProfileFile {
  format: string
  version: number
  exportedAt?: string
  app?: 'web' | 'desktop' | string
  appearance?: { theme?: string; fontScale?: number; accent?: string | null; density?: string; language?: string }
  themes?: ProfileTheme[]
  /**
   * `settings`: as the account keeps them (`soundSettingsStore`), with `custom:<key>` naming a
   * file of `custom`. Files from before (no `settings`) have a volume per old group
   * (`cueVolumes`) and `custom` keyed by group.
   */
  sounds?: {
    uiSounds?: boolean
    settings?: SoundSettings
    cueVolumes?: Record<string, number>
    custom?: Record<string, ProfileSound>
  }
  voice?: {
    noiseMode?: 'ai' | 'standard' | 'off'
    echoCancellation?: boolean
    autoGainControl?: boolean
    autoSensitivity?: boolean
    sensitivityDb?: number
    soundboardVolume?: number
    mediaVolume?: number
    showVoiceWave?: boolean
    cameraBlur?: boolean
    /** Each person's voice by user id: 1 = as is. */
    userVolumes?: Record<string, number>
    liveVolumes?: Record<string, number>
  }
  live?: Record<string, unknown>
  /** What only the desktop app has: kept in the file, not used here. */
  desktop?: Record<string, unknown>
}

/** What a file holds, as the import dialog lists it (the desktop's shortcuts aren't for here). */
export type ProfileSection = 'appearance' | 'themes' | 'sounds' | 'voice' | 'live'

export type ProfileProblem = 'tooBig' | 'notAProfile'

function toBase64(data: ArrayBuffer): string {
  const bytes = new Uint8Array(data)
  let text = ''
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return btoa(text)
}

function fromBase64(text: string): ArrayBuffer | null {
  try {
    const raw = atob(text.trim())
    const bytes = new Uint8Array(raw.length)
    for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i)
    return bytes.buffer
  } catch {
    return null
  }
}

const noiseToFile = (m: NoiseSuppressionMode) => (m === 'browser' ? 'standard' : m)
const noiseFromFile = (m: string | undefined): NoiseSuppressionMode | null =>
  m === 'standard' ? 'browser' : m === 'ai' || m === 'off' ? m : null

const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v)
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v))

function fractions(all: Record<string, number>): Record<string, number> {
  return Object.fromEntries(Object.entries(all).map(([id, v]) => [id, v / 100]))
}

function percents(all: Record<string, number> | undefined): Record<string, number> {
  return Object.fromEntries(Object.entries(all ?? {}).filter(([, v]) => finite(v)).map(([id, v]) => [id, v * 100]))
}

function themeOf(t: CustomTheme): ProfileTheme {
  return {
    id: t.id,
    name: t.name,
    description: t.description ?? null,
    base: t.base,
    colors: t.colors as Record<string, string>,
    radius: t.radius,
    font: t.font ?? null,
    style: t.style ?? null,
    source: t.source ?? null,
    overrides: t.overrides ?? [],
    author: t.mine ? null : (t.author?.name ?? null),
  }
}

/** This browser's settings, custom themes and sounds, as a file. */
export async function buildProfile(now: Date = new Date()): Promise<ProfileFile> {
  const audio = useAudioSettingsStore.getState()
  const theme = useThemeStore.getState()
  const live = useLiveStore.getState()
  const volumes = useVoiceVolumeStore.getState()
  const { settings: soundSettings, sounds: ownSounds } = useSoundSettingsStore.getState()
  const custom: Record<string, ProfileSound> = {}
  for (const sound of ownSounds) {
    try {
      const reply = await fetch(sound.url, { credentials: 'include' })
      if (reply.ok) custom[sound.id] = { name: sound.name, data: toBase64(await reply.arrayBuffer()) }
    } catch {
      // Unreachable now: the file leaves it out (its events fall back to the pack's).
    }
  }
  let mediaVolume = 1
  try {
    const v = Number(localStorage.getItem(MEDIA_VOLUME_KEY))
    if (localStorage.getItem(MEDIA_VOLUME_KEY) !== null && v >= 0 && v <= 1) mediaVolume = v
  } catch {
    // No storage: the default.
  }
  return {
    format: PROFILE_FORMAT,
    version: PROFILE_VERSION,
    exportedAt: now.toISOString(),
    app: 'web',
    appearance: { theme: theme.theme, fontScale: theme.fontScale, language: storedChoice() },
    themes: Object.values(theme.customThemes).map(themeOf),
    sounds: { uiSounds: audio.uiSounds, settings: soundSettings, custom },
    voice: {
      noiseMode: noiseToFile(audio.noiseSuppressionMode),
      echoCancellation: audio.echoCancellation,
      autoGainControl: audio.autoGainControl,
      autoSensitivity: audio.autoSensitivity,
      sensitivityDb: audio.sensitivityDb,
      soundboardVolume: audio.soundboardVolume,
      mediaVolume,
      showVoiceWave: audio.showVoiceWave,
      cameraBlur: audio.cameraBlur,
      userVolumes: fractions(volumes.volumes),
      liveVolumes: fractions(volumes.liveVolumes),
    },
    live: { fps: live.fps, hint: live.hint, drawPolicy: live.drawPolicy, drawFade: live.drawFade, drawOverlay: live.drawOverlay },
  }
}

/** Reads a file. Newer versions are read too: what this app doesn't know is left out. */
export function parseProfile(text: string): ProfileFile | ProfileProblem {
  if (text.length > PROFILE_MAX_BYTES) return 'tooBig'
  try {
    const p = JSON.parse(text) as ProfileFile
    if (!p || typeof p !== 'object' || p.format !== PROFILE_FORMAT || !finite(p.version) || p.version < 1) return 'notAProfile'
    return p
  } catch {
    return 'notAProfile'
  }
}

export function profileSections(p: ProfileFile): ProfileSection[] {
  const out: ProfileSection[] = []
  if (p.appearance) out.push('appearance')
  if (p.themes?.length) out.push('themes')
  if (p.sounds) out.push('sounds')
  if (p.voice) out.push('voice')
  if (p.live) out.push('live')
  return out
}

/** Puts a file's settings, themes and sounds in place. Returns the sounds that couldn't be used. */
export async function applyProfile(p: ProfileFile): Promise<{ failedSounds: number }> {
  // Themes first: the appearance may pick one of them. One of mine on this account stays as it is.
  const themes = useThemeStore.getState()
  for (const t of p.themes ?? []) {
    if (!t?.id || !t.name || themes.customThemes[t.id]?.mine) continue
    themes.putCustom({
      id: t.id,
      name: t.name,
      description: t.description ?? null,
      base: t.base === 'light' ? 'light' : 'dark',
      colors: t.colors ?? {},
      radius: finite(t.radius) ? t.radius : 8,
      font: t.font ?? undefined,
      style: t.style ?? undefined,
      source: (t.source as CustomTheme['source']) ?? null,
      overrides: Array.isArray(t.overrides) ? t.overrides : [],
      published: false,
      uses: 0,
      mine: false,
      author: t.author ? { id: '', name: t.author } : null,
    })
  }

  const a = p.appearance
  if (a) {
    const store = useThemeStore.getState()
    const theme = a.theme
    const known = theme
      ? isCustomTheme(theme)
        ? Boolean(store.customThemes[customThemeId(theme)])
        : THEME_LIST.some((t) => t.id === theme)
      : false
    if (theme && known) store.setTheme(theme)
    if (finite(a.fontScale)) store.setFontScale(a.fontScale)
    if (a.language === 'system') chooseLanguage('system')
    else if (a.language && matchLanguage(a.language)) chooseLanguage(matchLanguage(a.language)!)
  }

  const audio = useAudioSettingsStore.getState()
  let failedSounds = 0
  if (p.sounds) {
    const s = p.sounds
    if (typeof s.uiSounds === 'boolean') audio.update({ uiSounds: s.uiSounds })
    const fromBefore = !s.settings || typeof s.settings !== 'object'
    const settings: SoundSettings = fromBefore ? {} : soundSettingsOf(s.settings as SoundSettings)
    const events = { ...settings.events } as Record<string, EventSetting>
    // A file from before: a volume per old group.
    if (fromBefore) {
      for (const [group, v] of Object.entries(s.cueVolumes ?? {})) {
        if (!isLegacyGroup(group) || !finite(v) || v >= 1) continue
        for (const event of LEGACY_GROUP_EVENTS[group]) events[event] = { volume: clamp(v, 0, 1) }
      }
    }
    // The file's own sounds go to the account again; the events that used them follow.
    const newIds: Record<string, string> = {}
    for (const [key, sound] of Object.entries(s.custom ?? {})) {
      const data = sound && typeof sound.data === 'string' ? fromBase64(sound.data) : null
      const name = (sound?.name || key).replace(/\.[a-z0-9]+$/i, '').slice(0, 32).trim() || 'sound'
      const added = data ? (await useSoundSettingsStore.getState().upload(new Blob([data]), name)).sound : undefined
      if (!added) {
        failedSounds += 1
        continue
      }
      newIds[key] = added.id
      if (fromBefore && isLegacyGroup(key)) {
        for (const event of LEGACY_CUSTOM_EVENTS[key]) events[event] = { ...events[event], sound: `custom:${added.id}` }
      }
    }
    if (!fromBefore) {
      for (const [event, value] of Object.entries(events)) {
        if (!value?.sound?.startsWith('custom:')) continue
        const id = newIds[value.sound.slice(7)]
        const { sound: _old, ...rest } = value
        events[event] = id ? { ...rest, sound: `custom:${id}` } : rest
      }
    }
    useSoundSettingsStore.getState().setSettings({ ...settings, events })
  }

  const v = p.voice
  if (v) {
    const patch: Parameters<typeof audio.update>[0] = {}
    const noise = noiseFromFile(v.noiseMode)
    if (noise) patch.noiseSuppressionMode = noise
    if (typeof v.echoCancellation === 'boolean') patch.echoCancellation = v.echoCancellation
    if (typeof v.autoGainControl === 'boolean') patch.autoGainControl = v.autoGainControl
    if (typeof v.autoSensitivity === 'boolean') patch.autoSensitivity = v.autoSensitivity
    if (finite(v.sensitivityDb)) patch.sensitivityDb = clamp(v.sensitivityDb, -100, 0)
    if (finite(v.soundboardVolume)) patch.soundboardVolume = clamp(v.soundboardVolume, 0, 1)
    if (typeof v.showVoiceWave === 'boolean') patch.showVoiceWave = v.showVoiceWave
    if (typeof v.cameraBlur === 'boolean') patch.cameraBlur = v.cameraBlur
    useAudioSettingsStore.getState().update(patch)
    useVoiceVolumeStore.getState().replaceVolumes(percents(v.userVolumes), percents(v.liveVolumes))
    if (finite(v.mediaVolume)) {
      try {
        localStorage.setItem(MEDIA_VOLUME_KEY, String(clamp(v.mediaVolume, 0, 1)))
      } catch {
        // No storage: the player keeps its volume.
      }
    }
  }

  if (p.live && typeof p.live === 'object') {
    const live = useLiveStore.getState()
    const now = { fps: live.fps, hint: live.hint, drawPolicy: live.drawPolicy, drawFade: live.drawFade, drawOverlay: live.drawOverlay }
    live.updateSettings(sanitizeLiveSettings({ ...now, ...p.live }))
  }

  return { failedSounds }
}

/** Gives the browser the file to save. */
export function downloadProfile(file: ProfileFile, now: Date = new Date()) {
  const blob = new Blob([JSON.stringify(file, null, 2)], { type: 'application/json' })
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = `dissonance-${now.toISOString().slice(0, 10)}.json`
  document.body.appendChild(a)
  a.click()
  a.remove()
  setTimeout(() => URL.revokeObjectURL(url), 1000)
}

/** Sound settings from a file: only the events the app knows, with values of the right kind. */
function soundSettingsOf(raw: SoundSettings): SoundSettings {
  const out: SoundSettings = {}
  if (typeof raw.pack === 'string') out.pack = raw.pack
  if (finite(raw.volume)) out.volume = clamp(raw.volume, 0, 1)
  const events: Record<string, EventSetting> = {}
  for (const [event, value] of Object.entries(raw.events ?? {})) {
    if (!isSoundEvent(event) || !value || typeof value !== 'object') continue
    const clean: EventSetting = {}
    if (typeof value.sound === 'string' && /^(builtin|custom):[A-Za-z0-9_-]{1,64}$/.test(value.sound)) clean.sound = value.sound
    if (finite(value.volume)) clean.volume = clamp(value.volume, 0, 1)
    if (typeof value.enabled === 'boolean') clean.enabled = value.enabled
    events[event] = clean
  }
  out.events = events
  return out
}
