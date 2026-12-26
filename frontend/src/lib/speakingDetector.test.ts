import { describe, it, expect } from 'vitest'
import { createSpeakingGate, rms, SPEAKING_HOLD_MS } from './speakingDetector'

describe('speaking gate', () => {
  it('turns on at the first loud sample', () => {
    const gate = createSpeakingGate()
    expect(gate.update(0.001, 0)).toBe(false)
    expect(gate.update(0.05, 50)).toBe(true)
  })

  it('stays on through a short pause and turns off after the hold time', () => {
    const gate = createSpeakingGate()
    gate.update(0.05, 0)
    expect(gate.update(0, 100)).toBe(true)
    expect(gate.update(0, SPEAKING_HOLD_MS - 1)).toBe(true)
    expect(gate.update(0, SPEAKING_HOLD_MS)).toBe(false)
  })

  it('keeps speaking while the level stays between the off and on thresholds', () => {
    const gate = createSpeakingGate(0.02, 0.01, 100)
    gate.update(0.05, 0)
    expect(gate.update(0.015, 500)).toBe(true)
    expect(gate.update(0.005, 599)).toBe(true)
    expect(gate.update(0.005, 600)).toBe(false)
  })

  it('does not start on a level below the on threshold', () => {
    const gate = createSpeakingGate(0.02, 0.01, 100)
    expect(gate.update(0.015, 0)).toBe(false)
  })

  it('reset clears the state', () => {
    const gate = createSpeakingGate()
    gate.update(0.05, 0)
    gate.reset()
    expect(gate.update(0, 1)).toBe(false)
  })
})

describe('rms', () => {
  it('is 0 for silence and empty buffers', () => {
    expect(rms(new Float32Array(8))).toBe(0)
    expect(rms(new Float32Array(0))).toBe(0)
  })

  it('matches the amplitude of a square wave', () => {
    expect(rms(Float32Array.from([0.5, -0.5, 0.5, -0.5]))).toBeCloseTo(0.5)
  })
})
