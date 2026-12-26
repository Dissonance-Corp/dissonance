import { useEffect, useState } from 'react'
import { AlertTriangle, RefreshCw } from 'lucide-react'
import { useSocketStore } from '@/stores/socketStore'
import { getSocket } from '@/lib/socket'
import { useTranslation } from 'react-i18next'

/**
 * How long the connection must stay down before the banner shows. Coming back from the
 * background (or a network blip) the socket reconnects within a second or two; a red
 * banner flashing for that moment looks like a failure when nothing is wrong.
 */
export const BANNER_DELAY_MS = 3000

export function ConnectionBanner() {
  const { t } = useTranslation()
  const status = useSocketStore((state) => state.status)
  const [showing, setShowing] = useState(false)

  useEffect(() => {
    if (status === 'connected') {
      const hide = setTimeout(() => setShowing(false), 0)
      return () => clearTimeout(hide)
    }
    const show = setTimeout(() => setShowing(true), BANNER_DELAY_MS)
    return () => clearTimeout(show)
  }, [status])

  if (status === 'connected' || !showing) return null

  return (
    <div className="bg-danger text-white px-4 py-1.5 flex items-center justify-between text-xs font-semibold z-40 shrink-0 select-none shadow-md">
      <div className="flex items-center gap-2">
        <AlertTriangle size={15} className="shrink-0 animate-bounce" />
        <span>{t('conn.lost')}</span>
      </div>
      <button
        onClick={() => {
          const socket = getSocket()
          socket.disconnect()
          socket.connect()
        }}
        className="flex items-center gap-1.5 px-2.5 py-1 bg-black/20 hover:bg-black/30 rounded text-[11px] font-bold transition-colors cursor-pointer"
      >
        <RefreshCw size={12} className="animate-spin" />
        {t('conn.retryNow')}
      </button>
    </div>
  )
}
