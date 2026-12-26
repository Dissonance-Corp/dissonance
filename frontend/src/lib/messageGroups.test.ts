import { describe, expect, it } from 'vitest'
import { continuesGroup } from './messageGroups'

const at = (min: number) => new Date(Date.UTC(2026, 10, 8, 12, min)).toISOString()
const msg = (authorId: string, min: number, extra: Record<string, unknown> = {}) => ({
  authorId,
  kind: 'user' as const,
  insertedAt: at(min),
  replyToId: null,
  ...extra,
})

describe('continuesGroup', () => {
  it('groups the same author within 7 minutes', () => {
    expect(continuesGroup(msg('a', 0), msg('a', 6))).toBe(true)
  })

  it('starts a new group after 7 minutes or with another author', () => {
    expect(continuesGroup(msg('a', 0), msg('a', 7))).toBe(false)
    expect(continuesGroup(msg('a', 0), msg('b', 1))).toBe(false)
    expect(continuesGroup(undefined, msg('a', 0))).toBe(false)
  })

  it('never continues a welcome card nor groups a reply', () => {
    expect(continuesGroup(msg('a', 0, { kind: 'welcome' }), msg('a', 1))).toBe(false)
    expect(continuesGroup(msg('a', 0), msg('a', 1, { replyToId: 'x' }))).toBe(false)
  })
})
