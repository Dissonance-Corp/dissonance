import { useTranslation } from 'react-i18next'
import { useThreadStore } from '@/stores/threadStore'
import { useStartThread, useThread } from '@/hooks/useThreads'
import { defaultThreadName } from '@/lib/threads'
import { ThreadNameDialog } from '@/components/messaging/ThreadParts'
import { ThreadPanel } from '@/components/messaging/ThreadPanel'
import { ThreadsButton } from '@/components/messaging/ThreadsButton'
import { useState, useCallback, useEffect, useMemo } from 'react'
import { useNavigate, useParams } from 'react-router-dom'
import { toast } from '@/stores/toastStore'
import { translateApiError } from '@/lib/apiErrors'
import * as Popover from '@radix-ui/react-popover'
import { Hash, Users, Pin, X, Menu, ShieldCheck } from 'lucide-react'
import { useChannel } from '@/hooks/useChannel'
import { useUIStore } from '@/stores/uiStore'
import { useChannels, useServerDetail, memberPermissions } from '@/hooks/useServers'
import { hasOwnerPowers } from '@/lib/roleAccess'
import { useAuth } from '@/hooks/useAuth'
import { timeoutEndLabel, useActiveTimeout } from '@/lib/timeouts'
import { PERMISSIONS, hasPermission } from '@/lib/permissions'
import { MessageList } from '@/components/messaging/MessageList'
import { MessageInput } from '@/components/messaging/MessageInput'
import { MessageSearch } from '@/components/messaging/MessageSearch'
import { FocusSummaryBanner } from '@/components/messaging/FocusSummaryBanner'
import { TypingIndicator } from '@/components/messaging/TypingIndicator'
import { VoiceChannelPanel } from '@/components/voice/VoiceChannelPanel'
import { ChannelNotificationsButton, MembersToggleButton } from '@/components/messaging/ChannelHeaderButtons'
import { jumpToMessage } from '@/lib/jumpToMessage'
import { useMessagingStore, type Message, type Attachment } from '@/stores/messagingStore'
import { useComposerStore } from '@/stores/composerStore'
import { lastEditableMessage } from '@/lib/editLast'
import { usePollStore } from '@/stores/pollStore'
import { CreatePollModal } from '@/components/modals/CreatePollModal'
import { PollDetailsModal } from '@/components/modals/PollDetailsModal'
import { PollsChannelView } from '@/components/polls/PollsChannelView'
import { ChannelTopic } from '@/components/layout/ChannelTopic'

export default function ChannelPage() {
  const { serverId, channelId } = useParams<{ serverId: string; channelId: string }>()

  // Resolve channel name and type from server channel list
  const { data: categories = [] } = useChannels(serverId ?? null)
  const allChannels = categories.flatMap((cat: { channels: { id: string; name: string; type: string; topic?: string | null; slowmodeSeconds?: number }[] }) => cat.channels)
  const currentChannel = allChannels.find((c: { id: string }) => c.id === channelId)
  const channelName = currentChannel?.name ?? channelId ?? 'channel'
  const isVoice = currentChannel?.type === 'voice'
  const channelTopic = currentChannel?.topic ?? null

  // A thread's id (from search or a link): open it beside its channel instead.
  const unknown = categories.length > 0 && !currentChannel && !!channelId
  const asThread = useThread(unknown ? channelId ?? null : null)
  const navigate = useNavigate()
  useEffect(() => {
    if (!asThread.data || !serverId) return
    useThreadStore.getState().openThread(asThread.data.id, asThread.data.parentChannelId)
    navigate(`/app/servers/${serverId}/channels/${asThread.data.parentChannelId}`, { replace: true })
  }, [asThread.data, serverId, navigate])

  if (!channelId || !serverId) return null

  if (isVoice) {
    return <VoiceChannelPanel channelId={channelId} serverId={serverId} channelName={channelName} channelTopic={channelTopic} />
  }

  if (currentChannel?.type === 'polls') {
    return <PollsChannelView channelId={channelId} channelName={channelName} />
  }

  return (
    <TextChannelView
      serverId={serverId}
      channelId={channelId}
      channelName={channelName}
      channelTopic={channelTopic}
      slowmodeSeconds={currentChannel?.slowmodeSeconds ?? 0}
      channels={allChannels.filter((c: { type: string }) => c.type !== 'polls')}
    />
  )
}

