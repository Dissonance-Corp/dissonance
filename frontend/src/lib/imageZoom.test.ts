import { describe, expect, it } from 'vitest'
import { MAX_ZOOM, fit, visible, zoomAt } from './imageZoom'

const middle = { x: 0.5, y: 0.5 }

describe('imageZoom', () => {
  it('fits a picture to the room, whatever its size', () => {
    // A large one is shrunk, a small one enlarged; the tighter side decides.
    expect(fit({ w: 2400, h: 1600 }, { w: 1200, h: 1000 })).toEqual({ w: 1200, h: 800 })
    expect(fit({ w: 300, h: 200 }, { w: 1200, h: 1000 })).toEqual({ w: 1200, h: 800 })
    expect(fit({ w: 100, h: 400 }, { w: 1200, h: 1000 })).toEqual({ w: 250, h: 1000 })
  })

  it('shows the whole picture when fitted', () => {
    const { view, shown } = visible({ w: 400, h: 300 }, { w: 1000, h: 800 }, 1, middle)
    expect(view).toEqual({ x: 0, y: 0, w: 1, h: 1 })
    expect(shown).toEqual({ w: 400, h: 300 })
  })

  it('grows up to the room it has, then crops', () => {
    const { view, shown } = visible({ w: 400, h: 300 }, { w: 1000, h: 800 }, 4, middle)
    expect(shown).toEqual({ w: 1000, h: 800 })
    expect(view.w).toBeCloseTo(1000 / 1600)
    expect(view.h).toBeCloseTo(800 / 1200)
  })

  it('keeps the point under the pointer still', () => {
    const fitted = { w: 800, h: 600 }
    const at = { x: 0.25, y: 0.75 }
    const next = zoomAt({ zoom: 1, center: middle }, fitted, fitted, 2, at)
    const { view } = visible(fitted, fitted, next.zoom, next.center)
    expect(view.x + view.w * at.x).toBeCloseTo(0.25)
    expect(view.y + view.h * at.y).toBeCloseTo(0.75)
  })

  it('stays between fitted and the limit, inside the picture', () => {
    const fitted = { w: 800, h: 600 }
    let s = zoomAt({ zoom: 1, center: middle }, fitted, fitted, 0.5, middle)
    expect(s.zoom).toBe(1)
    s = zoomAt(s, fitted, fitted, 100, { x: 1, y: 1 })
    expect(s.zoom).toBe(MAX_ZOOM)
    const { view } = visible(fitted, fitted, s.zoom, s.center)
    expect(view.x + view.w).toBeLessThanOrEqual(1 + 1e-9)
    expect(view.y + view.h).toBeLessThanOrEqual(1 + 1e-9)
  })
})
