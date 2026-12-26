/**
 * MessageSearch — server-side search box for the channel header.
 *
 * Replaces the old in-memory filter (which only saw the ~50 loaded messages)
 * with a search across the whole server history. Supports the filters
 * `from:`, `has:link|image|file`, `is:pinned` (see `lib/search.ts`).
 */

import { useEffect, useMemo, useRef, useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { Search, X, Pin, Paperclip, Hash, Loader2 } from 'lucide-react'
import {
  isSearchable,
  parseSearchQuery,
  searchServerMessages,
  type SearchResult,
} from '@/lib/search'
import { jumpToMessage } from '@/lib/jumpToMessage'
import { parseServerDate } from '@/lib/datetime'
import { useTranslation } from 'react-i18next'
import i18n, { dateLocale } from '@/i18n'

const DEBOUNCE_MS = 300
const PAGE_SIZE = 20

// `desc` is a translation key.
const FILTER_HINTS = [
  { insert: 'from:', label: 'from:', desc: 'search.from', color: 'text-text-link' },
  { insert: 'has:link', label: 'has:link', desc: 'search.hasLink', color: 'text-text-success' },
  { insert: 'has:image', label: 'has:image', desc: 'search.hasImage', color: 'text-text-warning' },
  { insert: 'has:file', label: 'has:file', desc: 'search.hasFile', color: 'text-text-secondary' },
  { insert: 'is:pinned', label: 'is:pinned', desc: 'search.isPinned', color: 'text-danger' },
]

interface Props {
  serverId: string
  channelId: string
  channelName: string
}

function snippet(content: string | null, attachmentCount: number) {
  const text = (content ?? '').replace(/\s+/g, ' ').trim()
  if (text) return text.length > 140 ? `${text.slice(0, 140)}…` : text
  return attachmentCount > 0 ? i18n.t('chat.attachment') : ''
}

function formatWhen(iso: string) {
  return parseServerDate(iso).toLocaleDateString(dateLocale(), { day: '2-digit', month: '2-digit', year: '2-digit' })
}

export function MessageSearch({ serverId, channelId, channelName }: Props) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const [query, setQuery] = useState('')
  const [focused, setFocused] = useState(false)
  const [onlyThisChannel, setOnlyThisChannel] = useState(false)
  const [results, setResults] = useState<SearchResult[]>([])
  const [hasMore, setHasMore] = useState(false)
  const [loading, setLoading] = useState(false)
  const [failed, setFailed] = useState(false)
  const containerRef = useRef<HTMLDivElement>(null)

  const parsed = useMemo(() => parseSearchQuery(query), [query])
  const searchable = isSearchable(parsed)
  const scopeChannelId = onlyThisChannel ? channelId : undefined

  // Debounced search; every new query cancels the previous request.
  useEffect(() => {
    if (!searchable) {
      setResults([])
      setHasMore(false)
      setLoading(false)
      setFailed(false)
      return
    }

    const controller = new AbortController()
    setLoading(true)
    setFailed(false)

    const timer = setTimeout(() => {
      searchServerMessages(serverId, parsed, {
        channelId: scopeChannelId,
        limit: PAGE_SIZE,
        signal: controller.signal,
      })
        .then((page) => {
          setResults(page.results)
          setHasMore(page.has_more)
          setLoading(false)
        })
        .catch((err: unknown) => {
          if ((err as { name?: string })?.name === 'AbortError') return
          setResults([])
          setHasMore(false)
          setFailed(true)
          setLoading(false)
        })
    }, DEBOUNCE_MS)

    return () => {
      clearTimeout(timer)
      controller.abort()
    }
  }, [serverId, parsed, searchable, scopeChannelId])

  // Close when clicking outside.
  useEffect(() => {
    function onPointerDown(e: PointerEvent) {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setFocused(false)
      }
    }
    document.addEventListener('pointerdown', onPointerDown)
    return () => document.removeEventListener('pointerdown', onPointerDown)
  }, [])

  async function loadMore() {
    const last = results[results.length - 1]
    if (!last || loading) return
    setLoading(true)
    try {
      const page = await searchServerMessages(serverId, parsed, {
        channelId: scopeChannelId,
        before: last.id,
        limit: PAGE_SIZE,
      })
      setResults((prev) => [...prev, ...page.results])
      setHasMore(page.has_more)
    } catch {
      setFailed(true)
    } finally {
      setLoading(false)
    }
  }

  function openResult(result: SearchResult) {
    setFocused(false)
    if (result.channelId !== channelId) {
      navigate(`/app/servers/${serverId}/channels/${result.channelId}`)
    }
    jumpToMessage(result.id)
  }

  function clear() {
    setQuery('')
    setResults([])
  }

  return (
    <div ref={containerRef} className="relative hidden sm:block">
      <input
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        onFocus={() => setFocused(true)}
        onKeyDown={(e) => {
          if (e.key === 'Escape') {
            setFocused(false)
            ;(e.target as HTMLInputElement).blur()
          }
        }}
        placeholder={t('search.placeholder')}
        aria-label={t('search.aria')}
        className="w-44 focus:w-64 transition-all pl-2.5 pr-7 py-1 text-xs rounded-lg bg-bg-primary text-text-primary placeholder-text-muted outline-none border border-border/40 focus:border-brand"
      />
      {query ? (
        <button
          type="button"
          onClick={clear}
          aria-label={t('common.clearSearch')}
          className="absolute right-2 top-1.5 text-text-muted hover:text-white cursor-pointer"
        >
          <X size={12} />
        </button>
      ) : (
        <Search size={13} className="absolute right-2 top-1.5 text-text-muted pointer-events-none" />
      )}

      {focused && (
        <div
          role="listbox"
          aria-label={t('search.results')}
          className="absolute right-0 top-full mt-1.5 w-96 max-w-[90vw] bg-bg-surface rounded-xl shadow-2xl border border-border z-50 text-[11px] text-text-primary overflow-hidden"
        >
          {!searchable ? (
            <div className="p-2 space-y-1.5">
              <span className="text-[10px] uppercase font-bold text-text-muted tracking-wider block px-1">
                {t('search.filters')}
              </span>
              {FILTER_HINTS.map((hint) => (
                <button
                  key={hint.insert}
                  type="button"
                  onMouseDown={(e) => {
                    e.preventDefault()
                    setQuery((q) => (q ? `${q.trimEnd()} ${hint.insert}` : hint.insert))
                  }}
                  className="w-full text-left px-2 py-1 rounded hover:bg-bg-active flex items-center justify-between cursor-pointer"
                >
                  <strong className={hint.color}>{hint.label}</strong>
                  <span className="text-[10px] text-text-muted">{t(hint.desc)}</span>
                </button>
              ))}
            </div>
          ) : (
            <>
              <div className="flex items-center justify-between px-3 py-2 border-b border-border/60">
                <span className="text-[10px] uppercase font-bold text-text-muted tracking-wider">
                  {loading && results.length === 0
                    ? t('search.searching')
                    : t('search.resultsCount', { count: results.length, more: hasMore ? '+' : '' })}
                </span>
                <label className="flex items-center gap-1.5 text-[10px] text-text-secondary cursor-pointer">
                  <input
                    type="checkbox"
                    checked={onlyThisChannel}
                    onChange={(e) => setOnlyThisChannel(e.target.checked)}
                    className="accent-brand"
                  />
                  {t('search.onlyChannel', { channel: channelName })}
                </label>
              </div>

              <div className="max-h-80 overflow-y-auto">
                {failed && (
                  <p className="px-3 py-4 text-center text-danger">
                    {t('search.failed')}
                  </p>
                )}
                {!failed && !loading && results.length === 0 && (
                  <p className="px-3 py-6 text-center text-text-muted">{t('search.none')}</p>
                )}
                {results.map((r) => (
                  <button
                    key={r.id}
                    type="button"
                    role="option"
                    aria-selected={false}
                    onClick={() => openResult(r)}
                    className="w-full text-left px-3 py-2 hover:bg-bg-active border-b border-border/30 last:border-b-0 cursor-pointer space-y-0.5"
                  >
                    <div className="flex items-center gap-1.5 text-[10px] text-text-muted">
                      <Hash size={10} />
                      <span className="truncate">{r.channelName}</span>
                      <span>·</span>
                      <span>{formatWhen(r.insertedAt)}</span>
                      {r.pinned && <Pin size={10} className="text-text-warning fill-current" />}
                      {r.attachmentCount > 0 && <Paperclip size={10} />}
                    </div>
                    <div className="text-xs">
                      <span className="font-semibold text-text-link">{r.authorName ?? t('search.member')}</span>
                      <span className="text-text-secondary"> {snippet(r.content, r.attachmentCount)}</span>
                    </div>
                  </button>
                ))}
                {hasMore && (
                  <button
                    type="button"
                    onClick={() => void loadMore()}
                    disabled={loading}
                    className="w-full py-2 text-center text-brand hover:bg-bg-active font-semibold cursor-pointer disabled:opacity-60"
                  >
                    {loading ? <Loader2 size={12} className="inline animate-spin" /> : t('common.loadMore')}
                  </button>
                )}
              </div>
            </>
          )}
        </div>
      )}
    </div>
  )
}
