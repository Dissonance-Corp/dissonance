import { getStatusLabel } from '@/stores/presenceStore'
import { useTranslation } from 'react-i18next'
import { useState, useCallback, useEffect } from 'react'
import { useAuth } from '@/hooks/useAuth'
import { useComposerStore } from '@/stores/composerStore'
import { lastEditableMessage } from '@/lib/editLast'
import { useNavigate, useParams } from 'react-router-dom'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import * as Popover from '@radix-ui/react-popover'
import { Pin, Search, X, Menu, Phone, Video, UserPlus, Users } from 'lucide-react'
import FriendsPage from '@/pages/FriendsPage'
import { useUIStore } from '@/stores/uiStore'
import { useAddGroupMembers, useConversation, useCreateConversation } from '@/hooks/useConversations'
import { conversationTitle, isGroup, otherMembers, roomLeft, GROUP_MAX } from '@/lib/groupDm'
import { GroupAvatar } from '@/components/dm/GroupAvatar'
import { GroupPanel } from '@/components/dm/GroupPanel'
import { FriendPickerModal } from '@/components/dm/FriendPickerModal'
import { EncryptButton } from '@/components/dm/EncryptButton'
import { toast } from '@/stores/toastStore'
import { useDmChannel } from '@/hooks/useDmChannel'
import { usePresence } from '@/hooks/usePresence'
import { MessageList } from '@/components/messaging/MessageList'
import { MessageInput } from '@/components/messaging/MessageInput'
import { TypingIndicator } from '@/components/messaging/TypingIndicator'
import { jumpToMessage } from '@/lib/jumpToMessage'
import type { Message, Attachment } from '@/stores/messagingStore'
import { usePollStore } from '@/stores/pollStore'
import { CreatePollModal } from '@/components/modals/CreatePollModal'
import { PollDetailsModal } from '@/components/modals/PollDetailsModal'
import { ReportMessageModal } from '@/components/modals/ReportMessageModal'
import { DmCallStage } from '@/components/dm/DmCallStage'
import { callFriend } from '@/hooks/useVoice'
import { useVoiceStore } from '@/stores/voiceStore'
import { useDmCallStore } from '@/stores/dmCallStore'
import { dmRoom } from '@/lib/dmCall'

export default function DmPage() {
  const { conversationId } = useParams<{ conversationId?: string }>()

  if (!conversationId) {
    return <FriendsPage />
  }

  return <DmChatView conversationId={conversationId} />
}

