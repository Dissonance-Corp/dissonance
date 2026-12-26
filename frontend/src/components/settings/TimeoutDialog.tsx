/**
 * TimeoutDialog — "Castigo" for one member, from the person menu (Moderação ›) and the
 * moderator view: pick a length (60 s to 1 week). While one is
 * running it says until when and offers to lift it. Same rank rules as kicking (the
 * callers only open it when allowed).
 */

import { useState } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import { Clock } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import type { ServerMemberInfo } from '@/hooks/useServers'
import { useTimeoutMember } from '@/hooks/useMemberOverview'
import { TIMEOUT_OPTIONS, timeoutEndLabel, timeoutLabel, useActiveTimeout } from '@/lib/timeouts'
import { translateApiError } from '@/lib/apiErrors'
import { toast } from '@/stores/toastStore'
import i18n from '@/i18n'


export function TimeoutDialog({
  serverId,
  member,
  onClose,
  onDone,
}: {
  serverId: string
  member: ServerMemberInfo
  onClose: () => void
  /** A timeout was applied (not lifted): assisted moderation records the decision. */
  onDone?: () => void
}) {
  const { t } = useTranslation()
  const timeoutMember = useTimeoutMember()
  const running = useActiveTimeout(member.timedOutUntil)
  const [seconds, setSeconds] = useState<number>(600)

  async function apply(value: number) {
    try {
      await timeoutMember.mutateAsync({ serverId, userId: member.userId, seconds: value })
      toast.success(
        value === 0
          ? t('moderation.timeout.lifted', { name: member.displayName })
          : t('moderation.timeout.done', { name: member.displayName, time: timeoutLabel(value) })
      )
      if (value > 0) onDone?.()
      onClose()
    } catch (err) {
      toast.error(
        t('moderation.timeout.failed'),
        translateApiError(err instanceof Error ? err.message : null, i18n.t('common.tryAgainSentence'))
      )
    }
  }

  return (
    <Dialog.Root open onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/60" />
        <Dialog.Content
          aria-describedby={undefined}
          className="fixed z-[70] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(92vw,24rem)] rounded-xl border border-border bg-bg-primary p-5 text-text-primary shadow-2xl outline-none"
          data-testid="timeout-dialog"
        >
          <Dialog.Title className="flex items-center gap-2 text-base font-semibold">
            <Clock size={17} className="text-moderation" aria-hidden />
            {t('moderation.timeout.title', { name: member.displayName })}
          </Dialog.Title>
          <p className="mt-2 text-sm text-text-secondary">{t('moderation.timeout.body')}</p>

          {running && (
            <div className="mt-4 flex items-center justify-between gap-3 rounded-lg bg-moderation/10 px-3 py-2.5 shadow-[inset_0_0_0_1px_rgba(230,126,34,0.3)]">
              <span className="text-[13px] font-semibold text-text-normal">
                {t('moderation.timeout.until', { time: timeoutEndLabel(running) })}
              </span>
              <button
                type="button"
                onClick={() => apply(0)}
                disabled={timeoutMember.isPending}
                className="h-8 shrink-0 rounded-md bg-bg-surface px-3 text-xs font-bold text-text-primary hover:bg-bg-active cursor-pointer disabled:opacity-60"
              >
                {t('moderation.timeout.lift')}
              </button>
            </div>
          )}

          <p className="mt-4 mb-2 text-[10px] font-extrabold uppercase tracking-[0.1em] text-text-muted">
            {t(running ? 'moderation.timeout.changeLength' : 'moderation.timeout.length')}
          </p>
          <div className="grid grid-cols-3 gap-1.5" role="radiogroup" aria-label={t('moderation.timeout.length')}>
            {TIMEOUT_OPTIONS.map((s) => (
              <button
                key={s}
                type="button"
                role="radio"
                aria-checked={seconds === s}
                onClick={() => setSeconds(s)}
                className={`h-9 rounded-lg text-[13px] font-bold transition-colors cursor-pointer ${
                  seconds === s
                    ? 'bg-moderation text-white'
                    : 'bg-bg-surface text-text-normal hover:bg-bg-active'
                }`}
              >
                {timeoutLabel(s)}
              </button>
            ))}
          </div>


          <div className="mt-5 flex justify-end gap-2">
            <Dialog.Close className="h-9 rounded-md px-4 text-sm font-medium text-text-normal hover:underline cursor-pointer">
              {t('common.cancel')}
            </Dialog.Close>
            <button
              type="button"
              onClick={() => apply(seconds)}
              disabled={timeoutMember.isPending}
              className="h-9 rounded-md bg-moderation px-4 text-sm font-semibold text-white hover:bg-moderation/85 cursor-pointer disabled:opacity-60"
            >
              {t('moderation.timeout.action')}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
