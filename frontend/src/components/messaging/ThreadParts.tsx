/**
 * Threads, the small pieces: the summary under the message a thread started from,
 * and the dialog that names a thread (start or rename).
 */

import { useState } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import { ChevronRight, MessagesSquare } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import type { ThreadSummary } from '@/stores/messagingStore'
import { timeAgo } from '@/lib/datetime'

/** "{name} · 12 mensagens · última há 5 min", under the message; a click opens the thread. */
export function ThreadChip({ thread, onOpen }: { thread: ThreadSummary; onOpen: () => void }) {
  const { t } = useTranslation()
  const last = thread.lastMessageAt ? t('thread.lastAt', { time: timeAgo(thread.lastMessageAt) }) : t('thread.noMessages')
  return (
    <button
      type="button"
      onClick={onOpen}
      data-testid="thread-chip"
      className="mt-1.5 flex max-w-[432px] items-center gap-2.5 rounded-lg border border-line bg-bg-secondary px-3 py-2 text-left hover:border-brand/50 hover:bg-bg-surface cursor-pointer"
    >
      <MessagesSquare size={16} className="shrink-0 text-brand" aria-hidden />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-sm font-bold text-text-primary">{thread.name}</span>
        <span className="block text-xs text-text-muted">
          {t('thread.messages', { count: thread.messageCount })} · {last}
          {thread.archived && ` · ${t('thread.archived')}`}
        </span>
      </span>
      <ChevronRight size={15} className="shrink-0 text-text-muted" aria-hidden />
    </button>
  )
}

/** The name of a thread: when starting one (from the message's first line) or renaming. */
export function ThreadNameDialog({
  title,
  initial,
  action,
  busy,
  onSubmit,
  onClose,
}: {
  title: string
  initial: string
  action: string
  busy: boolean
  onSubmit: (name: string) => void
  onClose: () => void
}) {
  const { t } = useTranslation()
  const [name, setName] = useState(initial)
  return (
    <Dialog.Root open onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/60" />
        <Dialog.Content
          aria-describedby={undefined}
          className="fixed z-[70] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(92vw,26rem)] rounded-xl border border-border bg-bg-primary p-5 text-text-primary shadow-2xl outline-none"
          data-testid="thread-name-dialog"
        >
          <Dialog.Title className="flex items-center gap-2 text-base font-semibold">
            <MessagesSquare size={17} className="text-brand" aria-hidden />
            {title}
          </Dialog.Title>
          <form
            className="mt-4 flex flex-col gap-4"
            onSubmit={(e) => {
              e.preventDefault()
              if (name.trim()) onSubmit(name.trim())
            }}
          >
            <label className="flex flex-col gap-1.5">
              <span className="text-[11px] font-bold uppercase tracking-wide text-text-muted">{t('thread.name')}</span>
              <input
                value={name}
                onChange={(e) => setName(e.target.value.slice(0, 100))}
                autoFocus
                maxLength={100}
                className="w-full rounded-lg border border-line bg-bg-rail px-3 py-2.5 text-sm text-text-primary outline-none focus:border-brand"
              />
            </label>
            <div className="flex justify-end gap-2">
              <Dialog.Close className="h-9 rounded-md px-4 text-sm font-medium text-text-normal hover:underline cursor-pointer">
                {t('common.cancel')}
              </Dialog.Close>
              <button
                type="submit"
                disabled={busy || !name.trim()}
                className="h-9 rounded-md bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover cursor-pointer disabled:opacity-50"
              >
                {action}
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
