import { describe, it, expect } from 'vitest'
import { lastEditableMessage } from './editLast'
import type { Message } from '@/stores/messagingStore'

const msg = (id: string, extra: Partial<Message> = {}): Message => ({
  id,
  content: id,
  channelId: 'c1',
  authorId: 'me',
  authorName: 'Eu',
  authorAvatar: null,
  replyToId: null,
  editedAt: null,
  deleted: false,
  reactions: [],
  insertedAt: '2026-11-11T10:00:00Z',
  ...extra,
})

describe('lastEditableMessage', () => {
  it('my last message that reached the server', () => {
    const list = [
      msg('a'),
      msg('b', { authorId: 'other' }),
      msg('c'),
      msg('d', { deleted: true }),
      msg('temp-1', { pending: true }),
      msg('e', { failed: true }),
      msg('f', { kind: 'welcome' }),
    ]
    expect(lastEditableMessage(list, 'ME')?.id).toBe('c')
  })

  it('none when I wrote nothing here', () => {
    expect(lastEditableMessage([msg('a', { authorId: 'x' })], 'me')).toBeNull()
    expect(lastEditableMessage([msg('a')], null)).toBeNull()
  })
})
