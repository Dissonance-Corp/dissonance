import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { apiFetch, memberPermissions, type ServerDetail } from '@/hooks/useServers'
import { hasOwnerPowers } from '@/lib/roleAccess'
import { PERMISSIONS, hasPermission } from '@/lib/permissions'

/**
 * Assisted moderation of a server (backend `Dissonance.AutoMod`): its settings, and the
 * queue of messages it flagged for the moderators. Nothing is deleted or punished by itself.
 */
export interface AutoModSettings {
  enabled: boolean
  /** The owner's banned words and phrases. */
  words: string[]
  /** The Dissonance server has an Anthropic key: suspect messages are read by Claude. */
  aiAvailable: boolean
  /** Flags waiting for a moderator. */
  open: number
}

export type FlagCategory =
  | 'words' | 'scam' | 'spam' | 'mentions'
  | 'hate' | 'harassment' | 'threat' | 'sexual' | 'self_harm' | 'minors' | 'other' | 'unclassified'

export type FlagAction = 'dismiss' | 'delete' | 'timeout' | 'kick' | 'ban'

export interface ModFlag {
  id: string
  channelId: string
  channelName: string | null
  messageId: string | null
  author: { id: string; displayName: string; avatarUrl: string | null } | null
  /** The message as it was when flagged. */
  content: string
  /** The messages before it in the channel, oldest first. */
  context: { author: string; content: string }[]
  categories: FlagCategory[]
  severity: 'low' | 'medium' | 'high'
  /** Claude's one-sentence reason (none for the rules). */
  reason: string | null
  source: 'rules' | 'ai'
  status: 'open' | 'dismissed' | 'actioned'
  action: FlagAction | null
  reviewedBy: { id: string; displayName: string } | null
  reviewedAt: string | null
  createdAt: string
}

export function useAutoModSettings(serverId: string, enabled: boolean) {
  return useQuery<AutoModSettings>({
    queryKey: ['automod', serverId],
    queryFn: () => apiFetch(`/api/servers/${serverId}/automod`),
    enabled,
    staleTime: 60_000,
  })
}

export function useUpdateAutoMod() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, ...body }: { serverId: string; enabled?: boolean; words?: string[] }) =>
      apiFetch<AutoModSettings>(`/api/servers/${serverId}/automod`, {
        method: 'PATCH',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
      }),
    onSuccess: (data, { serverId }) => {
      qc.setQueryData(['automod', serverId], data)
      qc.invalidateQueries({ queryKey: ['server', serverId] })
    },
  })
}

export function useModFlags(serverId: string, status: 'open' | 'closed', enabled: boolean) {
  return useQuery<ModFlag[]>({
    queryKey: ['modFlags', serverId, status],
    queryFn: () => apiFetch(`/api/servers/${serverId}/automod/flags?status=${status}`),
    enabled,
  })
}

export function useResolveFlag() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, flagId, action }: { serverId: string; flagId: string; action: FlagAction }) =>
      apiFetch<ModFlag>(`/api/servers/${serverId}/automod/flags/${flagId}/resolve`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ action }),
      }),
    onSuccess: (_data, { serverId }) => {
      qc.invalidateQueries({ queryKey: ['modFlags', serverId] })
      qc.invalidateQueries({ queryKey: ['automod', serverId] })
    },
  })
}

/** What someone may do with assisted moderation in a server (the backend's rules). */
export interface AutoModAccess {
  /** Turn it on and edit the words ("Gerenciar servidor"). */
  canManage: boolean
  /** See and decide the queue (the owner, "Gerenciar membros" or "Apagar mensagens"). */
  canReview: boolean
  /** Delete the message ("Apagar mensagens"). */
  canDelete: boolean
  /** Time out, kick, ban ("Gerenciar membros"). */
  canModerateMembers: boolean
}

export function autoModAccess(server: ServerDetail, myUserId: string | undefined | null): AutoModAccess {
  const me = server.members?.find((m) => m.userId.toLowerCase() === myUserId?.toLowerCase())
  const perms = hasOwnerPowers(server, myUserId) ? ~0 : memberPermissions(server, me)
  const canDelete = hasPermission(perms, PERMISSIONS.deleteMessages)
  const canModerateMembers = hasPermission(perms, PERMISSIONS.manageMembers)
  return {
    canManage: hasPermission(perms, PERMISSIONS.manageServer),
    canReview: canDelete || canModerateMembers,
    canDelete,
    canModerateMembers,
  }
}
