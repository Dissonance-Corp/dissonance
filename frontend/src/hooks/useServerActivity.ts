import { useEffect, useMemo } from 'react'
import { useQuery } from '@tanstack/react-query'
import { apiFetch, useServers } from '@/hooks/useServers'
import { useMessagingStore } from '@/stores/messagingStore'
import type { ServerActivity } from '@/lib/serverActivity'

/**
 * Voice channels and unread counts of every server the user belongs to.
 * The key includes the server ids, so joining/leaving a server refetches it.
 */
export function useServerActivity() {
  const { data: servers } = useServers()
  const key = useMemo(() => (servers ?? []).map((s) => s.id).sort().join(','), [servers])

  return useQuery<ServerActivity>({
    queryKey: ['server-activity', key],
    queryFn: () => apiFetch<ServerActivity>('/api/me/server-activity'),
    enabled: Boolean(servers),
    staleTime: Infinity,
  })
}

/**
 * Loads what was already unread (messages that arrived while the app was closed)
 * into the messaging store, which afterwards is kept live by the socket events.
 * The channel being viewed is skipped: it is being read right now.
 */
export function useSeedUnread() {
  const { data } = useServerActivity()

  useEffect(() => {
    if (!data) return
    const store = useMessagingStore.getState()
    for (const u of data.unread) {
      const isOpen = window.location.pathname.includes(`/channels/${u.channelId}`)
      store.registerChannel(u.channelId, u.serverId)
      store.setUnread(u.channelId, isOpen ? 0 : u.count)
    }
  }, [data])
}
