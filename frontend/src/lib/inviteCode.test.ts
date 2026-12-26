import { describe, it, expect } from 'vitest'
import { formatInviteCode, serverInviteCode } from './inviteCode'

describe('serverInviteCode', () => {
  it('takes the code of an invite link or path, case kept', () => {
    expect(serverInviteCode(' https://chat.example.com/app/invite/aBc_-123/ ')).toBe('aBc_-123')
    expect(serverInviteCode('/app/invite/aBcDeFgH')).toBe('aBcDeFgH')
  })

  it('is empty for anything else', () => {
    for (const text of ['', 'K7QH-M3XP-9TWD', 'aBcDeFgH', '/app/invite/', '/app/invite/a/../../x', '/app/admin'])
      expect(serverInviteCode(text)).toBe('')
  })
})

describe('formatInviteCode', () => {
  it('groups by four with dashes and upper-cases', () => {
    expect(formatInviteCode('k7qhm3xp9twd')).toBe('K7QH-M3XP-9TWD')
  })

  it('adds the dash only once a fifth character exists', () => {
    expect(formatInviteCode('K7QH')).toBe('K7QH')
    expect(formatInviteCode('K7QHM')).toBe('K7QH-M')
    expect(formatInviteCode('K7QH-')).toBe('K7QH')
  })

  it('accepts pasted codes with dashes, spaces or stray characters', () => {
    expect(formatInviteCode(' k7qh m3xp-9twd ')).toBe('K7QH-M3XP-9TWD')
    expect(formatInviteCode('K7QH_M3XP.9TWD')).toBe('K7QH-M3XP-9TWD')
  })

  it('stops at twelve characters', () => {
    expect(formatInviteCode('K7QHM3XP9TWDEXTRA')).toBe('K7QH-M3XP-9TWD')
  })

  it('returns an empty string for nothing usable', () => {
    expect(formatInviteCode('')).toBe('')
    expect(formatInviteCode('--- ')).toBe('')
  })
})
