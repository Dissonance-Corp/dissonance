import type { SecurityMinute } from '@/hooks/useAdmin'

/** The refusals and failures of a minute, together (admin "Ataques" tab). */
export function badOf(m: SecurityMinute): number {
  return m.throttled + m.loginFailed + m.blocked + m.refused + m.socketRefused
}
