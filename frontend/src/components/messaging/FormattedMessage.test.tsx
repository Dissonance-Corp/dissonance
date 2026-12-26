import { describe, it, expect, vi } from 'vitest'
import { render, screen } from '@testing-library/react'
import { FormattedMessage } from './FormattedMessage'

vi.mock('@/hooks/useGifs', () => ({
  gifErrorMessage: () => '',
  useGifFavorites: () => ({ data: [] }),
  useAddFavoriteGif: () => ({ mutateAsync: vi.fn() }),
  useRemoveFavoriteGif: () => ({ mutateAsync: vi.fn() }),
}))

describe('FormattedMessage mentions', () => {
  it('highlights the whole name of a member, spaces included', () => {
    render(
      <FormattedMessage
        content="Bem-vindo(a) a meu saulo, @antonio wagner Sousa! Fique à vontade"
        mentionNames={['antonio wagner Sousa', 'saulo']}
      />
    )

    expect(screen.getByText('@antonio wagner Sousa').tagName).toBe('SPAN')
  })

  it('prefers the longest member name that matches', () => {
    render(<FormattedMessage content="oi @Paulo Gabriel Oliveira" mentionNames={['Paulo Gabriel Oliveira', 'Paulo']} />)
    expect(screen.getByText('@Paulo Gabriel Oliveira')).toBeTruthy()
  })

  it('does not match a known name inside a longer word', () => {
    render(<FormattedMessage content="oi @anabela" mentionNames={['ana']} />)
    expect(screen.getByText('@anabela')).toBeTruthy()
    expect(screen.queryByText('@ana')).toBeNull()
  })

  it('without member names (e.g. DMs), falls back to a single word', () => {
    render(<FormattedMessage content="oi @antonio wagner" />)
    expect(screen.getByText('@antonio')).toBeTruthy()
  })

  it('keeps @everyone, bold, inline code and channels working', () => {
    const { container } = render(
      <FormattedMessage content="@everyone **forte** `codigo` #geral" mentionNames={['everyone fan']} />
    )

    expect(screen.getByText('@everyone')).toBeTruthy()
    expect(container.querySelector('strong')?.textContent).toBe('forte')
    expect(container.querySelector('code')?.textContent).toBe('codigo')
    expect(screen.getByText('#geral')).toBeTruthy()
  })

  it('treats special characters in names literally', () => {
    render(<FormattedMessage content="valeu @Dr. (Who)?!" mentionNames={['Dr. (Who)?']} />)
    expect(screen.getByText('@Dr. (Who)?')).toBeTruthy()
  })
})

describe('custom emoji in messages', () => {
  it('draws <:name:id> as the image, even with underscores in the name', () => {
    const id = '3f2da94c-6087-4c21-8ef3-a7fa0d31eafa'
    const { container } = render(<FormattedMessage content={`oi <:my_cool_emoji:${id}> tchau`} />)
    const img = container.querySelector('img')
    expect(img?.getAttribute('src')).toBe(`/api/emojis/${id}`)
    expect(img?.getAttribute('alt')).toBe(':my_cool_emoji:')
    expect(container.querySelector('em')).toBeNull()
  })
})

describe('GIF links in messages', () => {
  const gif = 'https://static.klipy.com/ii/84b4c0b0/bb/08/YttxTNGU.gif'

  it('a message that is only a GIF shows the GIF without its link', () => {
    const { container } = render(<FormattedMessage content={gif} />)
    expect(container.querySelector('img')?.getAttribute('src')).toBe(gif)
    expect(container.querySelector('a')).toBeNull()
    expect(screen.queryByText(gif)).toBeNull()
  })

  it('a GIF link inside a text keeps the link and the GIF', () => {
    const { container } = render(<FormattedMessage content={`olha isso ${gif}`} />)
    expect(container.querySelector('img')?.getAttribute('src')).toBe(gif)
    expect(container.querySelector('a')?.getAttribute('href')).toBe(gif)
  })

  it('a plain image link keeps its link, and its picture comes through this server', () => {
    const png = 'https://example.com/foto.png'
    const proxied = '/api/link-previews/image?u=x&s=y'
    const { container } = render(<FormattedMessage content={png} images={{ [png]: proxied }} />)
    expect(container.querySelector('a')?.getAttribute('href')).toBe(png)
    expect(container.querySelector('img')?.getAttribute('src')).toBe(proxied)
  })

  it('an image link the server did not sign is only a link: nothing is fetched from its site', () => {
    const png = 'https://tracker.example/pixel.png'
    const { container } = render(<FormattedMessage content={`olha ${png}`} />)
    expect(container.querySelector('img')).toBeNull()
    expect(container.querySelector('a')?.getAttribute('href')).toBe(png)
  })

  it('a GIF of another site alone, without an address here, still shows its link', () => {
    const other = 'https://tracker.example/a.gif'
    const { container } = render(<FormattedMessage content={other} />)
    expect(container.querySelector('img')).toBeNull()
    expect(container.querySelector('a')?.getAttribute('href')).toBe(other)
  })
})

