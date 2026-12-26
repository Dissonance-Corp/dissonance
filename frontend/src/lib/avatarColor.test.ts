import { describe, it, expect } from 'vitest'
import { computeDominantColor, toTileColor, rgbToCss, FALLBACK_TILE_COLOR } from './avatarColor'

/** Builds an RGBA buffer from [r, g, b, a, count] runs. */
function pixels(...runs: Array<[number, number, number, number, number]>): number[] {
  const out: number[] = []
  for (const [r, g, b, a, count] of runs) {
    for (let i = 0; i < count; i++) out.push(r, g, b, a)
  }
  return out
}

describe('computeDominantColor', () => {
  it('returns the most common colour', () => {
    const data = pixels([200, 40, 40, 255, 70], [40, 40, 200, 255, 30])
    const c = computeDominantColor(data)!
    expect(c.r).toBeGreaterThan(c.b)
    expect(c.r).toBeGreaterThan(150)
  })

  it('ignores transparent pixels', () => {
    const data = pixels([0, 0, 0, 0, 900], [30, 160, 60, 255, 100])
    const c = computeDominantColor(data)!
    expect(c.g).toBeGreaterThan(c.r)
    expect(c.g).toBeGreaterThan(c.b)
  })

  it('prefers a coloured subject over a larger white background', () => {
    // 60% white background, 40% blue subject: white is down-weighted to 15% effective.
    const data = pixels([255, 255, 255, 255, 60], [30, 70, 210, 255, 40])
    const c = computeDominantColor(data)!
    expect(c.b).toBeGreaterThan(c.r)
  })

  it('still returns white when the image is only white', () => {
    const c = computeDominantColor(pixels([255, 255, 255, 255, 50]))!
    expect(c).toEqual({ r: 255, g: 255, b: 255 })
  })

  it('returns null when everything is transparent or empty', () => {
    expect(computeDominantColor(pixels([10, 10, 10, 0, 20]))).toBeNull()
    expect(computeDominantColor([])).toBeNull()
  })
})

describe('toTileColor', () => {
  it('darkens very bright colours so white text stays readable', () => {
    const c = toTileColor({ r: 255, g: 255, b: 255 })
    expect(Math.max(c.r, c.g, c.b)).toBeLessThanOrEqual(190)
  })

  it('lifts near-black colours so the tile is visible on a black background', () => {
    const c = toTileColor({ r: 0, g: 0, b: 0 })
    expect(Math.max(c.r, c.g, c.b)).toBeGreaterThanOrEqual(46)
  })

  it('keeps the hue of a mid-tone colour', () => {
    const c = toTileColor({ r: 160, g: 90, b: 60 })
    expect(c.r).toBeGreaterThan(c.g)
    expect(c.g).toBeGreaterThan(c.b)
  })
})

describe('rgbToCss', () => {
  it('formats opaque and translucent colours', () => {
    expect(rgbToCss({ r: 1, g: 2, b: 3 })).toBe('rgb(1, 2, 3)')
    expect(rgbToCss({ r: 1, g: 2, b: 3 }, 0.5)).toBe('rgba(1, 2, 3, 0.5)')
  })

  it('has a fallback colour that is not pure black', () => {
    expect(Math.max(FALLBACK_TILE_COLOR.r, FALLBACK_TILE_COLOR.g, FALLBACK_TILE_COLOR.b)).toBeGreaterThan(30)
  })
})
