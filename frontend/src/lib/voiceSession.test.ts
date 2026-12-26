import { describe, it, expect, beforeEach } from 'vitest'
import {
  VOICE_SESSION_MAX_AGE_MS,
  clearVoiceSession,
  loadVoiceSession,
  resetVoiceSessionForTests,
  saveVoiceSession,
} from './voiceSession'

const call = { channelId: 'c1', serverId: 's1', channelName: 'Sala', isMuted: false, isDeafened: false }

beforeEach(() => {
  resetVoiceSessionForTests()
})

describe('voiceSession', () => {
  it('remembers the call and gives it back', () => {
    saveVoiceSession(call, 1000)
    expect(loadVoiceSession(1000)).toEqual({ ...call, at: 1000 })
  })

  it('keeps the mute and deafen the user had', () => {
    saveVoiceSession({ ...call, isMuted: true, isDeafened: true }, 1000)
    expect(loadVoiceSession(1000)).toMatchObject({ isMuted: true, isDeafened: true })
  })

  it('returns nothing when there is no call', () => {
    expect(loadVoiceSession()).toBeNull()
  })

  it('forgets the call when it ends', () => {
    saveVoiceSession(call)
    clearVoiceSession()
    expect(loadVoiceSession()).toBeNull()
  })

  it('does not resume a call that is too old', () => {
    saveVoiceSession(call, 1000)
    expect(loadVoiceSession(1000 + VOICE_SESSION_MAX_AGE_MS)).not.toBeNull()
    expect(loadVoiceSession(1000 + VOICE_SESSION_MAX_AGE_MS + 1)).toBeNull()
  })

  it('ignores a corrupted entry', () => {
    sessionStorage.setItem('dissonance:voiceSession', '{not json')
    expect(loadVoiceSession()).toBeNull()
    sessionStorage.setItem('dissonance:voiceSession', JSON.stringify({ channelId: 1 }))
    expect(loadVoiceSession()).toBeNull()
  })

  it('a hang-up caused by the page going away does not erase the call', () => {
    saveVoiceSession(call)
    window.dispatchEvent(new Event('pagehide'))
    // This is what LiveKit's disconnect on pagehide ends up doing.
    clearVoiceSession()
    expect(loadVoiceSession()).toMatchObject(call)
  })

  it('stamps the entry with the time the page went away', () => {
    saveVoiceSession(call, 1000)
    window.dispatchEvent(new Event('pagehide'))
    expect(loadVoiceSession()?.at).toBeGreaterThan(1000)
  })

  it('a page restored from the back/forward cache can end its call again', () => {
    saveVoiceSession(call)
    window.dispatchEvent(new Event('pagehide'))
    window.dispatchEvent(new Event('pageshow'))
    clearVoiceSession()
    expect(loadVoiceSession()).toBeNull()
  })
})
