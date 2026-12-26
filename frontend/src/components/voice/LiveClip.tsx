import { useEffect, useMemo, useState } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import { Clapperboard, Download, Loader2, Send } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import type { Clip } from '@/hooks/useLiveReplay'
import { clipFileName, sendClip } from '@/lib/clipUpload'
import { useServerDetail } from '@/hooks/useServers'
import { toast } from '@/stores/toastStore'
import { translateApiError } from '@/lib/apiErrors'

/** The clip just taken: watch it, save it, or post it in one of the server's text channels. */
export function ClipDialog({ clip, serverId, onClose }: { clip: Clip; serverId: string | null; onClose: () => void }) {
  const { t } = useTranslation()
  const { data: server } = useServerDetail(serverId)
  const channels = useMemo(
    () => (server?.channels ?? []).filter((c) => c.type === 'text').sort((a, b) => Number(b.isDefault ?? false) - Number(a.isDefault ?? false) || a.position - b.position),
    [server]
  )
  const [channelId, setChannelId] = useState<string>('')
  const [sending, setSending] = useState(false)
  const filename = useMemo(() => clipFileName(clip.name), [clip.name])
  const chosen = channelId || channels[0]?.id || ''

  useEffect(() => () => URL.revokeObjectURL(clip.url), [clip.url])

  async function send() {
    const channel = channels.find((c) => c.id === chosen)
    if (!channel) return
    setSending(true)
    try {
      await sendClip(channel.id, clip.blob, filename, t('call.clipMessage', { name: clip.name }))
      toast.success(t('call.clipSent', { channel: channel.name }))
      onClose()
    } catch (e) {
      toast.error(t('call.clipFailed'), translateApiError(e instanceof Error ? e.message : null, e instanceof Error ? e.message : ''))
    } finally {
      setSending(false)
    }
  }

  return (
    <Dialog.Root open onOpenChange={(o) => !o && !sending && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/60" />
        <Dialog.Content
          aria-describedby={undefined}
          className="fixed z-[70] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(94vw,40rem)] rounded-xl border border-border bg-bg-primary p-5 text-text-primary shadow-2xl outline-none"
          data-testid="clip-dialog"
          onOpenAutoFocus={(e) => e.preventDefault()}
        >
          <Dialog.Title className="flex items-center gap-2 text-base font-semibold">
            <Clapperboard size={17} className="text-brand" aria-hidden />
            {t('call.clipTitle', { name: clip.name })}
            <span className="ml-auto text-xs font-medium text-text-muted tabular-nums">{t('call.clipSeconds', { seconds: Math.round(clip.seconds) })}</span>
          </Dialog.Title>
          <video src={clip.url} controls autoPlay muted className="mt-4 aspect-video w-full rounded-lg bg-black" data-testid="clip-video" />

          <div className="mt-4 flex flex-wrap items-end gap-2">
            <label className="flex min-w-[12rem] flex-1 flex-col gap-1.5">
              <span className="text-[10px] font-extrabold uppercase tracking-[0.1em] text-text-muted">{t('call.clipSendTo')}</span>
              <select
                id="clip-channel"
                value={chosen}
                onChange={(e) => setChannelId(e.target.value)}
                disabled={channels.length === 0 || sending}
                className="h-9 rounded-md border border-border bg-bg-surface px-2 text-sm text-text-normal outline-none focus:border-brand"
              >
                {channels.map((c) => (
                  <option key={c.id} value={c.id}>
                    #{c.name}
                  </option>
                ))}
              </select>
            </label>
            <button
              type="button"
              onClick={send}
              disabled={!chosen || sending}
              className="flex h-9 items-center gap-2 rounded-md bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover cursor-pointer disabled:opacity-60"
              data-testid="clip-send"
            >
              {sending ? <Loader2 size={15} className="animate-spin" /> : <Send size={15} />}
              {t('call.clipSend')}
            </button>
            <a
              href={clip.url}
              download={filename}
              className="flex h-9 items-center gap-2 rounded-md bg-bg-surface px-4 text-sm font-semibold text-text-normal hover:bg-bg-active"
              data-testid="clip-download"
            >
              <Download size={15} />
              {t('call.clipDownload')}
            </a>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
