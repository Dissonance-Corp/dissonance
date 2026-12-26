import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { apiFetch } from '@/hooks/useServers'

/** A sound of a server's soundboard. */
/** Most sounds a server's soundboard holds (`Dissonance.Soundboard`; the list's `limit`). */
export const SOUNDBOARD_MAX = 100

export interface Sound {
  id: string
  name: string
  emoji: string | null
  url: string
  /** 0..1, chosen by whoever added it. */
  volume: number
  uploadedById: string | null
  /** Plays by everyone. */
  plays: number
  /** My plays and the last one, for "Recentes". */
  myPlays: number
  myLastPlayedAt: string | null
  createdAt: string
}

const json = { 'Content-Type': 'application/json' }

export function useSounds(serverId: string | null) {
  return useQuery<Sound[]>({
    queryKey: ['sounds', serverId],
    queryFn: () => apiFetch(`/api/servers/${serverId}/sounds`),
    enabled: !!serverId,
  })
}

export function useCreateSound() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({
      serverId,
      attrs,
    }: {
      serverId: string
      attrs: { name: string; emoji: string | null; url: string; volume: number }
    }) => apiFetch<Sound>(`/api/servers/${serverId}/sounds`, { method: 'POST', headers: json, body: JSON.stringify(attrs) }),
    onSuccess: (_data, { serverId }) => qc.invalidateQueries({ queryKey: ['sounds', serverId] }),
  })
}

export function useUpdateSound() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({
      serverId,
      soundId,
      attrs,
    }: {
      serverId: string
      soundId: string
      attrs: { name?: string; emoji?: string | null; volume?: number }
    }) =>
      apiFetch<Sound>(`/api/servers/${serverId}/sounds/${soundId}`, {
        method: 'PATCH',
        headers: json,
        body: JSON.stringify(attrs),
      }),
    onSuccess: (_data, { serverId }) => qc.invalidateQueries({ queryKey: ['sounds', serverId] }),
  })
}

export function useDeleteSound() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, soundId }: { serverId: string; soundId: string }) =>
      apiFetch(`/api/servers/${serverId}/sounds/${soundId}`, { method: 'DELETE' }),
    onSuccess: (_data, { serverId }) => qc.invalidateQueries({ queryKey: ['sounds', serverId] }),
  })
}

/** Uploads an audio file with the same endpoint as attachments; returns its URL. */
export async function uploadSoundFile(file: File): Promise<string> {
  const form = new FormData()
  form.append('file', file)
  const res = await fetch('/api/upload', { method: 'POST', body: form, credentials: 'include' })
  const body = await res.json().catch(() => ({}))
  if (!res.ok || !body.attachment?.url) throw new Error(body.error ?? `HTTP ${res.status}`)
  return body.attachment.url
}
