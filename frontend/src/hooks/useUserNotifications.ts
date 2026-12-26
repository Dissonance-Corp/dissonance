import i18n from '@/i18n'
import { useThreadStore } from '@/stores/threadStore'
import { useEffect, useRef } from 'react'
import { useNavigate } from 'react-router-dom'
import { useQueryClient } from '@tanstack/react-query'
import type { AutoModSettings } from '@/hooks/useAutoMod'
import { RAIL_KEY } from '@/hooks/useRail'
import type { RailItem } from '@/lib/rail'
import { getSocket } from '@/lib/socket'
import { useAuth } from '@/hooks/useAuth'
import { useMessagingStore } from '@/stores/messagingStore'
import { previewText } from '@/e2ee/dm'
import { decrypted, e2ee } from '@/e2ee/session'
import { playSound } from '@/lib/soundEffects'
import { watchFriendsOnline } from '@/lib/sounds/friendOnline'
import { useSoundSettingsStore } from '@/stores/soundSettingsStore'
import type { SoundsView } from '@/lib/sounds/types'
import type { ServerNotifications } from '@/lib/focus'
import type { FriendUser } from '@/hooks/useFriends'
import { toast, useToastStore } from '@/stores/toastStore'
import { isChannelMuted, isServerMuted, useFocusStore } from '@/stores/focusStore'
import { deleteReminder, fetchPendingReminders, type Reminder } from '@/lib/reminders'
import {
  forgetServer,
  isOnServer,
  refreshServer,
  removedNoticeKey,
  type ServerChangedPayload,
  type ServerRemovedPayload,
} from '@/lib/serverChanged'
import { followVoiceMove, type VoiceMove } from '@/hooks/useVoice'
import { usePermissionStore } from '@/stores/permissionStore'
import { useDmCallStore } from '@/stores/dmCallStore'
import type { DmCall } from '@/lib/dmCall'
import { useCalendarStore } from '@/stores/calendarStore'
import { onCalendarEvent, onCalendarEventRemoved, onCalendarNotice, onCalendarReminder } from '@/lib/calendarNotices'
import type { CalendarEvent } from '@/lib/calendar'
import { useInboxStore } from '@/stores/inboxStore'
import type { InboxItem } from '@/lib/inbox'

import { type Conversation } from '@/hooks/useConversations'

/** Preview of the message that triggered a notification. */
interface NotifiedMessage {
  id?: string
  authorId?: string
  authorName?: string
  content?: string
  insertedAt?: string
  /** End-to-end encrypted: `content` is a fixed line, not its text. */
  encrypted?: boolean
}

/** `new_dm` on `user:<id>`. */
interface NewDmPayload {
  conversationId?: string
  senderName?: string
  content?: string
  message?: NotifiedMessage
}

/** `new_server_message` on `user:<id>`. */
interface NewServerMessagePayload {
  serverId: string
  channelId: string
  channelName?: string
  serverName?: string
  message?: NotifiedMessage
  /** A thread's message: the text channel it hangs off. */
  parentChannelId?: string | null
  /** It mentions me (my name, @everyone, @here). Absent on servers from before this. */
  mentioned?: boolean
  /** It replies to a message of mine. */
  repliedTo?: boolean
}

/** Which sound a channel message makes for me: a mention first, then a reply, else a plain message. */
export function serverMessageSound(payload: Pick<NewServerMessagePayload, 'mentioned' | 'repliedTo'>) {
  if (payload.mentioned) return 'mention' as const
  if (payload.repliedTo) return 'reply' as const
  return 'message' as const
}

/** Reminder ids already shown in this session (event + reload can both deliver one). */
const shownReminders = new Set<string>()

function showReminder(reminder: Reminder) {
  if (shownReminders.has(reminder.id)) return
  shownReminders.add(reminder.id)

  const who = reminder.authorName ? `${reminder.authorName}: ` : ''
  playSound('nudge')
  useToastStore.getState().addToast({
    type: 'info',
    title: i18n.t('notif.reminderTitle'),
    description: `${who}${reminder.preview}`,
    duration: 15000,
  })
  if (typeof window !== 'undefined' && 'Notification' in window && Notification.permission === 'granted' && document.hidden) {
    new Notification(i18n.t('notif.reminder'), { body: `${who}${reminder.preview}` })
  }
  // Acknowledge so it is not shown again on the next load.
  void deleteReminder(reminder.id)
}

/** The calls with friends I am part of, after (re)joining my topic: a call may have rung meanwhile. */
async function loadDmCalls() {
  try {
    const res = await fetch('/api/dm-calls', { credentials: 'include' })
    if (!res.ok) return
    const { data } = await res.json()
    if (Array.isArray(data)) useDmCallStore.getState().setAll(data as DmCall[])
  } catch {
    // Offline: the next join tries again.
  }
}

