/**
 * The channel header's "Tópicos": the channel's threads, active first then
 * archived, each with its count and last activity; a click opens it beside the channel.
 */

import { useState } from 'react'
import * as Popover from '@radix-ui/react-popover'
import { MessagesSquare } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { useChannelThreads } from '@/hooks/useThreads'
import { useThreadStore } from '@/stores/threadStore'
import type { ThreadSummary } from '@/stores/messagingStore'
import { timeAgo } from '@/lib/datetime'

export function ThreadsButton({ channelId }: { channelId: string }) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const threads = useChannelThreads(open ? channelId : null)
  const openThread = useThreadStore((s) => s.openThread)
  const list = threads.data ?? []
  const active = list.filter((x) => !x.archived)
  const archived = list.filter((x) => x.archived)

  const row = (x: ThreadSummary) => (
    <button
      key={x.id}
      type="button"
      onClick={() => {
        setOpen(false)
        openThread(x.id, channelId)
      }}
      data-testid="thread-row"
      className="flex w-full flex-col rounded-lg px-2.5 py-2 text-left hover:bg-bg-hover cursor-pointer"
    >
      <span className="truncate text-sm font-bold text-text-primary">{x.name}</span>
      <span className="text-xs text-text-muted">
        {t('thread.messages', { count: x.messageCount })}
        {x.lastMessageAt && ` · ${t('thread.lastAt', { time: timeAgo(x.lastMessageAt) })}`}
      </span>
    </button>
  )

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button
          type="button"
          title={t('thread.list')}
          aria-label={t('thread.list')}
          className="relative flex size-8 items-center justify-center rounded-lg hover:bg-bg-surface hover:text-white cursor-pointer transition-colors"
        >
          <MessagesSquare size={18} />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          side="bottom"
          align="end"
          className="z-50 flex max-h-96 w-80 flex-col rounded-xl border border-border bg-bg-surface p-3 text-text-primary shadow-2xl"
          data-testid="threads-popover"
        >
          <p className="mb-2 flex items-center gap-1.5 border-b border-border pb-2 text-sm font-bold">
            <MessagesSquare size={15} className="text-brand" /> {t('thread.list')}
          </p>
          <div className="overflow-y-auto">
            {threads.isLoading && <p className="py-6 text-center text-xs text-text-muted">{t('common.loading')}</p>}
            {threads.isSuccess && list.length === 0 && <p className="py-6 text-center text-xs text-text-muted">{t('thread.none')}</p>}
            {active.map(row)}
            {archived.length > 0 && (
              <>
                <p className="mt-2 px-2.5 pb-1 text-[11px] font-bold uppercase tracking-wide text-text-muted">{t('thread.archivedList')}</p>
                {archived.map(row)}
              </>
            )}
          </div>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}
