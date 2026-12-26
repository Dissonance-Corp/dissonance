import { describe, expect, it } from 'vitest'
import { callClock, callDuration, callLineText, conversationOfRoom, dmRoom, ringsForMe, type DmCall } from './dmCall'

const t = (key: string, opts?: Record<string, unknown>) => (opts ? `${key} ${JSON.stringify(opts)}` : key)

function call(over: Partial<DmCall> = {}): DmCall {
  return {
    conversationId: 'c1',
    state: 'ringing',
    callerId: 'ana',
    callerName: 'Ana',
    callerAvatar: null,
    calleeId: 'bruno',
    video: false,
    startedAt: '2026-11-14T10:00:00Z',
    answeredAt: null,
    participants: ['ana'],
    ...over,
  }
}

describe('dmCall', () => {
  it('a call has a room of its own, apart from the voice channels', () => {
    expect(dmRoom('c1')).toBe('dm:c1')
    expect(conversationOfRoom('dm:c1')).toBe('c1')
    expect(conversationOfRoom('2310b853-c6f9-4428-85f2-a5fcaaf74f10')).toBeNull()
    expect(conversationOfRoom(null)).toBeNull()
  })

  it('rings only for the one called, and only while ringing', () => {
    expect(ringsForMe(call(), 'bruno')).toBe(true)
    expect(ringsForMe(call(), 'ana')).toBe(false)
    expect(ringsForMe(call({ state: 'active' }), 'bruno')).toBe(false)
    expect(ringsForMe(call(), undefined)).toBe(false)
  })

  it('says how long a call lasted, and the clock while it goes', () => {
    expect(callDuration(42)).toBe('42 s')
    expect(callDuration(5 * 60 + 20)).toBe('5 min')
    expect(callDuration(65 * 60)).toBe('1 h 05 min')
    expect(callClock(42)).toBe('00:42')
    expect(callClock(12 * 60 + 5)).toBe('12:05')
    expect(callClock(3600 + 2 * 60 + 9)).toBe('1:02:09')
  })

  it('a call line reads differently for who called and who missed it', () => {
    expect(callLineText(t, 'Ana', { missed: false, seconds: 300 }, false)).toBe('dmCall.line.lasted {"name":"Ana","duration":"5 min"}')
    expect(callLineText(t, 'Ana', { missed: true }, false)).toBe('dmCall.line.missed {"name":"Ana"}')
    expect(callLineText(t, 'Ana', { missed: true }, true)).toBe('dmCall.line.notAnswered')
    expect(callLineText(t, 'Ana', { missed: true, declined: true }, true)).toBe('dmCall.line.declinedByOther')
  })
})
