/**
 * "Convidados de outras instâncias" in the server's invites (docs/federation.md section 7):
 * whether people of other instances may join this server by invite, as guests. Shown only
 * while this instance talks to others, to whoever may change the server.
 */

import { useTranslation } from 'react-i18next'
import { Globe } from 'lucide-react'
import { useUpdateServer, type ServerDetail } from '@/hooks/useServers'
import { toast } from '@/stores/toastStore'

export function GuestsSetting({ server }: { server: ServerDetail }) {
  const { t } = useTranslation()
  const update = useUpdateServer()
  const allowed = server.allowGuests !== false

  async function toggle() {
    try {
      await update.mutateAsync({ serverId: server.id, attrs: { allow_guests: !allowed } })
      toast.success(t(allowed ? 'serverSettings.guests.off' : 'serverSettings.guests.on'))
    } catch {
      toast.error(t('serverSettings.guests.failed'))
    }
  }

  return (
    <div className="mb-4 flex items-start justify-between gap-4 rounded-xl border border-line bg-bg-column p-4" data-testid="guests-setting">
      <div className="flex min-w-0 gap-3">
        <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-brand/15 text-text-brand">
          <Globe size={17} />
        </span>
        <div className="min-w-0">
          <p className="text-sm font-bold text-text-primary">{t('serverSettings.guests.title')}</p>
          <p className="mt-0.5 text-xs text-text-secondary leading-relaxed">{t('serverSettings.guests.hint')}</p>
        </div>
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={allowed}
        aria-label={t('serverSettings.guests.title')}
        disabled={update.isPending}
        onClick={() => void toggle()}
        className={`relative shrink-0 w-10 h-6 rounded-full transition-colors cursor-pointer disabled:opacity-60 ${allowed ? 'bg-success' : 'bg-border'}`}
      >
        <span className={`absolute top-0.5 left-0.5 w-5 h-5 rounded-full bg-white transition-transform ${allowed ? 'translate-x-4' : ''}`} />
      </button>
    </div>
  )
}
