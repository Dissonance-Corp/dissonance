/**
 * End-to-end encryption of a conversation, in its header (docs/e2ee.md): a closed lock
 * once it is on, and before that the way to turn it on. Turning it on cannot be undone,
 * so it asks first, saying in plain words what it protects and what it does not.
 *
 * The closed lock opens the conversation's safety numbers (`SafetyNumbers`).
 *
 * The way to turn it on shows wherever this browser can run encryption, as in the native
 * app (since native 0.11.0, the released apps all read encrypted messages).
 */
import { useEffect, useState } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import { Lock, LockOpen } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { useQueryClient } from '@tanstack/react-query'
import type { Conversation } from '@/hooks/useConversations'
import { explain } from '@/e2ee/dm'
import { e2ee, sawEncrypted, useE2eeStore } from '@/e2ee/session'
import { toast } from '@/stores/toastStore'
import { useAuth } from '@/hooks/useAuth'
import { otherMembers } from '@/lib/groupDm'
import { SafetyNumbers } from './SafetyNumbers'

export function EncryptButton({ conversation }: { conversation: Conversation | undefined }) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const ready = useE2eeStore((s) => s.status === 'ready')
  const [asking, setAsking] = useState(false)
  const [busy, setBusy] = useState(false)
  const [numbersOpen, setNumbersOpen] = useState(false)
  const { currentUser } = useAuth()
  const encrypted = Boolean(conversation?.e2ee)
  // An encrypted conversation on screen: the moment the backup is offered (once).
  useEffect(() => {
    if (encrypted) sawEncrypted()
  }, [encrypted])

  // With someone of another instance it is encrypted from the first message
  // (docs/federation.md 9.1): the app of one of its hub's people turns it on by itself; the
  // others wait for it, with nothing to press.
  const required = Boolean(conversation?.e2eeRequired)
  const hosted = required && !conversation?.hub
  const id = conversation?.id
  useEffect(() => {
    const client = e2ee()
    if (!ready || encrypted || !hosted || !id || !client) return
    let cancelled = false
    client
      .enable(id)
      .then(() => {
        if (!cancelled) void queryClient.invalidateQueries({ queryKey: ['conversations'] })
      })
      .catch(() => undefined)
    return () => {
      cancelled = true
    }
  }, [ready, encrypted, hosted, id, queryClient])

  if (!conversation) return null

  if (conversation.e2ee) {
    return (
      <>
        <button
          type="button"
          onClick={() => setNumbersOpen(true)}
          title={t('e2ee.safety.open')}
          aria-label={t('e2ee.on')}
          data-testid="e2ee-on"
          className="p-1.5 rounded-lg text-text-brand hover:bg-bg-active transition-colors cursor-pointer"
        >
          <Lock size={18} />
        </button>
        <SafetyNumbers
          conversationId={conversation.id}
          others={otherMembers(conversation.members, currentUser?.id)}
          open={numbersOpen}
          onClose={() => setNumbersOpen(false)}
        />
      </>
    )
  }

  if (!ready || required) return null

  async function turnOn() {
    const client = e2ee()
    if (!client || !conversation) return
    setBusy(true)
    try {
      await client.enable(conversation.id)
      toast.success(t('e2ee.enabled'))
      setAsking(false)
      // The conversation now says it is encrypted, here and in the list.
      await queryClient.invalidateQueries({ queryKey: ['conversations'] })
    } catch (error) {
      toast.error(explain(t, error as { code?: string }, conversation.members))
    } finally {
      setBusy(false)
    }
  }

  return (
    <>
      <button
        type="button"
        onClick={() => setAsking(true)}
        title={t('e2ee.turnOn')}
        aria-label={t('e2ee.turnOn')}
        data-testid="e2ee-turn-on"
        className="p-1.5 rounded-lg hover:bg-bg-active text-text-secondary hover:text-text-primary transition-colors cursor-pointer"
      >
        <LockOpen size={18} />
      </button>

      <Dialog.Root open={asking} onOpenChange={(open) => !busy && setAsking(open)}>
        <Dialog.Portal>
          <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/60" />
          <Dialog.Content
            className="fixed z-[70] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(92vw,26rem)] rounded-xl border border-border bg-bg-primary p-5 text-text-primary shadow-2xl outline-none"
            data-testid="e2ee-confirm"
          >
            <Dialog.Title className="flex items-center gap-2 text-base font-semibold">
              <Lock size={17} className="text-text-brand" aria-hidden />
              {t('e2ee.confirm.title')}
            </Dialog.Title>
            <Dialog.Description className="mt-2 text-sm leading-relaxed text-text-secondary">{t('e2ee.confirm.body')}</Dialog.Description>
            <div className="mt-5 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setAsking(false)}
                disabled={busy}
                className="h-9 rounded-lg bg-bg-surface px-4 text-sm font-semibold text-text-primary hover:bg-bg-active cursor-pointer disabled:opacity-60"
              >
                {t('common.cancel')}
              </button>
              <button
                type="button"
                onClick={() => void turnOn()}
                disabled={busy}
                className="h-9 rounded-lg bg-brand px-4 text-sm font-bold text-white hover:opacity-90 cursor-pointer disabled:opacity-60"
              >
                {t('e2ee.confirm.action')}
              </button>
            </div>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </>
  )
}
