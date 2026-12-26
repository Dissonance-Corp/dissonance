import type { QueryClient } from '@tanstack/react-query'

/** `server_changed` on `user:<id>`: a server I am in changed its channels, categories or roles. */
export interface ServerChangedPayload {
  serverId?: string
}

/**
 * Refreshes everything that shows a server's structure or what its members may do: the channel
 * list, the server detail (roles, who holds them, so permission checks in the UI follow), the
 * roles screen and the unread/voice activity. Without a server id it refreshes all servers.
 * React Query refetches only what is on screen; the rest is refetched when it is opened.
 */
export function refreshServer(queryClient: QueryClient, payload?: ServerChangedPayload) {
  const serverId = payload?.serverId
  const scoped = (name: string) => (serverId ? [name, serverId] : [name])

  queryClient.invalidateQueries({ queryKey: scoped('channels') })
  queryClient.invalidateQueries({ queryKey: scoped('server') })
  queryClient.invalidateQueries({ queryKey: scoped('roles') })
  queryClient.invalidateQueries({ queryKey: scoped('memberOverview') })
  queryClient.invalidateQueries({ queryKey: ['server-activity'] })

  // A server this tab doesn't list yet: I joined it on another device, and it enters the
  // list here too.
  const listed = serverId ? queryClient.getQueryData<{ id: string }[]>(['servers']) : undefined
  if (listed && !listed.some((s) => s.id === serverId)) {
    queryClient.invalidateQueries({ queryKey: ['servers'] })
  }
}

/** `server_removed` on `user:<id>`: I am no longer in a server. */
export interface ServerRemovedPayload {
  serverId?: string
  serverName?: string | null
  reason?: 'kicked' | 'banned' | 'left' | 'deleted' | string
}

/**
 * Forgets a server I am no longer in: the server list refetches and what was cached about the
 * server is dropped (it would only answer 403 now).
 */
export function forgetServer(queryClient: QueryClient, serverId: string) {
  for (const name of ['server', 'channels', 'roles', 'memberOverview']) {
    queryClient.removeQueries({ queryKey: [name, serverId] })
  }
  queryClient.invalidateQueries({ queryKey: ['servers'] })
  queryClient.invalidateQueries({ queryKey: ['server-activity'] })
}

/**
 * The notice for being removed, as an i18n key, or null when there is nothing to say (I left
 * on my own, from this or another device).
 */
export function removedNoticeKey(reason: ServerRemovedPayload['reason']): string | null {
  switch (reason) {
    case 'kicked':
      return 'serverRemoved.kicked'
    case 'banned':
      return 'serverRemoved.banned'
    case 'deleted':
      return 'serverRemoved.deleted'
    default:
      return null
  }
}

/** True when `pathname` shows `serverId` (its welcome page or one of its channels). */
export function isOnServer(pathname: string, serverId: string): boolean {
  const at = `/servers/${serverId}`
  const i = pathname.indexOf(at)
  if (i === -1) return false
  const next = pathname.charAt(i + at.length)
  return next === '' || next === '/'
}