function DmChatView({ conversationId }: { conversationId: string }) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const { data: conversation, error: conversationError } = useConversation(conversationId)
  // Removed from the group, or it is gone: back to the friends page.
  useEffect(() => {
    if (conversationError?.status === 403 || conversationError?.status === 404) navigate('/app/dm', { replace: true })
  }, [conversationError, navigate])
  const { isUserOnline, getUserStatus } = usePresence()
  // The message being answered stays with its chat while you switch (stores/composerStore).
  const replyTo = useComposerStore((s) => s.replies[conversationId] ?? null)
  const setReplyTo = useCallback((m: Message | null) => useComposerStore.getState().setReply(conversationId, m), [conversationId])
  const [searchQuery, setSearchQuery] = useState('')
  const [reporting, setReporting] = useState<Message | null>(null)
  const { isCreatePollOpen, closeCreatePoll, activePollModalId, closePollDetails } = usePollStore()

  const { currentUser } = useAuth()
  const myId = currentUser?.id
  const group = isGroup(conversation)
  const recipient = conversation?.recipient
  // What the conversation is called: the other person, or the group.
  const recipientName = conversationTitle(conversation, myId) || 'Friend'
  const [membersOpen, setMembersOpen] = useState(false)
  const [addOpen, setAddOpen] = useState(false)
  const addMembers = useAddGroupMembers(conversationId)
  const createConversation = useCreateConversation()

  // "Add people": into this group, or, from a one-to-one conversation, a new group of the
  // two of us and who was picked (this conversation stays as it is).
  async function handleAddPeople(userIds: string[]) {
    try {
      if (group) {
        await addMembers.mutateAsync(userIds)
      } else if (recipient) {
        const res = await createConversation.mutateAsync({ userIds: [recipient.id, ...userIds] })
        navigate(`/app/dm/${res.data.id}`)
      }
      setAddOpen(false)
    } catch (err) {
      const reason = err instanceof Error ? err.message : ''
      toast.error(t(reason === 'not_friends' ? 'dm.group.notFriends' : 'dm.group.failed'))
    }
  }
  // A call with the friend of a one-to-one conversation (not a group's).
  const inThisCall = useVoiceStore((s) => s.activeChannelId === dmRoom(conversationId) && (s.isConnected || s.isConnecting))
  const callGoingOn = useDmCallStore((s) => Boolean(s.calls[conversationId]))
  const canCall = !group && Boolean(recipient) && !inThisCall
  function startCall(video: boolean) {
    if (!canCall) return
    void callFriend(conversationId, recipientName, video, false)
  }
  const isOnline = recipient ? isUserOnline(recipient.id) : false
  const status = recipient ? getUserStatus(recipient.id) : 'offline'

  const {
    messages,
    typing,
    loadingMore,
    hasMore,
    sendMessage,
    editMessage,
    deleteMessage,
    pinMessage,
    unpinMessage,
    suppressEmbeds,
    sendTyping,
    sendStopTyping,
    loadMore,
  } = useDmChannel(
    conversationId,
    Boolean(conversation?.e2ee),
    // With someone of another instance, nothing is sent until it is encrypted.
    Boolean(conversation?.e2eeRequired && !conversation?.e2ee)
  )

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
    useComposerStore.getState().requestEdit(conversationId, last.id)
    return true
  }, [messages, myId, conversationId])
  const [pinnedOpen, setPinnedOpen] = useState(false)

  const filteredMessages = searchQuery.trim()
    ? messages.filter((m) =>
        m.content?.toLowerCase().includes(searchQuery.toLowerCase().trim()) ||
        m.authorName?.toLowerCase().includes(searchQuery.toLowerCase().trim())
      )
    : messages

  return (
    <div className="pixel-stars flex h-full overflow-hidden bg-bg-primary">
    <div className="flex flex-col h-full flex-1 min-w-0 overflow-hidden">
      {/* DM Chat Header */}
      <header
        className="h-12 px-3 sm:px-4 flex items-center justify-between border-b border-line shrink-0 select-none bg-el-header"
      >
        <div className="flex items-center gap-2.5">
          <button
            onClick={useUIStore.getState().openMobileNav}
            className="p-1 -ml-1 text-text-muted hover:text-text-primary md:hidden cursor-pointer shrink-0"
            title={t('friends.openMenu')}
          >
            <Menu size={20} />
          </button>
          {group ? (
            <GroupAvatar iconUrl={conversation?.iconUrl} name={recipientName} size={32} rounded="rounded-full" />
          ) : (
            <div className="relative shrink-0">
              <Avatar.Root className="w-8 h-8 rounded-full overflow-hidden flex items-center justify-center bg-bg-surface">
                <PersonImage src={recipient?.avatarUrl ?? undefined} alt={recipientName} className="w-full h-full object-cover" />
                <Avatar.Fallback className="w-full h-full flex items-center justify-center text-xs font-bold text-white bg-brand">
                  {recipientName[0]?.toUpperCase() ?? '?'}
                </Avatar.Fallback>
              </Avatar.Root>
              <span
                className="absolute -bottom-0.5 -right-0.5 w-2.5 h-2.5 rounded-full border-2 border-bg-secondary"
                style={{
                  background: isOnline ? '#35C98A' : '#858B98',
                }}
              />
            </div>
          )}

          <div className="flex flex-col min-w-0">
            <span className="font-bold text-sm leading-tight text-text-primary truncate" data-testid="dm-title">
              {recipientName}
            </span>
            <span className={`text-[11px] text-text-muted ${group ? '' : 'capitalize'}`}>
              {group
                ? t('dm.group.members', { n: conversation?.members.length ?? 0 })
                : isOnline
                ? getStatusLabel(status !== 'offline' ? status : 'online')
                : t('status.offline')}
            </span>
          </div>
        </div>

        <div className="flex items-center gap-2 sm:gap-3 text-text-secondary">
          {!group && (
            <>
              <button
                type="button"
                onClick={() => startCall(false)}
                disabled={!canCall}
                title={callGoingOn && !inThisCall ? t('dmCall.rejoin') : t('dmPage.voiceCall')}
                aria-label={t('dmPage.voiceCall')}
                data-testid="dm-voice-call"
                className="p-1.5 rounded-lg hover:bg-bg-active text-text-secondary hover:text-text-primary transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-default"
              >
                <Phone size={18} />
              </button>
              <button
                type="button"
                onClick={() => startCall(true)}
                disabled={!canCall}
                title={t('dmPage.videoCall')}
                aria-label={t('dmPage.videoCall')}
                data-testid="dm-video-call"
                className="p-1.5 rounded-lg hover:bg-bg-active text-text-secondary hover:text-text-primary transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-default"
              >
                <Video size={18} />
              </button>
            </>
          )}

          {/* End-to-end encryption: on (a lock), or the way to turn it on. */}
          <EncryptButton conversation={conversation} />

          {/* Group DMs (9.14): add people, and the people of a group. */}
          <button
            onClick={() => setAddOpen(true)}
            title={t('dm.group.addPeople')}
            aria-label={t('dm.group.addPeople')}
            className="p-1.5 rounded-lg hover:bg-bg-active text-text-secondary hover:text-text-primary transition-colors cursor-pointer"
          >
            <UserPlus size={18} />
          </button>
          {group && (
            <button
              onClick={() => setMembersOpen((v) => !v)}
              title={t('dm.group.membersTitle')}
              aria-label={t('dm.group.membersTitle')}
              aria-pressed={membersOpen}
              className={`p-1.5 rounded-lg hover:bg-bg-active transition-colors cursor-pointer ${
                membersOpen ? 'text-text-primary bg-bg-active' : 'text-text-secondary hover:text-text-primary'
              }`}
            >
              <Users size={18} />
            </button>
          )}

          {/* Pinned Messages Popover */}
          <Popover.Root open={pinnedOpen} onOpenChange={setPinnedOpen}>
            <Popover.Trigger asChild>
              <button
                title={t('pins.title')}
                className={`hover:text-white cursor-pointer transition-colors p-1.5 rounded relative ${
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
                        </div>
                        <p className="text-text-secondary text-xs line-clamp-3">{m.content || t('pins.attachment')}</p>
                      </div>
                    ))
                  )}
                </div>
              </Popover.Content>
            </Popover.Portal>
          </Popover.Root>

          {/* Quick search input */}
          <div className="relative hidden sm:block">
            <input
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder={t('dmPage.search')}
              className="w-36 focus:w-56 transition-all pl-2.5 pr-7 py-1 text-xs rounded-lg bg-bg-primary text-text-primary placeholder-text-muted outline-none border border-border/40 focus:border-brand"
            />
            {searchQuery ? (
              <button
                onClick={() => setSearchQuery('')}
                className="absolute right-2 top-1.5 text-text-muted hover:text-white"
              >
                <X size={12} />
              </button>
            ) : (
              <Search size={13} className="absolute right-2 top-1.5 text-text-muted pointer-events-none" />
            )}
          </div>
        </div>
      </header>

      {/* The call with this friend: its stage above the messages (or a bar to go back in). */}
      {!group && <DmCallStage conversationId={conversationId} peerName={recipientName} />}

      {/* Message list */}
      <MessageList
        channelName={recipientName}
        messages={filteredMessages}
        loadingMore={loadingMore}
        hasMore={hasMore}
        onLoadMore={loadMore}
        onEdit={editMessage}
        onDelete={deleteMessage}
        onReact={() => {}}
        onRemoveReact={() => {}}
        onReply={handleReply}
        onVisible={() => {}}
        onPin={pinMessage}
        onSuppressEmbeds={suppressEmbeds}
        onUnpin={unpinMessage}
        onReport={setReporting}
        scope="dm"
      />

      <ReportMessageModal conversationId={conversationId} message={reporting} onClose={() => setReporting(null)} />

      {/* Typing indicator */}
      <TypingIndicator users={typing} />

      {/* Message input */}
      <MessageInput
        draftKey={conversationId}
        enterFocuses
        onEditLast={editLast}
        channelName={group ? recipientName : `@${recipientName}`}
        placeholder={t(group ? 'chat.placeholderGroup' : 'chat.placeholderDm', { name: recipientName })}
        replyTo={replyTo}
        onCancelReply={handleCancelReply}
        onSend={handleSend}
        onTyping={sendTyping}
        onStopTyping={sendStopTyping}
        // Messages need a friendship: the box locks and says so (the server refuses anyway).
        disabled={conversation?.canSend === false}
        disabledReason={t('chat.dmNotFriends', { name: recipientName })}
        members={otherMembers(conversation?.members, myId).map((m) => ({
          id: m.id,
          displayName: m.displayName,
          avatarUrl: m.avatarUrl,
        }))}
      />

      {/* Interactive Polls Modals */}
      <CreatePollModal
        open={isCreatePollOpen}
        onClose={closeCreatePoll}
        channelId={conversationId}
        scope="dm"
        onPollCreated={(pollId, title) => {
          handleSend(`[POLL:${pollId}] ${title}`)
        }}
      />

      <PollDetailsModal
        pollId={activePollModalId}
        onClose={closePollDetails}
        channelName={group ? recipientName : `@${recipientName}`}
      />

      <FriendPickerModal
        open={addOpen}
        mode="add"
        // A group takes who still fits; from a one-to-one conversation the new group
        // already has the two of us.
        max={group ? roomLeft(conversation) : GROUP_MAX - 2}
        exclude={(conversation?.members ?? []).map((m) => m.id)}
        busy={addMembers.isPending || createConversation.isPending}
        onClose={() => setAddOpen(false)}
        onConfirm={handleAddPeople}
      />
    </div>
    {group && membersOpen && conversation && (
      <GroupPanel
        conversation={conversation}
        onClose={() => setMembersOpen(false)}
        onAddPeople={() => setAddOpen(true)}
        onLeft={() => navigate('/app/dm', { replace: true })}
      />
    )}
    </div>
  )
}
