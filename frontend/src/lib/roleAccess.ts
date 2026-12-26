/**
 * Who may do what in a server's settings (mirrors the backend's rules).
 * Kept out of the component files so they only export components (fast refresh).
 */

import type { RoleWithCount } from '@/hooks/useRoles'
import { memberPermissions, type ServerDetail, type ServerMemberInfo } from '@/hooks/useServers'
import { PERMISSIONS, hasPermission } from '@/lib/permissions'
import i18n from '@/i18n'

/** Whether I have the owner's powers in `server`: its owner, or a platform admin. */
export function hasOwnerPowers(server: Pick<ServerDetail, 'ownerId' | 'viewerIsPlatformAdmin'>, myUserId: string | undefined | null) {
  return server.viewerIsPlatformAdmin === true || (!!myUserId && myUserId.toLowerCase() === server.ownerId.toLowerCase())
}

export interface RoleAccess {
  /** The owner's powers: the owner, or a platform admin. */
  isOwner: boolean
  /** A platform admin: above the owner too (can act on them). */
  isPlatformAdmin: boolean
  canManageRoles: boolean
  /** My effective permissions in this server. */
  myPermissions: number
  /** Position of my highest role: -2 for a platform admin, -1 for the owner, null when I hold none. */
  myTopPosition: number | null
}

/** Same rule as the backend: @everyone needs "manage roles"; other roles must sit below my highest. */
export function canEditRole(role: Pick<RoleWithCount, 'isDefault' | 'position'>, access: RoleAccess) {
  if (!access.canManageRoles) return false
  if (role.isDefault) return true
  return access.myTopPosition !== null && access.myTopPosition < role.position
}

/**
 * Why I can't give `role` to (or take it from) `member`: null when I can. Same three checks as
 * the backend (`require_assignable`): the role sits below my highest; it carries no permission
 * I lack; and the member is me or ranks below me (nobody changes the owner's roles).
 */
export function roleAssignBlockReason(
  server: ServerDetail,
  role: Pick<RoleWithCount, 'isDefault' | 'position' | 'permissions'>,
  member: Pick<ServerMemberInfo, 'userId' | 'roleIds'>,
  access: RoleAccess,
  myUserId: string | undefined | null
): string | null {
  if (role.isDefault || !canEditRole(role, access)) return i18n.t('serverSettings.roles.aboveYoursLong')
  if (!access.isOwner && ((role.permissions ?? 0) & ~access.myPermissions) !== 0) return i18n.t('access.roleHasMore')
  if (member.userId.toLowerCase() === myUserId?.toLowerCase()) return null
  if (isTheOwner(server, member) && !access.isPlatformAdmin) return i18n.t('access.ownerRoles')
  return rankBlockReason(server, member, access)
}

/** Whether `access` may open the moderator view. */
export function canViewModeration(access: RoleAccess) {
  return (
    access.isOwner ||
    hasPermission(access.myPermissions, PERMISSIONS.manageMembers) ||
    hasPermission(access.myPermissions, PERMISSIONS.manageRoles)
  )
}

/**
 * My access in `server` (same rules as the backend): owner, permissions and highest role. A
 * platform admin has every permission and ranks above the owner.
 */
export function serverRoleAccess(server: ServerDetail, myUserId: string | undefined | null): RoleAccess {
  const me = myUserId?.toLowerCase()
  const isPlatformAdmin = server.viewerIsPlatformAdmin === true
  const isOwner = isPlatformAdmin || (!!me && me === server.ownerId.toLowerCase())
  const member = server.members?.find((m) => m.userId.toLowerCase() === me)
  const myPermissions = isOwner ? ~0 : memberPermissions(server, member)
  const myRoleIds = member?.roleIds ?? (member?.role ? [member.role.id] : [])
  const myPositions = (server.roles ?? []).filter((r) => myRoleIds.includes(r.id)).map((r) => r.position)
  return {
    isOwner,
    isPlatformAdmin,
    canManageRoles: hasPermission(myPermissions, PERMISSIONS.manageRoles),
    myPermissions,
    myTopPosition: isPlatformAdmin ? -2 : isOwner ? -1 : myPositions.length ? Math.min(...myPositions) : null,
  }
}

function isTheOwner(server: Pick<ServerDetail, 'ownerId'>, member: Pick<ServerMemberInfo, 'userId'>) {
  return member.userId.toLowerCase() === server.ownerId.toLowerCase()
}

/**
 * Why I can't kick or ban `member` (null when I can). Same rule as the backend: "manage members"
 * and a role strictly above the target's highest; nobody removes the owner or themselves.
 */
export function removalBlockReason(
  server: ServerDetail,
  member: Pick<ServerMemberInfo, 'userId' | 'roleIds'>,
  access: RoleAccess,
  myUserId: string | undefined | null
): string | null {
  if (member.userId.toLowerCase() === myUserId?.toLowerCase()) return i18n.t('access.self')
  if (isTheOwner(server, member) && !access.isPlatformAdmin) return i18n.t('access.ownerRemove')
  const canManageMembers = access.isOwner || hasPermission(access.myPermissions, PERMISSIONS.manageMembers)
  if (!canManageMembers) return i18n.t('access.needManageMembers')
  return rankBlockReason(server, member, access)
}

/**
 * Why I can't silence or disconnect `member` in the server's calls (null when I can). Same rule
 * as kick and ban, each with its own permission.
 */
export function voiceModerationBlockReason(
  server: ServerDetail,
  member: Pick<ServerMemberInfo, 'userId' | 'roleIds'>,
  access: RoleAccess,
  myUserId: string | undefined | null,
  permission: number
): string | null {
  if (member.userId.toLowerCase() === myUserId?.toLowerCase()) return i18n.t('access.self')
  if (isTheOwner(server, member) && !access.isPlatformAdmin) return i18n.t('access.ownerModerate')
  if (!access.isOwner && !hasPermission(access.myPermissions, permission)) {
    return permission === PERMISSIONS.muteMembers
      ? i18n.t('access.needMute')
      : i18n.t('access.needMove')
  }
  return rankBlockReason(server, member, access)
}

/** Whether `access` may silence or disconnect people in the server's calls. */
export function canModerateVoice(access: RoleAccess) {
  return (
    access.isOwner ||
    hasPermission(access.myPermissions, PERMISSIONS.muteMembers) ||
    hasPermission(access.myPermissions, PERMISSIONS.moveMembers)
  )
}

// My highest role must sit strictly above the target's.
function rankBlockReason(
  server: ServerDetail,
  member: Pick<ServerMemberInfo, 'roleIds'>,
  access: RoleAccess
): string | null {
  const targetTop = Math.min(
    ...(server.roles ?? []).filter((r) => !r.isDefault && (member.roleIds ?? []).includes(r.id)).map((r) => r.position)
  )
  const myRank = access.myTopPosition ?? Infinity
  return myRank < targetTop ? null : i18n.t('access.rank')
}
