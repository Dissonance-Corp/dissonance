/**
 * The other instances this person visits as a guest (docs/federation.md 7.4), from their home.
 * Empty while federation is off (the route answers 404) and in a guest tab.
 */

import { useQuery } from '@tanstack/react-query'
import { isGuestTab } from '@/lib/guestSession'

export interface FederationConnection {
  domain: string
  /** The instance's name (its card's), when it has one. */
  name: string | null
  /** Where its web app runs. */
  web: string
  lastIssuedAt: string
  /** Being mentioned there notifies them from here (docs/federation.md section 10). */
  notify?: boolean
}

export function useFederationConnections() {
  return useQuery<FederationConnection[]>({
    queryKey: ['federation', 'connections'],
    queryFn: async () => {
      const res = await fetch('/api/federation/connections', { credentials: 'include' })
      if (!res.ok) return []
      const body = await res.json().catch(() => ({}))
      return Array.isArray(body.data) ? body.data : []
    },
    enabled: !isGuestTab(),
    staleTime: 1000 * 60 * 5,
  })
}

/** The host of a web address, as other instances name it (lowercase, no `www.`, port kept). */
export function hostOf(url: string): string | null {
  try {
    return new URL(url).host.toLowerCase().replace(/^www\./, '')
  } catch {
    return null
  }
}

/** Whether `name` (a domain, or a web app's host from an invite link) is this connection. */
export const sameInstance = (c: FederationConnection, name: string) => c.domain === name || hostOf(c.web) === name

/**
 * An invite of another instance: `{host, code}` when `input` is a link whose host isn't this
 * web app's. A bare code, or a link of this instance, is null.
 */
export function foreignInvite(input: string): { host: string; code: string } | null {
  const trimmed = input.trim().replace(/\/+$/, '')
  if (!/^https?:\/\//i.test(trimmed)) return null
  const host = hostOf(trimmed)
  const code = trimmed.split('/').pop() ?? ''
  const here = window.location.host.toLowerCase().replace(/^www\./, '')
  if (!host || !code || host === here) return null
  return { host, code }
}
