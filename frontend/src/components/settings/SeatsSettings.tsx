/**
 * The seats part of the server's Plan page (docs/hosting-plans.md): who pays for seats,
 * and, for whoever may buy, the form that leads to the payment provider's page. Shown only
 * where the instance charges for hosting.
 */

import { useState } from 'react'
import { Loader2 } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { dateLocale } from '@/i18n'
import { useBilling, useCancelSubscription, useStartCheckout } from '@/hooks/useBilling'
import { errorMessage, translateApiError } from '@/lib/apiErrors'
import { clampSeats, formatMoney, openCheckout, termsLink, type Billing, type BillingCycle, type BillingSubscription } from '@/lib/billing'
import type { PlanName } from '@/lib/plans'
import { SETTINGS_CARD } from '@/components/settings/SettingsPage'
import { toast } from '@/stores/toastStore'

const CARD_TITLE = 'text-[11px] font-extrabold uppercase tracking-wider text-text-muted'

/** `owner`: the server is mine. Anyone else who buys seats does it as a supporter. */
export function SeatsSettings({ serverId, planName, owner }: { serverId: string; planName: PlanName; owner: boolean }) {
  const { t } = useTranslation()
  const { data: billing } = useBilling(serverId)
  if (!billing) return null

  // An unpaid checkout is nobody's seats yet.
  const paying = billing.subscriptions.filter((s) => s.status !== 'pending')

  return (
    <>
      {/* A rehearsal (BILLING=test): said before anything is bought. */}
      {billing.testMode && (
        <p role="note" className="mt-4 rounded-lg border border-text-warning/35 bg-text-warning/[0.06] px-3 py-2 text-xs font-semibold text-text-warning">
          {t('billing.testMode')}
        </p>
      )}
      {/* Every member takes a seat: with fewer, the paid plan waits. */}
      {(billing.seatsShort ?? 0) > 0 && (
        <p role="note" className="mt-4 rounded-lg border border-text-warning/35 bg-text-warning/[0.06] px-3 py-2 text-xs font-semibold text-text-warning">
          {t('billing.seats.short', { missing: billing.seatsShort })}
        </p>
      )}
      <div className={`mt-4 overflow-hidden ${SETTINGS_CARD}`}>
        <div className="flex items-center justify-between gap-3 px-4 pt-3 pb-2">
          <p className={CARD_TITLE}>{t('billing.seats.title')}</p>
          <p className="text-xs font-semibold text-text-secondary">{t('billing.seats.paid', { seats: billing.seats })}</p>
        </div>
        {paying.length === 0 ? (
          <p className="border-t border-line px-4 py-5 text-center text-sm text-text-muted">{t('billing.seats.none')}</p>
        ) : (
          paying.map((subscription) => <SubscriptionRow key={subscription.id} serverId={serverId} subscription={subscription} />)
        )}
      </div>

      {billing.canBuy && <BuySeats serverId={serverId} billing={billing} owner={owner} />}
      {/* A legacy server has nothing to buy. Elsewhere a member waits for the owner to make
          the server a paid one, and a guest from another instance can't buy at all. */}
      {!billing.canBuy && billing.selling && planName !== 'legacy' && (
        <p className="mt-3 text-xs text-text-muted">{t(billing.ownerStarts ? 'billing.buy.ownerStarts' : 'billing.buy.guest')}</p>
      )}
    </>
  )
}

function shortDate(iso: string) {
  return new Date(iso).toLocaleDateString(dateLocale(), { day: 'numeric', month: 'short', year: 'numeric' })
}

