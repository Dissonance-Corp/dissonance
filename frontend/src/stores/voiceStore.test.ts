import { describe, it, expect, beforeEach } from 'vitest'
import type { Track } from 'livekit-client'
import { getActiveVideoTrack, useVoiceStore } from './voiceStore'

// Stand-ins: only identity matters here.
const cam = { id: 'cam' } as unknown as Track
const screen = { id: 'screen' } as unknown as Track

describe('getActiveVideoTrack', () => {
  it('prefers the screen share over the camera', () => {
    expect(getActiveVideoTrack({ screenTrack: screen, videoTrack: cam, isVideoEnabled: true })).toBe(screen)
  })

  it('renders the camera only while it is on', () => {
    expect(getActiveVideoTrack({ videoTrack: cam, isVideoEnabled: true })).toBe(cam)
  })

  it('does not render a muted camera track, so the avatar shows instead of a black frame', () => {
    expect(getActiveVideoTrack({ videoTrack: cam, isVideoEnabled: false })).toBeUndefined()
  })

  it('returns nothing without any track', () => {
    expect(getActiveVideoTrack({ isVideoEnabled: false })).toBeUndefined()
  })
})

describe('mute and deafen stay consistent', () => {
  beforeEach(() => useVoiceStore.setState({ isMuted: false, isDeafened: false }))

  it('deafening also mutes the mic', () => {
    useVoiceStore.getState().setDeafened(true)
    expect(useVoiceStore.getState()).toMatchObject({ isDeafened: true, isMuted: true })
  })

  it('turning the mic on while deafened turns the audio back on too', () => {
    useVoiceStore.getState().setDeafened(true)
    useVoiceStore.getState().setMuted(false)
    expect(useVoiceStore.getState()).toMatchObject({ isDeafened: false, isMuted: false })
  })

  it('undeafening keeps the mic muted, and muting alone keeps the audio on', () => {
    useVoiceStore.getState().setDeafened(true)
    useVoiceStore.getState().setDeafened(false)
    expect(useVoiceStore.getState()).toMatchObject({ isDeafened: false, isMuted: true })

    useVoiceStore.setState({ isMuted: false, isDeafened: false })
    useVoiceStore.getState().setMuted(true)
    expect(useVoiceStore.getState()).toMatchObject({ isDeafened: false, isMuted: true })
  })
})

describe('setConnecting resets room-specific and participant state', () => {
  it('clears participants, video, screen share and watched lives from the previous room', () => {
    useVoiceStore.setState({
      activeChannelId: 'v1',
      activeServerId: 's1',
      activeChannelName: 'Geral',
      isConnected: true,
      isConnecting: false,
      isVideoEnabled: true,
      isScreenSharing: true,
      participants: [
        {
          identity: 'u1',
          name: 'Eu',
          isLocal: true,
          isSpeaking: false,
          isMuted: false,
          isDeafened: false,
          isVideoEnabled: true,
          isScreenSharing: true,
        },
        {
          identity: 'u2',
          name: 'Outro',
          isLocal: false,
          isSpeaking: false,
          isMuted: false,
          isDeafened: false,
          isVideoEnabled: false,
          isScreenSharing: false,
        },
      ],
      focusSharerId: 'u2',
      watchedLives: ['u2'],
    })

    useVoiceStore.getState().setConnecting('v2', 's1', 'Jogos')

    expect(useVoiceStore.getState()).toMatchObject({
      activeChannelId: 'v2',
      activeServerId: 's1',
      activeChannelName: 'Jogos',
      isConnecting: true,
      isConnected: false,
      isVideoEnabled: false,
      isScreenSharing: false,
      isStartingVideo: false,
      isStartingScreenShare: false,
      participants: [],
      focusSharerId: null,
      watchedLives: [],
      error: null,
    })
  })
})
