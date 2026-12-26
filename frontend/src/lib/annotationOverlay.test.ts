import { describe, it, expect, afterEach, beforeEach, vi } from 'vitest'
import {
  clearOverlay,
  dropOverlayAuthor,
  forwardDrawToOverlay,
  setOverlayEnabled,
  setOverlayPolicy,
  startAnnotationOverlay,
  stopAnnotationOverlay,
} from './annotationOverlay'

const encode = (value: unknown) => new TextEncoder().encode(JSON.stringify(value))
const stroke = { id: 'a', points: [{ x: 0.1, y: 0.2 }], color: '#f23f43', width: 3, isLaser: false, createdAt: 1 }

describe('annotationOverlay', () => {
  const startOverlay = vi.fn()
  const stopOverlay = vi.fn()
  const send = vi.fn()

  beforeEach(() => {
    startOverlay.mockReset().mockResolvedValue(true)
    stopOverlay.mockReset()
    send.mockReset()
    window.dissonanceDesktop = {
      isDesktop: true,
      getCurrentGame: async () => null,
      startAnnotationOverlay: startOverlay,
      stopAnnotationOverlay: stopOverlay,
      sendAnnotation: send,
    }
  })

  afterEach(() => {
    setOverlayPolicy('all')
    setOverlayEnabled(true)
    stopAnnotationOverlay()
    vi.useRealTimers()
    delete (window as { dissonanceDesktop?: unknown }).dissonanceDesktop
  })

  it('forwards strokes, and my own clear empties it', () => {
    startAnnotationOverlay(undefined)
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'stroke', stroke, targetSharerId: 'me' } }), 'me', 'ana')
    expect(send).toHaveBeenLastCalledWith({ type: 'stroke', stroke: { ...stroke, createdAt: expect.any(Number) } })
    // Without a time, pen ink carries none: it stays until erased.
    expect(send.mock.lastCall?.[0].stroke).not.toHaveProperty('lifeMs')

    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'clear', targetSharerId: 'me' } }), 'me', 'me')
    expect(send).toHaveBeenLastCalledWith({ type: 'clear' })
    expect(send).toHaveBeenCalledTimes(2)
  })

  it("an erase takes out only the sender's own strokes: cleared, then what is left again", () => {
    startAnnotationOverlay(undefined)
    const anas = { ...stroke, id: 'a' }
    const brunos = { ...stroke, id: 'b' }
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'stroke', stroke: anas, targetSharerId: 'me' } }), 'me', 'ana')
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'stroke', stroke: brunos, targetSharerId: 'me' } }), 'me', 'bruno')
    send.mockClear()

    // Bruno can't erase Ana's stroke.
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'erase', ids: ['a'], targetSharerId: 'me' } }), 'me', 'bruno')
    expect(send).not.toHaveBeenCalled()

    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'erase', ids: ['b'], targetSharerId: 'me' } }), 'me', 'bruno')
    expect(send.mock.calls).toEqual([[{ type: 'clear' }], [{ type: 'stroke', stroke: { ...anas, createdAt: expect.any(Number) } }]])
  })

  it("a viewer's clear (an older app's trash key) and leaving the call take only their own strokes", () => {
    startAnnotationOverlay(undefined)
    const anas = { ...stroke, id: 'a' }
    const brunos = { ...stroke, id: 'b' }
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'stroke', stroke: anas, targetSharerId: 'me' } }), 'me', 'ana')
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'stroke', stroke: brunos, targetSharerId: 'me' } }), 'me', 'bruno')
    send.mockClear()

    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'clear', targetSharerId: 'me' } }), 'me', 'bruno')
    expect(send.mock.calls).toEqual([[{ type: 'clear' }], [{ type: 'stroke', stroke: { ...anas, createdAt: expect.any(Number) } }]])

    send.mockClear()
    dropOverlayAuthor('ana')
    expect(send.mock.calls).toEqual([[{ type: 'clear' }]])
  })

  it('ignores drawings for other shares and messages that are not drawings', () => {
    startAnnotationOverlay(undefined)
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'stroke', stroke, targetSharerId: 'other' } }), 'me', 'ana')
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'stroke', stroke } }), 'me', 'ana')
    forwardDrawToOverlay(encode({ something: 'else' }), 'me', 'ana')
    forwardDrawToOverlay(new TextEncoder().encode('not json'), 'me', 'ana')
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'other', targetSharerId: 'me' } }), 'me', 'ana')
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'stroke', stroke, targetSharerId: 'me' } }), 'me', undefined)
    expect(send).not.toHaveBeenCalled()
  })

  it('who may draw on my live: strokes it does not allow never show, and a change takes them off', () => {
    startAnnotationOverlay(undefined)
    const pen = { ...stroke, id: 'p' }
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'stroke', stroke: pen, targetSharerId: 'me' } }), 'me', 'ana')
    send.mockClear()

    setOverlayPolicy('laser')
    expect(send.mock.calls).toEqual([[{ type: 'clear' }]])
    send.mockClear()
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'stroke', stroke: { ...pen, id: 'q' }, targetSharerId: 'me' } }), 'me', 'ana')
    expect(send).not.toHaveBeenCalled()
  })

  it('my "clear everything" empties my screen; turned off, nothing shows until it is back on', () => {
    startAnnotationOverlay(undefined)
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'stroke', stroke, targetSharerId: 'me' } }), 'me', 'ana')
    send.mockClear()
    clearOverlay()
    expect(send.mock.calls).toEqual([[{ type: 'clear' }]])

    setOverlayEnabled(false)
    expect(stopOverlay).toHaveBeenCalled()
    send.mockClear()
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'stroke', stroke, targetSharerId: 'me' } }), 'me', 'ana')
    expect(send).not.toHaveBeenCalled()

    startOverlay.mockClear()
    setOverlayEnabled(true)
    expect(startOverlay).toHaveBeenCalledTimes(1)
  })

  it('starts the overlay with the shared video aspect ratio, and stops it', () => {
    startAnnotationOverlay({ getSettings: () => ({ width: 1920, height: 1080 }) } as MediaStreamTrack)
    expect(startOverlay).toHaveBeenCalledWith(1920 / 1080, 1920, 1080)

    startAnnotationOverlay(undefined)
    expect(startOverlay).toHaveBeenLastCalledWith(0, 0, 0)

    stopAnnotationOverlay()
    expect(stopOverlay).toHaveBeenCalledTimes(1)
  })

  it('tells the desktop app when the shared window changes shape', () => {
    vi.useFakeTimers()
    let size = { width: 640, height: 360 }
    startAnnotationOverlay({ getSettings: () => size } as MediaStreamTrack)
    expect(startOverlay).toHaveBeenCalledTimes(1)

    vi.advanceTimersByTime(3000)
    expect(startOverlay).toHaveBeenCalledTimes(1)

    size = { width: 500, height: 300 }
    vi.advanceTimersByTime(1000)
    expect(startOverlay).toHaveBeenCalledTimes(2)
    expect(startOverlay).toHaveBeenLastCalledWith(500 / 300, 500, 300)

    stopAnnotationOverlay()
    size = { width: 100, height: 100 }
    vi.advanceTimersByTime(5000)
    expect(startOverlay).toHaveBeenCalledTimes(2)
  })

  it('does not fail when the overlay start is refused', async () => {
    startOverlay.mockRejectedValue(new Error('boom'))
    expect(() => startAnnotationOverlay(undefined)).not.toThrow()
    await Promise.resolve()
  })

  it('does nothing in a regular browser or with an older desktop build', () => {
    delete (window as { dissonanceDesktop?: unknown }).dissonanceDesktop
    expect(() => {
      startAnnotationOverlay(undefined)
      stopAnnotationOverlay()
      forwardDrawToOverlay(encode({ dissonance_draw: { type: 'clear', targetSharerId: 'me' } }), 'me', 'me')
    }).not.toThrow()

    window.dissonanceDesktop = { isDesktop: true, getCurrentGame: async () => null }
    expect(() => {
      startAnnotationOverlay(undefined)
      stopAnnotationOverlay()
      forwardDrawToOverlay(encode({ dissonance_draw: { type: 'clear', targetSharerId: 'me' } }), 'me', 'me')
    }).not.toThrow()
  })

  it('with a time set, pen ink carries the time it has left, so the overlay fades it out', () => {
    vi.useFakeTimers()
    startAnnotationOverlay(undefined)
    setOverlayPolicy('all', 30)
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'stroke', stroke, targetSharerId: 'me' } }), 'me', 'ana')
    expect(send.mock.lastCall?.[0].stroke.lifeMs).toBe(30_000)

    // A shorter time later: the ink still there is sent again with what it has left.
    vi.advanceTimersByTime(4_000)
    send.mockClear()
    setOverlayPolicy('all', 10)
    expect(send.mock.calls[0]).toEqual([{ type: 'clear' }])
    expect(send.mock.calls[1][0].stroke.lifeMs).toBe(6_000)
  })

  it('with a time set, pen strokes leave my screen once it has passed', () => {
    vi.useFakeTimers()
    startAnnotationOverlay(undefined)
    setOverlayPolicy('all', 10)
    forwardDrawToOverlay(encode({ dissonance_draw: { type: 'stroke', stroke, targetSharerId: 'me' } }), 'me', 'ana')
    send.mockClear()

    vi.advanceTimersByTime(9_000)
    expect(send).not.toHaveBeenCalled()
    vi.advanceTimersByTime(1_500)
    expect(send.mock.calls).toEqual([[{ type: 'clear' }]])
  })
})
