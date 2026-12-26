/**
 * Safety numbers of an encrypted conversation (docs/e2ee.md §6): for each other person, the
 * 60 digits the two of them compare, in person or over another channel, and the way to say
 * they matched. Opened from the lock in the conversation's header. The native app has the
 * same screen (`desktop-native/crates/dissonance/src/views/safety.rs`).
 */
import { useCallback, useEffect, useState } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import { ShieldCheck, ShieldAlert, Shield, X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import type { ConversationMember } from '@/hooks/useConversations'
import { explain, groupedDigits, personOf } from '@/e2ee/dm'
import { e2ee } from '@/e2ee/session'
import type { Trust } from '@/e2ee/protocol'
import { toast } from '@/stores/toastStore'

interface Entry {
  user: string
  name: string
  /** None when their devices are not in the conversation's group (yet). */
  digits: string | null
  trust: Trust
  /** The number comes from their account key: it covers all their devices. */
  account: boolean
}

export function SafetyNumbers({
  conversationId,
  others,
  open,
  onClose,
}: {
  conversationId: string
  /** The people of the conversation other than me. */
  others: ConversationMember[]
  open: boolean
  onClose: () => void
}) {
  const { t } = useTranslation()
  const [entries, setEntries] = useState<Entry[] | null>(null)
  const [busy, setBusy] = useState<string | null>(null)

  const load = useCallback(async () => {
    const client = e2ee()
    if (!client) return setEntries([])
    // Caught up first, and the group compared with the server's device list (a device
    // that left is removed), so the number is of the devices that are really there.
    await client.check(conversationId).catch(() => undefined)
    const loaded = await Promise.all(
      others.map(async (person) => {
        // The engine knows them as the conversation names them (docs/federation.md 9.3).
        const name = person.person ?? person.id
        return {
          user: person.id,
          name: person.displayName,
          digits: await client.safetyNumber(conversationId, name).then(
            (n) => n.digits,
            () => null
          ),
          trust: await client.trust(conversationId, name).catch(() => 'unverified' as const),
          account: await client.hasAccountKey(name).catch(() => false),
        }
      })
    )
    setEntries(loaded)
  }, [conversationId, others])

  useEffect(() => {
    if (open) void load()
    else setEntries(null)
  }, [open, load])

  async function mark(entry: Entry, verified: boolean) {
    const client = e2ee()
    if (!client) return
    setBusy(entry.user)
    try {
      const name = personOf(others, entry.user)
      if (verified) await client.verify(conversationId, name)
      else await client.unverify(name)
      await load()
    } catch (error) {
      toast.error(explain(t, error as { code?: string }, others))
    } finally {
      setBusy(null)
    }
  }

  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/60" />
        <Dialog.Content
          className="fixed z-[70] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(92vw,28rem)] max-h-[90dvh] overflow-y-auto rounded-xl border border-border bg-bg-primary p-5 text-text-primary shadow-2xl outline-none"
          data-testid="safety-numbers"
        >
          <div className="flex items-start justify-between gap-3">
            <Dialog.Title className="flex items-center gap-2 text-base font-semibold">
              <ShieldCheck size={17} className="text-text-brand" aria-hidden />
              {t('e2ee.safety.title')}
            </Dialog.Title>
            <Dialog.Close className="p-1 rounded-md text-text-muted hover:text-text-primary hover:bg-bg-active cursor-pointer" aria-label={t('common.close')}>
              <X size={16} />
            </Dialog.Close>
          </div>
          <Dialog.Description className="mt-2 text-sm leading-relaxed text-text-secondary">{t('e2ee.safety.body')}</Dialog.Description>

          <div className="mt-4 space-y-3">
            {entries === null && <p className="text-sm text-text-muted">{t('common.loading')}</p>}
            {entries?.map((entry) => {
              const [Icon, label, color] =
                entry.trust === 'verified'
                  ? [ShieldCheck, t('e2ee.safety.verified'), 'text-text-success']
                  : entry.trust === 'changed'
                    ? [ShieldAlert, t('e2ee.safety.changed'), 'text-text-warning']
                    : [Shield, t('e2ee.safety.unverified'), 'text-text-muted']
              return (
                <section key={entry.user} className="rounded-lg border border-border bg-bg-surface p-4" data-testid="safety-entry">
                  <div className="flex items-center justify-between gap-3">
                    <span className="truncate text-sm font-bold">{entry.name}</span>
                    <span className={`flex shrink-0 items-center gap-1 text-xs ${color}`} data-testid="safety-trust" data-trust={entry.trust}>
                      <Icon size={13} aria-hidden />
                      {label}
                    </span>
                  </div>
                  {entry.digits ? (
                    <>
                      <p className="mt-1 text-xs text-text-muted" data-testid="safety-covers" data-account={entry.account}>
                        {t(entry.account ? 'e2ee.safety.accountKey' : 'e2ee.safety.devices', { name: entry.name })}
                      </p>
                      <div className="mt-3 font-mono text-lg leading-7 tracking-wide whitespace-pre" data-testid="safety-digits" data-digits={entry.digits}>
                        {groupedDigits(entry.digits).map((line) => (
                          <div key={line}>{line}</div>
                        ))}
                      </div>
                      <button
                        type="button"
                        disabled={busy === entry.user}
                        onClick={() => void mark(entry, entry.trust !== 'verified')}
                        className={`mt-3 h-8 rounded-lg px-3 text-sm font-bold cursor-pointer disabled:opacity-60 ${
                          entry.trust === 'verified'
                            ? 'border border-border text-text-primary hover:bg-bg-active'
                            : 'bg-brand text-white hover:opacity-90'
                        }`}
                      >
                        {t(entry.trust === 'verified' ? 'e2ee.safety.unverify' : 'e2ee.safety.verify')}
                      </button>
                    </>
                  ) : (
                    <p className="mt-2 text-xs text-text-muted">{t('e2ee.safety.unavailable')}</p>
                  )}
                </section>
              )
            })}
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