async function showDueReminders() {
  const pending = await fetchPendingReminders()
  pending.filter((r) => r.due).forEach(showReminder)
}

export function useUserNotifications() {
  const { currentUser } = useAuth()
  const queryClient = useQueryClient()

  const userId = currentUser?.id
  // Kept in a ref: the channel below must not rejoin each time the route changes.
  const navigate = useNavigate()
  const navigateRef = useRef(navigate)
  navigateRef.current = navigate
  const userStatus = currentUser?.status

  useEffect(() => {
    if (!userId) return

    const socket = getSocket(userId)
    socket.connect()

    const channel = socket.channel(`user:${userId}`, {})

    channel
      .join()
      .receive('ok', () => {
        // Also runs on every rejoin: picks up reminders that fired while offline.
        void showDueReminders()
        void loadDmCalls()
        void useCalendarStore.getState().load()
        void useInboxStore.getState().load()
        void useFocusStore.getState().load()
        void useSoundSettingsStore.getState().load()
        // Channels or roles may have changed while the socket was down (phone asleep, network gone).
        refreshServer(queryClient)
      })
      .receive('error', (err) => {
        console.warn('Failed to join user notification channel:', err)
      })

    channel.on('reminder_due', (payload: Reminder) => {
      showReminder(payload)
    })

    // A server I'm in changed its channels, categories or roles (or who holds them): the
    // channel list and my permissions refresh at once, with no reload.
    channel.on('server_changed', (payload: ServerChangedPayload) => {
      refreshServer(queryClient, payload)
    })

    // Assisted moderation flagged a message (or a moderator reviewed one) in a server I
    // moderate: the count on its menu and the review queue follow.
    channel.on('automod_flags', (payload: { serverId?: string; open?: number }) => {
      if (!payload?.serverId) return
      queryClient.setQueryData<AutoModSettings>(['automod', payload.serverId], (old) =>
        old && typeof payload.open === 'number' ? { ...old, open: payload.open } : old
      )
      queryClient.invalidateQueries({ queryKey: ['modFlags', payload.serverId] })
    })

    // Real-time server permission updates for the user
    channel.on('permissions_updated', (payload: { serverId?: string; permissions?: number; timestamp?: number }) => {
      if (payload?.serverId && typeof payload.permissions === 'number') {
        usePermissionStore.getState().setServerPermissions(payload.serverId, payload.permissions)
        refreshServer(queryClient, { serverId: payload.serverId })
      }
    })

    // I'm no longer in a server (kicked, banned, it was deleted, or I left from another device):
    // it leaves the list, its screen closes, and unless I left on my own I'm told why.
    channel.on('server_removed', (payload: ServerRemovedPayload) => {
      const serverId = payload?.serverId
      if (!serverId) return
      if (isOnServer(window.location.pathname, serverId)) navigateRef.current('/app')
      forgetServer(queryClient, serverId)
      const key = removedNoticeKey(payload.reason)
      if (key) toast.info(i18n.t(key, { server: payload.serverName ?? '' }))
    })

    // A moderator moved me to another room: the tab in that call goes there.
    channel.on('voice_move', (payload: VoiceMove) => {
      if (!payload?.channelId || !payload.fromChannelId) return
      if (!followVoiceMove(payload)) return
      playSound('moved')
      toast.info(
        i18n.t('call.movedTo', { channel: payload.channelName }),
        payload.byTeam
          ? i18n.t('call.movedByTeam')
          : payload.by
            ? i18n.t('call.movedBy', { name: payload.by })
            : undefined
      )
    })

    // My server rail changed on another device: order and folders follow.
    channel.on('rail_updated', (payload: { items?: RailItem[] }) => {
      if (Array.isArray(payload?.items)) queryClient.setQueryData(RAIL_KEY, { items: payload.items })
    })

    // My app sounds changed on another device: they play the new way here too.
    channel.on('sounds_updated', (payload: SoundsView) => {
      if (payload?.settings && Array.isArray(payload.sounds)) useSoundSettingsStore.getState().apply(payload)
    })

    // What I want to hear from a server changed (here or on another device): the counts follow.
    channel.on('server_notifications', (payload: ServerNotifications) => {
      if (!payload?.serverId) return
      useFocusStore.getState().applyServer(payload)
      queryClient.invalidateQueries({ queryKey: ['server-activity'] })
    })

    // A server I'm in added, renamed or removed a custom emoji: pickers refresh.
    channel.on('emojis_changed', () => {
      queryClient.invalidateQueries({ queryKey: ['emojis'] })
    })

    // Same for stickers.
    channel.on('stickers_changed', () => {
      queryClient.invalidateQueries({ queryKey: ['stickers'] })
    })

    // Request desktop notification permission on mount
    if (typeof window !== 'undefined' && 'Notification' in window && Notification.permission === 'default') {
      Notification.requestPermission().catch(() => {})
    }

    // Friend events
    channel.on('friend_request_received', (payload: { from?: string }) => {
      queryClient.invalidateQueries({ queryKey: ['friend-requests'] })
      queryClient.invalidateQueries({ queryKey: ['friends'] })
      playSound('message')
      if (typeof window !== 'undefined' && 'Notification' in window && Notification.permission === 'granted' && document.hidden) {
        new Notification(i18n.t('notif.friendRequest'), {
          body: payload?.from ? i18n.t('notif.friendRequestFrom', { name: payload.from }) : i18n.t('notif.friendRequestAnon'),
        })
      }
    })

    channel.on('friend_request_sent', () => {
      queryClient.invalidateQueries({ queryKey: ['friend-requests'] })
    })

    channel.on('friend_request_accepted', () => {
      queryClient.invalidateQueries({ queryKey: ['friends'] })
      queryClient.invalidateQueries({ queryKey: ['friend-requests'] })
      queryClient.invalidateQueries({ queryKey: ['conversations'] })
    })

    channel.on('friend_request_declined', () => {
      queryClient.invalidateQueries({ queryKey: ['friend-requests'] })
    })

    // I blocked or unblocked someone on another device.
    channel.on('blocks_changed', () => {
      queryClient.invalidateQueries({ queryKey: ['blocks'] })
    })

    channel.on('friend_removed', () => {
      queryClient.invalidateQueries({ queryKey: ['friends'] })
      queryClient.invalidateQueries({ queryKey: ['friend-requests'] })
      // The DM with them locks (`canSend`).
      queryClient.invalidateQueries({ queryKey: ['conversations'] })
    })

    // Gentle "attention" from a friend: a quiet sound and a brief toast. No modal, no focus steal.
    // Sender-side cooldown and the receiver's opt-out / do-not-disturb are enforced by the backend.
    channel.on('nudge_received', (payload: { fromName?: string }) => {
      const name = payload?.fromName || i18n.t('notif.aFriend')
      playSound('nudge')
      toast.info(i18n.t('notif.nudged', { name }))
      if (typeof window !== 'undefined' && 'Notification' in window && Notification.permission === 'granted' && document.hidden) {
        new Notification('Dissonance', { body: i18n.t('notif.nudgedBody', { name }) })
      }
    })

    // DM conversation events
    // A call with a friend rang, was answered, changed (who is in it) or ended (IncomingCall,
    // DmCallStage). Its line in the conversation comes as `call_line`.
    // The calendar (date polls that ended): events in it, notices for me, reminders.
    const go = (path: string) => navigateRef.current(path)
    channel.on('calendar_event', (payload: CalendarEvent) => {
      if (payload?.id) onCalendarEvent(payload, userId, go)
    })
    channel.on('calendar_event_removed', onCalendarEventRemoved)

    // The inbox (lib/inbox): a new item, items read or removed (here or on another device).
    channel.on('inbox_item', (payload: InboxItem) => {
      if (payload?.id) useInboxStore.getState().add(payload)
    })
    channel.on('inbox_read', (payload: { ids?: string[]; all?: boolean }) => useInboxStore.getState().applyRead(payload ?? {}))
    channel.on('inbox_removed', (payload: { ids?: string[] }) => {
      if (Array.isArray(payload?.ids)) useInboxStore.getState().applyRemoved(payload.ids)
    })
    channel.on('calendar_notice', (payload: { kind?: string; event?: CalendarEvent; by?: string | null }) =>
      onCalendarNotice(payload, go)
    )
    channel.on('calendar_reminder', (payload: { lead?: string; event?: CalendarEvent }) => onCalendarReminder(payload, go))

    channel.on('dm_call', (payload: DmCall) => {
      if (payload?.conversationId) useDmCallStore.getState().put(payload)
    })
    channel.on('call_line', () => {
      queryClient.invalidateQueries({ queryKey: ['conversations'] })
    })

    channel.on('conversation_created', () => {
      queryClient.invalidateQueries({ queryKey: ['conversations'] })
    })

    // A group I am in changed (name, icon, people, owner), or I am out of one (removed, or
    // I left on another device). The open conversation finds out from its own query.
    channel.on('conversation_updated', () => {
      queryClient.invalidateQueries({ queryKey: ['conversations'] })
    })

    channel.on('conversation_removed', (payload: { conversation_id?: string }) => {
      queryClient.invalidateQueries({ queryKey: ['conversations'] })
      if (payload?.conversation_id) useMessagingStore.getState().clearUnread(payload.conversation_id)
    })

    // A message in a one-to-one conversation (`new_dm`) or in a group (`new_group_dm`: its
    // own event, so apps from before groups don't count unread for what they can't show).
    const onDm = (payload: NewDmPayload) => {
      const convId = payload?.conversationId
      if (convId && payload?.message) {
        queryClient.setQueryData<Conversation[]>(['conversations'], (old) => {
          if (!old) return old
          const target = old.find((c) => c.id === convId)
          if (!target) {
            queryClient.invalidateQueries({ queryKey: ['conversations'] })
            return old
          }
          const updated: Conversation = {
            ...target,
            lastMessage: {
              id: payload.message?.id ?? `msg-${Date.now()}`,
              content: payload.message?.content ?? '',
              authorId: payload.message?.authorId ?? '',
              insertedAt: payload.message?.insertedAt ?? new Date().toISOString(),
              encrypted: payload.message?.encrypted,
            },
            lastReceivedAt: payload.message?.insertedAt ?? new Date().toISOString(),
          }
          const remaining = old.filter((c) => c.id !== convId)
          return [updated, ...remaining]
        })
      }
      queryClient.invalidateQueries({ queryKey: ['conversations'] })
      const isCurrent = typeof window !== 'undefined' && window.location.pathname === `/app/dm/${convId}`
      if (!isCurrent && convId) {
        useMessagingStore.getState().incrementUnread(convId)
      }

      const isDnd = userStatus === 'dnd'
      if (!isDnd) {
        playSound('dm')
      }

      const authorName = payload?.message?.authorName || payload?.senderName || i18n.t('notif.friend')
      const content = payload?.message?.content || payload?.content || i18n.t('notif.newDm')
      const notify = (body: string) => {
        if (typeof window !== 'undefined' && 'Notification' in window && Notification.permission === 'granted' && document.hidden) {
          new Notification(`Dissonance — ${authorName}`, { body })
        }
      }

      // An encrypted message: this browser reads it (the conversation may be closed), so
      // the list and the notification say what it says. The server's line never shows.
      const encryptedId = payload?.message?.encrypted ? payload.message.id : undefined
      if (convId && encryptedId) {
        void (async () => {
          await e2ee()?.sync(convId).catch(() => undefined)
          notify(previewText(i18n.t.bind(i18n), await decrypted(encryptedId)))
        })()
      } else {
        notify(content)
      }
    }

    // A welcome waits for this browser's device: it joins that conversation's group.
    channel.on('e2ee_welcome', (payload: { conversationId?: string }) => {
      if (payload?.conversationId) void e2ee()?.sync(payload.conversationId).catch(() => undefined)
    })

    channel.on('new_dm', onDm)
    channel.on('new_group_dm', onDm)

    channel.on('new_server_message', (payload: NewServerMessagePayload) => {
      const { serverId, channelId, channelName, serverName, message, parentChannelId } = payload
      // Focus mode: the server already skips silenced channels and servers; this covers a
      // message that was in flight when it was silenced.
      if (isChannelMuted(channelId) || isServerMuted(serverId)) return
      // A thread I follow: it isn't in the channel list, so no unread mark there; and with its
      // panel open, nothing to announce.
      if (parentChannelId) {
        if (useThreadStore.getState().open?.threadId === channelId) return
      } else {
        const isCurrent = typeof window !== 'undefined' && window.location.pathname.includes(`/channels/${channelId}`)
        if (!isCurrent && channelId && serverId) {
          useMessagingStore.getState().incrementUnread(channelId, serverId)
        }
      }

      const isDnd = userStatus === 'dnd'
      if (!isDnd) {
        playSound(serverMessageSound(payload))
      }

      const author = message?.authorName || i18n.t('notif.someone')
      const content = message?.content || i18n.t('notif.newServerMessage')

      if (typeof window !== 'undefined' && 'Notification' in window && Notification.permission === 'granted' && document.hidden) {
        new Notification(`Dissonance — #${channelName || i18n.t('notif.channel')} (${serverName || i18n.t('notif.server')})`, {
          body: `${author}: ${content}`,
        })
      }
    })

    // A friend came online (quiet in do-not-disturb).
    const stopWatchingFriends = watchFriendsOnline(
      (id) =>
        userStatus !== 'dnd' &&
        Boolean(queryClient.getQueryData<FriendUser[]>(['friends'])?.some((f) => f.id === id)),
      userId
    )

    return () => {
      stopWatchingFriends()
      channel.leave()
    }
  }, [userId, userStatus, queryClient])
}
