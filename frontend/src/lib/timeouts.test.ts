import { describe, it, expect } from 'vitest'
import { activeTimeout, timeoutLabel, TIMEOUT_OPTIONS } from './timeouts'

describe('timeouts', () => {
  it('labels every length the server accepts', () => {
    expect(TIMEOUT_OPTIONS.map(timeoutLabel)).toEqual(['60 s', '5 min', '10 min', '1 h', '1 dia', '1 semana'])
  })

  it('a running timeout has an end; a past or missing one has none', () => {
    const now = Date.parse('2026-11-11T12:00:00Z')
    expect(activeTimeout('2026-11-11T12:10:00Z', now)?.toISOString()).toBe('2026-11-11T12:10:00.000Z')
    expect(activeTimeout('2026-11-11T11:59:00Z', now)).toBeNull()
    expect(activeTimeout(null, now)).toBeNull()
    expect(activeTimeout('nonsense', now)).toBeNull()
  })
})
