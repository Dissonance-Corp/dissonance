/**
 * My server rail: order and folders, kept per person on the server
 * (`GET/PUT /api/rail`) and pushed to my other devices as `rail_updated`
 * (useUserNotifications). A change shows at once; if saving fails, the last saved rail
 * comes back with a toast.
 */
import { useMemo } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { apiFetch, useServers } from '@/hooks/useServers'
import { arrange, type RailItem } from '@/lib/rail'
import { toast } from '@/stores/toastStore'
import i18n from '@/i18n'

export const RAIL_KEY = ['rail'] as const

type RailResponse = { items: RailItem[] }

export function useRail() {
  const qc = useQueryClient()
  const { data: servers = [] } = useServers()
  const { data } = useQuery<RailResponse>({
    queryKey: RAIL_KEY,
    queryFn: () => apiFetch<RailResponse>('/api/rail'),
    staleTime: 1000 * 30,
  })

  const ids = servers.map((s) => s.id)
  const idsKey = ids.join(',')
  // Until it loads, the servers as they come; servers joined or left since show at once.
  const items = useMemo(
    () => arrange(data?.items ?? ids.map((server) => ({ server })), ids),
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `ids` is described by `idsKey`
    [data, idsKey]
  )

  const mutation = useMutation({
    mutationFn: (next: RailItem[]) =>
      apiFetch<RailResponse>('/api/rail', {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ items: next }),
      }),
    onMutate: async (next) => {
      await qc.cancelQueries({ queryKey: RAIL_KEY })
      const previous = qc.getQueryData<RailResponse>(RAIL_KEY)
      qc.setQueryData<RailResponse>(RAIL_KEY, { items: next })
      return { previous }
    },
    onError: (_error, _next, context) => {
      qc.setQueryData(RAIL_KEY, context?.previous)
      toast.error(i18n.t('rail.saveFailed'))
    },
    onSuccess: (saved) => qc.setQueryData(RAIL_KEY, saved),
  })

  return { items, save: (next: RailItem[]) => mutation.mutate(next) }
}
