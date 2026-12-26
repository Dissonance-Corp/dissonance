import type { Message } from '@/stores/messagingStore'

/**
 * My last message that can still be edited (Up-arrow in an empty box): one that reached
 * the server (not pending, failed or a temporary copy), not deleted, a normal message.
 */
export function lastEditableMessage(messages: Message[], myId: string | null | undefined): Message | null {
  if (!myId) return null
  const me = myId.toLowerCase()
  for (let i = messages.length - 1; i >= 0; i--) {
    const m = messages[i]
    if (m.authorId.toLowerCase() !== me) continue
    if (m.deleted || m.pending || m.failed || m.id.startsWith('temp-')) continue
    if (m.kind && m.kind !== 'user') continue
    // An encrypted message this browser has no text for: nothing to edit.
    if (m.undecrypted) continue
    return m
  }
  return null
}
