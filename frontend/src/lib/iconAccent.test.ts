import { describe, expect, it } from 'vitest'
import { accentFromPixels } from './iconAccent'

function pixels(...colors: Array<[number, number, number, number?]>): number[] {
  return colors.flatMap(([r, g, b, a = 255]) => [r, g, b, a])
}

describe('accentFromPixels', () => {
  it('picks the dominant vivid colour', () => {
    const gold = Array.from({ length: 30 }, () => [230, 170, 30] as [number, number, number])
    const blue = Array.from({ length: 5 }, () => [30, 80, 220] as [number, number, number])
    const accent = accentFromPixels(pixels(...gold, ...blue))
    expect(accent).toMatch(/^#[0-9a-f]{6}$/)
    // warm: red is the strongest channel and blue the weakest
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(accent!.slice(i, i + 2), 16))
    expect(r).toBeGreaterThan(g)
    expect(g).toBeGreaterThan(b)
  })

  it('ignores greys, near-black, near-white and transparent pixels', () => {
    expect(accentFromPixels(pixels([128, 128, 128], [10, 10, 10], [250, 250, 250], [255, 0, 0, 0]))).toBeNull()
    expect(accentFromPixels([])).toBeNull()
  })

  it('keeps the colour readable on a dark card', () => {
    const accent = accentFromPixels(pixels(...Array.from({ length: 10 }, () => [10, 20, 120] as [number, number, number, number?])))!
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(accent.slice(i, i + 2), 16))
    expect(Math.max(r, g, b)).toBeGreaterThan(150)
  })
})
