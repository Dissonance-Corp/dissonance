import { useState } from 'react'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import * as Dialog from '@radix-ui/react-dialog'
import { Check } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { useFriends } from '@/hooks/useFriends'
import { usePresence } from '@/hooks/usePresence'

/**
 * Pick friends, for a new conversation or to add to a group.
 *
 * New conversation (`mode="new"`): one friend opens the one-to-one conversation; two or
 * more create a group, and a name can be given. Adding (`mode="add"`): the friends go
 * into the group; who is already in it isn't offered. `max` is how many can be picked.
 */
export function FriendPickerModal({
  open,
  mode,
  max,
  exclude = [],
  busy = false,
  onClose,
  onConfirm,
}: {
  open: boolean
  mode: 'new' | 'add'
  max: number
  /** Ids not offered (already in the group). */
  exclude?: string[]
  busy?: boolean
  onClose: () => void
  onConfirm: (userIds: string[], name: string) => void
}) {
  const { t } = useTranslation()
  const { data: friends = [] } = useFriends()
  const { isUserOnline } = usePresence()
  const [search, setSearch] = useState('')
  const [picked, setPicked] = useState<string[]>([])
  const [name, setName] = useState('')

  const offered = friends.filter((f) => !exclude.includes(f.id))
  const query = search.toLowerCase()
  const filtered = offered.filter(
    (f) => f.displayName.toLowerCase().includes(query) || (f.email ?? f.username ?? '').toLowerCase().includes(query)
  )
  const full = picked.length >= max
  const group = mode === 'new' && picked.length >= 2

  function toggle(id: string) {
    setPicked((now) => (now.includes(id) ? now.filter((x) => x !== id) : now.length >= max ? now : [...now, id]))
  }

  function close() {
    setSearch('')
    setPicked([])
    setName('')
    onClose()
  }

  const confirmLabel = mode === 'add' ? t('dm.group.add') : group ? t('dm.group.create') : t('dm.group.open')

  return (
    <Dialog.Root
      open={open}
      onOpenChange={(v) => {
        if (!v) close()
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-black/70" />
        <Dialog.Content className="fixed z-50 top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-full max-w-md rounded-lg p-5 shadow-2xl"
          style={{ background: 'var(--color-bg-tertiary)' }}
        >
          <Dialog.Title className="text-lg font-bold mb-1 text-text-primary">
            {mode === 'add' ? t('dm.group.addPeople') : t('dm.pickFriend')}
          </Dialog.Title>
          <Dialog.Description className="text-xs mb-3 text-text-muted">
            {mode === 'add' ? t('dm.group.addHint', { n: max }) : t('dm.group.pickHint', { max: max + 1 })}
          </Dialog.Description>

          <input
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder={t('dm.searchFriends')}
            className="w-full px-3 py-2 rounded text-sm outline-none mb-3 bg-bg-primary text-text-primary border border-border"
            autoFocus
          />

          <div className="max-h-60 overflow-y-auto space-y-1 p-0.5" role="listbox" aria-multiselectable>
            {filtered.length === 0 ? (
              <p className="text-xs py-4 text-center text-text-muted">{t(friends.length === 0 ? 'dm.noFriends' : offered.length === 0 ? 'dm.group.noneLeft' : 'dm.noFriendFound')}</p>
            ) : (
              filtered.map((friend) => {
                const online = isUserOnline(friend.id)
                const on = picked.includes(friend.id)
                return (
                  <button
                    key={friend.id}
                    role="option"
                    aria-selected={on}
                    disabled={!on && full}
                    onClick={() => toggle(friend.id)}
                    className={`flex items-center gap-3 w-full px-3 py-2 rounded text-sm transition-all text-left bg-bg-secondary cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed ${
                      on ? 'ring-1 ring-brand' : 'hover:opacity-90'
                    }`}
                  >
                    <div className="relative shrink-0">
                      <Avatar.Root className="w-8 h-8 rounded-full overflow-hidden flex items-center justify-center bg-bg-surface">
                        <PersonImage src={friend.avatarUrl ?? undefined} alt={friend.displayName} className="w-full h-full object-cover" />
                        <Avatar.Fallback className="w-full h-full flex items-center justify-center text-xs font-bold text-white bg-brand">
                          {friend.displayName[0]?.toUpperCase()}
                        </Avatar.Fallback>
                      </Avatar.Root>
                      <span
                        className="absolute -bottom-0.5 -right-0.5 w-2.5 h-2.5 rounded-full border-2 border-bg-secondary"
                        style={{ background: online ? 'var(--color-online)' : 'var(--color-text-muted)' }}
                      />
                    </div>
                    <div className="flex-1 min-w-0">
                      <p className="font-medium text-sm truncate text-text-primary">{friend.displayName}</p>
                      <p className="text-xs truncate text-text-muted">{friend.email ?? (friend.username ? `@${friend.username}` : '')}</p>
                    </div>
                    <span
                      className={`w-5 h-5 rounded flex items-center justify-center border shrink-0 ${
                        on ? 'bg-brand border-brand text-white' : 'border-border text-transparent'
                      }`}
                      aria-hidden
                    >
                      <Check size={14} />
                    </span>
                  </button>
                )
              })
            )}
          </div>

          {full && <p className="text-xs mt-2 text-text-warning">{t('dm.group.full', { max: mode === 'add' ? max + exclude.length : max + 1 })}</p>}

          {group && (
            <input
              value={name}
              onChange={(e) => setName(e.target.value)}
              maxLength={64}
              placeholder={t('dm.group.namePlaceholder')}
              aria-label={t('dm.group.name')}
              className="w-full px-3 py-2 rounded text-sm outline-none mt-3 bg-bg-primary text-text-primary border border-border"
            />
          )}

          <div className="flex justify-end gap-2 mt-4">
            <button onClick={close} className="px-3 py-1.5 rounded text-sm text-text-secondary hover:text-text-primary cursor-pointer">
              {t('common.cancel')}
            </button>
            <button
              disabled={picked.length === 0 || busy}
              onClick={() => onConfirm(picked, name.trim())}
              className="px-4 py-1.5 rounded text-sm font-semibold bg-brand text-white hover:bg-brand-hover disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
            >
              {confirmLabel}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
