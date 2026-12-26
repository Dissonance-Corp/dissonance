import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { Room } from 'livekit-client'

vi.mock('@/lib/soundEffects', () => ({
  playSound: vi.fn(),
}))

import { LIVE_WATCH_TOPIC, announceWatchChanges, receiveLiveWatch } from './liveWatch'
import { playSound } from '@/lib/soundEffects'
import { useVoiceStore } from '@/stores/voiceStore'

/** How many times an event's sound played. */
const soundCalls = (event: string) => vi.mocked(playSound).mock.calls.filter(([e]) => e === event).length

const encode = (v: unknown) => new TextEncoder().encode(JSON.stringify(v))

function fakeRoom(remote: string[]) {
  const publishData = vi.fn().mockResolvedValue(undefined)
  const room = {
    remoteParticipants: new Map(remote.map((id) => [id, {}])),
    localParticipant: { identity: 'me', publishData },
  } as unknown as Room
  return { room, publishData }
}

describe('announceWatchChanges', () => {
  it('tells only the streamer whose live I started or stopped watching', () => {
    const { room, publishData } = fakeRoom(['ana', 'bruno'])
    announceWatchChanges(room, ['bruno'], ['ana'])
    expect(publishData).toHaveBeenCalledTimes(2)
    const calls = publishData.mock.calls.map(([payload, opts]) => ({
      event: JSON.parse(new TextDecoder().decode(payload)),
      opts,
    }))
    expect(calls).toContainEqual({
      event: { watching: true },
      opts: { reliable: true, topic: LIVE_WATCH_TOPIC, destinationIdentities: ['ana'] },
    })
    expect(calls).toContainEqual({
      event: { watching: false },
      opts: { reliable: true, topic: LIVE_WATCH_TOPIC, destinationIdentities: ['bruno'] },
    })
  })

  it('sends nothing to someone no longer in the call, nor for my own live', () => {
    const { room, publishData } = fakeRoom(['ana'])
    announceWatchChanges(room, ['carla'], ['me'])
    expect(publishData).not.toHaveBeenCalled()
  })
})

describe('receiveLiveWatch', () => {
  beforeEach(() => {
    vi.mocked(playSound).mockClear()
    useVoiceStore.setState({ isScreenSharing: true, isDeafened: false })
  })

  it('plays the rising sound when someone starts watching my live, the falling one when they stop', () => {
    receiveLiveWatch(encode({ watching: true }))
    expect(soundCalls('watchStart')).toBe(1)
    receiveLiveWatch(encode({ watching: false }))
    expect(soundCalls('watchStop')).toBe(1)
  })

  it('stays quiet when I am not live, when deafened, or for a malformed message', () => {
    useVoiceStore.setState({ isScreenSharing: false })
    receiveLiveWatch(encode({ watching: true }))
    useVoiceStore.setState({ isScreenSharing: true, isDeafened: true })
    receiveLiveWatch(encode({ watching: true }))
    useVoiceStore.setState({ isDeafened: false })
    receiveLiveWatch(new TextEncoder().encode('not json'))
    receiveLiveWatch(encode({ watching: 'yes' }))
    expect(soundCalls('watchStart')).toBe(0)
    expect(soundCalls('watchStop')).toBe(0)
  })
})
