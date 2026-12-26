import { describe, it, expect } from 'vitest'
import {
  formatBytes,
  formatDay,
  formatPlayHours,
} from './analytics'

describe('formatBytes', () => {
  it('scales units', () => {
    expect(formatBytes(0)).toBe('0 B')
    expect(formatBytes(512)).toBe('512 B')
    expect(formatBytes(1024)).toBe('1,0 KB')
    expect(formatBytes(10_823_147)).toBe('10,3 MB')
    expect(formatBytes(5 * 1024 ** 3)).toBe('5,0 GB')
  })
})

describe('formatDay', () => {
  it('does not shift the day by timezone', () => {
    expect(formatDay('2026-10-01')).toMatch(/1/)
    expect(formatDay('2026-10-31')).toMatch(/31/)
  })
  it('returns the input when malformed', () => {
    expect(formatDay('nope')).toBe('nope')
  })
})

describe('misc', () => {
  it('formats play time', () => {
    expect(formatPlayHours(30)).toBe('1 min')
    expect(formatPlayHours(5400)).toBe('1,5 h')
    expect(formatPlayHours(40 * 3600)).toBe('40 h')
  })
})
