import { describe, expect, it } from 'vitest'
import { VIDEO_LIMITS, capEncodings, videoDownscaleFactor } from './videoLimits'

describe('VIDEO_LIMITS', () => {
  it('is 720p at 30 fps', () => {
    expect(VIDEO_LIMITS).toEqual({ longSide: 1280, shortSide: 720, frameRate: 30 })
  })
})

describe('videoDownscaleFactor', () => {
  it('is 1 for pictures that fit, in either orientation', () => {
    expect(videoDownscaleFactor(1280, 720)).toBe(1)
    expect(videoDownscaleFactor(720, 1280)).toBe(1)
    expect(videoDownscaleFactor(640, 360)).toBe(1)
    expect(videoDownscaleFactor(0, 0)).toBe(1)
  })

  it('says how much a bigger picture must shrink', () => {
    expect(videoDownscaleFactor(1920, 1080)).toBe(1.5)
    expect(videoDownscaleFactor(1080, 1920)).toBe(1.5)
    expect(videoDownscaleFactor(3840, 2160)).toBe(3)
  })

  it('uses the tighter side for odd shapes', () => {
    // 2560x720 fits the height but not the width.
    expect(videoDownscaleFactor(2560, 720)).toBe(2)
  })
})

describe('capEncodings', () => {
  it('shrinks every layer of a 1080p/60 fps sender to 720p/30 fps', () => {
    const encodings: RTCRtpEncodingParameters[] = [
      { rid: 'f', maxFramerate: 60 },
      { rid: 'h', scaleResolutionDownBy: 2, maxFramerate: 60 },
      { rid: 'q', scaleResolutionDownBy: 4 },
    ]
    expect(capEncodings(encodings, videoDownscaleFactor(1920, 1080))).toBe(true)
    expect(encodings.map((e) => e.scaleResolutionDownBy)).toEqual([1.5, 2, 4])
    expect(encodings.map((e) => e.maxFramerate)).toEqual([30, 30, 30])
    // The biggest layer is 1920/1.5 x 1080/1.5 = 1280x720.
    expect(1920 / (encodings[0].scaleResolutionDownBy ?? 1)).toBe(1280)
  })

  it('leaves a sender that already fits alone, and is idempotent', () => {
    const encodings: RTCRtpEncodingParameters[] = [{ rid: 'f', maxFramerate: 30 }]
    expect(capEncodings(encodings, 1)).toBe(false)
    const big: RTCRtpEncodingParameters[] = [{ rid: 'f' }]
    expect(capEncodings(big, 3)).toBe(true) // an unset frame rate is unlimited: it gets the cap
    expect(big[0]).toMatchObject({ scaleResolutionDownBy: 3, maxFramerate: 30 })
    expect(capEncodings(big, 3)).toBe(false)
  })
})