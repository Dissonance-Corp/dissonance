import { describe, it, expect } from 'vitest'
import { formatRoomTime, roomOpenSince } from './roomTime'

describe('formatRoomTime', () => {
  it('stays short from seconds to days', () => {
    expect(formatRoomTime(45)).toBe('agora')
    expect(formatRoomTime(724)).toBe('12 min')
    expect(formatRoomTime(3729)).toBe('1h02')
    expect(formatRoomTime(12 * 3600 + 40 * 60)).toBe('12h40')
    expect(formatRoomTime(27 * 3600 + 5 * 60)).toBe('1d 3h')
  })
})

describe('roomOpenSince', () => {
  it('takes the earliest known join', () => {
    expect(roomOpenSince([1000, 900, null, undefined])).toBe(900)
  })

  it('is null when nobody has a join time (joined before the server sent it)', () => {
    expect(roomOpenSince([null, undefined])).toBeNull()
  })
})
