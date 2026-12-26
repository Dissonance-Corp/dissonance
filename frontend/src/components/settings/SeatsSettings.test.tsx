import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { SeatsSettings } from './SeatsSettings'
import type { Billing, BillingSubscription } from '@/lib/billing'
import { useToastStore } from '@/stores/toastStore'

const mocks = vi.hoisted(() => ({
  billing: null as unknown,
  checkout: vi.fn(),
  open: vi.fn(),
  cancel: vi.fn(),
}))

vi.mock('@/hooks/useBilling', () => ({
  useBilling: () => ({ data: mocks.billing }),
  useStartCheckout: () => ({ mutateAsync: mocks.checkout, isPending: false }),
  useCancelSubscription: () => ({ mutateAsync: mocks.cancel, isPending: false }),
}))
vi.mock('@/lib/billing', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/lib/billing')>()),
  openCheckout: mocks.open,
}))

const PRICES = [
  { cycle: 'monthly', currency: 'BRL', amountCents: 490 },
  { cycle: 'yearly', currency: 'BRL', amountCents: 3990 },
] as Billing['prices']

function billing(overrides: Partial<Billing> = {}): Billing {
  return { selling: true, canBuy: true, prices: PRICES, seats: 0, minSeats: 2, maxSeats: 5000, subscriptions: [], ...overrides }
}

function subscription(overrides: Partial<BillingSubscription> = {}): BillingSubscription {
  return {
    id: 'sub1',
    payerId: 'u1',
    payerName: 'Dona',
    mine: false,
    seats: 5,
    cycle: 'monthly',
    currency: 'BRL',
    amountCents: 2450,
    status: 'active',
    counts: true,
    paidUntil: '2026-12-21T23:59:59Z',
    cancelledAt: null,
    ...overrides,
  }
}

// "R$ 14,70" comes with a no-break space.
const text = (el: HTMLElement) => (el.textContent ?? '').replace(/\s/g, ' ')

