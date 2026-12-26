import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, within } from '@testing-library/react'
import HomePage from '@/pages/HomePage'

const WINDOWS_UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36'
const MAC_UA = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15'
const ANDROID_UA = 'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Mobile Safari/537.36'

const RELEASES: Record<string, { version: string; url: string; size: number; filename: string; signature?: string }> = {
  'windows-x86_64:installer': { version: '0.25.0', url: '/dl/setup.exe', size: 35_800_000, filename: 'setup.exe' },
  'macos-aarch64:installer': { version: '0.25.0', url: '/dl/arm.dmg', size: 30_000_000, filename: 'arm.dmg', signature: 'c2ln' },
  'macos-x86_64:installer': { version: '0.25.0', url: '/dl/intel.dmg', size: 32_000_000, filename: 'intel.dmg', signature: 'c2ln' },
  'linux-x86_64:package': { version: '0.25.0', url: '/dl/app.deb', size: 37_600_000, filename: 'app.deb' },
  'linux-x86_64:archive': { version: '0.25.0', url: '/dl/app.tar.gz', size: 50_200_000, filename: 'app.tar.gz' },
}

function asBrowser(userAgent: string) {
  vi.spyOn(window.navigator, 'userAgent', 'get').mockReturnValue(userAgent)
}

beforeEach(() => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = new URL(String(input), 'http://localhost')
      const file = RELEASES[`${url.searchParams.get('platform')}:${url.searchParams.get('kind')}`]
      return new Response(JSON.stringify(file ?? {}), { status: file ? 200 : 404, headers: { 'Content-Type': 'application/json' } })
    }),
  )
})

afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

describe('HomePage', () => {
  it('reads the headline as whole words, without the decorative glitch copy', async () => {
    asBrowser(WINDOWS_UA)
    render(<HomePage />)
    expect(screen.getByRole('heading', { level: 1, name: 'Seu grupo, em tempo real' })).toBeInTheDocument()
    await screen.findAllByTestId('hero-download')
  })

  it('offers the installer for this computer and lists every download with its version', async () => {
    asBrowser(WINDOWS_UA)
    render(<HomePage />)
    const [hero] = await screen.findAllByTestId('hero-download')
    expect(hero).toHaveAttribute('href', '/dl/setup.exe')
    expect(hero).toHaveTextContent('Baixar para Windows')

    const windows = screen.getByTestId('download-windows')
    expect(await within(windows).findByText(/0\.25\.0/)).toBeInTheDocument()
    const linux = screen.getByTestId('download-linux')
    expect(await within(linux).findByRole('link', { name: '.deb' })).toHaveAttribute('href', '/dl/app.deb')
    expect(within(linux).getByRole('link', { name: '.tar.gz' })).toHaveAttribute('href', '/dl/app.tar.gz')
  })

  it('sends a Mac to the row with both chips: the browser does not say which one it has', async () => {
    asBrowser(MAC_UA)
    render(<HomePage />)
    const [hero] = await screen.findAllByTestId('hero-download')
    expect(hero).toHaveAttribute('href', '#baixar')
    expect(hero).toHaveTextContent('Baixar para macOS')
    const mac = screen.getByTestId('download-macos')
    expect(await within(mac).findByRole('link', { name: 'Apple Silicon' })).toHaveAttribute('href', '/dl/arm.dmg')
    expect(await within(mac).findByRole('link', { name: 'Intel' })).toHaveAttribute('href', '/dl/intel.dmg')
    expect(screen.queryByText(/ainda não está disponível/)).not.toBeInTheDocument()
  })

  it('lists the features, with texts shared with the guided tour', async () => {
    asBrowser(WINDOWS_UA)
    render(<HomePage />)
    const section = screen.getByRole('region', { name: 'Tudo o que vem junto' })
    expect(within(section).getByRole('heading', { name: 'Chat por cima do jogo' })).toBeInTheDocument()
    expect(within(section).getByRole('heading', { name: 'Criptografia de ponta a ponta' })).toBeInTheDocument()
    expect(within(section).getByRole('heading', { name: 'Soundboard' })).toBeInTheDocument()
    expect(within(section).getAllByRole('article')).toHaveLength(10)
    await screen.findAllByTestId('hero-download')
  })

  it('credits the games in the screenshots, with their licenses', async () => {
    asBrowser(WINDOWS_UA)
    render(<HomePage />)
    expect(screen.getByRole('link', { name: '0 A.D. (Wildfire Games, CC BY-SA 3.0)' })).toHaveAttribute(
      'href',
      'https://commons.wikimedia.org/wiki/File:0_A.D._alpha_25_-_playing_as_Spartans.jpg',
    )
    expect(screen.getByRole('link', { name: 'Veloren (Veloren Project, GPL 3.0)' })).toBeInTheDocument()
    expect(screen.getByText(/recortadas e com desenhos por cima/)).toBeInTheDocument()
    await screen.findAllByTestId('hero-download')
  })

  it('sends phones to the web app and says there is no installer for them', async () => {
    asBrowser(ANDROID_UA)
    render(<HomePage />)
    const [open] = await screen.findAllByTestId('hero-open')
    expect(open).toHaveAttribute('href', '/app/')
    expect(screen.getByText(/O app para Android ainda não está disponível/)).toBeInTheDocument()
  })
})
