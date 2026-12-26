/**
 * GifPicker — the composer's GIF key and its panel. Three sources in tabs:
 * - Favoritos: the user's starred GIFs, synced with the desktop app; upload
 *   your own animated image straight into it.
 * - Tendências / busca: the server's GIF provider (KLIPY or GIPHY), only when
 *   the admin configured one (`/api/gifs/status`).
 * - Do servidor: GIFs already posted in this server, searchable by what was
 *   said with them.
 * A click sends the GIF; the pencil stages it with a caption first; the star
 * keeps it in the favorites.
 */

import { useTranslation } from 'react-i18next'
import { useEffect, useMemo, useRef, useState } from 'react'
import * as Popover from '@radix-ui/react-popover'
import { useParams } from 'react-router-dom'
import { Flame, ImagePlus, Loader2, PencilLine, Search, SendHorizontal, Server, Star, X } from 'lucide-react'
import { COMPOSER_KEY } from './composerKey'
import {
  gifErrorMessage,
  gifMessage,
  uploadGifFile,
  useAddFavoriteGif,
  useGifBrowse,
  useGifFavorites,
  useGifStatus,
  useRemoveFavoriteGif,
  useServerGifs,
  type Gif,
} from '@/hooks/useGifs'
import { toast } from '@/stores/toastStore'

type Tab = 'favorites' | 'trending' | 'server'

const PANEL =
  'z-50 rounded-xl border border-border bg-bg-primary p-3 shadow-2xl animate-in fade-in zoom-in-95 duration-150'

interface Props {
  /** Sends a message; the GIF goes in as a link (rendered inline). */
  onSelectGif: (content: string) => void
  disabled?: boolean
  /** Opened from outside (`/giphy`): the panel's state, and the search it starts with. */
  open?: boolean
  onOpenChange?: (open: boolean) => void
  initialSearch?: string
}

export function GifPicker({ onSelectGif, disabled = false, open: openProp, onOpenChange, initialSearch = '' }: Props) {
  const { t } = useTranslation()
  const [openState, setOpenState] = useState(false)
  const open = openProp ?? openState
  const setOpen = (o: boolean) => {
    setOpenState(o)
    onOpenChange?.(o)
  }
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button
          type="button"
          disabled={disabled}
          title="GIFs"
          aria-label={t('gif.insert')}
          className={`${COMPOSER_KEY} text-[11px] font-extrabold`}
        >
          GIF
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content side="top" align="end" sideOffset={8} collisionPadding={8} className={PANEL}>
          <GifPanel
            initialSearch={initialSearch}
            onSend={(content) => {
              onSelectGif(content)
              setOpen(false)
            }}
          />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}

