import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { apiFetch } from '@/hooks/useServers'
import type { Billing, BillingCycle, BillingSubscription } from '@/lib/billing'

/**
 * What is on sale for a server and who pays for its seats. `null` on an instance that
 * doesn't charge for hosting.
 */
export function useBilling(serverId: string, enabled = true) {
  return useQuery<Billing | null>({
    queryKey: ['servers', serverId, 'billing'],
    queryFn: async () => {
      // `apiFetch` hands back the whole body when `data` is null.
      const body = await apiFetch<Billing | { data: null }>(`/api/servers/${serverId}/billing`)
      return 'selling' in body ? body : null
    },
    enabled: enabled && !!serverId,
    staleTime: 0,
  })
}

/** Starts a purchase: answers with the provider's page to pay on. */
export function useStartCheckout() {
  return useMutation({
    mutationFn: ({ serverId, cycle, seats }: { serverId: string; cycle: BillingCycle; seats: number }) =>
      apiFetch<{ url: string; subscription: BillingSubscription }>(`/api/servers/${serverId}/billing/checkout`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ cycle, seats }),
      }),
  })
}

/**
 * Whoever pays stops the renewal of their subscription. Its seats stay until the end of
 * the period already paid.
 */
export function useCancelSubscription() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ serverId, subscriptionId }: { serverId: string; subscriptionId: string }) =>
      apiFetch<BillingSubscription>(`/api/servers/${serverId}/billing/subscriptions/${subscriptionId}`, { method: 'DELETE' }),
    // Who pays, and the plan's page beside it.
    onSuccess: (_cancelled, { serverId }) => qc.invalidateQueries({ queryKey: ['servers', serverId] }),
  })
}

/** Asks the server to confirm a subscription with the payment provider. */
export function syncSubscription(serverId: string, subscriptionId: string) {
  return apiFetch<BillingSubscription>(`/api/servers/${serverId}/billing/subscriptions/${subscriptionId}/sync`, {
    method: 'POST',
  })
}
