import { beforeEach, describe, expect, it, vi } from 'vitest'

vi.mock('@/lib/soundEffects', () => ({ playSound: vi.fn() }))

import { playSound } from '@/lib/soundEffects'
import { usePresenceStore, type UserPresenceInfo } from '@/stores/presenceStore'
import { watchFriendsOnline } from './friendOnline'

const online = (...ids: string[]) =>
  Object.fromEntries(ids.map((id) => [id, { userId: id } as UserPresenceInfo])) as Record<string, UserPresenceInfo>

beforeEach(() => {
  vi.mocked(playSound).mockClear()
  usePresenceStore.setState({ onlineUsers: {} })
})

describe('a friend coming online', () => {
  it('plays when a friend appears, not for strangers, me, or the whole list arriving at once', () => {
    const stop = watchFriendsOnline((id) => id.startsWith('f'), 'me')
    // First sync (from empty): everyone at once, quiet.
    usePresenceStore.setState({ onlineUsers: online('me', 'f1', 'x1') })
    expect(playSound).not.toHaveBeenCalled()
    // A stranger: quiet.
    usePresenceStore.setState({ onlineUsers: online('me', 'f1', 'x1', 'x2') })
    expect(playSound).not.toHaveBeenCalled()
    // A friend: the sound.
    usePresenceStore.setState({ onlineUsers: online('me', 'f1', 'x1', 'x2', 'f2') })
    expect(playSound).toHaveBeenCalledWith('friendOnline')
    stop()
  })

  it('several friends in a row make one sound', () => {
    const stop = watchFriendsOnline(() => true, 'me')
    usePresenceStore.setState({ onlineUsers: online('me') })
    usePresenceStore.setState({ onlineUsers: online('me', 'f1') })
    usePresenceStore.setState({ onlineUsers: online('me', 'f1', 'f2') })
    expect(playSound).toHaveBeenCalledTimes(1)
    stop()
  })
})
