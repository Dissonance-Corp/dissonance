import { describe, it, expect, beforeEach, vi } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useVoice } from './useVoice'
import { useVoiceStore } from '@/stores/voiceStore'
import { playSound } from '@/lib/soundEffects'

vi.mock('@/lib/soundEffects', () => ({
  playSound: vi.fn(),
  loopSound: vi.fn(() => () => {}),
}))
vi.mock('@/hooks/usePresence', () => ({ updateGlobalVoiceChannel: vi.fn() }))

// Outside a call (no LiveKit room) the buttons only change local state.
describe('useVoice mute/deafen outside a call', () => {
  beforeEach(() => useVoiceStore.setState({ isMuted: false, isDeafened: false }))

  it('deafening mutes the mic too', async () => {
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.toggleDeafen())
    expect(useVoiceStore.getState()).toMatchObject({ isDeafened: true, isMuted: true })
    // You hear that it took (the cue plays even while deafened).
    expect(playSound).toHaveBeenLastCalledWith('deafen')
  })

  it('unmuting the mic while deafened undeafens as well', async () => {
    const { result } = renderHook(() => useVoice())
    await act(() => result.current.toggleDeafen())
    await act(() => result.current.toggleMute())
    expect(useVoiceStore.getState()).toMatchObject({ isDeafened: false, isMuted: false })
  })
})
