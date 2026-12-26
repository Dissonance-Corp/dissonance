import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest'
import { renderHook, act } from '@testing-library/react'

// A fake LiveKit room: records what the hook does and lets the test fire its events.
const rooms = vi.hoisted(() => ({ created: [] as unknown[], failConnect: false }))

vi.mock('livekit-client', async (importOriginal) => {
  const actual = await importOriginal<typeof import('livekit-client')>()
  class FakeRoom {
    handlers = new Map<string, ((...a: unknown[]) => void)[]>()
    remoteParticipants = new Map()
    state = actual.ConnectionState.Connected
    localParticipant = {
      identity: 'me',
      name: 'me',
      isSpeaking: false,
      publishTrack: vi.fn(async () => {}),
      unpublishTrack: vi.fn(async () => {}),
      setCameraEnabled: vi.fn(async () => {}),
      setMetadata: vi.fn(async () => {}),
      getTrackPublication: vi.fn(() => undefined),
      on: vi.fn(),
      off: vi.fn(),
    }
    constructor() {
      rooms.created.push(this)
    }
    on(event: string, fn: (...a: unknown[]) => void) {
      this.handlers.set(event, [...(this.handlers.get(event) ?? []), fn])
      return this
    }
    emit(event: string, ...args: unknown[]) {
      for (const fn of this.handlers.get(event) ?? []) fn(...args)
    }
    async connect() {
      if (rooms.failConnect) throw new Error('could not establish signal connection')
      this.emit(actual.RoomEvent.Connected)
    }
    disconnect = vi.fn(async () => {
      // LiveKit reports the disconnection a little later.
      queueMicrotask(() => this.emit(actual.RoomEvent.Disconnected))
    })
  }
  return {
    ...actual,
    Room: FakeRoom,
    createLocalTracks: vi.fn(async () => [{ kind: 'audio', mute: vi.fn(async () => {}), stop: vi.fn() }]),
  }
})
vi.mock('@/lib/soundEffects', () => ({
  playSound: vi.fn(),
  loopSound: vi.fn(() => () => {}),
}))
vi.mock('@/hooks/usePresence', () => ({ updateGlobalVoiceChannel: vi.fn() }))
vi.mock('@/lib/voiceBackground', () => ({ startVoiceService: vi.fn(), stopVoiceService: vi.fn() }))

import { DisconnectReason } from 'livekit-client'
import { stopVoiceService } from '@/lib/voiceBackground'
import { followVoiceMove, resetVoiceResumeForTests, resumeVoiceSession, useVoice } from './useVoice'
import { useVoiceStore } from '@/stores/voiceStore'
import { updateGlobalVoiceChannel } from '@/hooks/usePresence'
import { playSound } from '@/lib/soundEffects'
import { loadVoiceSession, resetVoiceSessionForTests } from '@/lib/voiceSession'
import { toast } from '@/stores/toastStore'

/** How many times an event's sound played. */
const soundCalls = (event: string) => vi.mocked(playSound).mock.calls.filter(([e]) => e === event).length

type Fake = {
  emit: (e: string, ...args: unknown[]) => void
  disconnect: ReturnType<typeof vi.fn>
  localParticipant: { publishTrack: ReturnType<typeof vi.fn> }
}
const lastRoom = () => rooms.created[rooms.created.length - 1] as Fake

function tokenResponse() {
  return { ok: true, json: async () => ({ data: { token: 't', url: 'wss://lk.example', room: 'r', canVideo: true } }) }
}
const flush = () => new Promise((r) => setTimeout(r, 0))

beforeEach(() => {
  rooms.created.length = 0
  rooms.failConnect = false
  vi.mocked(updateGlobalVoiceChannel).mockClear()
  vi.mocked(playSound).mockClear()
  vi.stubGlobal('fetch', vi.fn(async () => tokenResponse()))
  const { result } = renderHook(() => useVoice())
  result.current.leaveVoice()
  vi.mocked(playSound).mockClear()
  useVoiceStore.setState({ isMuted: false, isDeafened: false, error: null })
})

