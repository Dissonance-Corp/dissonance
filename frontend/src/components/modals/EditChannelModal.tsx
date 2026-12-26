/**
 * EditChannelModal — "Editar canal", opened from the channel menu (⋯ or right click) for whoever
 * can manage channels: the name, the topic (shown at the top of the channel), slow mode (text
 * channels) and, at the bottom, deleting the channel. The server's default channel keeps its name and can't be deleted.
 */

import { useState, type ReactNode } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import * as DropdownMenu from '@radix-ui/react-dropdown-menu'
import { Check, ChevronDown, Timer, Trash2, X } from 'lucide-react'
import { SLOWMODE_OPTIONS, slowmodeLabel } from '@/lib/slowmode'
import { useUpdateChannel, type Channel } from '@/hooks/useServers'
import { toast } from '@/stores/toastStore'
import { useTranslation } from 'react-i18next'

const NAME_MAX = 100
const TOPIC_MAX = 1024

const ACCENT: Record<Channel['type'], string> = {
  text: '#7667F5',
  voice: '#35C98A',
  polls: '#F4B942',
}

export function EditChannelModal({
  serverId,
  channel,
  icon,
  open,
  onOpenChange,
  onDelete,
}: {
  serverId: string
  channel: Channel
  /** The channel's icon, as drawn in the channel list. */
  icon: ReactNode
  open: boolean
  onOpenChange: (open: boolean) => void
  onDelete: () => void
}) {
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[80] bg-black/70" />
        <Dialog.Content
          aria-describedby={undefined}
          className="fixed z-[80] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(94vw,24rem)] max-h-[90dvh] overflow-y-auto rounded-[18px] bg-bg-column shadow-[0_0_0_1px_#2B2D33,0_24px_60px_rgba(0,0,0,.5)] outline-none text-text-primary"
          data-testid="edit-channel"
        >
          {/* Mounted only while open, so every opening starts from the saved values. */}
          {open && (
            <EditChannelForm
              serverId={serverId}
              channel={channel}
              icon={icon}
              onClose={() => onOpenChange(false)}
              onDelete={onDelete}
            />
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

function EditChannelForm({
  serverId,
  channel,
  icon,
  onClose,
  onDelete,
}: {
  serverId: string
  channel: Channel
  icon: ReactNode
  onClose: () => void
  onDelete: () => void
}) {
  const { t } = useTranslation()
  const updateChannel = useUpdateChannel()
  const [name, setName] = useState(channel.name)
  const [topic, setTopic] = useState(channel.topic ?? '')
  const [slowmode, setSlowmode] = useState(channel.slowmodeSeconds ?? 0)
  const accent = ACCENT[channel.type] ?? ACCENT.text

  const trimmedName = name.trim()
  const trimmedTopic = topic.trim()
  const nameChanged = !channel.isDefault && trimmedName !== channel.name
  const topicChanged = trimmedTopic !== (channel.topic ?? '').trim()
  const slowmodeChanged = slowmode !== (channel.slowmodeSeconds ?? 0)
  const canSave = trimmedName !== '' && (nameChanged || topicChanged || slowmodeChanged) && !updateChannel.isPending

  async function handleSave(e?: React.FormEvent) {
    e?.preventDefault()
    if (!canSave) return
    const attrs: { name?: string; topic?: string | null; slowmode_seconds?: number } = {}
    if (nameChanged) attrs.name = trimmedName
    if (topicChanged) attrs.topic = trimmedTopic === '' ? null : trimmedTopic
    if (slowmodeChanged) attrs.slowmode_seconds = slowmode
    try {
      await updateChannel.mutateAsync({ serverId, channelId: channel.id, attrs })
      toast.success(t('channel.saved'))
      onClose()
    } catch (err) {
      console.error('Failed to update channel:', err)
      toast.error(t('channel.saveFailed'))
    }
  }

  return (
    <form onSubmit={handleSave}>
      <div
        className="flex items-center gap-2.5 p-4 border-b border-line"
        style={{ background: `radial-gradient(120% 140% at 0% 0%, ${accent}26, transparent 60%)` }}
      >
        <span
          className="flex size-9 shrink-0 items-center justify-center rounded-[11px]"
          style={{ background: `${accent}22`, color: accent }}
        >
          {icon}
        </span>
        <div className="min-w-0 flex-1">
          <Dialog.Title className="text-[15px] font-black leading-tight">{t('channel.edit')}</Dialog.Title>
          <p className="mt-0.5 truncate text-[11.5px] text-text-muted">{t(`channel.kind.${channel.type}`)}</p>
        </div>
        <Dialog.Close asChild>
          <button
            type="button"
            aria-label={t('common.close')}
            className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-bg-primary text-text-secondary hover:text-text-primary cursor-pointer"
          >
            <X size={14} />
          </button>
        </Dialog.Close>
      </div>

      <div className="flex flex-col gap-3.5 p-4">
        <label className="block">
          <span className="mb-1.5 block text-[10px] font-extrabold uppercase tracking-[0.1em] text-text-muted">
            {t('channel.name')}
          </span>
          <span
            className={`flex h-[38px] items-center gap-2 rounded-[10px] bg-bg-rail px-3 shadow-[inset_0_0_0_1px_#2B2D33] focus-within:shadow-[inset_0_0_0_1.5px_#7667F5] ${
              channel.isDefault ? 'opacity-60' : ''
            }`}
          >
            <span className="shrink-0" style={{ color: accent }}>
              {icon}
            </span>
            <input
              value={name}
              onChange={(e) => setName(e.target.value)}
              maxLength={NAME_MAX}
              disabled={channel.isDefault}
              autoFocus={!channel.isDefault}
              className="min-w-0 flex-1 bg-transparent text-[13px] font-bold text-text-primary outline-none disabled:cursor-not-allowed"
              data-testid="edit-channel-name"
            />
          </span>
          {channel.isDefault && <span className="mt-1.5 block text-[10.5px] text-text-muted">{t('channel.defaultName')}</span>}
        </label>

        <label className="block">
          <span className="mb-1.5 block text-[10px] font-extrabold uppercase tracking-[0.1em] text-text-muted">
            {t('channel.topic')}
          </span>
          <textarea
            value={topic}
            onChange={(e) => setTopic(e.target.value)}
            maxLength={TOPIC_MAX}
            rows={3}
            placeholder={t('channel.topicPlaceholder')}
            autoFocus={channel.isDefault}
            className="block w-full resize-none rounded-[10px] bg-bg-rail px-3 py-2.5 text-[12.5px] text-text-normal placeholder:text-text-muted outline-none shadow-[inset_0_0_0_1px_#2B2D33] focus:shadow-[inset_0_0_0_1.5px_#7667F5]"
            data-testid="edit-channel-topic"
          />
          <span className="mt-1.5 block text-[10.5px] text-text-muted">{t('channel.topicHint')}</span>
        </label>

        {channel.type === 'text' && (
          <div>
            <span id="edit-channel-slowmode-label" className="mb-1.5 block text-[10px] font-extrabold uppercase tracking-[0.1em] text-text-muted">
              {t('channel.slowmode')}
            </span>
            {/* Same picker as the welcome channel: the native <select> list can't match the app. */}
            <DropdownMenu.Root modal={false}>
              <DropdownMenu.Trigger asChild>
                <button
                  type="button"
                  aria-labelledby="edit-channel-slowmode-label"
                  className="group flex h-[38px] w-full items-center gap-2 rounded-[10px] bg-bg-rail px-3 text-left shadow-[inset_0_0_0_1px_#2B2D33] outline-none focus-visible:shadow-[inset_0_0_0_1.5px_#7667F5] data-[state=open]:shadow-[inset_0_0_0_1.5px_#7667F5] cursor-pointer"
                  data-testid="edit-channel-slowmode"
                >
                  <Timer size={14} className={`shrink-0 ${slowmode ? 'text-text-primary' : 'text-text-muted'}`} />
                  <span className="min-w-0 flex-1 truncate text-[13px] font-bold text-text-primary">{slowmodeLabel(slowmode)}</span>
                  <ChevronDown size={14} className="shrink-0 text-text-muted transition-transform duration-200 group-data-[state=open]:rotate-180" />
                </button>
              </DropdownMenu.Trigger>
              <DropdownMenu.Portal>
                <DropdownMenu.Content
                  align="start"
                  sideOffset={6}
                  className="z-[90] max-h-64 w-[var(--radix-dropdown-menu-trigger-width)] overflow-y-auto rounded-lg border border-border bg-bg-rail p-1.5 shadow-2xl"
                >
                  <DropdownMenu.RadioGroup value={String(slowmode)} onValueChange={(v) => setSlowmode(Number(v))}>
                    {SLOWMODE_OPTIONS.map((seconds) => (
                      <DropdownMenu.RadioItem
                        key={seconds}
                        value={String(seconds)}
                        className="flex h-8 items-center gap-2.5 rounded-md px-2.5 text-[13px] text-text-secondary outline-none cursor-pointer data-[highlighted]:bg-brand data-[highlighted]:text-white data-[state=checked]:text-text-primary data-[state=checked]:font-medium"
                      >
                        <span className="min-w-0 flex-1 truncate">{slowmodeLabel(seconds)}</span>
                        <DropdownMenu.ItemIndicator>
                          <Check size={14} />
                        </DropdownMenu.ItemIndicator>
                      </DropdownMenu.RadioItem>
                    ))}
                  </DropdownMenu.RadioGroup>
                </DropdownMenu.Content>
              </DropdownMenu.Portal>
            </DropdownMenu.Root>
            <span className="mt-1.5 block text-[10.5px] text-text-muted">{t('channel.slowmodeHint')}</span>
          </div>
        )}

        {!channel.isDefault && (
          <div className="flex items-center justify-between gap-2 rounded-[11px] bg-danger/[0.07] px-3 py-2.5 shadow-[inset_0_0_0_1px_rgba(240,71,71,0.2)]">
            <span className="text-xs font-bold text-text-normal">{t('channel.deleteThis')}</span>
            <button
              type="button"
              onClick={onDelete}
              title={t('serverSettings.channels.delete')}
              aria-label={t('serverSettings.channels.delete')}
              className="flex size-7 shrink-0 items-center justify-center rounded-lg text-text-danger hover:bg-danger hover:text-white focus-visible:bg-danger focus-visible:text-white outline-none transition-colors cursor-pointer"
              data-testid="edit-channel-delete"
            >
              <Trash2 size={14} />
            </button>
          </div>
        )}
      </div>

      <div className="flex gap-2 px-4 pb-4">
        <button
          type="submit"
          disabled={!canSave}
          className="flex h-[38px] flex-1 items-center justify-center rounded-[11px] bg-brand text-[13px] font-extrabold text-white hover:bg-brand-hover transition-colors cursor-pointer disabled:opacity-50 disabled:cursor-default"
        >
          {t(updateChannel.isPending ? 'common.saving' : 'common.save')}
        </button>
        <Dialog.Close asChild>
          <button
            type="button"
            className="flex h-[38px] items-center rounded-[11px] bg-bg-surface px-4 text-[13px] font-extrabold text-text-normal hover:bg-bg-active cursor-pointer"
          >
            {t('common.cancel')}
          </button>
        </Dialog.Close>
      </div>
    </form>
  )
}
