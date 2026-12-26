import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

/**
 * The real Phoenix `Presence` on top of a fake channel: the same `presence_state` /
 * `presence_diff` messages the server sends, applied by the same JS code the app runs.
 */
type Handler = (payload: unknown) => void

const harness = vi.hoisted(() => {
  const state = {
    storedPreference: 'online',
    channels: [] as Array<{
      params: () => Record<string, unknown>
      handlers: Map<string, Handler[]>
      joinRef: string
      pushes: Array<{ event: string; payload: unknown }>
    }>,
  }
  return state
})

vi.mock('@/lib/socket', () => ({
  getSocket: () => ({
    connect: vi.fn(),
    channel: (_topic: string, params: () => Record<string, unknown>) => {
      const ch = {
        params,
        handlers: new Map<string, Handler[]>(),
        joinRef: '1',
        pushes: [] as Array<{ event: string; payload: unknown }>,
      }
      harness.channels.push(ch)
      return {
        state: 'joined',
        on(event: string, cb: Handler) {
          ch.handlers.set(event, [...(ch.handlers.get(event) ?? []), cb])
          return 0
        },
        off: vi.fn(),
        join() {
          const push = {
            receive(status: string, cb: (reply?: unknown) => void) {
              if (status === 'ok') cb({ status: harness.storedPreference })
              return push
            },
          }
          return push
        },
        push(event: string, payload: unknown) {
          ch.pushes.push({ event, payload })
        },
        leave: vi.fn(),
        joinRef: () => ch.joinRef,
        onClose: vi.fn(),
      }
    },
  }),
}))

vi.mock('@/lib/device', () => ({ isMobileDevice: () => false }))
vi.mock('@/i18n', () => ({ default: { t: (k: string) => k } }))

import {
  initGlobalPresence,
  onStatusPreference,
  updateGlobalGame,
  updateGlobalStatus,
  updateGlobalVoiceChannel,
  usePresenceStore,
} from '@/stores/presenceStore'
import { IDLE_TIMEOUT_MS } from '@/lib/activityDetector'

const ROOM = 'room-1'

function meta(id: string, extra: Record<string, unknown> = {}) {
  return {
    user_id: id,
    display_name: id,
    status: 'online',
    voice_channel_id: null,
    phx_ref: `ref-${id}-${extra.voice_channel_id ?? 'x'}`,
    online_at: 1,
    ...extra,
  }
}

function emit(event: string, payload: unknown) {
  const ch = harness.channels[harness.channels.length - 1]
  for (const cb of ch.handlers.get(event) ?? []) cb(payload)
}

const state = (...ids: Array<[string, string | null]>) =>
  Object.fromEntries(
    ids.map(([id, room]) => [id, { metas: [meta(id, { voice_channel_id: room, voice_joined_at: room ? 10 : null })] }])
  )

const inRoom = () =>
  Object.values(usePresenceStore.getState().onlineUsers)
    .filter((u) => u.voiceChannelId === ROOM)
    .map((u) => u.userId)
    .sort()

