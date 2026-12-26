import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, fireEvent, waitFor } from '@testing-library/react'
import i18n from '@/i18n'
import { ReportMessageModal } from './ReportMessageModal'
import { useMessagingStore, type Message } from '@/stores/messagingStore'

const state = vi.hoisted(() => ({ report: vi.fn(), success: vi.fn(), error: vi.fn() }))

vi.mock('@/lib/reports', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/lib/reports')>()),
  reportDmMessage: state.report,
}))
vi.mock('@/stores/toastStore', () => ({ toast: { success: state.success, error: state.error } }))

const message = { id: 'm2', authorId: 'beto', authorName: 'Beto', content: 'mensagem ruim' } as Message

beforeEach(async () => {
  await i18n.changeLanguage('pt-BR')
  state.report.mockReset().mockResolvedValue({ ok: true })
  state.success.mockReset()
  state.error.mockReset()
  useMessagingStore.setState({ messages: {} })
})

describe('ReportMessageModal', () => {
  it('sends the message and the reason, then closes', async () => {
    const onClose = vi.fn()
    render(<ReportMessageModal conversationId="c1" message={message} onClose={onClose} />)
    expect(screen.getByText(/Beto não fica sabendo/)).toBeTruthy()
    expect(screen.getByText('mensagem ruim')).toBeTruthy()
    expect(screen.queryByTestId('report-encrypted-note')).toBeNull()

    fireEvent.change(screen.getByLabelText('O que aconteceu? (opcional)'), { target: { value: 'me ofendeu' } })
    fireEvent.click(screen.getByRole('button', { name: 'Enviar denúncia' }))

    await waitFor(() => expect(state.report).toHaveBeenCalledWith('c1', 'm2', 'me ofendeu', []))
    await waitFor(() => expect(onClose).toHaveBeenCalled())
    expect(state.success).toHaveBeenCalledWith('Denúncia enviada', expect.any(String))
  })

  it('in an encrypted conversation, says so and sends the text this app read', async () => {
    const sealed = { ...message, encrypted: true }
    useMessagingStore.setState({
      messages: {
        c1: [
          { id: 'm1', authorId: 'ana', authorName: 'Ana', content: 'oi', encrypted: true } as Message,
          sealed,
          { id: 'm3', authorId: 'beto', authorName: 'Beto', content: 'depois', encrypted: true } as Message,
        ],
      },
    })
    render(<ReportMessageModal conversationId="c1" message={sealed} onClose={vi.fn()} />)
    expect(screen.getByTestId('report-encrypted-note')).toBeTruthy()

    fireEvent.click(screen.getByRole('button', { name: 'Enviar denúncia' }))

    // The reported message and the ones before it; never the ones after.
    await waitFor(() =>
      expect(state.report).toHaveBeenCalledWith('c1', 'm2', '', [
        { id: 'm1', content: 'oi' },
        { id: 'm2', content: 'mensagem ruim' },
      ])
    )
  })

  it('stays open and says so when it fails', async () => {
    state.report.mockResolvedValue({ ok: false, status: 500 })
    const onClose = vi.fn()
    render(<ReportMessageModal conversationId="c1" message={message} onClose={onClose} />)
    fireEvent.click(screen.getByRole('button', { name: 'Enviar denúncia' }))
    await waitFor(() => expect(state.error).toHaveBeenCalledWith('Não foi possível enviar a denúncia'))
    expect(onClose).not.toHaveBeenCalled()
  })
})
