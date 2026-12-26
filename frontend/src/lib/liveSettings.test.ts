import { describe, it, expect } from 'vitest'
import {
  DEFAULT_LIVE_SETTINGS,
  LIVE_FPS_OPTIONS,
  formatLiveTime,
  liveContentHint,
  liveDegradationPreference,
  liveEncoding,
  liveMaxBitrate,
  liveSurfaceLabel,
  liveVideoConstraints,
  sanitizeLiveSettings,
} from './liveSettings'

describe('liveVideoConstraints', () => {
  it('caps the size at 720p and the frame rate at the chosen one', () => {
    expect(liveVideoConstraints({ fps: 30 })).toEqual({
      frameRate: { max: 30 },
      height: { max: 720 },
      width: { max: 1280 },
    })
    expect(liveVideoConstraints({ fps: 15 }).frameRate).toEqual({ max: 15 })
  })

  it('never asks for more than 30 fps, even with an out-of-range value', () => {
    expect(liveVideoConstraints({ fps: 60 as never }).frameRate).toEqual({ max: 30 })
  })
})

describe('liveSurfaceLabel', () => {
  it('names what is being shared', () => {
    expect(liveSurfaceLabel('monitor')).toBe('Tela inteira')
    expect(liveSurfaceLabel('window')).toBe('Janela')
    expect(liveSurfaceLabel('browser')).toBe('Aba do navegador')
    expect(liveSurfaceLabel(undefined)).toBe('Tela inteira')
  })
})

describe('formatLiveTime', () => {
  it('shows minutes and seconds, and hours once past one', () => {
    expect(formatLiveTime(0)).toBe('0:00')
    expect(formatLiveTime(724_000)).toBe('12:04')
    expect(formatLiveTime(3_729_000)).toBe('1:02:09')
  })
})

describe('what the live gives up when the encoder cannot keep up', () => {
  it('"motion" keeps the frames (games stay smooth); "detail" keeps it sharp', () => {
    expect(liveDegradationPreference('motion')).toBe('maintain-framerate')
    expect(liveDegradationPreference('detail')).toBe('maintain-resolution')
    expect(liveContentHint('motion')).toBe('motion')
    expect(liveContentHint('detail')).toBe('detail')
  })
})

describe('default live settings', () => {
  it('start at 30 fps, optimised for motion (clean picture in games)', () => {
    expect(DEFAULT_LIVE_SETTINGS).toEqual({ fps: 30, hint: 'motion', drawPolicy: 'all', drawFade: 0, drawOverlay: true })
  })

  it('offer no frame rate above 30', () => {
    expect(LIVE_FPS_OPTIONS).toEqual([15, 30])
  })
})

describe('sanitizeLiveSettings', () => {
  it('turns a 60 fps / 1080p setting saved by an older version into the allowed ones', () => {
    expect(sanitizeLiveSettings({ quality: '1080p', fps: 60, hint: 'detail' })).toMatchObject({ fps: 30, hint: 'detail' })
    expect(sanitizeLiveSettings({ quality: 'original', fps: 15, hint: 'motion' })).toMatchObject({ fps: 15, hint: 'motion' })
  })

  it('who may draw: everyone by default, an unknown choice too; the overlay is on unless turned off', () => {
    expect(sanitizeLiveSettings({})).toMatchObject({ drawPolicy: 'all', drawOverlay: true })
    expect(sanitizeLiveSettings({ drawPolicy: 'laser', drawOverlay: false })).toMatchObject({ drawPolicy: 'laser', drawOverlay: false })
    expect(sanitizeLiveSettings({ drawPolicy: 'king' })).toMatchObject({ drawPolicy: 'all' })
    expect(sanitizeLiveSettings({ drawFade: 30 })).toMatchObject({ drawFade: 30 })
    expect(sanitizeLiveSettings({ drawFade: 7 })).toMatchObject({ drawFade: 0 })
  })

  it('falls back to the defaults for anything unreadable', () => {
    expect(sanitizeLiveSettings(null)).toEqual(DEFAULT_LIVE_SETTINGS)
    expect(sanitizeLiveSettings('x')).toEqual(DEFAULT_LIVE_SETTINGS)
    expect(sanitizeLiveSettings({ fps: 'fast', hint: 7 })).toEqual(DEFAULT_LIVE_SETTINGS)
  })
})

describe('live bitrate ceiling', () => {
  it('is lower at 15 fps', () => {
    expect(liveMaxBitrate({ fps: 30 })).toBe(5_000_000)
    expect(liveMaxBitrate({ fps: 15 })).toBe(3_000_000)
  })

  it('caps the encoding frame rate at the limit', () => {
    expect(liveEncoding({ fps: 30 })).toEqual({ maxBitrate: 5_000_000, maxFramerate: 30 })
    expect(liveEncoding({ fps: 15 })).toEqual({ maxBitrate: 3_000_000, maxFramerate: 15 })
    expect(liveEncoding({ fps: 60 as never }).maxFramerate).toBe(30)
  })
})