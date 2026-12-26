/**
 * The inbox (rail key between Home and the calendar): what happened to me while I looked
 * elsewhere, newest first. "Tudo" or only mentions and replies; a click goes there and marks
 * it read; "marcar tudo como lido" clears the badge.
 */

import { useEffect, type ReactNode } from 'react'
import { useNavigate } from 'react-router-dom'
import { useTranslation } from 'react-i18next'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import {
  AlarmClock,
  AtSign,
  CalendarDays,
  CheckCheck,
  Gauge,
  Hand,
  Inbox,
  Reply,
  UserCheck,
  UserPlus,
  X,
  type LucideIcon,
} from 'lucide-react'
import { useInboxStore } from '@/stores/inboxStore'
import { useThreadStore } from '@/stores/threadStore'
import { itemAvatar, itemTarget, itemText, type InboxItem, type InboxKind, type InboxTab } from '@/lib/inbox'
import { jumpToMessage } from '@/lib/jumpToMessage'
import { timeAgo } from '@/lib/datetime'

const KIND_ICON: Record<InboxKind, LucideIcon> = {
  mention: AtSign,
  reply: Reply,
  reminder: AlarmClock,
  calendar: CalendarDays,
  friend_request: UserPlus,
  friend_accepted: UserCheck,
  nudge: Hand,
  billing: Gauge,
}

const TABS: { id: InboxTab; key: string }[] = [
  { id: 'all', key: 'inbox.tab.all' },
  { id: 'mentions', key: 'inbox.tab.mentions' },
]

export function InboxPanel({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const { tab, items, unread, loaded, loading, failed, hasMore, load, loadMore, markRead, markAllRead, remove } =
    useInboxStore()
  const openThread = useThreadStore((s) => s.openThread)

  // Fresh on every opening (the socket keeps it current while open).
  useEffect(() => {
    void useInboxStore.getState().load()
  }, [])

  function open(item: InboxItem) {
    void markRead([item.id])
    onClose()
    const target = itemTarget(item)
    navigate(target.path)
    if (target.thread) openThread(target.thread.id, target.thread.parentChannelId)
    if (target.messageId) jumpToMessage(target.messageId)
  }

  let body: ReactNode
  if (!loaded && loading) {
    body = <p className="py-10 text-center text-xs text-text-muted">{t('common.loading')}</p>
  } else if (failed && items.length === 0) {
    body = (
      <div className="py-10 text-center text-xs text-text-muted">
        <p>{t('inbox.loadFailed')}</p>
        <button type="button" onClick={() => void load()} className="mt-2 font-bold text-brand hover:underline cursor-pointer">
          {t('inbox.retry')}
        </button>
      </div>
    )
  } else if (items.length === 0) {
    body = (
      <div className="flex flex-col items-center gap-2 px-6 py-10 text-center" data-testid="inbox-empty">
        <Inbox size={36} className="text-text-muted/60" />
        <p className="text-sm font-bold text-text-primary">{t('inbox.emptyTitle')}</p>
        <p className="text-xs text-text-muted">{t(tab === 'mentions' ? 'inbox.emptyMentions' : 'inbox.empty')}</p>
      </div>
    )
  } else {
    body = (
      <>
        {items.map((item) => (
          <Row key={item.id} item={item} onOpen={() => open(item)} onRemove={() => void remove(item.id)} />
        ))}
        {hasMore && (
          <button
            type="button"
            onClick={() => void loadMore()}
            disabled={loading}
            className="mx-auto my-2 block rounded-md px-3 py-1.5 text-xs font-bold text-text-secondary hover:bg-bg-hover hover:text-text-primary disabled:opacity-50 cursor-pointer"
          >
            {loading ? t('common.loading') : t('inbox.loadMore')}
          </button>
        )}
      </>
    )
  }

  return (
    <div className="flex max-h-[min(36rem,80vh)] w-[26rem] max-w-[calc(100vw-5rem)] flex-col" data-testid="inbox-panel">
      <header className="flex items-center gap-2 border-b border-border px-4 pb-2.5 pt-3">
        <Inbox size={18} className="text-brand" />
        <h2 className="flex-1 text-base font-bold text-text-primary">{t('inbox.title')}</h2>
        <button
          type="button"
          onClick={() => void markAllRead()}
          disabled={unread === 0}
          title={t('inbox.markAllRead')}
          aria-label={t('inbox.markAllRead')}
          className="flex size-8 items-center justify-center rounded-lg text-text-secondary hover:bg-bg-hover hover:text-text-primary disabled:opacity-40 disabled:hover:bg-transparent cursor-pointer disabled:cursor-default"
        >
          <CheckCheck size={18} />
        </button>
      </header>
      <div role="tablist" className="flex gap-1 border-b border-border px-3 py-2">
        {TABS.map(({ id, key }) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={tab === id}
            onClick={() => tab !== id && void load(id)}
            className={`rounded-md px-2.5 py-1 text-sm font-semibold cursor-pointer transition-colors ${
              tab === id ? 'bg-bg-hover text-text-primary' : 'text-text-secondary hover:bg-bg-hover/60 hover:text-text-primary'
            }`}
          >
            {t(key)}
          </button>
        ))}
      </div>
      <div
        className="min-h-0 flex-1 overflow-y-auto p-2"
        onScroll={(e) => {
          const el = e.currentTarget
          if (el.scrollHeight - el.scrollTop - el.clientHeight < 120) void loadMore()
        }}
      >
        {body}
      </div>
    </div>
  )
}

