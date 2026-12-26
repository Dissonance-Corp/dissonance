/**
 * Under the servers: the last few people who sent me a direct message (`lib/recentDms`), each
 * opening their conversation. The others are in the DM list, behind the key at the top.
 */
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import { useMatch, useNavigate } from 'react-router-dom'
import { useTranslation } from 'react-i18next'
import { PersonContextMenu } from '@/components/people/PersonContextMenu'
import { StatusBadge } from '@/components/ui/StatusBadge'
import { useConversations, type Conversation, type ConversationRecipient } from '@/hooks/useConversations'
import { getStatusColor, usePresence } from '@/hooks/usePresence'
import { recentSenders } from '@/lib/recentDms'
import { useMessagingStore } from '@/stores/messagingStore'

export function RailDms() {
  const { t } = useTranslation()
  const { data: conversations = [] } = useConversations()
  const open = useMatch('/app/dm/:conversationId')?.params.conversationId
  const { getUserStatus } = usePresence()
  const recent = recentSenders(conversations)
  if (recent.length === 0) return null
  return (
    <>
      <div className="w-8 h-[2px] mx-auto rounded my-0.5 bg-line" />
      <div role="group" aria-label={t('dm.title')} className="flex flex-col items-center gap-2 w-full" data-testid="rail-dms">
        {recent.map((c) => (
          <DmTile key={c.id} conversation={c} person={c.recipient} active={c.id === open} status={getUserStatus(c.recipient.id)} />
        ))}
      </div>
    </>
  )
}

function DmTile({
  conversation,
  person,
  active,
  status,
}: {
  conversation: Conversation
  person: ConversationRecipient
  active: boolean
  status: string
}) {
  const navigate = useNavigate()
  const unread = useMessagingStore((s) => s.unread[conversation.id] || 0)
  return (
    <PersonContextMenu userId={person.id} displayName={person.displayName}>
      <div className="relative group flex items-center justify-center w-full">
        <span
          className={`absolute left-0 w-1 bg-white rounded-r transition-all duration-200 ${
            active
              ? 'h-10 opacity-100'
              : unread > 0
                ? 'h-2 opacity-100 group-hover:h-5'
                : 'h-2 opacity-0 group-hover:opacity-100 group-hover:h-5'
          }`}
        />
        <button
          type="button"
          onClick={() => navigate(`/app/dm/${conversation.id}`)}
          title={person.displayName}
          aria-label={person.displayName}
          aria-current={active ? 'page' : undefined}
          data-testid="rail-dm"
          className="relative w-12 h-12 cursor-pointer rounded-[10px]"
        >
          <Avatar.Root className="flex w-full h-full items-center justify-center overflow-hidden rounded-[10px] bg-bg-surface">
            <PersonImage src={person.avatarUrl ?? undefined} alt="" className="w-full h-full object-cover" />
            <Avatar.Fallback className="flex w-full h-full items-center justify-center bg-brand text-sm font-bold text-white">
              {person.displayName[0]?.toUpperCase() ?? '?'}
            </Avatar.Fallback>
          </Avatar.Root>
          <StatusBadge color={getStatusColor(status)} surface="var(--color-bg-rail)" userId={person.id} />
          {unread > 0 && (
            <span
              data-testid="rail-dm-unread"
              className="absolute -top-1 -right-1 min-w-4 h-4 px-[3px] pb-0.5 rounded-[5px] bg-danger text-white text-[9px] font-extrabold leading-none tabular-nums flex items-center justify-center border-2 border-bg-rail shadow animate-in fade-in zoom-in duration-150"
            >
              {unread > 99 ? '99+' : unread}
            </span>
          )}
        </button>
      </div>
    </PersonContextMenu>
  )
}