export function GifPanel({ onSend, initialSearch = '' }: { onSend: (content: string) => void; initialSearch?: string }) {
  const { t } = useTranslation()
  const { serverId } = useParams<{ serverId?: string }>()
  const { data: status } = useGifStatus()
  const provider = status?.provider ?? null
  const [tab, setTab] = useState<Tab | null>(null)
  // Before the status arrives, and when there is no provider, start on the favorites.
  const current: Tab = tab ?? (provider ? 'trending' : 'favorites')
  const [search, setSearch] = useState(initialSearch)
  const [debounced, setDebounced] = useState(initialSearch)
  const [staged, setStaged] = useState<Gif | null>(null)
  const [caption, setCaption] = useState('')

  useEffect(() => {
    const t = setTimeout(() => setDebounced(search), 300)
    return () => clearTimeout(t)
  }, [search])

  const favorites = useGifFavorites()
  const favByUrl = useMemo(() => new Map((favorites.data ?? []).map((f) => [f.url, f.id])), [favorites.data])
  const browse = useGifBrowse(debounced, current === 'trending' && !!provider)
  const server = useServerGifs(serverId ?? null, debounced, current === 'server')
  const addFav = useAddFavoriteGif()
  const removeFav = useRemoveFavoriteGif()

  const tabs: { id: Tab; label: string; icon: typeof Star }[] = [
    { id: 'favorites', label: t('gif.tab.favorites'), icon: Star },
    ...(provider ? [{ id: 'trending' as Tab, label: t(debounced.trim() ? 'gif.tab.search' : 'gif.tab.trending'), icon: Flame }] : []),
    ...(serverId ? [{ id: 'server' as Tab, label: t('gif.tab.server'), icon: Server }] : []),
  ]

  // KLIPY asks for its name as the search placeholder.
  const placeholder =
    current === 'trending'
      ? provider === 'klipy'
        ? 'Search KLIPY'
        : t('gif.search')
      : current === 'server'
        ? t('gif.searchServer')
        : t('gif.searchFavorites')

  const items: Gif[] = useMemo(() => {
    const q = debounced.trim().toLowerCase()
    if (current === 'favorites') {
      const all = favorites.data ?? []
      return q ? all.filter((f) => f.title.toLowerCase().includes(q)) : all
    }
    if (current === 'server') return server.data ?? []
    return browse.data?.pages.flatMap((p) => p.data) ?? []
  }, [current, debounced, favorites.data, server.data, browse.data])

  const loading =
    current === 'favorites' ? favorites.isLoading : current === 'server' ? server.isLoading : browse.isLoading
  const error = current === 'trending' ? browse.error : current === 'server' ? server.error : favorites.error

  async function toggleFavorite(gif: Gif) {
    const id = favByUrl.get(gif.url)
    try {
      if (id) await removeFav.mutateAsync(id)
      else
        await addFav.mutateAsync({
          url: gif.url,
          preview: gif.preview,
          width: gif.width,
          height: gif.height,
          title: gif.title?.slice(0, 200) ?? '',
        })
    } catch (e) {
      toast.error(t('gif.favFailed'), gifErrorMessage(e))
    }
  }

  function send(gif: Gif, withCaption = '') {
    onSend(gifMessage(gif.url, withCaption))
  }

  // Infinite scroll for the provider's pages.
  function onScroll(e: React.UIEvent<HTMLDivElement>) {
    const el = e.currentTarget
    if (current !== 'trending' || !browse.hasNextPage || browse.isFetchingNextPage) return
    if (el.scrollTop + el.clientHeight > el.scrollHeight - 300) void browse.fetchNextPage()
  }

  return (
    <div className="flex w-[440px] max-w-[calc(100vw-1rem)] flex-col gap-2">
      <label className="flex h-9 items-center gap-2 rounded-lg border border-line bg-bg-rail px-2.5 focus-within:border-brand">
        <Search size={14} className="shrink-0 text-text-muted" />
        <input
          autoFocus
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder={placeholder}
          aria-label={placeholder}
          className="min-w-0 flex-1 bg-transparent text-[13px] text-text-primary placeholder-text-muted outline-none"
        />
        {search && (
          <button type="button" onClick={() => setSearch('')} aria-label={t('common.clearSearch')} className="text-text-muted hover:text-white cursor-pointer">
            <X size={14} />
          </button>
        )}
      </label>

      {tabs.length > 1 && (
        <div role="tablist" className="grid gap-1 rounded-lg bg-bg-rail p-1" style={{ gridTemplateColumns: `repeat(${tabs.length}, 1fr)` }}>
          {tabs.map((t) => (
            <button
              key={t.id}
              type="button"
              role="tab"
              aria-selected={current === t.id}
              onClick={() => setTab(t.id)}
              className={`flex h-7 items-center justify-center gap-1.5 rounded-md text-xs font-semibold transition-colors cursor-pointer ${
                current === t.id ? 'bg-brand text-white' : 'text-text-secondary hover:bg-bg-surface hover:text-white'
              }`}
            >
              <t.icon size={13} />
              {t.label}
            </button>
          ))}
        </div>
      )}

      <div onScroll={onScroll} className="h-[340px] overflow-y-auto pr-1">
        {current === 'favorites' && !debounced.trim() && <UploadTile />}
        {loading && (
          <div className="flex h-40 items-center justify-center text-text-muted">
            <Loader2 size={20} className="animate-spin" />
          </div>
        )}
        {!loading && error && <p className="px-2 py-10 text-center text-xs text-text-secondary">{gifErrorMessage(error)}</p>}
        {!loading && !error && items.length === 0 && <Empty tab={current} searching={!!debounced.trim()} />}
        <div className="columns-2 gap-1.5 [column-fill:_balance]">
          {items.map((gif) => (
            <GifTile
              key={gif.url}
              gif={gif}
              favorite={favByUrl.has(gif.url)}
              subtitle={'author' in gif && gif.author ? `${gif.author}${gif.title ? ` · ${gif.title}` : ''}` : gif.title}
              onSend={() => send(gif)}
              onCaption={() => {
                setStaged(gif)
                setCaption('')
              }}
              onToggleFavorite={() => void toggleFavorite(gif)}
            />
          ))}
        </div>
        {current === 'trending' && browse.isFetchingNextPage && (
          <div className="flex justify-center py-3 text-text-muted">
            <Loader2 size={16} className="animate-spin" />
          </div>
        )}
      </div>

      {/* My searches today, where my plan limits them (docs/hosting-plans.md). */}
      {current === 'trending' && status?.dailySearches && (
        <p className="text-center text-[11px] text-text-muted">
          {t('gif.searchesLeft', {
            left: Math.max(0, status.dailySearches.max - status.dailySearches.used),
            max: status.dailySearches.max,
          })}
        </p>
      )}

      {staged ? (
        <form
          onSubmit={(e) => {
            e.preventDefault()
            send(staged, caption)
          }}
          className="flex items-center gap-2 rounded-lg border border-brand/60 bg-bg-rail p-1.5"
        >
          <img src={staged.preview} alt="" className="size-10 shrink-0 rounded object-cover" />
          <input
            autoFocus
            value={caption}
            onChange={(e) => setCaption(e.target.value)}
            onKeyDown={(e) => e.key === 'Escape' && (e.stopPropagation(), setStaged(null))}
            maxLength={500}
            placeholder={t('gif.captionPlaceholder')}
            aria-label={t('gif.captionAria')}
            className="min-w-0 flex-1 bg-transparent text-[13px] text-text-primary placeholder-text-muted outline-none"
          />
          <button type="button" onClick={() => setStaged(null)} aria-label={t('common.cancel')} className="p-1 text-text-muted hover:text-white cursor-pointer">
            <X size={15} />
          </button>
          <button type="submit" aria-label={t('gif.sendWithCaptionAria')} className="flex h-8 items-center gap-1.5 rounded-md bg-brand px-3 text-xs font-bold text-white hover:bg-brand-hover cursor-pointer">
            <SendHorizontal size={14} />
            {t('gif.send')}
          </button>
        </form>
      ) : (
        current === 'trending' &&
        provider && (
          <p className="text-right text-[10px] font-semibold uppercase tracking-wider text-text-muted">
            Powered by {provider === 'klipy' ? 'KLIPY' : 'GIPHY'}
          </p>
        )
      )}
    </div>
  )
}

