/**
 * MessageItem — renders a single message with avatar, name, timestamp,
 * content, edit/delete context menu, reactions, and reply preview.
 */

import { PlainPersonImage } from '@/components/ui/PersonImage'
import { Users as UsersIcon, Phone as PhoneIcon, PhoneMissed, Video as VideoIcon, Lock, ShieldAlert, EyeOff } from 'lucide-react'
import { groupLineText, isGroupLine } from '@/lib/groupDm'
import { e2eeLineText, isE2eeLine } from '@/e2ee/dm'
import { playsInline, shownType } from '@/e2ee/fileTypes'
import { openFile } from '@/e2ee/session'
import { callLineText, type CallLineMeta } from '@/lib/dmCall'
import { useComposerStore } from '@/stores/composerStore'
import { ThreadChip } from './ThreadParts'
import { useState, useRef, useEffect, useCallback } from 'react'
import * as ContextMenu from '@radix-ui/react-context-menu'
import * as Dialog from '@radix-ui/react-dialog'
import { Ban, Copy, MessagesSquare, Pencil, Trash2, Reply, CornerUpLeft, Check, X, FileText, Download, Pin, BellRing, ChevronRight, Flag, SmilePlus, ImageOff } from 'lucide-react'
import { copyId } from '@/lib/copyId'
import type { Message, Attachment } from '@/stores/messagingStore'
import { useAuth } from '@/hooks/useAuth'
import { useIsBlocked } from '@/hooks/useBlocks'
import { toast } from '@/stores/toastStore'
import { createReminder, reminderErrorMessage, reminderPresets } from '@/lib/reminders'
import { parseServerDate } from '@/lib/datetime'
import { FormattedMessage } from './FormattedMessage'
import { ReactionPicker } from './EmojiPicker'
import { Emoji } from '@/components/ui/Emoji'
import { PollMessageCard } from './PollMessageCard'
import { UserProfilePopover } from './UserProfilePopover'
import { usePollStore } from '@/stores/pollStore'
import { useMemberColor, useMentionNames, useReactors } from '@/hooks/useMemberColor'
import { reactorList } from '@/lib/reactors'
import { ReactionsDialog } from './ReactionsDialog'
import { LinkEmbeds } from './LinkEmbeds'
import { AudioPlayer, VideoPlayer } from './MediaPlayers'
import { ZoomableImage } from './ZoomableImage'
import { useAttachmentUrl } from '@/lib/attachmentLinks'
import { isSpoilerImage, plainName } from '@/lib/spoilerFile'
import { useTranslation } from 'react-i18next'
import i18n, { dateLocale } from '@/i18n'
// currentUser from useAuth has camelCase fields

interface Props {
  message: Message
  /** Continues the previous message's group: no avatar or header, the time on hover. */
  grouped?: boolean
  repliedMessage?: Message | null
  isHighlighted?: boolean
  onScrollToMessage?: (id: string) => void
  onEdit: (id: string, content: string) => void
  onDelete: (id: string) => void
  onReact: (id: string, emoji: string) => void
  onRemoveReact: (id: string, emoji: string) => void
  onReply: (message: Message) => void
  onPin?: (id: string) => void
  /** Opens the message's thread, or starts one. Absent inside a thread. */
  onThread?: (msg: Message) => void
  /** The author removes the link previews of their message. */
  onSuppressEmbeds?: (id: string) => void
  onUnpin?: (id: string) => void
  /** Report someone else's message to the Dissonance team (DMs). */
  onReport?: (message: Message) => void
  /** Whether the message belongs to a server channel (default) or a DM conversation. */
  scope?: 'channel' | 'dm'
}

const QUICK_EMOJIS = ['👍', '❤️', '😂', '😮', '😢', '🎉']

function formatTime(iso: string) {
  const d = parseServerDate(iso)
  return d.toLocaleTimeString(dateLocale(), { hour: '2-digit', minute: '2-digit' })
}

function formatDate(iso: string) {
  const d = parseServerDate(iso)
  const today = new Date()
  const yesterday = new Date(today)
  yesterday.setDate(today.getDate() - 1)

  if (d.toDateString() === today.toDateString()) return i18n.t('chat.today', { time: formatTime(iso) })
  if (d.toDateString() === yesterday.toDateString()) return i18n.t('chat.yesterday', { time: formatTime(iso) })
  return `${d.toLocaleDateString(dateLocale(), { day: '2-digit', month: '2-digit', year: 'numeric' })} ${formatTime(iso)}`
}

/**
 * The server stores the welcome greeting in Portuguese, always as
 * "Bem-vindo(a) a {server}, @{name}! Fique à vontade 🎉": shown in the reader's
 * language instead (anything else as it is).
 */
function welcomeText(content: string) {
  const match = /^Bem-vindo\(a\) a (.+), @(.+)! Fique à vontade 🎉$/s.exec(content)
  return match ? i18n.t('serverSettings.welcome.message', { server: match[1], user: `@${match[2]}` }) : content
}

/** Server greeting for a new member: a system-style line, not a chat bubble. */
function WelcomeMessage({ message, isHighlighted }: { message: Message; isHighlighted?: boolean }) {
  const mentionNames = useMentionNames()
  return (
    <div
      id={`message-${message.id}`}
      className={`mx-4 my-1 px-3 py-2 flex items-center gap-3 rounded-lg border border-brand/30 bg-brand/[0.08] transition-all duration-300 select-text ${
        isHighlighted ? 'ring-2 ring-brand' : ''
      }`}
    >
      <span className="text-lg shrink-0" aria-hidden="true">👋</span>
      <div className="min-w-0 flex-1 text-sm text-text-primary">
        <FormattedMessage content={welcomeText(message.content)} mentionNames={mentionNames} />
      </div>
      <span className="text-[11px] text-text-muted shrink-0">{formatTime(message.insertedAt)}</span>
    </div>
  )
}

