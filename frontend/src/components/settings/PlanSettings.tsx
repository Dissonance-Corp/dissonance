/**
 * The "Plan" section of the server settings (docs/hosting-plans.md): which hosting plan
 * the server is on, what it uses of each limit, and what else the plan limits. Only on an
 * instance that charges for hosting; every member can read it.
 */

import { Gauge, Loader2 } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { dateLocale } from '@/i18n'
import { usePlan } from '@/hooks/usePlan'
import { isFull, planNotes, usageFraction, usageRows, type PlanName, type UsageRow } from '@/lib/plans'
import { SettingsBody, SettingsHeader, SETTINGS_CARD } from '@/components/settings/SettingsPage'
import { SeatsSettings } from '@/components/settings/SeatsSettings'

export const PLAN_COLOR = '#28A9F5'

/** `owner`: the server is mine (anyone else who pays for seats is a supporter). */
export function PlanSettings({ serverId, planName, owner }: { serverId: string; planName: PlanName; owner: boolean }) {
  const { t } = useTranslation()
  const { data: plan, isLoading, isError } = usePlan(serverId)
  // The server's own `plan` until the details arrive (and if they fail to).
  const name = plan?.plan ?? planName

  return (
    <>
      <SettingsHeader icon={Gauge} color={PLAN_COLOR} title={t('serverSettings.tabs.plan')} subtitle={t(`plan.name.${name}`)} />
      <SettingsBody>
        <div className={`p-4 ${SETTINGS_CARD}`}>
          <span
            className="inline-flex h-6 items-center rounded-md px-2 text-xs font-extrabold uppercase tracking-wider"
            style={{ background: `${PLAN_COLOR}26`, color: PLAN_COLOR }}
          >
            {t(`plan.name.${name}`)}
          </span>
          <p className="mt-2 text-sm text-text-normal">
            {t(`plan.sub.${name}`, {
              seats: plan?.seats ?? 0,
              // A trial: until when, and how many members it takes.
              date: plan?.trialEndsAt
                ? new Date(plan.trialEndsAt).toLocaleDateString(dateLocale(), { day: 'numeric', month: 'short', year: 'numeric' })
                : '…',
              max: typeof plan?.limits.members === 'number' ? plan.limits.members : '…',
            })}
          </p>
        </div>

        {/* Who pays for seats, and buying them (nothing where the instance sells nothing). */}
        <SeatsSettings serverId={serverId} planName={name} owner={owner} />

        {isLoading && (
          <div className="flex h-32 items-center justify-center text-text-muted">
            <Loader2 size={20} className="animate-spin" />
          </div>
        )}
        {isError && <p className="mt-6 text-center text-sm text-text-muted">{t('plan.loadFailed')}</p>}

        {plan && (
          <>
            <div className={`mt-4 overflow-hidden ${SETTINGS_CARD}`}>
              <p className="px-4 pt-3 pb-2 text-[11px] font-extrabold uppercase tracking-wider text-text-muted">{t('plan.usage.title')}</p>
              {usageRows(plan).map((row) => (
                <UsageLine key={row.key} row={row} />
              ))}
            </div>

            {planNotes(plan).length > 0 && (
              <div className={`mt-4 overflow-hidden ${SETTINGS_CARD}`}>
                <p className="px-4 pt-3 pb-2 text-[11px] font-extrabold uppercase tracking-wider text-text-muted">{t('plan.also.title')}</p>
                <ul>
                  {planNotes(plan).map((note) => (
                    <li key={note.key} className="border-t border-line px-4 py-3 text-sm text-text-normal">
                      {t(`plan.also.${note.key}`, 'max' in note ? { max: note.max.toLocaleString() } : undefined)}
                    </li>
                  ))}
                </ul>
              </div>
            )}

            <p className="mt-3 text-xs text-text-muted">{t('plan.kept')}</p>
          </>
        )}
      </SettingsBody>
    </>
  )
}

function UsageLine({ row }: { row: UsageRow }) {
  const { t } = useTranslation()
  const label = t(`plan.usage.${row.key}`)
  const full = isFull(row)
  const amount =
    row.max === null ? t('plan.usage.noLimit', { used: row.used }) : t('plan.usage.of', { used: row.used, max: row.max })

  return (
    <div className="border-t border-line px-4 py-3">
      <div className="flex items-center justify-between gap-3 text-sm">
        <span className="font-semibold text-text-primary">{label}</span>
        <span className="flex items-center gap-2 text-text-secondary">
          {full && (
            <span className="rounded bg-text-danger/15 px-1.5 py-0.5 text-[11px] font-extrabold uppercase tracking-wider text-text-danger">
              {t('plan.usage.full')}
            </span>
          )}
          {amount}
        </span>
      </div>
      {row.max !== null && (
        <div
          role="progressbar"
          aria-label={label}
          aria-valuemin={0}
          aria-valuemax={row.max}
          aria-valuenow={Math.min(row.used, row.max)}
          aria-valuetext={amount}
          className="mt-2 h-1.5 overflow-hidden rounded-full bg-bg-rail"
        >
          <div
            className={`h-full rounded-full ${full ? 'bg-danger' : 'bg-brand'}`}
            style={{ width: `${usageFraction(row) * 100}%` }}
          />
        </div>
      )}
    </div>
  )
}
