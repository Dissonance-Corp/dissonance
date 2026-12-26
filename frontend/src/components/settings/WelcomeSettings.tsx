/**
 * "Boas-vindas" section of the server settings: which text channel receives the
 * automatic welcome message when someone joins. Owner or "Gerenciar canais".
 */

import * as DropdownMenu from '@radix-ui/react-dropdown-menu'
import { Hash, ChevronDown, Check, Smile } from 'lucide-react'
import { useChannels, useUpdateServer, type ServerDetail } from '@/hooks/useServers'
import { SettingsBody, SettingsHeader, SETTINGS_CARD } from '@/components/settings/SettingsPage'
import { translateApiError } from '@/lib/apiErrors'
import { toast } from '@/stores/toastStore'
import { useTranslation } from 'react-i18next'

export function WelcomeSettings({ serverId, server }: { serverId: string; server: ServerDetail }) {
  const { t } = useTranslation()
  const { data: categories = [] } = useChannels(serverId)
  const updateServer = useUpdateServer()
  const textChannels = categories.flatMap((c) => c.channels).filter((ch) => ch.type === 'text')
  const geral = textChannels.find((ch) => ch.isDefault)
  // A deleted channel is cleared by the backend; until then, show what actually receives the welcome.
  const current = textChannels.find((ch) => ch.id === server.welcomeChannelId) ?? geral ?? textChannels[0]

  async function choose(channelId: string) {
    try {
      // Picking "geral" stores null, so the welcome keeps following "geral".
      await updateServer.mutateAsync({
        serverId,
        attrs: { welcome_channel_id: channelId === geral?.id ? null : channelId },
      })
      const name = textChannels.find((ch) => ch.id === channelId)?.name
      toast.success(t('serverSettings.welcome.saved'), name ? t('serverSettings.welcome.savedTo', { channel: name }) : undefined)
    } catch (err) {
      toast.error(
        t('common.saveFailed'),
        translateApiError(err instanceof Error ? err.message : null, t('common.tryAgainSentence'))
      )
    }
  }

  return (
    <>
      <SettingsHeader icon={Smile} color="#35C98A" title={t('serverSettings.tabs.welcome')} subtitle={t('serverSettings.sub.welcome')} />
      <SettingsBody>
      <div className={`p-4 ${SETTINGS_CARD}`}>
      <p id="welcome-channel-label" className="text-sm font-extrabold text-text-primary">
        {t('serverSettings.welcome.channel')}
      </p>
      <p className="mt-0.5 text-xs text-text-muted">
        {t('serverSettings.welcome.channelHint')}
      </p>
      {/* Custom picker: the native <select> list cannot be styled to match the app. */}
      <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild>
          <button
            type="button"
            aria-labelledby="welcome-channel-label"
            disabled={updateServer.isPending || textChannels.length === 0}
            className="group mt-3 flex h-11 w-full items-center gap-2.5 rounded-lg border border-line bg-bg-rail px-3 text-left text-sm text-text-primary outline-none transition-colors hover:border-border focus-visible:border-brand data-[state=open]:border-brand cursor-pointer disabled:cursor-wait disabled:opacity-60"
          >
            <Hash size={18} className="shrink-0 text-text-muted" />
            <span className="min-w-0 flex-1 truncate font-medium">{current?.name ?? t('serverSettings.welcome.noTextChannel')}</span>
            {current?.isDefault && <DefaultBadge />}
            <ChevronDown
              size={16}
              className="shrink-0 text-text-muted transition-transform duration-200 group-data-[state=open]:rotate-180"
            />
          </button>
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content
            align="start"
            sideOffset={6}
            className="z-[60] max-h-72 w-[var(--radix-dropdown-menu-trigger-width)] overflow-y-auto rounded-lg border border-border bg-bg-rail p-1.5 shadow-2xl"
          >
            <DropdownMenu.RadioGroup value={current?.id} onValueChange={choose}>
              {textChannels.map((ch) => (
                <DropdownMenu.RadioItem
                  key={ch.id}
                  value={ch.id}
                  className="flex h-9 items-center gap-2.5 rounded-md px-2.5 text-sm text-text-secondary outline-none cursor-pointer data-[highlighted]:bg-brand data-[highlighted]:text-white data-[state=checked]:text-text-primary data-[state=checked]:font-medium"
                >
                  <Hash size={16} className="shrink-0 opacity-70" />
                  <span className="min-w-0 flex-1 truncate">{ch.name}</span>
                  {ch.isDefault && <DefaultBadge />}
                  <DropdownMenu.ItemIndicator>
                    <Check size={16} />
                  </DropdownMenu.ItemIndicator>
                </DropdownMenu.RadioItem>
              ))}
            </DropdownMenu.RadioGroup>
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>
      </div>

      {/* What the greeting looks like in the channel (same frame as MessageItem's WelcomeMessage). */}
      <div className={`mt-3 p-4 ${SETTINGS_CARD}`}>
        <p className="text-[11px] font-extrabold uppercase tracking-wider text-text-muted">{t('serverSettings.welcome.preview')}</p>
        <div className="mt-2.5 flex items-center gap-3 rounded-lg border border-brand/30 bg-brand/[0.08] px-3 py-2">
          <span className="text-lg shrink-0" aria-hidden="true">👋</span>
          <p className="min-w-0 flex-1 text-sm text-text-primary">
            {/* The sample mention is highlighted: the sentence is split around it. */}
            {t('serverSettings.welcome.message', { server: server.name, user: '\u0000' })
              .split('\u0000')
              .flatMap((part, i) => (i === 0 ? [part] : [<span key={i} className="font-semibold text-text-brand">{t('serverSettings.welcome.sampleUser')}</span>, part]))}
          </p>
        </div>
      </div>

      <p className="mt-3 text-xs text-text-muted">
        {t('serverSettings.welcome.fallback', { channel: geral?.name ?? 'geral' })}
      </p>
      </SettingsBody>
    </>
  )
}

function DefaultBadge() {
  const { t } = useTranslation()
  return (
    <span className="shrink-0 rounded bg-bg-surface px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-text-secondary">
      {t('common.default')}
    </span>
  )
}
