import i18n from '@/i18n'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { apiFetch } from '@/hooks/useServers'
import type { CustomEmoji } from '@/lib/emoji'

/** Custom emoji per server (`Dissonance.Emojis` on the backend). */

const json = { 'Content-Type': 'application/json' }

/** Every custom emoji the user can use: those of all their servers. */
export function useUsableEmojis(enabled = true) {
  return useQuery<CustomEmoji[]>({
    queryKey: ['emojis', 'me'],
    queryFn: () => apiFetch('/api/me/emojis'),
    enabled,
    staleTime: 60_000,
  })
}

/** One server's custom emoji (settings). */
export function useServerEmojis(serverId: string | null) {
  return useQuery<CustomEmoji[]>({
    queryKey: ['emojis', 'server', serverId],
    queryFn: () => apiFetch(`/api/servers/${serverId}/emojis`),
    enabled: !!serverId,
  })
}

const refresh = (qc: ReturnType<typeof useQueryClient>) => qc.invalidateQueries({ queryKey: ['emojis'] })

export function useCreateEmoji() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, name, url }: { serverId: string; name: string; url: string }) =>
      apiFetch<CustomEmoji>(`/api/servers/${serverId}/emojis`, { method: 'POST', headers: json, body: JSON.stringify({ name, url }) }),
    onSuccess: () => refresh(qc),
  })
}

export function useRenameEmoji() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, emojiId, name }: { serverId: string; emojiId: string; name: string }) =>
      apiFetch<CustomEmoji>(`/api/servers/${serverId}/emojis/${emojiId}`, { method: 'PATCH', headers: json, body: JSON.stringify({ name }) }),
    onSuccess: () => refresh(qc),
  })
}

export function useDeleteEmoji() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, emojiId }: { serverId: string; emojiId: string }) =>
      apiFetch(`/api/servers/${serverId}/emojis/${emojiId}`, { method: 'DELETE' }),
    onSuccess: () => refresh(qc),
  })
}

/** Uploads an image like an attachment; returns its `/uploads/...` URL. */
export async function uploadEmojiFile(file: File): Promise<string> {
  const form = new FormData()
  form.append('file', file)
  const res = await fetch('/api/upload', { method: 'POST', body: form, credentials: 'include' })
  const body = await res.json().catch(() => ({}))
  if (!res.ok || !body.attachment?.url) throw new Error(body.error ?? `HTTP ${res.status}`)
  return body.attachment.url as string
}

/** A name for an emoji from its file name: letters, digits and `_`, 2–32. */
export function emojiNameFromFile(fileName: string): string {
  const base = fileName.replace(/\.[^.]+$/, '').normalize('NFD').replace(/\p{M}/gu, '')
  const name = base.replace(/[^A-Za-z0-9_]+/g, '_').replace(/^_+|_+$/g, '').slice(0, 32)
  return name.length >= 2 ? name : 'emoji'
}

/** The backend's errors in Portuguese. */
export function emojiErrorMessage(error: unknown): string {
  const msg = error instanceof Error ? error.message : String(error)
  if (msg.includes('emoji_limit')) return i18n.t('emojiError.limit')
  if (msg.includes('name_taken')) return i18n.t('emojiError.taken')
  if (msg.includes('invalid_emoji')) return i18n.t('emojiError.invalid')
  if (msg.includes('permission')) return i18n.t('emojiError.permission')
  return i18n.t('emojiError.other')
}
