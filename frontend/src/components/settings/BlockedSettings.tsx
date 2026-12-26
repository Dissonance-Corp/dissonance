/**
 * Configurações → Bloqueados: who I blocked, with Desbloquear. Unblocking doesn't
 * bring a friendship back.
 */

import { Ban } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { SettingsBody, SettingsHeader, SETTINGS_CARD } from '@/components/settings/SettingsPage'
import { useBlocks, useToggleBlock, type BlockedUser } from '@/hooks/useBlocks'
import { timeAgo } from '@/lib/datetime'

const BLOCKED_COLOR = '#F23F43'

export function BlockedSettings() {
  const { t } = useTranslation()
  const blocks = useBlocks()
  const list = blocks.data ?? []

  return (
    <>
      <SettingsHeader icon={Ban} color={BLOCKED_COLOR} title={t('settings.tabs.blocked')} subtitle={t('blocked.subtitle')} />
      <SettingsBody>
        {blocks.isLoading && <p className="text-sm text-text-muted">{t('common.loading')}</p>}
        {blocks.isSuccess &&
          (list.length > 0 ? (
            <ul className={`divide-y divide-line ${SETTINGS_CARD}`}>
              {list.map((b) => (
                <BlockedRow key={b.userId} user={b} />
              ))}
            </ul>
          ) : (
            <p className={`px-4 py-6 text-center text-sm text-text-muted ${SETTINGS_CARD}`}>{t('blocked.none')}</p>
          ))}
      </SettingsBody>
    </>
  )
}

function BlockedRow({ user }: { user: BlockedUser }) {
  const { t } = useTranslation()
  const { toggle, pending } = useToggleBlock(user.userId, user.displayName)
  return (
    <li className="flex items-center gap-3 px-4 py-3" data-testid="blocked-row">
      {user.avatarUrl ? (
        <img src={user.avatarUrl} alt="" className="size-10 shrink-0 rounded-full object-cover" />
      ) : (
        <span className="flex size-10 shrink-0 items-center justify-center rounded-full bg-brand font-bold text-white">
          {user.displayName[0]?.toUpperCase()}
        </span>
      )}
      <span className="min-w-0 flex-1">
        <span className="block truncate text-sm font-bold text-text-primary">{user.displayName}</span>
        <span className="block text-xs text-text-muted">
          {user.username ? `@${user.username} · ` : ''}
          {t('blocked.since', { time: timeAgo(user.blockedAt) })}
        </span>
      </span>
      <button
        type="button"
        onClick={() => void toggle()}
        disabled={pending}
        className="h-8 shrink-0 rounded-lg bg-bg-surface px-3 text-sm font-semibold text-text-primary hover:bg-bg-active cursor-pointer disabled:opacity-60"
      >
        {t('block.undo')}
      </button>
    </li>
  )
}
