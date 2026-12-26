/**
 * MessageList — virtualized-ish message list with scroll-to-bottom,
 * infinite scroll upward for history, and date separators.
 */

import { useState, useEffect, useRef, useCallback, useMemo } from 'react'
import { type Message } from '@/stores/messagingStore'
import { continuesGroup } from '@/lib/messageGroups'
import { dividerBefore, dividerPosition, type DividerAt } from '@/lib/unreadDivider'
import { parseServerDate } from '@/lib/datetime'
import { MessageItem } from './MessageItem'
import { Hash, Loader2, ChevronDown } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import i18n, { dateLocale } from '@/i18n'

interface Props {
  channelName: string
  messages: Message[]
  loadingMore: boolean
  hasMore: boolean
  /** The history ends here because of the server's plan: older messages are hidden, not gone. */
  olderHidden?: boolean
  onLoadMore: () => void
  onEdit: (id: string, content: string) => void
  onDelete: (id: string) => void
  onReact: (id: string, emoji: string) => void
  onRemoveReact: (id: string, emoji: string) => void
  onReply: (msg: Message) => void
  onVisible: (messageId: string) => void
  onPin?: (id: string) => void
  /** Opens the message's thread, or starts one. Absent inside a thread. */
  onThread?: (msg: Message) => void
  onSuppressEmbeds?: (id: string) => void
  onUnpin?: (id: string) => void
  /** Report someone else's message (DMs). */
  onReport?: (msg: Message) => void
  /** Whether messages belong to a server channel (default) or a DM conversation. */
  scope?: 'channel' | 'dm'
  /**
   * The "NEW" line (as native): the last read message when the channel was opened, and
   * what identifies this visit. Absent (threads, DMs): no line. `undefined` anchor: not
   * joined yet.
   */
  unread?: { visit: string; anchor: string | null | undefined }
}

/** The red "NEW" line above the first unread message (native `unread_divider`). */
function UnreadDivider() {
  const { t } = useTranslation()
  return (
    <div className="flex items-center gap-1.5 px-4 my-1" role="separator" aria-label={t('chat.newDivider')} data-testid="unread-divider">
      <div className="flex-1 h-px bg-danger/80" />
      <span className="rounded-lg bg-danger/15 px-2 py-0.5 text-[10px] font-bold leading-none text-danger">{t('chat.newDivider')}</span>
    </div>
  )
}

function isSameDay(a: string, b: string) {
  return parseServerDate(a).toDateString() === parseServerDate(b).toDateString()
}

function DateSeparator({ iso }: { iso: string }) {
  const d = parseServerDate(iso)
  const today = new Date()
  const yesterday = new Date(today)
  yesterday.setDate(today.getDate() - 1)

  let label: string
  if (d.toDateString() === today.toDateString()) label = i18n.t('chat.todayDivider')
  else if (d.toDateString() === yesterday.toDateString()) label = i18n.t('chat.yesterdayDivider')
  else label = d.toLocaleDateString(dateLocale(), { weekday: 'long', month: 'long', day: 'numeric' })

  return (
    <div className="flex items-center gap-3 px-4 my-4">
      <div className="flex-1 h-px bg-line" />
      <span className="text-[11px] font-bold text-text-muted">{label}</span>
      <div className="flex-1 h-px bg-line" />
    </div>
  )
}

