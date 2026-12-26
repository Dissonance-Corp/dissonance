/**
 * Noise gate for the microphone ("Sensibilidade de entrada" in Voz & Vídeo):
 * below the threshold nothing is sent, so keyboard, fan and room noise between
 * sentences never reach the call.
 *
 * The gate runs in an AudioWorklet (audio thread), so it keeps working when the
 * tab is in the background — timers there are throttled to once a second.
 * Key clicks are too short to open it (it needs ~40 ms of sound), and the audio is
 * delayed by those 40 ms so the first syllable is not lost.
 *
 * The math lives in `processGateBlock`, a self-contained function that is both
 * unit-tested here and copied into the worklet source.
 */

import type { Track, TrackProcessor, AudioProcessorOptions } from 'livekit-client'
import { useAudioSettingsStore } from '@/stores/audioSettingsStore'

export interface GateState {
  /** Level envelope in dBFS: rises at once, falls smoothly. */
  env: number
  /** Estimated background noise in dBFS (automatic mode). */
  floor: number
  open: boolean
  /** Audio time (s) until which the gate stays open after the last loud block. */
  holdUntil: number
  /** Current gain, ramped toward 0 or 1 sample by sample. */
  gain: number
  auto: boolean
  thresholdDb: number
  /** Seconds of sound above the threshold, roughly continuous; opens the gate at OPEN_AFTER. */
  loudFor: number
  /** Per-channel ring buffers delaying the audio by the time needed to decide to open. */
  delay: Float32Array[]
  delayPos: number
}

export function createGateState(): GateState {
  return {
    env: -100,
    floor: -60,
    open: false,
    holdUntil: 0,
    gain: 0,
    auto: true,
    thresholdDb: -50,
    loudFor: 0,
    delay: [],
    delayPos: 0,
  }
}

/**
 * Gates one block of audio (all channels) in place into `output` and returns the
 * threshold used. Self-contained on purpose: its source is copied into the worklet.
 */
export function processGateBlock(
  s: GateState,
  input: Float32Array[],
  output: Float32Array[],
  sampleRate: number,
  now: number
): number {
  const first = input[0]
  let sum = 0
  if (first) for (let i = 0; i < first.length; i++) sum += first[i] * first[i]
  const db = first && first.length ? 20 * Math.log10(Math.sqrt(sum / first.length) + 1e-10) : -100

  s.env = db > s.env ? db : s.env + (db - s.env) * 0.2
  if (s.auto) {
    // Follows quiet moments quickly and rises very slowly while someone talks.
    s.floor += (s.env - s.floor) * (s.env < s.floor ? 0.1 : 0.0005)
  }
  const threshold = s.auto ? Math.min(-30, Math.max(-70, s.floor + 15)) : s.thresholdDb

  // Opening needs ~40 ms of sound: a voice lasts that long, a key click (10-20 ms) does
  // not. Short dips (consonants) only slow the count down instead of resetting it.
  const blockSeconds = (first ? first.length : 128) / sampleRate
  s.loudFor = db >= threshold ? s.loudFor + blockSeconds : Math.max(0, s.loudFor - 2 * blockSeconds)
  const openAfter = 0.04

  // -100 dB means "never cut".
  if (threshold <= -100 || s.loudFor >= openAfter || (s.open && s.env >= threshold)) {
    s.open = true
    s.holdUntil = now + 0.3
  } else if (now >= s.holdUntil) {
    s.open = false
  }

  // The audio leaves delayed by the same 40 ms, so the start of a word that opened
  // the gate is still sent. ~5 ms to open, ~80 ms to close (no click).
  const delayLength = Math.round(openAfter * sampleRate)
  if (s.delay.length !== output.length || (s.delay[0] && s.delay[0].length !== delayLength)) {
    s.delay = output.map(() => new Float32Array(delayLength))
    s.delayPos = 0
  }
  const target = s.open ? 1 : 0
  const step = s.open ? 1 / (0.005 * sampleRate) : 1 / (0.08 * sampleRate)
  let gain = s.gain
  let pos = s.delayPos
  for (let c = 0; c < output.length; c++) {
    const inp = input[c] ?? first
    const out = output[c]
    const line = s.delay[c]
    gain = s.gain
    pos = s.delayPos
    for (let i = 0; i < out.length; i++) {
      gain = gain < target ? Math.min(target, gain + step) : Math.max(target, gain - step)
      const delayed = line[pos]
      line[pos] = inp ? inp[i] : 0
      pos = pos + 1 === delayLength ? 0 : pos + 1
      out[i] = delayed * gain
    }
  }
  s.gain = gain
  s.delayPos = pos
  return threshold
}

const WORKLET_NAME = 'dissonance-noise-gate'

