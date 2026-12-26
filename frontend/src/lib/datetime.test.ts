import { describe, it, expect } from 'vitest'
import { parseServerDate, timeAgo } from './datetime'

describe('parseServerDate', () => {
  it('treats a timestamp without a zone as UTC', () => {
    expect(parseServerDate('2026-10-29T20:06:48').toISOString()).toBe('2026-10-29T20:06:48.000Z')
  })

  it('keeps timestamps that already have Z', () => {
    expect(parseServerDate('2026-10-29T20:06:48Z').toISOString()).toBe('2026-10-29T20:06:48.000Z')
  })

  it('keeps fractional seconds with Z', () => {
    expect(parseServerDate('2026-10-29T20:06:48.123456Z').getTime()).toBe(
      new Date('2026-10-29T20:06:48.123Z').getTime()
    )
  })

  it('respects an explicit offset', () => {
    expect(parseServerDate('2026-10-29T17:06:48-03:00').toISOString()).toBe('2026-10-29T20:06:48.000Z')
  })
})

describe('timeAgo', () => {
  const now = new Date('2026-11-01T12:00:00Z')

  it('reads server timestamps as UTC and counts the largest whole unit', () => {
    expect(timeAgo('2026-11-01T11:59:30', now)).toBe('agora')
    expect(timeAgo('2026-11-01T11:55:00', now)).toBe('5min')
    expect(timeAgo('2026-11-01T11:00:00', now)).toBe('1h')
    expect(timeAgo('2026-10-29T12:00:00', now)).toBe('3d')
    expect(timeAgo('2026-09-25T12:00:00', now)).toBe('1 mês')
    expect(timeAgo('2026-07-01T12:00:00', now)).toBe('4 meses')
    expect(timeAgo('2025-11-01T12:00:00', now)).toBe('1 ano')
    expect(timeAgo('2021-06-01T12:00:00', now)).toBe('5 anos')
  })
})
