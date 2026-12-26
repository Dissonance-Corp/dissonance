import { describe, expect, it } from 'vitest'
import { assignableRoles, canActOn, isPlatformAdmin, isTeam, platformRank } from './platformRoles'

const owner = { id: 'o', role: 'owner' }
const admin = { id: 'a', role: 'admin' }
const admin2 = { id: 'a2', role: 'admin' }
const staff = { id: 's', role: 'staff' }
const staff2 = { id: 's2', role: 'staff' }
const member = { id: 'm', role: 'member' }

describe('platform ladder', () => {
  it('ranks the roles, unknown ones as members', () => {
    expect(['owner', 'admin', 'staff', 'member', 'king', undefined].map(platformRank)).toEqual([0, 1, 2, 3, 3, 3])
    expect(isTeam('staff')).toBe(true)
    expect(isTeam('member')).toBe(false)
    expect(isPlatformAdmin('staff')).toBe(false)
    expect(isPlatformAdmin('owner')).toBe(true)
  })

  it('owners give and take Admin, never Owner, and never touch another owner', () => {
    expect(assignableRoles(owner, member)).toEqual(['admin', 'staff'])
    expect(assignableRoles(owner, admin)).toEqual(['staff', 'member'])
    expect(assignableRoles(owner, owner)).toEqual([])
    expect(assignableRoles(owner, { id: 'o2', role: 'owner' })).toEqual([])
    expect(canActOn(owner, { id: 'o2', role: 'owner' })).toBe(false)
  })

  it('an admin gives and takes Staff, never on another admin or the owner', () => {
    expect(assignableRoles(admin, member)).toEqual(['staff'])
    expect(assignableRoles(admin, staff)).toEqual(['member'])
    expect(assignableRoles(admin, admin2)).toEqual([])
    expect(assignableRoles(admin, owner)).toEqual([])
  })

  it('staff change no roles', () => {
    expect(assignableRoles(staff, member)).toEqual([])
  })

  it('acts only on accounts below', () => {
    expect(canActOn(staff, member)).toBe(true)
    expect(canActOn(staff, staff2)).toBe(false)
    expect(canActOn(admin, admin2)).toBe(false)
    expect(canActOn(owner, admin)).toBe(true)
    expect(canActOn(owner, owner)).toBe(false)
    expect(canActOn(member, { id: 'x', role: 'member' })).toBe(false)
  })
})
