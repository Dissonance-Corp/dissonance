import { describe, it, expect, afterEach } from 'vitest'
import { formatPlayTime, getDesktopBridge } from './gameActivity'

describe('formatPlayTime', () => {
  it('formats short, minute and hour ranges', () => {
    expect(formatPlayTime(0)).toBe('menos de 1 min')
    expect(formatPlayTime(59)).toBe('menos de 1 min')
    expect(formatPlayTime(60)).toBe('1 min')
    expect(formatPlayTime(45 * 60)).toBe('45 min')
    expect(formatPlayTime(3 * 3600)).toBe('3 h')
    expect(formatPlayTime(3 * 3600 + 20 * 60)).toBe('3 h 20 min')
    expect(formatPlayTime(150 * 3600 + 5 * 60)).toBe('150 h')
  })
})

describe('getDesktopBridge', () => {
  afterEach(() => {
    delete (window as { dissonanceDesktop?: unknown }).dissonanceDesktop
  })

  it('is null in a regular browser', () => {
    expect(getDesktopBridge()).toBeNull()
  })

  it('returns the bridge only when it looks valid', () => {
    window.dissonanceDesktop = { isDesktop: true, getCurrentGame: async () => 'Dota 2' }
    expect(getDesktopBridge()).not.toBeNull()

    ;(window as { dissonanceDesktop?: unknown }).dissonanceDesktop = { isDesktop: true }
    expect(getDesktopBridge()).toBeNull()
  })
})