/** "Failed to send", and a key that takes the message away (it only exists in this browser). */
function FailedNote({ onRemove }: { onRemove: () => void }) {
  const { t } = useTranslation()
  return (
    <span className="inline-flex items-center gap-1 text-xs text-danger">
      {t('chat.sendFailed')}
      <button
        type="button"
        onClick={onRemove}
        aria-label={t('chat.deleteMessage')}
        title={t('chat.deleteMessage')}
        className="p-0.5 rounded hover:bg-danger/15 cursor-pointer"
      >
        <Trash2 size={12} />
      </button>
    </span>
  )
}

export function MessageItem({
  message,
  grouped: groupedIn = false,
  repliedMessage,
  isHighlighted,
  onScrollToMessage,
  onEdit,
  onDelete,
  onReact,
  onRemoveReact,
  onReply,
  onPin,
  onThread,
  onUnpin,
  onSuppressEmbeds,
  onReport,
  scope = 'channel',
}: Props) {
  const { t } = useTranslation()
  const { currentUser: user } = useAuth()
  const [editing, setEditing] = useState(false)
  // Closing the right-click menu hands focus back to the message; after "Reply" it goes to
  // the message box instead, where the reply will be typed.
  const replyPicked = useRef(false)
  const [editContent, setEditContent] = useState(message.content)
  const [deleteConfirmOpen, setDeleteConfirmOpen] = useState(false)
  const [reactionPickerOpen, setReactionPickerOpen] = useState(false)
  // Who reacted (9.4): names in each pill's tooltip, all of them in the dialog.
  const [reactionsOpen, setReactionsOpen] = useState(false)
  // Someone I blocked: collapsed until I ask to see it.
  const authorBlocked = useIsBlocked(message.authorId)
  // Threads start from saved messages only, and only where the list offers it (not in a thread).
  const threadable = !!onThread && !message.deleted && !message.pending && !message.id.startsWith('temp-')
  const [showBlocked, setShowBlocked] = useState(false)
  // Opened with "Mostrar", a blocked author's message says who wrote it (the lines around it
  // are collapsed, so it can't lean on them).
  const grouped = groupedIn && !authorBlocked
  const reactors = useReactors()
  const editRef = useRef<HTMLTextAreaElement>(null)
  // Up-arrow in the message box asked to edit this message (stores/composerStore).
  const editNonce = useComposerStore((s) => (s.editRequest?.messageId === message.id ? s.editRequest.nonce : null))
  useEffect(() => {
    if (editNonce === null) return
    setEditing(true)
    setEditContent(message.content)
    useComposerStore.getState().clearEditRequest()
  }, [editNonce, message.content])

  const isAuthor = user?.id === message.authorId
  // Only others' messages that reached the server can be reported.
  const canReport = !!onReport && !isAuthor && !message.deleted && !message.pending && !message.id.startsWith('temp-')
  const initials = message.authorName?.[0]?.toUpperCase() ?? '?'
  // Name color comes from the author's highest colored role (servers only).
  const authorColor = useMemberColor(message.authorId)
  const mentionNames = useMentionNames()

  async function handleRemind(at: Date, label: string) {
    const result = await createReminder({ scope, messageId: message.id, remindAt: at })
    if (result.ok) {
      toast.success(t('chat.reminderCreated'), label)
    } else {
      toast.error(reminderErrorMessage(result.status))
    }
  }

  function handleEditSubmit() {
    const trimmed = editContent.trim()
    if (trimmed && trimmed !== message.content) {
      onEdit(message.id, trimmed)
    }
    setEditing(false)
    focusComposer()
  }

  function handleEditKeyDown(e: React.KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault()
      handleEditSubmit()
    }
    if (e.key === 'Escape') {
      setEditing(false)
      setEditContent(message.content)
      focusComposer()
    }
  }

  const myReactions = new Set(
    message.reactions.filter((r) => r.userIds.includes(user?.id ?? '')).map((r) => r.emoji)
  )

  const isMentioned = Boolean(
    user &&
    message.content &&
    (
      (user.displayName && message.content.includes(`@${user.displayName}`)) ||
      message.content.includes('@everyone') ||
      message.content.includes('@here')
    )
  )

  // What a call between two friends left in their conversation: how long it lasted, or missed.
  if (message.kind === 'call') {
    const meta: CallLineMeta | undefined = message.meta
    const missed = meta?.missed === true
    const Icon = missed ? PhoneMissed : meta?.video ? VideoIcon : PhoneIcon
    return (
      <div
        id={`message-${message.id}`}
        className="px-4 py-1.5 flex items-center justify-center gap-2 text-xs text-text-muted select-text"
        data-testid="call-line"
      >
        <Icon size={13} className={`shrink-0 ${missed ? 'text-text-danger' : 'text-text-success'}`} aria-hidden />
        <span>{callLineText(t, message.authorName ?? t('chat.unknownUser'), meta, message.authorId === user?.id)}</span>
        <span className="text-[11px] opacity-70">{formatDate(message.insertedAt)}</span>
      </div>
    )
  }

  // A line about a group DM ("Ana added Bruno"): not something to answer, edit or hide.
  if (isGroupLine(message.kind)) {
    return (
      <div
        id={`message-${message.id}`}
        className="px-4 py-1.5 flex items-center justify-center gap-2 text-xs text-text-muted select-text"
        data-testid="group-line"
      >
        <UsersIcon size={13} className="shrink-0" aria-hidden />
        <span>{groupLineText(t, message.kind, message.authorName ?? t('chat.unknownUser'), message.meta)}</span>
        <span className="text-[11px] opacity-70">{formatDate(message.insertedAt)}</span>
      </div>
    )
  }

  // A line about the devices of an encrypted conversation (docs/e2ee.md §6). One about
  // a device that should not have been there stands out.
  if (isE2eeLine(message.kind)) {
    const suspicious =
      message.kind === 'e2ee_suspicious' || message.kind === 'e2ee_verification_changed' || message.kind === 'e2ee_account_key_changed'
    const Icon = suspicious ? ShieldAlert : Lock
    return (
      <div
        id={`message-${message.id}`}
        className={`px-4 py-1.5 flex items-center justify-center gap-2 text-xs select-text ${suspicious ? 'text-text-warning' : 'text-text-muted'}`}
        data-testid="e2ee-line"
      >
        <Icon size={13} className="shrink-0" aria-hidden />
        <span>{e2eeLineText(t, message.kind, message.authorName ?? t('chat.unknownUser'))}</span>
        <span className="text-[11px] opacity-70">{formatDate(message.insertedAt)}</span>
      </div>
    )
  }

  if (authorBlocked && !showBlocked && !message.deleted) {
    return (
      <div className="pl-[27px] pr-4 py-1 flex items-center gap-3" data-testid="blocked-message">
        <div className="w-10 shrink-0 flex justify-center">
          <Ban size={14} className="text-text-muted" aria-hidden />
        </div>
        <span className="text-sm text-text-muted">{t('chat.blockedMessage')}</span>
        <span className="text-sm text-text-muted" aria-hidden>
          —
        </span>
        <button
          type="button"
          onClick={() => setShowBlocked(true)}
          className="text-sm font-semibold text-text-link hover:underline cursor-pointer"
        >
          {t('chat.showBlocked')}
        </button>
      </div>
    )
  }

  if (message.deleted) {
    const deletedText = (
      <span className="text-sm italic" style={{ color: 'var(--color-text-muted)' }}>
        {t('chat.deleted')}
      </span>
    )
    if (grouped) {
      return (
        <div className="pl-[27px] pr-4 py-0.5 flex items-start gap-3 group opacity-50">
          <div className="w-10 shrink-0" />
          {deletedText}
        </div>
      )
    }
    // Opening a group, it keeps its author's photo and name (as the desktop app):
    // without them, it and the author's next messages read as the previous person's.
    return (
      <div id={`message-${message.id}`} className="pl-[27px] pr-4 pt-3 pb-px flex items-start gap-3">
        <div className="theme-avatar w-10 h-10 shrink-0 rounded-[10px] flex items-center justify-center text-sm font-semibold mt-0.5 bg-bg-surface text-text-primary overflow-hidden">
          {message.authorAvatar ? (
            <PlainPersonImage src={message.authorAvatar} alt={message.authorName ?? ''} className="w-10 h-10 object-cover" />
          ) : (
            <span className="w-full h-full flex items-center justify-center bg-brand text-white font-bold">{initials}</span>
          )}
        </div>
        <div className="flex-1 min-w-0">
          <div className="flex items-baseline gap-2 mb-0.5">
            <span className="theme-name text-sm font-semibold text-text-primary" style={authorColor ? { color: authorColor } : undefined}>
              {message.authorName ?? t('chat.unknownUser')}
            </span>
            <span className="text-[11px] text-text-muted">{formatDate(message.insertedAt)}</span>
          </div>
          <div className="opacity-50">{deletedText}</div>
        </div>
      </div>
    )
  }

  if (message.kind === 'welcome') {
    return <WelcomeMessage message={message} isHighlighted={isHighlighted} />
  }

  return (
    <ContextMenu.Root>
      <ContextMenu.Trigger asChild>
        <div
          id={`message-${message.id}`}
          // 27px: the 40px avatar's centre lines up with the composer's 32px + key below
          // (composer: 16px margin + 1px border + 14px padding).
          // select-text: the app shell is select-none; messages must be selectable and copyable.
          // A new group opens with 12px above it; its following messages sit 1px apart.
          className={`relative pl-[27px] pr-4 ${grouped ? 'pt-px' : 'pt-3'} pb-px flex flex-col group rounded-md transition-all duration-300 select-text ${
            isHighlighted
              ? 'bg-brand/25 ring-2 ring-brand shadow-lg'
              : isMentioned
              ? 'bg-brand/[0.08] hover:bg-brand/[0.14] border-l-2 border-brand'
              : // My messages: the theme's own color for them (none unless it sets one).
                `hover:bg-bg-surface/40 ${isAuthor ? 'bg-el-mine' : ''}`
          } ${
            message.pending ? 'opacity-60' : message.failed ? 'opacity-40' : ''
          }`}
        >
          {/* Discord Reply Spine & Header */}
          {message.replyToId && !grouped && (
            <div
              onClick={(e) => {
                e.stopPropagation()
                if (message.replyToId && onScrollToMessage) {
                  onScrollToMessage(message.replyToId)
                }
              }}
              role="button"
              tabIndex={0}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.stopPropagation()
                  if (message.replyToId && onScrollToMessage) {
                    onScrollToMessage(message.replyToId)
                  }
                }
              }}
              className="flex items-center gap-1.5 mb-1 pl-7 text-xs text-text-muted hover:text-text-primary transition-colors cursor-pointer select-none max-w-full truncate group/reply"
              title={t('chat.goToReply')}
            >
              <div className="flex items-center text-text-muted group-hover/reply:text-text-primary mr-0.5">
                <CornerUpLeft size={13} className="shrink-0" />
              </div>

              {repliedMessage?.authorAvatar ? (
                <img
                  src={repliedMessage.authorAvatar}
                  alt=""
                  className="w-4 h-4 rounded-[4px] object-cover shrink-0"
                />
              ) : repliedMessage?.authorName ? (
                <div className="w-4 h-4 rounded-[4px] bg-brand text-white text-[9px] font-bold flex items-center justify-center shrink-0">
                  {repliedMessage.authorName[0]?.toUpperCase()}
                </div>
              ) : null}

              <span className="font-semibold text-text-link group-hover/reply:underline shrink-0 text-xs">
                {repliedMessage?.authorName ? `@${repliedMessage.authorName}` : t('chat.message')}
              </span>

              <span className="truncate text-xs text-text-muted group-hover/reply:text-text-secondary font-normal">
                {repliedMessage
                  ? repliedMessage.content || (repliedMessage.attachments?.length ? t('chat.attachmentTag') : `[${t('chat.message')}]`)
                  : t('chat.originalMissing')}
              </span>
            </div>
          )}

          <div className="flex items-start gap-3 w-full">
            {/* Avatar; on a grouped line, the time in its place while hovered */}
            {grouped ? (
              <span className="flex h-[22px] w-10 shrink-0 select-none items-center justify-center text-[10px] text-text-muted opacity-0 group-hover:opacity-100">
                {formatTime(message.insertedAt)}
              </span>
            ) : (() => {
              const avatar = (
                <div className="theme-avatar w-10 h-10 shrink-0 rounded-[10px] flex items-center justify-center text-sm font-semibold mt-0.5 bg-bg-surface text-text-primary overflow-hidden"
                >
                  {message.authorAvatar ? (
                    <img
                      src={message.authorAvatar}
                      alt={message.authorName ?? ''}
                      className="w-10 h-10 object-cover"
                    />
                  ) : (
                    <span className="w-full h-full flex items-center justify-center bg-brand text-white font-bold">
                      {initials}
                    </span>
                  )}
                </div>
              )
              return message.authorId ? (
                <UserProfilePopover
                  userId={message.authorId}
                  displayName={message.authorName ?? t('chat.unknownUser')}
                  avatarUrl={message.authorAvatar}
                >
                  <button type="button" className="shrink-0 rounded-[10px] cursor-pointer self-start">
                    {avatar}
                  </button>
                </UserProfilePopover>
              ) : (
                avatar
              )
            })()}

            {/* Body */}
            <div className="flex-1 min-w-0">
              {!grouped && (
              <div className="flex items-baseline gap-2 mb-0.5">
                {message.authorId ? (
                  <UserProfilePopover
                    userId={message.authorId}
                    displayName={message.authorName ?? t('chat.unknownUser')}
                    avatarUrl={message.authorAvatar}
                  >
                    <button
                      type="button"
                      className="theme-name text-sm font-semibold text-text-primary hover:underline cursor-pointer text-left"
                      style={authorColor ? { color: authorColor } : undefined}
                    >
                      {message.authorName ?? t('chat.unknownUser')}
                    </button>
                  </UserProfilePopover>
                ) : (
                  <span className="theme-name text-sm font-semibold text-text-primary" style={authorColor ? { color: authorColor } : undefined}>
                    {message.authorName ?? t('chat.unknownUser')}
                  </span>
                )}
                {/* Someone of another instance (docs/federation.md 7.4): where they come from. */}
                {message.authorHome && (
                  <span
                    data-testid="author-home"
                    title={t('chat.authorHome', { domain: message.authorHome })}
                    className="text-[11px] font-semibold text-text-muted"
                  >
                    @{message.authorHome}
                  </span>
                )}
                <span className="text-[11px] text-text-muted">
                  {formatDate(message.insertedAt)}
                </span>
                {message.editedAt && (
                  <span className="text-[10px] text-text-muted">
                    {t('common.edited')}
                  </span>
                )}
                {message.pinned && (
                  <span
                    className="inline-flex items-center gap-0.5 text-[10px] text-text-warning bg-warning/10 px-1.5 py-0.5 rounded font-medium"
                    title={t('chat.pinnedTitle')}
                  >
                    <Pin size={10} className="fill-current" /> {t('chat.pinned')}
                  </span>
                )}
                {message.failed && <FailedNote onRemove={() => onDelete(message.id)} />}
              </div>
              )}

            {/* Content / edit mode */}
            {editing ? (
              <div className="flex flex-col gap-1">
                <textarea
                  ref={editRef}
                  className="w-full rounded px-3 py-2 text-sm resize-none outline-none"
                  style={{
                    background: 'var(--color-bg-secondary)',
                    color: 'var(--color-text-primary)',
                    border: '1px solid var(--color-border)',
                  }}
                  value={editContent}
                  onChange={(e) => setEditContent(e.target.value)}
                  onKeyDown={handleEditKeyDown}
                  rows={2}
                  autoFocus
                />
                <div className="flex gap-2 text-xs" style={{ color: 'var(--color-text-muted)' }}>
                  <button
                    className="flex items-center gap-1 hover:text-green-400 transition-colors"
                    onClick={handleEditSubmit}
                  >
                    <Check size={12} /> {t('common.save')}
                  </button>
                  <button
                    className="flex items-center gap-1 hover:text-red-400 transition-colors"
                    onClick={() => { setEditing(false); setEditContent(message.content) }}
                  >
                    <X size={12} /> {t('common.cancel')}
                  </button>
                </div>
              </div>
            ) : message.undecrypted ? (
              // An encrypted message this browser has no text for: what happened, as a note.
              <p className="flex items-center gap-1.5 text-sm italic text-text-muted" data-testid="e2ee-note">
                <Lock size={13} className="shrink-0" aria-hidden />
                {message.content}
              </p>
            ) : (
              message.content ? (
                (() => {
                  const pollMatch = message.content.match(/\[POLL:([a-zA-Z0-9_-]+)\]/)
                  if (pollMatch) {
                    const pollId = pollMatch[1]
                    const cleanText = message.content.replace(/\[POLL:[a-zA-Z0-9_-]+\]\s*/, '').trim()
                    return (
                      <div className="space-y-1">
                        {cleanText && <FormattedMessage content={cleanText} mentionNames={mentionNames} images={message.images} />}
                        <PollMessageCard
                          pollId={pollId}
                          onOpenDetails={usePollStore.getState().openPollDetails}
                        />
                      </div>
                    )
                  }
                  return (
                    <FormattedMessage
                      content={message.content}
                      mentionNames={mentionNames}
                      images={message.images}
                      // The header holds "(edited)"; a grouped line has none, so it follows the text.
                      suffix={
                        grouped && message.editedAt ? (
                          <span className="ml-1 text-[10px] text-text-muted">{t('common.edited')}</span>
                        ) : undefined
                      }
                    />
                  )
                })()
              ) : null
            )}

            {grouped && message.failed && <div><FailedNote onRemove={() => onDelete(message.id)} /></div>}

            {/* Link previews (the server builds them after the message is saved). */}
            {!message.deleted && message.embeds && message.embeds.length > 0 && (
              <LinkEmbeds
                embeds={message.embeds}
                onRemove={isAuthor && onSuppressEmbeds ? () => onSuppressEmbeds(message.id) : undefined}
              />
            )}

            {/* Attachments */}
            {message.attachments && message.attachments.length > 0 && (
              <div className="flex flex-col items-start gap-2 mt-2 max-w-lg">
                {message.attachments.map((att) =>
                  att.sealed ? (
                    <EncryptedAttachmentView key={att.id || att.url} attachment={att} />
                  ) : (
                    <AttachmentView key={att.id || att.url} attachment={att} messagePending={message.pending} />
                  )
                )}
              </div>
            )}

            {/* The thread started from this message. */}
            {message.thread && onThread && <ThreadChip thread={message.thread} onOpen={() => onThread(message)} />}

            {/* Reactions */}
            {message.reactions.length > 0 && (
              <div className="flex flex-wrap gap-1 mt-1">
                {message.reactions.map((r) => {
                  const active = myReactions.has(r.emoji)
                  return (
                    <button
                      key={r.emoji}
                      onClick={() =>
                        active
                          ? onRemoveReact(message.id, r.emoji)
                          : onReact(message.id, r.emoji)
                      }
                      className={`flex items-center gap-1.5 px-2.5 py-1 rounded-md text-xs font-medium transition-colors cursor-pointer ${
                        active
                          ? 'bg-brand/20 text-brand border border-brand'
                          : 'bg-bg-surface hover:bg-bg-hover text-text-secondary border border-border/50'
                      }`}
                      title={t('chat.reactedWith', { count: r.userIds.length, names: reactorList(reactors(r.userIds).map((p) => p.name)), emoji: r.emoji })}
                    >
                      <Emoji emoji={r.emoji} size="16px" />
                      <span className="font-semibold text-[11px]">{r.count}</span>
                    </button>
                  )
                })}
              </div>
            )}
          </div>
        </div>

          {/* Quick-react / action buttons on hover (Maiahi floating bar) */}
          <div className={`${reactionPickerOpen ? 'flex' : 'hidden group-hover:flex'} items-center gap-0.5 absolute right-4 -top-3.5 z-10 bg-bg-surface border border-border rounded-lg px-1.5 py-0.5 shadow-xl`}>
            {QUICK_EMOJIS.map((emoji) => (
              <button
                key={emoji}
                onClick={() =>
                  myReactions.has(emoji)
                    ? onRemoveReact(message.id, emoji)
                    : onReact(message.id, emoji)
                }
                className="p-1 rounded hover:bg-bg-hover transition-colors cursor-pointer leading-none"
                title={t('chat.reactWith', { emoji })}
              >
                <Emoji emoji={emoji} size="18px" />
              </button>
            ))}
            <ReactionPicker
              onReact={(emoji) => (myReactions.has(emoji) ? onRemoveReact(message.id, emoji) : onReact(message.id, emoji))}
              onOpenChange={setReactionPickerOpen}
              className="p-1.5 rounded hover:bg-bg-hover text-text-muted hover:text-text-primary transition-colors cursor-pointer"
            />
            <button
              onClick={() => onReply(message)}
              className="p-1.5 rounded hover:bg-bg-hover text-text-muted hover:text-text-primary transition-colors cursor-pointer"
              title={t('chat.reply')}
            >
              <Reply size={14} />
            </button>
            {threadable && (
              <button
                onClick={() => onThread?.(message)}
                className="p-1.5 rounded hover:bg-bg-hover text-text-muted hover:text-text-primary transition-colors cursor-pointer"
                title={t(message.thread ? 'thread.open' : 'thread.create')}
                data-testid="message-thread"
              >
                <MessagesSquare size={14} />
              </button>
            )}
            {(onPin || onUnpin) && (
              <button
                onClick={() => (message.pinned ? onUnpin?.(message.id) : onPin?.(message.id))}
                className={`p-1.5 rounded hover:bg-bg-hover transition-colors cursor-pointer ${
                  message.pinned ? 'text-text-warning' : 'text-text-muted hover:text-text-primary'
                }`}
                title={t(message.pinned ? 'chat.unpin' : 'chat.pin')}
              >
                <Pin size={14} className={message.pinned ? 'fill-current' : ''} />
              </button>
            )}
            {canReport && (
              <button
                onClick={() => onReport?.(message)}
                className="p-1.5 rounded hover:bg-bg-hover text-text-muted hover:text-danger transition-colors cursor-pointer"
                title={t('report.action')}
                data-testid="report-message"
              >
                <Flag size={14} />
              </button>
            )}
            {isAuthor && (
              <>
                {!message.undecrypted && (
                  <button
                    onClick={() => { setEditing(true); setEditContent(message.content) }}
                    className="p-1.5 rounded hover:bg-bg-hover text-text-muted hover:text-text-primary transition-colors cursor-pointer"
                    title={t('common.edit')}
                  >
                    <Pencil size={14} />
                  </button>
                )}
                <button
                  onClick={() => setDeleteConfirmOpen(true)}
                  className="p-1.5 rounded hover:bg-bg-hover text-text-muted hover:text-danger transition-colors cursor-pointer"
                  title={t('chat.delete')}
                >
                  <Trash2 size={14} />
                </button>
              </>
            )}
          </div>
        </div>
      </ContextMenu.Trigger>

      {/* Right-click context menu */}
      <ContextMenu.Portal>
        <ContextMenu.Content
          className="z-50 min-w-[160px] rounded-md p-1 shadow-lg text-sm"
          style={{ background: 'var(--color-bg-secondary)', color: 'var(--color-text-primary)' }}
          onCloseAutoFocus={(e) => {
            if (!replyPicked.current) return
            replyPicked.current = false
            e.preventDefault()
            focusComposer()
          }}
        >
          <ContextMenu.Item
            className="px-3 py-1.5 rounded cursor-pointer flex items-center gap-2 hover:bg-white/10 outline-none"
            onSelect={() => {
              replyPicked.current = true
              onReply(message)
            }}
          >
            <Reply size={14} /> {t('chat.reply')}
          </ContextMenu.Item>
          {threadable && (
            <ContextMenu.Item
              className="px-3 py-1.5 rounded cursor-pointer flex items-center gap-2 hover:bg-white/10 outline-none"
              onSelect={() => onThread?.(message)}
            >
              <MessagesSquare size={14} /> {t(message.thread ? 'thread.open' : 'thread.create')}
            </ContextMenu.Item>
          )}
          {message.reactions.length > 0 && (
            <ContextMenu.Item
              className="px-3 py-1.5 rounded cursor-pointer flex items-center gap-2 hover:bg-white/10 outline-none"
              onSelect={() => setReactionsOpen(true)}
            >
              <SmilePlus size={14} /> {t('chat.reactionsTitle')}
            </ContextMenu.Item>
          )}
          {(onPin || onUnpin) && (
            <ContextMenu.Item
              className="px-3 py-1.5 rounded cursor-pointer flex items-center gap-2 hover:bg-white/10 outline-none text-text-normal"
              onSelect={() => (message.pinned ? onUnpin?.(message.id) : onPin?.(message.id))}
            >
              <Pin size={14} className={message.pinned ? 'text-text-warning fill-current' : ''} />
              {t(message.pinned ? 'chat.unpin' : 'chat.pin')}
            </ContextMenu.Item>
          )}
          {!message.deleted && !message.pending && !message.id.startsWith('temp-') && (
            <ContextMenu.Sub>
              <ContextMenu.SubTrigger className="px-3 py-1.5 rounded cursor-pointer flex items-center gap-2 hover:bg-white/10 outline-none data-[state=open]:bg-white/10">
                <BellRing size={14} /> {t('chat.remindMe')}
                <ChevronRight size={14} className="ml-auto" />
              </ContextMenu.SubTrigger>
              <ContextMenu.Portal>
                <ContextMenu.SubContent
                  className="z-50 min-w-[170px] rounded-md p-1 shadow-lg text-sm"
                  style={{ background: 'var(--color-bg-secondary)', color: 'var(--color-text-primary)' }}
                >
                  {reminderPresets().map((preset) => (
                    <ContextMenu.Item
                      key={preset.id}
                      className="px-3 py-1.5 rounded cursor-pointer hover:bg-white/10 outline-none"
                      onSelect={() => void handleRemind(preset.at, preset.label)}
                    >
                      {preset.label}
                    </ContextMenu.Item>
                  ))}
                </ContextMenu.SubContent>
              </ContextMenu.Portal>
            </ContextMenu.Sub>
          )}
          {QUICK_EMOJIS.slice(0, 3).map((emoji) => (
            <ContextMenu.Item
              key={emoji}
              className="px-3 py-1.5 rounded cursor-pointer flex items-center gap-2 hover:bg-white/10 outline-none"
              onSelect={() =>
                myReactions.has(emoji)
                  ? onRemoveReact(message.id, emoji)
                  : onReact(message.id, emoji)
              }
            >
              <Emoji emoji={emoji} size="18px" />
            </ContextMenu.Item>
          ))}
          {isAuthor && (
            <>
              <ContextMenu.Separator className="my-1 h-px" style={{ background: 'var(--color-border)' }} />
              {!message.undecrypted && (
                <ContextMenu.Item
                  className="px-3 py-1.5 rounded cursor-pointer flex items-center gap-2 hover:bg-white/10 outline-none"
                  onSelect={() => { setEditing(true); setEditContent(message.content) }}
                >
                  <Pencil size={14} /> {t('chat.editMessage')}
                </ContextMenu.Item>
              )}
              <ContextMenu.Item
                className="px-3 py-1.5 rounded cursor-pointer flex items-center gap-2 hover:bg-white/10 outline-none text-red-400"
                onSelect={() => setDeleteConfirmOpen(true)}
              >
                <Trash2 size={14} /> {t('chat.deleteMessage')}
              </ContextMenu.Item>
            </>
          )}
          {canReport && (
            <>
              <ContextMenu.Separator className="my-1 h-px" style={{ background: 'var(--color-border)' }} />
              <ContextMenu.Item
                className="px-3 py-1.5 rounded cursor-pointer flex items-center gap-2 hover:bg-white/10 outline-none text-red-400"
                onSelect={() => onReport?.(message)}
              >
                <Flag size={14} /> {t('report.title')}
              </ContextMenu.Item>
            </>
          )}
          <ContextMenu.Separator className="my-1 h-px" style={{ background: 'var(--color-border)' }} />
          <ContextMenu.Item
            className="px-3 py-1.5 rounded cursor-pointer flex items-center gap-2 hover:bg-white/10 outline-none"
            onSelect={() => void copyId(message.id)}
          >
            <Copy size={14} /> {t('chat.copyId')}
          </ContextMenu.Item>
        </ContextMenu.Content>
      </ContextMenu.Portal>
      {/* Delete confirmation modal */}
      {reactionsOpen && <ReactionsDialog message={message} onClose={() => setReactionsOpen(false)} />}
      <Dialog.Root open={deleteConfirmOpen} onOpenChange={setDeleteConfirmOpen}>
        <Dialog.Portal>
          <Dialog.Overlay className="fixed inset-0 bg-black/75 backdrop-blur-xs z-50 animate-in fade-in duration-150" />
          <Dialog.Content className="fixed top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-full max-w-md bg-bg-surface text-text-primary rounded-2xl border border-border p-5 shadow-2xl z-50 focus:outline-none animate-in fade-in zoom-in-95 duration-150 select-none">
            <Dialog.Title className="text-base font-bold text-text-primary">
              {t('chat.deleteMessage')}
            </Dialog.Title>
            <Dialog.Description className="text-xs text-text-secondary mt-2 leading-relaxed">
              {t(message.pinned ? 'chat.deletePinnedConfirm' : 'chat.deleteConfirm')}
            </Dialog.Description>

            {/* Message preview snippet */}
            <div className="mt-3 p-3 rounded-xl bg-bg-primary border border-border/50 text-xs text-text-muted line-clamp-3">
              {message.content?.includes('[POLL:')
                ? t('chat.pollTag')
                : message.content || (message.attachments?.length ? t('chat.attachmentTag') : `[${t('chat.message')}]`)}
            </div>

            <div className="mt-5 flex items-center justify-end gap-2.5">
              <button
                type="button"
                onClick={() => setDeleteConfirmOpen(false)}
                className="px-4 py-2 rounded-xl text-xs font-semibold text-text-secondary hover:text-white hover:bg-bg-hover transition-colors cursor-pointer"
              >
                {t('common.cancel')}
              </button>
              <button
                type="button"
                onClick={() => {
                  setDeleteConfirmOpen(false)
                  onDelete(message.id)
                }}
                className="px-4 py-2 rounded-xl text-xs font-bold bg-danger hover:bg-danger-hover text-white transition-colors cursor-pointer shadow-md"
              >
                {t('chat.delete')}
              </button>
            </div>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </ContextMenu.Root>
  )
}

