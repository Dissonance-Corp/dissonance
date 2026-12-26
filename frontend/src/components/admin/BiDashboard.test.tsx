import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { BiDashboard } from './BiDashboard'
import type { AnalyticsReport, ReportFilters } from '@/hooks/useAnalyticsReport'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: Record<string, unknown>) =>
      opts ? `${key}|${Object.entries(opts).map(([k, v]) => `${k}=${String(v)}`).join(',')}` : key,
  }),
}))

// ECharts needs a real canvas: here a stand-in that only shows it was asked to draw.
vi.mock('./bi/EChart', () => ({
  EChart: ({ testId }: { testId?: string }) => <div data-testid={testId} />,
}))

const hook = vi.hoisted(() => ({
  filters: [] as ReportFilters[],
  report: undefined as unknown,
  servers: [] as { id: string; name: string; iconUrl: null }[],
  placeholder: false,
}))

vi.mock('@/hooks/useAnalyticsReport', () => ({
  useAnalyticsReport: (filters: ReportFilters) => {
    hook.filters.push(filters)
    return {
      data: hook.report,
      isError: false,
      isFetching: false,
      isPlaceholderData: hook.placeholder,
      dataUpdatedAt: Date.parse('2026-11-13T15:00:00Z'),
      refetch: vi.fn(),
    }
  },
  useServerSearch: () => ({ data: hook.servers }),
}))

function point(date: string, n: number) {
  return { date, messages: n, activeUsers: Math.ceil(n / 2), newMembers: 1, directMessages: 2, voiceMinutes: n * 10 }
}

function report(overrides: Partial<AnalyticsReport> = {}): AnalyticsReport {
  return {
    generatedAt: '2026-11-13T15:00:00Z',
    period: { from: '2026-11-07', to: '2026-11-13', days: 7 },
    previousPeriod: { from: '2026-10-31', to: '2026-11-06' },
    server: null,
    rolledUpFrom: '2026-01-01',
    kpis: {
      messages: { value: 150, previous: 100 },
      activeUsers: { value: 9, previous: 12 },
      avgDailyActive: { value: 4.5, previous: 4.5 },
      newMembers: { value: 3, previous: 0 },
      directMessages: { value: 40, previous: 40 },
      voiceMinutes: { value: 125, previous: 60 },
      voiceUsers: { value: 0, previous: 0 },
    },
    daily: [point('2026-11-12', 10), point('2026-11-13', 20)],
    previousDaily: [point('2026-11-05', 5), point('2026-11-06', 8)],
    heatmap: [{ weekday: 5, hour: 21, messages: 12 }],
    topChannels: [{ id: 'c1', name: 'geral', server: 'Guilda', deleted: false, messages: 80 }],
    topVoiceChannels: [{ id: 'v1', name: 'Sala', server: 'Guilda', deleted: false, minutes: 125, people: 3 }],
    topUsers: [{ id: 'u1', displayName: 'Ana', avatarUrl: null, messages: 50, activeDays: 6 }],
    topServers: [{ id: 's1', name: 'Guilda', iconUrl: null, deleted: false, messages: 120, activeUsers: 8, members: 20 }],
    topGames: [],
    totals: { users: 30, servers: 4, textChannels: 10, voiceChannels: 5, storage: { files: 2, bytes: 2048 } },
    online: { total: 1, inVoice: 1, byStatus: [{ status: 'online', count: 1 }], users: [{ id: 'u1', displayName: 'Ana', avatarUrl: null, status: 'online', inVoice: true }] },
    ...overrides,
  }
}

beforeEach(() => {
  hook.filters = []
  hook.report = report()
  hook.servers = [{ id: 's1', name: 'Guilda', iconUrl: null }]
  hook.placeholder = false
})

