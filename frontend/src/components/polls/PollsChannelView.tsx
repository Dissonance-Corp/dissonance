import { useTranslation } from 'react-i18next'
import { useMemo, useState } from 'react'
import { BarChart3, Menu, Plus } from 'lucide-react'
import { useUIStore } from '@/stores/uiStore'
import { usePollsChannel } from '@/hooks/usePollsChannel'
import { usePollStore, pollsOfChannel, isPollClosed } from '@/stores/pollStore'
import { PollMessageCard } from '@/components/messaging/PollMessageCard'
import { CreatePollModal } from '@/components/modals/CreatePollModal'
import { PollDetailsModal } from '@/components/modals/PollDetailsModal'

type Filter = 'open' | 'closed' | 'all'

const FILTERS: { id: Filter; label: 'poll.filter.open' | 'poll.filter.closed' | 'poll.filter.all' }[] = [
  { id: 'open', label: 'poll.filter.open' },
  { id: 'closed', label: 'poll.filter.closed' },
  { id: 'all', label: 'poll.filter.all' },
]

/** A channel that only lists (and creates) polls, keeping chat channels clean. */
export function PollsChannelView({ channelId, channelName }: { channelId: string; channelName: string }) {
  const { t } = useTranslation()
  const { status } = usePollsChannel(channelId)
  const { openMobileNav } = useUIStore()
  const polls = usePollStore((s) => s.polls)
  const { isCreatePollOpen, openCreatePoll, closeCreatePoll, activePollModalId, openPollDetails, closePollDetails } =
    usePollStore()
  const [filter, setFilter] = useState<Filter>('open')

  const all = useMemo(() => pollsOfChannel(polls, channelId), [polls, channelId])
  const visible = useMemo(
    () =>
      all.filter((p) => {
        if (filter === 'all') return true
        return filter === 'closed' ? isPollClosed(p) : !isPollClosed(p)
      }),
    [all, filter]
  )

  return (
    <div className="flex flex-col h-full">
      <div className="min-h-12 py-1 px-3 sm:px-4 flex items-center justify-between border-b border-line shrink-0 select-none bg-bg-column">
        <div className="flex items-center gap-2 min-w-0">
          <button
            onClick={openMobileNav}
            className="p-1 -ml-1 text-text-muted hover:text-text-primary md:hidden cursor-pointer shrink-0"
            title={t('friends.openMenu')}
          >
            <Menu size={20} />
          </button>
          <BarChart3 size={20} className="text-text-muted shrink-0" />
          <span className="font-bold text-sm leading-tight text-text-primary break-words min-w-0">{channelName}</span>
        </div>
        <button
          type="button"
          onClick={() => openCreatePoll(channelId)}
          className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-brand hover:bg-brand-hover text-white text-xs font-semibold transition-colors cursor-pointer"
        >
          <Plus size={14} /> {t('poll.new')}
        </button>
      </div>

      <div className="px-4 pt-3 flex items-center gap-1.5 shrink-0" role="tablist" aria-label={t('poll.filterAria')}>
        {FILTERS.map((f) => (
          <button
            key={f.id}
            type="button"
            role="tab"
            aria-selected={filter === f.id}
            onClick={() => setFilter(f.id)}
            className={`px-3 py-1 rounded-full text-xs font-semibold transition-colors cursor-pointer ${
              filter === f.id ? 'bg-bg-active text-white' : 'text-text-muted hover:text-text-primary'
            }`}
          >
            {t(f.label)}
          </button>
        ))}
      </div>

      <div className="flex-1 overflow-y-auto px-4 py-3 space-y-3">
        {status === 'loading' && all.length === 0 && (
          <p className="text-sm text-text-muted text-center py-10">{t('poll.loadingList')}</p>
        )}

        {status === 'error' && (
          <p role="alert" className="text-sm text-danger text-center py-10">
            {t('poll.loadFailed')}
          </p>
        )}

        {status === 'ready' && visible.length === 0 && (
          <div className="text-center py-12 space-y-2">
            <p className="text-sm text-text-secondary">
              {all.length === 0
                ? t('poll.empty.all')
                : filter === 'open'
                ? t('poll.empty.open')
                : t('poll.empty.closed')}
            </p>
            {all.length === 0 && (
              <button
                type="button"
                onClick={() => openCreatePoll(channelId)}
                className="text-xs font-semibold text-brand hover:underline cursor-pointer"
              >
                {t('poll.createFirst')}
              </button>
            )}
          </div>
        )}

        {visible.map((poll) => (
          <PollMessageCard key={poll.id} pollId={poll.id} onOpenDetails={openPollDetails} />
        ))}
      </div>

      <CreatePollModal open={isCreatePollOpen} onClose={closeCreatePoll} channelId={channelId} scope="channel" />
      <PollDetailsModal pollId={activePollModalId} onClose={closePollDetails} channelName={channelName} />
    </div>
  )
}
