import { describe, expect, it, vi, beforeEach } from 'vitest'
import { useState } from 'react'
import { fireEvent, render, screen } from '@testing-library/react'
import { WowStatusMenuItem, WowStatusPanel, WowStatusWatcher } from './WowStatusRailButton'

/** As the rail's menu puts them together (`ServerSidebar` `RailMenu`). */
function WowStatusRailButton() {
  const [open, setOpen] = useState(false)
  return (
    <>
      <WowStatusWatcher />
      <WowStatusMenuItem onOpen={() => setOpen(true)} className="" />
      {open && <WowStatusPanel onClose={() => setOpen(false)} />}
    </>
  )
}

const state = vi.hoisted(() => ({
  user: { id: 'me', showWowStatus: true } as { id: string; showWowStatus?: boolean },
  updateUser: vi.fn(),
  data: undefined as unknown,
  playSound: vi.fn(),
}))

vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: state.user, updateUser: state.updateUser }) }))
vi.mock('@/hooks/useWowForeverStatus', () => ({ useWowForeverStatus: () => ({ data: state.data }) }))
vi.mock('@/lib/soundEffects', () => ({ playSound: state.playSound }))

describe('WoW Forever in the rail menu', () => {
  beforeEach(() => {
    state.user = { id: 'me', showWowStatus: true }
    state.updateUser.mockReset()
    state.playSound.mockReset()
    state.data = {
      status: 'offline',
      rulesets: [
        { id: 'normal', name: 'Normal', status: 'offline' },
        { id: 'pvp', name: 'PvP', status: 'online' },
      ],
      checkedAt: new Date('2026-12-08T15:33:00Z'),
      trackerUrl: 'https://worldofwarcraft.blizzard.com/en-us/forever/us/server-status',
    }
  })

  it('is not in the menu with the setting off', () => {
    state.user = { id: 'me', showWowStatus: false }
    const { container } = render(<WowStatusRailButton />)
    expect(container).toBeEmptyDOMElement()
  })

  it('shows the status and each realm', () => {
    render(<WowStatusRailButton />)
    const key = screen.getByTestId('rail-wow-status')
    expect(key.querySelector('[data-status]')?.getAttribute('data-status')).toBe('offline')
    fireEvent.click(key)
    expect(screen.getByText('Normal')).toBeInTheDocument()
    expect(screen.getByText('PvP')).toBeInTheDocument()
    expect(screen.getByRole('link')).toHaveAttribute('href', expect.stringMatching(/^https:\/\/worldofwarcraft\.blizzard\.com\//))
  })

  it('unknown while there is no answer', () => {
    state.data = undefined
    render(<WowStatusRailButton />)
    expect(screen.getByTestId('rail-wow-status').querySelector('[data-status]')?.getAttribute('data-status')).toBe('unknown')
  })

  it('"hide" turns the setting off', () => {
    render(<WowStatusRailButton />)
    fireEvent.click(screen.getByTestId('rail-wow-status'))
    const hide = screen.getAllByRole('button').find((b) => b.getAttribute('data-testid') !== 'rail-wow-status')!
    fireEvent.click(hide)
    expect(state.updateUser).toHaveBeenCalledWith({ showWowStatus: false })
  })

  it('the servers coming back: a sound and the popup', () => {
    const { rerender } = render(<WowStatusRailButton />)
    expect(screen.queryByTestId('wow-back')).toBeNull()
    state.data = { ...(state.data as object), status: 'online' }
    rerender(<WowStatusRailButton />)
    expect(state.playSound).toHaveBeenCalledWith('reconnected')
    expect(screen.getByTestId('wow-back')).toBeInTheDocument()
  })

  it('no popup on the first answer, even online', () => {
    state.data = { ...(state.data as object), status: 'online' }
    render(<WowStatusRailButton />)
    expect(state.playSound).not.toHaveBeenCalled()
    expect(screen.queryByTestId('wow-back')).toBeNull()
  })
})
