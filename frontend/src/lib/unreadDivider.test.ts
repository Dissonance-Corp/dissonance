import { describe, it, expect } from 'vitest'
import { dividerBefore, dividerPosition } from './unreadDivider'

describe('dividerPosition (the native rule)', () => {
  it('goes after the last read message when newer ones follow', () => {
    expect(dividerPosition(['a', 'b', 'c'], 'a')).toEqual({ after: 'a' })
  })

  it('is absent when I am caught up, never read the channel, or nothing is loaded', () => {
    expect(dividerPosition(['a', 'b'], 'b')).toBeNull()
    expect(dividerPosition(['a', 'b'], null)).toBeNull()
    expect(dividerPosition([], 'x')).toBeNull()
  })

  it('goes on top when the last read message is older than the loaded page', () => {
    expect(dividerPosition(['m', 'n'], 'old')).toBe('top')
  })
})

describe('dividerBefore', () => {
  it('marks the first message after the anchor, or the first of the page', () => {
    expect(dividerBefore({ after: 'a' }, 'b', 'a')).toBe(true)
    expect(dividerBefore({ after: 'a' }, 'c', 'b')).toBe(false)
    expect(dividerBefore('top', 'a', undefined)).toBe(true)
    expect(dividerBefore('top', 'b', 'a')).toBe(false)
    expect(dividerBefore(null, 'b', 'a')).toBe(false)
  })
})