/** One GIF: click sends; on hover, the pencil (caption) and the star. */
function GifTile({
  gif,
  favorite,
  subtitle,
  onSend,
  onCaption,
  onToggleFavorite,
}: {
  gif: Gif
  favorite: boolean
  subtitle: string
  onSend: () => void
  onCaption: () => void
  onToggleFavorite: () => void
}) {
  const { t } = useTranslation()
  const ratio = gif.width && gif.height ? gif.height / gif.width : 0.75
  return (
    <div className="group relative mb-1.5 break-inside-avoid overflow-hidden rounded-lg bg-bg-rail" style={{ aspectRatio: `1 / ${ratio}` }}>
      <button type="button" onClick={onSend} title={subtitle || undefined} aria-label={t('gif.sendNamed', { name: subtitle })} className="block size-full cursor-pointer">
        <img src={gif.preview} alt={subtitle} loading="lazy" className="size-full object-cover" />
      </button>
      <div className="pointer-events-none absolute inset-0 rounded-lg ring-2 ring-inset ring-transparent transition-colors group-hover:ring-brand" />
      <div className="absolute right-1 top-1 flex gap-1 opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
        <button
          type="button"
          onClick={onCaption}
          title={t('gif.sendWithCaption')}
          aria-label={t('gif.sendWithCaption')}
          className="flex size-7 items-center justify-center rounded-md bg-black/60 text-white hover:bg-black/80 cursor-pointer"
        >
          <PencilLine size={14} />
        </button>
        <button
          type="button"
          onClick={onToggleFavorite}
          title={t(favorite ? 'gif.unfavorite' : 'gif.favorite')}
          aria-label={t(favorite ? 'gif.unfavorite' : 'gif.favorite')}
          aria-pressed={favorite}
          className="flex size-7 items-center justify-center rounded-md bg-black/60 hover:bg-black/80 cursor-pointer"
        >
          <Star size={14} className={favorite ? 'fill-text-warning text-text-warning' : 'text-white'} />
        </button>
      </div>
      {/* Already a favorite: the star stays visible. */}
      {favorite && (
        <Star size={12} className="pointer-events-none absolute left-1.5 top-1.5 fill-text-warning text-text-warning drop-shadow group-hover:opacity-0" />
      )}
    </div>
  )
}

/** The favorites' first tile: upload your own animated image into them. */
function UploadTile() {
  const { t } = useTranslation()
  const input = useRef<HTMLInputElement>(null)
  const addFav = useAddFavoriteGif()
  const [busy, setBusy] = useState(false)

  async function add(file: File | undefined) {
    if (!file) return
    setBusy(true)
    try {
      const up = await uploadGifFile(file)
      await addFav.mutateAsync({
        url: up.url,
        preview: up.url,
        width: up.width,
        height: up.height,
        title: file.name.replace(/\.[^.]+$/, '').slice(0, 200),
      })
      toast.success(t('gif.saved'))
    } catch (e) {
      toast.error(t('gif.saveFailed'), gifErrorMessage(e))
    } finally {
      setBusy(false)
      if (input.current) input.current.value = ''
    }
  }

  return (
    <button
      type="button"
      onClick={() => input.current?.click()}
      disabled={busy}
      className="mb-1.5 flex h-14 w-full items-center justify-center gap-2 rounded-lg border-2 border-dashed border-border text-xs font-semibold text-text-secondary hover:border-brand/70 hover:text-white cursor-pointer disabled:cursor-wait"
    >
      {busy ? <Loader2 size={15} className="animate-spin" /> : <ImagePlus size={15} />}
      {t(busy ? 'common.uploading' : 'gif.uploadOwn')}
      <input ref={input} type="file" accept="image/gif,image/webp" hidden onChange={(e) => void add(e.target.files?.[0])} />
    </button>
  )
}

function Empty({ tab, searching }: { tab: Tab; searching: boolean }) {
  const { t } = useTranslation()
  const text = t(
    searching
      ? 'gif.empty.search'
      : tab === 'favorites'
        ? 'gif.empty.favorites'
        : tab === 'server'
          ? 'gif.empty.server'
          : 'gif.empty.trending',
  )
  return <p className="px-4 py-10 text-center text-xs leading-relaxed text-text-muted">{text}</p>
}
