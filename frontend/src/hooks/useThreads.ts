/**
 * Threads (backend Dissonance.Threads): a channel's threads, one thread, and the
 * changes (start, rename, archive, delete, follow). The thread's messages go through
 * `useChannel(threadId)`: a thread is a channel.
 */

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { apiFetch } from '@/hooks/useServers'
import type { ThreadSummary } from '@/stores/messagingStore'

const json = (method: string, body?: object): RequestInit => ({
  method,
  headers: { 'Content-Type': 'application/json' },
  ...(body ? { body: JSON.stringify(body) } : {}),
})

export function useChannelThreads(channelId: string | null) {
  return useQuery<ThreadSummary[]>({
    queryKey: ['threads', channelId],
    queryFn: () => apiFetch(`/api/channels/${channelId}/threads`),
    enabled: !!channelId,
  })
}

export function useThread(threadId: string | null) {
  return useQuery<ThreadSummary>({
    queryKey: ['thread', threadId],
    queryFn: () => apiFetch(`/api/threads/${threadId}`),
    enabled: !!threadId,
    retry: false,
  })
}

/** Refreshes what shows a thread after a change. */
function useRefresh() {
  const qc = useQueryClient()
  return (t: Pick<ThreadSummary, 'id' | 'parentChannelId'>) => {
    qc.invalidateQueries({ queryKey: ['threads', t.parentChannelId] })
    qc.invalidateQueries({ queryKey: ['thread', t.id] })
  }
}

export function useStartThread() {
  const refresh = useRefresh()
  return useMutation({
    mutationFn: ({ channelId, messageId, name }: { channelId: string; messageId: string; name: string }) =>
      apiFetch<ThreadSummary>(`/api/channels/${channelId}/messages/${messageId}/thread`, json('POST', { name })),
    onSuccess: refresh,
  })
}

export function useUpdateThread() {
  const refresh = useRefresh()
  return useMutation({
    mutationFn: ({ id, ...attrs }: { id: string; name?: string; archived?: boolean }) =>
      apiFetch<ThreadSummary>(`/api/threads/${id}`, json('PATCH', attrs)),
    onSuccess: refresh,
  })
}

export function useDeleteThread() {
  const refresh = useRefresh()
  return useMutation({
    mutationFn: (t: ThreadSummary) => apiFetch(`/api/threads/${t.id}`, { method: 'DELETE' }).then(() => t),
    onSuccess: refresh,
  })
}

export function useFollowThread() {
  const refresh = useRefresh()
  return useMutation({
    mutationFn: ({ id, follow }: { id: string; follow: boolean }) =>
      apiFetch<ThreadSummary>(`/api/threads/${id}/follow`, { method: follow ? 'PUT' : 'DELETE' }),
    onSuccess: refresh,
  })
}
