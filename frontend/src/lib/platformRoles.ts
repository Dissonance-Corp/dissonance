/**
 * The platform ladder, the same as the backend's `Dissonance.Accounts.PlatformRole` (and the
 * native app's `views/admin.rs`): owner > admin > staff > member. An account acts only on
 * accounts below it and only gives roles below its own. Owners are all equal, and nobody
 * becomes one through the app.
 */

export type PlatformRole = 'owner' | 'admin' | 'staff' | 'member'

export const PLATFORM_ROLES: PlatformRole[] = ['owner', 'admin', 'staff', 'member']

type Who = { id: string; role: string | null | undefined }

/** 0 for the owner … 3 for a member (anything unknown counts as a member). */
export function platformRank(role: string | null | undefined): number {
  const i = PLATFORM_ROLES.indexOf(role as PlatformRole)
  return i < 0 ? 3 : i
}

/** Owner, admin or staff: may open the admin panel. */
export function isTeam(role: string | null | undefined): boolean {
  return platformRank(role) <= 2
}

/** Owner or admin: power in every server, hidden entry, team log, sign-ups. */
export function isPlatformAdmin(role: string | null | undefined): boolean {
  return platformRank(role) <= 1
}

/** Whether `actor` may act on `target` (disconnect them): on the team, strictly above, not themselves. */
export function canActOn(actor: Who, target: Who): boolean {
  return actor.id !== target.id && isTeam(actor.role) && platformRank(actor.role) < platformRank(target.role)
}

/** The roles `actor` may give `target`, top to bottom, without the one they already have. */
export function assignableRoles(actor: Who, target: Who): PlatformRole[] {
  if (actor.id === target.id || !isPlatformAdmin(actor.role)) return []
  const mine = platformRank(actor.role)
  if (mine >= platformRank(target.role)) return []
  return PLATFORM_ROLES.filter((role) => role !== target.role && platformRank(role) > mine)
}
