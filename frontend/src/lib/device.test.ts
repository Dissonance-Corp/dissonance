import { describe, it, expect } from 'vitest'
import { isMobileDevice } from './device'

const nav = (userAgent: string, maxTouchPoints = 0) => ({ userAgent, maxTouchPoints })

describe('isMobileDevice', () => {
  it('recognises phones', () => {
    expect(isMobileDevice(nav('Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 Mobile/15E148', 5))).toBe(true)
    expect(isMobileDevice(nav('Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 Chrome/126.0 Mobile Safari/537.36', 5))).toBe(true)
  })

  it('recognises tablets, including an iPad that reports itself as a Mac', () => {
    expect(isMobileDevice(nav('Mozilla/5.0 (iPad; CPU OS 17_0 like Mac OS X) AppleWebKit/605.1.15', 5))).toBe(true)
    expect(isMobileDevice(nav('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 Safari/605.1.15', 5))).toBe(true)
  })

  it('does not take computers for mobile, touch screen or not', () => {
    expect(isMobileDevice(nav('Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/126.0 Safari/537.36', 10))).toBe(false)
    expect(isMobileDevice(nav('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 Safari/605.1.15', 0))).toBe(false)
    expect(isMobileDevice(nav('Mozilla/5.0 (X11; Linux x86_64) Chrome/126.0 Safari/537.36'))).toBe(false)
    expect(isMobileDevice(nav('Dissonance/0.2.4 Electron/45.1.0 Chrome/140.0 Safari/537.36'))).toBe(false)
  })
})
