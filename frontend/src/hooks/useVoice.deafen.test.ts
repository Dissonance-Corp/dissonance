import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest'
import { renderHook, act } from '@testing-library/react'

// A fake LiveKit room, like the one in useVoice.connect.test: records what the hook does and
// lets the test fire its events and decide what the local participant has published.
const rooms = vi.hoisted(() => ({ created: [] as unknown[] }))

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
      setMicrophoneEnabled: vi.fn(async () => {}),
      setMetadata: vi.fn(async () => {}),
      getTrackPublication: vi.fn((): unknown => undefined),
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
      this.emit(actual.RoomEvent.Connected)
    }
    disconnect = vi.fn(async () => {})
  }
  return {
    ...actual,
    Room: FakeRoom,
    createLocalTracks: vi.fn(async () => []),
  }
})
vi.mock('@/lib/soundEffects', () => ({
  playSound: vi.fn(),
  loopSound: vi.fn(() => () => {}),
}))
vi.mock('@/hooks/usePresence', () => ({ updateGlobalVoiceChannel: vi.fn() }))
vi.mock('@/lib/voiceBackground', () => ({ startVoiceService: vi.fn(), stopVoiceService: vi.fn() }))

import { RoomEvent, Track } from 'livekit-client'
import { useVoice } from './useVoice'
import { useVoiceStore } from '@/stores/voiceStore'

type FakeRoomHandle = {
  emit: (e: string, ...args: unknown[]) => void
  localParticipant: { getTrackPublication: ReturnType<typeof vi.fn> }
}
const lastRoom = () => rooms.created[rooms.created.length - 1] as FakeRoomHandle

function tokenResponse() {
  return { ok: true, json: async () => ({ data: { token: 't', url: 'wss://lk.example', room: 'r', canVideo: true } }) }
}

/** A remote microphone, as the room hands it over when someone's audio arrives. */
function subscribeRemoteVoice(identity = 'ana') {
  const el = document.createElement('audio')
  el.play = vi.fn(async () => {})
  const track = { kind: Track.Kind.Audio, attach: () => el, detach: () => [el] }
  const publication = { source: Track.Source.Microphone }
  act(() => lastRoom().emit(RoomEvent.TrackSubscribed, track, publication, { identity, on: vi.fn(), off: vi.fn() }))
  return el
}

/** My own microphone publication, with a track that records mute/unmute. */
function fakeLocalMic(isMuted: boolean) {
  const track = {
    isMuted,
    mediaStreamTrack: { enabled: !isMuted } as { enabled: boolean },
    mute: vi.fn(async () => {
      track.isMuted = true
      track.mediaStreamTrack.enabled = false
    }),
    unmute: vi.fn(async () => {
      track.isMuted = false
      track.mediaStreamTrack.enabled = true
    }),
  }
  const publication = {
    get isMuted() {
      return track.isMuted
    },
    track,
  }
  return { track, publication }
}

beforeEach(async () => {
  rooms.created.length = 0
  vi.stubGlobal('fetch', vi.fn(async () => tokenResponse()))
  const { result } = renderHook(() => useVoice())
  act(() => result.current.leaveVoice())
  useVoiceStore.setState({ isMuted: false, isDeafened: false, error: null })
  await act(() => result.current.joinVoice('c1', 's1', 'Sala'))
})

afterEach(() => {
  document.querySelectorAll('audio').forEach((el) => el.remove())
})