export function MessageList({
  channelName,
  messages,
  loadingMore,
  hasMore,
  olderHidden = false,
  onLoadMore,
  onEdit,
  onDelete,
  onReact,
  onRemoveReact,
  onReply,
  onVisible,
  onPin,
  onThread,
  onSuppressEmbeds,
  onUnpin,
  onReport,
  scope = 'channel',
  unread,
}: Props) {
  const { t } = useTranslation()
  // Where the "NEW" line goes: decided once per visit, when both the marker and the
  // messages are here, so what arrives while I read doesn't move it.
  const [divider, setDivider] = useState<{ visit: string; at: DividerAt } | null>(null)
  const decidedVisit = divider?.visit
  useEffect(() => {
    if (!unread || unread.anchor === undefined || decidedVisit === unread.visit || messages.length === 0) return
    setDivider({ visit: unread.visit, at: dividerPosition(messages.map((m) => m.id), unread.anchor) })
  }, [unread, decidedVisit, messages])
  const dividerAt: DividerAt = unread && divider?.visit === unread.visit ? divider.at : null
  const bottomRef = useRef<HTMLDivElement>(null)
  const topRef = useRef<HTMLDivElement>(null)
  const containerRef = useRef<HTMLDivElement>(null)
  const prevScrollHeight = useRef<number>(0)
  const [showScrollBottomButton, setShowScrollBottomButton] = useState(false)
  const [newMessagesBelow, setNewMessagesBelow] = useState(0)
  const prevMessagesCount = useRef(messages.length)
  const [highlightedMessageId, setHighlightedMessageId] = useState<string | null>(null)
  const highlightTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null)

  const channelId = messages[0]?.channelId

  // A deleted message leaves no trace in the list (no "[message deleted]" line).
  const visibleMessages = useMemo(() => messages.filter((m) => !m.deleted), [messages])

  useEffect(() => {
    setNewMessagesBelow(0)
    prevMessagesCount.current = messages.length
  }, [channelName, channelId, messages.length])

  useEffect(() => {
    if (messages.length > prevMessagesCount.current) {
      const added = messages.length - prevMessagesCount.current
      if (!isAtBottom.current) {
        setNewMessagesBelow((c) => c + added)
      }
    }
    prevMessagesCount.current = messages.length
  }, [messages.length])

  // Fast map to lookup messages by ID for replies
  const messagesMap = useMemo(() => {
    const map = new Map<string, Message>()
    messages.forEach((m) => map.set(m.id, m))
    return map
  }, [messages])

  const handleScrollToMessage = useCallback((id: string) => {
    const el = document.getElementById(`message-${id}`)
    if (el) {
      el.scrollIntoView({ behavior: 'smooth', block: 'center' })
      if (highlightTimeoutRef.current) clearTimeout(highlightTimeoutRef.current)
      setHighlightedMessageId(id)
      highlightTimeoutRef.current = setTimeout(() => {
        setHighlightedMessageId(null)
      }, 2000)
    }
  }, [])

  // Scroll to bottom tracking
  const isAtBottom = useRef(true)
  const lastScrollTop = useRef(0)

  const scrollToBottom = useCallback((behavior: ScrollBehavior = 'instant') => {
    const el = containerRef.current
    if (el) {
      el.scrollTop = el.scrollHeight
    }
    bottomRef.current?.scrollIntoView({ behavior, block: 'end' })
  }, [])

  function handleScroll() {
    const el = containerRef.current
    if (!el) return
    const threshold = 100
    // Only scrolling up leaves the bottom: the event of our own jump down can arrive after
    // something below grew (a video learning its size), and that gap isn't the reader's.
    const movedUp = el.scrollTop < lastScrollTop.current
    lastScrollTop.current = el.scrollTop
    const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight < threshold || (isAtBottom.current && !movedUp)
    isAtBottom.current = atBottom
    if (atBottom) {
      setNewMessagesBelow(0)
    }
    setShowScrollBottomButton(!atBottom && messages.length > 5)
  }

  // Whenever channel changes or user clicks channel, snap immediately to bottom
  useEffect(() => {
    isAtBottom.current = true
    setShowScrollBottomButton(false)

    // Scroll instantly and also after microtask render
    scrollToBottom('instant')
    const raf = requestAnimationFrame(() => {
      scrollToBottom('instant')
    })
    const timer = setTimeout(() => {
      scrollToBottom('instant')
    }, 60)

    return () => {
      cancelAnimationFrame(raf)
      clearTimeout(timer)
    }
  }, [channelName, scrollToBottom])

  // When new messages arrive or load, scroll down if at bottom
  useEffect(() => {
    if (isAtBottom.current) {
      scrollToBottom('instant')
      const timer = setTimeout(() => {
        if (isAtBottom.current) scrollToBottom('instant')
      }, 50)
      return () => clearTimeout(timer)
    }
  }, [messages, scrollToBottom])

  // Keep the list at the bottom when a row changes height after rendering: an image or a
  // video learning its size, a link card arriving. Watching the rows' sizes catches it in
  // whatever order the media events come (a cached video can report its size before a
  // listener would be attached). `observe` on a row already watched does nothing.
  const rowSizes = useRef<ResizeObserver | null>(null)
  useEffect(() => () => rowSizes.current?.disconnect(), [])
  useEffect(() => {
    const el = containerRef.current
    if (!el) return
    rowSizes.current ??= new ResizeObserver(() => {
      const c = containerRef.current
      if (c && isAtBottom.current && prevScrollHeight.current === 0) c.scrollTop = c.scrollHeight
    })
    for (const row of Array.from(el.children)) rowSizes.current.observe(row)
  })

  // Preserve scroll position when prepending older messages
  useEffect(() => {
    const el = containerRef.current
    if (!el) return
    if (prevScrollHeight.current > 0) {
      el.scrollTop = el.scrollHeight - prevScrollHeight.current
      prevScrollHeight.current = 0
    }
  })

  // IntersectionObserver for infinite scroll trigger at top
  const handleLoadMore = useCallback(() => {
    const el = containerRef.current
    if (el) prevScrollHeight.current = el.scrollHeight
    onLoadMore()
  }, [onLoadMore])

  useEffect(() => {
    const sentinel = topRef.current
    if (!sentinel) return
    const obs = new IntersectionObserver(
      ([entry]) => {
        if (entry.isIntersecting && hasMore && !loadingMore) {
          handleLoadMore()
        }
      },
      { root: containerRef.current, threshold: 0.1 }
    )
    obs.observe(sentinel)
    return () => obs.disconnect()
  }, [hasMore, loadingMore, handleLoadMore])

  // Mark last visible message as read
  const lastMsg = messages[messages.length - 1]
  useEffect(() => {
    if (lastMsg && isAtBottom.current) {
      onVisible(lastMsg.id)
    }
  }, [lastMsg, onVisible])

  if (visibleMessages.length === 0 && !loadingMore) {
    return (
      <div className="flex-1 flex flex-col items-center justify-end pb-8 px-4">
        <div
          className="w-16 h-16 rounded-full flex items-center justify-center mb-3"
          style={{ background: 'var(--color-bg-surface)' }}
        >
          <Hash size={32} style={{ color: 'var(--color-text-muted)' }} />
        </div>
        <h3 className="text-xl font-bold mb-1" style={{ color: 'var(--color-text-primary)' }}>
          {t('chat.welcomeChannel', { channel: channelName })}
        </h3>
        <p className="text-sm" style={{ color: 'var(--color-text-muted)' }}>
          {t(olderHidden ? 'chat.olderHidden' : 'chat.channelStart', { channel: channelName })}
        </p>
      </div>
    )
  }

  return (
    <div className="relative flex-1 flex flex-col min-h-0 overflow-hidden">
      <div
        ref={containerRef}
        className="flex-1 overflow-y-auto flex flex-col py-2"
        onScroll={handleScroll}
      >
        {/* Infinite scroll sentinel */}
        <div ref={topRef} className="h-1" />

        {/* The top of what the server's plan shows (docs/hosting-plans.md). */}
        {olderHidden && !hasMore && !loadingMore && (
          <p className="mx-4 my-3 rounded-lg border border-line bg-bg-column px-3 py-2 text-center text-xs text-text-muted">
            {t('chat.olderHidden')}
          </p>
        )}

        {loadingMore && (
          <div className="flex justify-center py-3">
            <Loader2 size={20} className="animate-spin" style={{ color: 'var(--color-text-muted)' }} />
          </div>
        )}

        {visibleMessages.map((msg, i) => {
          const prev = visibleMessages[i - 1]
          const showDateSep = !prev || !isSameDay(prev.insertedAt, msg.insertedAt)
          const repliedMsg = msg.replyToId ? messagesMap.get(msg.replyToId) : null
          const newHere = dividerBefore(dividerAt, msg.id, prev?.id)
          const grouped = !showDateSep && !newHere && continuesGroup(prev, msg)

          return (
            <div key={msg.id}>
              {showDateSep && <DateSeparator iso={msg.insertedAt} />}
              {newHere && <UnreadDivider />}
              <MessageItem
                message={msg}
                grouped={grouped}
                repliedMessage={repliedMsg}
                isHighlighted={msg.id === highlightedMessageId}
                onScrollToMessage={handleScrollToMessage}
                onEdit={onEdit}
                onDelete={onDelete}
                onReact={onReact}
                onRemoveReact={onRemoveReact}
                onReply={onReply}
                onPin={onPin}
                onThread={onThread}
                onSuppressEmbeds={onSuppressEmbeds}
                onUnpin={onUnpin}
                onReport={onReport}
                scope={scope}
              />
            </div>
          )
        })}

        {/* Scroll target of "go to the end"; its height is the gap above the composer
            (padding below it would never be scrolled into view). */}
        <div ref={bottomRef} className="h-5 shrink-0" />
      </div>

      {/* Floating Jump to Bottom Button in Discord style */}
      {showScrollBottomButton && (
        <button
          onClick={() => {
            isAtBottom.current = true
            scrollToBottom('smooth')
            setShowScrollBottomButton(false)
            setNewMessagesBelow(0)
          }}
          className="absolute bottom-3 right-5 z-20 flex items-center gap-2 px-3.5 py-1.5 rounded-full bg-brand hover:bg-brand-hover text-white text-xs font-semibold shadow-xl transition-all animate-in fade-in slide-in-from-bottom-2 cursor-pointer hover:scale-105 active:scale-95"
        >
          {newMessagesBelow > 0 && (
            <span
              data-testid="chat-unread-badge"
              className="flex items-center justify-center min-w-[18px] h-[18px] px-1 rounded-full bg-danger text-white text-[10px] font-extrabold leading-none animate-in fade-in zoom-in duration-150"
            >
              {newMessagesBelow > 99 ? '99+' : newMessagesBelow}
            </span>
          )}
          <span>{t('chat.jumpLatest')}</span>
          <ChevronDown size={14} />
        </button>
      )}
    </div>
  )
}
