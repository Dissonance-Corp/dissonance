import { describe, it, expect } from 'vitest'
import { WAVE_REST, smoothBars, spectrumToBars } from './voiceWave'

const spectrum = (fill: (bin: number) => number) => Uint8Array.from({ length: 512 }, (_, b) => fill(b))

describe('spectrumToBars', () => {
  it('rests flat in silence', () => {
    expect(spectrumToBars(spectrum(() => 0), 9).every((h) => h === WAVE_REST)).toBe(true)
  })

  it('is mirrored from the middle, low frequencies at the centre', () => {
    // A low voice: loud bass, quiet highs.
    const bars = spectrumToBars(spectrum((b) => (b < 10 ? 255 : 30)), 9)
    expect(bars).toEqual([...bars].reverse())
    expect(bars[4]).toBeGreaterThan(bars[0])
  })

  it('reaches full height on a loud band', () => {
    expect(Math.max(...spectrumToBars(spectrum(() => 255), 10))).toBeCloseTo(1)
  })
})

describe('smoothBars', () => {
  it('rises faster than it falls', () => {
    const up = smoothBars([0], [1])[0]
    const down = 1 - smoothBars([1], [0])[0]
    expect(up).toBeGreaterThan(down)
  })
})
