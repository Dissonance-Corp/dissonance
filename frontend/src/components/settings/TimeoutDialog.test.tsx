import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import type { ServerMemberInfo } from '@/hooks/useServers'

const mutateAsync = vi.fn()
vi.mock('@/hooks/useMemberOverview', () => ({
  useTimeoutMember: () => ({ mutateAsync, isPending: false }),
}))

import { TimeoutDialog } from './TimeoutDialog'

const member = (extra: Partial<ServerMemberInfo> = {}): ServerMemberInfo => ({
  userId: 'u2',
  displayName: 'Bruno',
  avatarUrl: null,
  role: null,
  ...extra,
})

describe('TimeoutDialog', () => {
  beforeEach(() => mutateAsync.mockReset().mockResolvedValue(undefined))

  it('sends the chosen length (10 min by default)', async () => {
    const onClose = vi.fn()
    render(<TimeoutDialog serverId="s1" member={member()} onClose={onClose} />)

    await userEvent.click(screen.getByRole('button', { name: 'Castigar' }))
    expect(mutateAsync).toHaveBeenLastCalledWith({ serverId: 's1', userId: 'u2', seconds: 600 })

    await userEvent.click(screen.getByRole('radio', { name: '1 semana' }))
    await userEvent.click(screen.getByRole('button', { name: 'Castigar' }))
    expect(mutateAsync).toHaveBeenLastCalledWith({ serverId: 's1', userId: 'u2', seconds: 604_800 })
    expect(onClose).toHaveBeenCalled()
  })

  it('while one is running, says until when and can lift it', async () => {
    const until = new Date(Date.now() + 5 * 60_000).toISOString()
    render(<TimeoutDialog serverId="s1" member={member({ timedOutUntil: until })} onClose={() => {}} />)

    expect(screen.getByText(/De castigo até/)).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Tirar castigo' }))
    expect(mutateAsync).toHaveBeenLastCalledWith({ serverId: 's1', userId: 'u2', seconds: 0 })
  })

  it('an ended timeout offers nothing to lift', () => {
    const until = new Date(Date.now() - 1000).toISOString()
    render(<TimeoutDialog serverId="s1" member={member({ timedOutUntil: until })} onClose={() => {}} />)
    expect(screen.queryByRole('button', { name: 'Tirar castigo' })).not.toBeInTheDocument()
  })
})
