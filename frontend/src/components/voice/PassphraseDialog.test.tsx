import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import i18n from '@/i18n'
import { useCallKeys } from '@/lib/callKeys'
import { useToastStore } from '@/stores/toastStore'
import { PassphraseDialog } from './PassphraseDialog'

const setCallKey = vi.fn(async (channelId: string, passphrase: string | null) => {
  const channels = new Set(useCallKeys.getState().channels)
  if (passphrase) channels.add(channelId)
  else channels.delete(channelId)
  useCallKeys.setState({ channels })
})
const rejoinWithNewKey = vi.fn()

vi.mock('@/lib/callKeys', async (original) => ({
  ...(await original<typeof import('@/lib/callKeys')>()),
  setCallKey: (channelId: string, passphrase: string | null) => setCallKey(channelId, passphrase),
}))
vi.mock('@/hooks/useVoice', () => ({ rejoinWithNewKey: (id: string) => rejoinWithNewKey(id) }))

const toasts = () => useToastStore.getState().toasts.map((t) => t.title)

beforeEach(async () => {
  vi.clearAllMocks()
  useCallKeys.setState({ channels: new Set() })
  useToastStore.setState({ toasts: [] })
  await i18n.changeLanguage('en')
})

describe('the passphrase of a voice channel', () => {
  it('is saved, says when it is weak, and the call is joined again with it', async () => {
    const onClose = vi.fn()
    render(<PassphraseDialog channelId="ch1" channelName="#geral" open onClose={onClose} />)
    expect(screen.getByText('Encrypt geral')).toBeInTheDocument()
    expect(screen.getByText(/Everyone in the call types the same passphrase/)).toBeInTheDocument()
    expect(screen.queryByTestId('call-passphrase-remove')).toBeNull()

    await userEvent.type(screen.getByTestId('call-passphrase-input'), 'curta')
    expect(screen.getByText(/12\+ characters/)).toBeInTheDocument()
    await userEvent.type(screen.getByTestId('call-passphrase-input'), ' mas agora bem comprida')
    expect(screen.queryByText(/12\+ characters/)).toBeNull()
    await userEvent.click(screen.getByTestId('call-passphrase-save'))

    await waitFor(() => expect(onClose).toHaveBeenCalled())
    expect(setCallKey).toHaveBeenCalledWith('ch1', 'curta mas agora bem comprida')
    expect(rejoinWithNewKey).toHaveBeenCalledWith('ch1')
    expect(toasts()).toContain('channel encryption key saved')
  })

  it('can be removed when there is one', async () => {
    useCallKeys.setState({ channels: new Set(['ch1']) })
    render(<PassphraseDialog channelId="ch1" channelName="#geral" open onClose={() => {}} />)
    expect(screen.getByTestId('call-passphrase-input')).toHaveAttribute('placeholder', 'New passphrase')
    await userEvent.click(screen.getByTestId('call-passphrase-remove'))
    await waitFor(() => expect(setCallKey).toHaveBeenCalledWith('ch1', null))
    expect(toasts()).toContain('channel encryption key removed')
  })
})
