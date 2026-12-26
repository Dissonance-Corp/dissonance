import { useState, useMemo } from 'react'
import { useNavigate, useParams } from 'react-router-dom'
import { Users, Plus, Pencil } from 'lucide-react'
import { useHasDraft } from '@/stores/composerStore'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import { useConversations, useCreateConversation, type Conversation } from '@/hooks/useConversations'
import { usePendingRequests } from '@/hooks/useFriends'
import { useAuth } from '@/hooks/useAuth'
import { conversationTitle, groupLineText, isGroupLine, GROUP_MAX } from '@/lib/groupDm'
import { useEncryptedPreview } from '@/e2ee/useE2ee'
import { GroupAvatar } from '@/components/dm/GroupAvatar'
import { FriendPickerModal } from '@/components/dm/FriendPickerModal'
import { toast } from '@/stores/toastStore'
import { usePresence, getStatusLabel, getStatusColor } from '@/hooks/usePresence'
import { useMessagingStore } from '@/stores/messagingStore'
import { StatusBadge } from '@/components/ui/StatusBadge'
import { hideSpoilers } from '@/lib/markdown'
import { useTranslation } from 'react-i18next'

export default function DmSidebar() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const { conversationId } = useParams()
  const { data: conversations = [] } = useConversations()
  const { data: pendingRequests } = usePendingRequests()
  const { getUserStatus } = usePresence()
  const [newDmOpen, setNewDmOpen] = useState(false)

  const sortedConversations = useMemo(() => {
    return [...conversations].sort((a, b) => {
      const timeA = a.lastMessage?.insertedAt || a.insertedAt
      const timeB = b.lastMessage?.insertedAt || b.insertedAt
      return new Date(timeB).getTime() - new Date(timeA).getTime()
    })
  }, [conversations])

  const pendingCount = (pendingRequests?.incoming.length ?? 0)

  return (
    <div className="pixel-clear flex flex-col h-full select-none bg-el-sidebar text-text-secondary">
      {/* Top search bar and new DM button */}
      {/* 48px, like every other header, so it lines up with the conversation header on the right */}
      <div className="h-12 px-3 flex items-center justify-between gap-2 border-b border-line shrink-0">
        <button
          onClick={() => setNewDmOpen(true)}
          data-tour="search"
          className="flex-1 min-w-0 h-9 px-3 rounded-lg text-xs text-left transition-all flex items-center gap-2 cursor-pointer bg-bg-primary border border-border/40 text-text-muted hover:text-text-primary hover:border-brand"
        >
          <span className="truncate text-xs font-medium">{t('dm.findOrStart')}</span>
        </button>
        <button
          onClick={() => setNewDmOpen(true)}
          title={t('dm.new')}
          className="w-9 h-9 rounded-lg bg-bg-surface hover:bg-bg-active text-text-secondary hover:text-white flex items-center justify-center transition-colors cursor-pointer border border-border/40 shrink-0"
        >
          <Plus size={18} />
        </button>
      </div>

      <div className="flex-1 overflow-y-auto px-2 py-2 space-y-1">
        {/* Friends Item */}
        <button
          onClick={() => navigate('/app/friends')}
          className={`flex items-center gap-3 w-full px-3 py-2 rounded-lg text-sm font-medium transition-colors cursor-pointer ${
            !conversationId
              ? 'bg-bg-active text-white font-semibold'
              : 'text-text-muted hover:bg-bg-hover/50 hover:text-text-primary'
          }`}
        >
          <Users size={18} className="shrink-0" />
          <span className="flex-1 text-left text-sm font-medium">{t('dm.friends')}</span>
          {pendingCount > 0 && (
            <span
              className="px-1.5 py-0.5 rounded-full text-[10px] font-bold leading-none bg-danger text-white"
            >
              {pendingCount}
            </span>
          )}
        </button>

        {/* Section Header */}
        <div className="flex items-center justify-between pt-4 pb-1 px-3 text-[11px] font-bold uppercase tracking-wider text-text-muted hover:text-text-primary">
          <span>{t('dm.title')}</span>
          <button
            onClick={() => setNewDmOpen(true)}
            className="hover:text-white transition-colors cursor-pointer"
            title={t('dm.create')}
            aria-label={t('dm.create')}
          >
            <Plus size={16} />
          </button>
        </div>

        {/* Conversation list */}
        {sortedConversations.length === 0 ? (
          <div className="px-3 py-6 text-xs text-center text-text-muted">
            {t('dm.none')} {t('dm.startHint')}
          </div>
        ) : (
          sortedConversations.map((conv) => {
            const active = conv.id === conversationId
            const status = conv.recipient ? getUserStatus(conv.recipient.id) : 'offline'
            return (
              <ConversationItem
                key={conv.id}
                conversation={conv}
                active={active}
                status={status}
                onClick={() => navigate(`/app/dm/${conv.id}`)}
              />
            )
          })
        )}
      </div>

      <NewDmModal open={newDmOpen} onClose={() => setNewDmOpen(false)} />
    </div>
  )
}