describe('joining a voice room', () => {
  it('a failed connection goes back to "not in a call", and the same room can be tried again', async () => {
    rooms.failConnect = true
    const { result } = renderHook(() => useVoice())

    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))

    expect(useVoiceStore.getState()).toMatchObject({ isConnecting: false, isConnected: false, activeChannelId: null })
    expect(useVoiceStore.getState().error).toBeTruthy()
    expect(vi.mocked(updateGlobalVoiceChannel).mock.calls.at(-1)?.[0]).toBeNull()

    rooms.failConnect = false
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))
    expect(useVoiceStore.getState()).toMatchObject({ isConnected: true, activeChannelId: 'c1', error: null })
  })

  it('switching rooms: the old room disconnecting late does not undo the new one', async () => {
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala 1'))
    const first = lastRoom()

    await act(() => result.current.joinVoice('c2', 's1', 'Sala 2'))
    await act(flush)

    expect(first.disconnect).toHaveBeenCalled()
    expect(useVoiceStore.getState()).toMatchObject({ isConnected: true, isConnecting: false, activeChannelId: 'c2' })
    expect(soundCalls('voiceLeave')).toBe(0)
  })

  it('joins with the mic muted when the user was already muted', async () => {
    useVoiceStore.setState({ isMuted: true })
    const { createLocalTracks } = await import('livekit-client')
    const { result } = renderHook(() => useVoice())

    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))

    const track = (await vi.mocked(createLocalTracks).mock.results.at(-1)!.value)[0]
    expect(track.mute).toHaveBeenCalled()
    expect(lastRoom().localParticipant.publishTrack).toHaveBeenCalledWith(track)
    expect(vi.mocked(track.mute).mock.invocationCallOrder[0]).toBeLessThan(
      lastRoom().localParticipant.publishTrack.mock.invocationCallOrder[0]
    )
  })

  it('a device change that left the mic live while deafened closes it again', async () => {
    const { RoomEvent, Track } = await import('livekit-client')
    useVoiceStore.setState({ isMuted: true, isDeafened: true })
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))

    // LiveKit captured the mic again (a headset plugged in) and the new capture came back live.
    const outgoing = { enabled: true }
    const mic = { isMuted: false, mute: vi.fn(async () => {}), mediaStreamTrack: outgoing }
    const room = lastRoom() as Fake & { localParticipant: { getTrackPublication: ReturnType<typeof vi.fn> } }
    room.localParticipant.getTrackPublication.mockImplementation((source: unknown) =>
      source === Track.Source.Microphone ? { track: mic } : undefined
    )
    act(() => room.emit(RoomEvent.MediaDevicesChanged))
    expect(mic.mute).toHaveBeenCalled()
    expect(outgoing.enabled).toBe(false)

    // Back from a dropped connection: checked again.
    mic.mute.mockClear()
    outgoing.enabled = true
    act(() => room.emit(RoomEvent.Reconnected))
    expect(mic.mute).toHaveBeenCalled()
    expect(outgoing.enabled).toBe(false)
  })

  it('leaving while the token is on its way does not join anyway', async () => {
    let answer: (v: unknown) => void = () => {}
    vi.stubGlobal('fetch', vi.fn(() => new Promise((r) => (answer = r))))
    const { result } = renderHook(() => useVoice())

    let joining: Promise<void> = Promise.resolve()
    act(() => {
      joining = result.current.joinVoice('c1', 's1', 'Sala')
    })
    act(() => result.current.leaveVoice())
    await act(async () => {
      answer(tokenResponse())
      await joining
    })

    expect(rooms.created).toHaveLength(0)
    expect(useVoiceStore.getState()).toMatchObject({ isConnected: false, isConnecting: false, activeChannelId: null })
  })

  it('a call the server ended on purpose leaves the call, with the leave sound', async () => {
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))

    act(() => lastRoom().emit('disconnected', DisconnectReason.PARTICIPANT_REMOVED))

    expect(useVoiceStore.getState()).toMatchObject({ isConnected: false, activeChannelId: null })
    expect(soundCalls('voiceLeave')).toBe(1)
  })

  it('the same account joining elsewhere is not fought over', async () => {
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))

    act(() => lastRoom().emit('disconnected', DisconnectReason.DUPLICATE_IDENTITY))

    expect(useVoiceStore.getState()).toMatchObject({ isConnected: false, activeChannelId: null })
    expect(rooms.created).toHaveLength(1)
  })
})

