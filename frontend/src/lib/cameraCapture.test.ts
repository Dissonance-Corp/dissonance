import { describe, expect, it } from 'vitest'
import { cameraCaptureOptions, cameraDevice, isPortrait } from './cameraCapture'

const nav = (userAgent: string, maxTouchPoints = 0) => ({ userAgent, maxTouchPoints })

describe('cameraDevice', () => {
  it('tells Android, Apple and computers apart', () => {
    expect(cameraDevice(nav('Mozilla/5.0 (Linux; Android 14; SM-S918B; wv) AppleWebKit/537.36 Chrome/131 Mobile'))).toBe('android')
    expect(cameraDevice(nav('Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Mobile'))).toBe('apple')
    expect(cameraDevice(nav('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15', 5))).toBe('apple')
    expect(cameraDevice(nav('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15'))).toBe('computer')
    expect(cameraDevice(nav('Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/131'))).toBe('computer')
  })
})

describe('cameraCaptureOptions', () => {
  it('asks Android for the sensor shape, which it turns upright itself', () => {
    expect(cameraCaptureOptions('android')).toEqual({ resolution: { width: 1280, height: 720, frameRate: 30 } })
  })

  it('captures an iPhone camera in portrait', () => {
    const options = cameraCaptureOptions('apple')
    expect(options?.resolution).toMatchObject({ width: 720, height: 1280 })
    expect(options?.facingMode).toBeUndefined()
  })

  it('keeps the size when flipping to the other lens', () => {
    expect(cameraCaptureOptions('apple', 'environment')).toMatchObject({
      facingMode: 'environment',
      resolution: { width: 720, height: 1280 },
    })
    expect(cameraCaptureOptions('android', 'environment')).toMatchObject({
      facingMode: 'environment',
      resolution: { width: 1280, height: 720 },
    })
    expect(cameraCaptureOptions('apple', 'user')?.facingMode).toBe('user')
  })

  it('captures a computer camera in landscape 720p at 30 fps, never at the browser default', () => {
    expect(cameraCaptureOptions('computer')).toEqual({ resolution: { width: 1280, height: 720, frameRate: 30 } })
    expect(cameraCaptureOptions('computer', 'user')).toEqual({
      facingMode: 'user',
      resolution: { width: 1280, height: 720, frameRate: 30 },
    })
  })

  it('never asks for more than 720p/30 fps on any device', () => {
    for (const device of ['computer', 'android', 'apple'] as const) {
      const r = cameraCaptureOptions(device)?.resolution
      expect(Math.max(r?.width ?? 0, r?.height ?? 0)).toBeLessThanOrEqual(1280)
      expect(Math.min(r?.width ?? 0, r?.height ?? 0)).toBeLessThanOrEqual(720)
      expect(r?.frameRate).toBeLessThanOrEqual(30)
    }
  })

  it('does not share one resolution object between calls', () => {
    const a = cameraCaptureOptions('apple')
    const b = cameraCaptureOptions('apple')
    expect(a?.resolution).not.toBe(b?.resolution)
  })
})

describe('isPortrait', () => {
  it('is true only for a taller-than-wide picture', () => {
    expect(isPortrait(720, 1280)).toBe(true)
    expect(isPortrait(1280, 720)).toBe(false)
    expect(isPortrait(500, 500)).toBe(false)
    expect(isPortrait(0, 0)).toBe(false)
    expect(isPortrait(0, 100)).toBe(false)
  })
})
