/**
 * Where the red "NEW" line goes in a channel (as the native client does): above the first
 * message after the one I had last read when I opened the channel.
 *
 * - `{ after: id }` — after that message;
 * - `'top'` — my last read message is older than the loaded page: all of it is new;
 * - `null` — I'm caught up, or never read this channel (no marker from the server).
 *
 * It is decided once per visit (MessageList), so messages arriving while I read don't move it.
 */
export type DividerAt = { after: string } | 'top' | null

export function dividerPosition(messageIds: string[], lastRead: string | null): DividerAt {
  if (!lastRead || messageIds.length === 0) return null
  const i = messageIds.indexOf(lastRead)
  if (i < 0) return 'top'
  return i + 1 < messageIds.length ? { after: lastRead } : null
}

/** Whether the line goes right above `messageId` (`previousId` is the message before it). */
export function dividerBefore(at: DividerAt, messageId: string, previousId: string | undefined): boolean {
  if (at === 'top') return previousId === undefined
  return at !== null && previousId === at.after && messageId !== at.after
}
