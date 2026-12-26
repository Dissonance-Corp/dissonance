import { describe, it, expect, beforeEach, vi } from 'vitest'
import { useVoiceStore } from '@/stores/voiceStore'
import './useVoice'
import { playSound } from '@/lib/soundEffects'
import { startVoiceService, stopVoiceService } from '@/lib/voiceBackground'

/** How many times an event's sound played. */
const soundCalls = (event: string) => vi.mocked(playSound).mock.calls.filter(([e]) => e === event).length

vi.mock('@/lib/soundEffects', () => ({
  playSound: vi.fn(),
  loopSound: vi.fn(() => () => {}),
}))
vi.mock('@/hooks/usePresence', () => ({ updateGlobalVoiceChannel: vi.fn() }))
vi.mock('@/lib/voiceBackground', () => ({ startVoiceService: vi.fn(), stopVoiceService: vi.fn() }))


describe('sounds for the live and the camera', () => {
  beforeEach(() => {
    useVoiceStore.setState({ isConnected: true, isScreenSharing: false, isVideoEnabled: false })
    vi.mocked(playSound).mockClear()
  })

  it('plays a sound when the live starts and another when it ends', () => {
    useVoiceStore.getState().setScreenSharing(true)
    expect(soundCalls('liveStart')).toBe(1)
    expect(soundCalls('liveStop')).toBe(0)

    useVoiceStore.getState().setScreenSharing(false)
    expect(soundCalls('liveStop')).toBe(1)
    expect(soundCalls('liveStart')).toBe(1)
  })

  it('plays a sound when the camera turns on and another when it turns off', () => {
    useVoiceStore.getState().setVideoEnabled(true)
    expect(soundCalls('cameraOn')).toBe(1)
    expect(soundCalls('cameraOff')).toBe(0)

    useVoiceStore.getState().setVideoEnabled(false)
    expect(soundCalls('cameraOff')).toBe(1)
  })

  it('each of the four events has its own sound', () => {
    const { setScreenSharing, setVideoEnabled } = useVoiceStore.getState()
    setScreenSharing(true)
    setScreenSharing(false)
    setVideoEnabled(true)
    setVideoEnabled(false)

    for (const event of ['liveStart', 'liveStop', 'cameraOn', 'cameraOff']) expect(soundCalls(event)).toBe(1)
  })

  it('does not repeat when the state is set to the same value', () => {
    useVoiceStore.getState().setScreenSharing(true)
    useVoiceStore.getState().setScreenSharing(true)
    expect(soundCalls('liveStart')).toBe(1)
  })

  it('stays silent when leaving the call, which has its own sound', () => {
    useVoiceStore.setState({ isScreenSharing: true, isVideoEnabled: true })
    vi.mocked(playSound).mockClear()

    useVoiceStore.getState().setDisconnected()

    for (const event of ['liveStart', 'liveStop', 'cameraOn', 'cameraOff']) expect(soundCalls(event)).toBe(0)
  })

  it('ignores mute and deafen changes', () => {
    useVoiceStore.getState().setMuted(true)
    useVoiceStore.getState().setDeafened(true)
    for (const event of ['liveStart', 'liveStop', 'cameraOn', 'cameraOff']) expect(soundCalls(event)).toBe(0)
  })
})

describe('background service for the call (Android app)', () => {
  beforeEach(() => {
    useVoiceStore.getState().setDisconnected()
    vi.mocked(startVoiceService).mockClear()
    vi.mocked(stopVoiceService).mockClear()
  })

  it('starts when the call connects, with the channel name, and stops when it ends', () => {
    useVoiceStore.getState().setConnecting('c1', 's1', 'geral')
    expect(startVoiceService).not.toHaveBeenCalled()

    useVoiceStore.getState().setConnected()
    expect(startVoiceService).toHaveBeenCalledWith('geral')

    useVoiceStore.getState().setDisconnected()
    expect(stopVoiceService).toHaveBeenCalledTimes(1)
  })

  it('does not restart for unrelated changes while connected', () => {
    useVoiceStore.getState().setConnecting('c1', 's1', 'geral')
    useVoiceStore.getState().setConnected()
    vi.mocked(startVoiceService).mockClear()

    useVoiceStore.getState().setMuted(true)
    useVoiceStore.getState().setVideoEnabled(true)
    expect(startVoiceService).not.toHaveBeenCalled()
    expect(stopVoiceService).not.toHaveBeenCalled()
  })

  it('does not stop when a call was never connected', () => {
    useVoiceStore.getState().setConnecting('c1', 's1', 'geral')
    useVoiceStore.getState().setDisconnected()
    expect(stopVoiceService).not.toHaveBeenCalled()
  })
})
