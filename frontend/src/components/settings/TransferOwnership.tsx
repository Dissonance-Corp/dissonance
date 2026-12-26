/**
 * "Transferir posse" card in the server settings' danger zone: pick a member and pass the
 * server to them (R6). Shown to the owner and to platform admins.
 */

import { useMemo, useState } from 'react'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import * as Dialog from '@radix-ui/react-dialog'
import { Check, Crown, Search } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { useTransferServer, type ServerDetail } from '@/hooks/useServers'
import { useBilling } from '@/hooks/useBilling'
import { dateLocale } from '@/i18n'
import { errorMessage, translateApiError } from '@/lib/apiErrors'
import { mySeats } from '@/lib/billing'
import { toast } from '@/stores/toastStore'

export function TransferOwnership({ server, onDone }: { server: ServerDetail; onDone: () => void }) {
  const { t } = useTranslation()
  const transfer = useTransferServer()
  // The seats I pay for here stay mine after the transfer (docs/hosting-plans.md, section 5):
  // said before confirming. Nothing where hosting is not charged.
  const paying = mySeats(useBilling(server.id, !!server.plan).data)
  const [query, setQuery] = useState('')
  const [chosen, setChosen] = useState<string | null>(null)

  const candidates = useMemo(() => {
    const q = query.trim().toLowerCase()
    return (server.members ?? [])
      .filter((m) => m.userId.toLowerCase() !== server.ownerId.toLowerCase())
      // Guests from other instances (`name@domain`) can't own a server here.
      .filter((m) => !(m.username ?? '').includes('@'))
      .filter((m) => !q || m.displayName.toLowerCase().includes(q) || (m.username ?? '').toLowerCase().includes(q))
      .sort((a, b) => a.displayName.localeCompare(b.displayName))
  }, [server.members, server.ownerId, query])

  const target = (server.members ?? []).find((m) => m.userId === chosen) ?? null

  const [confirming, setConfirming] = useState(false)

  async function handleTransfer() {
    if (!target) return
    try {
      await transfer.mutateAsync({ serverId: server.id, userId: target.userId })
      toast.success(t('serverSettings.transfer.done', { name: target.displayName }))
      setConfirming(false)
      onDone()
    } catch (err) {
      toast.error(t('serverSettings.transfer.failed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  return (
    <div className="p-4 rounded-xl border border-text-warning/35 bg-text-warning/[0.06] space-y-3">
      <div className="flex items-center gap-2 text-text-warning">
        <Crown size={18} />
        <p className="text-sm font-extrabold">{t('serverSettings.transfer.title')}</p>
      </div>
      <p className="text-sm text-text-normal leading-relaxed">{t('serverSettings.transfer.body', { name: server.name })}</p>

      <div className="flex h-9 items-center gap-2 rounded-lg border border-line bg-bg-field px-3">
        <Search size={15} className="shrink-0 text-text-muted" />
        <input
          id="transfer-search"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={t('serverSettings.transfer.search')}
          aria-label={t('serverSettings.transfer.search')}
          className="min-w-0 flex-1 bg-transparent text-sm text-text-primary placeholder:text-text-muted outline-none"
        />
      </div>

      <div role="radiogroup" aria-label={t('serverSettings.transfer.title')} className="max-h-64 overflow-y-auto rounded-lg border border-line bg-bg-column">
        {candidates.length === 0 ? (
          <p className="py-6 text-center text-sm text-text-muted">{t('serverSettings.transfer.none')}</p>
        ) : (
          candidates.map((m) => {
            const selected = m.userId === chosen
            return (
              <button
                key={m.userId}
                type="button"
                role="radio"
                aria-checked={selected}
                data-testid="transfer-candidate"
                onClick={() => setChosen(m.userId)}
                className={`flex w-full items-center gap-3 border-t border-line px-3 py-2 text-left first:border-t-0 cursor-pointer transition-colors ${
                  selected ? 'bg-text-warning/10' : 'hover:bg-bg-hover'
                }`}
              >
                <Avatar.Root className="flex size-8 shrink-0 items-center justify-center overflow-hidden rounded-[9px] bg-brand">
                  <PersonImage src={m.avatarUrl ?? undefined} alt="" className="size-full object-cover" />
                  <Avatar.Fallback className="text-xs font-extrabold text-white">{m.displayName[0]?.toUpperCase()}</Avatar.Fallback>
                </Avatar.Root>
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-sm font-bold" style={{ color: m.color ?? 'var(--color-text-primary)' }}>
                    {m.displayName}
                  </span>
                  {m.username && <span className="block truncate text-xs text-text-muted">{m.username}</span>}
                </span>
                <span
                  className={`flex size-5 shrink-0 items-center justify-center rounded-full border-2 ${
                    selected ? 'border-text-warning bg-text-warning text-bg-rail' : 'border-border'
                  }`}
                >
                  {selected && <Check size={12} strokeWidth={3} />}
                </span>
              </button>
            )
          })
        )}
      </div>

      <button
        type="button"
        onClick={() => setConfirming(true)}
        disabled={!target || transfer.isPending}
        data-fixed-dark
        className="h-9 px-4 rounded-lg text-sm font-bold bg-warning text-bg-rail hover:brightness-95 transition cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed"
      >
        {target ? t('serverSettings.transfer.button', { name: target.displayName }) : t('serverSettings.transfer.pick')}
      </button>

      {/* "Tem certeza?": a second, deliberate step before handing the server over. */}
      {confirming && target && (
        <Dialog.Root open onOpenChange={(o) => !o && setConfirming(false)}>
          <Dialog.Portal>
            <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/60" />
            <Dialog.Content className="fixed z-[70] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(92vw,26rem)] rounded-xl border border-border bg-bg-primary p-5 text-text-primary shadow-2xl outline-none">
              <div className="flex items-center gap-2 text-text-warning">
                <Crown size={18} />
                <Dialog.Title className="text-base font-extrabold">{t('serverSettings.transfer.confirmTitle')}</Dialog.Title>
              </div>
              <Dialog.Description className="mt-2 text-sm text-text-secondary leading-relaxed">
                {t('serverSettings.transfer.confirm', { server: server.name, name: target.displayName })}
              </Dialog.Description>
              {paying && (
                <p className="mt-3 rounded-lg border border-line bg-bg-rail px-3 py-2.5 text-xs leading-relaxed text-text-normal" data-testid="transfer-seats">
                  {t('billing.transferNote', {
                    seats: paying.seats,
                    date: paying.paidUntil
                      ? new Date(paying.paidUntil).toLocaleDateString(dateLocale(), { day: 'numeric', month: 'short', year: 'numeric' })
                      : '…',
                  })}
                </p>
              )}
              <div className="mt-5 flex justify-end gap-2">
                <Dialog.Close className="h-9 rounded-md px-4 text-sm font-medium text-text-normal hover:underline cursor-pointer">
                  {t('common.cancel')}
                </Dialog.Close>
                <button
                  type="button"
                  onClick={handleTransfer}
                  disabled={transfer.isPending}
                  data-fixed-dark
                  className="h-9 rounded-md px-4 text-sm font-bold bg-warning text-bg-rail hover:brightness-95 cursor-pointer disabled:opacity-60"
                >
                  {t('serverSettings.transfer.confirmYes')}
                </button>
              </div>
            </Dialog.Content>
          </Dialog.Portal>
        </Dialog.Root>
      )}
    </div>
  )
}
