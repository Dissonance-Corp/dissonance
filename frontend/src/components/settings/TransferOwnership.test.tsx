import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import { TransferOwnership } from './TransferOwnership'
import type { ServerDetail } from '@/hooks/useServers'
import type { Billing, BillingSubscription } from '@/lib/billing'

const mocks = vi.hoisted(() => ({
  billing: null as unknown,
  asked: [] as Array<[string, boolean | undefined]>,
  transfer: vi.fn(),
}))

vi.mock('@/hooks/useBilling', () => ({
  useBilling: (serverId: string, enabled?: boolean) => {
    mocks.asked.push([serverId, enabled])
    return { data: mocks.billing }
  },
}))
vi.mock('@/hooks/useServers', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/hooks/useServers')>()),
  useTransferServer: () => ({ mutateAsync: mocks.transfer, isPending: false }),
}))

function server(overrides: Partial<ServerDetail> = {}): ServerDetail {
  return {
    id: 's1',
    name: 'Casa',
    ownerId: 'ana',
    plan: 'paid',
    members: [
      { userId: 'ana', displayName: 'Ana', avatarUrl: null, role: null },
      { userId: 'bruno', displayName: 'Bruno', avatarUrl: null, role: null },
    ],
    ...overrides,
  } as ServerDetail
}

function subscription(overrides: Partial<BillingSubscription>): BillingSubscription {
  return {
    id: 'sub1',
    payerId: 'ana',
    payerName: 'Ana',
    mine: true,
    seats: 5,
    cycle: 'monthly',
    currency: 'BRL',
    amountCents: 2450,
    status: 'active',
    counts: true,
    paidUntil: '2026-12-21T15:00:00Z',
    cancelledAt: null,
    ...overrides,
  }
}

function billing(subscriptions: BillingSubscription[]): Billing {
  return { selling: true, canBuy: true, prices: [], seats: 5, minSeats: 1, maxSeats: 5000, subscriptions }
}

// Picks Bruno and opens the "are you sure?" step.
function askToTransfer() {
  fireEvent.click(screen.getByTestId('transfer-candidate'))
  fireEvent.click(screen.getByRole('button', { name: 'Transferir para Bruno' }))
}

describe('TransferOwnership: the seats the owner pays (docs/hosting-plans.md, section 5)', () => {
  beforeEach(() => {
    mocks.billing = null
    mocks.asked = []
    mocks.transfer.mockReset().mockResolvedValue({})
  })

  it('says before confirming which seats are mine, until when, and that they stay mine', () => {
    mocks.billing = billing([
      subscription({ seats: 5 }),
      subscription({ id: 'sub2', seats: 2, status: 'cancelled', paidUntil: '2027-02-01T15:00:00Z' }),
      // Somebody else's seats are not mine to mention.
      subscription({ id: 'sub3', seats: 9, mine: false, supporter: true }),
    ])
    render(<TransferOwnership server={server()} onDone={() => {}} />)
    askToTransfer()

    const note = screen.getByTestId('transfer-seats')
    expect(note).toHaveTextContent('Vagas que você paga neste servidor: 7, pagas até 21 de dez. de 2026.')
    expect(note).toHaveTextContent('você segue pagando, como apoiador, até cancelar ou sair do servidor.')
  })

  it('says nothing when I pay for no seats here', () => {
    mocks.billing = billing([subscription({ mine: false })])
    render(<TransferOwnership server={server()} onDone={() => {}} />)
    askToTransfer()

    expect(screen.getByText('Tem certeza?')).toBeInTheDocument()
    expect(screen.queryByTestId('transfer-seats')).not.toBeInTheDocument()
  })

  it('asks nothing about seats where hosting is not charged', () => {
    render(<TransferOwnership server={server({ plan: null })} onDone={() => {}} />)
    askToTransfer()

    expect(mocks.asked.every(([, enabled]) => enabled === false)).toBe(true)
    expect(screen.queryByTestId('transfer-seats')).not.toBeInTheDocument()
  })
})
