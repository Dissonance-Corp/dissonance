import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, screen, fireEvent, waitFor } from '@testing-library/react'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { WowAddonUpdateButton } from './WowAddonUpdateButton'
import { toast } from '@/stores/toastStore'

function renderButton() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={client}>
      <WowAddonUpdateButton />
    </QueryClientProvider>,
  )
}

function bridge(over: Record<string, unknown> = {}) {
  window.dissonanceDesktop = {
    isDesktop: true,
    getCurrentGame: async () => null,
    getWowAddonStatus: vi.fn(async () => ({ outdated: true, installed: '0.1.0', bundled: '0.2.0' })),
    updateWowAddon: vi.fn(async () => true),
    ...over,
  } as unknown as typeof window.dissonanceDesktop
  return window.dissonanceDesktop as unknown as { getWowAddonStatus: ReturnType<typeof vi.fn>; updateWowAddon: ReturnType<typeof vi.fn> }
}

describe('WowAddonUpdateButton', () => {
  beforeEach(() => {
    vi.spyOn(toast, 'success').mockImplementation(() => undefined as never)
    vi.spyOn(toast, 'error').mockImplementation(() => undefined as never)
  })
  afterEach(() => {
    delete window.dissonanceDesktop
    vi.restoreAllMocks()
  })

  it('shows nothing in a regular browser', () => {
    renderButton()
    expect(screen.queryByTestId('wow-addon-update-button')).toBeNull()
  })

  it('shows nothing in an older desktop build that cannot update the addon', async () => {
    bridge({ getWowAddonStatus: undefined, updateWowAddon: undefined })
    renderButton()
    await new Promise((r) => setTimeout(r, 20))
    expect(screen.queryByTestId('wow-addon-update-button')).toBeNull()
  })

  it('shows nothing when the addon is current', async () => {
    const b = bridge({ getWowAddonStatus: vi.fn(async () => ({ outdated: false })) })
    renderButton()
    await waitFor(() => expect(b.getWowAddonStatus).toHaveBeenCalled())
    expect(screen.queryByTestId('wow-addon-update-button')).toBeNull()
  })

  it('offers the update with the new version, updates on click and warns about /reload', async () => {
    const b = bridge()
    renderButton()
    const button = await screen.findByTestId('wow-addon-update-button')
    expect(button.textContent).toContain('0.2.0')

    b.getWowAddonStatus.mockResolvedValue({ outdated: false })
    fireEvent.click(button)

    await waitFor(() => expect(toast.success).toHaveBeenCalledWith(expect.stringContaining('/reload')))
    expect(b.updateWowAddon).toHaveBeenCalledTimes(1)
    await waitFor(() => expect(screen.queryByTestId('wow-addon-update-button')).toBeNull())
  })

  it('says so when the update fails and keeps the button', async () => {
    bridge({ updateWowAddon: vi.fn(async () => false) })
    renderButton()
    fireEvent.click(await screen.findByTestId('wow-addon-update-button'))

    await waitFor(() => expect(toast.error).toHaveBeenCalled())
    expect(screen.getByTestId('wow-addon-update-button')).toBeTruthy()
  })
})
