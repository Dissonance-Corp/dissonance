import type { Conversation, ConversationRecipient } from '@/hooks/useConversations'

/** How many people the rail shows under the servers. */
export const RAIL_DMS = 4

/**
 * The one-to-one conversations of the last people who sent me a message, newest first. What I
 * send doesn't move anyone.
 */
export function recentSenders(conversations: Conversation[], limit = RAIL_DMS) {
  return conversations
    .filter((c): c is Conversation & { recipient: ConversationRecipient; lastReceivedAt: string } =>
      Boolean(c.kind !== 'group' && c.recipient && c.lastReceivedAt)
    )
    .sort((a, b) => Date.parse(b.lastReceivedAt) - Date.parse(a.lastReceivedAt))
    .slice(0, limit)
}
