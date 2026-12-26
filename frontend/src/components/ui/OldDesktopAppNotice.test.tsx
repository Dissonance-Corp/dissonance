import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { DOWNLOADS_PAGE, OldDesktopAppNotice, SNOOZE_MS } from './OldDesktopAppNotice'
import { detectPlatform, latestFile } from '@/lib/downloads'

vi.mock('@/lib/downloads', () => ({ detectPlatform: vi.fn(), latestFile: vi.fn() }))

const TEXT = /Este aplicativo foi descontinuado/

function insideOldApp() {
  window.dissonanceDesktop = { isDesktop: true, getCurrentGame: async () => null }
}

beforeEach(() => {
  localStorage.clear()
  vi.clearAllMocks()
  vi.mocked(detectPlatform).mockReturnValue('linux')
  vi.mocked(latestFile).mockResolvedValue(null)
})

afterEach(() => {
  delete (window as { dissonanceDesktop?: unknown }).dissonanceDesktop
  vi.restoreAllMocks()
})

describe('OldDesktopAppNotice', () => {
  it('shows nothing in a regular browser', () => {
    render(<OldDesktopAppNotice />)
    expect(screen.queryByText(TEXT)).toBeNull()
    expect(latestFile).not.toHaveBeenCalled()
  })

  it('shows inside the old app, with a link to the downloads page in a new window', () => {
    insideOldApp()
    render(<OldDesktopAppNotice />)
    expect(screen.getByText(TEXT)).toBeTruthy()
    const link = screen.getByRole('link', { name: 'Baixar' })
    expect(link.getAttribute('href')).toBe(DOWNLOADS_PAGE)
    expect(link.getAttribute('target')).toBe('_blank')
  })

  it('offers the installer itself on Windows', async () => {
    insideOldApp()
    vi.mocked(detectPlatform).mockReturnValue('windows')
    vi.mocked(latestFile).mockResolvedValue({ version: '0.32.0', url: '/uploads/desktop/setup.exe', size: 1, filename: 'setup.exe' })
    render(<OldDesktopAppNotice />)
    const link = await screen.findByRole('link', { name: 'Baixar para Windows' })
    expect(link.getAttribute('href')).toBe('/uploads/desktop/setup.exe')
    expect(latestFile).toHaveBeenCalledWith('windows')
  })

  it('stays hidden after being dismissed, and comes back later', () => {
    insideOldApp()
    const now = vi.spyOn(Date, 'now').mockReturnValue(1_800_000_000_000)
    render(<OldDesktopAppNotice />)
    fireEvent.click(screen.getByRole('button', { name: 'Dispensar' }))
    expect(screen.queryByText(TEXT)).toBeNull()

    // The next time the app opens.
    cleanup()
    render(<OldDesktopAppNotice />)
    expect(screen.queryByText(TEXT)).toBeNull()

    cleanup()
    now.mockReturnValue(1_800_000_000_000 + SNOOZE_MS + 1)
    render(<OldDesktopAppNotice />)
    expect(screen.getByText(TEXT)).toBeTruthy()
  })
})