function formatFileSize(bytes: number) {
  if (!bytes || bytes === 0) return '0 B'
  const k = 1024
  const sizes = ['B', 'KB', 'MB', 'GB']
  const i = Math.floor(Math.log(bytes) / Math.log(k))
  return `${parseFloat((bytes / Math.pow(k, i)).toFixed(1))} ${sizes[i]}`
}

/**
 * A file of an end-to-end encrypted message (docs/e2ee.md §7). The page's encryption
 * worker downloads it, checks it and decrypts it; it is then shown like any attachment,
 * from memory. Pictures, audio and video are opened at once; another file only when the
 * person downloads it.
 */
function EncryptedAttachmentView({ attachment }: { attachment: Attachment }) {
  const { t } = useTranslation()
  const [revealed, setRevealed] = useState(false)
  const hidden = isSpoilerImage(attachment) && !revealed
  // A private file's signed link, renewed when it expires: what the download goes to.
  const { src } = useAttachmentUrl(attachment.url)
  const [opened, setOpened] = useState<{ url?: string; failed?: boolean }>({})
  // Only what the app shows by itself (`playsInline`): a file that says it is SVG or HTML is
  // a download, like any other document.
  const media = playsInline(attachment.contentType)
  const linkRef = useRef(src)
  linkRef.current = src

  const open = useCallback(
    () =>
      openFile(attachment, linkRef.current).then(
        (url) => {
          setOpened({ url })
          return url
        },
        () => {
          setOpened({ failed: true })
          return null
        }
      ),
    [attachment]
  )

  useEffect(() => {
    if (media && !hidden) void open()
  }, [media, hidden, open])

  // Not even downloaded until it is asked for.
  if (hidden) return <SpoilerCover attachment={attachment} onReveal={() => setRevealed(true)} />

  if (opened.failed) {
    return (
      <div className="flex items-center gap-2 p-3 rounded-lg bg-bg-surface border border-bg-primary max-w-sm text-sm text-text-muted" data-testid="e2ee-file-failed">
        <Lock size={14} className="shrink-0" aria-hidden />
        <span className="truncate">{attachment.filename}</span>
        <span className="shrink-0">· {t('e2ee.fileUnreadable')}</span>
      </div>
    )
  }

  if (media) {
    if (!opened.url) {
      const w = attachment.width && attachment.height ? Math.min(attachment.width, 512) : 320
      const h = attachment.width && attachment.height ? Math.round((w * attachment.height) / attachment.width) : 180
      return <div className="rounded-lg bg-bg-surface animate-pulse max-w-full" style={{ width: w, height: Math.min(h, 380) }} data-testid="e2ee-file-loading" />
    }
    return (
      <AttachmentView
        attachment={{ ...attachment, contentType: shownType(attachment.contentType), url: opened.url, sealed: undefined }}
        revealed={revealed}
      />
    )
  }

  async function download() {
    const url = opened.url ?? (await open())
    if (!url) return
    const a = document.createElement('a')
    a.href = url
    a.download = attachment.filename
    a.click()
  }

  return (
    <div className="flex items-center justify-between p-3 rounded-lg bg-bg-surface border border-bg-primary max-w-sm" data-testid="e2ee-file">
      <div className="flex items-center gap-3 min-w-0 flex-1">
        <div className="p-2 rounded bg-bg-primary text-text-muted">
          <FileText size={24} />
        </div>
        <div className="min-w-0 flex-1">
          <button type="button" onClick={() => void download()} className="block max-w-full truncate text-sm font-semibold text-text-link hover:underline cursor-pointer text-left" title={attachment.filename}>
            {attachment.filename}
          </button>
          <p className="flex items-center gap-1 text-[11px] text-text-muted mt-0.5">
            <Lock size={11} aria-hidden />
            {formatFileSize(attachment.size)}
          </p>
        </div>
      </div>
      <button
        type="button"
        onClick={() => void download()}
        className="p-2 rounded hover:bg-bg-hover text-text-muted hover:text-text-primary transition-colors cursor-pointer"
        title={t('settings.about.download')}
        aria-label={t('settings.about.download')}
      >
        <Download size={18} />
      </button>
    </div>
  )
}