describe('moved to another room by a moderator', () => {
  const move = { serverId: 's1', channelId: 'c2', channelName: 'Sala 2', fromChannelId: 'c1', by: 'Ana' }

  it('the tab in that call goes to the new room', async () => {
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala 1'))
    const first = lastRoom()

    let moved = false
    await act(async () => {
      moved = followVoiceMove(move)
      await flush()
    })

    expect(moved).toBe(true)
    expect(first.disconnect).toHaveBeenCalled()
    expect(useVoiceStore.getState()).toMatchObject({ isConnected: true, activeChannelId: 'c2', activeChannelName: 'Sala 2' })
  })

  it('a tab that is not in that call stays where it is', async () => {
    const { result } = renderHook(() => useVoice())
    expect(followVoiceMove(move)).toBe(false)
    expect(rooms.created).toHaveLength(0)

    await act(() => result.current.joinVoice('c3', 's1', 'Outra'))
    expect(followVoiceMove(move)).toBe(false)
    expect(useVoiceStore.getState().activeChannelId).toBe('c3')
  })
})

describe('a call that drops by itself', () => {
  beforeEach(() => vi.useFakeTimers())
  afterEach(() => vi.useRealTimers())

  async function joined() {
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))
    return result
  }

  it('comes back in a new session, still "in the call", without the leave sound', async () => {
    const stopped = vi.mocked(stopVoiceService)
    stopped.mockClear()
    await joined()
    const first = lastRoom()

    act(() => first.emit('disconnected', DisconnectReason.SIGNAL_CLOSE))
    expect(useVoiceStore.getState()).toMatchObject({ isConnected: true, isConnecting: true, activeChannelId: 'c1' })
    expect(soundCalls('voiceLeave')).toBe(0)

    await act(async () => {
      await vi.advanceTimersByTimeAsync(6000)
    })

    expect(rooms.created).toHaveLength(2)
    expect(lastRoom()).not.toBe(first)
    expect(useVoiceStore.getState()).toMatchObject({ isConnected: true, isConnecting: false, activeChannelId: 'c1' })
    expect(soundCalls('voiceLeave')).toBe(0)
    expect(stopped).not.toHaveBeenCalled()
  })

  it('does not join twice when the old room reports its end again', async () => {
    await joined()
    const first = lastRoom()

    act(() => first.emit('disconnected', DisconnectReason.SIGNAL_CLOSE))
    act(() => first.emit('disconnected', DisconnectReason.SIGNAL_CLOSE))
    await act(async () => {
      await vi.advanceTimersByTimeAsync(6000)
    })

    expect(rooms.created).toHaveLength(2)
  })

  it('leaving while it waits cancels the comeback', async () => {
    const result = await joined()

    act(() => lastRoom().emit('disconnected', DisconnectReason.SIGNAL_CLOSE))
    act(() => result.current.leaveVoice())
    await act(async () => {
      await vi.advanceTimersByTimeAsync(10_000)
    })

    expect(rooms.created).toHaveLength(1)
    expect(useVoiceStore.getState()).toMatchObject({ isConnected: false, activeChannelId: null })
  })

  it('gives up after a few failed comebacks in a row', async () => {
    await joined()
    rooms.failConnect = true

    act(() => lastRoom().emit('disconnected', DisconnectReason.SIGNAL_CLOSE))
    await act(async () => {
      await vi.advanceTimersByTimeAsync(60_000)
    })

    expect(useVoiceStore.getState()).toMatchObject({ isConnected: false, isConnecting: false, activeChannelId: null })
    expect(rooms.created.length).toBeLessThanOrEqual(1 + 4)
  })
})

