import { describe, expect, it } from 'vitest'
import { canCrop, clampCrop, cropSquare, dragCrop, startCrop, zoomCrop } from './avatarCrop'

describe('avatarCrop', () => {
  it('starts on the biggest square in the middle', () => {
    expect(cropSquare(800, 400, startCrop(800, 400))).toEqual({ x: 200, y: 0, side: 400 })
    expect(cropSquare(300, 900, startCrop(300, 900))).toEqual({ x: 0, y: 300, side: 300 })
  })

  it('zooms around the same centre, between 1 and 4', () => {
    const start = startCrop(800, 400)
    expect(cropSquare(800, 400, zoomCrop(800, 400, start, 2))).toEqual({ x: 300, y: 100, side: 200 })
    expect(zoomCrop(800, 400, start, 9).zoom).toBe(4)
    expect(zoomCrop(800, 400, start, 0.2).zoom).toBe(1)
  })

  it('follows the pointer: the picture moves as many pixels as it was dragged', () => {
    // 400 px of picture in a 200 px frame: 2 px of picture for each pixel on screen.
    expect(cropSquare(800, 400, dragCrop(800, 400, startCrop(800, 400), 50, 0, 200))).toEqual({ x: 100, y: 0, side: 400 })
    expect(cropSquare(800, 400, dragCrop(800, 400, startCrop(800, 400), -20, 30, 200))).toEqual({ x: 240, y: 0, side: 400 })
  })

  it('never leaves the picture', () => {
    expect(cropSquare(800, 400, dragCrop(800, 400, startCrop(800, 400), 9999, 9999, 200))).toEqual({ x: 0, y: 0, side: 400 })
    expect(cropSquare(800, 400, dragCrop(800, 400, startCrop(800, 400), -9999, 0, 200))).toEqual({ x: 400, y: 0, side: 400 })
    // Zoomed into a corner and out again.
    const corner = clampCrop(800, 400, { zoom: 4, cx: 0, cy: 0 })
    expect(cropSquare(800, 400, corner)).toEqual({ x: 0, y: 0, side: 100 })
    expect(cropSquare(800, 400, zoomCrop(800, 400, corner, 1))).toEqual({ x: 0, y: 0, side: 400 })
  })

  it('leaves animated and vector pictures whole', () => {
    expect(canCrop({ type: 'image/png' })).toBe(true)
    expect(canCrop({ type: 'image/gif' })).toBe(false)
    expect(canCrop({ type: 'image/svg+xml' })).toBe(false)
  })
})