function SubscriptionRow({ serverId, subscription: s }: { serverId: string; subscription: BillingSubscription }) {
  const { t } = useTranslation()
  const cancel = useCancelSubscription()
  // Only whoever pays can stop it, and only while it renews.
  const canCancel = s.mine && s.status === 'active'

  async function stopRenewal() {
    const date = s.paidUntil ? shortDate(s.paidUntil) : ''
    if (!window.confirm(t('billing.cancel.confirm', { date }))) return
    try {
      await cancel.mutateAsync({ serverId, subscriptionId: s.id })
      toast.success(t('billing.cancel.done'), s.paidUntil ? t('billing.seatsUntil', { date }) : undefined)
    } catch (err) {
      toast.error(t('billing.cancel.failed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }
  const who = s.mine ? t('billing.you') : (s.payerName ?? t('billing.someone'))
  const amount = t(`billing.total.${s.cycle}`, { amount: formatMoney(s.amountCents, s.currency, dateLocale()) })
  // A cancelled one still has seats until the end of what was paid.
  const until =
    s.paidUntil && s.status === 'active'
      ? t('billing.paidUntil', { date: shortDate(s.paidUntil) })
      : s.paidUntil && s.status === 'cancelled' && s.counts
        ? t('billing.seatsUntil', { date: shortDate(s.paidUntil) })
        : null

  return (
    <div className="flex items-center gap-3 border-t border-line px-4 py-3">
      <div className="min-w-0 flex-1">
        <p className="flex min-w-0 items-center gap-1.5 text-sm font-semibold text-text-primary">
          <span className="truncate">{who}</span>
          {s.supporter && (
            <span className="shrink-0 rounded bg-brand/15 px-1.5 py-0.5 text-[10px] font-extrabold uppercase tracking-wider text-text-brand">
              {t('billing.supporter')}
            </span>
          )}
        </p>
        <p className="text-xs text-text-muted">
          {t('billing.seatCount', { count: s.seats })} · {amount}
          {until && <> · {until}</>}
        </p>
      </div>
      <span
        className={`shrink-0 rounded px-1.5 py-0.5 text-[11px] font-extrabold uppercase tracking-wider ${
          s.status === 'active' ? 'bg-success/15 text-success' : 'bg-bg-rail text-text-muted'
        }`}
      >
        {t(`billing.status.${s.status}`)}
      </span>
      {canCancel && (
        <button
          type="button"
          onClick={stopRenewal}
          disabled={cancel.isPending}
          className="h-8 shrink-0 rounded-lg px-2.5 text-xs font-bold text-text-danger hover:bg-text-danger/10 transition-colors cursor-pointer disabled:cursor-default disabled:opacity-50"
        >
          {t('billing.cancel.button')}
        </button>
      )}
    </div>
  )
}

function BuySeats({ serverId, billing, owner }: { serverId: string; billing: Billing; owner: boolean }) {
  const { t } = useTranslation()
  const checkout = useStartCheckout()
  const [cycle, setCycle] = useState<BillingCycle>(billing.prices[0]?.cycle ?? 'monthly')
  // Kept as typed, so the field can be emptied on the way to another number.
  const [typed, setTyped] = useState(String(billing.minSeats))
  const [opening, setOpening] = useState(false)

  const price = billing.prices.find((p) => p.cycle === cycle)
  if (!price) return null

  const seats = clampSeats(Number(typed), billing.minSeats, billing.maxSeats)
  const valid = /^\d+$/.test(typed.trim()) && Number(typed) === seats
  const money = (cents: number) => formatMoney(cents, price.currency, dateLocale())
  const busy = checkout.isPending || opening
  const title = t(owner ? 'billing.buy.title' : 'billing.support.title')
  const terms = termsLink(billing)

  async function buy(e: React.FormEvent) {
    e.preventDefault()
    if (!valid || busy) return
    try {
      const { url } = await checkout.mutateAsync({ serverId, cycle, seats })
      // The page is about to be left: keep the button busy until it is.
      setOpening(true)
      openCheckout(url)
    } catch (err) {
      toast.error(t('billing.buy.failed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  return (
    <form onSubmit={buy} className={`mt-4 p-4 ${SETTINGS_CARD}`}>
      {/* A member who is not the owner helps pay: it unlocks nothing for them. */}
      <p className={CARD_TITLE}>{title}</p>
      <p className="mt-1 text-sm text-text-normal">{t(owner ? 'billing.buy.hint' : 'billing.support.hint', { min: billing.minSeats })}</p>

      <div role="radiogroup" aria-label={title} className="mt-3 grid gap-2 sm:grid-cols-2">
        {billing.prices.map((option) => {
          const chosen = option.cycle === cycle
          return (
            <button
              key={option.cycle}
              type="button"
              role="radio"
              aria-checked={chosen}
              onClick={() => setCycle(option.cycle)}
              className={`rounded-lg border px-3 py-2.5 text-left transition-colors cursor-pointer ${
                chosen ? 'border-brand bg-brand/10' : 'border-line bg-bg-rail hover:border-border'
              }`}
            >
              <span className="block text-sm font-extrabold text-text-primary">{t(`billing.cycle.${option.cycle}`)}</span>
              <span className="block text-xs text-text-muted">
                {t(`billing.perSeat.${option.cycle}`, { amount: formatMoney(option.amountCents, option.currency, dateLocale()) })}
              </span>
            </button>
          )
        })}
      </div>

      <div className="mt-4 flex flex-wrap items-end gap-x-4 gap-y-3">
        <div>
          <label htmlFor="billing-seats" className="block text-xs font-bold text-text-muted">
            {t('billing.buy.seatsLabel')}
          </label>
          <input
            id="billing-seats"
            type="number"
            inputMode="numeric"
            min={billing.minSeats}
            max={billing.maxSeats}
            step={1}
            value={typed}
            onChange={(e) => setTyped(e.target.value)}
            aria-invalid={!valid}
            className={`mt-1 h-10 w-28 rounded-lg border bg-bg-rail px-3 text-sm text-text-primary outline-none transition-colors ${
              valid ? 'border-line focus:border-brand' : 'border-text-danger'
            }`}
          />
        </div>
        <p className="flex-1 pb-2 text-sm text-text-secondary" aria-live="polite">
          {valid && (
            <>
              {t('billing.seatCount', { count: seats })} ·{' '}
              <span className="font-extrabold text-text-primary">{t(`billing.total.${cycle}`, { amount: money(price.amountCents * seats) })}</span>
            </>
          )}
        </p>
        <button
          type="submit"
          disabled={!valid || busy}
          className="flex h-10 items-center gap-2 rounded-lg bg-brand px-4 text-sm font-bold text-white hover:bg-brand-hover transition-colors cursor-pointer disabled:cursor-default disabled:opacity-50"
        >
          {busy && <Loader2 size={15} className="animate-spin" />}
          {t(opening ? 'billing.buy.opening' : 'billing.buy.continue')}
        </button>
      </div>

      <p className="mt-3 text-xs text-text-muted">{t('billing.buy.providerNote')}</p>
      {/* What is being agreed to, where the instance publishes it. */}
      {terms && (
        <p className="mt-1 text-xs text-text-muted">
          {t('billing.terms.note')}{' '}
          <a href={terms} target="_blank" rel="noopener noreferrer" className="font-semibold text-text-brand hover:underline">
            {t('billing.terms.link')}
          </a>
        </p>
      )}
    </form>
  )
}
