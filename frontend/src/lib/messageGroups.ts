import type { Message } from '@/stores/messagingStore'

/** Messages of one author this close together share one header (as the desktop app). */
export const GROUP_GAP_MS = 7 * 60 * 1000

/**
 * Whether `msg` continues `prev`'s group: same author, within 7 minutes (the caller also
 * starts a new group at each day separator), not after a welcome line (its author is the
 * newcomer, who often writes next) and not a reply (it shows what it answers).
 */
export function continuesGroup(prev: Pick<Message, 'authorId' | 'kind' | 'insertedAt'> | undefined, msg: Pick<Message, 'authorId' | 'kind' | 'insertedAt' | 'replyToId'>): boolean {
  if (!prev || !msg.authorId || prev.authorId !== msg.authorId) return false
  // A welcome, or a line about a group DM, isn't something its "author" wrote.
  if ((prev.kind ?? 'user') !== 'user' || (msg.kind ?? 'user') !== 'user') return false
    if (msg.replyToId) return false
  const gap = new Date(msg.insertedAt).getTime() - new Date(prev.insertedAt).getTime()
  return gap >= 0 && gap < GROUP_GAP_MS
}
