import { describe, it, expect, afterEach, beforeEach, vi } from 'vitest'
import { renderHook, act, render, screen, fireEvent } from '@testing-library/react'
import { armGameShare, safeIcon, useGameShareSuggestion } from './useGameShareSuggestion'
import { GameShareCard } from '@/components/voice/GameShareCard'

const ICON = 'data:image/png;base64,iVBORw0KGgo='

function setBridge(extra: Record<string, unknown>) {
  window.dissonanceDesktop = { isDesktop: true, getCurrentGame: async () => null, ...extra }
}

afterEach(() => {
  delete (window as { dissonanceDesktop?: unknown }).dissonanceDesktop
  vi.useRealTimers()
})

describe('safeIcon', () => {
  it('keeps a data: image and drops anything else', () => {
    expect(safeIcon(ICON)).toBe(ICON)
    expect(safeIcon('https://evil.example/x.png')).toBe('')
    expect(safeIcon('data:text/html;base64,PGgxPg==')).toBe('')
    expect(safeIcon('javascript:alert(1)')).toBe('')
    expect(safeIcon(undefined)).toBe('')
  })
})

describe('useGameShareSuggestion', () => {
  beforeEach(() => vi.useFakeTimers())

  it('suggests the running game and can be dismissed until another one starts', async () => {
    const getGameShareInfo = vi.fn().mockResolvedValue({ game: 'World of Warcraft', icon: ICON })
    setBridge({ getGameShareInfo })
    const { result } = renderHook(() => useGameShareSuggestion(true))
    await act(async () => {})
    expect(result.current.suggestion).toEqual({ game: 'World of Warcraft', icon: ICON })

    act(() => result.current.dismiss())
    expect(result.current.suggestion).toBeNull()

    // Same game keeps being detected: stays dismissed.
    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000)
    })
    expect(result.current.suggestion).toBeNull()

    // Game closes, then comes back: suggested again.
    getGameShareInfo.mockResolvedValue(null)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000)
    })
    getGameShareInfo.mockResolvedValue({ game: 'World of Warcraft', icon: ICON })
    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000)
    })
    expect(result.current.suggestion?.game).toBe('World of Warcraft')
  })

  it('does not look for a game while disabled', async () => {
    const getGameShareInfo = vi.fn().mockResolvedValue({ game: 'Dota 2', icon: '' })
    setBridge({ getGameShareInfo })
    const { result } = renderHook(() => useGameShareSuggestion(false))
    await act(async () => {
      await vi.advanceTimersByTimeAsync(30_000)
    })
    expect(getGameShareInfo).not.toHaveBeenCalled()
    expect(result.current.suggestion).toBeNull()
  })

  it('works in a regular browser and with older desktop builds', async () => {
    const { result } = renderHook(() => useGameShareSuggestion(true))
    expect(result.current.suggestion).toBeNull()

    setBridge({})
    const old = renderHook(() => useGameShareSuggestion(true))
    await act(async () => {})
    expect(old.result.current.suggestion).toBeNull()
  })

  it('survives a failing lookup', async () => {
    setBridge({ getGameShareInfo: vi.fn().mockRejectedValue(new Error('boom')) })
    const { result } = renderHook(() => useGameShareSuggestion(true))
    await act(async () => {})
    expect(result.current.suggestion).toBeNull()
  })

  it('refuses an icon that is not a data: image', async () => {
    setBridge({ getGameShareInfo: vi.fn().mockResolvedValue({ game: 'Dota 2', icon: 'https://evil.example/x.png' }) })
    const { result } = renderHook(() => useGameShareSuggestion(true))
    await act(async () => {})
    expect(result.current.suggestion).toEqual({ game: 'Dota 2', icon: '' })
  })
})

describe('armGameShare', () => {
  it('asks the desktop app and reports whether the window is still there', async () => {
    setBridge({ armGameShare: vi.fn().mockResolvedValue(true) })
    expect(await armGameShare()).toBe(true)
    setBridge({ armGameShare: vi.fn().mockResolvedValue(false) })
    expect(await armGameShare()).toBe(false)
    setBridge({ armGameShare: vi.fn().mockRejectedValue(new Error('x')) })
    expect(await armGameShare()).toBe(false)
  })

  it('is false in a browser or an older desktop build', async () => {
    expect(await armGameShare()).toBe(false)
    setBridge({})
    expect(await armGameShare()).toBe(false)
  })
})

describe('GameShareCard', () => {
  it('shows the game, its icon and that nothing is shared yet', () => {
    setBridge({ armGameShare: vi.fn().mockResolvedValue(true) })
    render(<GameShareCard game={{ game: 'World of Warcraft', icon: ICON }} onShare={vi.fn()} onDismiss={vi.fn()} />)
    expect(screen.getByText('World of Warcraft')).toBeInTheDocument()
    expect(screen.getByText('Jogando')).toBeInTheDocument()
    expect(document.querySelector('img')?.getAttribute('src')).toBe(ICON)
  })

  it('arms the game window and then starts the share', async () => {
    const calls: string[] = []
    setBridge({ armGameShare: vi.fn(async () => (calls.push('arm'), true)) })
    const onShare = vi.fn(() => void calls.push('share'))
    render(<GameShareCard game={{ game: 'Dota 2', icon: '' }} onShare={onShare} onDismiss={vi.fn()} />)

    fireEvent.click(screen.getByRole('button', { name: 'Transmitir o jogo' }))
    await act(async () => {})
    expect(calls).toEqual(['arm', 'share'])
  })

  it('dismisses without sharing', () => {
    const onShare = vi.fn()
    const onDismiss = vi.fn()
    render(<GameShareCard game={{ game: 'Dota 2', icon: '' }} onShare={onShare} onDismiss={onDismiss} />)
    fireEvent.click(screen.getByRole('button', { name: 'Dispensar a sugestão' }))
    expect(onDismiss).toHaveBeenCalled()
    expect(onShare).not.toHaveBeenCalled()
  })
})