describe('SeatsSettings (docs/hosting-plans.md)', () => {
  beforeEach(() => {
    // The spies on `window.confirm` of the test before, first: it also clears the mocks below.
    vi.restoreAllMocks()
    mocks.billing = null
    mocks.checkout.mockReset().mockResolvedValue({ url: 'https://pay.test/sub1', subscription: subscription({ status: 'pending' }) })
    mocks.open.mockReset()
    mocks.cancel.mockReset().mockResolvedValue(subscription({ status: 'cancelled' }))
    useToastStore.setState({ toasts: [] })
  })

  it('shows nothing where the instance sells nothing', () => {
    const { container } = render(<SeatsSettings owner serverId="s1" planName="free" />)
    expect(container).toBeEmptyDOMElement()
  })

  describe('who pays', () => {
    it('says so when nobody does', () => {
      mocks.billing = billing()
      render(<SeatsSettings owner serverId="s1" planName="free" />)

      expect(screen.getByText('Vagas pagas: 0')).toBeInTheDocument()
      expect(screen.getByText('Ninguém paga vagas neste servidor ainda.')).toBeInTheDocument()
    })

    it('lists each subscription: who, how many seats, how much, until when', () => {
      mocks.billing = billing({ seats: 5, subscriptions: [subscription()] })
      render(<SeatsSettings owner serverId="s1" planName="paid" />)

      expect(screen.getByText('Vagas pagas: 5')).toBeInTheDocument()
      expect(screen.getByText('Dona')).toBeInTheDocument()
      expect(screen.getByText('Ativa')).toBeInTheDocument()
      const line = text(screen.getByText(/5 vagas/))
      expect(line).toContain('R$ 24,50 por mês')
      expect(line).toContain('Paga até 21 de dez. de 2026')
    })

    it('calls my own subscription mine, and one whose payer left by no name', () => {
      mocks.billing = billing({
        seats: 6,
        subscriptions: [subscription({ id: 'a', mine: true, seats: 1 }), subscription({ id: 'b', payerId: null, payerName: null })],
      })
      render(<SeatsSettings owner serverId="s1" planName="paid" />)

      expect(screen.getByText('Você')).toBeInTheDocument()
      expect(screen.getByText('Alguém que saiu')).toBeInTheDocument()
      // One seat is singular.
      expect(screen.getByText(/^1 vaga ·/)).toBeInTheDocument()
    })

    it('says until when a cancelled one keeps its seats, and nothing for one that ended', () => {
      mocks.billing = billing({
        seats: 5,
        subscriptions: [
          subscription({ id: 'a', status: 'cancelled', counts: true }),
          subscription({ id: 'b', status: 'ended', counts: false, payerName: 'Outro' }),
        ],
      })
      render(<SeatsSettings owner serverId="s1" planName="paid" />)

      expect(screen.getByText('Cancelada')).toBeInTheDocument()
      expect(screen.getByText('Encerrada')).toBeInTheDocument()
      expect(screen.getAllByText(/As vagas valem até 21 de dez\. de 2026/)).toHaveLength(1)
      expect(screen.queryByText(/Paga até/)).not.toBeInTheDocument()
    })

    it('leaves out a checkout nobody paid', () => {
      mocks.billing = billing({ subscriptions: [subscription({ status: 'pending', counts: false })] })
      render(<SeatsSettings owner serverId="s1" planName="free" />)

      expect(screen.getByText('Ninguém paga vagas neste servidor ainda.')).toBeInTheDocument()
    })
  })

  describe('cancelling', () => {
    it('lets me stop the renewal of my own subscription, after asking', async () => {
      const confirm = vi.spyOn(window, 'confirm').mockReturnValue(true)
      mocks.billing = billing({ seats: 5, subscriptions: [subscription({ mine: true })] })
      render(<SeatsSettings owner serverId="s1" planName="paid" />)

      fireEvent.click(screen.getByRole('button', { name: 'Cancelar renovação' }))

      expect(confirm).toHaveBeenCalledWith(
        'Parar a renovação? As vagas continuam valendo até 21 de dez. de 2026. Depois disso elas acabam.'
      )
      await waitFor(() => expect(mocks.cancel).toHaveBeenCalledWith({ serverId: 's1', subscriptionId: 'sub1' }))
      await waitFor(() =>
        expect(useToastStore.getState().toasts.at(-1)).toMatchObject({
          type: 'success',
          title: 'Renovação cancelada',
          description: 'As vagas valem até 21 de dez. de 2026',
        })
      )
    })

    it('does nothing when I say no', () => {
      vi.spyOn(window, 'confirm').mockReturnValue(false)
      mocks.billing = billing({ seats: 5, subscriptions: [subscription({ mine: true })] })
      render(<SeatsSettings owner serverId="s1" planName="paid" />)

      fireEvent.click(screen.getByRole('button', { name: 'Cancelar renovação' }))
      expect(mocks.cancel).not.toHaveBeenCalled()
    })

    it('is only offered on my own subscription, while it renews', () => {
      mocks.billing = billing({
        seats: 15,
        subscriptions: [
          subscription({ id: 'a', mine: false }),
          subscription({ id: 'b', mine: true, status: 'cancelled' }),
          subscription({ id: 'c', mine: true, status: 'ended', counts: false }),
        ],
      })
      render(<SeatsSettings owner serverId="s1" planName="paid" />)

      expect(screen.queryByRole('button', { name: 'Cancelar renovação' })).not.toBeInTheDocument()
    })

    it('says why when it fails', async () => {
      vi.spyOn(window, 'confirm').mockReturnValue(true)
      mocks.cancel.mockRejectedValueOnce(new Error('subscription_not_active'))
      mocks.billing = billing({ seats: 5, subscriptions: [subscription({ mine: true })] })
      render(<SeatsSettings owner serverId="s1" planName="paid" />)

      fireEvent.click(screen.getByRole('button', { name: 'Cancelar renovação' }))

      await waitFor(() =>
        expect(useToastStore.getState().toasts.at(-1)).toMatchObject({
          type: 'error',
          title: 'Não foi possível cancelar',
          description: 'Esta assinatura não está mais ativa.',
        })
      )
    })
  })

  describe('buying', () => {
    it('starts at the fewest seats the purchase needs, monthly, with the total', () => {
      mocks.billing = billing()
      render(<SeatsSettings owner serverId="s1" planName="free" />)

      expect(screen.getByText('Todo membro ocupa uma vaga. Esta compra precisa de pelo menos 2.')).toBeInTheDocument()
      expect(screen.getByLabelText('Quantas vagas')).toHaveValue(2)
      expect(screen.getByRole('radio', { name: /Mensal/ })).toHaveAttribute('aria-checked', 'true')
      expect(text(screen.getByRole('radio', { name: /Mensal/ }))).toContain('R$ 4,90 por vaga, por mês')
      expect(text(screen.getByRole('radio', { name: /Anual/ }))).toContain('R$ 39,90 por vaga, por ano')
      expect(text(screen.getByText(/2 vagas ·/))).toContain('R$ 9,80 por mês')
    })

    it('follows the seats and the cycle chosen', () => {
      mocks.billing = billing()
      render(<SeatsSettings owner serverId="s1" planName="free" />)

      fireEvent.change(screen.getByLabelText('Quantas vagas'), { target: { value: '25' } })
      expect(text(screen.getByText(/25 vagas ·/))).toContain('R$ 122,50 por mês')

      fireEvent.click(screen.getByRole('radio', { name: /Anual/ }))
      expect(text(screen.getByText(/25 vagas ·/))).toContain('R$ 997,50 por ano')
    })

    it('sends the payer to the provider\'s page', async () => {
      mocks.billing = billing()
      render(<SeatsSettings owner serverId="s1" planName="free" />)

      fireEvent.change(screen.getByLabelText('Quantas vagas'), { target: { value: '3' } })
      fireEvent.click(screen.getByRole('radio', { name: /Anual/ }))
      fireEvent.click(screen.getByRole('button', { name: 'Continuar para o pagamento' }))

      await waitFor(() => expect(mocks.open).toHaveBeenCalledWith('https://pay.test/sub1'))
      expect(mocks.checkout).toHaveBeenCalledWith({ serverId: 's1', cycle: 'yearly', seats: 3 })
      // Still busy while the browser leaves.
      expect(screen.getByRole('button', { name: /Abrindo a página de pagamento/ })).toBeDisabled()
    })

    it('does not buy fewer seats than needed, more than allowed, or something that is not a number', () => {
      mocks.billing = billing()
      render(<SeatsSettings owner serverId="s1" planName="free" />)
      const field = screen.getByLabelText('Quantas vagas')
      const button = screen.getByRole('button', { name: 'Continuar para o pagamento' })

      for (const value of ['1', '5001', '', '2.5']) {
        fireEvent.change(field, { target: { value } })
        expect(field).toHaveAttribute('aria-invalid', 'true')
        expect(button).toBeDisabled()
      }

      fireEvent.click(button)
      expect(mocks.checkout).not.toHaveBeenCalled()
    })

    it('says why when the purchase can\'t be started, and stays on the page', async () => {
      mocks.billing = billing()
      mocks.checkout.mockRejectedValueOnce(new Error('payment_provider_unavailable'))
      render(<SeatsSettings owner serverId="s1" planName="free" />)

      fireEvent.click(screen.getByRole('button', { name: 'Continuar para o pagamento' }))

      await waitFor(() =>
        expect(useToastStore.getState().toasts.at(-1)).toMatchObject({
          title: 'Não foi possível iniciar a compra',
          description: 'O provedor de pagamentos está indisponível agora. Tente de novo em instantes.',
        })
      )
      expect(mocks.open).not.toHaveBeenCalled()
      expect(screen.getByRole('button', { name: 'Continuar para o pagamento' })).toBeEnabled()
    })
  })

  describe('who can buy', () => {
    it('a guest from another instance is told they can\'t', () => {
      mocks.billing = billing({ canBuy: false })
      render(<SeatsSettings owner={false} serverId="s1" planName="free" />)

      expect(screen.getByText('Convidados de outra instância não podem comprar vagas aqui.')).toBeInTheDocument()
      expect(screen.queryByRole('button', { name: 'Continuar para o pagamento' })).not.toBeInTheDocument()
    })

    it('a member is told the owner starts the paid plan, while the server is not paid', () => {
      mocks.billing = billing({ canBuy: false, ownerStarts: true })
      render(<SeatsSettings owner={false} serverId="s1" planName="free" />)

      expect(
        screen.getByText('Só o dono pode começar o plano pago deste servidor. Depois que ele estiver pago, você pode ajudar com vagas.')
      ).toBeInTheDocument()
      expect(screen.queryByText('Convidados de outra instância não podem comprar vagas aqui.')).not.toBeInTheDocument()
      expect(screen.queryByRole('button', { name: 'Continuar para o pagamento' })).not.toBeInTheDocument()
    })

    it('a legacy server has nothing to buy, and no note about it', () => {
      mocks.billing = billing({ canBuy: false })
      render(<SeatsSettings owner serverId="s1" planName="legacy" />)

      expect(screen.queryByText('Convidados de outra instância não podem comprar vagas aqui.')).not.toBeInTheDocument()
      expect(screen.queryByText('Comprar vagas')).not.toBeInTheDocument()
    })

    it('nothing is offered while the instance can\'t take a payment', () => {
      mocks.billing = billing({ selling: false, canBuy: false, prices: [] })
      render(<SeatsSettings owner serverId="s1" planName="free" />)

      expect(screen.queryByText('Comprar vagas')).not.toBeInTheDocument()
      expect(screen.queryByText('Convidados de outra instância não podem comprar vagas aqui.')).not.toBeInTheDocument()
    })
  })

  describe('seats that don\'t cover the members', () => {
    const SHORT = /^As vagas não cobrem todos os membros \(faltando: 3\)\. Enquanto isso, os limites do plano gratuito valem/

    it('are said, with how many are missing', () => {
      mocks.billing = billing({ seats: 1, seatsShort: 3, minSeats: 3, subscriptions: [subscription({ seats: 1 })] })
      render(<SeatsSettings owner serverId="s1" planName="paid" />)

      expect(screen.getByText(SHORT)).toBeInTheDocument()
      // The purchase that covers them starts at what is missing.
      expect(screen.getByLabelText('Quantas vagas')).toHaveValue(3)
    })

    it('nothing is said while every member has one', () => {
      mocks.billing = billing({ seats: 5, seatsShort: 0, subscriptions: [subscription()] })
      render(<SeatsSettings owner serverId="s1" planName="paid" />)

      expect(screen.queryByText(SHORT)).not.toBeInTheDocument()
    })
  })

  describe('the terms and a rehearsal', () => {
    it('links to the terms beside the button, where the instance publishes them', () => {
      mocks.billing = billing({ termsUrl: 'https://exemplo.com/termos' })
      render(<SeatsSettings owner serverId="s1" planName="free" />)

      expect(screen.getByText(/Ao continuar, você aceita os termos dos planos de hospedagem\./)).toBeInTheDocument()
      const link = screen.getByRole('link', { name: 'Ler os termos' })
      expect(link).toHaveAttribute('href', 'https://exemplo.com/termos')
      expect(link).toHaveAttribute('target', '_blank')
      expect(link).toHaveAttribute('rel', 'noopener noreferrer')
    })

    it('says nothing about terms where none are published, or the address is not a web one', () => {
      for (const termsUrl of [null, undefined, 'javascript:alert(1)']) {
        mocks.billing = billing({ termsUrl })
        const { unmount } = render(<SeatsSettings owner serverId="s1" planName="free" />)
        expect(screen.queryByRole('link', { name: 'Ler os termos' })).not.toBeInTheDocument()
        expect(screen.queryByText(/Ao continuar, você aceita/)).not.toBeInTheDocument()
        unmount()
      }
    })

    it('says so when payments are a rehearsal, and nothing otherwise', () => {
      mocks.billing = billing({ testMode: true })
      const { unmount } = render(<SeatsSettings owner serverId="s1" planName="free" />)
      expect(screen.getByRole('note')).toHaveTextContent('Modo de teste: os pagamentos aqui são um ensaio. Nenhum dinheiro de verdade é cobrado.')
      unmount()

      mocks.billing = billing()
      render(<SeatsSettings owner serverId="s1" planName="free" />)
      expect(screen.queryByRole('note')).not.toBeInTheDocument()
    })
  })

  describe('supporters (docs/hosting-plans.md, section 5)', () => {
    it('a member who is not the owner is offered to support the server, and told it unlocks nothing', () => {
      mocks.billing = billing({ minSeats: 1 })
      render(<SeatsSettings owner={false} serverId="s1" planName="paid" />)

      expect(screen.getByText('Apoiar este servidor')).toBeInTheDocument()
      expect(screen.getByText(/Isso não libera nada para você\. Esta compra precisa de pelo menos 1\./)).toBeInTheDocument()
      expect(screen.queryByText('Comprar vagas')).not.toBeInTheDocument()
      expect(screen.getByRole('radiogroup', { name: 'Apoiar este servidor' })).toBeInTheDocument()
    })

    it('buys through the same checkout as the owner', async () => {
      mocks.billing = billing({ minSeats: 1 })
      render(<SeatsSettings owner={false} serverId="s1" planName="paid" />)

      fireEvent.click(screen.getByRole('button', { name: 'Continuar para o pagamento' }))

      await waitFor(() => expect(mocks.open).toHaveBeenCalledWith('https://pay.test/sub1'))
      expect(mocks.checkout).toHaveBeenCalledWith({ serverId: 's1', cycle: 'monthly', seats: 1 })
    })

    it('the owner keeps the plain words', () => {
      mocks.billing = billing()
      render(<SeatsSettings owner serverId="s1" planName="free" />)

      expect(screen.getByText('Comprar vagas')).toBeInTheDocument()
      expect(screen.queryByText('Apoiar este servidor')).not.toBeInTheDocument()
    })

    it('marks the subscriptions of supporters in the list of who pays', () => {
      mocks.billing = billing({
        seats: 7,
        subscriptions: [subscription({ id: 'a', payerName: 'Dona', supporter: false }), subscription({ id: 'b', payerName: 'Bruno', seats: 2, supporter: true })],
      })
      render(<SeatsSettings owner serverId="s1" planName="paid" />)

      const tags = screen.getAllByText('Apoiador')
      expect(tags).toHaveLength(1)
      expect(tags[0].closest('p')).toHaveTextContent('Bruno')
    })
  })
})