function ConversationItem({
  conversation,
  active,
  status,
  onClick,
}: {
  conversation: Conversation
  active: boolean
  status: string
  onClick: () => void
}) {
  const { recipient, lastMessage } = conversation
  const { currentUser } = useAuth()
  const title = conversationTitle(conversation, currentUser?.id)
  const statusColor = getStatusColor(status)
  // Under the name when there is no message to show: the person's status, or the group's size.
  const statusLabel = recipient ? getStatusLabel(status) : ''
  const unread = useMessagingStore((s) => s.unread[conversation.id] || 0)
  // Unsent text left in this conversation (9.3).
  const hasDraft = useHasDraft(conversation.id)
  const { t } = useTranslation()
  // An encrypted last message: its text if this browser decrypted it, a neutral line if not.
  const encryptedPreview = useEncryptedPreview(lastMessage)

  return (
    <button
      onClick={onClick}
      className={`group flex items-center justify-between gap-3 w-full px-2.5 py-2 rounded-xl text-sm transition-all text-left cursor-pointer ${
        active
          ? 'bg-bg-active text-white font-semibold shadow-xs'
          : unread > 0
          ? 'text-text-primary font-semibold hover:bg-bg-hover'
          : 'text-text-muted hover:bg-bg-hover/50 hover:text-text-primary'
      }`}
    >
      <div className="flex items-center gap-3 min-w-0 flex-1">
        {recipient ? (
          <div className="relative shrink-0">
            <Avatar.Root className="w-9 h-9 rounded-[10px] overflow-hidden flex items-center justify-center bg-bg-surface">
              <PersonImage src={recipient.avatarUrl ?? undefined} alt={title} className="w-full h-full object-cover" />
              <Avatar.Fallback className="w-full h-full flex items-center justify-center text-xs font-bold text-white bg-brand">
                {title[0]?.toUpperCase() ?? '?'}
              </Avatar.Fallback>
            </Avatar.Root>
            <StatusBadge color={statusColor} surface="var(--color-bg-column)" userId={recipient.id} />
          </div>
        ) : (
          <GroupAvatar iconUrl={conversation.iconUrl} name={title} />
        )}

        <div className="flex-1 min-w-0">
          <p className={`text-sm truncate font-medium ${active || unread > 0 ? 'text-text-primary font-bold' : 'text-text-secondary group-hover:text-text-primary'}`}>
            {title}
          </p>
          <p className="text-xs truncate text-text-muted">
            {hasDraft && !active ? (
              <span className="inline-flex items-center gap-1" data-testid="dm-draft">
                <Pencil size={11} className="shrink-0" aria-hidden />
                {t('chat.draft')}
              </span>
            ) : (
              (encryptedPreview !== null && hideSpoilers(encryptedPreview)) ||
              (lastMessage?.content && hideSpoilers(lastMessage.content)) ||
              (lastMessage?.kind === 'call' && t('dmCall.lastMessage')) ||
              (lastMessage && isGroupLine(lastMessage.kind)
                ? groupLineText(t, lastMessage.kind, conversation.members.find((m) => m.id === lastMessage.authorId)?.displayName ?? t('chat.unknownUser'), undefined)
                : statusLabel || t('dm.group.members', { n: conversation.members.length }))
            )}
          </p>
        </div>
      </div>

      {unread > 0 && !active && (
        <span className="min-w-[18px] h-[18px] px-1 rounded-full text-[10px] font-bold bg-danger text-white shrink-0 flex items-center justify-center shadow animate-in fade-in zoom-in duration-150">
          {unread > 99 ? '99+' : unread}
        </span>
      )}
    </button>
  )
}

function NewDmModal({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const createConversation = useCreateConversation()

  // One friend: the conversation with them. Two or more: a new group.
  async function handleConfirm(userIds: string[], name: string) {
    try {
      const res = await createConversation.mutateAsync(userIds.length === 1 ? userIds[0] : { userIds, ...(name ? { name } : {}) })
      onClose()
      navigate(`/app/dm/${res.data.id}`)
    } catch (err) {
      console.error('Failed to create DM:', err)
      toast.error(t('dm.group.failed'))
    }
  }

  return (
    <FriendPickerModal
      open={open}
      mode="new"
      max={GROUP_MAX - 1}
      busy={createConversation.isPending}
      onClose={onClose}
      onConfirm={handleConfirm}
    />
  )
}
