/**
 * Zustand store for real-time messaging state.
 *
 * Stores messages per channel, unread counts, and typing indicators.
 */

import type { CallLineMeta } from '@/lib/dmCall'
import { create } from 'zustand'

export interface Reaction {
  emoji: string
  count: number
  userIds: string[]
}

export interface Attachment {
  id: string
  url: string
  filename: string
  size: number
  contentType: string
  width?: number | null
  height?: number | null
  progress?: number
  /** A clip of a live: deleted from the server after this (ISO time). */
  expiresAt?: string | null
  /**
   * A file of an end-to-end encrypted message (docs/e2ee.md §7): `url` is its encrypted
   * bytes, and this is what opens them. Filled in from what this browser decrypted.
   */
  sealed?: { key: Uint8Array; sha256: Uint8Array }
}

import type { GroupLineKind, GroupLineMeta } from '@/lib/groupDm'
import type { E2eeLineKind } from '@/e2ee/dm'

export interface Message {
  id: string
  content: string
  channelId: string
  authorId: string
  authorName: string | null
  authorAvatar: string | null
  /** The author's instance when they are a guest from another one (docs/federation.md 7.4). */
  authorHome?: string | null
  replyToId: string | null
  editedAt: string | null
  deleted: boolean
  pinned?: boolean
  /**
   * "welcome" = automatic greeting posted by the server when someone joins. The rest are
   * lines a group DM gets about itself (`lib/groupDm`), with `meta` saying who or what, and
   * "call", what a call between two friends left (`lib/dmCall`), and lines about the
   * devices of an encrypted conversation (`e2ee/dm`).
   */
  kind?: 'user' | 'welcome' | 'call' | GroupLineKind | E2eeLineKind
  meta?: GroupLineMeta & CallLineMeta
  reactions: Reaction[]
  attachments?: Attachment[]
  insertedAt: string
  /**
   * End-to-end encrypted (docs/e2ee.md): the server's copy has no text, and `content` is
   * what this browser decrypted, or, with `undecrypted`, a note saying why it has none.
   */
  encrypted?: boolean
  undecrypted?: boolean
  /** Optimistic: true while waiting for server ack */
  pending?: boolean
  /** Optimistic: true if send failed */
  failed?: boolean
  /** Link previews the server built after saving (`message_embeds`); none until then. */
  embeds?: LinkEmbed[]
  /** Its image links through this server (`LinkPreviews.image_links`): as written → address here. */
  images?: Record<string, string>
  /** The thread started from this message, or none. */
  thread?: ThreadSummary | null
}

/** A thread's summary (backend Dissonance.Threads). A thread is a channel: `id` is its channel id. */
export interface ThreadSummary {
  id: string
  name: string
  parentChannelId: string
  parentMessageId: string
  starterId: string | null
  messageCount: number
  lastMessageAt: string | null
  archived: boolean
  /** Only on `GET /api/threads/:id` and the routes that change one. */
  following?: boolean
}

/** A link preview card (backend Dissonance.LinkPreviews). `image` is our own route. */
export interface LinkEmbed {
  url: string
  title?: string | null
  description?: string | null
  siteName?: string | null
  image?: string | null
}

export interface TypingUser {
  userId: string
  displayName: string
}

interface MessagingState {
  /** messages[channelId] = Message[] sorted oldest→newest */
  messages: Record<string, Message[]>
  /** unread[channelId or conversationId] = number of unread messages */
  unread: Record<string, number>
  /** channelToServer[channelId] = serverId */
  channelToServer: Record<string, string>
  /** dmConversations[conversationId] = true */
  dmConversations: Record<string, boolean>
  /** lastReadMessageId[channelId] */
  lastReadMessageId: Record<string, string | null>
  /**
   * The last read message as the server sent it when the channel was joined: the "NEW"
   * line's anchor. Unlike `lastReadMessageId`, reading doesn't move it; absent until the join.
   */
  unreadAnchor: Record<string, string | null>
  /** typing[channelId] = array of typing users */
  typing: Record<string, TypingUser[]>
  /** whether we are loading older messages for a channel */
  loadingMore: Record<string, boolean>
  /** whether there are older messages to load */
  hasMore: Record<string, boolean>
  /** the history ends where it does because of the server's plan (docs/hosting-plans.md) */
  olderHidden: Record<string, boolean>

