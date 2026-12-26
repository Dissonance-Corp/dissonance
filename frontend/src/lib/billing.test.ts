import { describe, expect, it, vi } from 'vitest'
import { clampSeats, confirmPayment, formatMoney, mySeats, parsePaymentReturn, termsLink, type Billing, type BillingSubscription } from './billing'
import { translateApiError } from './apiErrors'

function subscription(status: BillingSubscription['status']): BillingSubscription {
  return {
    id: 'sub1',
    payerId: 'u1',
    payerName: null,
    mine: true,
    seats: 3,
    cycle: 'monthly',
    currency: 'BRL',
    amountCents: 1470,
    status,
    counts: status === 'active',
    paidUntil: null,
    cancelledAt: null,
  }
}

describe('the seats I pay for', () => {
  const sub = (over: Partial<BillingSubscription>): BillingSubscription =>
    ({ id: 'x', payerId: 'me', payerName: 'Eu', mine: true, seats: 1, cycle: 'monthly', currency: 'BRL', amountCents: 490, status: 'active', counts: true, paidUntil: null, cancelledAt: null, ...over })
  const billing = (subscriptions: BillingSubscription[]): Billing =>
    ({ selling: true, canBuy: true, prices: [], seats: 0, minSeats: 1, maxSeats: 5000, subscriptions })

  it('are the ones that count, with the soonest date they are paid until', () => {
    const mine = mySeats(
      billing([
        sub({ seats: 2, paidUntil: '2027-01-10T12:00:00Z' }),
        sub({ seats: 3, status: 'cancelled', paidUntil: '2026-12-21T12:00:00Z' }),
        // Somebody else's, one that ended and a checkout I never paid.
        sub({ seats: 7, mine: false, paidUntil: '2026-12-01T12:00:00Z' }),
        sub({ seats: 9, status: 'ended', counts: false, paidUntil: '2026-10-01T12:00:00Z' }),
        sub({ seats: 4, status: 'pending', counts: false }),
      ])
    )
    expect(mine).toEqual({ seats: 5, paidUntil: '2026-12-21T12:00:00Z' })
  })

  it('are none when I pay for nothing here', () => {
    expect(mySeats(billing([sub({ mine: false })]))).toBeNull()
    expect(mySeats(billing([]))).toBeNull()
    expect(mySeats(null)).toBeNull()
  })
})

describe('the terms of the hosting plans', () => {
  it('are a link only when the instance publishes them at a web address', () => {
    expect(termsLink({ termsUrl: 'https://exemplo.com/termos' })).toBe('https://exemplo.com/termos')
    expect(termsLink({ termsUrl: ' http://localhost:5173/termos ' })).toBe('http://localhost:5173/termos')
    for (const not of ['javascript:alert(1)', 'exemplo.com/termos', '', null, undefined]) {
      expect(termsLink({ termsUrl: not })).toBeNull()
    }
    expect(termsLink(null)).toBeNull()
  })
})

describe('money', () => {
  it('is written as the language writes it, from cents', () => {
    // The space after "R$" is a no-break one.
    expect(formatMoney(1470, 'BRL', 'pt-BR').replace(/\s/g, ' ')).toBe('R$ 14,70')
    expect(formatMoney(3990, 'BRL', 'pt-BR').replace(/\s/g, ' ')).toBe('R$ 39,90')
    expect(formatMoney(290, 'USD', 'en')).toBe('$2.90')
  })
})

describe('the seats field', () => {
  it('holds a whole number within what the server accepts', () => {
    expect(clampSeats(3, 2, 5000)).toBe(3)
    expect(clampSeats(1, 2, 5000)).toBe(2)
    expect(clampSeats(9999, 2, 5000)).toBe(5000)
    expect(clampSeats(3.7, 2, 5000)).toBe(3)
    expect(clampSeats(Number('abc'), 2, 5000)).toBe(2)
    expect(clampSeats(Infinity, 2, 5000)).toBe(2)
  })
})

describe('coming back from the provider', () => {
  it('is the server\'s address with the subscription to confirm', () => {
    expect(parsePaymentReturn('/app/servers/s1', '?billing=sub1')).toEqual({ serverId: 's1', subscriptionId: 'sub1' })
    expect(parsePaymentReturn('/app/servers/s1/', '?x=1&billing=sub1')).toEqual({ serverId: 's1', subscriptionId: 'sub1' })
  })

  it('is no other address', () => {
    expect(parsePaymentReturn('/app/servers/s1', '')).toBeNull()
    expect(parsePaymentReturn('/app/servers/s1', '?billing=')).toBeNull()
    expect(parsePaymentReturn('/app/servers/s1/channels/c1', '?billing=sub1')).toBeNull()
    expect(parsePaymentReturn('/app', '?billing=sub1')).toBeNull()
    expect(parsePaymentReturn('/app/dm/d1', '?billing=sub1')).toBeNull()
  })
})

describe('confirming a payment', () => {
  const noWait = { sleep: async () => {} }

  it('stops at the first answer that is not pending', async () => {
    const ask = vi.fn().mockResolvedValueOnce(subscription('pending')).mockResolvedValueOnce(subscription('active'))

    expect((await confirmPayment(ask, noWait)).status).toBe('active')
    expect(ask).toHaveBeenCalledTimes(2)
  })

  it('asks once when it is already confirmed', async () => {
    const ask = vi.fn().mockResolvedValue(subscription('active'))

    await confirmPayment(ask, noWait)
    expect(ask).toHaveBeenCalledTimes(1)
  })

  it('gives up after its tries and says it is still pending', async () => {
    const ask = vi.fn().mockResolvedValue(subscription('pending'))
    const sleep = vi.fn(async () => {})

    expect((await confirmPayment(ask, { tries: 4, waitMs: 3000, sleep })).status).toBe('pending')
    expect(ask).toHaveBeenCalledTimes(4)
    expect(sleep).toHaveBeenCalledTimes(3)
    expect(sleep).toHaveBeenCalledWith(3000)
  })

  it('fails when the server can\'t be asked', async () => {
    await expect(confirmPayment(() => Promise.reject(new Error('payment_provider_unavailable')), noWait)).rejects.toThrow()
  })
})

describe('refusals when buying', () => {
  it('are told in the person\'s language', () => {
    expect(translateApiError('payment_provider_unavailable', 'x')).toBe(
      'O provedor de pagamentos está indisponível agora. Tente de novo em instantes.'
    )
    expect(translateApiError('invalid_seats', 'x')).toBe('Esse número de vagas não vale para este servidor.')
    expect(translateApiError('billing_unavailable', 'x')).toBe('Não há nada à venda neste servidor.')
    expect(translateApiError('legacy_server', 'x')).toBe('Este servidor não tem limites de plano para liberar.')
    expect(translateApiError('owner_starts', 'x')).toBe('Só o dono pode começar o plano pago deste servidor.')
  })
})
