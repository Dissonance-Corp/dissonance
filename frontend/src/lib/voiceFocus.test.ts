import { describe, it, expect } from 'vitest'
import type { Track } from 'livekit-client'
import type { VoiceParticipant } from '@/stores/voiceStore'
import { pickSpotlight } from './voiceFocus'

const track = {} as Track

function person(identity: string, extra: Partial<VoiceParticipant> = {}): VoiceParticipant {
  return {
    identity,
    name: identity,
    isLocal: false,
    isSpeaking: false,
    isMuted: false,
    isDeafened: false,
    isVideoEnabled: false,
    isScreenSharing: false,
    ...extra,
  }
}

const me = person('me', { isLocal: true })
const withCamera = (id: string, extra: Partial<VoiceParticipant> = {}) =>
  person(id, { isVideoEnabled: true, videoTrack: track, ...extra })
const withLive = (id: string) => person(id, { isScreenSharing: true, screenTrack: track })

describe('pickSpotlight on computers', () => {
  it('keeps the grid when there is only a camera', () => {
    expect(pickSpotlight([me, withCamera('ana')], null)).toBeNull()
  })

  it('focuses the first live', () => {
    expect(pickSpotlight([me, withCamera('ana'), withLive('bia')], null)?.identity).toBe('bia')
  })

  it('focuses a picked camera, as long as it is still on', () => {
    const ana = withCamera('ana')
    expect(pickSpotlight([me, ana], 'ana')?.identity).toBe('ana')
    expect(pickSpotlight([me, person('ana')], 'ana')).toBeNull()
  })

  it('a picked camera wins over a running live', () => {
    expect(pickSpotlight([withCamera('ana'), withLive('bia')], 'ana')?.identity).toBe('ana')
  })

  it('falls back to the live when the picked camera was switched off', () => {
    const off = person('ana', { isVideoEnabled: false, videoTrack: track })
    expect(pickSpotlight([off, withLive('bia')], 'ana')?.identity).toBe('bia')
  })

  it('falls back when the picked participant left', () => {
    expect(pickSpotlight([withCamera('bia')], 'gone')).toBeNull()
  })
})

describe('pickSpotlight on phones', () => {
  const phone = { autoCamera: true }

  it('puts someone else’s camera in the spotlight on its own', () => {
    expect(pickSpotlight([me, withCamera('ana')], null, phone)?.identity).toBe('ana')
  })

  it('shows your own camera when you are the only one with video', () => {
    expect(pickSpotlight([withCamera('me', { isLocal: true }), person('ana')], null, phone)?.identity).toBe('me')
  })

  it('prefers someone else’s camera over yours', () => {
    expect(pickSpotlight([withCamera('me', { isLocal: true }), withCamera('ana')], null, phone)?.identity).toBe('ana')
  })

  it('a live still comes before any camera', () => {
    expect(pickSpotlight([me, withCamera('ana'), withLive('bia')], null, phone)?.identity).toBe('bia')
  })

  it('stays a grid when nobody has video', () => {
    expect(pickSpotlight([me, person('ana')], null, phone)).toBeNull()
  })

  it('the grid the user asked for beats the automatic choice, even over a live', () => {
    expect(pickSpotlight([me, withCamera('ana'), withLive('bia')], null, { ...phone, forceGrid: true })).toBeNull()
  })

  it('a camera the user picks is still enlarged from the grid', () => {
    expect(pickSpotlight([me, withCamera('ana')], 'ana', { ...phone, forceGrid: true })?.identity).toBe('ana')
  })
})
