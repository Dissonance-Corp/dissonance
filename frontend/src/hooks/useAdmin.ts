import { useInfiniteQuery, useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import type { PlatformRole } from '@/lib/platformRoles'

export interface AdminUser {
  id: string
  email: string | null
  username?: string | null
  displayName: string
  avatarUrl: string | null
  role: PlatformRole
  /** Set while the account is suspended (it can't sign in). */
  suspendedAt?: string | null
  /** Two-factor sign-in is on (never the secret). */
  twoFactor?: boolean
  insertedAt: string
}

async function apiFetch<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, { credentials: 'include', ...init })
  if (!res.ok) {
    const body = await res.json().catch(() => ({}))
    throw Object.assign(new Error(body.error ?? `HTTP ${res.status}`), { status: res.status })
  }
  if (res.status === 204) return undefined as T
  return res.json().then((b) => b.data ?? b)
}

/** Users per page of the admin list; the next page loads as the list reaches its end. */
export const ADMIN_USERS_PAGE = 50

export interface AdminUsersPage {
  data: AdminUser[]
  nextCursor: string | null
  total: number
}

/** The admin's user list, newest first, a page at a time; `search` is matched on the server. */
export function useAdminUsers(search = '') {
  const q = search.trim()
  return useInfiniteQuery({
    queryKey: ['admin', 'users', q],
    initialPageParam: null as string | null,
    queryFn: async ({ pageParam }) => {
      const params = new URLSearchParams({ limit: String(ADMIN_USERS_PAGE) })
      if (pageParam) params.set('after', pageParam)
      if (q) params.set('q', q)
      const res = await fetch(`/api/admin/users?${params}`, { credentials: 'include' })
      if (!res.ok) {
        const body = await res.json().catch(() => ({}))
        throw Object.assign(new Error(body.error ?? `HTTP ${res.status}`), { status: res.status })
      }
      return (await res.json()) as AdminUsersPage
    },
    getNextPageParam: (last) => last.nextCursor ?? undefined,
    staleTime: 1000 * 15,
  })
}

/** Gives an account a platform role (lib/platformRoles). Giving "owner" hands over the post. */
export function useSetUserRole() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ userId, role }: { userId: string; role: PlatformRole }) =>
      apiFetch<{ id: string; role: PlatformRole }>(`/api/admin/users/${userId}/role`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ role }),
      }),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['admin', 'users'] })
      // A transfer changes my own role too.
      qc.invalidateQueries({ queryKey: ['currentUser'] })
    },
  })
}

export function useRevokeUserAccess() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (userId: string) =>
      apiFetch(`/api/admin/users/${userId}/access`, {
        method: 'DELETE',
      }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['admin', 'users'] }),
  })
}

/**
 * Turns two-factor sign-in off for someone who lost the phone and the backup codes. Admins
 * only; logged, and the person is e-mailed.
 */
export function useResetTwoFactor() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (userId: string) => apiFetch(`/api/admin/users/${userId}/2fa`, { method: 'DELETE' }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['admin', 'users'] }),
  })
}

/** Suspends an account (`suspended` true) or lifts the suspension. */
export function useSetSuspended() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ userId, suspended }: { userId: string; suspended: boolean }) =>
      apiFetch(`/api/admin/users/${userId}/suspend`, { method: suspended ? 'POST' : 'DELETE' }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['admin', 'users'] }),
  })
}

/** `enabled`: false for staff, who can't read it. */
export function useAllowedEmails(enabled = true) {
  return useQuery<string[]>({
    queryKey: ['admin', 'allowed-emails'],
    queryFn: () => apiFetch('/api/admin/allowed-emails'),
    staleTime: 1000 * 15,
    enabled,
  })
}

export function useAddAllowedEmail() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (email: string) =>
      apiFetch('/api/admin/allowed-emails', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ email }),
      }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['admin', 'allowed-emails'] }),
  })
}

export function useRemoveAllowedEmail() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (email: string) =>
      apiFetch(`/api/admin/allowed-emails/${encodeURIComponent(email)}`, {
        method: 'DELETE',
      }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['admin', 'allowed-emails'] }),
  })
}

export interface AccountInvitePerson {
  id: string
  displayName: string
  username: string | null
}

