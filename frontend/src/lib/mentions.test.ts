import { describe, it, expect } from 'vitest'
import { mentionedUserId } from './mentions'

const members = [
  { userId: 'u1', displayName: 'Ana Clara', username: 'ana' },
  { userId: 'u2', displayName: 'Bruno', username: 'bruninho' },
  { userId: 'u3', displayName: 'ana', username: 'outra' },
]

describe('mentionedUserId', () => {
  it('finds the member by display name, ignoring case', () => {
    expect(mentionedUserId(members, 'ana clara')).toBe('u1')
    expect(mentionedUserId(members, 'BRUNO')).toBe('u2')
  })

  it('prefers a display name over a username', () => {
    expect(mentionedUserId(members, 'ana')).toBe('u3')
  })

  it('falls back to the username', () => {
    expect(mentionedUserId(members, 'bruninho')).toBe('u2')
  })

  it('is nobody for everyone, here and unknown names', () => {
    expect(mentionedUserId(members, 'everyone')).toBeNull()
    expect(mentionedUserId(members, 'here')).toBeNull()
    expect(mentionedUserId(members, 'carla')).toBeNull()
  })
})
