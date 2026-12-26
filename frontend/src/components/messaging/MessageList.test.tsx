import { describe, it, expect, vi, beforeAll } from 'vitest'
import { render, screen } from '@testing-library/react'
import { MessageList } from './MessageList'
import type { Message } from '@/stores/messagingStore'

vi.mock('@/hooks/useMemberColor', () => ({ useMemberColor: () => undefined, useMentionNames: () => [], useReactors: () => () => [] }))
vi.mock('@/hooks/useBlocks', () => ({ useIsBlocked: () => false }))
vi.mock('@/hooks/useAuth', () => ({
  useAuth: () => ({ currentUser: { id: 'u-me', displayName: 'Eu' } }),
}))

beforeAll(() => {
  // jsdom has no IntersectionObserver / scrollIntoView.
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      observe() {}
      disconnect() {}
      unobserve() {}
    }
  )
  Element.prototype.scrollIntoView = vi.fn()
})

function makeMessage(overrides: Partial<Message> = {}): Message {
  return {
    id: 'm1',
    content: 'oi',
    channelId: 'c1',
    authorId: 'u-other',
    authorName: 'Novato',
    authorAvatar: null,
    replyToId: null,
    editedAt: null,
    deleted: false,
    reactions: [],
    attachments: [],
    insertedAt: '2024-05-01T10:00:00Z',
    ...overrides,
  }
}

const handlers = {
  onLoadMore: vi.fn(),
  onEdit: vi.fn(),
  onDelete: vi.fn(),
  onReact: vi.fn(),
  onRemoveReact: vi.fn(),
  onReply: vi.fn(),
  onVisible: vi.fn(),
}

describe('MessageList deleted messages', () => {
  it('leaves no placeholder behind for a deleted message', () => {
    render(
      <MessageList
        channelName="geral"
        messages={[
          makeMessage({ id: 'm1', content: 'fica' }),
          makeMessage({ id: 'm2', content: '[deleted]', deleted: true }),
        ]}
        loadingMore={false}
        hasMore={false}
        {...handlers}
      />
    )

    expect(screen.getByText('fica')).toBeTruthy()
    expect(screen.queryByText('[mensagem apagada]')).toBeNull()
    expect(document.getElementById('message-m2')).toBeNull()
  })
})

describe('MessageList "NEW" line (as native)', () => {
  const list = (ids: string[]) => ids.map((id, i) => makeMessage({ id, content: `msg ${id}`, insertedAt: `2024-05-01T10:0${i}:00Z` }))
  const props = { channelName: 'geral', loadingMore: false, hasMore: false, ...handlers }

  it('goes above the first message after the one last read when the channel was opened', () => {
    render(<MessageList {...props} messages={list(['a', 'b', 'c'])} unread={{ visit: 'c1', anchor: 'a' }} />)
    const line = screen.getByTestId('unread-divider')
    expect(line.textContent).toBe('NOVAS')
    expect(line.nextElementSibling?.textContent).toContain('msg b')
  })

  it('stays where it was when new messages arrive during the visit', () => {
    const view = render(<MessageList {...props} messages={list(['a', 'b'])} unread={{ visit: 'c1', anchor: 'b' }} />)
    expect(screen.queryByTestId('unread-divider')).toBeNull()
    view.rerender(<MessageList {...props} messages={list(['a', 'b', 'c'])} unread={{ visit: 'c1', anchor: 'b' }} />)
    expect(screen.queryByTestId('unread-divider')).toBeNull()
  })

  it('waits for the join, and shows nothing in lists without it (threads, DMs)', () => {
    const view = render(<MessageList {...props} messages={list(['a', 'b'])} unread={{ visit: 'c1', anchor: undefined }} />)
    expect(screen.queryByTestId('unread-divider')).toBeNull()
    view.rerender(<MessageList {...props} messages={list(['a', 'b'])} unread={{ visit: 'c1', anchor: 'old' }} />)
    expect(screen.getByTestId('unread-divider').nextElementSibling?.textContent).toContain('msg a')
    view.rerender(<MessageList {...props} messages={list(['a', 'b'])} />)
    expect(screen.queryByTestId('unread-divider')).toBeNull()
  })
})
