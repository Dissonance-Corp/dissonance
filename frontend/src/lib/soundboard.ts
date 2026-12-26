/**
 * Soundboard playback. A play goes: backend check (permission + stats) → LiveKit
 * data message to the call → every client plays the file itself. Nothing is mixed
 * into anyone's microphone, so each person's soundboard volume and deafen apply.
 */

import type { Room } from 'livekit-client'
import { create } from 'zustand'
import { apiFetch } from '@/hooks/useServers'
import type { Sound } from '@/hooks/useSounds'
import { useAudioSettingsStore } from '@/stores/audioSettingsStore'
import { applyOutputDevice } from '@/lib/audioDevices'
import { useVoiceStore } from '@/stores/voiceStore'

export const SOUNDBOARD_TOPIC = 'dissonance-soundboard'
/** Sounds playing at once; more are dropped so a spam can't stack into noise. */
const MAX_PLAYING = 4
/** My own minimum gap between plays. */
export const SOUNDBOARD_COOLDOWN_MS = 1500

export interface SoundboardEvent {
  soundId: string
  url: string
  volume: number
  name: string
  emoji: string | null
}

// ---------------------------------------------------------------------------
// Who just played what (the bubble next to them in the voice list)
// ---------------------------------------------------------------------------

interface SoundboardActivityState {
  /** By participant identity (user id): whose sound is playing now (purple ring on their photo). */
  activity: Record<string, SoundboardEvent & { key: number }>
  /**
   * Marks `identity` as playing `event` until `el` stops. Without an element (deafened,
   * too many sounds) we can't know the length, so it lasts a short moment.
   */
  show: (identity: string, event: SoundboardEvent, el: HTMLAudioElement | null) => void
  /** Drops every ring at once (deafened: nobody's sound is heard). */
  clear: () => void
}

const timers = new Map<string, ReturnType<typeof setTimeout>>()
/** Sounds are at most 10 s; a stuck element must not keep the ring forever. */
const MAX_ACTIVITY_MS = 11_000
const NO_ELEMENT_MS = 2_000

export const useSoundboardActivity = create<SoundboardActivityState>((set, get) => ({
  activity: {},
  show: (identity, event, el) => {
    const key = Date.now() + Math.random()
    const end = () => {
      if (get().activity[identity]?.key !== key) return // a newer sound took over
      clearTimeout(timers.get(identity))
      timers.delete(identity)
      set((s) => {
        const { [identity]: _gone, ...rest } = s.activity
        return { activity: rest }
      })
    }
    clearTimeout(timers.get(identity))
    set((s) => ({ activity: { ...s.activity, [identity]: { ...event, key } } }))
    timers.set(identity, setTimeout(end, el ? MAX_ACTIVITY_MS : NO_ELEMENT_MS))
    el?.addEventListener('ended', end)
    el?.addEventListener('error', end)
    el?.addEventListener('pause', end)
  },
  clear: () => {
    timers.forEach((timer) => clearTimeout(timer))
    timers.clear()
    set({ activity: {} })
  },
}))

// ---------------------------------------------------------------------------
// Local playback
// ---------------------------------------------------------------------------

const playing = new Set<HTMLAudioElement>()

/** Who wants to hear each sound played here (the clip of a live mixes them in, `replayAudio.ts`). */
const playListeners = new Set<(el: HTMLAudioElement) => void>()

/** Calls `listener` with every sound that starts playing here. Returns the way to stop. */
export function onSoundPlayed(listener: (el: HTMLAudioElement) => void): () => void {
  playListeners.add(listener)
  return () => playListeners.delete(listener)
}

/** What is playing here right now, by sound id: the pads draw their progress from it. */
export const usePlayingSounds = create<{ bySound: Record<string, HTMLAudioElement> }>(() => ({ bySound: {} }))

function setPlaying(soundId: string, el: HTMLAudioElement | null) {
  usePlayingSounds.setState((s) => {
    if (el) return { bySound: { ...s.bySound, [soundId]: el } }
    const { [soundId]: _gone, ...rest } = s.bySound
    return { bySound: rest }
  })
}

