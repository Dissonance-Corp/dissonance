import i18n from '@/i18n'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { apiFetch } from '@/hooks/useServers'
import type { Sticker } from '@/lib/sticker'

/** Stickers per server (`Dissonance.Stickers` on the backend). */

const json = { 'Content-Type': 'application/json' }

/** Every sticker the user can send: those of all their servers. */
export function useUsableStickers(enabled = true) {
  return useQuery<Sticker[]>({
    queryKey: ['stickers', 'me'],
    queryFn: () => apiFetch('/api/me/stickers'),
    enabled,
    staleTime: 60_000,
  })
}

/** One server's stickers (settings). */
export function useServerStickers(serverId: string | null) {
  return useQuery<Sticker[]>({
    queryKey: ['stickers', 'server', serverId],
    queryFn: () => apiFetch(`/api/servers/${serverId}/stickers`),
    enabled: !!serverId,
  })
}

/** Name and description of any sticker by id (public), for its tooltip in a message. */
export function useStickerInfo(id: string | null) {
  return useQuery<{ id: string; name: string; description: string | null }>({
    queryKey: ['stickers', 'info', id],
    queryFn: () => apiFetch(`/api/stickers/${id}/info`),
    enabled: !!id,
    staleTime: 10 * 60_000,
    retry: false,
  })
}

const refresh = (qc: ReturnType<typeof useQueryClient>) => qc.invalidateQueries({ queryKey: ['stickers'] })

interface StickerAttrs {
  name?: string
  description?: string | null
  emoji?: string | null
}

export function useCreateSticker() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, url, ...attrs }: { serverId: string; url: string } & StickerAttrs) =>
      apiFetch<Sticker>(`/api/servers/${serverId}/stickers`, {
        method: 'POST',
        headers: json,
        body: JSON.stringify({ url, ...attrs }),
      }),
    onSuccess: () => refresh(qc),
  })
}

export function useUpdateSticker() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, stickerId, ...attrs }: { serverId: string; stickerId: string } & StickerAttrs) =>
      apiFetch<Sticker>(`/api/servers/${serverId}/stickers/${stickerId}`, {
        method: 'PATCH',
        headers: json,
        body: JSON.stringify(attrs),
      }),
    onSuccess: () => refresh(qc),
  })
}

export function useDeleteSticker() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, stickerId }: { serverId: string; stickerId: string }) =>
      apiFetch(`/api/servers/${serverId}/stickers/${stickerId}`, { method: 'DELETE' }),
    onSuccess: () => refresh(qc),
  })
}

/** Human message for a sticker API error. */
export function stickerErrorMessage(e: unknown): string {
  switch (e instanceof Error ? e.message : '') {
    case 'sticker_limit':
      return i18n.t('stickerError.limit')
    case 'name_taken':
      return i18n.t('stickerError.taken')
    case 'invalid_sticker':
      return i18n.t('stickerError.invalid')
    case 'insufficient permissions':
      return i18n.t('stickerError.permission')
    default:
      return i18n.t('common.tryAgainSentence')
  }
}
