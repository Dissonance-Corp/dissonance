import { describe, it, expect, vi } from 'vitest'
import { render, screen, fireEvent } from '@testing-library/react'
import { ThreadChip } from './ThreadParts'
import { MessageItem } from './MessageItem'
import { defaultThreadName } from '@/lib/threads'
import type { Message, ThreadSummary } from '@/stores/messagingStore'

vi.mock('@/hooks/useMemberColor', () => ({ useMemberColor: () => undefined, useMentionNames: () => [], useReactors: () => () => [] }))
vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: { id: 'u-me', displayName: 'Eu' } }) }))
vi.mock('@/hooks/useBlocks', () => ({ useIsBlocked: () => false }))

const thread: ThreadSummary = {
  id: 't1',
  name: 'Release',
  parentChannelId: 'c1',
  parentMessageId: 'm1',
  starterId: 'u-me',
  messageCount: 2,
  lastMessageAt: new Date(Date.now() - 5 * 60_000).toISOString(),
  archived: false,
}

const message = (extra: Partial<Message> = {}): Message =>
  ({
    id: 'm1',
    content: 'Vamos falar da release',
    channelId: 'c1',
    authorId: 'u-ana',
    authorName: 'Ana',
    authorAvatar: null,
    replyToId: null,
    editedAt: null,
    deleted: false,
    pinned: false,
    kind: 'user',
    reactions: [],
    attachments: [],
    insertedAt: new Date().toISOString(),
    ...extra,
  }) as Message

const noop = vi.fn()
const handlers = { onEdit: noop, onDelete: noop, onReact: noop, onRemoveReact: noop, onReply: noop }

describe('threads in the chat', () => {
  it('names a new thread from the first line, cut at 40, or the fallback', () => {
    expect(defaultThreadName('linha um\nlinha dois', 'Tópico')).toBe('linha um')
    expect(defaultThreadName('x'.repeat(60), 'Tópico')).toHaveLength(40)
    expect(defaultThreadName('   ', 'Tópico')).toBe('Tópico')
    expect(defaultThreadName(null, 'Tópico')).toBe('Tópico')
  })

  it('the summary says the name, count and last activity, and opens on click', () => {
    const onOpen = vi.fn()
    render(<ThreadChip thread={{ ...thread, archived: true }} onOpen={onOpen} />)
    const chip = screen.getByTestId('thread-chip')
    expect(chip).toHaveTextContent('Release')
    expect(chip).toHaveTextContent('2 mensagens')
    expect(chip).toHaveTextContent('última: 5min')
    expect(chip).toHaveTextContent('arquivado')
    fireEvent.click(chip)
    expect(onOpen).toHaveBeenCalled()
  })

  it('a message offers Create thread, or Open thread with its summary; none inside a thread', () => {
    const onThread = vi.fn()
    const { rerender } = render(<MessageItem message={message()} {...handlers} onThread={onThread} />)
    expect(screen.getByTestId('message-thread')).toHaveAttribute('title', 'Criar tópico')
    fireEvent.click(screen.getByTestId('message-thread'))
    expect(onThread).toHaveBeenCalledWith(expect.objectContaining({ id: 'm1' }))

    rerender(<MessageItem message={message({ thread })} {...handlers} onThread={onThread} />)
    expect(screen.getByTestId('message-thread')).toHaveAttribute('title', 'Abrir tópico')
    expect(screen.getByTestId('thread-chip')).toHaveTextContent('Release')

    // In a thread's own list there is no onThread: no button, no summary.
    rerender(<MessageItem message={message({ thread })} {...handlers} />)
    expect(screen.queryByTestId('message-thread')).toBeNull()
    expect(screen.queryByTestId('thread-chip')).toBeNull()
  })
})