describe('Ctrl+R in a call', () => {
  beforeEach(() => {
    resetVoiceSessionForTests()
    resetVoiceResumeForTests()
  })

  it('remembers the call while it lasts and forgets it when the user leaves', async () => {
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))
    expect(loadVoiceSession()).toMatchObject({ channelId: 'c1', serverId: 's1', channelName: 'Sala' })

    act(() => result.current.leaveVoice())
    expect(loadVoiceSession()).toBeNull()
  })

  it('remembers that the user was muted', async () => {
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))
    act(() => useVoiceStore.getState().setMuted(true))
    expect(loadVoiceSession()).toMatchObject({ isMuted: true, isDeafened: false })
  })

  it('a failed join is not remembered', async () => {
    rooms.failConnect = true
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))
    expect(loadVoiceSession()).toBeNull()
  })

  it('a call a moderator ended is not resumed', async () => {
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))
    act(() => lastRoom().emit('disconnected', DisconnectReason.PARTICIPANT_REMOVED))
    expect(loadVoiceSession()).toBeNull()
  })

  it('the hang-up of the page going away keeps the call, and the reloaded page goes back into it', async () => {
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))
    act(() => useVoiceStore.getState().setMuted(true))

    // Ctrl+R: the page goes away, LiveKit hangs up and the whole page state is lost.
    window.dispatchEvent(new Event('pagehide'))
    act(() => lastRoom().emit('disconnected', DisconnectReason.CLIENT_INITIATED))
    expect(loadVoiceSession()).toMatchObject({ channelId: 'c1' })
    act(() => result.current.leaveVoice())
    useVoiceStore.getState().setDisconnected()
    window.dispatchEvent(new Event('pageshow'))
    expect(loadVoiceSession()).toMatchObject({ channelId: 'c1', isMuted: true })

    const before = rooms.created.length
    vi.mocked(playSound).mockClear()
    await act(async () => {
      resumeVoiceSession()
      await flush()
    })

    expect(rooms.created.length).toBe(before + 1)
    expect(useVoiceStore.getState()).toMatchObject({
      isConnected: true,
      activeChannelId: 'c1',
      activeServerId: 's1',
      activeChannelName: 'Sala',
      isMuted: true,
    })
    expect(soundCalls('voiceJoin')).toBe(0)
  })

  it('resumes only once per page load', async () => {
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))
    act(() => result.current.leaveVoice())
    // leaveVoice cleared it; put it back as the previous page left it.
    sessionStorage.setItem(
      'dissonance:voiceSession',
      JSON.stringify({ channelId: 'c1', serverId: 's1', channelName: 'Sala', isMuted: false, isDeafened: false, at: Date.now() })
    )

    await act(async () => {
      resumeVoiceSession()
      resumeVoiceSession()
      await flush()
    })
    expect(rooms.created).toHaveLength(2)
  })

  it('does nothing when there was no call, or it is too old', async () => {
    await act(async () => {
      resumeVoiceSession()
      await flush()
    })
    expect(rooms.created).toHaveLength(0)

    resetVoiceResumeForTests()
    sessionStorage.setItem(
      'dissonance:voiceSession',
      JSON.stringify({ channelId: 'c1', serverId: 's1', channelName: 'Sala', isMuted: false, isDeafened: false, at: 1 })
    )
    await act(async () => {
      resumeVoiceSession()
      await flush()
    })
    expect(rooms.created).toHaveLength(0)
    expect(useVoiceStore.getState().activeChannelId).toBeNull()
  })

  it('a call that cannot be resumed (no access any more) ends cleanly and is forgotten', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => ({ ok: false, status: 403, json: async () => ({ error: 'You are not a member of this server' }) }))
    )
    sessionStorage.setItem(
      'dissonance:voiceSession',
      JSON.stringify({ channelId: 'c1', serverId: 's1', channelName: 'Sala', isMuted: false, isDeafened: false, at: Date.now() })
    )
    vi.useFakeTimers()
    await act(async () => {
      resumeVoiceSession()
      await vi.advanceTimersByTimeAsync(60_000)
    })
    vi.useRealTimers()

    expect(useVoiceStore.getState()).toMatchObject({ isConnecting: false, isConnected: false, activeChannelId: null })
    expect(loadVoiceSession()).toBeNull()
  })
})

