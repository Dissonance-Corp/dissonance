import { create } from 'zustand'

/**
 * How loud each person in a call sounds to me (0–100 %), who I silenced, and how loud each
 * person's live (its own sound) plays. Only on this device: nobody else hears a difference.
 * Kept across calls in localStorage.
 *
 * "Silence for me" is applied as volume 0 rather than `muted`, because deafening sets `muted`
 * on every audio element at once and would otherwise undo it.
 */

const STORAGE_KEY = 'dissonance-voice-volumes'
export const DEFAULT_VOLUME = 100

interface Saved {
  volumes: Record<string, number>
  silenced: Record<string, boolean>
  /** The sound of each person's live ("Som da transmissão"), 0–100. */
  liveVolumes: Record<string, number>
}

function load(): Saved {
  try {
    const raw = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '{}')
    return {
      volumes: raw && typeof raw.volumes === 'object' ? raw.volumes : {},
      silenced: raw && typeof raw.silenced === 'object' ? raw.silenced : {},
      liveVolumes: raw && typeof raw.liveVolumes === 'object' ? raw.liveVolumes : {},
    }
  } catch {
    return { volumes: {}, silenced: {}, liveVolumes: {} }
  }
}

function save(state: Saved) {
  try {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({ volumes: state.volumes, silenced: state.silenced, liveVolumes: state.liveVolumes })
    )
  } catch {
    // private window or full storage: works until the page reloads
  }
}

const key = (userId: string) => userId.toLowerCase()

interface VoiceVolumeState extends Saved {
  setVolume: (userId: string, volume: number) => void
  toggleSilenced: (userId: string) => void
  setLiveVolume: (userId: string, volume: number) => void
  /** Everyone's volumes at once (a profile file brought them), 0–100 each. */
  replaceVolumes: (volumes: Record<string, number>, liveVolumes: Record<string, number>) => void
}

export const useVoiceVolumeStore = create<VoiceVolumeState>((set, get) => ({
  ...load(),
  setVolume: (userId, volume) => {
    const v = Math.min(100, Math.max(0, Math.round(volume)))
    set({ volumes: { ...get().volumes, [key(userId)]: v } })
    save(get())
  },
  setLiveVolume: (userId, volume) => {
    const v = Math.min(100, Math.max(0, Math.round(volume)))
    set({ liveVolumes: { ...get().liveVolumes, [key(userId)]: v } })
    save(get())
  },
  replaceVolumes: (volumes, liveVolumes) => {
    const clean = (all: Record<string, number>) =>
      Object.fromEntries(
        Object.entries(all)
          .filter(([, v]) => Number.isFinite(v))
          .map(([id, v]) => [key(id), Math.min(100, Math.max(0, Math.round(v)))]),
      )
    set({ volumes: clean(volumes), liveVolumes: clean(liveVolumes) })
    save(get())
  },
  toggleSilenced: (userId) => {
    const silenced = { ...get().silenced }
    if (silenced[key(userId)]) delete silenced[key(userId)]
    else silenced[key(userId)] = true
    set({ silenced })
    save(get())
  },
}))

/** The volume I set for `userId` (0–100). */
export function volumeOf(userId: string, state: Saved = useVoiceVolumeStore.getState()): number {
  return state.volumes[key(userId)] ?? DEFAULT_VOLUME
}

export function isSilenced(userId: string, state: Saved = useVoiceVolumeStore.getState()): boolean {
  return state.silenced[key(userId)] === true
}

/** What an audio element of `userId` should play at (0–1). */
export function playbackVolume(userId: string): number {
  const state = useVoiceVolumeStore.getState()
  return isSilenced(userId, state) ? 0 : volumeOf(userId, state) / 100
}

/** The volume I set for the sound of `userId`'s live (0–100). */
export function liveVolumeOf(userId: string, state: Saved = useVoiceVolumeStore.getState()): number {
  return state.liveVolumes[key(userId)] ?? DEFAULT_VOLUME
}

/**
 * Whose live is on the stage (the big picture). Watching two or more lives, only its sound
 * plays; not kept, and with no live on the stage the one heard last keeps playing.
 */
let liveFocus: string | null = null

/** The live in focus (a user id); `null` keeps the one heard last. */
export function focusLiveAudio(userId: string | null) {
  if (!userId || key(userId) === liveFocus) return
  liveFocus = key(userId)
  applyVoiceVolumes()
}

/** Whose lives' sound is playing now (one audio element per live). */
function playingLives(): string[] {
  return Array.from(document.querySelectorAll<HTMLAudioElement>('audio[data-track-source="screen_share_audio"]'))
    .map((el) => key(el.dataset.participantId ?? ''))
    .filter(Boolean)
}

/**
 * True when `userId`'s live goes quiet: two or more lives play and another one is in focus.
 * One live, or a focus that isn't playing: every live plays.
 */
export function liveOutOfFocus(userId: string, lives: string[] = playingLives(), focus: string | null = liveFocus): boolean {
  const id = key(userId)
  if (!focus || lives.length < 2 || !lives.includes(focus) || !lives.includes(id)) return false
  return id !== focus
}

/** What the sound of `userId`'s live should play at (0–1). */
export function livePlaybackVolume(userId: string): number {
  return liveOutOfFocus(userId) ? 0 : liveVolumeOf(userId) / 100
}

/**
 * Applies my volumes to what is already playing: microphones, and the sound of lives (which
 * has its own control). New audio gets them when it arrives (useVoice).
 */
export function applyVoiceVolumes() {
  document.querySelectorAll<HTMLAudioElement>('audio[data-participant-id][data-track-source]').forEach((el) => {
    const id = el.dataset.participantId
    if (!id) return
    if (el.dataset.trackSource === 'microphone') el.volume = playbackVolume(id)
    else if (el.dataset.trackSource === 'screen_share_audio') el.volume = livePlaybackVolume(id)
  })
}

useVoiceVolumeStore.subscribe(applyVoiceVolumes)
