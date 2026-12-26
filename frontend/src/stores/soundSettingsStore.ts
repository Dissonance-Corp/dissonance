import { create } from 'zustand'
import { apiFetch } from '@/hooks/useServers'
import { useAudioSettingsStore } from '@/stores/audioSettingsStore'
import { toast } from '@/stores/toastStore'
import i18n from '@/i18n'
import type { SoundEvent } from '@/lib/sounds/events'
import { EMPTY_VIEW, type EventSetting, type OwnSound, type SoundSettings, type SoundsView } from '@/lib/sounds/types'
import {
  clearLegacyFiles,
  isLegacyGroup,
  LEGACY_CUSTOM_EVENTS,
  LEGACY_GROUP_EVENTS,
  readLegacyFile,
} from '@/lib/sounds/legacy'

/**
 * My app sounds, kept in my account (`/api/me/sounds`, `Dissonance.AppSounds`) and the same on
 * every device: the pack, each event's sound, volume and on/off, and my own sound files. A
 * change shows at once and is saved a moment later; other devices hear of it as
 * `sounds_updated` (useUserNotifications → `apply`). The last copy stays in this browser so
 * the right sounds play from the first second, before the account answers.
 *
 * "Sound effects" on/off (`audioSettingsStore.uiSounds`) stays per device: muting one
 * computer doesn't mute the others.
 */

const CACHE_KEY = 'dissonance-app-sounds'
const SAVE_DELAY_MS = 400

export type UploadProblem = 'sound_limit' | 'sound_too_large' | 'not_audio' | 'invalid_name' | 'upload_failed'

interface SoundSettingsState extends SoundsView {
  /** The account answered at least once this session. */
  loaded: boolean
  load: () => Promise<void>
  /** A view from the server (a reply, or `sounds_updated`). */
  apply: (view: SoundsView) => void
  setSettings: (next: SoundSettings) => void
  setPack: (pack: string) => void
  setVolume: (volume: number) => void
  /** Changes an event; `null` puts it back as the pack has it. */
  setEvent: (event: SoundEvent, patch: EventSetting | null) => void
  upload: (file: Blob, name: string) => Promise<{ sound?: OwnSound; problem?: UploadProblem }>
  rename: (id: string, name: string) => Promise<boolean>
  remove: (id: string) => Promise<boolean>
  reset: () => void
}

function readCache(): SoundsView {
  try {
    const saved = JSON.parse(localStorage.getItem(CACHE_KEY) ?? 'null')
    if (saved && typeof saved === 'object' && saved.settings && Array.isArray(saved.sounds)) {
      return { ...EMPTY_VIEW, ...saved }
    }
  } catch {
    // Nothing kept, or unreadable: the defaults play until the account answers.
  }
  return EMPTY_VIEW
}

function writeCache(view: SoundsView) {
  try {
    localStorage.setItem(CACHE_KEY, JSON.stringify(view))
  } catch {
    // Private mode or full storage: it still applies for this session.
  }
}

function viewOf(state: SoundsView): SoundsView {
  return { settings: state.settings, sounds: state.sounds, limits: state.limits }
}

let saveTimer: ReturnType<typeof setTimeout> | undefined

async function putSettings(settings: SoundSettings): Promise<SoundsView> {
  return apiFetch<SoundsView>('/api/me/sounds/settings', {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ settings }),
  })
}

/** Drops empty parts, so what is saved stays small and tidy (the server does the same). */
function tidy(settings: SoundSettings): SoundSettings {
  const events: Record<string, EventSetting> = {}
  for (const [key, value] of Object.entries(settings.events ?? {})) {
    if (!value) continue
    const clean: EventSetting = {}
    if (typeof value.sound === 'string') clean.sound = value.sound
    if (typeof value.volume === 'number') clean.volume = value.volume
    if (typeof value.enabled === 'boolean') clean.enabled = value.enabled
    if (Object.keys(clean).length) events[key] = clean
  }
  const out: SoundSettings = {}
  if (settings.pack) out.pack = settings.pack
  if (typeof settings.volume === 'number') out.volume = settings.volume
  if (Object.keys(events).length) out.events = events
  return out
}

