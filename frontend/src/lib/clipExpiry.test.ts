import { describe, expect, it } from 'vitest'
import { clipUntil } from './clipExpiry'

const t = (k: string, o?: Record<string, string>) => `${k}|${o?.time ?? ''}|${o?.date ?? ''}`

describe('clipUntil', () => {
  const now = new Date(2026, 10, 13, 21, 4)
  it('says today, tomorrow or the date', () => {
    expect(clipUntil(new Date(2026, 10, 13, 23, 30).toISOString(), now, 'pt-BR', t)).toBe('chat.clipUntilToday|23:30|')
    expect(clipUntil(new Date(2026, 10, 14, 21, 4).toISOString(), now, 'pt-BR', t)).toBe('chat.clipUntilTomorrow|21:04|')
    expect(clipUntil(new Date(2026, 10, 16, 8, 0).toISOString(), now, 'pt-BR', t)).toBe('chat.clipUntilDate|08:00|16/11/2026')
  })
})
