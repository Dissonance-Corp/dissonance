import i18n from '@/i18n'
import { toast } from '@/stores/toastStore'
import { useMessagingStore } from '@/stores/messagingStore'
import { useComposerStore } from '@/stores/composerStore'
import { timeoutEndLabel } from '@/lib/timeouts'

/**
 * The server refuses a socket push that goes over a per-user limit or a channel's slow
 * mode (backend `Dissonance.RateLimit`) with `{reason, retry_after}`. Nothing was saved.
 */
export interface Refusal {
  reason: 'rate_limited' | 'slowmode' | 'timed_out'
  /** Seconds until the next try is let through. */
  retryAfter: number
  /** `timed_out`: when the timeout ends. */
  until?: Date
}

/** The refusal in a push's error reply, or `null` for any other error. */
export function refusalOf(err: unknown): Refusal | null {
  if (!err || typeof err !== 'object') return null
  const { reason, retry_after: retryAfter, until } = err as { reason?: unknown; retry_after?: unknown; until?: unknown }
  if (reason === 'timed_out') {
    const end = typeof until === 'string' ? new Date(until) : null
    const valid = end && !Number.isNaN(end.getTime()) ? end : undefined
    return { reason, retryAfter: valid ? Math.max(1, Math.ceil((valid.getTime() - Date.now()) / 1000)) : 1, until: valid }
  }
  if (reason !== 'rate_limited' && reason !== 'slowmode') return null
  const seconds = typeof retryAfter === 'number' && retryAfter > 0 ? Math.ceil(retryAfter) : 1
  return { reason, retryAfter: seconds }
}

// Someone hammering Enter would get one toast per refused push: one per reason is enough.
const lastShown: Partial<Record<Refusal['reason'], number>> = {}
const QUIET_MS = 2000

export function toastRefusal(refusal: Refusal) {
  const now = Date.now()
  if (now - (lastShown[refusal.reason] ?? 0) < QUIET_MS) return
  lastShown[refusal.reason] = now

  if (refusal.reason === 'timed_out') {
    toast.warning(
      i18n.t('chat.timedOutTitle'),
      refusal.until ? i18n.t('chat.timedOutUntil', { time: timeoutEndLabel(refusal.until) }) : undefined
    )
  } else if (refusal.reason === 'slowmode') {
    toast.warning(i18n.t('chat.slowmodeTitle'), i18n.t('chat.slowmodeWait', { seconds: refusal.retryAfter }))
  } else {
    toast.warning(i18n.t('chat.rateLimitedTitle'), i18n.t('chat.rateLimitedWait', { seconds: refusal.retryAfter }))
  }
}

/** For pushes whose only failure worth telling is going too fast (edits, reactions). */
export function toastIfRefused(err: unknown) {
  const refusal = refusalOf(err)
  if (refusal) toastRefusal(refusal)
}

/** Why the server refused a push (`{reason}`), when it said. */
function reasonOf(err: unknown): string | null {
  const reason = err && typeof err === 'object' ? (err as { reason?: unknown }).reason : null
  return typeof reason === 'string' ? reason : null
}

/**
 * A `new_message` push came back with an error. A refusal for going too fast drops the
 * optimistic message and gives its text back to the composer of `key` (channel or
 * conversation id), so nothing is retyped; with uploaded files it stays as a failed
 * message instead. Any other error marks the message as failed; when the two are no longer
 * friends, it also says so.
 */
export function onSendRejected(key: string, tempId: string, content: string, err: unknown, withFiles = false) {
  const store = useMessagingStore.getState()
  const refusal = refusalOf(err)

  if (refusal && !withFiles) {
    store.removeMessage(key, tempId)
    useComposerStore.getState().giveBack(key, content)
  } else {
    store.failMessage(key, tempId)
  }

  if (refusal) toastRefusal(refusal)
  else if (reasonOf(err) === 'not_friends') toast.error(i18n.t('apiError.notFriends'))
}
