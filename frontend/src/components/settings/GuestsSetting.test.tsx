import { describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { GuestsSetting } from './GuestsSetting'
import type { ServerDetail } from '@/hooks/useServers'

const mutateAsync = vi.fn(async () => ({}))
vi.mock('@/hooks/useServers', () => ({ useUpdateServer: () => ({ mutateAsync, isPending: false }) }))

const server = { id: 's1', name: 'Casa', ownerId: 'o', allowGuests: true } as unknown as ServerDetail

describe('GuestsSetting (docs/federation.md section 7)', () => {
  it('shows whether guests of other instances may join, and turns it off', async () => {
    render(<GuestsSetting server={server} />)
    const toggle = screen.getByRole('switch')
    expect(toggle).toHaveAttribute('aria-checked', 'true')
    fireEvent.click(toggle)
    await waitFor(() => expect(mutateAsync).toHaveBeenCalledWith({ serverId: 's1', attrs: { allow_guests: false } }))
  })

  it('reads a server without the field as open to guests (the default)', () => {
    render(<GuestsSetting server={{ ...server, allowGuests: undefined }} />)
    expect(screen.getByRole('switch')).toHaveAttribute('aria-checked', 'true')
  })
})
