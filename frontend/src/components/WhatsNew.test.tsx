import { beforeEach, describe, expect, it } from 'vitest'
import { act, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { WhatsNew } from './WhatsNew'
import { latestId, MAX_SHOWN, RELEASES, unseen, useWhatsNewStore, type Release } from '@/lib/whatsNew'
import catalog from '@/i18n/catalog/whatsNew.json'

const LATEST = String(latestId(RELEASES))
/** The newest release with something for the web. */
const [LATEST_WEB] = unseen(RELEASES, 0, 'web')
const seen = (user: string) => localStorage.getItem(`dissonance-news-seen:${user}`)
/** Someone who already used the app in this browser. */
const known = (user: string) => localStorage.setItem(`dissonance-tour-seen:${user}`, '1')
const maybeOpen = (user: string) => act(() => void useWhatsNewStore.getState().maybeOpen(user))

beforeEach(() => {
  localStorage.clear()
  useWhatsNewStore.setState({ shown: [], userId: null })
})

describe('whatsNew.json', () => {
  it('has unique growing ids, newest first, real days, and texts for every item', () => {
    const ids = RELEASES.map((r) => r.id)
    expect(ids).toEqual([...new Set(ids)].sort((a, b) => b - a))
    for (const r of RELEASES) {
      expect(new Date(`${r.date}T12:00:00Z`).toISOString().slice(0, 10)).toBe(r.date)
      expect(r.items.length).toBeGreaterThan(0)
      for (const i of r.items) {
        expect(['new', 'fix']).toContain(i.kind)
        expect(i.on.length).toBeGreaterThan(0)
        for (const part of ['title', 'body']) expect(Object.keys(catalog), `whatsNew.${r.id}.${i.key}.${part}`).toContain(`whatsNew.${r.id}.${i.key}.${part}`)
      }
    }
  })
})

describe('unseen', () => {
  const item = (on: ('web' | 'desktop')[]) => ({ key: 'x', kind: 'new' as const, on })
  const releases: Release[] = [5, 4, 3, 2, 1].map((id) => ({ id, date: '2026-11-24', items: [item(id === 4 ? ['desktop'] : ['web', 'desktop'])] }))

  it('gives what came after the last one seen, for that platform, at most a few', () => {
    expect(unseen(releases, 2, 'web').map((r) => r.id)).toEqual([5, 3])
    expect(unseen(releases, 2, 'desktop').map((r) => r.id)).toEqual([5, 4, 3])
    expect(unseen(releases, 0, 'desktop')).toHaveLength(MAX_SHOWN)
    expect(unseen(releases, 5, 'web')).toEqual([])
  })
})

describe('WhatsNew', () => {
  it('shows once to someone who already used the app, until a newer release', async () => {
    known('ana')
    render(<WhatsNew />)
    maybeOpen('ana')
    expect(screen.getByTestId('whats-new')).toBeInTheDocument()
    expect(seen('ana')).toBeNull()

    await userEvent.click(screen.getByRole('button', { name: 'Entendi' }))
    expect(screen.queryByTestId('whats-new')).toBeNull()
    expect(seen('ana')).toBe(LATEST)
    maybeOpen('ana')
    expect(screen.queryByTestId('whats-new')).toBeNull()

    localStorage.setItem('dissonance-news-seen:ana', String(LATEST_WEB.id - 1))
    maybeOpen('ana')
    expect(screen.getByTestId('whats-new')).toBeInTheDocument()
  })

  it('only tells what the web has', () => {
    known('ana')
    render(<WhatsNew />)
    maybeOpen('ana')
    for (const r of RELEASES.filter((r) => r.id >= LATEST_WEB.id)) {
      for (const i of r.items) {
        const title = (catalog as Record<string, Record<string, string>>)[`whatsNew.${r.id}.${i.key}.title`]['pt-BR']
        expect(screen.queryByText(title) !== null, title).toBe(i.on.includes('web'))
      }
    }
  })

  it('is not for a new account: the tour shows the app as it is', () => {
    render(<WhatsNew />)
    maybeOpen('nova')
    expect(screen.queryByTestId('whats-new')).toBeNull()
    expect(seen('nova')).toBe(LATEST)
  })

  it('opens again from the menu, changing nothing', async () => {
    render(<WhatsNew />)
    act(() => useWhatsNewStore.getState().open())
    await userEvent.keyboard('{Escape}')
    expect(screen.queryByTestId('whats-new')).toBeNull()
    expect(localStorage.length).toBe(0)
  })
})