/** Exported for tests. */
export const WORKLET_SOURCE = `
const createGateState = (${createGateState.toString()});
const processGateBlock = (${processGateBlock.toString()});
class NoiseGate extends AudioWorkletProcessor {
  constructor() {
    super();
    this.s = createGateState();
    this.lastPost = 0;
    this.port.onmessage = (e) => {
      if ('auto' in e.data) this.s.auto = e.data.auto;
      if ('thresholdDb' in e.data) this.s.thresholdDb = e.data.thresholdDb;
    };
  }
  process(inputs, outputs) {
    const threshold = processGateBlock(this.s, inputs[0] || [], outputs[0], sampleRate, currentTime);
    if (currentTime - this.lastPost >= 0.05) {
      this.lastPost = currentTime;
      this.port.postMessage({ level: this.s.env, threshold, open: this.s.open });
    }
    return true;
  }
}
registerProcessor('${WORKLET_NAME}', NoiseGate);
`

const loadedContexts = new WeakMap<BaseAudioContext, Promise<void>>()

function loadWorklet(ctx: AudioContext) {
  let loading = loadedContexts.get(ctx)
  if (!loading) {
    const url = URL.createObjectURL(new Blob([WORKLET_SOURCE], { type: 'application/javascript' }))
    loading = ctx.audioWorklet.addModule(url).finally(() => URL.revokeObjectURL(url))
    loadedContexts.set(ctx, loading)
  }
  return loading
}

export interface GateReading {
  /** Mic level in dBFS. */
  level: number
  /** Threshold in use (automatic or manual) in dBFS. */
  threshold: number
  open: boolean
}

export interface NoiseGate {
  /** The gated audio. */
  track: MediaStreamTrack
  onReading: (cb: (reading: GateReading) => void) => void
  destroy: () => void
}

/**
 * Wires `source` through the AI suppressor (in AI mode) and then the gate, so the gate
 * measures the cleaned voice. The sensitivity is followed live; the suppression
 * mode is read here, and changing it recaptures the mic, which rebuilds this.
 */
export async function createNoiseGate(ctx: AudioContext, source: MediaStreamTrack): Promise<NoiseGate> {
  await loadWorklet(ctx)
  if (ctx.state === 'suspended') ctx.resume().catch(() => {})

  let denoise: (AudioWorkletNode & { destroy: () => void }) | null = null
  if (useAudioSettingsStore.getState().noiseSuppressionMode === 'ai') {
    try {
      const { createDenoiseNode } = await import('@/lib/aiDenoise')
      denoise = await createDenoiseNode(ctx)
    } catch (e) {
      // Old browser or the WebAssembly did not load: the gate alone still runs.
      console.warn('[Dissonance:Voice] AI noise suppression unavailable:', e)
    }
  }

  // Voice goes out in mono. A stereo mic used to reach the AI as two channels; it
  // only cleans the first one and leaves the other silent, so the voice played in
  // the left ear only. Every node below mixes its input down to one channel.
  const input = ctx.createMediaStreamSource(new MediaStream([source]))
  const node = new AudioWorkletNode(ctx, WORKLET_NAME, { outputChannelCount: [1] })
  const output = ctx.createMediaStreamDestination()
  for (const n of [denoise, node, output]) {
    if (!n) continue
    n.channelCount = 1
    n.channelCountMode = 'explicit'
    n.channelInterpretation = 'speakers'
  }
  if (denoise) input.connect(denoise).connect(node)
  else input.connect(node)
  node.connect(output)

  const send = () => {
    const { autoSensitivity, sensitivityDb } = useAudioSettingsStore.getState()
    node.port.postMessage({ auto: autoSensitivity, thresholdDb: sensitivityDb })
  }
  send()
  const unsubscribe = useAudioSettingsStore.subscribe(send)

  let listener: ((r: GateReading) => void) | null = null
  node.port.onmessage = (e: MessageEvent<GateReading>) => listener?.(e.data)

  return {
    track: output.stream.getAudioTracks()[0],
    onReading: (cb) => {
      listener = cb
    },
    destroy: () => {
      unsubscribe()
      node.port.onmessage = null
      input.disconnect()
      denoise?.disconnect()
      denoise?.destroy()
      node.disconnect()
      output.stream.getTracks().forEach((t) => t.stop())
    },
  }
}

/** LiveKit processor that sends the gated microphone instead of the raw one. */
export function createNoiseGateProcessor(): TrackProcessor<Track.Kind.Audio, AudioProcessorOptions> {
  let gate: NoiseGate | null = null
  const processor: TrackProcessor<Track.Kind.Audio, AudioProcessorOptions> = {
    name: WORKLET_NAME,
    async init(opts) {
      gate = await createNoiseGate(opts.audioContext, opts.track)
      processor.processedTrack = gate.track
    },
    async restart(opts) {
      gate?.destroy()
      await processor.init(opts)
    },
    async destroy() {
      gate?.destroy()
      gate = null
      processor.processedTrack = undefined
    },
  }
  return processor
}
