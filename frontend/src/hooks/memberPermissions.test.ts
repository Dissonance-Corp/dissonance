import { describe, it, expect } from 'vitest'
import { memberPermissions } from './useServers'

const roles = [
  { id: 'mod', name: 'Moderator', permissions: 0b100, position: 0, isDefault: false },
  { id: 'dj', name: 'Musico', permissions: 0b10, position: 1, isDefault: false },
  { id: 'all', name: 'Member', permissions: 0b100000, position: 2, isDefault: true },
]
const member = (roleIds?: string[], role: { id: string; name: string } | null = null) => ({
  userId: 'u', displayName: 'U', avatarUrl: null, role, roleIds,
})

describe('memberPermissions', () => {
  it('adds @everyone to every role the member holds', () => {
    expect(memberPermissions({ roles }, member(['mod', 'dj']))).toBe(0b100110)
  })

  it('gives only @everyone to members without roles', () => {
    expect(memberPermissions({ roles }, member([]))).toBe(0b100000)
  })

  it('falls back to the single role from older servers', () => {
    expect(memberPermissions({ roles }, member(undefined, { id: 'dj', name: 'Musico' }))).toBe(0b100010)
  })
})
