import { describe, it, expect, vi } from 'vitest'
import { render, screen, fireEvent } from '@testing-library/react'
import { MessageItem } from './MessageItem'
import type { Message } from '@/stores/messagingStore'
import { act } from '@testing-library/react'
import { useComposerStore } from '@/stores/composerStore'

const memberColor = vi.hoisted(() => ({ value: undefined as string | undefined }))
vi.mock('@/hooks/useMemberColor', () => ({
  useMemberColor: () => memberColor.value,
  useMentionNames: () => ['Novato'],
  useReactors: () => (ids: string[]) =>
    ids.map((id) => ({ userId: id, name: ({ a: 'Ana', b: 'Bruno' } as Record<string, string>)[id] ?? null, avatarUrl: null })),
}))
vi.mock('@/hooks/useAuth', () => ({
  useAuth: () => ({ currentUser: { id: 'u-me', displayName: 'Eu' } }),
}))
const blockedIds = vi.hoisted(() => ({ value: new Set<string>() }))
vi.mock('@/hooks/useBlocks', () => ({ useIsBlocked: (id: string) => blockedIds.value.has(id) }))

function makeMessage(overrides: Partial<Message> = {}): Message {
  return {
    id: 'm1',
    content: 'Bem-vindo(a) a Casa Azul, @Novato! Fique à vontade',
    channelId: 'c1',
    authorId: 'u-new',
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
  onEdit: vi.fn(),
  onDelete: vi.fn(),
  onReact: vi.fn(),
  onRemoveReact: vi.fn(),
  onReply: vi.fn(),
}

describe('MessageItem welcome message', () => {
  it('renders the greeting as a system line without author header or actions', () => {
    const { container } = render(<MessageItem message={makeMessage({ kind: 'welcome' })} {...handlers} />)

    expect(screen.getByText(/Bem-vindo\(a\) a Casa Azul/)).toBeTruthy()
    expect(container.querySelector('#message-m1')).not.toBeNull()
    // No author button / avatar popover as in a regular message (the newcomer's @mention
    // opens their profile, like any mention).
    expect(screen.queryAllByRole('button').filter((b) => b.dataset.testid !== 'mention')).toEqual([])
  })

  it('keeps rendering regular messages with the author name', () => {
    render(<MessageItem message={makeMessage({ kind: 'user', content: 'oi pessoal' })} {...handlers} />)

    expect(screen.getByText('oi pessoal')).toBeTruthy()
    expect(screen.getAllByText('Novato').length).toBeGreaterThan(0)
  })

  it('treats a message without kind (old data) as a regular message', () => {
    render(<MessageItem message={makeMessage({ content: 'mensagem antiga' })} {...handlers} />)

    expect(screen.getAllByText('Novato').length).toBeGreaterThan(0)
  })
})

describe('MessageItem author name color', () => {
  it('is white for members whose roles have no color (only @everyone)', () => {
    memberColor.value = undefined
    render(<MessageItem message={makeMessage({ kind: 'user', content: 'oi' })} {...handlers} />)

    const name = screen.getAllByText('Novato').find((el) => el.tagName === 'BUTTON' || el.tagName === 'SPAN')!
    expect(name.className).toContain('text-text-primary')
    expect(name.getAttribute('style')).toBeNull()
  })

  it('uses the color of the highest colored role', () => {
    memberColor.value = '#E67E22'
    render(<MessageItem message={makeMessage({ kind: 'user', content: 'oi' })} {...handlers} />)

    const name = screen.getAllByText('Novato').find((el) => el.tagName === 'BUTTON' || el.tagName === 'SPAN')!
    expect(name.style.color).toBe('rgb(230, 126, 34)')
    memberColor.value = undefined
  })
})

describe('MessageItem text selection', () => {
  it('lets the text of a message be selected (the app shell is select-none)', () => {
    const { container } = render(<MessageItem message={makeMessage({ kind: 'user', content: 'copie isto' })} {...handlers} />)

    expect(container.querySelector('#message-m1')?.className).toContain('select-text')
  })

  it('lets the welcome line be selected too', () => {
    const { container } = render(<MessageItem message={makeMessage({ kind: 'welcome' })} {...handlers} />)

    expect(container.querySelector('#message-m1')?.className).toContain('select-text')
  })
})

describe('MessageItem image preview', () => {
  const image = { id: 'a1', url: '/img/1.png', filename: 'foto.png', size: 1234, contentType: 'image/png' }

  it('opens the image in a centered dialog that sits beside the overlay, not inside it', () => {
    render(<MessageItem message={makeMessage({ kind: 'user', content: 'olha', attachments: [image] })} {...handlers} />)

    fireEvent.click(screen.getByAltText('foto.png'))

    const dialog = screen.getByRole('dialog')
    expect(dialog.className).toContain('fixed')
    expect(dialog.className).toContain('top-1/2')
    expect(dialog.className).toContain('left-1/2')
    expect(dialog.getAttribute('aria-labelledby')).toBeTruthy()
    expect(dialog.parentElement?.querySelector('[data-state="open"].bg-black\\/80')).not.toBeNull()
    expect(dialog.querySelector('[data-state="open"].bg-black\\/80')).toBeNull()
    expect(screen.getByText('Abrir original / Download').getAttribute('href')).toBe('/img/1.png')
  })

  it('a picture that fails to load becomes a card saying so', () => {
    render(<MessageItem message={makeMessage({ kind: 'user', content: 'olha', attachments: [image] })} {...handlers} />)

    fireEvent.error(screen.getByAltText('foto.png'))

    expect(screen.getByTestId('image-failed')).toHaveTextContent('Não foi possível carregar a imagem')
    expect(screen.queryByAltText('foto.png')).toBeNull()
  })
})

describe('MessageItem spoiler image', () => {
  const image = { id: 'a1', url: '/img/1.png', filename: 'SPOILER_foto.png', size: 1234, contentType: 'image/png', width: 800, height: 400 }

  it('stays hidden, without loading, until it is clicked; its name has no mark', () => {
    const { container } = render(<MessageItem message={makeMessage({ kind: 'user', content: 'olha', attachments: [image] })} {...handlers} />)

    expect(container.querySelector('img[src="/img/1.png"]')).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Spoiler: clique para ver' }))

    expect(screen.queryByTestId('spoiler-image')).toBeNull()
    expect(screen.getByAltText('foto.png').getAttribute('src')).toBe('/img/1.png')

    // Its key covers it again.
    fireEvent.click(screen.getByRole('button', { name: 'Esconder de novo' }))
    expect(screen.getByTestId('spoiler-image')).toBeTruthy()
    expect(screen.queryByAltText('foto.png')).toBeNull()
  })

  it('a file that is not a picture is never hidden', () => {
    const pdf = { ...image, filename: 'SPOILER_a.pdf', contentType: 'application/pdf' }
    render(<MessageItem message={makeMessage({ kind: 'user', content: 'olha', attachments: [pdf] })} {...handlers} />)

    expect(screen.queryByTestId('spoiler-image')).toBeNull()
  })
})

describe('MessageItem deleted message', () => {
  it('keeps its author photo and name when it opens a group', () => {
    render(<MessageItem message={makeMessage({ kind: 'user', deleted: true, content: '[deleted]' })} {...handlers} />)

    expect(screen.getByText('[mensagem apagada]')).toBeTruthy()
    expect(screen.getByText('Novato')).toBeTruthy()
    expect(screen.getByText('N')).toBeTruthy()
  })

  it('is only the placeholder line inside a group', () => {
    render(<MessageItem message={makeMessage({ kind: 'user', deleted: true, content: '[deleted]' })} grouped {...handlers} />)

    expect(screen.getByText('[mensagem apagada]')).toBeTruthy()
    expect(screen.queryByText('Novato')).toBeNull()
  })
})

describe('MessageItem report', () => {
  it("offers reporting someone else's message, which opens the report", () => {
    const onReport = vi.fn()
    const msg = makeMessage({ kind: 'user', content: 'mensagem ruim' })
    render(<MessageItem message={msg} {...handlers} onReport={onReport} scope="dm" />)

    fireEvent.click(screen.getByTestId('report-message'))
    expect(onReport).toHaveBeenCalledWith(msg)
  })

  it('not for my own messages, deleted ones, or without a handler', () => {
    const onReport = vi.fn()
    const { rerender } = render(
      <MessageItem message={makeMessage({ kind: 'user', authorId: 'u-me' })} {...handlers} onReport={onReport} scope="dm" />
    )
    expect(screen.queryByTestId('report-message')).toBeNull()

    rerender(<MessageItem message={makeMessage({ kind: 'user', deleted: true })} {...handlers} onReport={onReport} scope="dm" />)
    expect(screen.queryByTestId('report-message')).toBeNull()

    rerender(<MessageItem message={makeMessage({ kind: 'user' })} {...handlers} />)
    expect(screen.queryByTestId('report-message')).toBeNull()
  })
})

describe('MessageItem delete confirmation', () => {
  const mine = { authorId: 'u-me', authorName: 'Eu', kind: 'user' as const, content: 'minha msg' }

  it('asks before deleting and only deletes after confirming', () => {
    const onDelete = vi.fn()
    render(<MessageItem message={makeMessage(mine)} {...handlers} onDelete={onDelete} />)

    fireEvent.click(screen.getByTitle('Excluir'))
    expect(onDelete).not.toHaveBeenCalled()
    expect(screen.getByText(/Tem certeza de que deseja excluir esta mensagem/)).toBeTruthy()

    fireEvent.click(screen.getByRole('button', { name: 'Excluir' }))
    expect(onDelete).toHaveBeenCalledWith('m1')
  })

  it('warns that a pinned message also leaves the pinned list', () => {
    render(<MessageItem message={makeMessage({ ...mine, pinned: true })} {...handlers} />)

    fireEvent.click(screen.getByTitle('Excluir'))
    expect(screen.getByText(/Esta mensagem está fixada/)).toBeTruthy()
  })
})

describe('MessageItem editing from the message box', () => {
  it("Up-arrow's request opens the editor on my message", () => {
    render(<MessageItem message={makeMessage({ id: 'mine', authorId: 'u-me', content: 'texto antigo', kind: 'user' })} {...handlers} />)
    expect(screen.queryByDisplayValue('texto antigo')).toBeNull()

    act(() => useComposerStore.getState().requestEdit('c1', 'mine'))
    expect(screen.getByDisplayValue('texto antigo')).toBeTruthy()
    expect(useComposerStore.getState().editRequest).toBeNull()
  })
})

describe('MessageItem who reacted (9.4)', () => {
  const reacted = makeMessage({
    id: 'r1',
    kind: 'user',
    content: 'oi',
    reactions: [
      { emoji: '👍', count: 2, userIds: ['a', 'b'] },
      { emoji: '🎉', count: 1, userIds: ['x'] },
    ],
  })

  it('each pill names who reacted', () => {
    render(<MessageItem message={reacted} {...handlers} />)
    expect(screen.getByTitle('Ana e Bruno reagiram com 👍')).toBeTruthy()
    expect(screen.getByTitle('alguém reagiu com 🎉')).toBeTruthy()
  })
})

describe('MessageItem from someone I blocked', () => {
  it('is collapsed until I ask to see it', () => {
    blockedIds.value = new Set(['u-new'])
    const noop = vi.fn()
    render(
      <MessageItem
        message={makeMessage({ kind: 'user', content: 'texto escondido' })}
        onEdit={noop}
        onDelete={noop}
        onReact={noop}
        onRemoveReact={noop}
        onReply={noop}
      />
    )
    expect(screen.getByTestId('blocked-message')).toHaveTextContent('Mensagem bloqueada')
    expect(screen.queryByText('texto escondido')).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Mostrar' }))
    expect(screen.getByText('texto escondido')).toBeTruthy()
    blockedIds.value = new Set()
  })
})

describe('MessageItem right-click Reply', () => {
  it('leaves the cursor in the message box, not back on the message', async () => {
    const msg = makeMessage({ kind: 'user', content: 'responde aqui' })
    render(
      <div>
        <MessageItem message={msg} {...handlers} />
        <textarea data-composer aria-label="composer" />
      </div>
    )
    fireEvent.contextMenu(screen.getByText('responde aqui'))
    fireEvent.click(await screen.findByRole('menuitem', { name: /Responder/ }))

    expect(handlers.onReply).toHaveBeenCalledWith(msg)
    // The menu hands focus back a tick after it closes.
    await act(() => new Promise((r) => setTimeout(r, 10)))
    expect(document.activeElement).toBe(screen.getByLabelText('composer'))
  })
})
