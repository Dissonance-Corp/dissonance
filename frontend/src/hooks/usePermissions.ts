import { useMemo } from 'react'
import { usePermissionStore, type FeatureKey, type PermissionUnlockNotice } from '@/stores/permissionStore'
import { hasPermission } from '@/lib/permissions'

/**
 * Returns the current effective permissions for the given server.
 */
export function useServerPermissions(serverId: string | null | undefined): number {
  return usePermissionStore((s) => (serverId ? s.serverPermissions[serverId] ?? 0 : 0))
}

/**
 * Reactively checks whether a specific permission bit is granted in the given server.
 */
export function useHasPermission(serverId: string | null | undefined, bit: number): boolean {
  const perms = useServerPermissions(serverId)
  return useMemo(() => hasPermission(perms, bit), [perms, bit])
}

/**
 * Reactively returns an active unlock notice for a specific feature on a server,
 * along with a dismiss callback.
 */
export function useFeatureNotice(
  serverId: string | null | undefined,
  featureKey: FeatureKey
): { notice: PermissionUnlockNotice | null; dismiss: () => void } {
  const notice = usePermissionStore((s) =>
    serverId ? s.unlockedNotices.find((n) => n.serverId === serverId && n.featureKey === featureKey) ?? null : null
  )
  const dismissNotice = usePermissionStore((s) => s.dismissNotice)

  const dismiss = useMemo(() => {
    return () => {
      if (notice) {
        dismissNotice(notice.id)
      }
    }
  }, [notice, dismissNotice])

  return { notice, dismiss }
}
