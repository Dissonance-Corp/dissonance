import { describe, it, expect, vi } from 'vitest'

const socket = vi.hoisted(() => ({ setSocketBackgroundReconnect: vi.fn() }))
vi.mock('@/lib/socket', () => socket)
vi.mock('@/hooks/usePresence', () => ({ updateGlobalVoiceChannel: vi.fn() }))

import './useVoice'
import { useVoiceStore } from '@/stores/voiceStore'

// A call goes on with the window minimized or the tab in the background; the chat socket must
// keep reconnecting then (on every platform, not only Android), or after a server restart the
// others outside the room stop seeing us in it.
describe('socket reconnect in the background during a call', () => {
  it('is on while connected to a call and off after it, in the browser too', () => {
    useVoiceStore.setState({ isConnected: false })
    useVoiceStore.setState({ isConnected: true })
    expect(socket.setSocketBackgroundReconnect).toHaveBeenLastCalledWith(true)
    useVoiceStore.setState({ isConnected: false })
    expect(socket.setSocketBackgroundReconnect).toHaveBeenLastCalledWith(false)
  })
})
