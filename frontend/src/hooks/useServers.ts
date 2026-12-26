import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { planLimitCode, type PlanName } from '@/lib/plans'

export interface Server {
  id: string
  name: string
  description: string | null
  iconUrl: string | null
  /** Cover gradient, start and end colour ("#RRGGBB"); null = the default cover. */
  bannerFrom?: string | null
  bannerTo?: string | null
  ownerId: string
  createdAt?: string
  /** Text channel that receives welcome messages; null = "geral". */
  welcomeChannelId?: string | null
  /** In the server list: I'm a platform admin inside it without being seen. */
  hidden?: boolean
  /** Assisted moderation is on: members are told their messages are checked (`useAutoMod`). */
  autoModeration?: boolean
  /** People of other instances may join by invite, as guests (docs/federation.md section 7). */
  allowGuests?: boolean
  /** The hosting plan; null where hosting is not charged (docs/hosting-plans.md). */
  plan?: PlanName | null
  /** When the trial ends, for a server on trial. */
  trialEndsAt?: string | null
}

export interface Channel {
  id: string
  name: string
  type: 'text' | 'voice' | 'polls'
  topic: string | null
  position: number
  categoryId: string | null
  /** The server's "geral" channel: pinned to the top, never renamed or deleted. */
  isDefault?: boolean
  /** Text channels: seconds between two messages per person (0 or absent: off). */
  slowmodeSeconds?: number
}

export interface Category {
  id: string
  name: string
  position: number
  channels: Channel[]
}

export interface ServerRole {
  id: string
  name: string
  permissions: number
  /** 0 = top. The default role (@everyone) is always listed last. */
  position: number
  /** The default role, shown as @everyone: every member has it implicitly. */
  isDefault: boolean
  color?: string | null
  hoist?: boolean
}

export interface ServerMemberInfo {
  userId: string
  displayName: string
  avatarUrl: string | null
  /** Highest role, kept for older code. */
  role: { id: string; name: string } | null
  /** Every role the member holds (the default role is implicit and not listed). */
  roleIds?: string[]
  /** Color of the highest role that has one. */
  color?: string | null
  username?: string | null
  /** When they joined this server. */
  joinedAt?: string
  /** When their account was created. */
  accountCreatedAt?: string
  /** Silenced by a moderator in this server's calls. */
  voiceMuted?: boolean
  /** Timed out until then (null when not, or when it already ended): `lib/timeouts.ts`. */
  timedOutUntil?: string | null
  /** Pays for seats of this server without being its owner (docs/hosting-plans.md). */
  supporter?: boolean
}

/** Effective permissions, like the backend: @everyone plus every role the member holds. */
export function memberPermissions(server: Pick<ServerDetail, 'roles'>, member: ServerMemberInfo | undefined): number {
  const held = new Set(member?.roleIds ?? (member?.role ? [member.role.id] : []))
  return (server.roles ?? [])
    .filter((r) => r.isDefault || held.has(r.id))
    .reduce((perms, r) => perms | r.permissions, 0)
}

export interface ServerDetail extends Server {
  roles: ServerRole[]
  categories: Category[]
  channels: Channel[]
  members: ServerMemberInfo[]
  /** I'm a platform admin: every permission here, like the owner (and above them). */
  viewerIsPlatformAdmin?: boolean
}

export interface Invite {
  code: string
  maxUses: number | null
  uses: number
  expiresAt: string | null
  createdBy: string
}

// ── Servers ──────────────────────────────────────────────────────────────────

export async function apiFetch<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, { credentials: 'include', ...init })
  if (!res.ok) {
    const body = await res.json().catch(() => ({}))
    // A plan refusal keeps which limit and how many in the message (lib/plans.ts).
    const message = body.error === 'plan_limit' ? planLimitCode(body) : (body.error ?? `HTTP ${res.status}`)
    throw Object.assign(new Error(message), { status: res.status })
  }
  if (res.status === 204) return undefined as T
  return res.json().then((b) => b.data ?? b)
}

export function useServers() {
  return useQuery<Server[]>({
    queryKey: ['servers'],
    queryFn: () => apiFetch('/api/servers'),
    staleTime: 1000 * 30,
  })
}

export function useServerDetail(serverId: string | null) {
  return useQuery<ServerDetail>({
    queryKey: ['server', serverId],
    queryFn: () => apiFetch(`/api/servers/${serverId}`),
    enabled: !!serverId,
    staleTime: 1000 * 30,
  })
}

export function useCreateServer() {
  const qc = useQueryClient()
  return useMutation({
    // `trial`: start with the trial of the paid plan, where the instance offers one.
    mutationFn: (attrs: { name: string; description?: string; trial?: boolean }) =>
      apiFetch<Server>('/api/servers', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(attrs),
      }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['servers'] }),
  })
}

