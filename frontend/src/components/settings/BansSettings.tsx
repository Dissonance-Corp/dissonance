/**
 * BansSettings — server settings › "Banidos": who is banned, by whom, when and why, with a
 * search and "Desbanir" (asks first). Whoever can manage members (the same permission as
 * banning). Lifting a ban doesn't add them back: they can join again through an invite.
 */

import { useState } from 'react'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import * as Dialog from '@radix-ui/react-dialog'
import { Ban, Search } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { useBans, useUnban, type ServerBan } from '@/hooks/useMemberOverview'
import { SettingsBody, SettingsHeader, SETTINGS_CARD } from '@/components/settings/SettingsPage'
import { translateApiError } from '@/lib/apiErrors'
import { toast } from '@/stores/toastStore'
import i18n, { dateLocale } from '@/i18n'

export function BansSettings({ serverId }: { serverId: string }) {
  const { t } = useTranslation()
  const { data: bans = [], isLoading, isError } = useBans(serverId, true)
  const [search, setSearch] = useState('')
  const [lifting, setLifting] = useState<ServerBan | null>(null)

  const query = search.trim().toLowerCase()
  const shown = query
    ? bans.filter((b) => [b.displayName, b.username, b.reason].some((v) => v?.toLowerCase().includes(query)))
    : bans

  return (
    <>
      <SettingsHeader icon={Ban} color="#FF6B6E" title={t('serverSettings.tabs.bans')} subtitle={t('serverSettings.sub.bans')} />
      <SettingsBody>
        <div className={`overflow-hidden ${SETTINGS_CARD}`}>
          <div className="flex items-center justify-between gap-3 px-4 pt-3 pb-2">
            <p className="text-[11px] font-extrabold uppercase tracking-wider text-text-muted">{t('serverSettings.bans.listTitle')}</p>
            {bans.length > 0 && (
              <label className="flex h-8 w-56 max-w-[50%] items-center gap-2 rounded-lg bg-bg-rail px-2.5 shadow-[inset_0_0_0_1px_#2B2D33] focus-within:shadow-[inset_0_0_0_1.5px_#7667F5]">
                <Search size={14} className="shrink-0 text-text-muted" aria-hidden />
                <input
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                  placeholder={t('serverSettings.bans.search')}
                  aria-label={t('serverSettings.bans.search')}
                  className="min-w-0 flex-1 bg-transparent text-[13px] text-text-primary placeholder:text-text-muted outline-none"
                />
              </label>
            )}
          </div>

          {isLoading ? (
            <p className="border-t border-line py-6 text-center text-sm text-text-muted">{t('common.loading')}</p>
          ) : isError ? (
            <p className="border-t border-line py-6 text-center text-sm text-text-danger">{t('serverSettings.bans.loadFailed')}</p>
          ) : shown.length === 0 ? (
            <p className="border-t border-line py-6 text-center text-sm text-text-muted">
              {t(bans.length === 0 ? 'serverSettings.bans.none' : 'serverSettings.bans.noMatch')}
            </p>
          ) : (
            shown.map((b) => <BanRow key={b.userId} ban={b} onLift={() => setLifting(b)} />)
          )}
        </div>
        <p className="mt-3 text-xs text-text-muted">{t('serverSettings.bans.hint')}</p>
      </SettingsBody>

      {lifting && <ConfirmUnban serverId={serverId} ban={lifting} onClose={() => setLifting(null)} />}
    </>
  )
}

function BanRow({ ban, onLift }: { ban: ServerBan; onLift: () => void }) {
  const { t } = useTranslation()
  const name = ban.displayName ?? ban.username ?? '?'
  const when = new Date(ban.bannedAt).toLocaleDateString(dateLocale(), { day: '2-digit', month: 'short', year: 'numeric' })

  return (
    <div className="flex items-center gap-3 border-t border-line px-4 py-3" data-testid="ban-row">
      <Avatar.Root className="size-9 shrink-0 overflow-hidden rounded-[10px] bg-bg-surface">
        <PersonImage src={ban.avatarUrl ?? undefined} alt="" className="size-full object-cover" />
        <Avatar.Fallback className="flex size-full items-center justify-center bg-brand text-xs font-semibold text-white">
          {name[0]?.toUpperCase()}
        </Avatar.Fallback>
      </Avatar.Root>
      <div className="min-w-0 flex-1">
        <p className="truncate text-sm font-bold text-text-primary">
          {name}
          {ban.username && ban.displayName && <span className="ml-1.5 text-xs font-medium text-text-muted">@{ban.username}</span>}
        </p>
        <p className="truncate text-xs text-text-muted">
          {ban.bannedBy
            ? t('serverSettings.bans.byWhen', { name: ban.bannedBy.displayName, date: when })
            : t('serverSettings.bans.when', { date: when })}
        </p>
        {ban.reason && <p className="mt-0.5 line-clamp-2 text-xs text-text-normal">“{ban.reason}”</p>}
      </div>
      <button
        type="button"
        onClick={onLift}
        className="h-8 shrink-0 rounded-lg bg-bg-surface px-3 text-xs font-bold text-text-normal hover:bg-bg-active hover:text-white transition-colors cursor-pointer"
        aria-label={t('serverSettings.bans.unbanName', { name })}
      >
        {t('serverSettings.bans.unban')}
      </button>
    </div>
  )
}

function ConfirmUnban({ serverId, ban, onClose }: { serverId: string; ban: ServerBan; onClose: () => void }) {
  const { t } = useTranslation()
  const unban = useUnban()
  const name = ban.displayName ?? ban.username ?? '?'

  async function confirm() {
    try {
      await unban.mutateAsync({ serverId, userId: ban.userId })
      toast.success(t('serverSettings.bans.unbanned', { name }))
      onClose()
    } catch (err) {
      toast.error(t('serverSettings.bans.unbanFailed'), translateApiError(err instanceof Error ? err.message : null, i18n.t('common.tryAgainSentence')))
    }
  }

  return (
    <Dialog.Root open onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/60" />
        <Dialog.Content
          aria-describedby={undefined}
          className="fixed z-[70] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(92vw,24rem)] rounded-xl border border-border bg-bg-primary p-5 text-text-primary shadow-2xl outline-none"
        >
          <Dialog.Title className="text-base font-semibold">{t('serverSettings.bans.unbanTitle', { name })}</Dialog.Title>
          <p className="mt-2 text-sm text-text-secondary">{t('serverSettings.bans.unbanBody')}</p>
          <div className="mt-5 flex justify-end gap-2">
            <Dialog.Close className="h-9 rounded-md px-4 text-sm font-medium text-text-normal hover:underline cursor-pointer">
              {t('common.cancel')}
            </Dialog.Close>
            <button
              type="button"
              onClick={confirm}
              disabled={unban.isPending}
              className="h-9 rounded-md bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover cursor-pointer disabled:opacity-60"
            >
              {t('serverSettings.bans.unban')}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
