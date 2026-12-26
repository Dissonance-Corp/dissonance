/**
 * ReactionsDialog — who reacted to a message, one tab per emoji, from the
 * message menu. Names come from the server's members (cached); someone who left shows
 * as "someone".
 */

import { useState } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import { X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { Emoji } from '@/components/ui/Emoji'
import { useReactors } from '@/hooks/useMemberColor'
import type { Message } from '@/stores/messagingStore'

export function ReactionsDialog({ message, onClose }: { message: Message; onClose: () => void }) {
  const { t } = useTranslation()
  const reactors = useReactors()
  const [tab, setTab] = useState(message.reactions[0]?.emoji ?? '')
  const current = message.reactions.find((r) => r.emoji === tab) ?? message.reactions[0]
  const people = current ? reactors(current.userIds) : []

  return (
    <Dialog.Root open onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/60" />
        <Dialog.Content
          aria-describedby={undefined}
          className="fixed z-[70] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(92vw,26rem)] max-h-[80dvh] flex flex-col rounded-xl border border-border bg-bg-primary text-text-primary shadow-2xl outline-none"
          data-testid="reactions-dialog"
        >
          <div className="flex items-center justify-between px-4 pt-4 pb-2">
            <Dialog.Title className="text-base font-semibold">{t('chat.reactionsTitle')}</Dialog.Title>
            <Dialog.Close
              aria-label={t('common.close')}
              className="flex size-7 items-center justify-center rounded-lg text-text-secondary hover:bg-bg-surface hover:text-text-primary cursor-pointer"
            >
              <X size={15} />
            </Dialog.Close>
          </div>

          {/* One tab per emoji, with its count. */}
          <div className="flex flex-wrap gap-1.5 px-4 pb-3 border-b border-line" role="tablist">
            {message.reactions.map((r) => (
              <button
                key={r.emoji}
                type="button"
                role="tab"
                aria-selected={r.emoji === current?.emoji}
                onClick={() => setTab(r.emoji)}
                className={`flex items-center gap-1.5 rounded-md px-2.5 py-1 text-xs font-semibold transition-colors cursor-pointer ${
                  r.emoji === current?.emoji ? 'bg-brand/20 text-text-brand' : 'bg-bg-surface text-text-secondary hover:bg-bg-hover'
                }`}
              >
                <Emoji emoji={r.emoji} size="16px" />
                {r.count}
              </button>
            ))}
          </div>

          <ul className="min-h-0 flex-1 overflow-y-auto p-2" role="tabpanel">
            {people.map((p) => {
              const name = p.name ?? t('chat.someone')
              return (
                <li key={p.userId} className="flex items-center gap-3 rounded-lg px-2 py-1.5 hover:bg-bg-surface/60">
                  <Avatar.Root className="size-8 shrink-0 overflow-hidden rounded-lg bg-bg-surface">
                    <PersonImage src={p.avatarUrl ?? undefined} alt="" className="size-full object-cover" />
                    <Avatar.Fallback className="flex size-full items-center justify-center bg-brand text-xs font-semibold text-white">
                      {name[0]?.toUpperCase()}
                    </Avatar.Fallback>
                  </Avatar.Root>
                  <span className={`truncate text-sm font-semibold ${p.name ? '' : 'italic text-text-muted'}`}>{name}</span>
                </li>
              )
            })}
          </ul>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