export const useSoundSettingsStore = create<SoundSettingsState>((set, get) => ({
  ...readCache(),
  loaded: false,

  load: async () => {
    try {
      const view = await apiFetch<SoundsView>('/api/me/sounds')
      get().apply(view)
      await migrateLegacy(view)
    } catch {
      // Offline or signed out: the last copy keeps playing.
    }
  },

  apply: (view) => {
    const next = { settings: view.settings ?? {}, sounds: view.sounds ?? [], limits: view.limits ?? EMPTY_VIEW.limits }
    set({ ...next, loaded: true })
    writeCache(next)
  },

  setSettings: (next) => {
    const settings = tidy(next)
    set({ settings })
    writeCache(viewOf({ ...get(), settings }))
    clearTimeout(saveTimer)
    saveTimer = setTimeout(() => {
      putSettings(get().settings)
        .then((view) => get().apply(view))
        .catch(() => {
          toast.error(i18n.t('settings.sounds.saveFailed'))
          void get().load()
        })
    }, SAVE_DELAY_MS)
  },

  setPack: (pack) => get().setSettings({ ...get().settings, pack }),

  setVolume: (volume) => get().setSettings({ ...get().settings, volume }),

  setEvent: (event, patch) => {
    const events = { ...(get().settings.events ?? {}) }
    if (patch === null) delete events[event]
    else events[event] = { ...events[event], ...patch }
    get().setSettings({ ...get().settings, events })
  },

  upload: async (file, name) => {
    const form = new FormData()
    form.append('file', file, 'sound')
    form.append('name', name)
    try {
      const reply = await apiFetch<SoundsView & { sound: OwnSound }>('/api/me/sounds', { method: 'POST', body: form })
      get().apply(reply)
      return { sound: reply.sound }
    } catch (error) {
      const message = (error as Error).message
      const known: UploadProblem[] = ['sound_limit', 'sound_too_large', 'not_audio', 'invalid_name']
      return { problem: known.includes(message as UploadProblem) ? (message as UploadProblem) : 'upload_failed' }
    }
  },

  rename: async (id, name) => {
    try {
      get().apply(
        await apiFetch<SoundsView>(`/api/me/sounds/${id}`, {
          method: 'PATCH',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ name }),
        })
      )
      return true
    } catch {
      return false
    }
  },

  remove: async (id) => {
    try {
      get().apply(await apiFetch<SoundsView>(`/api/me/sounds/${id}`, { method: 'DELETE' }))
      return true
    } catch {
      return false
    }
  },

  reset: () => get().setSettings({}),
}))

/**
 * Moves this browser's old sound settings (a volume and a file per group) to an account that
 * has none yet. Once: the old ones are cleared after.
 */
async function migrateLegacy(view: SoundsView) {
  const audio = useAudioSettingsStore.getState()
  const volumes = audio.cueVolumes ?? {}
  const files = audio.customCues ?? {}
  if (!Object.keys(volumes).length && !Object.keys(files).length) return
  const accountEmpty = !Object.keys(view.settings).length && !view.sounds.length

  if (accountEmpty) {
    const events: Record<string, EventSetting> = {}
    for (const [group, volume] of Object.entries(volumes)) {
      if (!isLegacyGroup(group) || typeof volume !== 'number' || volume >= 1) continue
      for (const event of LEGACY_GROUP_EVENTS[group]) events[event] = { volume: Math.max(0, volume) }
    }
    for (const [group, fileName] of Object.entries(files)) {
      if (!isLegacyGroup(group) || !fileName) continue
      const data = await readLegacyFile(group)
      if (!data) continue
      const name = fileName.replace(/\.[a-z0-9]+$/i, '').slice(0, 32).trim() || group
      const { sound } = await useSoundSettingsStore.getState().upload(new Blob([data]), name)
      if (!sound) continue
      for (const event of LEGACY_CUSTOM_EVENTS[group]) events[event] = { ...events[event], sound: `custom:${sound.id}` }
    }
    if (Object.keys(events).length) {
      const view = await putSettings({ events }).catch(() => null)
      if (!view) return // try again next time
      useSoundSettingsStore.getState().apply(view)
    }
  }

  audio.update({ cueVolumes: {}, customCues: {} })
  await clearLegacyFiles()
}
