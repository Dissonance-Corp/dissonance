import { describe, it, expect, afterEach, beforeEach, vi } from 'vitest'
import { render, within, fireEvent, act, waitFor } from '@testing-library/react'
import { DesktopTitleBar } from './DesktopTitleBar'
import type { DesktopWindowState } from '@/lib/gameActivity'

// The bar is appended to <html>, outside <body>, so query from there.
const screen = within(document.documentElement)

describe('DesktopTitleBar', () => {
  const base: DesktopWindowState = { customTitleBar: true, maximized: false, fullscreen: false, focused: true }
  let push: (state: DesktopWindowState) => void
  const windowAction = vi.fn()
  const stop = vi.fn()

  function install(state: DesktopWindowState | null) {
    window.dissonanceDesktop = {
      isDesktop: true,
      getCurrentGame: async () => null,
      getWindowState: async () => state,
      windowAction,
      onWindowState: (callback) => {
        push = callback
        return stop
      },
    }
  }

  beforeEach(() => {
    windowAction.mockReset()
    stop.mockReset()
  })

  afterEach(() => {
    delete (window as { dissonanceDesktop?: unknown }).dissonanceDesktop
    document.documentElement.classList.remove('has-titlebar')
  })

  it('draws the three buttons and reserves room for itself', async () => {
    install(base)
    render(<DesktopTitleBar />)
    expect(await screen.findByRole('button', { name: 'Fechar' })).toBeTruthy()
    expect(screen.getByRole('button', { name: 'Minimizar' })).toBeTruthy()
    expect(screen.getByRole('button', { name: 'Maximizar' })).toBeTruthy()
    expect(document.documentElement.classList.contains('has-titlebar')).toBe(true)
  })

  it('sends each button to the desktop app', async () => {
    install(base)
    render(<DesktopTitleBar />)
    fireEvent.click(await screen.findByRole('button', { name: 'Fechar' }))
    fireEvent.click(screen.getByRole('button', { name: 'Minimizar' }))
    fireEvent.click(screen.getByRole('button', { name: 'Maximizar' }))
    expect(windowAction.mock.calls.map((c) => c[0])).toEqual(['close', 'minimize', 'toggle-maximize'])
  })

  it('offers to restore a maximised window and follows focus', async () => {
    install(base)
    const { container } = render(<DesktopTitleBar />)
    await screen.findByRole('button', { name: 'Maximizar' })
    act(() => push({ ...base, maximized: true, focused: false }))
    expect(screen.getByRole('button', { name: 'Restaurar' })).toBeTruthy()
    expect(document.querySelector('.titlebar')?.getAttribute('data-focused')).toBe('false')
    expect(container).toBeTruthy()
  })

  it('steps aside in fullscreen, and gives the room back', async () => {
    install(base)
    render(<DesktopTitleBar />)
    await screen.findByRole('button', { name: 'Fechar' })
    act(() => push({ ...base, fullscreen: true }))
    expect(screen.queryByRole('button', { name: 'Fechar' })).toBeNull()
    expect(document.documentElement.classList.contains('has-titlebar')).toBe(false)
    act(() => push(base))
    expect(screen.getByRole('button', { name: 'Fechar' })).toBeTruthy()
  })

  it('draws nothing where the native bar stays', async () => {
    install({ ...base, customTitleBar: false })
    render(<DesktopTitleBar />)
    await waitFor(() => expect(window.dissonanceDesktop?.getWindowState).toBeTruthy())
    await Promise.resolve()
    expect(screen.queryByRole('button', { name: 'Fechar' })).toBeNull()
    expect(document.documentElement.classList.contains('has-titlebar')).toBe(false)
  })

  it('does nothing in a browser or with an older desktop build, and stops listening on unmount', async () => {
    const { unmount } = render(<DesktopTitleBar />)
    expect(screen.queryByRole('button', { name: 'Fechar' })).toBeNull()
    unmount()

    window.dissonanceDesktop = { isDesktop: true, getCurrentGame: async () => null }
    expect(() => render(<DesktopTitleBar />)).not.toThrow()

    install(base)
    const later = render(<DesktopTitleBar />)
    await screen.findByRole('button', { name: 'Fechar' })
    later.unmount()
    expect(stop).toHaveBeenCalled()
    expect(document.documentElement.classList.contains('has-titlebar')).toBe(false)
  })
})
