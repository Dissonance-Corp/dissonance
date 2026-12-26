/**
 * The GIF picker's data (backend: `Dissonance.Gifs`): provider search and
 * trending (KLIPY or GIPHY, configured per server — or none), the user's
 * synced favorites and the GIFs already posted in a server.
 */

import i18n from '@/i18n'
import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { apiFetch } from '@/hooks/useServers'
import { parsePlanLimit, planLimitCode, planLimitMessage } from '@/lib/plans'

/** A GIF as every source returns it. `url` is what gets sent; `preview` is for the grid. */
export interface Gif {
  id?: string
  url: string
  preview: string
  width: number | null
  height: number | null
  title: string
}

export interface FavoriteGif extends Gif {
  id: string
}

export interface ServerGif extends Gif {
  author: string | null
  postedAt: string
}

export type GifProvider = 'klipy' | 'giphy' | null

export interface GifStatus {
  provider: GifProvider
  maxFavorites: number
  /** My searches today against my plan's limit; null when I have none (docs/hosting-plans.md). */
  dailySearches?: { max: number; used: number } | null
}

export function useGifStatus() {
  return useQuery<GifStatus>({
    queryKey: ['gifs', 'status'],
    queryFn: () => apiFetch('/api/gifs/status'),
    staleTime: 10 * 60_000,
  })
}

interface Page {
  data: Gif[]
  next: string | null
}

/** Trending (empty query) or a search, page after page. */
export function useGifBrowse(query: string, enabled: boolean) {
  const q = query.trim()
  const qc = useQueryClient()
  return useInfiniteQuery<Page>({
    queryKey: ['gifs', 'browse', q],
    enabled,
    initialPageParam: null as string | null,
    queryFn: async ({ pageParam }) => {
      const params = new URLSearchParams()
      if (q) params.set('q', q)
      if (pageParam) params.set('next', pageParam as string)
      const res = await fetch(`/api/gifs/${q ? 'search' : 'trending'}?${params}`, { credentials: 'include' })
      const body = await res.json().catch(() => ({}))
      // A search may have used one of the day's searches (or the last one).
      if (q) void qc.invalidateQueries({ queryKey: ['gifs', 'status'] })
      if (!res.ok) {
        const message = body.error === 'plan_limit' ? planLimitCode(body) : (body.error ?? `HTTP ${res.status}`)
        throw Object.assign(new Error(message), { status: res.status })
      }
      return { data: body.data ?? [], next: body.next ?? null }
    },
    getNextPageParam: (last) => last.next,
    staleTime: 5 * 60_000,
    retry: false,
  })
}

export function useGifFavorites() {
  return useQuery<FavoriteGif[]>({
    queryKey: ['gifs', 'favorites'],
    queryFn: () => apiFetch('/api/me/gifs/favorites'),
    staleTime: 60_000,
  })
}

export function useServerGifs(serverId: string | null, query: string, enabled: boolean) {
  const q = query.trim()
  return useQuery<ServerGif[]>({
    queryKey: ['gifs', 'server', serverId, q],
    queryFn: () => apiFetch(`/api/servers/${serverId}/gifs${q ? `?q=${encodeURIComponent(q)}` : ''}`),
    enabled: enabled && !!serverId,
    staleTime: 60_000,
  })
}

const json = { 'Content-Type': 'application/json' }

export function useAddFavoriteGif() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (gif: Pick<Gif, 'url' | 'preview' | 'width' | 'height' | 'title'>) =>
      apiFetch<FavoriteGif>('/api/me/gifs/favorites', { method: 'POST', headers: json, body: JSON.stringify(gif) }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['gifs', 'favorites'] }),
  })
}

export function useRemoveFavoriteGif() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (id: string) => apiFetch(`/api/me/gifs/favorites/${id}`, { method: 'DELETE' }),
    // Optimistic: the star goes out at once.
    onMutate: (id) => {
      qc.setQueryData<FavoriteGif[]>(['gifs', 'favorites'], (old) => old?.filter((f) => f.id !== id))
    },
    onSettled: () => qc.invalidateQueries({ queryKey: ['gifs', 'favorites'] }),
  })
}

/** Uploads an animated image with the attachments endpoint; returns its URL and size. */
export async function uploadGifFile(file: File): Promise<{ url: string; width: number | null; height: number | null }> {
  const form = new FormData()
  form.append('file', file)
  const res = await fetch('/api/upload', { method: 'POST', body: form, credentials: 'include' })
  const body = await res.json().catch(() => ({}))
  if (!res.ok || !body.attachment?.url) throw new Error(body.error ?? `HTTP ${res.status}`)
  return { url: body.attachment.url, width: body.attachment.width ?? null, height: body.attachment.height ?? null }
}

/** The text that goes in the message: the caption, then the GIF's link (rendered inline). */
export function gifMessage(url: string, caption: string): string {
  const text = caption.trim()
  return text ? `${text}\n${url}` : url
}

/** Human message for a GIF API error. */
export function gifErrorMessage(e: unknown): string {
  const code = e instanceof Error ? e.message : ''
  // The day's searches of my plan are used up.
  const refusal = parsePlanLimit(code)
  if (refusal) return planLimitMessage(refusal)
  switch (code) {
    case 'rate_limited':
      return i18n.t('gifError.rateLimited')
    case 'gif_provider_unavailable':
      return i18n.t('gifError.down')
    case 'favorite_limit':
      return i18n.t('gifError.favLimit')
    case 'already_favorite':
      return i18n.t('gifError.duplicate')
    case 'invalid_gif':
      return i18n.t('gifError.invalid')
    default:
      return i18n.t('common.tryAgainSentence')
  }
}