/** A picture sent as a spoiler, until it is clicked: the room it takes, and nothing of it. */
function SpoilerCover({ attachment, onReveal }: { attachment: Attachment; onReveal: () => void }) {
  const { t } = useTranslation()
  const { width, height } = attachment
  const scale = width && height ? Math.min(1, 512 / width, 380 / height) : 1
  const size = width && height ? { width: width * scale, aspectRatio: `${width} / ${height}` } : { width: 384, aspectRatio: '16 / 9' }
  return (
    <button
      type="button"
      onClick={onReveal}
      aria-label={t('chat.spoiler')}
      title={t('chat.spoiler')}
      className="flex min-h-10 min-w-24 max-w-full cursor-pointer items-center justify-center rounded-lg bg-bg-rail transition-colors hover:bg-bg-hover"
      style={size}
      data-testid="spoiler-image"
    >
      <span className="flex items-center gap-1.5 rounded-full bg-black/60 px-3 py-1 text-xs font-semibold text-white">
        <EyeOff size={14} aria-hidden />
        {t('chat.spoilerTag')}
      </span>
    </button>
  )
}

function AttachmentView({ attachment: original, messagePending, revealed = false }: { attachment: Attachment; messagePending?: boolean; revealed?: boolean }) {
  // Before the early return below: hooks must run the same way on every render
  // (today the view remounts when the upload finishes, but nothing guarantees it).
  const { t } = useTranslation()
  const [modalOpen, setModalOpen] = useState(false)
  const [shown, setShown] = useState(revealed)
  const spoiler = isSpoilerImage(original)
  // A spoiler's mark is not part of the name people see.
  const attachment = spoiler ? { ...original, filename: plainName(original.filename) } : original
  // A private attachment's signed link, renewed when it expires (lib/attachmentLinks).
  const { src, onError } = useAttachmentUrl(attachment.url)
  // The link that failed to load: a renewed one (private uploads) gets its own try.
  const [brokenSrc, setBrokenSrc] = useState<string | null>(null)
  const isUploading = messagePending && (attachment.progress === undefined || attachment.progress < 100)

  if (isUploading) {
    return (
      <div className="flex flex-col justify-between p-3 rounded-lg bg-bg-surface text-text-primary border border-border min-w-[280px] max-w-[340px]">
        <div className="flex items-center gap-3">
          <div className="w-9 h-11 rounded bg-brand/15 flex items-center justify-center shrink-0">
            <FileText size={24} className="text-brand" />
          </div>
          <div className="min-w-0 flex-1">
            <p className="text-xs font-semibold text-text-primary truncate" title={attachment.filename}>
              {attachment.filename}
            </p>
            <p className="text-[11px] text-text-muted mt-0.5">
              {formatFileSize(attachment.size)}
            </p>
          </div>
        </div>

        {/* Progress Bar */}
        <div className="mt-3 w-full bg-bg-primary rounded-full h-1.5 overflow-hidden">
          <div
            className="bg-brand h-full rounded-full transition-all duration-150"
            style={{ width: `${Math.max(attachment.progress ?? 10, 10)}%` }}
          />
        </div>
      </div>
    )
  }

  if (spoiler && !shown) return <SpoilerCover attachment={attachment} onReveal={() => setShown(true)} />

  const isImage = attachment.contentType?.startsWith('image/')

  if (isImage && brokenSrc === src) return <BrokenImage />

  if (isImage) {
    return (
      <>
        <div className="relative group/spoiler rounded-lg overflow-hidden w-fit max-w-full">
          <img
            src={src}
            onError={() => {
              setBrokenSrc(src)
              onError()
            }}
            alt={attachment.filename}
            onClick={() => setModalOpen(true)}
            className="w-auto h-auto max-w-full max-h-[380px] rounded-lg cursor-pointer hover:opacity-95 transition-opacity block"
            loading="lazy"
          />
          {spoiler && (
            <button
              type="button"
              onClick={() => setShown(false)}
              title={t('chat.hideSpoiler')}
              aria-label={t('chat.hideSpoiler')}
              className="absolute top-2 right-2 w-6 h-6 rounded-full bg-black/60 hover:bg-black/80 text-white flex items-center justify-center opacity-0 group-hover/spoiler:opacity-100 focus-visible:opacity-100 transition-opacity cursor-pointer"
            >
              <EyeOff size={14} />
            </button>
          )}
        </div>

        {/* Full Image Preview Modal */}
        <Dialog.Root open={modalOpen} onOpenChange={setModalOpen}>
          <Dialog.Portal>
            <Dialog.Overlay className="fixed inset-0 z-[80] bg-black/80 backdrop-blur-xs" />
            <Dialog.Content
              aria-describedby={undefined}
              className="fixed left-1/2 top-1/2 z-[80] flex max-h-[calc(100%-2rem)] w-max max-w-[calc(100%-2rem)] -translate-x-1/2 -translate-y-1/2 flex-col items-center outline-none"
            >
              <Dialog.Title className="sr-only">{attachment.filename}</Dialog.Title>
              <ZoomableImage src={src} alt={attachment.filename} onError={onError} />
              <div className="flex w-full items-center justify-between gap-4 pt-3 text-xs text-text-normal">
                <span className="min-w-0 truncate">{attachment.filename}</span>
                <a
                  href={src}
                  target="_blank"
                  rel="noreferrer"
                  download={attachment.filename}
                  className="shrink-0 text-text-brand hover:underline"
                >
                  {t('chat.openOriginal')}
                </a>
              </div>
            </Dialog.Content>
          </Dialog.Portal>
        </Dialog.Root>
      </>
    )
  }

  // Non-image file card
  const formattedSize = formatFileSize(attachment.size)

  // Audio and video play in the chat.
  if (attachment.contentType?.startsWith('audio/')) return <AudioPlayer attachment={attachment} size={formattedSize} />
  if (attachment.contentType?.startsWith('video/')) return <VideoPlayer attachment={attachment} />

  return (
    <div className="flex items-center justify-between p-3 rounded-lg bg-bg-surface border border-bg-primary max-w-sm">
      <div className="flex items-center gap-3 min-w-0 flex-1">
        <div className="p-2 rounded bg-bg-primary text-text-muted">
          <FileText size={24} />
        </div>
        <div className="min-w-0 flex-1">
          <a
            href={src}
            target="_blank"
            rel="noreferrer"
            download={attachment.filename}
            className="text-xs font-semibold text-text-link hover:underline truncate block"
          >
            {attachment.filename}
          </a>
          <span className="text-[11px] text-text-muted">{formattedSize}</span>
        </div>
      </div>
      <a
        href={src}
        target="_blank"
        rel="noreferrer"
        download={attachment.filename}
        className="p-1.5 rounded text-text-secondary hover:text-white hover:bg-bg-active transition-colors ml-2"
        title={t('settings.about.download')}
      >
        <Download size={18} />
      </a>
    </div>
  )
}

/** After editing with the keyboard, typing goes on in the message box. */
/** Where a picture couldn't be loaded (gone from the server, not a picture, no
 *  connection): a card saying so, the size the loading placeholder keeps (as on native). */
function BrokenImage() {
  const { t } = useTranslation()
  return (
    <div
      data-testid="image-failed"
      className="flex w-[384px] max-w-full aspect-video min-h-[90px] flex-col items-center justify-center gap-2 rounded-lg border border-border bg-bg-surface text-text-muted"
    >
      <ImageOff size={32} className="text-text-faint" aria-hidden />
      <span className="px-2 text-center text-xs">{t('chat.imageFailed')}</span>
    </div>
  )
}

function focusComposer() {
  document.querySelector<HTMLTextAreaElement>('textarea[data-composer]')?.focus()
}
