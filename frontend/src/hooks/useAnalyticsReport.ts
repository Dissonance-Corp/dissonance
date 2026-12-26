import { keepPreviousData, useQuery } from '@tanstack/react-query'

/** A number of the period and the same number in the period right before it. */
export interface Kpi {
  value: number
  previous: number
}

export interface DailyPoint {
  date: string
  messages: number
  activeUsers: number
  newMembers: number
  /** Only for the whole platform (direct messages belong to no server). */
  directMessages: number | null
  voiceMinutes: number
  /** Different people in voice that day (missing on an older server). */
  voiceUsers?: number
}

export interface ServerRef {
  id: string
  name: string
  iconUrl: string | null
}

/** `GET /api/admin/analytics/v2` (see docs/analytics.md). */
export interface AnalyticsReport {
  generatedAt: string
  period: { from: string; to: string; days: number }
  previousPeriod: { from: string; to: string }
  server: ServerRef | null
  /** Days before this one may still read zero: the history is being rolled up. */
  rolledUpFrom: string | null
  kpis: {
    messages: Kpi
    activeUsers: Kpi
    avgDailyActive: Kpi
    newMembers: Kpi
    directMessages: { value: number | null; previous: number | null }
    voiceMinutes: Kpi
    voiceUsers: Kpi
  }
  daily: DailyPoint[]
  /** The same series for the period right before (as many days). */
  previousDaily: DailyPoint[]
  /** Weekday 1 (Monday) … 7 (Sunday) × hour 0–23; cells with no messages are left out. */
  heatmap: { weekday: number; hour: number; messages: number }[]
  /** The same grid for minutes in voice (missing on an older server). */
  voiceHeatmap?: { weekday: number; hour: number; minutes: number }[]
  topChannels: { id: string; name: string | null; server: string | null; deleted: boolean; messages: number }[]
  topVoiceChannels: { id: string; name: string | null; server: string | null; deleted: boolean; minutes: number; people: number }[]
  topUsers: { id: string; displayName: string | null; avatarUrl: string | null; messages: number; activeDays: number }[]
  /** Most minutes in voice (missing on an older server). */
  topVoiceUsers?: { id: string; displayName: string | null; deleted: boolean; avatarUrl: string | null; minutes: number; activeDays: number }[]
  topServers: {
    id: string
    name: string | null
    iconUrl: string | null
    deleted: boolean
    messages: number
    activeUsers: number
    members: number
  }[]
  topGames: { name: string; totalSeconds: number; players: number }[]
  totals: {
    users?: number
    servers?: number
    members?: number
    textChannels: number
    voiceChannels: number
    storage: { files: number; bytes: number }
  }
  online: {
    total: number
    inVoice: number
    byStatus: { status: string; count: number }[]
    users: { id: string; displayName: string | null; avatarUrl: string | null; status: string; inVoice: boolean }[]
  }
}

export interface ReportFilters {
  from: string
  to: string
  serverId: string | null
}

export const REPORT_REFRESH_MS = 60_000

/** The report for `filters`. Changing them keeps the last report on screen until the next arrives. */
export function useAnalyticsReport(filters: ReportFilters) {
  return useQuery<AnalyticsReport>({
    queryKey: ['admin', 'analytics', 'v2', filters.from, filters.to, filters.serverId],
    queryFn: async () => {
      const params = new URLSearchParams({ from: filters.from, to: filters.to })
      if (filters.serverId) params.set('server', filters.serverId)
      const res = await fetch(`/api/admin/analytics/v2?${params}`, { credentials: 'include' })
      if (!res.ok) throw Object.assign(new Error(`HTTP ${res.status}`), { status: res.status })
      const data = (await res.json())?.data
      // Anything else (an older server, a proxy page) is an error, not a broken screen.
      if (!data?.period || !data?.kpis || !Array.isArray(data?.daily)) throw new Error('unexpected analytics report')
      return data as AnalyticsReport
    },
    placeholderData: keepPreviousData,
    refetchInterval: REPORT_REFRESH_MS,
    staleTime: 15_000,
  })
}

/** Servers whose name contains `query`, for the filter (`GET /api/admin/analytics/servers`). */
export function useServerSearch(query: string, enabled: boolean) {
  return useQuery<ServerRef[]>({
    queryKey: ['admin', 'analytics', 'servers', query],
    queryFn: async () => {
      const res = await fetch(`/api/admin/analytics/servers?q=${encodeURIComponent(query)}`, { credentials: 'include' })
      if (!res.ok) throw new Error(`HTTP ${res.status}`)
      return (await res.json()).data as ServerRef[]
    },
    enabled,
    placeholderData: keepPreviousData,
    staleTime: 60_000,
  })
}
