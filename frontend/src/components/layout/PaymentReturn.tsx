/**
 * The payer coming back from the payment provider's page (docs/hosting-plans.md): the
 * provider sends them to `/app/servers/<server>?billing=<subscription>`. Being there proves
 * nothing, so the server is asked to confirm the payment with the provider, and the
 * answer is what the person is told.
 *
 * The address is read once, when the app opens on it: the server's page moves on to its
 * first channel right away and the `billing` parameter goes with that.
 */

import { useEffect, useState } from 'react'
import { useLocation } from 'react-router-dom'
import { useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { syncSubscription } from '@/hooks/useBilling'
import { confirmPayment, parsePaymentReturn } from '@/lib/billing'
import { toast } from '@/stores/toastStore'

export function PaymentReturn() {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const location = useLocation()
  const [returned] = useState(() => parsePaymentReturn(location.pathname, location.search))

  useEffect(() => {
    if (!returned) return
    let left = false

    confirmPayment(() => syncSubscription(returned.serverId, returned.subscriptionId))
      .then((subscription) => {
        if (left) return
        if (subscription.status === 'pending') {
          toast.info(t('billing.return.pending'), t('billing.return.pendingBody'))
        } else {
          toast.success(t('billing.return.confirmed'), t('billing.seatCount', { count: subscription.seats }))
        }
        // The server, its plan and its seats, wherever they are shown.
        void queryClient.invalidateQueries({ queryKey: ['servers'] })
        void queryClient.invalidateQueries({ queryKey: ['server', returned.serverId] })
      })
      .catch(() => {
        if (!left) toast.error(t('billing.return.failed'), t('billing.return.pendingBody'))
      })

    return () => {
      left = true
    }
  }, [returned, queryClient, t])

  return null
}