/** Plays a sound here, at its own volume times my soundboard volume. Silent while deafened. */
export function playSoundLocally(
  url: string,
  volume: number,
  options: { ignoreDeafen?: boolean; soundId?: string } = {}
) {
  if (!options.ignoreDeafen && useVoiceStore.getState().isDeafened) return null
  if (playing.size >= MAX_PLAYING) return null
  const el = new Audio(url)
  applyOutputDevice(el)
  el.volume = Math.min(1, Math.max(0, volume * useAudioSettingsStore.getState().soundboardVolume))
  const { soundId } = options
  const done = () => {
    playing.delete(el)
    // A newer play of the same sound keeps its own progress.
    if (soundId && usePlayingSounds.getState().bySound[soundId] === el) setPlaying(soundId, null)
  }
  el.addEventListener('ended', done)
  el.addEventListener('error', done)
  el.addEventListener('pause', done)
  playing.add(el)
  if (soundId) setPlaying(soundId, el)
  el.play().catch(done)
  for (const listener of playListeners) listener(el)
  return el
}

export function stopAllSounds() {
  playing.forEach((el) => el.pause())
  playing.clear()
  usePlayingSounds.setState({ bySound: {} })
}

// Deafening also silences what is already playing, and the rings that went with it.
useVoiceStore.subscribe((now, before) => {
  if (now.isDeafened && !before.isDeafened) {
    stopAllSounds()
    useSoundboardActivity.getState().clear()
  }
})

// ---------------------------------------------------------------------------
// Sending and receiving
// ---------------------------------------------------------------------------

/**
 * Plays `sound` to everyone in the call. The backend checks the "speak" permission
 * and counts the play first; on refusal nothing is sent and the error is thrown.
 */
export async function broadcastSound(room: Room, serverId: string, sound: Sound) {
  await apiFetch(`/api/servers/${serverId}/sounds/${sound.id}/play`, { method: 'POST' })
  const event: SoundboardEvent = {
    soundId: sound.id,
    url: sound.url,
    volume: sound.volume,
    name: sound.name,
    emoji: sound.emoji,
  }
  await room.localParticipant.publishData(new TextEncoder().encode(JSON.stringify(event)), {
    reliable: true,
    topic: SOUNDBOARD_TOPIC,
  })
  const el = playSoundLocally(sound.url, sound.volume, { soundId: sound.id })
  useSoundboardActivity.getState().show(room.localParticipant.identity, event, el)
}

/** Handles a soundboard message from someone in the call. */
/** What LiveKit says a participant may publish (`participant.permissions`), as the server set it. */
export interface PublishPermissions {
  canPublish: boolean
  canPublishSources: number[]
}

// livekit.TrackSource.MICROPHONE in LiveKit's protocol.
const MICROPHONE = 2

/**
 * Whether `permissions` let someone publish a microphone. The server takes it away from
 * whoever lacks "speak" or was muted by a moderator (`Dissonance.LiveKit.update_permissions`),
 * and everyone in the call sees it: a sound is only heard from someone who may speak. The
 * app checks before sending, but a sound is a data message anyone in the call can send.
 * Unknown permissions (none from the SDK) don't stop it.
 */
export function maySpeak(permissions: PublishPermissions | undefined): boolean {
  if (!permissions) return true
  if (!permissions.canPublish) return false
  const sources = permissions.canPublishSources ?? []
  // An empty list means everything to LiveKit.
  return sources.length === 0 || sources.includes(MICROPHONE)
}

export function receiveSound(payload: Uint8Array, identity: string | undefined, permissions?: PublishPermissions) {
  if (!maySpeak(permissions)) return
  let event: SoundboardEvent
  try {
    event = JSON.parse(new TextDecoder().decode(payload))
  } catch {
    return
  }
  // Only our own uploads: a crafted message must not make clients fetch other URLs.
  if (typeof event.url !== 'string' || !/^\/uploads\/[A-Za-z0-9._-]+$/.test(event.url)) return
  // Deafened, I hear nothing from the call: no sound, and no ring on their photo either.
  if (useVoiceStore.getState().isDeafened) return
  const volume = typeof event.volume === 'number' ? event.volume : 1
  const soundId = typeof event.soundId === 'string' ? event.soundId : undefined
  const el = playSoundLocally(event.url, volume, { soundId })
  if (identity) useSoundboardActivity.getState().show(identity, { ...event, volume }, el)
}
