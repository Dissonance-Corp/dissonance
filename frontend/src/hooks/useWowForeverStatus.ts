import { useQuery } from '@tanstack/react-query'
import { parseWowForeverStatus, WOW_STATUS_REFRESH_MS, type WowForeverStatus } from '@/lib/wowForeverStatus'

async function fetchStatus(): Promise<WowForeverStatus> {
  const res = await fetch('/api/wow/forever-status', { credentials: 'include' })
  if (!res.ok) throw new Error(`HTTP ${res.status}`)
  const parsed = parseWowForeverStatus((await res.json()).data)
  if (!parsed) throw new Error('Unexpected status response')
  return parsed
}

/**
 * WoW Forever's status, asked again every minute while `enabled` (the setting on), also with
 * the tab in the background, so the "servers are back" notice comes there too.
 */
export function useWowForeverStatus(enabled = true) {
  return useQuery({
    queryKey: ['wow-forever-status'],
    queryFn: fetchStatus,
    enabled,
    refetchInterval: WOW_STATUS_REFRESH_MS,
    refetchIntervalInBackground: true,
    staleTime: 60_000,
    retry: 1,
  })
}
