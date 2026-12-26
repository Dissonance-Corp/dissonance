import { describe, it, expect } from 'vitest'
import { WORKLET_SOURCE, createGateState, processGateBlock } from './noiseGate'

const RATE = 48000
const BLOCK = 128
const BLOCK_S = BLOCK / RATE

/** A block of constant amplitude (its RMS is `amp`). */
function block(amp: number) {
  return [new Float32Array(BLOCK).fill(amp)]
}

/** Runs `count` blocks of `amp` from time `start`; returns the last output and the next time. */
function run(s: ReturnType<typeof createGateState>, amp: number, count: number, start = 0) {
  let out = [new Float32Array(BLOCK)]
  let t = start
  for (let i = 0; i < count; i++) {
    out = [new Float32Array(BLOCK)]
    processGateBlock(s, block(amp), out, RATE, t)
    t += BLOCK_S
  }
  return { out: out[0], t }
}

describe('processGateBlock (manual threshold)', () => {
  it('cuts audio below the threshold and lets speech through', () => {
    const s = { ...createGateState(), auto: false, thresholdDb: -40 }

    // ~-60 dB background noise: silenced.
    const quiet = run(s, 0.001, 50)
    expect(s.open).toBe(false)
    expect(Math.max(...quiet.out)).toBe(0)

    // ~-20 dB voice: passes untouched once the gate opened (output is 40 ms behind).
    const loud = run(s, 0.1, 30, quiet.t)
    expect(s.open).toBe(true)
    expect(loud.out[BLOCK - 1]).toBeCloseTo(0.1)
  })

  it("does not open for key clicks, even loud and fast", () => {
    const s = { ...createGateState(), auto: false, thresholdDb: -40 }
    let t = 0
    // 20 keystrokes: ~13 ms click (-14 dB) then ~90 ms of quiet, like fast typing.
    for (let k = 0; k < 20; k++) {
      ;({ t } = run(s, 0.2, 5, t))
      expect(s.open).toBe(false)
      ;({ t } = run(s, 0.001, 34, t))
    }
    expect(s.open).toBe(false)
  })

  it("keeps the start of a word that opened the gate", () => {
    const s = { ...createGateState(), auto: false, thresholdDb: -40 }
    const { t } = run(s, 0.001, 50)
    // The first 40 ms of the word come out right after the gate opens.
    const out = [new Float32Array(BLOCK)]
    let now = t
    for (let i = 0; i < 16; i++) {
      processGateBlock(s, block(0.1), [new Float32Array(BLOCK)], RATE, now)
      now += BLOCK_S
    }
    processGateBlock(s, block(0.1), out, RATE, now)
    expect(s.open).toBe(true)
    expect(Math.max(...out[0])).toBeGreaterThan(0.05)
  })

  it('stays open through a short pause, then closes', () => {
    const s = { ...createGateState(), auto: false, thresholdDb: -40 }
    let { t } = run(s, 0.1, 30)

    ;({ t } = run(s, 0.001, Math.round(0.1 / BLOCK_S), t)) // 100 ms pause
    expect(s.open).toBe(true)

    run(s, 0.001, Math.round(0.5 / BLOCK_S), t) // half a second more
    expect(s.open).toBe(false)
  })

  it('-100 dB keeps it always open', () => {
    const s = { ...createGateState(), auto: false, thresholdDb: -100 }
    run(s, 0.0001, 10)
    expect(s.open).toBe(true)
  })
})

describe('processGateBlock (automatic)', () => {
  it('learns the background noise and only opens for louder sound', () => {
    const s = createGateState()
    // Two seconds of steady ~-50 dB noise.
    let { t } = run(s, 0.003, Math.round(2 / BLOCK_S))
    expect(s.open).toBe(false)

    ;({ t } = run(s, 0.1, 30, t)) // ~-20 dB voice
    expect(s.open).toBe(true)
    ;({ t } = run(s, 0.003, Math.round(1 / BLOCK_S), t))
    expect(s.open).toBe(false)
  })
})

describe('worklet source', () => {
  it('runs as an AudioWorklet module and reports readings', () => {
    interface FakePort {
      onmessage: ((e: { data: unknown }) => void) | null
      postMessage: (m: unknown) => void
    }
    interface FakeProcessor {
      port: FakePort
      process: (inputs: Float32Array[][], outputs: Float32Array[][]) => boolean
    }
    let Registered: (new () => FakeProcessor) | undefined
    const posted: unknown[] = []
    class AudioWorkletProcessor {
      port: FakePort = { onmessage: null, postMessage: (m) => posted.push(m) }
    }
    new Function('AudioWorkletProcessor', 'registerProcessor', 'sampleRate', 'currentTime', WORKLET_SOURCE)(
      AudioWorkletProcessor,
      (_name: string, cls: new () => FakeProcessor) => (Registered = cls),
      RATE,
      1
    )

    const node = new Registered!()
    node.port.onmessage!({ data: { auto: false, thresholdDb: -40 } })
    expect(node.process([block(0.1)], [[new Float32Array(BLOCK)]])).toBe(true)
    expect(posted[0]).toMatchObject({ open: false, threshold: -40 })
  })
})
