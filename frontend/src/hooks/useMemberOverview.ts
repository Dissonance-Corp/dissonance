import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { apiFetch } from '@/hooks/useServers'

/** Moderator view of one member (owner or "manage members"/"manage roles" only). */
export interface MemberOverview {
  messages: number
  /** Messages containing an http(s) link. */
  links: number
  /** Attachments sent. */
  media: number
  /** Effective permission bitmask. */
  permissions: number
  /** Invite used to join; null for the owner and members from before invites were tracked. */
  inviteCode: string | null
  invitedBy: { id: string; displayName: string; avatarUrl: string | null } | null
}

export function useMemberOverview(serverId: string, userId: string, enabled: boolean) {
  return useQuery<MemberOverview>({
    queryKey: ['memberOverview', serverId, userId],
    queryFn: () => apiFetch(`/api/servers/${serverId}/members/${userId}/overview`),
    enabled,
  })
}

/**
 * Kicks (`ban: false`) or bans a member, with an optional reason for the ban (shown in the
 * server's list of bans). Needs "manage members" and a higher role.
 */
export function useRemoveMember() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, userId, ban, reason }: { serverId: string; userId: string; ban: boolean; reason?: string }) =>
      ban
        ? apiFetch(`/api/servers/${serverId}/members/${userId}/ban`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(reason?.trim() ? { reason: reason.trim() } : {}),
          })
        : apiFetch(`/api/servers/${serverId}/members/${userId}`, { method: 'DELETE' }),
    onSuccess: (_data, { serverId, ban }) => {
      qc.invalidateQueries({ queryKey: ['server', serverId] })
      qc.invalidateQueries({ queryKey: ['roles', serverId] })
      if (ban) qc.invalidateQueries({ queryKey: ['bans', serverId] })
    },
  })
}

/** One entry of the server's list of bans. */
export interface ServerBan {
  userId: string
  displayName: string | null
  username: string | null
  avatarUrl: string | null
  reason: string | null
  bannedAt: string
  bannedBy: { id: string; displayName: string } | null
}

/** The server's bans, newest first (whoever can manage members). */
export function useBans(serverId: string, enabled: boolean) {
  return useQuery<ServerBan[]>({
    queryKey: ['bans', serverId],
    queryFn: () => apiFetch(`/api/servers/${serverId}/bans`),
    enabled,
  })
}

/** Lifts a ban: they can join again through an invite. */
export function useUnban() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, userId }: { serverId: string; userId: string }) =>
      apiFetch(`/api/servers/${serverId}/bans/${userId}`, { method: 'DELETE' }),
    onSuccess: (_data, { serverId }) => qc.invalidateQueries({ queryKey: ['bans', serverId] }),
  })
}

/**
 * Times a member out for `seconds` (`lib/timeouts.ts` TIMEOUT_OPTIONS) or lifts it with 0.
 * Same rank rules as kicking.
 */
export function useTimeoutMember() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, userId, seconds, reason }: { serverId: string; userId: string; seconds: number; reason?: string }) =>
      apiFetch(`/api/servers/${serverId}/members/${userId}/timeout`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(reason?.trim() ? { seconds, reason: reason.trim() } : { seconds }),
      }),
    onSuccess: (_data, { serverId }) => qc.invalidateQueries({ queryKey: ['server', serverId] }),
  })
}

/**
 * Silences a member in the server's calls for everyone (`muted: true`), or lets them speak
 * again. Needs "mute members" and a higher role. Lasts until lifted, even across calls.
 */
export function useSetVoiceMute() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, userId, muted }: { serverId: string; userId: string; muted: boolean }) =>
      apiFetch(`/api/servers/${serverId}/members/${userId}/voice-mute`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ muted }),
      }),
    onSuccess: (_data, { serverId }) => qc.invalidateQueries({ queryKey: ['server', serverId] }),
  })
}

/** Takes a member out of the server's call they are in. Needs "move members" and a higher role. */
export function useDisconnectFromVoice() {
  return useMutation({
    mutationFn: ({ serverId, userId }: { serverId: string; userId: string }) =>
      apiFetch(`/api/servers/${serverId}/members/${userId}/voice-disconnect`, { method: 'POST' }),
  })
}

/** Moves the member from the server's call they are in to another of its voice channels. */
export function moveMemberToVoice({ serverId, userId, channelId }: { serverId: string; userId: string; channelId: string }) {
  return apiFetch(`/api/servers/${serverId}/members/${userId}/voice-move`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ channel_id: channelId }),
  })
}

/** `moveMemberToVoice` as a mutation (the person menu shows it pending). */
export function useMoveToVoice() {
  return useMutation({ mutationFn: moveMemberToVoice })
}

/** One of the member's messages, as listed in the moderator view. */
export interface MemberMessage {
  id: string
  content: string | null
  channelId: string
  channelName: string
  editedAt: string | null
  insertedAt: string
  attachments: { id: string; url: string; filename: string; contentType: string }[]
  /** Its image links through this server (see `Message.images`). */
  images?: Record<string, string>
}

const MESSAGES_PAGE = 50

/** The member's messages in the server, newest first, 50 at a time; `search` filters by text. */
export function useMemberMessages(serverId: string, userId: string, search: string, enabled: boolean) {
  return useInfiniteQuery<MemberMessage[]>({
    queryKey: ['memberMessages', serverId, userId, search],
    queryFn: ({ pageParam }) => {
      const params = new URLSearchParams()
      if (pageParam) params.set('before', pageParam as string)
      if (search) params.set('q', search)
      const qs = params.toString()
      return apiFetch(`/api/servers/${serverId}/members/${userId}/messages${qs ? `?${qs}` : ''}`)
    },
    placeholderData: (previous) => previous,
    initialPageParam: null as string | null,
    getNextPageParam: (last) => (last.length < MESSAGES_PAGE ? undefined : last[last.length - 1].id),
    enabled,
  })
}