describe('presence store, driven by the real Phoenix Presence', () => {
  let token = 0

  beforeEach(() => {
    harness.channels.length = 0
    usePresenceStore.setState({ onlineUsers: {} })
    token++
  })

  function connect() {
    initGlobalPresence(`token-${token}`)
  }

  it('A: a viewer outside the room sees the three people who are in it', () => {
    connect()
    emit('presence_state', state(['a', ROOM], ['b', ROOM], ['c', ROOM], ['viewer', null]))
    expect(inRoom()).toEqual(['a', 'b', 'c'])
  })

  it('B: a 4th person joining never takes the first three out of the list', () => {
    connect()
    emit('presence_state', state(['a', ROOM], ['b', ROOM], ['c', ROOM]))

    const seen: string[][] = []
    const unsubscribe = usePresenceStore.subscribe(() => seen.push(inRoom()))

    emit('presence_diff', {
      joins: { d: { metas: [meta('d', { voice_channel_id: ROOM, voice_joined_at: 20 })] } },
      leaves: {},
    })
    unsubscribe()

    expect(inRoom()).toEqual(['a', 'b', 'c', 'd'])
    for (const ids of seen) expect(ids).toEqual(expect.arrayContaining(['a', 'b', 'c']))
  })

  it('B: the people who did not change keep the very same object across a join', () => {
    connect()
    emit('presence_state', state(['a', ROOM], ['b', ROOM]))
    const before = usePresenceStore.getState().onlineUsers

    emit('presence_diff', {
      joins: { c: { metas: [meta('c', { voice_channel_id: ROOM, voice_joined_at: 20 })] } },
      leaves: {},
    })

    const after = usePresenceStore.getState().onlineUsers
    expect(after.a).toBe(before.a)
    expect(after.b).toBe(before.b)
  })

  it('C: simultaneous joins leave no duplicates and drop nobody', () => {
    connect()
    emit('presence_state', state(['a', ROOM], ['b', ROOM], ['c', ROOM]))

    for (const id of ['d', 'e', 'f']) {
      emit('presence_diff', {
        joins: { [id]: { metas: [meta(id, { voice_channel_id: ROOM, voice_joined_at: 30 })] } },
        leaves: {},
      })
    }
    // The same join delivered twice (a retry) does not double the person.
    emit('presence_diff', {
      joins: { d: { metas: [meta('d', { voice_channel_id: ROOM, voice_joined_at: 30 })] } },
      leaves: {},
    })

    expect(inRoom()).toEqual(['a', 'b', 'c', 'd', 'e', 'f'])
  })

  it('D: a leave removes only that person', () => {
    connect()
    emit('presence_state', state(['a', ROOM], ['b', ROOM], ['c', ROOM]))

    emit('presence_diff', {
      joins: {},
      leaves: { b: { metas: [meta('b', { voice_channel_id: ROOM, voice_joined_at: 10 })] } },
    })

    expect(inRoom()).toEqual(['a', 'c'])
  })

  it('a data update changes only that person (mute)', () => {
    connect()
    emit('presence_state', state(['a', ROOM], ['b', ROOM]))
    const before = usePresenceStore.getState().onlineUsers

    const old = meta('b', { voice_channel_id: ROOM, voice_joined_at: 10 })
    emit('presence_diff', {
      joins: { b: { metas: [{ ...old, phx_ref: 'new', phx_ref_prev: old.phx_ref, voice_muted: true }] } },
      leaves: { b: { metas: [old] } },
    })

    const after = usePresenceStore.getState().onlineUsers
    expect(after.b.isMuted).toBe(true)
    expect(after.a).toBe(before.a)
    expect(inRoom()).toEqual(['a', 'b'])
  })

  it('E: a reconnect brings the full state without clearing or duplicating anyone', () => {
    connect()
    emit('presence_state', state(['a', ROOM], ['b', ROOM], ['c', ROOM]))
    const before = usePresenceStore.getState().onlineUsers

    const seen: string[][] = []
    const unsubscribe = usePresenceStore.subscribe(() => seen.push(inRoom()))

    // Rejoin: a new join ref, then the server's full state (d joined meanwhile, b left).
    harness.channels[0].joinRef = '2'
    emit('presence_state', state(['a', ROOM], ['c', ROOM], ['d', ROOM]))
    unsubscribe()

    expect(inRoom()).toEqual(['a', 'c', 'd'])
    expect(usePresenceStore.getState().onlineUsers.a).toBe(before.a)
    expect(usePresenceStore.getState().onlineUsers.c).toBe(before.c)
    // Never an empty room in between.
    for (const ids of seen) expect(ids).toContain('a')
  })

  it('F: several observers (separate stores of the same data) end up with the same list', () => {
    const lists = [0, 1, 2].map(() => {
      usePresenceStore.setState({ onlineUsers: {} })
      harness.channels.length = 0
      token++
      connect()
      emit('presence_state', state(['a', ROOM], ['b', ROOM], ['c', ROOM]))
      emit('presence_diff', {
        joins: { d: { metas: [meta('d', { voice_channel_id: ROOM, voice_joined_at: 20 })] } },
        leaves: {},
      })
      return inRoom()
    })
    expect(lists[0]).toEqual(['a', 'b', 'c', 'd'])
    expect(lists[1]).toEqual(lists[0])
    expect(lists[2]).toEqual(lists[0])
  })

  it('a rejoin announces the call in the join itself, evaluated at each (re)join', () => {
    connect()
    const channel = harness.channels[0]
    expect(channel.params()).toEqual({ mobile: false, idle: false })

    updateGlobalVoiceChannel(ROOM, true, false)
    expect(channel.params()).toEqual({
      mobile: false,
      idle: false,
      voice: {
        voice_channel_id: ROOM,
        is_muted: true,
        is_deafened: false,
        is_sharing: false,
        is_video: false,
        voice_joined_at: expect.any(Number),
        is_server_muted: false,
      },
    })

    updateGlobalVoiceChannel(null)
    expect(channel.params()).toEqual({ mobile: false, idle: false })
  })

  it('the call carries when this tab entered the room: kept across mute and reconnects, new on a switch', () => {
    const clock = vi.spyOn(Date, 'now')
    connect()
    const channel = harness.channels[0]
    const joinedAt = () => (channel.params() as { voice?: { voice_joined_at: number } }).voice?.voice_joined_at

    clock.mockReturnValue(1_000_000)
    updateGlobalVoiceChannel(ROOM)
    clock.mockReturnValue(5_000_000)
    updateGlobalVoiceChannel(ROOM, true, false)
    // A rejoin (e.g. after a server restart) evaluates the params again: still the first time.
    expect(joinedAt()).toBe(1_000)

    updateGlobalVoiceChannel('room-2')
    expect(joinedAt()).toBe(5_000)

    updateGlobalVoiceChannel(null)
    clock.mockRestore()
  })

  it('does not repeat update_voice_channel after joining (the join already carried it)', () => {
    updateGlobalVoiceChannel(ROOM)
    connect()
    expect(harness.channels[0].pushes.filter((p) => p.event === 'update_voice_channel')).toEqual([])
    updateGlobalVoiceChannel(null)
  })

  it('switching voice channels resets is_sharing to false even if previously sharing', () => {
    connect()
    const channel = harness.channels[0]

    type VoicePayload = { voice_channel_id: string; is_sharing: boolean }
    const voicePushes = (room: string) =>
      channel.pushes
        .filter((p) => p.event === 'update_voice_channel')
        .map((p) => p.payload as VoicePayload)
        .filter((payload) => payload.voice_channel_id === room)

    // Start sharing in ROOM
    updateGlobalVoiceChannel(ROOM, false, false, true)
    expect(voicePushes(ROOM)[0]?.is_sharing).toBe(true)

    // Switch to another room without specifying isSharing
    updateGlobalVoiceChannel('room-2', false, false)
    expect(voicePushes('room-2')[0]?.is_sharing).toBe(false)

    // Muting within the same room-2 preserves is_sharing
    updateGlobalVoiceChannel('room-2', true, false)
    expect(voicePushes('room-2').pop()?.is_sharing).toBe(false)

    updateGlobalVoiceChannel(null)
  })

  it('publishes the camera, keeps it through a mute and clears it in another room', () => {
    connect()
    const channel = harness.channels[0]
    type VoicePayload = { voice_channel_id: string | null; is_video: boolean }
    const last = () =>
      channel.pushes
        .filter((p) => p.event === 'update_voice_channel')
        .map((p) => p.payload as VoicePayload)
        .pop()

    updateGlobalVoiceChannel(ROOM, false, false, false, true)
    expect(last()?.is_video).toBe(true)
    // A mute that says nothing about the camera keeps it on.
    updateGlobalVoiceChannel(ROOM, true, false)
    expect(last()?.is_video).toBe(true)
    updateGlobalVoiceChannel('room-2', false, false)
    expect(last()?.is_video).toBe(false)
    updateGlobalVoiceChannel(null)
    expect(last()?.is_video).toBe(false)
  })

  it("update_game carries the game's pictures, and is sent again when they change", () => {
    connect()
    const games = () => harness.channels[0].pushes.filter((p) => p.event === 'update_game').map((p) => p.payload)

    updateGlobalGame('AION 2', null, { steamAppId: 3393110 })
    updateGlobalGame('AION 2', null, { steamAppId: 3393110 })
    // The icon got to the server later: announced again.
    updateGlobalGame('AION 2', null, { steamAppId: 3393110, hasIcon: true })
    updateGlobalGame(null)

    expect(games()).toEqual([
      { game: 'AION 2', character: null, steam_app_id: 3393110 },
      { game: 'AION 2', character: null, steam_app_id: 3393110, has_icon: true },
      { game: null, character: null },
    ])
  })
})

