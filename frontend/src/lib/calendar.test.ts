import { describe, expect, it } from 'vitest'
import {
  awaiting,
  byDay,
  dayKey,
  defaultStart,
  going,
  invitedMe,
  isOwn,
  monthGrid,
  newsCount,
  nextEvent,
  nextWeekday,
  phase,
  relative,
  serverAwaiting,
  toLocalInput,
  type CalendarEvent,
} from './calendar'

const at = (y: number, m: number, d: number, h = 0, min = 0) => new Date(y, m - 1, d, h, min)

function event(over: Partial<CalendarEvent> = {}): CalendarEvent {
  return {
    id: 'e1',
    pollId: 'p1',
    optionId: 'o1',
    title: 'Raid',
    optionText: 'Sábado às 18:00',
    startsAt: at(2026, 11, 21, 18).toISOString(),
    scope: 'channel',
    channelId: 'c1',
    serverId: 's1',
    serverName: 'Gaming Night',
    channelName: 'geral',
    authorId: 'ana',
    authorName: 'Ana',
    attendees: [
      { id: 'ana', name: 'Ana', declined: false },
      { id: 'bruno', name: 'Bruno', declined: false },
    ],
    insertedAt: at(2026, 11, 15, 10).toISOString(),
    updatedAt: at(2026, 11, 15, 10).toISOString(),
    ...over,
  }
}

describe('calendar', () => {
  it('lays a month out in six weeks from the language’s first weekday', () => {
    const sunday = monthGrid(2026, 10, 0)
    expect(sunday).toHaveLength(42)
    // November 2026 starts on a Sunday.
    expect(dayKey(sunday[0])).toBe('2026-11-01')
    const monday = monthGrid(2026, 10, 1)
    expect(dayKey(monday[0])).toBe('2026-10-26')
    expect(monday[0].getDay()).toBe(1)
  })

  it('knows when an event is ahead, happening and over', () => {
    const e = event()
    const start = Date.parse(e.startsAt)
    expect(phase(e, start - 1000)).toBe('upcoming')
    expect(phase(e, start + 60_000)).toBe('now')
    expect(phase(e, start + 3 * 3600_000)).toBe('past')
  })

  it('groups by day and finds the next one', () => {
    const later = event({ id: 'e2', startsAt: at(2026, 11, 22, 16).toISOString() })
    const earlier = event({ id: 'e3', startsAt: at(2026, 11, 21, 9).toISOString() })
    const days = byDay([later, event(), earlier])
    expect([...days.keys()]).toEqual(['2026-11-21', '2026-11-22'])
    expect(days.get('2026-11-21')?.map((e) => e.id)).toEqual(['e3', 'e1'])
    expect(nextEvent([later, event(), earlier], at(2026, 11, 21, 12).getTime())?.id).toBe('e1')
  })

  it('counts what is new: events that came in, and people out of mine', () => {
    const seen = at(2026, 11, 16).toISOString()
    const fromBruno = event({ id: 'b', authorId: 'bruno', insertedAt: at(2026, 11, 17).toISOString() })
    const mine = event({
      attendees: [
        { id: 'ana', name: 'Ana', declined: false },
        { id: 'carla', name: 'Carla', declined: true, declinedAt: at(2026, 11, 17).toISOString() },
      ],
    })
    expect(newsCount([fromBruno, mine], 'ana', seen)).toBe(2)
    expect(newsCount([fromBruno, mine], 'ana', at(2026, 11, 18).toISOString())).toBe(0)
    expect(going(mine).map((a) => a.id)).toEqual(['ana'])
  })

  it('says when in words', () => {
    const now = at(2026, 11, 20, 12).getTime()
    expect(relative(at(2026, 11, 20, 12, 10).toISOString(), 'en', now)).toBe('in 10 minutes')
    expect(relative(at(2026, 11, 21, 18).toISOString(), 'en', now)).toBe('tomorrow')
    expect(relative(at(2026, 11, 20, 12).toISOString(), 'en', now + 60_000)).toBeNull()
  })

  it('tells an invite not answered yet from the people going', () => {
    const own = event({
      kind: 'own',
      pollId: '',
      scope: 'personal',
      attendees: [
        { id: 'ana', name: 'Ana', declined: false, pending: false },
        { id: 'bruno', name: 'Bruno', declined: false, pending: true },
        { id: 'carla', name: 'Carla', declined: true, pending: false },
      ],
    })
    expect(isOwn(own)).toBe(true)
    expect(isOwn(event())).toBe(false)
    expect(going(own).map((a) => a.id)).toEqual(['ana'])
    expect(awaiting(own).map((a) => a.id)).toEqual(['bruno'])
    expect(invitedMe(own, 'bruno')).toBe(true)
    expect(invitedMe(own, 'ana')).toBe(false)
    expect(invitedMe(own, undefined)).toBe(false)
  })

  it('counts a member of an invited server without an answer as invited', () => {
    const own = event({
      kind: 'own',
      pollId: '',
      scope: 'personal',
      invitedServer: { id: 's1', name: 'Gaming Night', members: 5 },
      attendees: [
        { id: 'ana', name: 'Ana', declined: false, pending: false },
        { id: 'bruno', name: 'Bruno', declined: false, pending: false },
        { id: 'dani', name: 'Dani', declined: false, pending: true },
      ],
    })
    // No row: invited with the server. A row: what it says.
    expect(invitedMe(own, 'carla')).toBe(true)
    expect(invitedMe(own, 'bruno')).toBe(false)
    expect(invitedMe(own, 'dani')).toBe(true)
    expect(invitedMe(own, 'ana')).toBe(false)
    // Five members, Ana (the author) and Bruno answered.
    expect(serverAwaiting(own)).toBe(3)
    expect(serverAwaiting(event())).toBe(0)
    expect(serverAwaiting({ ...own, invitedServer: { ...own.invitedServer!, members: 1 } })).toBe(0)
  })

  it('starts a new event on the day picked, at 20:00, or soon when that went by', () => {
    const noon = at(2026, 11, 20, 12, 25)
    expect(toLocalInput(defaultStart('2026-11-23', noon))).toBe('2026-11-23T20:00')
    expect(toLocalInput(defaultStart('2026-11-20', noon))).toBe('2026-11-20T20:00')
    expect(toLocalInput(defaultStart('2026-11-20', at(2026, 11, 20, 21, 10)))).toBe('2026-11-20T22:00')
    expect(toLocalInput(defaultStart(null, noon))).toBe('2026-11-20T13:00')
  })

  it('picks the coming weekday for a new poll’s options', () => {
    const friday = at(2026, 11, 20, 12)
    expect(toLocalInput(nextWeekday(6, 18, 0, friday))).toBe('2026-11-21T18:00')
    // Saturday 19:00: 18:00 already went, so the next Saturday.
    expect(toLocalInput(nextWeekday(6, 18, 0, at(2026, 11, 21, 19)))).toBe('2026-11-28T18:00')
  })
})
