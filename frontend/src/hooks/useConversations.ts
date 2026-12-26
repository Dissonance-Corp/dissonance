import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'

export interface ConversationRecipient {
  id: string
  username?: string | null
  displayName: string
  avatarUrl: string | null
  status: string | null
  /** Across instances: how the conversation names them, which is what the encryption
   *  engine knows them by (docs/federation.md 9.3). */
  person?: string
}

/** Someone in a conversation (same shape as the recipient). */
export type ConversationMember = ConversationRecipient

export interface ConversationLastMessage {
  id: string
  /** Null for a line about the group ("Ana added Bruno"). */
  content: string | null
  insertedAt: string
  authorId: string
  kind?: string
  /** End-to-end encrypted: `content` is not its text (the list asks the engine for it). */
  encrypted?: boolean
}

/** A conversation's end-to-end encryption, once someone turned it on (docs/e2ee.md). */
export interface ConversationE2ee {
  protocol: string
  generation: number
  group: string
  since: string | null
}

export interface Conversation {
  id: string
  insertedAt: string
  /** One-to-one, or a group of up to ten. */
  kind: 'direct' | 'group'
  /** A group's name; null when it has none (it is then called after its people). */
  name: string | null
  iconUrl: string | null
  /** A group's owner: the only one who removes other people. */
  ownerId: string | null
  /** Everyone in it, me included, who has been there longest first. */
  members: ConversationMember[]
  /** The other person of a one-to-one conversation; null for a group. */
  recipient: ConversationRecipient | null
  lastMessage: ConversationLastMessage | null
  /** When someone else last wrote in it (only in the list; absent on older servers). */
  lastReceivedAt?: string | null
  unreadCount?: number
  /** False in a one-to-one conversation when the two are no longer friends. */
  canSend?: boolean
  /** Null or absent: not encrypted. */
  e2ee?: ConversationE2ee | null
  /** With someone of another instance: encrypted from its first message (docs/federation.md 9.1). */
  e2eeRequired?: boolean
  /** The instance that hosts it, when it is not this one. */
  hub?: string | null
}

async function apiFetch<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, { credentials: 'include', ...init })
  if (!res.ok) {
    const body = await res.json().catch(() => ({}))
    throw Object.assign(new Error(body.error ?? `HTTP ${res.status}`), { status: res.status })
  }
  if (res.status === 204) return undefined as T
  return res.json()
}

const json = (method: string, body: unknown): RequestInit => ({
  method,
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify(body),
})

export function useConversations() {
  return useQuery<Conversation[]>({
    queryKey: ['conversations'],
    queryFn: async () => {
      // Groups come only when asked: apps from before groups read a list without them.
      const data = await apiFetch<{ data: Conversation[] }>('/api/dm?groups=true')
      return data.data
    },
    staleTime: 1000 * 15,
  })
}

export function useConversation(conversationId: string | undefined) {
  return useQuery<Conversation, Error & { status?: number }>({
    queryKey: ['conversations', conversationId],
    queryFn: async () => {
      const data = await apiFetch<{ data: Conversation }>(`/api/dm/${conversationId}`)
      return data.data
    },
    enabled: Boolean(conversationId),
    // Not a member (any more): asking again won't change that.
    retry: (count, error) => error.status !== 403 && error.status !== 404 && count < 2,
  })
}

/** One friend: opens the conversation with them. Two or more: creates a group. */
export type NewConversation = string | { userIds: string[]; name?: string }

export function useCreateConversation() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (target: NewConversation) =>
      apiFetch<{ data: Conversation }>('/api/dm', json('POST', typeof target === 'string' ? { userId: target } : target)),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['conversations'] })
    },
  })
}

/** A member renames the group or changes its icon (null clears). */
export function useUpdateGroup(conversationId: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (changes: { name?: string | null; iconUrl?: string | null }) =>
      apiFetch<{ data: Conversation }>(`/api/dm/${conversationId}`, json('PATCH', changes)),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ['conversations'] }),
  })
}

/** A member adds friends of theirs to the group. */
export function useAddGroupMembers(conversationId: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (userIds: string[]) => apiFetch<{ data: Conversation }>(`/api/dm/${conversationId}/members`, json('POST', { userIds })),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ['conversations'] }),
  })
}

/** The owner removes someone, or anyone leaves (their own id). */
export function useRemoveGroupMember(conversationId: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (userId: string) => apiFetch<void>(`/api/dm/${conversationId}/members/${userId}`, { method: 'DELETE' }),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ['conversations'] }),
  })
}
