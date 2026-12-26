import { describe, it, expect } from 'vitest'
import type { PresenceMeta, UserPresenceInfo } from '@/lib/presenceState'
import { presenceInfoFromMetas, reconcileOnlineUsers, usersInVoiceChannel } from '@/lib/presenceState'
import { mergeRoomRoster } from '@/lib/voiceRoster'
import type { VoiceParticipant } from '@/stores/voiceStore'

const ROOM = 'room-1'

function user(id: string, extra: Partial<UserPresenceInfo> = {}): UserPresenceInfo {
  return { userId: id, status: 'online', voiceChannelId: ROOM, voiceJoinedAt: 100, displayName: id, ...extra }
}

function lk(id: string, extra: Partial<VoiceParticipant> = {}): VoiceParticipant {
  return {
    identity: id,
    name: id,
    isLocal: false,
    isSpeaking: false,
    isMuted: false,
    isDeafened: false,
    isVideoEnabled: false,
    isScreenSharing: false,
    ...extra,
  }
}

function map(...users: UserPresenceInfo[]) {
  return Object.fromEntries(users.map((u) => [u.userId, u]))
}

describe('presenceInfoFromMetas', () => {
  it('uses the connection that is in a call, wherever it is in the list', () => {
    const metas: PresenceMeta[] = [
      { status: 'online', voice_channel_id: ROOM, voice_muted: true, voice_joined_at: 5 },
      { status: 'away', voice_channel_id: null },
    ]
    const info = presenceInfoFromMetas('A', metas)!
    expect(info.voiceChannelId).toBe(ROOM)
    expect(info.isMuted).toBe(true)
    expect(info.voiceJoinedAt).toBe(5)
    expect(info.userId).toBe('a')
  })

  it('is null for nobody', () => {
    expect(presenceInfoFromMetas('a', [])).toBeNull()
  })
})

describe('reconcileOnlineUsers', () => {
  it('returns the very same map when nothing changed', () => {
    const before = map(user('a'), user('b'))
    const next = map({ ...user('a') }, { ...user('b') })
    expect(reconcileOnlineUsers(before, next)).toBe(before)
  })

  it('a join adds only that person and keeps everyone else as the same object', () => {
    const a = user('a')
    const b = user('b')
    const before = map(a, b)
    const after = reconcileOnlineUsers(before, map({ ...a }, { ...b }, user('c')))

    expect(Object.keys(after).sort()).toEqual(['a', 'b', 'c'])
    expect(after.a).toBe(a)
    expect(after.b).toBe(b)
  })

  it('a leave removes only that person', () => {
    const a = user('a')
    const b = user('b')
    const after = reconcileOnlineUsers(map(a, b), map({ ...a }))

    expect(Object.keys(after)).toEqual(['a'])
    expect(after.a).toBe(a)
  })

  it('a data change replaces only that person', () => {
    const a = user('a')
    const b = user('b')
    const after = reconcileOnlineUsers(map(a, b), map({ ...a }, { ...b, isMuted: true }))

    expect(after.a).toBe(a)
    expect(after.b).not.toBe(b)
    expect(after.b.isMuted).toBe(true)
  })

  it('treats an equal game as unchanged', () => {
    const game = { game: 'wow', name: 'x' }
    const a = user('a', { game })
    expect(reconcileOnlineUsers(map(a), map({ ...a, game: { ...game } }))).toEqual(map(a))
    expect(reconcileOnlineUsers(map(a), map({ ...a, game: { ...game } })).a).toBe(a)
  })
})

describe('usersInVoiceChannel', () => {
  it('lists only that room, in the order they entered, then by id', () => {
    const list = usersInVoiceChannel(
      map(
        user('c', { voiceJoinedAt: 300 }),
        user('a', { voiceJoinedAt: 100 }),
        user('b', { voiceJoinedAt: 100 }),
        user('z', { voiceChannelId: 'other' }),
        user('y', { voiceChannelId: null })
      ),
      ROOM
    )
    expect(list.map((u) => u.userId)).toEqual(['a', 'b', 'c'])
  })

  it('is empty without a channel', () => {
    expect(usersInVoiceChannel(map(user('a')), null)).toEqual([])
  })
})

describe('mergeRoomRoster (the room list while the call connects)', () => {
  const present = [user('a', { voiceJoinedAt: 1 }), user('b', { voiceJoinedAt: 2 }), user('c', { voiceJoinedAt: 3 })]

  it('keeps A, B and C listed while LiveKit knows nobody yet (connecting)', () => {
    const roster = mergeRoomRoster([], present)
    expect(roster.map((p) => p.identity)).toEqual(['a', 'b', 'c'])
  })

  it('keeps everyone when LiveKit connects with only a part of the room', () => {
    const roster = mergeRoomRoster([lk('b', { isSpeaking: true })], present)
    expect(roster.map((p) => p.identity)).toEqual(['a', 'b', 'c'])
    expect(roster.find((p) => p.identity === 'b')!.isSpeaking).toBe(true)
  })

  it('does not list anybody twice, regardless of id case', () => {
    const roster = mergeRoomRoster([lk('A'), lk('b'), lk('c')], present)
    expect(roster).toHaveLength(3)
  })

  it('adds a LiveKit participant presence has not caught up with, after the others', () => {
    const roster = mergeRoomRoster([lk('d')], present)
    expect(roster.map((p) => p.identity)).toEqual(['a', 'b', 'c', 'd'])
  })

  it('the 4th person joining does not take anyone out of the list at any step', () => {
    const steps: Array<[VoiceParticipant[], UserPresenceInfo[]]> = [
      // I click "join": presence already lists me, LiveKit is empty.
      [[], [...present, user('me', { voiceJoinedAt: 4 })]],
      // LiveKit connected: it only knows me.
      [[lk('me', { isLocal: true })], [...present, user('me', { voiceJoinedAt: 4 })]],
      // LiveKit sees everyone.
      [[lk('a'), lk('b'), lk('c'), lk('me', { isLocal: true })], [...present, user('me', { voiceJoinedAt: 4 })]],
    ]
    for (const [participants, p] of steps) {
      const ids = mergeRoomRoster(participants, p, 'me').map((x) => x.identity)
      expect(ids).toEqual(['a', 'b', 'c', 'me'])
    }
  })

  it('marks the person using the screen as local before LiveKit says so', () => {
    const roster = mergeRoomRoster([], [user('me')], 'ME')
    expect(roster[0].isLocal).toBe(true)
  })

  it('someone who left presence but is still in LiveKit stays until LiveKit drops them', () => {
    const roster = mergeRoomRoster([lk('a'), lk('b')], [user('a')])
    expect(roster.map((p) => p.identity)).toEqual(['a', 'b'])
  })
})
