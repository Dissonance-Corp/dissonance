import { useQuery } from '@tanstack/react-query'
import { apiFetch } from '@/hooks/useServers'
import type { ServerPlan } from '@/lib/plans'

/**
 * A server's hosting plan, its limits and what it uses of each. `null` on an instance
 * that doesn't charge for hosting (there are no plans there).
 *
 * Read again every time it is asked for: the usage changes with every member, channel
 * and emoji.
 */
export function usePlan(serverId: string, enabled = true) {
  return useQuery<ServerPlan | null>({
    queryKey: ['servers', serverId, 'plan'],
    queryFn: async () => {
      // `apiFetch` hands back the whole body when `data` is null.
      const body = await apiFetch<ServerPlan | { data: null }>(`/api/servers/${serverId}/plan`)
      return 'plan' in body ? body : null
    },
    enabled: enabled && !!serverId,
    staleTime: 0,
  })
}
