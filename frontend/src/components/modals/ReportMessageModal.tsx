/**
 * Reporting someone else's direct message to the Dissonance team. The team doesn't read
 * DMs: the report sends a copy of this message and the ones before it (backend
 * `Dissonance.Reports`), which shows up in the admin panel's "Denúncias" tab.
 */

import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import * as Dialog from '@radix-ui/react-dialog'
import { Flag, Loader2 } from 'lucide-react'
import type { Message } from '@/stores/messagingStore'
import { encryptedTexts, reportDmMessage, REPORT_REASON_MAX } from '@/lib/reports'
import { useMessagingStore } from '@/stores/messagingStore'
import { toast } from '@/stores/toastStore'

interface Props {
  conversationId: string
  /** The message being reported; null closes the modal. */
  message: Message | null
  onClose: () => void
}

export function ReportMessageModal({ conversationId, message, onClose }: Props) {
  const { t } = useTranslation()
  const [reason, setReason] = useState('')
  const [sending, setSending] = useState(false)

  function close() {
    if (sending) return
    setReason('')
    onClose()
  }

  async function send() {
    if (!message || sending) return
    setSending(true)
    // Encrypted messages: the server has no text; this app sends what it read.
    const texts = encryptedTexts(useMessagingStore.getState().messages[conversationId] ?? [], message.id)
    const result = await reportDmMessage(conversationId, message.id, reason, texts)
    setSending(false)
    if (result.ok) {
      toast.success(t('report.sent'), t('report.sentHint'))
      setReason('')
      onClose()
    } else {
      toast.error(t('report.failed'))
    }
  }

  const encrypted = Boolean(message?.encrypted)

  const preview =
    message?.content?.includes('[POLL:')
      ? t('chat.pollTag')
      : message?.content || (message?.attachments?.length ? t('chat.attachmentTag') : `[${t('chat.message')}]`)

  return (
    <Dialog.Root open={!!message} onOpenChange={(open) => !open && close()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 bg-black/75 backdrop-blur-xs z-50 animate-in fade-in duration-150" />
        <Dialog.Content
          data-testid="report-modal"
          className="fixed top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-[calc(100%-32px)] max-w-md bg-bg-surface text-text-primary rounded-2xl border border-border p-5 shadow-2xl z-50 focus:outline-none animate-in fade-in zoom-in-95 duration-150"
        >
          <div className="flex items-center gap-2.5">
            <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-danger/15 text-danger">
              <Flag size={16} />
            </span>
            <Dialog.Title className="text-base font-bold text-text-primary">{t('report.title')}</Dialog.Title>
          </div>
          <Dialog.Description className="text-xs text-text-secondary mt-3 leading-relaxed">
            {t('report.description', { name: message?.authorName ?? '' })}
          </Dialog.Description>

          <div className="mt-3 p-3 rounded-xl bg-bg-primary border border-border/50 text-xs">
            <div className="font-semibold text-text-primary">{message?.authorName}</div>
            <div className="mt-0.5 text-text-muted line-clamp-3 break-words">{preview}</div>
          </div>

          {encrypted && (
            <p className="mt-3 text-xs text-text-secondary leading-relaxed" data-testid="report-encrypted-note">
              {t('report.encryptedNote')}
            </p>
          )}

          <label htmlFor="report-reason" className="mt-4 block text-[11px] font-bold uppercase tracking-wider text-text-muted">
            {t('report.reasonLabel')}
          </label>
          <textarea
            id="report-reason"
            value={reason}
            onChange={(e) => setReason(e.target.value.slice(0, REPORT_REASON_MAX))}
            placeholder={t('report.reasonPlaceholder')}
            rows={3}
            className="mt-1.5 w-full resize-none rounded-xl bg-bg-primary border border-border/50 focus:border-brand outline-none px-3 py-2 text-sm text-text-primary placeholder-text-muted"
          />
          <div className="mt-1 text-right text-[11px] tabular-nums text-text-muted">
            {reason.length}/{REPORT_REASON_MAX}
          </div>

          <div className="mt-4 flex items-center justify-end gap-2.5">
            <button
              type="button"
              onClick={close}
              className="px-4 py-2 rounded-xl text-xs font-semibold text-text-secondary hover:text-white hover:bg-bg-hover transition-colors cursor-pointer"
            >
              {t('common.cancel')}
            </button>
            <button
              type="button"
              onClick={() => void send()}
              disabled={sending}
              className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl text-xs font-bold bg-danger hover:bg-danger-hover text-white transition-colors cursor-pointer shadow-md disabled:opacity-60 disabled:cursor-default"
            >
              {sending && <Loader2 size={13} className="animate-spin" />}
              {t('report.send')}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