describe('moderation in calls', () => {
  it('silenced by a moderator before joining: joins muted, never opens the mic, and cannot unmute', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => ({
        ok: true,
        json: async () => ({ data: { token: 't', url: 'wss://lk.example', room: 'r', canVideo: true, canSpeak: false } }),
      }))
    )
    const { createLocalTracks } = await import('livekit-client')
    vi.mocked(createLocalTracks).mockClear()
    const { result } = renderHook(() => useVoice())

    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))
    expect(useVoiceStore.getState()).toMatchObject({ isConnected: true, isMuted: true, canSpeak: false })
    expect(createLocalTracks).not.toHaveBeenCalled()

    await act(() => result.current.toggleMute())
    expect(useVoiceStore.getState().isMuted).toBe(true)
  })

  it('silenced and released during the call: muted at once, and stays muted when released', async () => {
    const info = vi.spyOn(toast, 'info')
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))
    const room = lastRoom() as Fake & { localParticipant: { permissions?: unknown } }

    // LiveKit's TrackSource: 1 camera, 2 microphone.
    room.localParticipant.permissions = { canPublish: true, canPublishSources: [1] }
    act(() => room.emit('participantPermissionsChanged', undefined, room.localParticipant))
    expect(useVoiceStore.getState()).toMatchObject({ canSpeak: false, isMuted: true })
    expect(info).toHaveBeenLastCalledWith('Um moderador silenciou você', expect.any(String))

    room.localParticipant.permissions = { canPublish: true, canPublishSources: [2, 1] }
    act(() => room.emit('participantPermissionsChanged', undefined, room.localParticipant))
    expect(useVoiceStore.getState()).toMatchObject({ canSpeak: true, isMuted: true })
    info.mockRestore()
  })

  it('disconnected by a moderator: leaves the call and says why', async () => {
    const info = vi.spyOn(toast, 'info')
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))

    act(() => lastRoom().emit('disconnected', DisconnectReason.PARTICIPANT_REMOVED))

    expect(useVoiceStore.getState()).toMatchObject({ isConnected: false, activeChannelId: null })
    expect(info).toHaveBeenCalledWith('Você saiu da call', 'Um moderador desconectou você.')
    info.mockRestore()
  })

  it('video/stream permission revoked while screen sharing: stops sharing immediately and updates presence', async () => {
    const error = vi.spyOn(toast, 'error')
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))

    // Start screen sharing
    useVoiceStore.setState({ isScreenSharing: true })
    vi.mocked(updateGlobalVoiceChannel).mockClear()

    // Revoke video permission
    act(() => {
      useVoiceStore.getState().setCanVideo(false)
    })

    expect(useVoiceStore.getState().isScreenSharing).toBe(false)
    expect(updateGlobalVoiceChannel).toHaveBeenCalledWith('c1', false, false, false, false)
    expect(error).toHaveBeenCalledWith('Sem permissão de vídeo', expect.any(String))
    error.mockRestore()
  })

  it('LiveKit participantPermissionsChanged revokes video: stops screen sharing and camera', async () => {
    const error = vi.spyOn(toast, 'error')
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))
    const room = lastRoom() as Fake & { localParticipant: { permissions?: unknown } }

    useVoiceStore.setState({ isScreenSharing: true, isVideoEnabled: true })
    vi.mocked(updateGlobalVoiceChannel).mockClear()

    // Only microphone allowed (source 2), camera (1) and screen share (3) removed
    room.localParticipant.permissions = { canPublish: true, canPublishSources: [2] }
    act(() => room.emit('participantPermissionsChanged', undefined, room.localParticipant))

    expect(useVoiceStore.getState().isScreenSharing).toBe(false)
    expect(useVoiceStore.getState().isVideoEnabled).toBe(false)
    expect(useVoiceStore.getState().canVideo).toBe(false)
    expect(updateGlobalVoiceChannel).toHaveBeenCalledWith('c1', false, false, false, false)
    error.mockRestore()
  })
})

describe('someone else joining or leaving my call', () => {
  const raul = { identity: 'raul', on: vi.fn(), off: vi.fn(), getTrackPublication: () => undefined }

  afterEach(() => vi.useRealTimers())

  async function joinedAWhileAgo() {
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))
    vi.useFakeTimers({ toFake: ['Date', 'setTimeout'] })
    vi.setSystemTime(Date.now() + 5000)
    vi.mocked(playSound).mockClear()
    vi.mocked(playSound).mockClear()
    return lastRoom() as Fake & { remoteParticipants: Map<string, unknown> }
  }

  it('plays the join sound when someone arrives and the leave sound when they go', async () => {
    const room = await joinedAWhileAgo()

    act(() => room.emit('participantConnected', raul))
    expect(soundCalls('personJoin')).toBe(1)

    vi.setSystemTime(Date.now() + 1000)
    act(() => room.emit('participantDisconnected', raul))
    expect(soundCalls('personLeave')).toBe(0)
    act(() => vi.advanceTimersByTime(500))
    expect(soundCalls('personLeave')).toBe(1)
  })

  it('a "leave" that comes straight back (a reconnect) makes no sound', async () => {
    const room = await joinedAWhileAgo()

    act(() => room.emit('participantDisconnected', raul))
    room.remoteParticipants.set('raul', raul)
    act(() => vi.advanceTimersByTime(500))
    expect(soundCalls('personLeave')).toBe(0)
  })

  it('the people already in the room when I connect do not "arrive"', async () => {
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.joinVoice('c1', 's1', 'Sala'))
    vi.mocked(playSound).mockClear()

    act(() => lastRoom().emit('participantConnected', raul))
    expect(soundCalls('personJoin')).toBe(0)
  })

  it('deafened: no sound', async () => {
    const room = await joinedAWhileAgo()
    useVoiceStore.setState({ isDeafened: true })

    act(() => room.emit('participantConnected', raul))
    expect(soundCalls('personJoin')).toBe(0)
  })
})