/** A sign-up invite code (single use unless the admin API was asked for more). */
export interface AccountInvite {
  id: string
  code: string
  maxUses: number
  uses: number
  expiresAt: string | null
  note: string | null
  insertedAt: string
  usedAt: string | null
  usedBy: AccountInvitePerson | null
  createdBy: AccountInvitePerson | null
  /** Only when an e-mail address was given: what happened to the message. */
  mail?: { status: 'accepted' } | { status: 'failed'; reason: string }
}

/** `enabled`: false for staff, who can't read them. */
export function useAccountInvites(enabled = true) {
  return useQuery<AccountInvite[]>({
    queryKey: ['admin', 'account-invites'],
    queryFn: () => apiFetch('/api/admin/account-invites'),
    staleTime: 1000 * 15,
    enabled,
  })
}

export function useCreateAccountInvite() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ note, email }: { note: string; email?: string }) =>
      apiFetch<AccountInvite>('/api/admin/account-invites', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ max_uses: 1, note: note || undefined, email: email || undefined }),
      }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['admin', 'account-invites'] }),
  })
}

export function useDeleteAccountInvite() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (id: string) => apiFetch(`/api/admin/account-invites/${id}`, { method: 'DELETE' }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['admin', 'account-invites'] }),
  })
}

/** A server in the admin search (any server, with or without me in it). */
export interface AdminServer {
  id: string
  name: string
  iconUrl: string | null
  owner: { id: string; displayName: string } | null
  /** Visible members (admins inside hidden don't count). */
  memberCount: number
  /** Am I in it: as a regular member, hidden, or not at all. */
  inside: 'member' | 'hidden' | null
  channels: { id: string; name: string; type: string; isDefault: boolean }[]
}

/** Servers whose name, or one of whose channels' names, contains `query` (all when blank). */
export function useAdminServers(query: string) {
  return useQuery<AdminServer[]>({
    queryKey: ['admin', 'servers', query],
    queryFn: () => apiFetch(`/api/admin/servers?q=${encodeURIComponent(query)}`),
    staleTime: 1000 * 10,
    placeholderData: (previous) => previous,
  })
}

/** Enter a server without being seen (no welcome, not in the member list). */
export function useEnterServerHidden() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (serverId: string) =>
      apiFetch<{ serverId: string; inside: 'member' | 'hidden' }>(`/api/admin/servers/${serverId}/enter`, { method: 'POST' }),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['admin', 'servers'] })
      qc.invalidateQueries({ queryKey: ['admin', 'logs'] })
      qc.invalidateQueries({ queryKey: ['servers'] })
    },
  })
}

/** Leave a server entered hidden. */
export function useLeaveServerHidden() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (serverId: string) => apiFetch(`/api/admin/servers/${serverId}/enter`, { method: 'DELETE' }),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['admin', 'servers'] })
      qc.invalidateQueries({ queryKey: ['admin', 'logs'] })
      qc.invalidateQueries({ queryKey: ['servers'] })
    },
  })
}

/** One thing an admin did (newest first from the API). */
export interface AdminLogEntry {
  id: string
  action: string
  targetType: string | null
  targetId: string | null
  metadata: Record<string, unknown>
  actor: AccountInvitePerson | null
  insertedAt: string
}

export function useAdminLogs() {
  return useQuery<AdminLogEntry[]>({
    queryKey: ['admin', 'logs'],
    queryFn: () => apiFetch('/api/admin/logs'),
    staleTime: 1000 * 15,
  })
}

/** A person in a report (null when their account is gone). */
export interface ReportPerson {
  id: string
  displayName: string | null
  username: string | null
}

/** A copied direct message, as it was when the report was made. */
export interface ReportedMessage {
  id: string
  authorId: string | null
  authorName: string | null
  content: string | null
  attachments: { url?: string | null; filename?: string | null }[]
  deleted: boolean
  editedAt: string | null
  insertedAt: string
  /** End-to-end encrypted: the server has no text of its own (docs/e2ee.md). */
  encrypted?: boolean
  /** Its text came from the reporter's app, not from the server. */
  provided?: boolean
}

