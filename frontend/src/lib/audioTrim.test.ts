import { describe, it, expect } from 'vitest'
import { clampSelection, computePeaks, encodeWav, formatSeconds, initialSelection } from './audioTrim'

describe('initialSelection', () => {
  it('takes the first 10 s of a long file and all of a short one', () => {
    expect(initialSelection(42)).toEqual({ start: 0, end: 10 })
    expect(initialSelection(3.2)).toEqual({ start: 0, end: 3.2 })
  })
})

describe('clampSelection', () => {
  it('never lets a selection grow past 10 s: the other edge stays put', () => {
    expect(clampSelection({ start: 0, end: 25 }, 60, 'end')).toEqual({ start: 0, end: 10 })
    expect(clampSelection({ start: 2, end: 30 }, 60, 'start')).toEqual({ start: 20, end: 30 })
  })

  it('allows anything shorter, down to 0.3 s', () => {
    expect(clampSelection({ start: 4, end: 6.5 }, 60, 'end')).toEqual({ start: 4, end: 6.5 })
    const tiny = clampSelection({ start: 5, end: 5.1 }, 60, 'end')
    expect(tiny.end - tiny.start).toBeCloseTo(0.3)
  })

  it('moves the whole window without leaving the file', () => {
    expect(clampSelection({ start: 55, end: 65 }, 60, 'both')).toEqual({ start: 50, end: 60 })
    expect(clampSelection({ start: -3, end: 7 }, 60, 'both')).toEqual({ start: 0, end: 10 })
  })
})

describe('computePeaks', () => {
  it('gives the loudest sample of each slice', () => {
    const peaks = computePeaks(new Float32Array([0.1, -0.5, 0.2, 0.9, -0.3, 0]), 3)
    ;[0.5, 0.9, 0.3].forEach((v, i) => expect(peaks[i]).toBeCloseTo(v))
  })
})

describe('encodeWav', () => {
  it('writes a 16-bit mono WAV header and clipped samples', () => {
    const wav = encodeWav(new Float32Array([0, 1, -1, 2]), 48000)
    const view = new DataView(wav)
    const text = (o: number) => String.fromCharCode(...[0, 1, 2, 3].map((i) => view.getUint8(o + i)))

    expect(wav.byteLength).toBe(44 + 4 * 2)
    expect([text(0), text(8), text(36)]).toEqual(['RIFF', 'WAVE', 'data'])
    expect(view.getUint16(22, true)).toBe(1) // mono
    expect(view.getUint32(24, true)).toBe(48000)
    expect([44, 46, 48, 50].map((o) => view.getInt16(o, true))).toEqual([0, 32767, -32768, 32767])
  })
})

describe('formatSeconds', () => {
  it('shows minutes and tenths', () => {
    expect(formatSeconds(3.42)).toBe('0:03.4')
    expect(formatSeconds(75)).toBe('1:15.0')
  })
})
