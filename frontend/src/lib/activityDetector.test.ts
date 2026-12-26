import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createActivityDetector, IDLE_TIMEOUT_MS } from '@/lib/activityDetector'

describe('activity detector', () => {
  const detectors: Array<{ stop: () => void }> = []

  beforeEach(() => {
    vi.useFakeTimers()
    vi.setSystemTime(0)
  })

  afterEach(() => {
    detectors.forEach((d) => d.stop())
    detectors.length = 0
    vi.useRealTimers()
  })

  function setup() {
    const changes: boolean[] = []
    const detector = createActivityDetector({ onChange: (idle) => changes.push(idle) })
    detectors.push(detector)
    detector.start()
    return { detector, changes }
  }

  it('the timeout is 5 minutes, set in one place', () => {
    expect(IDLE_TIMEOUT_MS).toBe(5 * 60 * 1000)
  })

  it('goes idle after the timeout without interaction', () => {
    const { detector, changes } = setup()
    vi.advanceTimersByTime(IDLE_TIMEOUT_MS - 1)
    expect(changes).toEqual([])
    vi.advanceTimersByTime(1)
    expect(changes).toEqual([true])
    expect(detector.isIdle()).toBe(true)
  })

  it.each(['mousemove', 'mousedown', 'keydown', 'wheel', 'touchstart', 'scroll'])(
    'a %s restores activity once idle',
    (eventName) => {
      const { detector, changes } = setup()
      vi.advanceTimersByTime(IDLE_TIMEOUT_MS)
      window.dispatchEvent(new Event(eventName))
      expect(changes).toEqual([true, false])
      expect(detector.isIdle()).toBe(false)
    }
  )

  it('interaction before the timeout postpones it, and reports nothing', () => {
    const { changes } = setup()
    vi.advanceTimersByTime(IDLE_TIMEOUT_MS - 1000)
    window.dispatchEvent(new Event('mousemove'))
    vi.advanceTimersByTime(IDLE_TIMEOUT_MS - 1000)
    expect(changes).toEqual([])
    vi.advanceTimersByTime(1000)
    expect(changes).toEqual([true])
  })

  it('reports each change once, however many events arrive', () => {
    const { changes } = setup()
    for (let i = 0; i < 50; i++) window.dispatchEvent(new Event('mousemove'))
    expect(changes).toEqual([])
    vi.advanceTimersByTime(IDLE_TIMEOUT_MS)
    vi.advanceTimersByTime(IDLE_TIMEOUT_MS)
    expect(changes).toEqual([true])
    for (let i = 0; i < 50; i++) window.dispatchEvent(new Event('mousemove'))
    expect(changes).toEqual([true, false])
  })

  it('can go idle again after coming back', () => {
    const { changes } = setup()
    vi.advanceTimersByTime(IDLE_TIMEOUT_MS)
    window.dispatchEvent(new Event('keydown'))
    vi.advanceTimersByTime(IDLE_TIMEOUT_MS)
    expect(changes).toEqual([true, false, true])
  })

  it('stop() removes the listeners and the timer', () => {
    const { detector, changes } = setup()
    detector.stop()
    vi.advanceTimersByTime(IDLE_TIMEOUT_MS * 2)
    expect(changes).toEqual([])
  })
})
