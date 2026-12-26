import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen } from '@testing-library/react'
import { PlanSettings } from './PlanSettings'
import type { ServerPlan } from '@/lib/plans'

const state: { data: ServerPlan | null | undefined; isLoading: boolean; isError: boolean } = {
  data: undefined,
  isLoading: false,
  isError: false,
}
vi.mock('@/hooks/usePlan', () => ({ usePlan: () => state }))
// The seats section (who pays, buying) has its own tests: nothing is sold here.
vi.mock('@/hooks/useBilling', () => ({
  useBilling: () => ({ data: null }),
  useStartCheckout: () => ({ isPending: false }),
  useCancelSubscription: () => ({ isPending: false }),
}))

const free: ServerPlan = {
  plan: 'free',
  seats: 0,
  limits: {
    members: 20,
    textChannels: 3,
    voiceChannels: 3,
    messagesShown: 10000,
    emojis: 10,
    stickers: 10,
    sounds: 10,
    gifSearchesPerDay: 20,
    ownedServers: 3,
    customCover: false,
    clips: false,
  },
  usage: { members: 7, textChannels: 3, voiceChannels: 1, emojis: 0, stickers: 0, sounds: 0 },
}

describe('PlanSettings (docs/hosting-plans.md)', () => {
  beforeEach(() => {
    state.data = undefined
    state.isLoading = false
    state.isError = false
  })

  it('shows a free server its usage against each limit', () => {
    state.data = free
    render(<PlanSettings owner serverId="s1" planName="free" />)

    expect(screen.getByRole('heading', { name: 'Plano' })).toBeInTheDocument()
    expect(screen.getByText('Os limites do plano gratuito valem para este servidor.')).toBeInTheDocument()

    const members = screen.getByRole('progressbar', { name: 'Membros' })
    expect(members).toHaveAttribute('aria-valuenow', '7')
    expect(members).toHaveAttribute('aria-valuemax', '20')
    expect(members).toHaveAttribute('aria-valuetext', '7 de 20')
    expect(screen.getAllByRole('progressbar')).toHaveLength(6)
  })

  it('marks what is at its limit', () => {
    state.data = free
    render(<PlanSettings owner serverId="s1" planName="free" />)

    // Only the text channels (3 of 3).
    expect(screen.getAllByText('Cheio')).toHaveLength(1)
    expect(screen.getByRole('progressbar', { name: 'Canais de texto' })).toHaveAttribute('aria-valuetext', '3 de 3')
  })

  it('says what else the plan limits, and that nothing is deleted', () => {
    state.data = free
    render(<PlanSettings owner serverId="s1" planName="free" />)

    expect(screen.getByText(/^As 10[.,\s]?000 mensagens mais novas são mostradas\./)).toBeInTheDocument()
    expect(screen.getByText('O servidor usa a capa padrão.')).toBeInTheDocument()
    expect(screen.getByText('Clipes de uma live não podem ser enviados aqui.')).toBeInTheDocument()
    expect(screen.getByText('Quem só está em servidores gratuitos tem 20 buscas de GIF por dia.')).toBeInTheDocument()
    expect(screen.getByText(/^Nada é apagado por causa de um plano/)).toBeInTheDocument()
  })

  it('shows a legacy server that the plans do not limit it', () => {
    state.data = {
      plan: 'legacy',
      seats: 0,
      limits: { emojis: 50, stickers: 30, sounds: 100 },
      usage: { members: 143, textChannels: 9, voiceChannels: 4, emojis: 20, stickers: 0, sounds: 3 },
    }
    render(<PlanSettings owner serverId="s1" planName="legacy" />)

    expect(screen.getByText(/^Este servidor é anterior aos planos/)).toBeInTheDocument()
    expect(screen.getByText('143, sem limite')).toBeInTheDocument()
    // Emojis, stickers and sounds keep the limit every server has.
    expect(screen.getAllByRole('progressbar')).toHaveLength(3)
    expect(screen.queryByText('Também neste plano')).not.toBeInTheDocument()
  })

  it('shows a paid server its seats', () => {
    state.data = { plan: 'paid', seats: 25, limits: { members: 25, emojis: 50 }, usage: { members: 25, emojis: 2 } }
    render(<PlanSettings owner serverId="s1" planName="paid" />)

    expect(screen.getByText('Um servidor pago, com 25 vagas.')).toBeInTheDocument()
    expect(screen.getByRole('progressbar', { name: 'Membros' })).toHaveAttribute('aria-valuetext', '25 de 25')
  })

  it('shows a server on trial until when, and how many members it takes', () => {
    state.data = { plan: 'trial', seats: 0, trialEndsAt: '2026-11-24T22:00:00Z', limits: { members: 20, emojis: 50 }, usage: { members: 4 } }
    render(<PlanSettings owner serverId="s1" planName="trial" />)

    expect(screen.getAllByText('Teste').length).toBeGreaterThan(0)
    expect(screen.getByText(/^Em teste até 24 de nov\. de 2026: como um servidor pago, com até 20 membros\./)).toBeInTheDocument()
    expect(screen.getByRole('progressbar', { name: 'Membros' })).toHaveAttribute('aria-valuetext', '4 de 20')
  })

  it('shows the plan it already knows while the details load, and when they fail', () => {
    state.isLoading = true
    const { unmount } = render(<PlanSettings owner serverId="s1" planName="free" />)
    expect(screen.getAllByText('Gratuito').length).toBeGreaterThan(0)
    expect(screen.queryByRole('progressbar')).not.toBeInTheDocument()
    unmount()

    state.isLoading = false
    state.isError = true
    render(<PlanSettings owner serverId="s1" planName="free" />)
    expect(screen.getByText('Não foi possível carregar o plano.')).toBeInTheDocument()
  })
})
