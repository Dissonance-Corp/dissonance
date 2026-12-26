/**
 * ThreadPanel — a thread open beside its channel, where the member list is.
 *
 * A thread is a channel, so this is a small channel view: the message it started from on top,
 * its messages (`useChannel(threadId)`), and its own composer. The header follows / unfollows
 * it; its menu renames, archives and deletes (whoever started it, or a moderator). Archived:
 * a note says so, and sending a message brings it back.
 */

import { useCallback, useState } from 'react'
import * as DropdownMenu from '@radix-ui/react-dropdown-menu'
import { Archive, ArchiveRestore, Bell, BellOff, MessagesSquare, MoreHorizontal, Pencil, Trash2, X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { useChannel } from '@/hooks/useChannel'
import { useDeleteThread, useFollowThread, useThread, useUpdateThread } from '@/hooks/useThreads'
import { useMessagingStore, type Attachment, type Message } from '@/stores/messagingStore'
import { useThreadStore } from '@/stores/threadStore'
import { useComposerStore } from '@/stores/composerStore'
import { toast } from '@/stores/toastStore'
import { translateApiError } from '@/lib/apiErrors'
import { MessageList } from './MessageList'
import { FormattedMessage } from './FormattedMessage'
import { MessageInput } from './MessageInput'
import { TypingIndicator } from './TypingIndicator'
import { ThreadNameDialog } from './ThreadParts'

const MENU_ITEM = 'flex items-center gap-2 rounded px-2.5 py-1.5 text-sm outline-none cursor-pointer data-[highlighted]:bg-bg-hover'

export function ThreadPanel({
  threadId,
  parentChannelId,
  myId,
  canModerate,
  canSend,
  disabledReason,
  members,
  channels,
}: {
  threadId: string
  parentChannelId: string
  myId: string | undefined
  canModerate: boolean
  canSend: boolean
  disabledReason?: string
  members: { id: string; displayName: string; avatarUrl?: string | null }[]
  channels: { id: string; name: string; type: string }[]
}) {
  const { t } = useTranslation()
  const close = useThreadStore((s) => s.close)
  const { data: thread } = useThread(threadId)
  const follow = useFollowThread()
  const update = useUpdateThread()
  const remove = useDeleteThread()
  const [renaming, setRenaming] = useState(false)

  // The message it started from, as the parent channel has it.
  const starter = useMessagingStore((s) =>
    thread ? (s.messages[parentChannelId] ?? []).find((m) => m.id === thread.parentMessageId) : undefined
  )

  const replyTo = useComposerStore((s) => s.replies[threadId] ?? null)
  const setReplyTo = useCallback((m: Message | null) => useComposerStore.getState().setReply(threadId, m), [threadId])

  const {
    messages,
    typing,
    loadingMore,
    hasMore,
    olderHidden,
    sendMessage,
    editMessage,
    deleteMessage,
    addReaction,
    removeReaction,
    suppressEmbeds,
    sendTyping,
    sendStopTyping,
    loadMore,
    markRead,
  } = useChannel(threadId)

  const send = useCallback(
    (content: string, replyToId?: string, attachments?: Attachment[], files?: File[]) =>
      sendMessage({ content, replyToId, attachments, files }),
    [sendMessage]
  )

  const manage = canModerate || (!!thread && !!myId && thread.starterId?.toLowerCase() === myId)

  async function run<T>(action: () => Promise<T>, failed: string) {
    try {
      return await action()
    } catch (err) {
      toast.error(failed, translateApiError(err instanceof Error ? err.message : null, t('common.tryAgainSentence')))
    }
  }

  return (
    <aside
      className="fixed inset-0 z-40 flex flex-col bg-bg-primary md:static md:z-auto md:w-[420px] md:shrink-0 md:border-l md:border-line"
      data-testid="thread-panel"
    >
      <div className="flex min-h-12 shrink-0 items-center gap-2 border-b border-line bg-bg-column px-3">
        <MessagesSquare size={18} className="shrink-0 text-brand" aria-hidden />
        <span className="min-w-0 flex-1">
          <span className="block truncate text-[15px] font-extrabold text-text-primary">{thread?.name ?? '…'}</span>
          {thread && (
            <span className="block text-[11px] text-text-muted">
              {t('thread.messages', { count: thread.messageCount })}
              {thread.archived && ` · ${t('thread.archived')}`}
            </span>
          )}
        </span>
        {thread && (
          <button
            type="button"
            onClick={() => void run(() => follow.mutateAsync({ id: thread.id, follow: !thread.following }), t('thread.actionFailed'))}
            title={t(thread.following ? 'thread.unfollow' : 'thread.follow')}
            aria-label={t(thread.following ? 'thread.unfollow' : 'thread.follow')}
            aria-pressed={!!thread.following}
            className={`flex size-8 items-center justify-center rounded-lg hover:bg-bg-surface cursor-pointer ${thread.following ? 'text-brand' : 'text-text-muted'}`}
          >
            {thread.following ? <Bell size={17} /> : <BellOff size={17} />}
          </button>
        )}
        {thread && manage && (
          <DropdownMenu.Root>
            <DropdownMenu.Trigger asChild>
              <button
                type="button"
                title={t('thread.more')}
                aria-label={t('thread.more')}
                className="flex size-8 items-center justify-center rounded-lg text-text-muted hover:bg-bg-surface hover:text-text-primary cursor-pointer"
              >
                <MoreHorizontal size={17} />
              </button>
            </DropdownMenu.Trigger>
            <DropdownMenu.Portal>
              <DropdownMenu.Content
                align="end"
                sideOffset={4}
                className="z-50 min-w-[180px] rounded-md border border-border bg-bg-secondary p-1 text-text-primary shadow-lg"
              >
                <DropdownMenu.Item className={MENU_ITEM} onSelect={() => setRenaming(true)}>
                  <Pencil size={14} /> {t('thread.rename')}
                </DropdownMenu.Item>
                <DropdownMenu.Item
                  className={MENU_ITEM}
                  onSelect={() => void run(() => update.mutateAsync({ id: thread.id, archived: !thread.archived }), t('thread.actionFailed'))}
                >
                  {thread.archived ? <ArchiveRestore size={14} /> : <Archive size={14} />}
                  {t(thread.archived ? 'thread.unarchive' : 'thread.archive')}
                </DropdownMenu.Item>
                <DropdownMenu.Separator className="my-1 h-px bg-border" />
                <DropdownMenu.Item
                  className={`${MENU_ITEM} text-danger`}
                  onSelect={() => {
                    if (!window.confirm(t('thread.deleteConfirm', { name: thread.name }))) return
                    void run(async () => {
                      await remove.mutateAsync(thread)
                      close()
                    }, t('thread.actionFailed'))
                  }}
                >
                  <Trash2 size={14} /> {t('thread.delete')}
                </DropdownMenu.Item>
              </DropdownMenu.Content>
            </DropdownMenu.Portal>
          </DropdownMenu.Root>
        )}
        <button
          type="button"
          onClick={close}
          title={t('common.close')}
          aria-label={t('common.close')}
          className="flex size-8 items-center justify-center rounded-lg text-text-muted hover:bg-bg-surface hover:text-text-primary cursor-pointer"
        >
          <X size={18} />
        </button>
      </div>

      {starter && !starter.deleted && (
        <div className="shrink-0 border-b border-line px-4 py-3" data-testid="thread-starter">
          <p className="text-[11px] font-bold uppercase tracking-wide text-text-muted">{t('thread.startedFrom')}</p>
          <p className="mt-1 text-sm font-semibold text-text-primary">{starter.authorName}</p>
          {/* Formatted like in the chat, but kept short: the whole message is in the channel. */}
          <div className="relative mt-0.5 max-h-36 overflow-hidden text-sm text-text-normal">
            <FormattedMessage content={starter.content} images={starter.images} />
            <div className="pointer-events-none absolute inset-x-0 bottom-0 h-6 bg-gradient-to-t from-bg-primary" />
          </div>
        </div>
      )}

      <MessageList
        channelName={thread?.name ?? ''}
        messages={messages}
        loadingMore={loadingMore}
        hasMore={hasMore}
        olderHidden={olderHidden}
        onLoadMore={loadMore}
        onEdit={editMessage}
        onDelete={deleteMessage}
        onReact={addReaction}
        onRemoveReact={removeReaction}
        onReply={setReplyTo}
        onVisible={markRead}
        onSuppressEmbeds={suppressEmbeds}
      />
      <TypingIndicator users={typing} />
      {thread?.archived && (
        <p className="shrink-0 px-4 pb-1 text-xs text-text-muted" data-testid="thread-archived-note">
          {t('thread.archivedNote')}
        </p>
      )}
      <MessageInput
        draftKey={threadId}
        channelName={thread?.name ?? ''}
        replyTo={replyTo}
        onCancelReply={() => setReplyTo(null)}
        onSend={send}
        onTyping={sendTyping}
        onStopTyping={sendStopTyping}
        members={members}
        channels={channels}
        disabled={!canSend}
        disabledReason={disabledReason}
      />

      {renaming && thread && (
        <ThreadNameDialog
          title={t('thread.rename')}
          initial={thread.name}
          action={t('common.save')}
          busy={update.isPending}
          onClose={() => setRenaming(false)}
          onSubmit={(name) =>
            void run(async () => {
              await update.mutateAsync({ id: thread.id, name })
              setRenaming(false)
            }, t('thread.actionFailed'))
          }
        />
      )}
    </aside>
  )
}
