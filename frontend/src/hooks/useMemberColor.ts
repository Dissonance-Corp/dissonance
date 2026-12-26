import { useMemo } from 'react'
import { useParams } from 'react-router-dom'
import { useServerDetail } from '@/hooks/useServers'

/**
 * Display names of the members of the server being viewed, longest first, so a mention
 * like "@antonio wagner Sousa" is matched whole instead of stopping at the first space.
 * Empty outside a server (DMs).
 */
export function useMentionNames(): string[] {
  const { serverId } = useParams<{ serverId?: string }>()
  const { data: server } = useServerDetail(serverId ?? null)
  return useMemo(
    () => (server?.members ?? []).map((m) => m.displayName).filter(Boolean).sort((a, b) => b.length - a.length),
    [server?.members]
  )
}

/**
 * Name color of a member in the server being viewed (from their highest colored role),
 * or undefined outside a server (DMs) or when they have no colored role.
 * Reads the cached server detail, so it costs no extra request.
 */
export function useMemberColor(userId: string | null | undefined): string | undefined {
  const { serverId } = useParams<{ serverId?: string }>()
  const { data: server } = useServerDetail(serverId ?? null)
  if (!userId || !server) return undefined
  const id = userId.toLowerCase()
  return server.members?.find((m) => m.userId.toLowerCase() === id)?.color ?? undefined
}

/** Who a user is in the server being viewed: name and photo (who reacted, 9.4). */
export interface Reactor {
  userId: string
  name: string | null
  avatarUrl: string | null
}

/**
 * Turns user ids into the server's members (cached server detail, no request). Someone who
 * left the server has no name (`null`).
 */
export function useReactors(): (userIds: string[]) => Reactor[] {
  const { serverId } = useParams<{ serverId?: string }>()
  const { data: server } = useServerDetail(serverId ?? null)
  return useMemo(() => {
    const byId = new Map((server?.members ?? []).map((m) => [m.userId.toLowerCase(), m]))
    return (userIds: string[]) =>
      userIds.map((id) => {
        const m = byId.get(id.toLowerCase())
        return { userId: id, name: m?.displayName ?? null, avatarUrl: m?.avatarUrl ?? null }
      })
  }, [server?.members])
}
