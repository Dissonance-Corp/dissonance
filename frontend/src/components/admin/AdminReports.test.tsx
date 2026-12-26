import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react'
import i18n from '@/i18n'
import { AdminReports } from './AdminReports'
import type { AdminReport } from '@/hooks/useAdmin'

const state = vi.hoisted(() => ({
  reports: [] as AdminReport[],
  detail: null as AdminReport | null,
  statuses: [] as string[],
  opened: [] as (string | null)[],
  resolve: vi.fn(),
  passOn: vi.fn(),
}))

vi.mock('@/hooks/useAdmin', () => ({
  useAdminReports: (status: string) => {
    state.statuses.push(status)
    return { data: state.reports, isLoading: false }
  },
  useAdminReport: (id: string | null) => {
    state.opened.push(id)
    return { data: id ? state.detail : undefined, isLoading: false }
  },
  useResolveReport: () => ({ mutateAsync: state.resolve, isPending: false }),
  usePassOnReport: () => ({ mutateAsync: state.passOn, isPending: false }),
}))
vi.mock('@/stores/toastStore', () => ({ toast: { success: vi.fn(), error: vi.fn() } }))

const report = (overrides: Partial<AdminReport> = {}): AdminReport => ({
  id: 'r1',
  status: 'open',
  reason: 'me ofendeu',
  messageId: 'm2',
  conversationId: 'c1',
  reporter: { id: 'ana', displayName: 'Ana', username: 'ana' },
  reported: { id: 'beto', displayName: 'Beto', username: 'beto' },
  resolvedBy: null,
  resolvedAt: null,
  insertedAt: '2026-11-09T14:00:00Z',
  ...overrides,
})

beforeEach(async () => {
  await i18n.changeLanguage('pt-BR')
  state.reports = []
  state.detail = null
  state.statuses = []
  state.opened = []
  state.resolve.mockReset().mockResolvedValue(report({ status: 'resolved' }))
  state.passOn.mockReset().mockResolvedValue(report({ passedTo: 'b.example' }))
})

describe('AdminReports', () => {
  it('lists the open reports with who reported whom and why', () => {
    state.reports = [report()]
    render(<AdminReports />)
    const row = screen.getByTestId('admin-report')
    expect(within(row).getByText('Denúncia contra Beto, feita por Ana')).toBeTruthy()
    expect(within(row).getByText('me ofendeu')).toBeTruthy()
    expect(state.statuses.at(-1)).toBe('open')
    // The conversation is only fetched (and logged) when a report is opened.
    expect(state.opened.every((id) => id === null)).toBe(true)

    fireEvent.click(screen.getByRole('tab', { name: 'Resolvidas' }))
    expect(state.statuses.at(-1)).toBe('resolved')
  })

  it('passes one about someone of another instance on to their team (docs/federation.md 11)', async () => {
    state.reports = [report()]
    state.detail = report({ passOnTo: 'b.example', messages: [] })
    render(<AdminReports />)
    fireEvent.click(screen.getByTestId('admin-report'))
    const box = screen.getByTestId('report-federation')
    expect(within(box).getByText(/Beto tem conta em b.example/)).toBeTruthy()
    fireEvent.click(within(box).getByRole('button', { name: 'Repassar a b.example' }))
    await waitFor(() => expect(state.passOn).toHaveBeenCalledWith('r1'))
  })

  it('shows one another instance passed on as from there, without a reporter', () => {
    state.reports = [report({ reporter: null, sourceDomain: 'c.example' })]
    state.detail = report({ reporter: null, sourceDomain: 'c.example', messages: [] })
    render(<AdminReports />)
    expect(screen.getByText('Denúncia contra Beto, vinda de c.example')).toBeTruthy()
    fireEvent.click(screen.getByTestId('admin-report'))
    expect(within(screen.getByTestId('report-federation')).getByText(/Repassada pela equipe de c.example/)).toBeTruthy()
    expect(screen.queryByRole('button', { name: /Repassar/ })).toBeNull()
  })

  it("marks the text the reporter's app sent, and an encrypted message without any", () => {
    state.reports = [report()]
    state.detail = report({
      messages: [
        { id: 'm1', authorId: 'ana', authorName: 'Ana', content: null, attachments: [], deleted: false, editedAt: null, insertedAt: '2026-11-09T13:59:00Z', encrypted: true, provided: false },
        { id: 'm2', authorId: 'beto', authorName: 'Beto', content: 'mensagem ruim', attachments: [], deleted: false, editedAt: null, insertedAt: '2026-11-09T13:59:30Z', encrypted: true, provided: true },
      ],
    })
    render(<AdminReports />)
    fireEvent.click(screen.getByTestId('admin-report'))
    const detail = screen.getByTestId('admin-report-detail')
    expect(within(within(detail).getByTestId('reported-message')).getByText('texto enviado pelo app de quem denunciou')).toBeTruthy()
    expect(within(detail).getByText('Criptografada: o texto não veio com a denúncia')).toBeTruthy()
  })

  it('opens one with the copied conversation, marks the reported message and resolves it', async () => {
    state.reports = [report()]
    state.detail = report({
      messages: [
        { id: 'm1', authorId: 'ana', authorName: 'Ana', content: 'oi', attachments: [], deleted: false, editedAt: null, insertedAt: '2026-11-09T13:59:00Z' },
        { id: 'm2', authorId: 'beto', authorName: 'Beto', content: 'mensagem ruim', attachments: [], deleted: true, editedAt: null, insertedAt: '2026-11-09T13:59:30Z' },
      ],
    })
    render(<AdminReports />)
    fireEvent.click(screen.getByTestId('admin-report'))

    const detail = screen.getByTestId('admin-report-detail')
    expect(state.opened).toContain('r1')
    const reported = within(detail).getByTestId('reported-message')
    expect(within(reported).getByText('mensagem ruim')).toBeTruthy()
    expect(within(reported).getByText('Denunciada')).toBeTruthy()
    expect(within(reported).getByText('apagada')).toBeTruthy()
    expect(within(detail).getByText('oi')).toBeTruthy()

    fireEvent.click(within(detail).getByRole('button', { name: /Marcar como resolvida/ }))
    await waitFor(() => expect(state.resolve).toHaveBeenCalledWith('r1'))
  })
})