export function useJoinServer() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (code: string) =>
      apiFetch<Server>('/api/servers/join', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ code }),
      }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['servers'] }),
  })
}

export function useLeaveServer() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (serverId: string) =>
      apiFetch(`/api/servers/${serverId}/members/me`, { method: 'DELETE' }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['servers'] }),
  })
}

export function useDeleteServer() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (serverId: string) =>
      apiFetch(`/api/servers/${serverId}?confirm=true`, { method: 'DELETE' }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['servers'] }),
  })
}

/** Passes the server to another member (the owner, or a platform admin). */
export function useTransferServer() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, userId }: { serverId: string; userId: string }) =>
      apiFetch(`/api/servers/${serverId}/transfer`, { method: 'POST', body: JSON.stringify({ user_id: userId }) }),
    onSuccess: (_data, { serverId }) => {
      qc.invalidateQueries({ queryKey: ['servers'] })
      qc.invalidateQueries({ queryKey: ['server', serverId] })
    },
  })
}

export function useUpdateServer() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({
      serverId,
      attrs,
    }: {
      serverId: string
      attrs: {
        name?: string
        description?: string
        icon_url?: string | null
        banner_from?: string | null
        banner_to?: string | null
        welcome_channel_id?: string | null
        allow_guests?: boolean
      }
    }) =>
      apiFetch<Server>(`/api/servers/${serverId}`, {
        method: 'PATCH',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(attrs),
      }),
    onSuccess: (_data, { serverId }) => {
      qc.invalidateQueries({ queryKey: ['servers'] })
      qc.invalidateQueries({ queryKey: ['server', serverId] })
    },
  })
}

// ── Channels ─────────────────────────────────────────────────────────────────

export function useChannels(serverId: string | null) {
  return useQuery<Category[]>({
    queryKey: ['channels', serverId],
    queryFn: () => apiFetch(`/api/servers/${serverId}/channels`),
    enabled: !!serverId,
    staleTime: 1000 * 30,
  })
}

export function useCreateChannel() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, attrs }: { serverId: string; attrs: { name: string; type?: string; categoryId?: string; category_id?: string } }) =>
      apiFetch<Channel>(`/api/servers/${serverId}/channels`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          name: attrs.name,
          type: attrs.type ?? 'text',
          category_id: attrs.category_id ?? attrs.categoryId,
        }),
      }),
    onSuccess: (_data, { serverId }) => {
      qc.invalidateQueries({ queryKey: ['channels', serverId] })
      qc.invalidateQueries({ queryKey: ['server-activity'] })
    },
  })
}

/** Renames a channel and/or changes its topic (needs "manage channels"). */
export function useUpdateChannel() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, channelId, attrs }: { serverId: string; channelId: string; attrs: { name?: string; topic?: string | null; slowmode_seconds?: number } }) =>
      apiFetch<Channel>(`/api/servers/${serverId}/channels/${channelId}`, {
        method: 'PATCH',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(attrs),
      }),
    onSuccess: (_data, { serverId }) => {
      qc.invalidateQueries({ queryKey: ['channels', serverId] })
      qc.invalidateQueries({ queryKey: ['server', serverId] })
    },
  })
}

export function useDeleteChannel() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, channelId }: { serverId: string; channelId: string }) =>
      apiFetch(`/api/servers/${serverId}/channels/${channelId}`, { method: 'DELETE' }),
    onSuccess: (_data, { serverId }) => {
      qc.invalidateQueries({ queryKey: ['channels', serverId] })
      qc.invalidateQueries({ queryKey: ['server-activity'] })
    },
  })
}

// ── Invites ───────────────────────────────────────────────────────────────────

export function useInvites(serverId: string | null, enabled: boolean = true) {
  return useQuery<Invite[]>({
    queryKey: ['invites', serverId],
    queryFn: () => apiFetch(`/api/servers/${serverId}/invites`),
    enabled: !!serverId && enabled,
    staleTime: 1000 * 10,
    retry: false,
  })
}

export function useCreateInvite() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, opts }: { serverId: string; opts?: { maxUses?: number; expiresInHours?: number } }) =>
      apiFetch<Invite>(`/api/servers/${serverId}/invites`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(opts ?? {}),
      }),
    onSuccess: (_data, { serverId }) => qc.invalidateQueries({ queryKey: ['invites', serverId] }),
  })
}

export function useDeleteInvite() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, code }: { serverId: string; code: string }) =>
      apiFetch(`/api/servers/${serverId}/invites/${code}`, {
        method: 'DELETE',
      }),
    onSuccess: (_data, { serverId }) => qc.invalidateQueries({ queryKey: ['invites', serverId] }),
  })
}