describe('status: preference vs. activity', () => {
  let token = 1000

  beforeEach(() => {
    harness.channels.length = 0
    harness.storedPreference = 'online'
    usePresenceStore.setState({ onlineUsers: {} })
    vi.useFakeTimers()
    // A fresh token = a fresh channel and a fresh detector.
    initGlobalPresence(null)
    token++
  })

  afterEach(() => {
    initGlobalPresence(null)
    onStatusPreference(null)
    vi.useRealTimers()
  })

  const pushes = (event: string) => harness.channels[0].pushes.filter((p) => p.event === event)

  it('the stored preference sent by the server on join reaches the app (refresh keeps the choice)', () => {
    harness.storedPreference = 'invisible'
    const heard: string[] = []
    onStatusPreference((s) => heard.push(s))
    initGlobalPresence(`t-${token}`)
    expect(heard).toEqual(['invisible'])
  })

  it('another session changing the preference is forwarded', () => {
    const heard: string[] = []
    onStatusPreference((s) => heard.push(s))
    initGlobalPresence(`t-${token}`)
    emit('status_preference', { status: 'dnd' })
    emit('status_preference', { status: 'not-a-status' })
    expect(heard).toEqual(['online', 'dnd'])
  })

  it('inactivity only sends the idle flag, never a status', () => {
    initGlobalPresence(`t-${token}`)
    vi.advanceTimersByTime(IDLE_TIMEOUT_MS)

    expect(pushes('set_idle')).toEqual([{ event: 'set_idle', payload: { idle: true } }])
    expect(pushes('update_status')).toEqual([])

    window.dispatchEvent(new Event('mousemove'))
    expect(pushes('set_idle').map((p) => p.payload)).toEqual([{ idle: true }, { idle: false }])
    expect(pushes('update_status')).toEqual([])
  })

  it('a rejoin while idle announces the idle flag in the join itself', () => {
    initGlobalPresence(`t-${token}`)
    vi.advanceTimersByTime(IDLE_TIMEOUT_MS)
    expect(harness.channels[0].params()).toMatchObject({ idle: true })
    window.dispatchEvent(new Event('keydown'))
    expect(harness.channels[0].params()).toMatchObject({ idle: false })
  })

  it('leaving (logout) stops the detector', () => {
    initGlobalPresence(`t-${token}`)
    initGlobalPresence(null)
    vi.advanceTimersByTime(IDLE_TIMEOUT_MS * 2)
    expect(pushes('set_idle')).toEqual([])
  })

  it('a manual choice goes over the channel as update_status, and only when joined', () => {
    expect(updateGlobalStatus('dnd')).toBe(false)
    initGlobalPresence(`t-${token}`)
    expect(updateGlobalStatus('dnd')).toBe(true)
    expect(pushes('update_status')).toEqual([{ event: 'update_status', payload: { status: 'dnd' } }])
  })
})