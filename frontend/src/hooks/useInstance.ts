import { useQuery } from '@tanstack/react-query'

/** What this instance offers, from its public `/api/health`. */
export interface Instance {
  /** Hosting is charged here: servers have plans and limits (docs/hosting-plans.md). */
  billing: boolean
  /** A new server can start with this many days of the paid plan; null: no trial here. */
  trialDays: number | null
}

export function useInstance() {
  return useQuery<Instance>({
    queryKey: ['instance'],
    queryFn: async () => {
      const res = await fetch('/api/health')
      const body = res.ok ? await res.json().catch(() => ({})) : {}
      return { billing: body.billing === true, trialDays: typeof body.trialDays === 'number' ? body.trialDays : null }
    },
    // It changes only when whoever runs the instance changes its settings.
    staleTime: 10 * 60_000,
  })
}
