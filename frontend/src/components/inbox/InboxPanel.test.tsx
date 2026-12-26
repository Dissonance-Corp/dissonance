import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { MemoryRouter, Route, Routes, useLocation } from 'react-router-dom'
import i18n from '@/i18n'
import { InboxPanel } from './InboxPanel'
import { useInboxStore } from '@/stores/inboxStore'
import type { InboxItem } from '@/lib/inbox'

// The real one looks for the message on the page and tries again on a timer for three
// seconds: those timers outlived this file and failed the run once the page was gone
// ("document is not defined"). Its own tests cover it; here, only that it is asked.
const jumpToMessage = vi.hoisted(() => vi.fn())
vi.mock('@/lib/jumpToMessage', () => ({ jumpToMessage }))

const mention: InboxItem = {
  id: 'i1',
  kind: 'mention',
  read: false,
  createdAt: new Date().toISOString(),
  data: { serverId: 's1', channelId: 'c1', channelName: 'geral', messageId: 'm1', authorName: 'Ana', preview: 'olha isso @Bia' },
}

function Where() {
  const location = useLocation()
  return <p data-testid="where">{location.pathname + location.search}</p>
}

function renderPanel(items: InboxItem[], onClose = vi.fn()) {
  const calls: { url: string; body?: string }[] = []
  vi.stubGlobal(
    'fetch',
    vi.fn(async (url: string, init?: RequestInit) => {
      calls.push({ url, body: init?.body as string | undefined })
      return { ok: true, status: 200, json: async () => ({ items, unread: items.filter((i) => !i.read).length }) }
    })
  )
  render(
    <MemoryRouter initialEntries={['/app']}>
      <InboxPanel onClose={onClose} />
      <Routes>
        <Route path="*" element={<Where />} />
      </Routes>
    </MemoryRouter>
  )
  return { calls, onClose }
}

beforeEach(() => {
  jumpToMessage.mockReset()
  useInboxStore.setState({ tab: 'all', items: [], unread: 0, loaded: false, loading: false, failed: false, hasMore: false })
})
afterEach(() => vi.unstubAllGlobals())

describe('InboxPanel', () => {
  it('lists what came, and a click goes there and marks it read', async () => {
    const { calls, onClose } = renderPanel([mention])

    const row = await screen.findByTestId('inbox-row')
    expect(row).toHaveTextContent('Ana')
    expect(row).toHaveTextContent('#geral')
    expect(row).toHaveTextContent('olha isso @Bia')
    expect(row.getAttribute('data-read')).toBe('false')

    fireEvent.click(row.querySelector('button')!)
    expect(onClose).toHaveBeenCalled()
    expect(screen.getByTestId('where')).toHaveTextContent('/app/servers/s1/channels/c1')
    // And to the message itself, once the channel is on the page.
    expect(jumpToMessage).toHaveBeenCalledWith('m1')
    await waitFor(() => expect(calls.some((c) => c.url === '/api/inbox/read' && c.body === JSON.stringify({ ids: ['i1'] }))).toBe(true))
    expect(useInboxStore.getState().unread).toBe(0)
  })

  it('says when there is nothing, and "mark all read" is off then', async () => {
    renderPanel([])
    expect(await screen.findByTestId('inbox-empty')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: i18n.t('inbox.markAllRead') })).toBeDisabled()
  })
})
