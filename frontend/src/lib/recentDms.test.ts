import { describe, expect, it } from 'vitest'
import type { Conversation } from '@/hooks/useConversations'
import { RAIL_DMS, recentSenders } from './recentDms'

const dm = (id: string, lastReceivedAt: string | null, kind: 'direct' | 'group' = 'direct') =>
  ({
    id,
    kind,
    lastReceivedAt,
    recipient: kind === 'direct' ? { id: `u-${id}`, displayName: id, avatarUrl: null, status: null } : null,
  }) as unknown as Conversation

describe('recentSenders', () => {
  it('gives the last people who wrote to me, newest first, at most a few', () => {
    const list = [1, 3, 2, 5, 4, 6].map((n) => dm(String(n), `2026-11-24T10:0${n}:00`))
    expect(recentSenders(list).map((c) => c.id)).toEqual(['6', '5', '4', '3'])
    expect(recentSenders(list)).toHaveLength(RAIL_DMS)
  })

  it('leaves out who never wrote to me, and groups', () => {
    const list = [dm('a', null), dm('g', '2026-11-24T10:00:00', 'group'), dm('b', '2026-11-24T09:00:00')]
    expect(recentSenders(list).map((c) => c.id)).toEqual(['b'])
  })
})