/** A report of a direct message (backend `Dissonance.Reports`). */
export interface AdminReport {
  id: string
  status: 'open' | 'resolved'
  reason: string | null
  messageId: string
  conversationId: string | null
  reporter: ReportPerson | null
  reported: ReportPerson | null
  resolvedBy: ReportPerson | null
  resolvedAt: string | null
  insertedAt: string
  /** Only when one report is opened (and that opening is logged). */
  messages?: ReportedMessage[]
  /** Passed on by that instance's team (docs/federation.md section 11): no reporter here. */
  sourceDomain?: string | null
  /** Passed on to that instance's team, and when. */
  passedTo?: string | null
  passedAt?: string | null
  /** Where it can be passed on now (the reported person's instance), or null. */
  passOnTo?: string | null
}

export function useAdminReports(status: 'open' | 'resolved') {
  return useQuery<AdminReport[]>({
    queryKey: ['admin', 'reports', status],
    queryFn: () => apiFetch(`/api/admin/reports?status=${status}`),
    staleTime: 1000 * 15,
  })
}

/** One report with its copy of the conversation. Opening it is logged. */
export function useAdminReport(id: string | null) {
  return useQuery<AdminReport>({
    queryKey: ['admin', 'report', id],
    queryFn: () => apiFetch(`/api/admin/reports/${id}`),
    enabled: !!id,
    staleTime: Infinity,
  })
}

/** To the team of the reported person's instance (docs/federation.md section 11). Logged. */
export function usePassOnReport() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (id: string) => apiFetch<AdminReport>(`/api/admin/reports/${id}/pass-on`, { method: 'POST' }),
    onSuccess: (report) => {
      qc.setQueryData<AdminReport>(['admin', 'report', report.id], (old) => (old ? { ...old, ...report } : old))
      qc.invalidateQueries({ queryKey: ['admin', 'reports'] })
      qc.invalidateQueries({ queryKey: ['admin', 'logs'] })
    },
  })
}

export function useResolveReport() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (id: string) => apiFetch<AdminReport>(`/api/admin/reports/${id}/resolve`, { method: 'POST' }),
    onSuccess: (report) => {
      qc.setQueryData<AdminReport>(['admin', 'report', report.id], (old) => (old ? { ...old, ...report } : old))
      qc.invalidateQueries({ queryKey: ['admin', 'reports'] })
      qc.invalidateQueries({ queryKey: ['admin', 'logs'] })
    },
  })
}

// ---------------------------------------------------------------------------
// Federation (docs/federation.md): this instance's key and the instances it talks to
// ---------------------------------------------------------------------------

export type FederationMode = 'off' | 'allowlist' | 'open'

/** Another instance, as the team sees it. */
export interface FederationPeer {
  domain: string
  /** "allowed" (added by the team), "seen" (came by itself in open mode), "blocked", "paused". */
  status: 'allowed' | 'seen' | 'blocked' | 'paused'
  /** Why it is paused: "key_changed" (its key changed without a signature), or null. */
  pausedReason: string | null
  name: string | null
  software: { name?: string; version?: string; source?: string | null } | null
  /** Fingerprints of the keys this instance remembers for it. */
  fingerprints: string[]
  pinnedFingerprint: string | null
  lastSeenAt: string | null
  cardFetchedAt: string | null
  unreachableSince: string | null
  lastError: string | null
  /** Items waiting in the outbox for it. */
  pending: number
  addedAt: string
}

export interface FederationOverview {
  mode: FederationMode
  domain: string
  /** This instance's current key (null while federation is off). */
  key: { id: string; fingerprint: string; createdAt: string } | null
  peers: FederationPeer[]
}

/** The answer of a ping: whether the other instance accepted a signed request now. */
export interface FederationPing {
  ok: boolean
  status?: number
  error?: string | null
}

const FEDERATION_KEY = ['admin', 'federation']

export function useAdminFederation() {
  return useQuery<FederationOverview>({
    queryKey: FEDERATION_KEY,
    queryFn: () => apiFetch('/api/admin/federation'),
    staleTime: 1000 * 15,
  })
}