describe('FormattedMessage blocks and spoilers (9.4)', () => {
  it('headings, quotes and lists', () => {
    const { container } = render(<FormattedMessage content={'# Título\n> citado\n- um\n- dois\n3. três'} />)
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Título')
    expect(screen.getByTestId('quote')).toHaveTextContent('citado')
    expect([...container.querySelectorAll('ul > li')].map((li) => li.textContent)).toEqual(['um', 'dois'])
    expect(container.querySelector('ol')?.getAttribute('start')).toBe('3')
  })

  it('a spoiler is hidden until clicked', async () => {
    const userEvent = (await import('@testing-library/user-event')).default
    render(<FormattedMessage content="o fim: ||ele volta|| ok" />)
    const spoiler = screen.getByTestId('spoiler')
    expect(spoiler).toHaveClass('text-transparent')
    await userEvent.click(spoiler)
    expect(screen.queryByTestId('spoiler')).toBeNull()
    expect(screen.getByText('ele volta')).toBeVisible()
  })

  it('a channel mention at the start of a line is not a heading', () => {
    render(<FormattedMessage content="#geral é o canal" />)
    expect(screen.queryByRole('heading')).toBeNull()
  })
})

describe('FormattedMessage code highlighting (9.4)', () => {
  it('colours keywords, strings and comments in a known language', () => {
    const { container } = render(<FormattedMessage content={'```rust\nlet s = "oi"; // fim\n```'} />)
    expect(container.querySelector('.hl-k')?.textContent).toBe('let')
    expect(container.querySelector('.hl-s')?.textContent).toBe('"oi"')
    expect(container.querySelector('.hl-c')?.textContent).toBe('// fim')
  })

  it('leaves an unknown language plain', () => {
    const { container } = render(<FormattedMessage content={'```\nlet s = 1\n```'} />)
    expect(container.querySelector('[class^="hl-"]')).toBeNull()
    expect(container.querySelector('code')?.textContent).toBe('let s = 1\n')
  })
})

describe('FormattedMessage shrug', () => {
  it('an underscore right after a backslash does not start italics', () => {
    const { container } = render(<FormattedMessage content={'ok ¯\\_(ツ)_/¯'} />)
    expect(container.textContent).toBe('ok ¯\\_(ツ)_/¯')
    expect(container.querySelector('em')).toBeNull()
  })

  it('other underscores still do', () => {
    const { container } = render(<FormattedMessage content="_acena_" />)
    expect(container.querySelector('em')?.textContent).toBe('acena')
  })
})

describe('FormattedMessage mention click', () => {
  it('opens the profile of the member mentioned', async () => {
    const { QueryClient, QueryClientProvider } = await import('@tanstack/react-query')
    const { MemoryRouter, Route, Routes } = await import('react-router-dom')
    const { fireEvent } = await import('@testing-library/react')
    const { useProfileModalStore } = await import('@/stores/profileModalStore')
    const qc = new QueryClient()
    qc.setQueryData(['server', 's1'], { members: [{ userId: 'u-ana', displayName: 'Ana Clara', avatarUrl: null, role: null }] })
    render(
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={['/app/servers/s1/channels/c1']}>
          <Routes>
            <Route
              path="/app/servers/:serverId/channels/:channelId"
              element={<FormattedMessage content="oi @Ana Clara e @everyone" mentionNames={['Ana Clara']} />}
            />
          </Routes>
        </MemoryRouter>
      </QueryClientProvider>
    )
    fireEvent.click(screen.getByText('@everyone'))
    expect(useProfileModalStore.getState().userId).toBeNull()
    fireEvent.click(screen.getByText('@Ana Clara'))
    expect(useProfileModalStore.getState().userId).toBe('u-ana')
  })
})