describe('BiDashboard', () => {
  it('starts on the last 30 days of the whole platform', () => {
    render(<BiDashboard />)
    const f = hook.filters[0]
    expect(f.serverId).toBeNull()
    expect(Math.round((Date.parse(f.to) - Date.parse(f.from)) / 86_400_000) + 1).toBe(30)
  })

  it('says how each number moved, in words and not only color', () => {
    render(<BiDashboard />)
    expect(within(screen.getByTestId('kpi-messages')).getByText('analytics.bi.change.up|percent=50')).toBeTruthy()
    expect(within(screen.getByTestId('kpi-active')).getByText('analytics.bi.change.down|percent=25')).toBeTruthy()
    expect(within(screen.getByTestId('kpi-avg-active')).getByText('analytics.bi.change.same')).toBeTruthy()
    expect(within(screen.getByTestId('kpi-new-members')).getByText('analytics.bi.change.new')).toBeTruthy()
    expect(within(screen.getByTestId('kpi-voice-users')).getByText('analytics.bi.change.none')).toBeTruthy()
    // Minutes read as hours and minutes.
    expect(within(screen.getByTestId('kpi-voice-time')).getByText('2 h 05 min')).toBeTruthy()
  })

  it('shows the daily chart, and the same numbers as a table', async () => {
    render(<BiDashboard />)
    expect(screen.getByTestId('bi-daily-chart')).toBeTruthy()
    await userEvent.click(screen.getByRole('button', { name: 'analytics.bi.daily.showTable' }))
    const rows = screen.getAllByRole('row')
    expect(rows).toHaveLength(3)
    expect(within(rows[2]).getAllByRole('cell').map((c) => c.textContent)).toEqual([expect.any(String), '20', '8'])

    const metric = within(screen.getByRole('radiogroup', { name: 'analytics.bi.daily.metric' }))
    await userEvent.click(metric.getByRole('radio', { name: 'analytics.bi.kpi.voiceTime' }))
    expect(within(screen.getAllByRole('row')[2]).getAllByRole('cell')[1].textContent).toBe('3 h 20 min')
  })

  it('writes the averages and records of the metric shown', () => {
    render(<BiDashboard />)
    const stats = screen.getByTestId('bi-stats')
    expect(stats.textContent).toContain('analytics.bi.stats.average|value=')
    expect(stats.textContent).toContain('analytics.bi.stats.peak|value=20')
    expect(stats.textContent).toContain('analytics.bi.stats.bestWeekday|')
  })

  it('offers people in voice per day when the server sends it', async () => {
    hook.report = report({ daily: [{ ...point('2026-11-12', 8), voiceUsers: 3 }, { ...point('2026-11-13', 20), voiceUsers: 5 }] })
    render(<BiDashboard />)
    await userEvent.click(screen.getByRole('button', { name: 'analytics.bi.daily.showTable' }))
    const metric = within(screen.getByRole('radiogroup', { name: 'analytics.bi.daily.metric' }))
    await userEvent.click(metric.getByRole('radio', { name: 'analytics.bi.kpi.voiceUsers' }))
    expect(within(screen.getAllByRole('row')[2]).getAllByRole('cell')[1].textContent).toBe('5')
  })

  it('switches the heatmap to time in voice', async () => {
    hook.report = report({ voiceHeatmap: [{ weekday: 3, hour: 22, minutes: 95 }] })
    render(<BiDashboard />)
    const show = within(screen.getByRole('radiogroup', { name: 'analytics.bi.heatmap.show' }))
    await userEvent.click(show.getByRole('radio', { name: 'analytics.bi.kpi.voiceTime' }))
    expect(screen.getByTestId('bi-busiest').textContent).toMatch(/22h \(1 h 35 min\)/)
  })

  it('says so when nobody was in voice', async () => {
    hook.report = report({ voiceHeatmap: [] })
    render(<BiDashboard />)
    const show = within(screen.getByRole('radiogroup', { name: 'analytics.bi.heatmap.show' }))
    await userEvent.click(show.getByRole('radio', { name: 'analytics.bi.kpi.voiceTime' }))
    expect(screen.getByText('analytics.bi.heatmap.noVoice')).toBeTruthy()
  })

  it('ranks who spent the most time in voice', () => {
    hook.report = report({
      topVoiceUsers: [
        { id: 'u1', displayName: 'Ana', deleted: false, avatarUrl: null, minutes: 125, activeDays: 4 },
        { id: 'u2', displayName: null, deleted: true, avatarUrl: null, minutes: 30, activeDays: 1 },
      ],
    })
    render(<BiDashboard />)
    const card = within(screen.getByText('analytics.bi.topVoiceUsers').closest('section')!)
    expect(card.getByText('Ana')).toBeTruthy()
    expect(card.getByText('2 h 05 min')).toBeTruthy()
    expect(card.getByText(/analytics\.bi\.voiceDays\|n=4/)).toBeTruthy()
    expect(card.getByText('analytics.bi.deleted')).toBeTruthy()
  })

  it('names the busiest hour in words beside the heatmap', () => {
    render(<BiDashboard />)
    expect(screen.getByTestId('bi-heatmap')).toBeTruthy()
    expect(screen.getByTestId('bi-busiest').textContent).toMatch(/21h \(12\)/)
  })

  it('filters by a server found by name', async () => {
    render(<BiDashboard />)
    await userEvent.click(screen.getByTestId('bi-server-filter'))
    await userEvent.click(screen.getByRole('button', { name: 'Guilda' }))
    expect(hook.filters.at(-1)?.serverId).toBe('s1')
  })

  it('switches the period with one tap, and accepts two dates', async () => {
    render(<BiDashboard />)
    await userEvent.click(screen.getByRole('radio', { name: 'analytics.bi.preset.7d' }))
    const f = hook.filters.at(-1)!
    expect(Math.round((Date.parse(f.to) - Date.parse(f.from)) / 86_400_000) + 1).toBe(7)

    await userEvent.click(screen.getByRole('radio', { name: 'analytics.bi.preset.custom' }))
    fireEvent.change(screen.getByLabelText('analytics.bi.from'), { target: { value: '2026-10-01' } })
    expect(hook.filters.at(-1)?.from).toBe('2026-10-01')
  })

  it('with a server: its members are "new members", and no server ranking or direct messages', () => {
    hook.report = report({ server: { id: 's1', name: 'Guilda', iconUrl: null }, topServers: [], kpis: { ...report().kpis, directMessages: { value: null, previous: null } } })
    render(<BiDashboard />)
    expect(within(screen.getByTestId('kpi-new-members')).getByText('analytics.bi.kpi.newMembers')).toBeTruthy()
    expect(screen.queryByTestId('kpi-dms')).toBeNull()
    expect(screen.queryByText('analytics.topServers')).toBeNull()
  })

  it('warns while the history is still being rolled up', () => {
    hook.report = report({ rolledUpFrom: '2026-11-10' })
    render(<BiDashboard />)
    expect(screen.getByRole('status').textContent).toContain('analytics.bi.historyPending')
  })

  it('keeps the last report on screen, dimmed, while a new filter loads', () => {
    hook.placeholder = true
    const { container } = render(<BiDashboard />)
    expect((container.firstElementChild as HTMLElement).className).toContain('opacity-60')
    expect(screen.getByTestId('kpi-messages')).toBeTruthy()
  })
})
