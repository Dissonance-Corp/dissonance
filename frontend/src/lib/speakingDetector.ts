/**
 * Client-side voice activity detection for the "speaking" ring.
 *
 * LiveKit's own `isSpeaking` is computed by the SFU and pushed in batches
 * (~500 ms, smoothed over several intervals), so the ring lit up late and lingered
 * after people stopped talking. Measuring the audio we already receive is instant.
 */

// RMS levels (0..1). ~-38 dBFS to start, ~-46 dBFS to stop: the gap keeps the
// ring from flickering on a level hovering around a single threshold.
export const SPEAKING_ON_LEVEL = 0.0125
export const SPEAKING_OFF_LEVEL = 0.005
/** Silence needed before the ring turns off, so pauses between words don't blink it. */
export const SPEAKING_HOLD_MS = 250
const POLL_MS = 50

export interface SpeakingGate {
  /** Feeds one level sample; returns whether the participant counts as speaking. */
  update: (level: number, now: number) => boolean
  reset: () => void
}

export function createSpeakingGate(
  onLevel = SPEAKING_ON_LEVEL,
  offLevel = SPEAKING_OFF_LEVEL,
  holdMs = SPEAKING_HOLD_MS
): SpeakingGate {
  let speaking = false
  let lastLoudAt = -Infinity

  return {
    update(level, now) {
      if (level >= onLevel || (speaking && level >= offLevel)) lastLoudAt = now
      if (level >= onLevel) speaking = true
      else if (speaking && now - lastLoudAt >= holdMs) speaking = false
      return speaking
    },
    reset() {
      speaking = false
      lastLoudAt = -Infinity
    },
  }
}

/** Root mean square of a time-domain buffer of samples in -1..1. */
export function rms(samples: Float32Array): number {
  if (samples.length === 0) return 0
  let sum = 0
  for (let i = 0; i < samples.length; i++) sum += samples[i] * samples[i]
  return Math.sqrt(sum / samples.length)
}

export interface SpeakingMonitor {
  /**
   * Current local reading, or `undefined` when it can't be trusted (audio context
   * not running yet, no track): callers then fall back to the server's flag.
   */
  isSpeaking: () => boolean | undefined
  /**
   * Fills `out` with the track's current spectrum (0..255 per bin, ~47 Hz each at
   * 48 kHz) and returns true; false while there is no live, enabled track to read.
   */
  readSpectrum: (out: Uint8Array<ArrayBuffer>) => boolean
  stop: () => void
}

interface MonitorEntry {
  getTrack: () => MediaStreamTrack | undefined
  onChange: () => void
  gate: SpeakingGate
  speaking: boolean
  track?: MediaStreamTrack
  source?: MediaStreamAudioSourceNode
  analyser?: AnalyserNode
  buffer?: Float32Array<ArrayBuffer>
}

let audioContext: AudioContext | null = null
let pollTimer: ReturnType<typeof setInterval> | null = null
const monitors = new Set<MonitorEntry>()

function getAudioContext(): AudioContext | null {
  if (audioContext) return audioContext
  const Ctor = window.AudioContext ?? window.webkitAudioContext
  if (!Ctor) return null
  audioContext = new Ctor() as AudioContext
  return audioContext
}

function disconnect(entry: MonitorEntry) {
  entry.source?.disconnect()
  entry.analyser?.disconnect()
  entry.source = entry.analyser = entry.buffer = entry.track = undefined
}

/** (Re)wires the analyser when the SDK swaps the underlying track (device change, restart). */
function ensureWired(ctx: AudioContext, entry: MonitorEntry) {
  const track = entry.getTrack()
  if (track === entry.track) return
  disconnect(entry)
  if (!track || track.readyState === 'ended') return
  const source = ctx.createMediaStreamSource(new MediaStream([track]))
  const analyser = ctx.createAnalyser()
  analyser.fftSize = 1024
  analyser.smoothingTimeConstant = 0
  source.connect(analyser)
  Object.assign(entry, { track, source, analyser, buffer: new Float32Array(analyser.fftSize) })
}

function poll() {
  const ctx = audioContext
  if (!ctx || ctx.state !== 'running') return
  const now = performance.now()
  monitors.forEach((entry) => {
    ensureWired(ctx, entry)
    let level = 0
    if (entry.analyser && entry.buffer && entry.track?.enabled) {
      entry.analyser.getFloatTimeDomainData(entry.buffer)
      level = rms(entry.buffer)
    }
    const speaking = entry.gate.update(level, now)
    if (speaking !== entry.speaking) {
      entry.speaking = speaking
      entry.onChange()
    }
  })
}

/**
 * Watches an audio track and calls `onChange` whenever the speaking state flips.
 * `getTrack` is read on every poll so a replaced MediaStreamTrack is picked up.
 */
export function startSpeakingMonitor(
  getTrack: () => MediaStreamTrack | undefined,
  onChange: () => void
): SpeakingMonitor {
  const ctx = getAudioContext()
  if (!ctx) return { isSpeaking: () => undefined, readSpectrum: () => false, stop: () => {} }
  // Joining a call is a click, so this normally succeeds; if the browser still
  // blocks it, the server's flag is used until it runs.
  if (ctx.state === 'suspended') ctx.resume().catch(() => {})

  const entry: MonitorEntry = { getTrack, onChange, gate: createSpeakingGate(), speaking: false }
  monitors.add(entry)
  if (!pollTimer) pollTimer = setInterval(poll, POLL_MS)

  return {
    isSpeaking: () => (ctx.state === 'running' && entry.track ? entry.speaking : undefined),
    readSpectrum: (out) => {
      if (ctx.state !== 'running' || !entry.analyser || !entry.track?.enabled) return false
      entry.analyser.getByteFrequencyData(out)
      return true
    },
    stop: () => {
      if (!monitors.delete(entry)) return
      disconnect(entry)
      if (monitors.size === 0 && pollTimer) {
        clearInterval(pollTimer)
        pollTimer = null
      }
    },
  }
}
