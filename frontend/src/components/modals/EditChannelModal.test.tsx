import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import type { Channel } from '@/hooks/useServers'

const mutateAsync = vi.fn()
vi.mock('@/hooks/useServers', () => ({
  useUpdateChannel: () => ({ mutateAsync, isPending: false }),
}))

import { EditChannelModal } from './EditChannelModal'

const channel = (extra: Partial<Channel> = {}): Channel => ({
  id: 'c1',
  name: 'conversa',
  type: 'text',
  topic: null,
  position: 1,
  categoryId: null,
  ...extra,
})

function open(ch: Channel) {
  render(<EditChannelModal serverId="s1" channel={ch} icon={null} open onOpenChange={() => {}} onDelete={() => {}} />)
}

describe('EditChannelModal slow mode', () => {
  beforeEach(() => mutateAsync.mockReset().mockResolvedValue({}))

  it('starts from the saved value and sends only what changed', async () => {
    open(channel({ slowmodeSeconds: 30 }))
    const picker = screen.getByTestId('edit-channel-slowmode')
    expect(picker).toHaveTextContent('30 s')

    await userEvent.click(picker)
    await userEvent.click(await screen.findByRole('menuitemradio', { name: '5 min' }))
    expect(picker).toHaveTextContent('5 min')

    await userEvent.click(screen.getByRole('button', { name: 'Salvar' }))
    expect(mutateAsync).toHaveBeenCalledWith({ serverId: 's1', channelId: 'c1', attrs: { slowmode_seconds: 300 } })
  })

  it('can be turned off', async () => {
    open(channel({ slowmodeSeconds: 3600 }))
    await userEvent.click(screen.getByTestId('edit-channel-slowmode'))
    await userEvent.click(await screen.findByRole('menuitemradio', { name: 'Desligado' }))
    await userEvent.click(screen.getByRole('button', { name: 'Salvar' }))
    expect(mutateAsync).toHaveBeenCalledWith({ serverId: 's1', channelId: 'c1', attrs: { slowmode_seconds: 0 } })
  })

  it('nothing to save while the value is the same', () => {
    open(channel())
    expect(screen.getByTestId('edit-channel-slowmode')).toHaveTextContent('Desligado')
    expect(screen.getByRole('button', { name: 'Salvar' })).toBeDisabled()
  })

  it('voice channels have no slow mode', () => {
    open(channel({ type: 'voice' }))
    expect(screen.queryByTestId('edit-channel-slowmode')).not.toBeInTheDocument()
  })
})
