import { useEffect, useRef, useState } from 'react'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import { Crown, ImagePlus, LogOut, Trash2, UserMinus, UserPlus, X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { useAuth } from '@/hooks/useAuth'
import { uploadEmojiFile } from '@/hooks/useEmojis'
import { usePresence, getStatusColor } from '@/hooks/usePresence'
import { useRemoveGroupMember, useUpdateGroup, type Conversation } from '@/hooks/useConversations'
import { canRemoveMember, conversationTitle, roomLeft, GROUP_MAX } from '@/lib/groupDm'
import { toast } from '@/stores/toastStore'
import { GroupAvatar } from './GroupAvatar'

/**
 * The side panel of a group DM: its icon and name, which any member changes,
 * and its people. The owner removes others; anyone leaves.
 */
export function GroupPanel({
  conversation,
  onClose,
  onAddPeople,
  onLeft,
}: {
  conversation: Conversation
  onClose: () => void
  onAddPeople: () => void
  /** After I left the group. */
  onLeft: () => void
}) {
  const { t } = useTranslation()
  const { currentUser } = useAuth()
  const myId = currentUser?.id
  const { getUserStatus } = usePresence()
  const update = useUpdateGroup(conversation.id)
  const remove = useRemoveGroupMember(conversation.id)
  const [name, setName] = useState(conversation.name ?? '')
  const [uploading, setUploading] = useState(false)
  const [confirmLeave, setConfirmLeave] = useState(false)
  const fileRef = useRef<HTMLInputElement>(null)

  // Someone else renamed it meanwhile: show theirs.
  useEffect(() => {
    setName(conversation.name ?? '')
  }, [conversation.name])

  const failed = () => toast.error(t('dm.group.failed'))

  function saveName() {
    const next = name.trim()
    if (next === (conversation.name ?? '')) return
    update.mutate({ name: next || null }, { onError: failed })
  }

  async function pickIcon(file: File | undefined) {
    if (!file) return
    setUploading(true)
    try {
      const iconUrl = await uploadEmojiFile(file)
      await update.mutateAsync({ iconUrl })
    } catch {
      failed()
    } finally {
      setUploading(false)
      if (fileRef.current) fileRef.current.value = ''
    }
  }

  function leave() {
    if (!myId) return
    remove.mutate(myId, { onSuccess: onLeft, onError: failed })
  }

  const title = conversationTitle(conversation, myId)

  return (
    <aside className="w-64 shrink-0 h-full flex flex-col border-l border-line bg-bg-column" aria-label={t('dm.group.membersTitle')} data-testid="group-panel">
      <div className="h-12 px-3 flex items-center justify-between border-b border-line shrink-0">
        <span className="text-[11px] font-bold uppercase tracking-wider text-text-muted">
          {t('dm.group.membersCount', { n: conversation.members.length, max: GROUP_MAX })}
        </span>
        <button onClick={onClose} title={t('common.close')} className="p-1 rounded text-text-muted hover:text-text-primary cursor-pointer">
          <X size={16} />
        </button>
      </div>

      <div className="px-3 py-3 border-b border-line space-y-2">
        <div className="flex items-center gap-3">
          <GroupAvatar iconUrl={conversation.iconUrl} name={title} size={48} rounded="rounded-xl" />
          <div className="flex flex-col gap-1 min-w-0">
            <button
              onClick={() => fileRef.current?.click()}
              disabled={uploading}
              className="flex items-center gap-1.5 text-xs text-text-link hover:underline disabled:opacity-50 cursor-pointer"
            >
              <ImagePlus size={13} aria-hidden /> {t('dm.group.changeIcon')}
            </button>
            {conversation.iconUrl && (
              <button
                onClick={() => update.mutate({ iconUrl: null }, { onError: failed })}
                className="flex items-center gap-1.5 text-xs text-text-muted hover:text-danger cursor-pointer"
              >
                <Trash2 size={13} aria-hidden /> {t('dm.group.removeIcon')}
              </button>
            )}
          </div>
          <input ref={fileRef} type="file" accept="image/png,image/jpeg,image/webp,image/gif" hidden onChange={(e) => pickIcon(e.target.files?.[0])} />
        </div>
        <input
          value={name}
          onChange={(e) => setName(e.target.value)}
          onBlur={saveName}
          onKeyDown={(e) => {
            if (e.key === 'Enter') e.currentTarget.blur()
          }}
          maxLength={64}
          placeholder={t('dm.group.namePlaceholder')}
          aria-label={t('dm.group.name')}
          className="w-full px-2.5 py-1.5 rounded text-sm outline-none bg-bg-primary text-text-primary border border-border/40 focus:border-brand"
        />
      </div>

      <div className="flex-1 overflow-y-auto px-2 py-2 space-y-0.5">
        {conversation.members.map((m) => {
          const owner = m.id === conversation.ownerId
          return (
            <div key={m.id} className="group flex items-center gap-2.5 px-2 py-1.5 rounded-lg hover:bg-bg-hover/50" data-testid="group-member">
              <div className="relative shrink-0">
                <Avatar.Root className="w-8 h-8 rounded-full overflow-hidden flex items-center justify-center bg-bg-surface">
                  <PersonImage src={m.avatarUrl ?? undefined} alt={m.displayName} className="w-full h-full object-cover" />
                  <Avatar.Fallback className="w-full h-full flex items-center justify-center text-xs font-bold text-white bg-brand">
                    {m.displayName[0]?.toUpperCase() ?? '?'}
                  </Avatar.Fallback>
                </Avatar.Root>
                <span
                  className="absolute -bottom-0.5 -right-0.5 w-2.5 h-2.5 rounded-full border-2 border-bg-secondary"
                  style={{ background: getStatusColor(getUserStatus(m.id)) }}
                />
              </div>
              <span className="flex-1 min-w-0 truncate text-sm text-text-primary">{m.displayName}</span>
              {owner && (
                <span title={t('dm.group.owner')} className="text-text-warning shrink-0">
                  <Crown size={14} aria-label={t('dm.group.owner')} />
                </span>
              )}
              {canRemoveMember(conversation, myId, m.id) && (
                <button
                  onClick={() => remove.mutate(m.id, { onError: failed })}
                  title={t('dm.group.remove')}
                  aria-label={t('dm.group.remove')}
                  className="p-1 rounded text-text-muted hover:text-danger opacity-0 group-hover:opacity-100 focus-visible:opacity-100 cursor-pointer shrink-0"
                >
                  <UserMinus size={15} />
                </button>
              )}
            </div>
          )
        })}
      </div>

      <div className="px-3 py-3 border-t border-line space-y-2">
        <button
          onClick={onAddPeople}
          disabled={roomLeft(conversation) === 0}
          title={roomLeft(conversation) === 0 ? t('dm.group.full', { max: GROUP_MAX }) : undefined}
          className="w-full flex items-center justify-center gap-2 px-3 py-1.5 rounded text-sm font-semibold bg-bg-surface text-text-primary hover:bg-bg-active disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
        >
          <UserPlus size={15} aria-hidden /> {t('dm.group.addPeople')}
        </button>
        {/* Leaving can't be undone by yourself: a second click confirms. */}
        <button
          onClick={() => (confirmLeave ? leave() : setConfirmLeave(true))}
          onBlur={() => setConfirmLeave(false)}
          disabled={remove.isPending}
          className={`w-full flex items-center justify-center gap-2 px-3 py-1.5 rounded text-sm font-semibold cursor-pointer ${
            confirmLeave ? 'bg-danger text-white' : 'text-danger hover:bg-danger/10'
          }`}
        >
          <LogOut size={15} aria-hidden /> {confirmLeave ? t('dm.group.leaveConfirm') : t('dm.group.leave')}
        </button>
      </div>
    </aside>
  )
}