function Row({ item, onOpen, onRemove }: { item: InboxItem; onOpen: () => void; onRemove: () => void }) {
  const { t } = useTranslation()
  const { title, body, place } = itemText(item, t)
  const face = itemAvatar(item)
  const Icon = KIND_ICON[item.kind]

  return (
    <div className="group relative" data-testid="inbox-row" data-read={item.read}>
      <button
        type="button"
        onClick={onOpen}
        className="flex w-full items-start gap-3 rounded-lg px-2.5 py-2.5 pr-9 text-left hover:bg-bg-hover cursor-pointer"
      >
        <span className="relative mt-0.5 shrink-0">
          {face ? (
            <Avatar.Root className="flex size-10 items-center justify-center overflow-hidden rounded-[10px] bg-bg-surface">
              <PersonImage src={face.url ?? undefined} alt="" className="size-full object-cover" />
              <Avatar.Fallback className="flex size-full items-center justify-center bg-brand text-sm font-bold text-white">
                {(face.name ?? '?')[0]?.toUpperCase()}
              </Avatar.Fallback>
            </Avatar.Root>
          ) : (
            <span className="flex size-10 items-center justify-center rounded-[10px] bg-brand/15 text-brand">
              <Icon size={20} />
            </span>
          )}
          {face && (
            <span className="absolute -bottom-1 -right-1 flex size-5 items-center justify-center rounded-full border-2 border-bg-surface bg-brand text-white">
              <Icon size={11} strokeWidth={2.5} />
            </span>
          )}
        </span>
        <span className="min-w-0 flex-1">
          <span className="flex items-baseline gap-2">
            <span className={`min-w-0 flex-1 truncate text-sm ${item.read ? 'text-text-secondary' : 'font-bold text-text-primary'}`}>
              {title}
            </span>
            <span className="shrink-0 text-[11px] text-text-muted">{timeAgo(item.createdAt)}</span>
          </span>
          {place && <span className="block truncate text-[11px] font-semibold text-text-muted">{place}</span>}
          {body && <span className="mt-0.5 line-clamp-2 break-words text-xs text-text-secondary">{body}</span>}
        </span>
      </button>
      {!item.read && (
        <span aria-label={t('inbox.unread')} className="pointer-events-none absolute right-3 top-4 size-2 rounded-full bg-brand group-hover:opacity-0" />
      )}
      <button
        type="button"
        onClick={onRemove}
        title={t('inbox.remove')}
        aria-label={t('inbox.remove')}
        className="absolute right-1.5 top-2 hidden size-7 items-center justify-center rounded-md text-text-muted hover:bg-bg-surface hover:text-text-primary group-hover:flex focus-visible:flex cursor-pointer"
      >
        <X size={14} />
      </button>
    </div>
  )
}