function jsonInit(method: string, body?: unknown): RequestInit {
  return {
    method,
    headers: body === undefined ? undefined : { 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  }
}

const peerPath = (domain: string) => `/api/admin/federation/peers/${encodeURIComponent(domain)}`

/** The team adds an instance (optionally with the fingerprint its team gave). */
export function useAddFederationPeer() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ domain, fingerprint }: { domain: string; fingerprint?: string }) =>
      apiFetch<{ peer: FederationPeer }>(
        '/api/admin/federation/peers',
        jsonInit('POST', { domain, fingerprint: fingerprint?.trim() || undefined }),
      ),
    onSuccess: () => qc.invalidateQueries({ queryKey: FEDERATION_KEY }),
  })
}

/** Allows, blocks or pauses an instance; or trusts the key it changed without a signature. */
export function useUpdateFederationPeer() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ domain, ...change }: { domain: string; status?: 'allowed' | 'blocked' | 'paused'; trustNewKey?: true }) =>
      apiFetch<{ peer: FederationPeer }>(peerPath(domain), jsonInit('PATCH', change)),
    onSuccess: () => qc.invalidateQueries({ queryKey: FEDERATION_KEY }),
  })
}

export function useRemoveFederationPeer() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (domain: string) => apiFetch<void>(peerPath(domain), { method: 'DELETE' }),
    onSuccess: () => qc.invalidateQueries({ queryKey: FEDERATION_KEY }),
  })
}

/** Sends a signed request to the instance now: tests the connection both ways. */
export function usePingFederationPeer() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (domain: string) => apiFetch<FederationPing>(`${peerPath(domain)}/ping`, { method: 'POST' }),
    onSettled: () => qc.invalidateQueries({ queryKey: FEDERATION_KEY }),
  })
}

/** Replaces this instance's key with a new one the old one signs. */
export function useRotateFederationKey() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: () => apiFetch<{ key: FederationOverview['key'] }>('/api/admin/federation/key/rotate', { method: 'POST' }),
    onSuccess: () => qc.invalidateQueries({ queryKey: FEDERATION_KEY }),
  })
}

// ---------------------------------------------------------------------------
// Possible attacks (backend Dissonance.Security, admins only)
// ---------------------------------------------------------------------------

/** "calm", "watch" or "attack": the last 5 minutes against the hour before them. */
export type SecurityStatus = 'calm' | 'watch' | 'attack'

/** One minute: every request, and what was refused or failed. `at`: Unix seconds. */
export interface SecurityMinute {
  at: number
  requests: number
  throttled: number
  loginFailed: number
  blocked: number
  refused: number
  socketRefused: number
}

export interface SecurityIp {
  ip: string
  requests: number
  /** Refusals and failures it caused. */
  bad: number
  blocked: boolean
}

export interface SecurityBlock {
  ip: string
  /** Null: until unblocked. */
  until: string | null
  reason: string
  blockedBy: string | null
  at: string
}

export interface SecurityOverview {
  status: SecurityStatus
  minutes: SecurityMinute[]
  topIps: SecurityIp[]
  server: { memoryMb: number; processes: number; runQueue: number; schedulers: number; online: number; uptimeSeconds: number }
  blocks: SecurityBlock[]
  /** The admin's own address (it can't be blocked from here). */
  myIp: string
}

/** How long a block may last, in minutes; null is until unblocked. */
export const BLOCK_DURATIONS: (number | null)[] = [60, 1440, 10080, null]

const SECURITY_KEY = ['admin', 'security']

export function useAdminSecurity() {
  return useQuery<SecurityOverview>({
    queryKey: SECURITY_KEY,
    queryFn: () => apiFetch('/api/admin/security'),
    refetchInterval: 10_000,
  })
}

export function useBlockIp() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (body: { ip: string; minutes: number | null; reason: string }) =>
      apiFetch<SecurityBlock>('/api/admin/security/blocks', jsonInit('POST', body)),
    onSuccess: () => qc.invalidateQueries({ queryKey: SECURITY_KEY }),
  })
}

export function useUnblockIp() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (ip: string) => apiFetch(`/api/admin/security/blocks/${encodeURIComponent(ip)}`, jsonInit('DELETE')),
    onSuccess: () => qc.invalidateQueries({ queryKey: SECURITY_KEY }),
  })
}
