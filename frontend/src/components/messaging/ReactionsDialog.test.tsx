import { describe, it, expect, vi } from 'vitest'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import type { Message } from '@/stores/messagingStore'

vi.mock('@/hooks/useMemberColor', () => ({
  useReactors: () => (ids: string[]) =>
    ids.map((id) => ({ userId: id, name: ({ a: 'Ana', b: 'Bruno', c: 'Carla' } as Record<string, string>)[id] ?? null, avatarUrl: null })),
}))

import { ReactionsDialog } from './ReactionsDialog'

const message = {
  id: 'm1',
  content: 'oi',
  channelId: 'c1',
  authorId: 'a',
  authorName: 'Ana',
  authorAvatar: null,
  replyToId: null,
  editedAt: null,
  deleted: false,
  insertedAt: '2026-11-11T10:00:00Z',
  reactions: [
    { emoji: '👍', count: 2, userIds: ['a', 'b'] },
    { emoji: '🎉', count: 2, userIds: ['c', 'gone'] },
  ],
} as Message

describe('ReactionsDialog', () => {
  it('one tab per emoji with its people', async () => {
    render(<ReactionsDialog message={message} onClose={() => {}} />)
    expect(screen.getAllByRole('tab')).toHaveLength(2)
    expect(screen.getByText('Ana')).toBeTruthy()
    expect(screen.getByText('Bruno')).toBeTruthy()

    await userEvent.click(screen.getAllByRole('tab')[1])
    expect(screen.getByText('Carla')).toBeTruthy()
    expect(screen.getByText('alguém')).toBeTruthy()
    expect(screen.queryByText('Ana')).toBeNull()
  })
})
