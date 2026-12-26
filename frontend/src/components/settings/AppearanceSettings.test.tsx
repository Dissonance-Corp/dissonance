import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { AppearanceSettings } from './AppearanceSettings'
import { useThemeStore } from '@/stores/themeStore'
import type { CustomTheme } from '@/lib/themesApi'

vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: { id: 'me', displayName: 'Ana' } }) }))

const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200, headers: { 'Content-Type': 'application/json' } })

function theme(id: string, name: string, published: boolean): CustomTheme {
  return { id, name, base: 'dark', colors: {}, radius: 8, overrides: [], published, uses: 0, mine: true }
}

let mine: CustomTheme[]

beforeEach(() => {
  localStorage.clear()
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input)
      if (url === '/api/themes/mine') return json({ themes: mine })
      return json({ themes: [], more: false })
    })
  )
})

async function openCommunity() {
  useThemeStore.setState({ customThemes: Object.fromEntries(mine.map((x) => [x.id, x])) })
  render(<AppearanceSettings onCloseSettings={() => {}} />)
  await userEvent.click(screen.getByTestId('theme-tab-community'))
  return screen.findByTestId('theme-share')
}

describe('sharing a theme from the community tab', () => {
  it('offers my private themes to publish', async () => {
    mine = [theme('t1', 'Azeroth', false), theme('t2', 'Já publicado', true)]
    const banner = await openCommunity()
    await userEvent.click(screen.getByTestId('theme-share-publish'))
    expect(await screen.findByRole('menuitem', { name: /Azeroth/ })).toBeInTheDocument()
    expect(screen.queryByRole('menuitem', { name: /Já publicado/ })).not.toBeInTheDocument()
    await userEvent.click(screen.getByRole('menuitem', { name: /Azeroth/ }))
    expect(await screen.findByTestId('theme-publish-confirm')).toBeInTheDocument()
    expect(banner).toBeInTheDocument()
  })

  it('with no theme of mine, says how to make one', async () => {
    mine = []
    const banner = await openCommunity()
    expect(screen.queryByTestId('theme-share-publish')).not.toBeInTheDocument()
    expect(banner.querySelector('button')).not.toBeNull()
  })
})
