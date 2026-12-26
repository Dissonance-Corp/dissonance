import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { renderHook, waitFor } from '@testing-library/react'

const mocks = vi.hoisted(() => ({ updateGlobalGame: vi.fn() }))
vi.mock('@/stores/presenceStore', () => ({ updateGlobalGame: mocks.updateGlobalGame }))
vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: { id: 'me', showGameActivity: true } }) }))

import { useGameActivity } from './useGameActivity'

const ICON = 'data:image/png;base64,iVBORw0KGgo='

function bridge(info: unknown) {
  window.dissonanceDesktop = {
    isDesktop: true,
    getCurrentGame: vi.fn().mockResolvedValue('AION 2'),
    getGameShareInfo: vi.fn().mockResolvedValue(info),
  }
}

describe('useGameActivity: the game pictures', () => {
  let fetchMock: ReturnType<typeof vi.fn>

  beforeEach(() => {
    mocks.updateGlobalGame.mockClear()
    fetchMock = vi.fn().mockResolvedValue({ ok: true, status: 204 })
    vi.stubGlobal('fetch', fetchMock)
  })

  afterEach(() => {
    vi.unstubAllGlobals()
    delete window.dissonanceDesktop
  })

  const iconPuts = () => fetchMock.mock.calls.filter(([url]) => url === '/api/me/game-icon')

  it('sends the icon once and announces it with the Steam id', async () => {
    bridge({ game: 'AION 2', icon: ICON, steamAppId: 3393110 })
    renderHook(() => useGameActivity())

    await waitFor(() =>
      expect(mocks.updateGlobalGame).toHaveBeenCalledWith('AION 2', null, { steamAppId: 3393110, hasIcon: true })
    )
    expect(iconPuts()).toHaveLength(1)
    const [, init] = iconPuts()[0]
    expect(init.method).toBe('PUT')
    expect(JSON.parse(init.body)).toEqual({ game: 'AION 2', image: ICON })
  })

  it('an icon of another game (the window is not the game playing) is not used', async () => {
    bridge({ game: 'Valheim', icon: ICON, steamAppId: 892970 })
    renderHook(() => useGameActivity())

    await waitFor(() => expect(mocks.updateGlobalGame).toHaveBeenCalledWith('AION 2', null, {}))
    expect(iconPuts()).toHaveLength(0)
  })

  it('a refused icon is not announced', async () => {
    fetchMock.mockResolvedValue({ ok: false, status: 422 })
    bridge({ game: 'AION 2', icon: ICON, steamAppId: null })
    renderHook(() => useGameActivity())

    await waitFor(() =>
      expect(mocks.updateGlobalGame).toHaveBeenCalledWith('AION 2', null, { steamAppId: null, hasIcon: false })
    )
  })

  it('an older desktop app (no game info) still reports the game', async () => {
    window.dissonanceDesktop = { isDesktop: true, getCurrentGame: vi.fn().mockResolvedValue('AION 2') }
    renderHook(() => useGameActivity())
    await waitFor(() => expect(mocks.updateGlobalGame).toHaveBeenCalledWith('AION 2', null, {}))
  })
})
