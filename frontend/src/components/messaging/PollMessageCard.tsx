/**
 * PollMessageCard — Compact interactive card rendered inside the channel chat history.
 *
 * Avoids polluting the channel with multiple messages while giving an instant preview
 * of votes and a button to open the isolated discussion thread.
 */

import { useTranslation } from 'react-i18next'
import { useEffect } from 'react'
import {
  Calendar,
  Check,
  MessageSquare,
  ChevronRight,
} from 'lucide-react'
import { PollEventBanner, MomentMark } from '@/components/polls/PollEventBanner'
import { usePollStore, isPollClosed } from '@/stores/pollStore'
import { useAuth } from '@/hooks/useAuth'

interface Props {
  pollId: string
  onOpenDetails: (pollId: string) => void
}

export function PollMessageCard({ pollId, onOpenDetails }: Props) {
  const { t } = useTranslation()
  const { currentUser } = useAuth()
  const poll = usePollStore((s) => s.polls[pollId])
  const unavailable = usePollStore((s) => s.unavailable[pollId])
  const loadPoll = usePollStore((s) => s.loadPoll)
  const vote = usePollStore((s) => s.vote)

  useEffect(() => {
    void loadPoll(pollId)
  }, [pollId, loadPoll])

  if (!poll) {
    return (
      <div className="p-3 rounded-xl bg-bg-secondary border border-border/40 text-xs text-text-muted max-w-md">
        📊 {t(unavailable ? 'poll.unavailable' : 'poll.loading')}
      </div>
    )
  }

  const closed = isPollClosed(poll)
  const totalVotes = poll.options.reduce((acc, opt) => acc + opt.votes.length, 0)
  const uniqueVoters = new Set(poll.options.flatMap((o) => o.votes)).size

  function handleVote(optionId: string, e: React.MouseEvent) {
    e.stopPropagation()
    if (!currentUser || closed) return
    void vote(poll.id, optionId)
  }

  return (
    <div
      onClick={() => onOpenDetails(poll.id)}
      className="mt-1.5 p-4 rounded-2xl bg-bg-secondary hover:bg-bg-secondary/90 border border-border/60 hover:border-border transition-all max-w-lg shadow-lg cursor-pointer group/card select-none"
    >
      {/* Header */}
      <div className="flex items-start justify-between gap-3 mb-3">
        <div className="flex items-start gap-2.5 min-w-0">
          <div className="w-8 h-8 rounded-lg bg-brand/20 text-brand flex items-center justify-center shrink-0 mt-0.5">
            <Calendar size={18} />
          </div>
          <div className="min-w-0">
            <h4 className="text-sm sm:text-base font-bold text-text-primary group-hover/card:text-white transition-colors truncate">
              {poll.title}
            </h4>
            <p className="text-[11px] text-text-muted truncate">
              Enquete criada por <span className="text-text-secondary font-semibold">{poll.authorName}</span> ·{' '}
              {t('poll.votes', { count: uniqueVoters })}
            </p>
          </div>
        </div>

        <span
          className={`px-2 py-0.5 rounded-full text-[10px] font-bold shrink-0 ${
            closed
              ? 'bg-text-muted/20 text-text-muted'
              : 'bg-success/15 text-text-success'
          }`}
        >
          {t(closed ? 'poll.closed' : 'poll.open')}
        </span>
      </div>

      {/* Options preview */}
      <div className="space-y-2 mb-3">
        {poll.options.slice(0, 4).map((opt) => {
          const count = opt.votes.length
          const pct = totalVotes > 0 ? Math.round((count / totalVotes) * 100) : 0
          const hasVoted = Boolean(currentUser && opt.votes.includes(currentUser.id))

          return (
            <div
              key={opt.id}
              onClick={(e) => handleVote(opt.id, e)}
              className={`p-2.5 rounded-xl border transition-all text-xs ${
                hasVoted
                  ? 'bg-brand/10 border-brand/60'
                  : 'bg-bg-primary border-border/40 hover:border-border'
              }`}
            >
              <div className="flex items-center justify-between mb-1.5 font-medium">
                <div className="flex items-center gap-2 min-w-0">
                  <div
                    className={`w-3.5 h-3.5 rounded-full flex items-center justify-center shrink-0 ${
                      hasVoted
                        ? 'bg-brand text-white'
                        : 'border border-border text-transparent'
                    }`}
                  >
                    <Check size={8} strokeWidth={3} />
                  </div>
                  {opt.startsAt && <MomentMark startsAt={opt.startsAt} won={poll.event?.optionId === opt.id} />}
                  <span className={`truncate ${hasVoted ? 'text-white font-bold' : 'text-text-primary'}`}>
                    {opt.text}
                  </span>
                </div>
                <span className="text-[11px] font-semibold text-text-muted shrink-0">
                  {t('poll.votes', { count })}
                </span>
              </div>

              {/* Progress track */}
              <div className="w-full h-1.5 rounded-full bg-bg-secondary overflow-hidden">
                <div
                  className="h-full rounded-full transition-all duration-300"
                  style={{
                    width: `${pct}%`,
                    backgroundColor: '#7667F5',
                  }}
                />
              </div>
            </div>
          )
        })}

        {poll.options.length > 4 && (
          <p className="text-[11px] text-text-muted text-center pt-0.5">
            + {poll.options.length - 4} outras opções...
          </p>
        )}
      </div>

      {poll.event && <PollEventBanner event={poll.event} className="mb-3" />}

      {/* Footer Actions */}
      <div className="pt-2 border-t border-border/40 flex items-center justify-between gap-2 text-xs">
        {poll.allowComments ? (
          <button
            onClick={(e) => {
              e.stopPropagation()
              onOpenDetails(poll.id)
            }}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-bg-surface hover:bg-bg-active text-text-secondary hover:text-text-primary transition-colors font-medium cursor-pointer"
          >
            <MessageSquare size={14} className="text-brand" />
            <span>
              {poll.comments.length > 0
                ? t('poll.comments', { count: poll.comments.length })
                : t('poll.discussion')}
            </span>
          </button>
        ) : (
          <span className="text-[11px] text-text-muted">{t('poll.commentsOff')}</span>
        )}

        <button
          onClick={(e) => {
            e.stopPropagation()
            onOpenDetails(poll.id)
          }}
          className="flex items-center gap-1 text-brand hover:text-text-brand font-bold text-xs transition-colors cursor-pointer"
        >
          <span>{t('poll.openPoll')}</span>
          <ChevronRight size={14} />
        </button>
      </div>
    </div>
  )
}
