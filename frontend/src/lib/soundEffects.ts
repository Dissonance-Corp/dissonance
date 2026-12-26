/**
 * soundEffects.ts — plays the app's sounds on the Web Audio API.
 *
 * Every moment that makes a sound is an event (`lib/sounds/events`); what it plays comes from
 * my settings in the account (`soundSettingsStore`, `lib/sounds/resolve`): a pack's sound or
 * one I picked, at its volume. The files are the shared library (`lib/sounds/catalog`), the
 * same the desktop app plays, or my own uploads, brought to the same loudness here.
 *
 * Cues play through the speaker chosen in "Voz & Vídeo", even while deafened (you hear that
 * the deafen took), and not at all with "Sound effects" off on this device.
 */

import { useAudioSettingsStore } from '@/stores/audioSettingsStore'
import { useSoundSettingsStore } from '@/stores/soundSettingsStore'
import { applyOutputDevice } from '@/lib/audioDevices'
import { resolveSound, refUrl, type ResolvedSound } from '@/lib/sounds/resolve'
import type { SoundEvent } from '@/lib/sounds/events'

type SinkContext = AudioContext & { setSinkId?: (id: string) => Promise<void> }

let audioCtx: AudioContext | null = null

function getAudioContext(): AudioContext | null {
  if (typeof window === 'undefined') return null
  if (!audioCtx) {
    const AudioContextClass = window.AudioContext || window.webkitAudioContext
    if (!AudioContextClass) return null
    audioCtx = new AudioContextClass()
    applyOutputDevice(audioCtx as SinkContext)
    // The cues follow the speaker chosen in "Voz & Vídeo".
    useAudioSettingsStore.subscribe((now, before) => {
      if (now.outputDeviceId !== before.outputDeviceId) applyOutputDevice(audioCtx as SinkContext)
    })
  }
  if (audioCtx.state === 'suspended') audioCtx.resume().catch(() => {})
  return audioCtx
}

/** Each file decoded once (with the gain that brings it to the app's loudness), then played from memory. */
const decoded = new Map<string, Promise<{ buffer: AudioBuffer; level: number } | null>>()

function load(ctx: AudioContext, url: string): Promise<{ buffer: AudioBuffer; level: number } | null> {
  let entry = decoded.get(url)
  if (!entry) {
    entry = fetch(url, { credentials: 'include' })
      .then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(new Error(`HTTP ${r.status}`))))
      .then((data) => ctx.decodeAudioData(data))
      .then((buffer) => ({ buffer, level: levelFor(buffer) }))
      .catch((err) => {
        console.warn('[Dissonance:Sound] Could not load', url, err)
        decoded.delete(url)
        return null
      })
    decoded.set(url, entry)
  }
  return entry
}

/** The app's loudness: the loudest 50 ms at −16 dBFS (what `make_library.py` gives the built-in sounds). */
const TARGET_RMS = 10 ** (-16 / 20)
const MAX_PEAK = 10 ** (-1 / 20)

/** How much to raise or lower one of my files to sound as loud as the built-in ones (capped: noise isn't boosted forever). */
export function levelFor(
  buffer: Pick<AudioBuffer, 'numberOfChannels' | 'sampleRate' | 'getChannelData'>
): number {
  const channels = Array.from({ length: buffer.numberOfChannels }, (_, c) => buffer.getChannelData(c))
  const length = channels[0]?.length ?? 0
  if (!length) return 1
  const win = Math.max(1, Math.round(buffer.sampleRate * 0.05))
  const step = Math.max(1, win >> 1)
  let peak = 0
  let loudest = 0
  for (let start = 0; start < length; start += step) {
    const end = Math.min(length, start + win)
    let sum = 0
    for (let i = start; i < end; i++) {
      let mix = 0
      for (const ch of channels) {
        mix += ch[i]
        peak = Math.max(peak, Math.abs(ch[i]))
      }
      mix /= channels.length
      sum += mix * mix
    }
    loudest = Math.max(loudest, Math.sqrt(sum / (end - start)))
    if (end === length) break
  }
  if (!(loudest > 0)) return 1
  return Math.min(TARGET_RMS / loudest, peak > 0 ? MAX_PEAK / peak : 8, 8)
}

/** Plays a resolved sound once; resolves with its source (to stop it) or null. */
function playResolved(sound: ResolvedSound): Promise<AudioBufferSourceNode | null> {
  try {
    const ctx = getAudioContext()
    if (!ctx || sound.volume <= 0) return Promise.resolve(null)
    return load(ctx, sound.url).then((entry) => {
      if (!entry) return null
      const source = ctx.createBufferSource()
      source.buffer = entry.buffer
      const gain = ctx.createGain()
      gain.gain.value = sound.volume * (sound.own ? entry.level : 1)
      source.connect(gain)
      gain.connect(ctx.destination)
      source.start()
      return source
    })
  } catch (err) {
    console.warn('[Dissonance:Sound] Audio playback failed:', err)
    return Promise.resolve(null)
  }
}

function resolveNow(event: SoundEvent, ignoreOff = false): ResolvedSound | null {
  const { settings, sounds } = useSoundSettingsStore.getState()
  return resolveSound(settings, sounds, event, ignoreOff)
}

/** Plays an event's sound, as my settings have it. Nothing with "Sound effects" off here, or the event off. */
export function playSound(event: SoundEvent): void {
  if (!useAudioSettingsStore.getState().uiSounds) return
  const sound = resolveNow(event)
  if (sound) void playResolved(sound)
}

/**
 * Plays an event's sound over and over, `gapMs` of silence between plays, until the returned
 * function is called (a ringing call). A long ringtone plays whole each time. Settings changed
 * meanwhile apply from the next play.
 */
export function loopSound(event: SoundEvent, gapMs: number): () => void {
  let stopped = false
  let current: AudioBufferSourceNode | null = null
  let timer: ReturnType<typeof setTimeout> | undefined

  const later = () => {
    timer = setTimeout(next, gapMs)
  }

  function next() {
    if (stopped) return
    const sound = useAudioSettingsStore.getState().uiSounds ? resolveNow(event) : null
    if (!sound) return later()
    void playResolved(sound).then((source) => {
      if (stopped) {
        source?.stop()
        return
      }
      if (!source) return later()
      current = source
      source.onended = () => {
        current = null
        later()
      }
    })
  }

  next()
  return () => {
    stopped = true
    clearTimeout(timer)
    try {
      current?.stop()
    } catch {
      // Already over.
    }
  }
}

/** The settings' play key: an event as it would play now, even when it or "Sound effects" is off. */
export function previewEvent(event: SoundEvent): void {
  const sound = resolveNow(event, true)
  if (sound) void playResolved(sound)
}

/** Plays a sound reference (`builtin:<id>` / `custom:<id>`) at an event's current volume: the sound picker's play key. */
export function previewRef(ref: string, event: SoundEvent): void {
  const { sounds } = useSoundSettingsStore.getState()
  const url = refUrl(ref, sounds)
  const base = resolveNow(event, true)
  if (url) void playResolved({ url, volume: base?.volume ?? 1, own: ref.startsWith('custom:') })
}

/** Decodes a file the way sounds are played (Settings checks a new sound's length with it). */
export function decodeSoundFile(data: ArrayBuffer): Promise<AudioBuffer> {
  const ctx = getAudioContext()
  if (!ctx) return Promise.reject(new Error('no audio'))
  return ctx.decodeAudioData(data)
}