  // --- actions ---
  setMessages: (channelId: string, messages: Message[]) => void
  prependMessages: (channelId: string, messages: Message[]) => void
  appendMessage: (channelId: string, message: Message) => void
  updateMessage: (channelId: string, messageId: string, patch: Partial<Message>) => void
  removeMessage: (channelId: string, messageId: string) => void

  registerChannel: (channelId: string, serverId: string) => void
  registerDm: (conversationId: string) => void
  getServerUnread: (serverId: string) => number
  getTotalDmUnread: () => number

  setUnread: (channelId: string, count: number) => void
  incrementUnread: (channelId: string, serverId?: string) => void
  clearUnread: (channelId: string) => void

  setLastRead: (channelId: string, messageId: string | null) => void
  /** `undefined` forgets it (the channel is being opened again). */
  setUnreadAnchor: (channelId: string, messageId: string | null | undefined) => void

  setTyping: (channelId: string, userId: string, displayName: string, isTyping: boolean) => void
  clearTyping: (channelId: string) => void

  setLoadingMore: (channelId: string, value: boolean) => void
  setHasMore: (channelId: string, value: boolean) => void
  setOlderHidden: (channelId: string, value: boolean) => void

  /** Replace a pending message (by its temp id) with the confirmed one */
  confirmMessage: (channelId: string, tempId: string, confirmed: Message) => void
  /** Mark a pending message as failed */
  failMessage: (channelId: string, tempId: string) => void
}

