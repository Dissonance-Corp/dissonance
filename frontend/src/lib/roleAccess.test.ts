import { describe, expect, it } from 'vitest'
import type { ServerDetail, ServerMemberInfo, ServerRole } from '@/hooks/useServers'
import { PERMISSIONS } from '@/lib/permissions'
import { hasOwnerPowers, removalBlockReason, roleAssignBlockReason, serverRoleAccess, voiceModerationBlockReason } from './roleAccess'

// Same cases as the backend's roles_test.exs ("hierarchy"): the screens only offer what the
// server accepts.
const role = (id: string, position: number, permissions: number, isDefault = false): ServerRole => ({
  id,
  name: id,
  position,
  permissions,
  isDefault,
})

const member = (userId: string, roleIds: string[]): ServerMemberInfo => ({
  userId,
  displayName: userId,
  avatarUrl: null,
  role: null,
  roleIds,
})

const ALL = Object.values(PERMISSIONS).reduce((a, b) => a | b, 0)

const roles = {
  owner: role('owner', 0, ALL),
  manager: role('manager', 1, PERMISSIONS.manageRoles),
  mod: role('mod', 2, PERMISSIONS.manageMembers | PERMISSIONS.deleteMessages),
  reader: role('reader', 3, 0),
  everyone: role('everyone', 99, PERMISSIONS.sendMessages, true),
}

const server = {
  id: 's1',
  name: 'Casa',
  ownerId: 'dono',
  roles: Object.values(roles),
  categories: [],
  channels: [],
  members: [
    member('dono', []),
    member('gil', ['manager']),
    member('gil2', ['manager']),
    member('ivo', []),
    member('mia', ['mod']),
  ],
} as unknown as ServerDetail

const find = (id: string) => server.members.find((m) => m.userId === id)!
const reason = (actor: string, r: ServerRole, target: string) =>
  roleAssignBlockReason(server, r, find(target), serverRoleAccess(server, actor), actor)

describe('roleAssignBlockReason', () => {
  it('a role with permissions I lack is refused, for anyone, me included', () => {
    expect(reason('gil', roles.mod, 'ivo')).not.toBeNull()
    expect(reason('gil', roles.mod, 'gil')).not.toBeNull()
  })

  it('a role with nothing more than mine is fine, for me and below', () => {
    expect(reason('gil', roles.reader, 'gil')).toBeNull()
    expect(reason('gil', roles.reader, 'ivo')).toBeNull()
  })

  it('nobody changes the roles of someone at or above them, nor the owner', () => {
    expect(reason('gil', roles.reader, 'gil2')).not.toBeNull()
    expect(reason('gil', roles.reader, 'dono')).not.toBeNull()
  })

  it('a role at or above mine is refused', () => {
    expect(reason('gil', roles.manager, 'ivo')).not.toBeNull()
    expect(reason('gil', roles.owner, 'ivo')).not.toBeNull()
  })

  it('the owner can change anyone but the default role', () => {
    expect(reason('dono', roles.mod, 'gil')).toBeNull()
    expect(reason('dono', roles.manager, 'gil2')).toBeNull()
    expect(reason('dono', roles.everyone, 'ivo')).not.toBeNull()
  })

  it('without "manage roles" nothing is offered', () => {
    expect(reason('mia', roles.reader, 'ivo')).not.toBeNull()
  })
})

describe('a platform admin', () => {
  // The server sends `viewerIsPlatformAdmin` to an admin; they aren't in the member list.
  const asAdmin = { ...server, viewerIsPlatformAdmin: true } as ServerDetail
  const access = serverRoleAccess(asAdmin, 'staff')

  it('has every permission and ranks above the owner', () => {
    expect(access.isOwner).toBe(true)
    expect(access.isPlatformAdmin).toBe(true)
    expect(access.myTopPosition).toBe(-2)
    expect(hasOwnerPowers(asAdmin, 'staff')).toBe(true)
    expect(hasOwnerPowers(server, 'staff')).toBe(false)
  })

  it('can act on the owner too (kick, silence, change their roles)', () => {
    expect(removalBlockReason(asAdmin, find('dono'), access, 'staff')).toBeNull()
    expect(voiceModerationBlockReason(asAdmin, find('dono'), access, 'staff', PERMISSIONS.muteMembers)).toBeNull()
    expect(roleAssignBlockReason(asAdmin, roles.owner, find('dono'), access, 'staff')).toBeNull()
  })

  it('without the flag, the owner stays out of reach as before', () => {
    const gil = serverRoleAccess(server, 'gil')
    expect(removalBlockReason(server, find('dono'), gil, 'gil')).not.toBeNull()
  })
})