describe('deafened: nothing from the call is heard', () => {
  it('a voice that arrives while deafened starts muted', () => {
    useVoiceStore.getState().setDeafened(true)

    const el = subscribeRemoteVoice()

    expect(el.muted).toBe(true)
  })

  it('deafening mutes the voices already playing, and undeafening brings them back', () => {
    const el = subscribeRemoteVoice()
    expect(el.muted).toBe(false)

    act(() => useVoiceStore.getState().setDeafened(true))
    expect(el.muted).toBe(true)

    act(() => useVoiceStore.getState().setDeafened(false))
    expect(el.muted).toBe(false)
  })

  it('LiveKit re-attaching a voice (it resets "muted") cannot make a deafened user hear it', () => {
    const el = subscribeRemoteVoice()
    act(() => useVoiceStore.getState().setDeafened(true))

    // Someone muted and unmuted: the SDK attached the track again and cleared "muted".
    el.muted = false
    el.dispatchEvent(new Event('volumechange'))

    expect(el.muted).toBe(true)
  })

  it("someone else's mute/unmute re-checks every voice", () => {
    const el = subscribeRemoteVoice()
    act(() => useVoiceStore.getState().setDeafened(true))

    el.muted = false
    act(() => lastRoom().emit(RoomEvent.TrackUnmuted))

    expect(el.muted).toBe(true)
  })

  it('a reconnect re-checks the voices too', () => {
    const el = subscribeRemoteVoice()
    act(() => useVoiceStore.getState().setDeafened(true))

    el.muted = false
    act(() => lastRoom().emit(RoomEvent.Reconnected))

    expect(el.muted).toBe(true)
  })

  it('coming back to the app re-checks the voices', () => {
    const el = subscribeRemoteVoice()
    act(() => useVoiceStore.getState().setDeafened(true))

    el.muted = false
    document.dispatchEvent(new Event('visibilitychange'))

    expect(el.muted).toBe(true)
  })

  it('nobody shows as talking while I am deafened', () => {
    const speaker = { identity: 'ana', name: 'Ana', isSpeaking: true, metadata: '', getTrackPublication: () => undefined }
    const room = lastRoom() as unknown as { remoteParticipants: Map<string, unknown> }
    room.remoteParticipants.set('ana', speaker)

    // Not deafened: the cue is there.
    act(() => lastRoom().emit(RoomEvent.ParticipantMetadataChanged))
    // (a participant with no mic publication counts as muted, so give it one)
    speaker.getTrackPublication = (() => ({ isMuted: false, isSubscribed: true })) as never
    act(() => lastRoom().emit(RoomEvent.ParticipantMetadataChanged))
    expect(useVoiceStore.getState().participants.find((p) => p.identity === 'ana')?.isSpeaking).toBe(true)

    act(() => useVoiceStore.getState().setDeafened(true))
    act(() => lastRoom().emit(RoomEvent.ParticipantMetadataChanged))
    expect(useVoiceStore.getState().participants.find((p) => p.identity === 'ana')?.isSpeaking).toBe(false)
  })
})

describe('muted or deafened: the microphone sends nothing', () => {
  it('muting through the store closes a microphone that was left live', () => {
    const { track, publication } = fakeLocalMic(false)
    lastRoom().localParticipant.getTrackPublication.mockReturnValue(publication)

    act(() => useVoiceStore.getState().setMuted(true))

    expect(track.mute).toHaveBeenCalled()
    expect(track.mediaStreamTrack.enabled).toBe(false)
  })

  it('a republish or restart that reopens the microphone while muted is closed again', async () => {
    useVoiceStore.getState().setMuted(true)
    const { track, publication } = fakeLocalMic(false)
    lastRoom().localParticipant.getTrackPublication.mockReturnValue(publication)

    act(() => lastRoom().emit(RoomEvent.Reconnected))

    expect(track.isMuted).toBe(true)
    expect(track.mediaStreamTrack.enabled).toBe(false)
  })

  it('deafening closes the microphone too', () => {
    const { track, publication } = fakeLocalMic(false)
    lastRoom().localParticipant.getTrackPublication.mockReturnValue(publication)

    act(() => useVoiceStore.getState().setDeafened(true))

    expect(track.isMuted).toBe(true)
    expect(track.mediaStreamTrack.enabled).toBe(false)
  })

  it('an unmuted user keeps an open microphone', () => {
    const { track, publication } = fakeLocalMic(false)
    lastRoom().localParticipant.getTrackPublication.mockReturnValue(publication)

    act(() => lastRoom().emit(RoomEvent.Reconnected))

    expect(track.mute).not.toHaveBeenCalled()
    expect(track.mediaStreamTrack.enabled).toBe(true)
  })

  it('muting before the microphone exists does not open one', async () => {
    const { result } = renderHook(() => useVoice())

    await act(() => result.current.toggleMute())

    expect(useVoiceStore.getState().isMuted).toBe(true)
    expect(
      (lastRoom().localParticipant as unknown as { setMicrophoneEnabled: ReturnType<typeof vi.fn> }).setMicrophoneEnabled
    ).not.toHaveBeenCalled()
  })
})
