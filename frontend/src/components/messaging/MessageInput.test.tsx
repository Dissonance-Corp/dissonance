/**
 * Tests for MessageInput component.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { act, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MessageInput } from './MessageInput'
import { useToastStore } from '@/stores/toastStore'
import { useComposerStore } from '@/stores/composerStore'

describe('MessageInput', () => {
  const defaultProps = {
    channelName: 'general',
    disabled: false,
    replyTo: null,
    onCancelReply: vi.fn(),
    onSend: vi.fn(),
    onTyping: vi.fn(),
    onStopTyping: vi.fn(),
  }

  it('renders with the channel name in the placeholder', () => {
    render(<MessageInput {...defaultProps} />)
    const textarea = screen.getByRole('textbox', { name: /campo de mensagem/i })
    expect(textarea).toBeInTheDocument()
    expect(textarea).toHaveAttribute('placeholder', expect.stringContaining('general'))
  })

  it('Enter with nothing focused puts the cursor in the chat box, without sending', async () => {
    const onSend = vi.fn()
    render(<MessageInput {...defaultProps} onSend={onSend} enterFocuses />)
    const textarea = screen.getByRole('textbox', { name: /campo de mensagem/i })
    expect(textarea).not.toHaveFocus()
    await userEvent.keyboard('{Enter}')
    expect(textarea).toHaveFocus()
    expect(onSend).not.toHaveBeenCalled()
  })

  it('a box that is not the chat one leaves Enter alone', async () => {
    render(<MessageInput {...defaultProps} />)
    await userEvent.keyboard('{Enter}')
    expect(screen.getByRole('textbox', { name: /campo de mensagem/i })).not.toHaveFocus()
  })

  it('a message the server refused for going too fast comes back to the box', async () => {
    useComposerStore.setState({ returned: {} })
    render(<MessageInput {...defaultProps} draftKey="ch-1" />)
    const textarea = screen.getByRole('textbox', { name: /campo de mensagem/i })

    act(() => useComposerStore.getState().giveBack('ch-2', 'outro canal'))
    expect(textarea).toHaveValue('')

    act(() => useComposerStore.getState().giveBack('ch-1', 'devagar'))
    expect(textarea).toHaveValue('devagar')
    expect(useComposerStore.getState().returned['ch-1']).toBeUndefined()
  })

  it('shows when the channel is in slow mode', () => {
    const { rerender } = render(<MessageInput {...defaultProps} />)
    expect(screen.queryByTestId('composer-slowmode')).not.toBeInTheDocument()
    rerender(<MessageInput {...defaultProps} slowmodeSeconds={120} />)
    expect(screen.getByTestId('composer-slowmode')).toHaveTextContent('2 min')
  })

  describe('drafts per chat', () => {
    beforeEach(() => {
      useComposerStore.setState({ owner: 'me', drafts: {}, files: {}, replies: {}, returned: {}, editRequest: null })
    })

    it('each chat keeps its own text', async () => {
      const { rerender } = render(<MessageInput {...defaultProps} draftKey="c1" />)
      await userEvent.type(screen.getByRole('textbox', { name: /campo de mensagem/i }), 'meio escrito')

      rerender(<MessageInput {...defaultProps} draftKey="c2" />)
      expect(screen.getByRole('textbox', { name: /campo de mensagem/i })).toHaveValue('')
      await userEvent.type(screen.getByRole('textbox', { name: /campo de mensagem/i }), 'outro')

      rerender(<MessageInput {...defaultProps} draftKey="c1" />)
      expect(screen.getByRole('textbox', { name: /campo de mensagem/i })).toHaveValue('meio escrito')
      expect(useComposerStore.getState().drafts).toEqual({ c1: 'meio escrito', c2: 'outro' })
    })

    it('after a restart, loads the draft once the account is known', () => {
      useComposerStore.setState({ owner: null, drafts: {} })
      window.localStorage?.setItem('dissonance.drafts.v1.me', JSON.stringify({ c1: 'sobreviveu' }))
      render(<MessageInput {...defaultProps} draftKey="c1" />)
      expect(screen.getByRole('textbox', { name: /campo de mensagem/i })).toHaveValue('')

      act(() => useComposerStore.getState().setOwner('me'))
      expect(screen.getByRole('textbox', { name: /campo de mensagem/i })).toHaveValue('sobreviveu')
      window.localStorage?.clear()
    })

    it('starts with the saved draft and forgets it once sent', async () => {
      useComposerStore.setState({ drafts: { c1: 'de antes' } })
      const onSend = vi.fn()
      render(<MessageInput {...defaultProps} onSend={onSend} draftKey="c1" />)
      const box = screen.getByRole('textbox', { name: /campo de mensagem/i })
      expect(box).toHaveValue('de antes')

      await userEvent.type(box, '{Enter}')
      expect(onSend).toHaveBeenCalledWith('de antes', undefined)
      expect(useComposerStore.getState().drafts.c1).toBeUndefined()
    })
  })

  describe('Up-arrow', () => {
    it('in an empty box asks to edit the last message', async () => {
      const onEditLast = vi.fn(() => true)
      render(<MessageInput {...defaultProps} onEditLast={onEditLast} />)
      await userEvent.type(screen.getByRole('textbox', { name: /campo de mensagem/i }), '{ArrowUp}')
      expect(onEditLast).toHaveBeenCalledTimes(1)
    })

    it('with text in the box it just moves the cursor', async () => {
      const onEditLast = vi.fn(() => true)
      render(<MessageInput {...defaultProps} onEditLast={onEditLast} />)
      await userEvent.type(screen.getByRole('textbox', { name: /campo de mensagem/i }), 'oi{ArrowUp}')
      expect(onEditLast).not.toHaveBeenCalled()
    })
  })

  it('on a computer there is no send button: Enter sends', async () => {
    render(<MessageInput {...defaultProps} />)
    const textarea = screen.getByRole('textbox', { name: /campo de mensagem/i })
    expect(textarea).toHaveAttribute('enterkeyhint', 'send')
    await userEvent.type(textarea, 'oi')
    expect(screen.queryByRole('button', { name: /enviar mensagem/i })).not.toBeInTheDocument()
  })

  describe('on a phone', () => {
    beforeEach(() => {
      vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue(
        'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 Chrome/120 Mobile Safari/537.36',
      )
    })
    afterEach(() => vi.restoreAllMocks())

    it('hides the send button while there is nothing to send, then shows it', async () => {
      render(<MessageInput {...defaultProps} />)
      expect(screen.queryByRole('button', { name: /enviar mensagem/i })).not.toBeInTheDocument()
      await userEvent.type(screen.getByRole('textbox', { name: /campo de mensagem/i }), 'oi')
      expect(screen.getByRole('button', { name: /enviar mensagem/i })).toBeInTheDocument()
    })

    it('does not show the send button for whitespace only', async () => {
      render(<MessageInput {...defaultProps} />)
      await userEvent.type(screen.getByRole('textbox', { name: /campo de mensagem/i }), '   ')
      expect(screen.queryByRole('button', { name: /enviar mensagem/i })).not.toBeInTheDocument()
    })

    it('Enter breaks the line instead of sending', async () => {
      const onSend = vi.fn()
      render(<MessageInput {...defaultProps} onSend={onSend} />)
      const textarea = screen.getByRole('textbox', { name: /campo de mensagem/i })
      expect(textarea).toHaveAttribute('enterkeyhint', 'enter')
      await userEvent.type(textarea, 'a{Enter}b')
      expect(onSend).not.toHaveBeenCalled()
      expect(textarea).toHaveValue('a\nb')
    })

    it('the button sends the message and clears the field', async () => {
      const onSend = vi.fn()
      render(<MessageInput {...defaultProps} onSend={onSend} />)
      const textarea = screen.getByRole('textbox', { name: /campo de mensagem/i })
      await userEvent.type(textarea, 'a{Enter}b')
      await userEvent.click(screen.getByRole('button', { name: /enviar mensagem/i }))
      expect(onSend).toHaveBeenCalledWith('a\nb', undefined)
      expect(textarea).toHaveValue('')
      expect(screen.queryByRole('button', { name: /enviar mensagem/i })).not.toBeInTheDocument()
    })
  })

  it('keeps the keys at the top of the box while the text grows', () => {
    render(<MessageInput {...defaultProps} />)
    const box = screen.getByRole('textbox', { name: /campo de mensagem/i }).parentElement!
    expect(box.className).toContain('items-start')
    expect(box.className).not.toContain('items-center')
  })

  it('does not send on Enter when the input is empty', async () => {
    const onSend = vi.fn()
    render(<MessageInput {...defaultProps} onSend={onSend} />)
    await userEvent.type(screen.getByRole('textbox', { name: /campo de mensagem/i }), '   {Enter}')
    expect(onSend).not.toHaveBeenCalled()
  })

  it('calls onSend when Enter is pressed with content', async () => {
    const onSend = vi.fn()
    render(<MessageInput {...defaultProps} onSend={onSend} />)
    const textarea = screen.getByRole('textbox', { name: /campo de mensagem/i })

    await userEvent.type(textarea, 'Hello{Enter}')

    expect(onSend).toHaveBeenCalledWith('Hello', undefined)
  })

  it('does NOT send on Shift+Enter', async () => {
    const onSend = vi.fn()
    render(<MessageInput {...defaultProps} onSend={onSend} />)
    const textarea = screen.getByRole('textbox', { name: /campo de mensagem/i })

    await userEvent.type(textarea, 'line1{Shift>}{Enter}{/Shift}line2')

    expect(onSend).not.toHaveBeenCalled()
  })

  it('shows reply preview when replyTo is set', () => {
    const replyTo = {
      id: 'msg-1',
      content: 'Original message',
      channelId: 'ch-1',
      authorId: 'user-1',
      authorName: 'Bob',
      authorAvatar: null,
      replyToId: null,
      editedAt: null,
      deleted: false,
      reactions: [],
      insertedAt: new Date().toISOString(),
    }

    render(<MessageInput {...defaultProps} replyTo={replyTo} />)

    expect(screen.getByText(/Respondendo a/i)).toBeInTheDocument()
    expect(screen.getByText(/Bob/)).toBeInTheDocument()
  })

  it('choosing a message to reply to puts the cursor in the box', () => {
    const reply = (id: string) => ({
      id,
      content: 'Original message',
      channelId: 'ch-1',
      authorId: 'user-1',
      authorName: 'Bob',
      authorAvatar: null,
      replyToId: null,
      editedAt: null,
      deleted: false,
      reactions: [],
      insertedAt: new Date().toISOString(),
    })
    const { rerender } = render(<MessageInput {...defaultProps} />)
    const textarea = screen.getByRole('textbox', { name: /campo de mensagem/i })
    textarea.blur()
    expect(textarea).not.toHaveFocus()

    rerender(<MessageInput {...defaultProps} replyTo={reply('msg-1')} />)
    expect(textarea).toHaveFocus()

    // Another message to reply to: back in the box even if the focus went elsewhere.
    textarea.blur()
    rerender(<MessageInput {...defaultProps} replyTo={reply('msg-2')} />)
    expect(textarea).toHaveFocus()
  })

  it('calls onCancelReply when X is clicked', async () => {
    const onCancelReply = vi.fn()
    const replyTo = {
      id: 'msg-1',
      content: 'msg',
      channelId: 'ch-1',
      authorId: 'u',
      authorName: 'Bob',
      authorAvatar: null,
      replyToId: null,
      editedAt: null,
      deleted: false,
      reactions: [],
      insertedAt: new Date().toISOString(),
    }

    render(<MessageInput {...defaultProps} replyTo={replyTo} onCancelReply={onCancelReply} />)
    const cancelBtn = screen.getByRole('button', { name: /cancelar resposta/i })
    await userEvent.click(cancelBtn)

    expect(onCancelReply).toHaveBeenCalled()
  })

  it('shows disabled placeholder when disabled=true', () => {
    render(<MessageInput {...defaultProps} disabled={true} />)
    const textarea = screen.getByRole('textbox', { name: /campo de mensagem/i })
    expect(textarea).toBeDisabled()
    expect(textarea.getAttribute('placeholder')).toMatch(/permiss[ãa]o|permission/i)
  })

  describe('file size limits', () => {
    function sized(name: string, type: string, size: number) {
      const f = new File(['x'], name, { type })
      Object.defineProperty(f, 'size', { value: size })
      return f
    }
    const MB = 1024 * 1024

    beforeEach(() => {
      useToastStore.setState({ toasts: [] })
      URL.createObjectURL = vi.fn(() => 'blob:preview')
      URL.revokeObjectURL = vi.fn()
    })

    function fileInput(container: HTMLElement) {
      return container.querySelector('input[type="file"]') as HTMLInputElement
    }

    it('attaches a file within the limit', async () => {
      const { container } = render(<MessageInput {...defaultProps} />)
      await userEvent.upload(fileInput(container), sized('doc.pdf', 'application/pdf', 5 * MB))

      expect(screen.getByText('doc.pdf')).toBeInTheDocument()
      expect(useToastStore.getState().toasts).toHaveLength(0)
    })

    it('does not attach a picture over 10 MB, and tells the user the limit', async () => {
      const { container } = render(<MessageInput {...defaultProps} />)
      await userEvent.upload(fileInput(container), sized('foto.png', 'image/png', 11 * MB))

      expect(screen.queryByText('foto.png')).not.toBeInTheDocument()
      const [toastItem] = useToastStore.getState().toasts
      expect(toastItem.type).toBe('error')
      expect(toastItem.description).toContain('foto.png')
      expect(toastItem.description).toContain('10 MB')
    })

    it('does not attach a file over 25 MB, and tells the user the limit', async () => {
      const { container } = render(<MessageInput {...defaultProps} />)
      await userEvent.upload(fileInput(container), sized('video.zip', 'application/zip', 26 * MB))

      expect(screen.queryByText('video.zip')).not.toBeInTheDocument()
      expect(useToastStore.getState().toasts[0].description).toContain('25 MB')
    })

    it('a refused file is never sent', async () => {
      const onSend = vi.fn()
      const { container } = render(<MessageInput {...defaultProps} onSend={onSend} />)
      await userEvent.upload(fileInput(container), sized('video.zip', 'application/zip', 26 * MB))
      await userEvent.type(screen.getByRole('textbox', { name: /campo de mensagem/i }), '{Enter}')

      expect(onSend).not.toHaveBeenCalled()
    })

    it('keeps the files that fit when others are refused', async () => {
      const { container } = render(<MessageInput {...defaultProps} />)
      await userEvent.upload(fileInput(container), [
        sized('ok.pdf', 'application/pdf', MB),
        sized('big.png', 'image/png', 12 * MB),
      ])

      expect(screen.getByText('ok.pdf')).toBeInTheDocument()
      expect(screen.queryByText('big.png')).not.toBeInTheDocument()
      expect(useToastStore.getState().toasts).toHaveLength(1)
    })
  })

  describe('spoiler pictures', () => {
    const picture = () => new File(['x'], 'foto.png', { type: 'image/png' })
    const pick = (container: HTMLElement) => container.querySelector('input[type="file"]') as HTMLInputElement
    const send = () => userEvent.type(screen.getByRole('textbox', { name: /campo de mensagem/i }), '{Enter}')

    it('a marked picture is sent under the spoiler name', async () => {
      const onSend = vi.fn()
      const { container } = render(<MessageInput {...defaultProps} onSend={onSend} />)
      await userEvent.upload(pick(container), picture())
      await userEvent.click(screen.getByRole('button', { name: 'Marcar como spoiler' }))

      expect(screen.getByRole('button', { name: 'Tirar a marca de spoiler' })).toHaveAttribute('aria-pressed', 'true')
      expect(screen.getByText('foto.png')).toBeInTheDocument()
      await send()
      expect(onSend.mock.calls[0][3][0].name).toBe('SPOILER_foto.png')
    })

    it('unmarked again, or never marked, it keeps its name', async () => {
      const onSend = vi.fn()
      const { container } = render(<MessageInput {...defaultProps} onSend={onSend} />)
      await userEvent.upload(pick(container), picture())
      await userEvent.click(screen.getByRole('button', { name: 'Marcar como spoiler' }))
      await userEvent.click(screen.getByRole('button', { name: 'Tirar a marca de spoiler' }))
      await send()
      expect(onSend.mock.calls[0][3][0].name).toBe('foto.png')
    })

    it('only pictures can be marked', async () => {
      const { container } = render(<MessageInput {...defaultProps} />)
      await userEvent.upload(pick(container), new File(['x'], 'a.pdf', { type: 'application/pdf' }))
      expect(screen.queryByRole('button', { name: 'Marcar como spoiler' })).toBeNull()
    })
  })

  describe('slash commands', () => {
    const box = () => screen.getByRole('textbox', { name: /campo de mensagem/i })

    it('a slash at the start lists the commands, filtered as you type', async () => {
      render(<MessageInput {...defaultProps} />)
      await userEvent.type(box(), '/')
      expect(screen.getAllByTestId('command-item')).toHaveLength(7)
      await userEvent.type(box(), 'sp')
      expect(screen.getAllByTestId('command-item').map((e) => e.textContent)).toEqual(['/spoiler <texto>'])
    })

    it('Enter on the list fills the command and waits for its text', async () => {
      const onSend = vi.fn()
      render(<MessageInput {...defaultProps} onSend={onSend} />)
      await userEvent.type(box(), '/sp{Enter}')
      expect(box()).toHaveValue('/spoiler ')
      expect(onSend).not.toHaveBeenCalled()
      await userEvent.type(box(), 'ele morre{Enter}')
      expect(onSend).toHaveBeenCalledWith('||ele morre||', undefined)
    })

    it('a text command sends its rewrite', async () => {
      const onSend = vi.fn()
      render(<MessageInput {...defaultProps} onSend={onSend} />)
      await userEvent.type(box(), '/shrug ok{Enter}')
      expect(onSend).toHaveBeenCalledWith('ok ¯\\_(ツ)_/¯', undefined)
      expect(box()).toHaveValue('')
    })

    it('a command missing its text does nothing', async () => {
      const onSend = vi.fn()
      render(<MessageInput {...defaultProps} onSend={onSend} />)
      await userEvent.type(box(), '/me {Enter}')
      expect(onSend).not.toHaveBeenCalled()
      expect(box()).toHaveValue('/me ')
    })

    it('anything that is not a command is sent as typed', async () => {
      const onSend = vi.fn()
      render(<MessageInput {...defaultProps} onSend={onSend} />)
      await userEvent.type(box(), '/ola{Enter}')
      expect(onSend).toHaveBeenCalledWith('/ola', undefined)
    })

    it('/poll opens the poll form with the question', async () => {
      const { usePollStore } = await import('@/stores/pollStore')
      render(<MessageInput {...defaultProps} />)
      await userEvent.type(box(), '/poll Pizza ou sushi?{Enter}')
      expect(usePollStore.getState().isCreatePollOpen).toBe(true)
      expect(usePollStore.getState().createPollTitle).toBe('Pizza ou sushi?')
      expect(box()).toHaveValue('')
      act(() => usePollStore.getState().closeCreatePoll())
    })
  })
})
