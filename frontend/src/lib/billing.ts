/**
 * Paying for a server's seats (docs/hosting-plans.md), as the server tells it
 * (`GET /api/servers/:id/billing`): what is on sale, who pays, and how many seats a
 * purchase needs. The payment itself happens on the payment provider's page; this app
 * only sends the payer there and, when they come back, asks the server to confirm it.
 */

export type BillingCycle = 'monthly' | 'yearly'

export interface BillingPrice {
  cycle: BillingCycle
  currency: string
  /** One seat, per cycle, in the currency's smallest unit. */
  amountCents: number
}

export interface BillingSubscription {
  id: string
  payerId: string | null
  payerName: string | null
  mine: boolean
  seats: number
  cycle: BillingCycle
  currency: string
  /** The seats times the price of one, as charged each cycle. */
  amountCents: number
  status: 'pending' | 'active' | 'cancelled' | 'ended'
  /** Whether its seats count for the server now. */
  counts: boolean
  /** Paid by someone other than the server's owner. */
  supporter?: boolean
  paidUntil: string | null
  cancelledAt: string | null
}

export interface Billing {
  /** The instance can take a payment now. */
  selling: boolean
  /** Payments here are a rehearsal (the provider's test mode): no real money. */
  testMode?: boolean
  /** Where the instance publishes the terms of its hosting plans, if it does. */
  termsUrl?: string | null
  /** I may buy seats for this server. */
  canBuy: boolean
  /** I can't yet for one reason only: the server is not paid, and only its owner makes it so. */
  ownerStarts?: boolean
  prices: BillingPrice[]
  /** The seats this server has paid for now. */
  seats: number
  /** The seats a paid server lacks for its members: while any, it is limited as a free one. */
  seatsShort?: number
  /** The fewest a new purchase may have: a seat for every member not covered yet. */
  minSeats: number
  maxSeats: number
  subscriptions: BillingSubscription[]
}

/**
 * The seats I pay for on this server that count now, and until when they are paid at
 * least (the soonest date of my subscriptions). Null when I pay for none.
 */
export function mySeats(billing: Billing | null | undefined): { seats: number; paidUntil: string | null } | null {
  const mine = (billing?.subscriptions ?? []).filter((s) => s.mine && s.counts)
  if (mine.length === 0) return null
  const dates = mine.flatMap((s) => (s.paidUntil ? [s.paidUntil] : [])).sort((a, b) => new Date(a).getTime() - new Date(b).getTime())
  return { seats: mine.reduce((sum, s) => sum + s.seats, 0), paidUntil: dates[0] ?? null }
}

/** The instance's terms, when it publishes them at a web address (nothing else is ever a link). */
export function termsLink(billing: Pick<Billing, 'termsUrl'> | null | undefined): string | null {
  const url = billing?.termsUrl?.trim()
  return url && /^https?:\/\//i.test(url) ? url : null
}

/** "R$ 14,70" / "$14.70": an amount in cents, as the language writes money. */
export function formatMoney(cents: number, currency: string, locale: string): string {
  return new Intl.NumberFormat(locale, { style: 'currency', currency }).format(cents / 100)
}

/** What a seats field holds, as a whole number within what the server accepts. */
export function clampSeats(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min
  return Math.min(max, Math.max(min, Math.floor(value)))
}

export interface PaymentReturn {
  serverId: string
  subscriptionId: string
}

/**
 * The address the provider sends the payer back to after paying:
 * `/app/servers/<server>?billing=<subscription>`. Null for any other address.
 */
export function parsePaymentReturn(pathname: string, search: string): PaymentReturn | null {
  const server = /^\/app\/servers\/([^/]+)\/?$/.exec(pathname)
  const subscriptionId = new URLSearchParams(search).get('billing')
  if (!server || !subscriptionId) return null
  return { serverId: server[1], subscriptionId }
}

/**
 * Asks the server about a payment until it is no longer pending, or the tries run out
 * (the provider can take a moment to tell it). Resolves with the last answer.
 */
export async function confirmPayment(
  ask: () => Promise<BillingSubscription>,
  { tries = 6, waitMs = 3000, sleep = (ms: number) => new Promise<void>((done) => setTimeout(done, ms)) } = {}
): Promise<BillingSubscription> {
  let answer = await ask()
  for (let attempt = 1; attempt < tries && answer.status === 'pending'; attempt++) {
    await sleep(waitMs)
    answer = await ask()
  }
  return answer
}

/** Sends the browser to the provider's page. */
export function openCheckout(url: string): void {
  window.location.assign(url)
}
