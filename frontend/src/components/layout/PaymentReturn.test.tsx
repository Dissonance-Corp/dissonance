import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, waitFor } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { PaymentReturn } from './PaymentReturn'
import { useToastStore } from '@/stores/toastStore'

const mocks = vi.hoisted(() => ({ sync: vi.fn() }))

vi.mock('@/hooks/useBilling', () => ({ syncSubscription: mocks.sync }))
// No waiting between tries.
vi.mock('@/lib/billing', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/lib/billing')>()
  return {
    ...actual,
    confirmPayment: (ask: Parameters<typeof actual.confirmPayment>[0]) => actual.confirmPayment(ask, { tries: 3, sleep: async () => {} }),
  }
})

function renderAt(address: string) {
  const client = new QueryClient()
  const invalidate = vi.spyOn(client, 'invalidateQueries')

  render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[address]}>
        <PaymentReturn />
      </MemoryRouter>
    </QueryClientProvider>
  )

  return invalidate
}

const lastToast = () => useToastStore.getState().toasts.at(-1)

describe('PaymentReturn (docs/hosting-plans.md)', () => {
  beforeEach(() => {
    mocks.sync.mockReset()
    useToastStore.setState({ toasts: [] })
  })

  it('asks the server to confirm the payment, and says it is confirmed', async () => {
    mocks.sync.mockResolvedValue({ status: 'active', seats: 3 })
    const invalidate = renderAt('/app/servers/s1?billing=sub1')

    await waitFor(() => expect(lastToast()).toMatchObject({ type: 'success', title: 'Pagamento confirmado', description: '3 vagas' }))
    expect(mocks.sync).toHaveBeenCalledWith('s1', 'sub1')
    // The server and its plan are read again wherever they are shown.
    expect(invalidate).toHaveBeenCalledWith({ queryKey: ['servers'] })
    expect(invalidate).toHaveBeenCalledWith({ queryKey: ['server', 's1'] })
  })

  it('asks again while the payment is not confirmed', async () => {
    mocks.sync.mockResolvedValueOnce({ status: 'pending', seats: 3 }).mockResolvedValueOnce({ status: 'active', seats: 3 })
    renderAt('/app/servers/s1?billing=sub1')

    await waitFor(() => expect(lastToast()).toMatchObject({ title: 'Pagamento confirmado' }))
    expect(mocks.sync).toHaveBeenCalledTimes(2)
  })

  it('says the payment is not confirmed yet when it stays pending', async () => {
    mocks.sync.mockResolvedValue({ status: 'pending', seats: 3 })
    renderAt('/app/servers/s1?billing=sub1')

    await waitFor(() => expect(lastToast()).toMatchObject({ type: 'info', title: 'Pagamento ainda não confirmado' }))
    expect(mocks.sync).toHaveBeenCalledTimes(3)
  })

  it('says so when the payment could not be checked', async () => {
    mocks.sync.mockRejectedValue(new Error('payment_provider_unavailable'))
    renderAt('/app/servers/s1?billing=sub1')

    await waitFor(() => expect(lastToast()).toMatchObject({ type: 'error', title: 'Não foi possível conferir o pagamento' }))
  })

  it('does nothing on any other address', async () => {
    renderAt('/app/servers/s1')
    renderAt('/app/servers/s1/channels/c1?billing=sub1')
    renderAt('/app')

    await new Promise((done) => setTimeout(done, 20))
    expect(mocks.sync).not.toHaveBeenCalled()
    expect(useToastStore.getState().toasts).toEqual([])
  })
})