export const useMessagingStore = create<MessagingState>((set, get) => ({
  messages: {},
  unread: {},
  channelToServer: {},
  dmConversations: {},
  lastReadMessageId: {},
  unreadAnchor: {},
  typing: {},
  loadingMore: {},
  hasMore: {},
  olderHidden: {},

  registerChannel: (channelId, serverId) =>
    set((s) => ({
      channelToServer: { ...s.channelToServer, [channelId]: serverId },
    })),

  registerDm: (conversationId) =>
    set((s) => ({
      dmConversations: { ...s.dmConversations, [conversationId]: true },
    })),

  getServerUnread: (serverId) => {
    const { unread, channelToServer } = get()
    let count = 0
    for (const [chId, unreadCount] of Object.entries(unread)) {
      if (channelToServer[chId] === serverId) {
        count += unreadCount
      }
    }
    return count
  },

  getTotalDmUnread: () => {
    const { unread, channelToServer } = get()
    let count = 0
    for (const [id, unreadCount] of Object.entries(unread)) {
      // If not belonging to any server, it's a DM conversation
      if (!channelToServer[id]) {
        count += unreadCount
      }
    }
    return count
  },

  // The history replaces the list, but what was sent or arrived while it was loading stays:
  // messages not in it and not older than its newest (pending, failed or real-time ones).
  // Without this, a message sent right after opening a channel vanished until a reload.
  setMessages: (channelId, messages) =>
    set((s) => {
      const ids = new Set(messages.map((m) => m.id))
      const newest = messages.length ? Date.parse(messages[messages.length - 1].insertedAt) : -Infinity
      const kept = (s.messages[channelId] ?? []).filter(
        (m) => !ids.has(m.id) && (m.pending || m.failed || Date.parse(m.insertedAt) >= newest)
      )
      return { messages: { ...s.messages, [channelId]: [...messages, ...kept] } }
    }),

  prependMessages: (channelId, older) =>
    set((s) => ({
      messages: {
        ...s.messages,
        [channelId]: [...older, ...(s.messages[channelId] ?? [])],
      },
    })),

  appendMessage: (channelId, message) =>
    set((s) => {
      const current = s.messages[channelId] ?? []

      if (!message.pending) {
        // 1. If already in list with same id, update in place
        const existingById = current.findIndex((m) => m.id === message.id)
        if (existingById !== -1) {
          const updated = [...current]
          updated[existingById] = { ...current[existingById], ...message, pending: false }
          return { messages: { ...s.messages, [channelId]: updated } }
        }

        // 2. Replace matching pending optimistic message from the same author
        const msgContent = (message.content ?? '').trim()
        const pendingIdx = current.findIndex((m) => {
          if (!m.pending || m.authorId !== message.authorId) return false
          const mContent = (m.content ?? '').trim()
          if (mContent === msgContent) return true
          if ((m.attachments?.length ?? 0) > 0 && (message.attachments?.length ?? 0) > 0) return true
          return false
        })

        if (pendingIdx !== -1) {
          const updated = [...current]
          updated[pendingIdx] = { ...message, pending: false }
          return { messages: { ...s.messages, [channelId]: updated } }
        }
      } else {
        // Avoid duplicate temp messages
        if (current.some((m) => m.id === message.id)) {
          return s
        }
      }

      return {
        messages: {
          ...s.messages,
          [channelId]: [...current, message],
        },
      }
    }),

  updateMessage: (channelId, messageId, patch) =>
    set((s) => ({
      messages: {
        ...s.messages,
        [channelId]: (s.messages[channelId] ?? []).map((m) =>
          m.id === messageId ? { ...m, ...patch } : m
        ),
      },
    })),

  removeMessage: (channelId, messageId) =>
    set((s) => ({
      messages: {
        ...s.messages,
        [channelId]: (s.messages[channelId] ?? []).filter((m) => m.id !== messageId),
      },
    })),

  setUnread: (channelId, count) =>
    set((s) => ({ unread: { ...s.unread, [channelId]: count } })),

  incrementUnread: (channelId, serverId) =>
    set((s) => {
      const channelToServer = serverId
        ? { ...s.channelToServer, [channelId]: serverId }
        : s.channelToServer
      return {
        channelToServer,
        unread: { ...s.unread, [channelId]: (s.unread[channelId] ?? 0) + 1 },
      }
    }),

  clearUnread: (channelId) =>
    set((s) => ({ unread: { ...s.unread, [channelId]: 0 } })),

  setLastRead: (channelId, messageId) =>
    set((s) => ({
      lastReadMessageId: { ...s.lastReadMessageId, [channelId]: messageId },
    })),

  setUnreadAnchor: (channelId, messageId) =>
    set((s) => {
      const unreadAnchor = { ...s.unreadAnchor }
      if (messageId === undefined) delete unreadAnchor[channelId]
      else unreadAnchor[channelId] = messageId
      return { unreadAnchor }
    }),

  setTyping: (channelId, userId, displayName, isTyping) =>
    set((s) => {
      const current = s.typing[channelId] ?? []
      const filtered = current.filter((t) => t.userId !== userId)
      const next = isTyping ? [...filtered, { userId, displayName }] : filtered
      return { typing: { ...s.typing, [channelId]: next } }
    }),

  clearTyping: (channelId) =>
    set((s) => ({ typing: { ...s.typing, [channelId]: [] } })),

  setLoadingMore: (channelId, value) =>
    set((s) => ({ loadingMore: { ...s.loadingMore, [channelId]: value } })),

  setHasMore: (channelId, value) =>
    set((s) => ({ hasMore: { ...s.hasMore, [channelId]: value } })),

  setOlderHidden: (channelId, value) =>
    set((s) => (s.olderHidden[channelId] === value ? s : { olderHidden: { ...s.olderHidden, [channelId]: value } })),

  confirmMessage: (channelId, tempId, confirmed) =>
    set((s) => ({
      messages: {
        ...s.messages,
        [channelId]: (s.messages[channelId] ?? []).map((m) =>
          m.id === tempId ? confirmed : m
        ),
      },
    })),

  failMessage: (channelId, tempId) =>
    set((s) => ({
      messages: {
        ...s.messages,
        [channelId]: (s.messages[channelId] ?? []).map((m) =>
          m.id === tempId ? { ...m, failed: true, pending: false } : m
        ),
      },
    })),
}))
