import { describe, it, expect } from 'vitest'
import { fromNormalized, toNormalized, videoContentRect } from './videoContentRect'

const box = (left: number, top: number, width: number, height: number) => ({ left, top, width, height })

describe('videoContentRect', () => {
  it('adds bars at the sides when the element is wider than the picture (contain)', () => {
    expect(videoContentRect(box(10, 20, 1000, 400), 1600, 900, 'contain')).toEqual({
      left: 10 + (1000 - (400 * 16) / 9) / 2,
      top: 20,
      width: (400 * 16) / 9,
      height: 400,
    })
  })

  it('adds bars above and below when the element is taller than the picture (contain)', () => {
    const r = videoContentRect(box(0, 0, 800, 800), 1600, 900, 'contain')
    expect(r.width).toBe(800)
    expect(r.height).toBe(450)
    expect(r.left).toBe(0)
    expect(r.top).toBe(175)
  })

  it('overflows the element and crops the picture (cover)', () => {
    const r = videoContentRect(box(0, 0, 800, 800), 1600, 900, 'cover')
    expect(r.height).toBe(800)
    expect(r.width).toBeCloseTo((800 * 16) / 9)
    expect(r.left).toBeCloseTo((800 - (800 * 16) / 9) / 2)
    expect(r.top).toBe(0)
  })

  it('is the whole element when shape matches or the size is unknown', () => {
    const el = box(5, 6, 320, 180)
    expect(videoContentRect(el, 1920, 1080, 'contain')).toEqual(el)
    expect(videoContentRect(el, 0, 0, 'contain')).toBe(el)
    expect(videoContentRect(box(0, 0, 0, 0), 100, 100, 'contain').width).toBe(0)
  })

  it('maps a point on the picture to the same 0..1 place in tiles of any size', () => {
    // The same spot on the picture (a quarter across, three quarters down), in two different tiles.
    const small = videoContentRect(box(100, 50, 640, 700), 1920, 1080, 'contain')
    const wide = videoContentRect(box(0, 0, 1800, 600), 1920, 1080, 'contain')
    const a = fromNormalized(0.25, 0.75, small)
    const b = fromNormalized(0.25, 0.75, wide)
    for (const [point, tile] of [[a, small], [b, wide]] as const) {
      const back = toNormalized(point.x, point.y, tile)
      expect(back.x).toBeCloseTo(0.25, 9)
      expect(back.y).toBeCloseTo(0.75, 9)
    }
  })

  it('keeps a pointer on the bars inside the picture', () => {
    const r = videoContentRect(box(0, 0, 1000, 400), 1600, 900, 'contain')
    expect(toNormalized(0, 0, r)).toEqual({ x: 0, y: 0 })
    expect(toNormalized(5000, 5000, r)).toEqual({ x: 1, y: 1 })
  })
})