function TextChannelView({
  serverId,
  channelId,
  channelName,
  channelTopic,
  slowmodeSeconds,
  channels,
}: {
  serverId: string
  channelId: string
  channelName: string
  channelTopic: string | null
  slowmodeSeconds: number
  channels: { id: string; name: string; type: string }[]
}) {
  const { t } = useTranslation()
  // The message being answered stays with its chat while you switch (stores/composerStore).
  const replyTo = useComposerStore((s) => s.replies[channelId] ?? null)
  // The "NEW" line: this channel's marker from the join (undefined until it arrives).
  const unreadAnchor = useMessagingStore((s) => s.unreadAnchor[channelId])
  const unreadVisit = useMemo(() => ({ visit: channelId, anchor: unreadAnchor }), [channelId, unreadAnchor])
  const setReplyTo = useCallback((m: Message | null) => useComposerStore.getState().setReply(channelId, m), [channelId])

  const { data: serverDetail } = useServerDetail(serverId)
  const members =
    serverDetail?.members?.map((m) => ({
      id: m.userId,
      displayName: m.displayName,
      avatarUrl: m.avatarUrl,
    })) ?? []

  // Same rule as the backend: the owner, or @everyone + my roles granting "Enviar mensagens".
  // Without it the server rejects every message, so lock the input instead of letting it fail.
  const { currentUser } = useAuth()
  const myId = currentUser?.id.toLowerCase()
  const me = serverDetail?.members?.find((m) => m.userId.toLowerCase() === myId)
  const canSend =
    !serverDetail ||
    hasOwnerPowers(serverDetail, myId) ||
    hasPermission(memberPermissions(serverDetail, me), PERMISSIONS.sendMessages)
  // Timed out by a moderator: the box stays locked until then and opens by itself.
  const timedOut = useActiveTimeout(me?.timedOutUntil)
  // Pinning needs "manage messages" (the server refuses it otherwise).
  const canPin =
    !serverDetail ||
    hasOwnerPowers(serverDetail, myId) ||
    hasPermission(memberPermissions(serverDetail, me), PERMISSIONS.deleteMessages)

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
    pinMessage,
    unpinMessage,
    suppressEmbeds,
    sendTyping,
    sendStopTyping,
    loadMore,
    markRead,
  } = useChannel(channelId)

  const handleSend = useCallback(
    (content: string, replyToId?: string, attachments?: Attachment[], files?: File[]) => {
      sendMessage({ content, replyToId, attachments, files })
    },
    [sendMessage]
  )

  const handleReply = useCallback((msg: Message) => {
    setReplyTo(msg)
  }, [setReplyTo])

  const handleCancelReply = useCallback(() => {
    setReplyTo(null)
  }, [setReplyTo])

  const pinnedMessages = messages.filter((m) => m.pinned && !m.deleted)
  // Up-arrow in an empty box: edit my last message here (MessageItem opens its editor).
  const editLast = useCallback(() => {
    const last = lastEditableMessage(messages, myId)
    if (!last) return false
    useComposerStore.getState().requestEdit(channelId, last.id)
    return true
  }, [messages, myId, channelId])
  const [pinnedOpen, setPinnedOpen] = useState(false)

  // Threads: the one open beside this channel; leaving the channel closes it.
  const openThreadState = useThreadStore((s) => s.open)
  const openThread = useThreadStore((s) => s.openThread)
  const panelThreadId = openThreadState?.parentChannelId === channelId ? openThreadState.threadId : null
  useEffect(() => {
    const open = useThreadStore.getState().open
    if (open && open.parentChannelId !== channelId) useThreadStore.getState().close()
  }, [channelId])
  const startThread = useStartThread()
  const [naming, setNaming] = useState<Message | null>(null)
  const handleThread = useCallback(
    (m: Message) => {
      if (m.thread) openThread(m.thread.id, channelId)
      else setNaming(m)
    },
    [openThread, channelId]
  )

  const { openMobileNav, toggleMobileMembers } = useUIStore()
  const { isCreatePollOpen, closeCreatePoll, activePollModalId, closePollDetails } = usePollStore()

  return (
    <div className="flex h-full min-w-0">
    <div className="flex flex-col h-full min-w-0 flex-1">
      {/* Channel header */}
      <div
        className="theme-header min-h-12 py-1 px-3 sm:px-4 flex items-center justify-between border-b border-line shrink-0 select-none bg-el-header"
      >
        <div className="flex items-center gap-2 min-w-0">
          <button
            onClick={openMobileNav}
            className="p-1 -ml-1 text-text-muted hover:text-text-primary md:hidden cursor-pointer shrink-0"
            title={t('friends.openMenu')}
          >
            <Menu size={20} />
          </button>
          <Hash size={20} className="text-brand shrink-0" />
          <span data-testid="channel-header-name" className="theme-title font-extrabold text-[15px] leading-tight text-text-primary break-words shrink-0 max-w-[60%]">
            {channelName}
          </span>
          {/* Assisted moderation is on: members know their messages may go to the moderators. */}
          {serverDetail?.autoModeration && (
            <span
              className="shrink-0 text-text-muted hover:text-text-success transition-colors"
              title={t('automod.notice')}
              aria-label={t('automod.notice')}
              role="img"
              data-testid="automod-notice"
            >
              <ShieldCheck size={15} />
            </span>
          )}
          <ChannelTopic topic={channelTopic} />
        </div>

        {/* Right utility icons in channel header */}
        <div className="flex items-center gap-1 sm:gap-1.5 text-text-secondary shrink-0">
          <ChannelNotificationsButton channelId={channelId} channelName={channelName} />
          <button
            onClick={toggleMobileMembers}
            className="p-1 text-text-muted hover:text-text-primary md:hidden cursor-pointer"
            title={t('serverSettings.tabs.members')}
          >
            <Users size={20} />
          </button>
          {/* Pinned Messages Popover */}
          <Popover.Root open={pinnedOpen} onOpenChange={setPinnedOpen}>
            <Popover.Trigger asChild>
              <button
                title={t('pins.title')}
                className={`relative flex size-8 items-center justify-center rounded-lg hover:bg-bg-surface hover:text-white cursor-pointer transition-colors ${
                  pinnedMessages.length > 0 ? 'text-text-warning' : ''
                }`}
              >
                <Pin size={18} className={pinnedMessages.length > 0 ? 'fill-current' : ''} />
              </button>
            </Popover.Trigger>
            <Popover.Portal>
              <Popover.Content
                side="bottom"
                align="end"
                className="w-80 max-h-96 bg-bg-surface rounded-xl shadow-2xl border border-border p-4 text-xs z-50 text-text-primary flex flex-col space-y-2"
              >
                <div className="flex items-center justify-between border-b border-border pb-2 font-bold text-sm text-text-primary">
                  <span className="flex items-center gap-1.5">
                    <Pin size={15} className="text-text-warning fill-current" /> {t('chat.pinnedCount', { n: pinnedMessages.length })}
                  </span>
                </div>
                <div className="overflow-y-auto space-y-2 max-h-64 py-1">
                  {pinnedMessages.length === 0 ? (
                    <p className="text-center py-6 text-text-muted">{t('pins.none')}</p>
                  ) : (
                    pinnedMessages.map((m) => (
                      <div
                        key={m.id}
                        role="button"
                        tabIndex={0}
                        onClick={() => {
                          setPinnedOpen(false)
                          jumpToMessage(m.id)
                        }}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter' || e.key === ' ') {
                            e.preventDefault()
                            setPinnedOpen(false)
                            jumpToMessage(m.id)
                          }
                        }}
                        className="p-2.5 rounded-lg bg-bg-primary hover:bg-bg-primary/70 border border-border/40 hover:border-brand/40 transition-colors space-y-1 cursor-pointer select-none"
                      >
                        <div className="flex items-center justify-between font-semibold text-text-primary">
                          <span className="text-xs text-text-link">{m.authorName || t('chat.unknownUser')}</span>
                          {canPin && (
                            <button
                              onClick={(e) => {
                                e.stopPropagation()
                                unpinMessage(m.id)
                              }}
                              className="text-text-muted hover:text-danger p-1 rounded transition-colors cursor-pointer"
                              title={t('pins.unpin')}
                            >
                              <X size={12} />
                            </button>
                          )}
                        </div>
                        <p className="text-text-secondary text-xs line-clamp-3">{m.content || t('pins.attachment')}</p>
                      </div>
                    ))
                  )}
                </div>
              </Popover.Content>
            </Popover.Portal>
          </Popover.Root>

          <ThreadsButton channelId={channelId} />
          <MembersToggleButton />
          <MessageSearch serverId={serverId} channelId={channelId} channelName={channelName} />
        </div>
      </div>

      {/* Focus mode: summary of what was missed while this channel was silenced */}
      <FocusSummaryBanner channelId={channelId} />

      {/* Message list */}
      <MessageList
        channelName={channelName}
        unread={unreadVisit}
        messages={messages}
        loadingMore={loadingMore}
        hasMore={hasMore}
        olderHidden={olderHidden}
        onLoadMore={loadMore}
        onEdit={editMessage}
        onDelete={deleteMessage}
        onReact={addReaction}
        onRemoveReact={removeReaction}
        onReply={handleReply}
        onVisible={markRead}
        onPin={canPin ? pinMessage : undefined}
        onThread={handleThread}
        onSuppressEmbeds={suppressEmbeds}
        onUnpin={canPin ? unpinMessage : undefined}
      />

      {/* Typing indicator */}
      <TypingIndicator users={typing} />

      {/* Message input */}
      <MessageInput
        draftKey={channelId}
        enterFocuses
        onEditLast={editLast}
        slowmodeSeconds={slowmodeSeconds}
        channelName={channelName}
        replyTo={replyTo}
        onCancelReply={handleCancelReply}
        onSend={handleSend}
        onTyping={sendTyping}
        onStopTyping={sendStopTyping}
        members={members}
        channels={channels}
        disabled={!canSend || !!timedOut}
        disabledReason={timedOut ? t('chat.timedOutUntil', { time: timeoutEndLabel(timedOut) }) : undefined}
      />

      {/* Interactive Polls Modals */}
      <CreatePollModal
        open={isCreatePollOpen}
        onClose={closeCreatePoll}
        channelId={channelId ?? ''}
        scope="channel"
        onPollCreated={(pollId, title) => {
          handleSend(`[POLL:${pollId}] ${title}`)
        }}
      />

      <PollDetailsModal
        pollId={activePollModalId}
        onClose={closePollDetails}
        channelName={channelName}
      />

      {naming && (
        <ThreadNameDialog
          title={t('thread.create')}
          initial={defaultThreadName(naming.content, t('thread.defaultName'))}
          action={t('thread.createAction')}
          busy={startThread.isPending}
          onClose={() => setNaming(null)}
          onSubmit={async (name) => {
            try {
              const thread = await startThread.mutateAsync({ channelId, messageId: naming.id, name })
              setNaming(null)
              openThread(thread.id, channelId)
            } catch (err) {
              toast.error(t('thread.actionFailed'), translateApiError(err instanceof Error ? err.message : null, t('common.tryAgainSentence')))
            }
          }}
        />
      )}
    </div>

    {panelThreadId && (
      <ThreadPanel
        key={panelThreadId}
        threadId={panelThreadId}
        parentChannelId={channelId}
        myId={myId}
        canModerate={canPin}
        canSend={canSend && !timedOut}
        disabledReason={timedOut ? t('chat.timedOutUntil', { time: timeoutEndLabel(timedOut) }) : undefined}
        members={members}
        channels={channels}
      />
    )}
    </div>
  )
}
