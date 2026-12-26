import { describe, it, expect, vi } from 'vitest'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { LinkEmbeds } from './LinkEmbeds'

describe('LinkEmbeds', () => {
  const card = {
    url: 'https://elixir-lang.org/',
    title: 'The Elixir programming language',
    description: 'Elixir is a dynamic, functional language',
    siteName: 'Elixir',
    image: '/api/link-previews/image?u=x&s=y',
  }

  it('site, linked title, description and our image route', () => {
    const { container } = render(<LinkEmbeds embeds={[card]} />)
    expect(screen.getByText('Elixir')).toBeTruthy()
    expect(screen.getByRole('link', { name: card.title }).getAttribute('href')).toBe(card.url)
    expect(screen.getByText(card.description)).toBeTruthy()
    expect(container.querySelector('img')?.getAttribute('src')).toBe(card.image)
    expect(screen.queryByRole('button')).toBeNull()
  })

  it('YouTube gets a play mark; the author can remove the cards', async () => {
    const onRemove = vi.fn()
    const { container } = render(
      <LinkEmbeds embeds={[{ ...card, url: 'https://www.youtube.com/watch?v=abc' }]} onRemove={onRemove} />
    )
    expect(container.querySelector('.lucide-play')).not.toBeNull()
    await userEvent.click(screen.getByRole('button', { name: 'Remover prévia' }))
    expect(onRemove).toHaveBeenCalled()
  })

  it('nothing when there are no cards', () => {
    const { container } = render(<LinkEmbeds embeds={[]} />)
    expect(container.firstChild).toBeNull()
  })
})
