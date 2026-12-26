import { describe, it, expect, vi, beforeEach } from 'vitest'

const mocks = vi.hoisted(() => ({
  apiFetch: vi.fn(),
  played: [] as { src: string; volume: number }[],
  elements: [] as { emit: (type: string) => void }[],
}))
vi.mock('@/hooks/useServers', () => ({ apiFetch: mocks.apiFetch }))

import { SOUNDBOARD_TOPIC, broadcastSound, receiveSound, useSoundboardActivity, usePlayingSounds } from './soundboard'
import { maySpeak } from './soundboard'
import { useVoiceStore } from '@/stores/voiceStore'
import { useAudioSettingsStore } from '@/stores/audioSettingsStore'
import type { Sound } from '@/hooks/useSounds'
import type { Room } from 'livekit-client'

class FakeAudio {
  volume = 1
  listeners: Record<string, (() => void)[]> = {}
  constructor(public src: string) {
    mocks.elements.push(this)
  }
  addEventListener(type: string, fn: () => void) {
    ;(this.listeners[type] ??= []).push(fn)
  }
  emit(type: string) {
    this.listeners[type]?.forEach((fn) => fn())
  }
  pause() {}
  play() {
    mocks.played.push({ src: this.src, volume: this.volume })
    return Promise.resolve()
  }
}

const encode = (data: unknown) => new TextEncoder().encode(JSON.stringify(data))

const sound: Sound = {
  id: 's1',
  name: 'garras',
  emoji: '🦅',
  url: '/uploads/garras.mp3',
  volume: 0.5,
  uploadedById: 'u1',
  plays: 0,
  myPlays: 0,
  myLastPlayedAt: null,
  createdAt: '2026-11-01T00:00:00',
}

beforeEach(() => {
  vi.stubGlobal('Audio', FakeAudio)
  mocks.played.length = 0
  mocks.elements.length = 0
  mocks.apiFetch.mockReset().mockResolvedValue(undefined)
  useVoiceStore.setState({ isDeafened: false })
  useAudioSettingsStore.setState({ soundboardVolume: 0.8 })
})

describe('receiveSound', () => {
  it('plays our own uploads at the sound volume times mine, and shows who played it', () => {
    receiveSound(encode({ soundId: 's1', url: '/uploads/a.mp3', volume: 0.5, name: 'garras', emoji: '🦅' }), 'u2')

    expect(mocks.played).toEqual([{ src: '/uploads/a.mp3', volume: 0.4 }])
    expect(useSoundboardActivity.getState().activity.u2).toMatchObject({ name: 'garras', emoji: '🦅' })
  })

  it('keeps the purple ring while the sound plays and drops it when it ends', () => {
    receiveSound(encode({ soundId: 's1', url: '/uploads/a.mp3', volume: 1, name: 'garras', emoji: null }), 'u3')
    expect(useSoundboardActivity.getState().activity.u3).toBeDefined()

    mocks.elements[0].emit('ended')
    expect(useSoundboardActivity.getState().activity.u3).toBeUndefined()
  })

  it('tracks the playing element by sound id (the pad progress) until it ends', () => {
    receiveSound(encode({ soundId: 's9', url: '/uploads/a.mp3', volume: 1, name: 'garras', emoji: null }), 'u2')
    expect(usePlayingSounds.getState().bySound.s9).toBe(mocks.elements[0])

    mocks.elements[0].emit('ended')
    expect(usePlayingSounds.getState().bySound.s9).toBeUndefined()
  })

  it('ignores URLs that are not our uploads and broken messages', () => {
    receiveSound(encode({ url: 'https://evil.example/x.mp3', volume: 1, name: 'x' }), 'u2')
    receiveSound(encode({ url: '/uploads/../../etc/passwd', volume: 1, name: 'x' }), 'u2')
    receiveSound(new TextEncoder().encode('not json'), 'u2')
    expect(mocks.played).toEqual([])
  })

  it('is not heard from someone LiveKit does not let speak (no "speak", or muted by a moderator)', () => {
    const sound = encode({ soundId: 's1', url: '/uploads/a.mp3', volume: 1, name: 'x', emoji: null })
    // Video only: the server took the microphone away.
    receiveSound(sound, 'u2', { canPublish: true, canPublishSources: [1, 3, 4] })
    // Nothing at all.
    receiveSound(sound, 'u2', { canPublish: false, canPublishSources: [] })
    expect(mocks.played).toEqual([])
    expect(useSoundboardActivity.getState().activity.u2).toBeUndefined()

    receiveSound(sound, 'u2', { canPublish: true, canPublishSources: [2, 1, 3, 4] })
    expect(mocks.played).toHaveLength(1)
  })

  it('maySpeak: the microphone in the list, or an empty list (everything)', () => {
    expect(maySpeak({ canPublish: true, canPublishSources: [2] })).toBe(true)
    expect(maySpeak({ canPublish: true, canPublishSources: [] })).toBe(true)
    expect(maySpeak({ canPublish: true, canPublishSources: [1] })).toBe(false)
    expect(maySpeak({ canPublish: false, canPublishSources: [2] })).toBe(false)
    expect(maySpeak(undefined)).toBe(true)
  })

  it('stays silent while deafened, and shows no ring for it', () => {
    useVoiceStore.setState({ isDeafened: true })
    receiveSound(encode({ url: '/uploads/a.mp3', volume: 1, name: 'x' }), 'u2')
    expect(mocks.played).toEqual([])
    expect(useSoundboardActivity.getState().activity.u2).toBeUndefined()
  })

  it('deafening takes away the rings already showing', () => {
    receiveSound(encode({ soundId: 's1', url: '/uploads/a.mp3', volume: 1, name: 'garras', emoji: null }), 'u4')
    expect(useSoundboardActivity.getState().activity.u4).toBeDefined()

    useVoiceStore.setState({ isDeafened: true })

    expect(useSoundboardActivity.getState().activity.u4).toBeUndefined()
  })
})

describe('broadcastSound', () => {
  it('asks the backend first, then sends it to the call and plays it here', async () => {
    const publishData = vi.fn().mockResolvedValue(undefined)
    const room = { localParticipant: { identity: 'u1', publishData } } as unknown as Room

    await broadcastSound(room, 'srv', sound)

    expect(mocks.apiFetch).toHaveBeenCalledWith('/api/servers/srv/sounds/s1/play', { method: 'POST' })
    const [payload, options] = publishData.mock.calls[0]
    expect(options).toEqual({ reliable: true, topic: SOUNDBOARD_TOPIC })
    expect(JSON.parse(new TextDecoder().decode(payload))).toEqual({
      soundId: 's1',
      url: '/uploads/garras.mp3',
      volume: 0.5,
      name: 'garras',
      emoji: '🦅',
    })
    expect(mocks.played).toEqual([{ src: '/uploads/garras.mp3', volume: 0.4 }])
  })

  it('sends nothing when the backend refuses (no "speak" permission)', async () => {
    mocks.apiFetch.mockRejectedValue(new Error('insufficient permissions'))
    const publishData = vi.fn()
    const room = { localParticipant: { identity: 'u1', publishData } } as unknown as Room

    await expect(broadcastSound(room, 'srv', sound)).rejects.toThrow('insufficient permissions')
    expect(publishData).not.toHaveBeenCalled()
    expect(mocks.played).toEqual([])
  })
})
