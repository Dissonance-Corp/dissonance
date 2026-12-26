import { describe, expect, it } from 'vitest'
import { CLIP_SECONDS, KEY_EVERY_US, ReplayBuffer, type ReplayPacket } from './replayBuffer'
import { keptSize } from './liveReplay'
import { clipFileName } from './clipUpload'

const S = 1_000_000
const FRAME = S / 30
const packet = (timestamp: number, key: boolean, duration = FRAME): ReplayPacket => ({ data: new Uint8Array(10), timestamp, duration, key })

/** `seconds` of a live: 30 frames per second with a key frame every 2 s, and sound every 20 ms. */
function fill(buffer: ReplayBuffer, seconds: number, from = 0) {
  for (let t = from; t < from + seconds * S; t += FRAME) buffer.pushVideo(packet(Math.round(t), Math.round(t) % KEY_EVERY_US < FRAME))
  for (let t = from; t < from + seconds * S; t += 20_000) buffer.pushAudio(packet(t, true, 20_000))
}

describe('ReplayBuffer', () => {
  it('waits for a key frame before keeping any picture', () => {
    const b = new ReplayBuffer()
    b.pushVideo(packet(0, false))
    expect(b.empty).toBe(true)
    b.pushVideo(packet(FRAME, true))
    expect(b.empty).toBe(false)
  })

  it('a clip of a short live holds all of it, starting at 0 on a key frame', () => {
    const b = new ReplayBuffer()
    fill(b, 5)
    const slice = b.slice()!
    expect(slice.video[0]).toMatchObject({ timestamp: 0, key: true })
    expect(slice.seconds).toBeCloseTo(5, 1)
    expect(slice.audio[0].timestamp).toBe(0)
  })

  it('keeps about 30 s of a long live, and the clip starts on a key frame', () => {
    const b = new ReplayBuffer()
    fill(b, 120)
    const slice = b.slice()!
    expect(slice.video[0].key).toBe(true)
    expect(slice.seconds).toBeGreaterThanOrEqual(CLIP_SECONDS)
    expect(slice.seconds).toBeLessThanOrEqual(CLIP_SECONDS + KEY_EVERY_US / S + 0.1)
    // Sound only from where the picture starts, moved the same way.
    expect(slice.audio[0].timestamp).toBeGreaterThanOrEqual(0)
    expect(slice.audio.at(-1)!.timestamp).toBeLessThan(slice.seconds * S)
    // Memory stays bounded: about 32 s of picture and sound.
    expect(b.bytes).toBeLessThan(10 * (32 * 30 + 32 * 50 + 200))
  })

  it('nothing to clip before the first key frame', () => {
    expect(new ReplayBuffer().slice()).toBeNull()
  })
})

describe('clip helpers', () => {
  it('scales the picture down to 1280×720 at most, even sides, same shape', () => {
    expect(keptSize(1920, 1080)).toEqual({ width: 1280, height: 720 })
    expect(keptSize(3440, 1440)).toEqual({ width: 1280, height: 536 })
    expect(keptSize(1080, 1920)).toEqual({ width: 406, height: 720 })
    expect(keptSize(853, 479)).toEqual({ width: 854, height: 480 })
  })

  it('names the file after who was live and when', () => {
    expect(clipFileName('Ána Lúcia ✨', new Date(2026, 10, 13, 21, 4))).toBe('clipe-ana-lucia-2026-11-13-2104.webm')
    expect(clipFileName('✨', new Date(2026, 0, 2, 3, 4))).toBe('clipe-live-2026-01-02-0304.webm')
  })
})
