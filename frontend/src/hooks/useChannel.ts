/**
 * useChannel — connects to a Phoenix channel for a text channel, loads
 * history, and wires all real-time events into the messaging store.
 *
 * Usage:
 *   const { sendMessage, editMessage, deleteMessage, addReaction, removeReaction,
 *           sendTyping, sendStopTyping } = useChannel(channelId)
 */

import i18n from '@/i18n'
import { useQueryClient } from '@tanstack/react-query'
import { useThreadStore } from '@/stores/threadStore'
import { useEffect, useRef, useCallback } from 'react'
import type { Channel } from 'phoenix'
import { getSocket } from '@/lib/socket'
import { optimizeImage } from '@/lib/imageOptimize'
import { uploadFailureMessage } from '@/lib/uploadLimits'
import { toast } from '@/stores/toastStore'
import { useMessagingStore, type Message, type Attachment, type TypingUser, type LinkEmbed, type ThreadSummary } from '@/stores/messagingStore'
import { usePollStore, type Poll } from '@/stores/pollStore'
import { useAuth, type CurrentUser } from '@/hooks/useAuth'
import { onSendRejected, toastIfRefused } from '@/lib/sendLimits'
import { playSound } from '@/lib/soundEffects'

const HISTORY_LIMIT = 50
const EMPTY_MESSAGES: Message[] = []
const EMPTY_TYPING: TypingUser[] = []

export interface SendMessageOpts {
  content: string
  replyToId?: string
  attachments?: Attachment[]
  files?: File[]
}

export function useChannel(channelId: string | undefined) {
  const { currentUser: user } = useAuth()
  const queryClient = useQueryClient()
  const channelRef = useRef<Channel | null>(null)
  const typingTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null)

  // ---------------------------------------------------------------------------
  // Load initial history via REST
  // ---------------------------------------------------------------------------
  const loadHistory = useCallback(
    async (targetChannelId: string, beforeId?: string) => {
      const store = useMessagingStore.getState()
      if (!beforeId) {
        store.setLoadingMore(targetChannelId, false)
      } else {
        store.setLoadingMore(targetChannelId, true)
      }

      try {
        const params = new URLSearchParams()
        params.set('limit', String(HISTORY_LIMIT))
        if (beforeId) params.set('before', beforeId)

        const res = await fetch(`/api/channels/${targetChannelId}/messages?${params}`, {
          credentials: 'include',
        })
        if (!res.ok) return

        const data = await res.json()
        const msgs: Message[] = data.messages

        if (beforeId) {
          store.prependMessages(targetChannelId, msgs)
        } else {
          store.setMessages(targetChannelId, msgs)
        }
        store.setHasMore(targetChannelId, data.has_more)
        store.setOlderHidden(targetChannelId, data.older_hidden === true)
      } finally {
        store.setLoadingMore(targetChannelId, false)
      }
    },
    []
  )

  // ---------------------------------------------------------------------------
  // Load more (older) messages
  // ---------------------------------------------------------------------------
  const loadMore = useCallback(() => {
    if (!channelId) return
    const messages = useMessagingStore.getState().messages[channelId]
    const oldest = messages?.[0]
    if (oldest) {
      loadHistory(channelId, oldest.id)
    }
  }, [channelId, loadHistory])

  // ---------------------------------------------------------------------------
  // Join Phoenix channel
  // ---------------------------------------------------------------------------
  useEffect(() => {
    if (!channelId || !user) return

    const socket = getSocket(user.id)
    socket.connect()

    const channel = socket.channel(`channel:${channelId}`, {})
    channelRef.current = channel
    // A new visit: the "NEW" line waits for this join's marker, not the last visit's.
    useMessagingStore.getState().setUnreadAnchor(channelId, undefined)

    channel
      .join()
      .receive('ok', (resp: { last_read_message_id: string | null }) => {
        console.info(`[Dissonance:Channel] Joined channel:${channelId} successfully, lastRead:`, resp.last_read_message_id)
        useMessagingStore.getState().setLastRead(channelId, resp.last_read_message_id)
        // Only the first reply of the visit (a rejoin after a drop must not move the line).
        if (!(channelId in useMessagingStore.getState().unreadAnchor)) {
          useMessagingStore.getState().setUnreadAnchor(channelId, resp.last_read_message_id ?? null)
        }
        useMessagingStore.getState().clearUnread(channelId)
        loadHistory(channelId)
      })
      .receive('error', (err: unknown) => {
        console.error(`[Dissonance:Channel] Failed to join channel:${channelId}:`, err)
      })

    // ---- incoming events ----

    channel.on('new_message', (msg: Message) => {
      console.info(`[Dissonance:Channel] Incoming new_message in channel:${channelId}:`, msg)
      useMessagingStore.getState().appendMessage(channelId, msg)
      useMessagingStore.getState().clearUnread(channelId)
    })

    channel.on('message_edited', (payload: { id: string; content: string; editedAt: string; images?: Record<string, string> }) => {
      useMessagingStore.getState().updateMessage(channelId, payload.id, {
        content: payload.content,
        editedAt: payload.editedAt,
        images: payload.images,
      })
    })

    // Link previews arrive after the message (the server fetches them), or go away.
    channel.on('message_embeds', (payload: { id: string; embeds: LinkEmbed[] }) => {
      useMessagingStore.getState().updateMessage(channelId, payload.id, { embeds: payload.embeds })
    })

    channel.on('message_deleted', (payload: { id: string }) => {
      useMessagingStore.getState().updateMessage(channelId, payload.id, {
        deleted: true,
        content: '[deleted]',
      })
    })

    // Threads: the summary under the message they started from, the lists, and
    // the open panel. The thread's own topic hears these too (its header).
    channel.on('thread_updated', (thread: ThreadSummary) => {
      useMessagingStore.getState().updateMessage(channelId, thread.parentMessageId, { thread })
      queryClient.invalidateQueries({ queryKey: ['threads', thread.parentChannelId] })
      queryClient.setQueryData<ThreadSummary>(['thread', thread.id], (old) => (old ? { ...old, ...thread } : old))
    })

    channel.on('thread_deleted', (payload: { id: string; parentMessageId: string }) => {
      useMessagingStore.getState().updateMessage(channelId, payload.parentMessageId, { thread: null })
      queryClient.invalidateQueries({ queryKey: ['threads'] })
      if (useThreadStore.getState().open?.threadId === payload.id) useThreadStore.getState().close()
    })

    channel.on('poll_updated', (poll: Poll) => {
      usePollStore.getState().upsertPoll(poll)
    })

    channel.on('poll_deleted', (payload: { id: string }) => {
      usePollStore.getState().removePoll(payload.id)
    })

    channel.on('message_pinned', (payload: { id: string; pinned: boolean }) => {
      useMessagingStore.getState().updateMessage(channelId, payload.id, {
        pinned: payload.pinned ?? true,
      })
    })

    channel.on('message_unpinned', (payload: { id: string; pinned: boolean }) => {
      useMessagingStore.getState().updateMessage(channelId, payload.id, {
        pinned: payload.pinned ?? false,
      })
    })

    channel.on(
      'reaction_added',
      (payload: { messageId: string; emoji: string; userId: string; count: number }) => {
        const messages = useMessagingStore.getState().messages[channelId] ?? []
        const msg = messages.find((m) => m.id === payload.messageId)
        if (!msg) return
        const reactions = msg.reactions.filter((r) => r.emoji !== payload.emoji)
        const existing = msg.reactions.find((r) => r.emoji === payload.emoji)
        const userIds = existing
          ? [...existing.userIds, payload.userId]
          : [payload.userId]
        reactions.push({ emoji: payload.emoji, count: payload.count, userIds })
        useMessagingStore.getState().updateMessage(channelId, payload.messageId, { reactions })
      }
    )

    channel.on(
      'reaction_removed',
      (payload: { messageId: string; emoji: string; userId: string; count: number }) => {
        const messages = useMessagingStore.getState().messages[channelId] ?? []
        const msg = messages.find((m) => m.id === payload.messageId)
        if (!msg) return
        const reactions = msg.reactions
          .map((r) =>
            r.emoji === payload.emoji
              ? { ...r, count: payload.count, userIds: r.userIds.filter((id) => id !== payload.userId) }
              : r
          )
          .filter((r) => r.count > 0)
        useMessagingStore.getState().updateMessage(channelId, payload.messageId, { reactions })
      }
    )

    channel.on(
      'typing',
      (payload: { userId: string; displayName: string; typing: boolean }) => {
        useMessagingStore.getState().setTyping(channelId, payload.userId, payload.displayName, payload.typing)
      }
    )

    return () => {
      channel.leave()
      channelRef.current = null
      useMessagingStore.getState().clearTyping(channelId)
    }
    // By user id: a profile edit (new `user` object) must not rejoin the channel.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [channelId, user?.id, loadHistory, queryClient])

  // ---------------------------------------------------------------------------
  // Actions
  // ---------------------------------------------------------------------------

  const sendMessage = useCallback(
    async ({ content, replyToId, attachments, files }: SendMessageOpts) => {
      const channel = channelRef.current
      if (!channel || !channelId || !user) return

      const store = useMessagingStore.getState()
      const tempId = `temp-${Date.now()}`

      if (files && files.length > 0) {
        // Optimistic attachments with initial upload progress (10%)
        const initialAttachments: Attachment[] = files.map((file, i) => ({
          id: `temp-att-${Date.now()}-${i}`,
          url: file.type.startsWith('image/') ? URL.createObjectURL(file) : '',
          filename: file.name,
          size: file.size,
          contentType: file.type,
          progress: 10,
        }))

        const optimistic: Message = {
          id: tempId,
          content,
          channelId,
          authorId: user.id,
          authorName: (user as CurrentUser).displayName,
          authorAvatar: (user as CurrentUser).avatarUrl ?? null,
          replyToId: replyToId ?? null,
          editedAt: null,
          deleted: false,
          reactions: [],
          attachments: initialAttachments,
          insertedAt: new Date().toISOString(),
          pending: true,
        }
        store.appendMessage(channelId, optimistic)

        try {
          const uploadPromises = files.map(async (file, i) => {
            const toSend = await optimizeImage(file)
            return new Promise<Attachment>((resolve, reject) => {
              const formData = new FormData()
              formData.append('file', toSend)

              const xhr = new XMLHttpRequest()
              xhr.upload.onprogress = (e) => {
                if (e.lengthComputable) {
                  const percent = Math.min(Math.round((e.loaded / e.total) * 100), 98)
                  const currentMsg = useMessagingStore.getState().messages[channelId]?.find((m) => m.id === tempId)
                  if (currentMsg?.attachments) {
                    const updatedAtts = [...currentMsg.attachments]
                    if (updatedAtts[i]) {
                      updatedAtts[i] = { ...updatedAtts[i], progress: percent }
                      useMessagingStore.getState().updateMessage(channelId, tempId, { attachments: updatedAtts })
                    }
                  }
                }
              }

              xhr.onload = () => {
                if (xhr.status >= 200 && xhr.status < 300) {
                  try {
                    const data = JSON.parse(xhr.responseText)
                    if (data.attachment) {
                      return resolve(data.attachment)
                    }
                  } catch {
                    // Not JSON: reported as a failed upload just below.
                  }
                }
                reject(new Error(uploadFailureMessage(xhr.status, xhr.responseText, file.name)))
              }

              xhr.onerror = () => reject(new Error(i18n.t('apiError.network')))
              xhr.open('POST', '/api/upload', true)
              xhr.withCredentials = true
              xhr.send(formData)
            })
          })

          const uploadedAttachments = await Promise.all(uploadPromises)

          const serializedAttachments = uploadedAttachments.map((att) => ({
            id: att.id,
            url: att.url,
            filename: att.filename,
            size: att.size,
            contentType: att.contentType,
            content_type: att.contentType,
            width: att.width ?? null,
            height: att.height ?? null,
            progress: 100,
          }))

          store.updateMessage(channelId, tempId, { attachments: serializedAttachments })

          channel
            .push('new_message', { content, reply_to_id: replyToId, attachments: serializedAttachments })
            .receive('ok', (resp: { id: string }) => {
              playSound('sent')
              console.info(`[Dissonance:Channel] new_message ACK received from channel:${channelId}: id=${resp.id}`)
              const currentList = useMessagingStore.getState().messages[channelId] ?? []
              const hasConfirmed = currentList.some((m) => m.id === resp.id && !m.pending)
              if (hasConfirmed) {
                store.removeMessage(channelId, tempId)
              } else {
                store.updateMessage(channelId, tempId, { id: resp.id, pending: false })
              }
              channel.push('mark_read', { message_id: resp.id })
            })
            .receive('error', (err: unknown) => {
              console.error(`[Dissonance:Channel] new_message rejected by channel:${channelId}:`, err)
              onSendRejected(channelId, tempId, content, err, true)
            })
        } catch (err) {
          console.error(`[Dissonance:Channel] Upload failed:`, err)
          toast.error(i18n.t('upload.failedTitle'), err instanceof Error ? err.message : undefined)
          store.failMessage(channelId, tempId)
        }
        return
      }

      // Optimistic insert for text-only or pre-attached messages
      const optimistic: Message = {
        id: tempId,
        content,
        channelId,
        authorId: user.id,
        authorName: (user as CurrentUser).displayName,
        authorAvatar: (user as CurrentUser).avatarUrl ?? null,
        replyToId: replyToId ?? null,
        editedAt: null,
        deleted: false,
        reactions: [],
        attachments: attachments ?? [],
        insertedAt: new Date().toISOString(),
        pending: true,
      }
      store.appendMessage(channelId, optimistic)

      const serializedAttachments = (attachments ?? []).map((att) => ({
        id: att.id,
        url: att.url,
        filename: att.filename,
        size: att.size,
        contentType: att.contentType,
        content_type: att.contentType,
        width: att.width ?? null,
        height: att.height ?? null,
      }))

      console.info(`[Dissonance:Channel] Pushing new_message to channel:${channelId}:`, {
        contentLength: content.length,
        replyToId,
        attachmentsCount: serializedAttachments.length,
      })

      channel
        .push('new_message', { content, reply_to_id: replyToId, attachments: serializedAttachments })
        .receive('ok', (resp: { id: string }) => {
          playSound('sent')
          console.info(`[Dissonance:Channel] new_message ACK received from channel:${channelId}: id=${resp.id}`)
          const currentList = useMessagingStore.getState().messages[channelId] ?? []
          const hasConfirmed = currentList.some((m) => m.id === resp.id && !m.pending)
          if (hasConfirmed) {
            store.removeMessage(channelId, tempId)
          } else {
            store.updateMessage(channelId, tempId, { id: resp.id, pending: false })
          }
          channel.push('mark_read', { message_id: resp.id })
        })
        .receive('error', (err: unknown) => {
          console.error(`[Dissonance:Channel] new_message rejected by channel:${channelId}:`, err)
          onSendRejected(channelId, tempId, content, err, (attachments ?? []).length > 0)
        })
    },
    [channelId, user]
  )

  /** The author removes the link previews of their message. */
  const suppressEmbeds = useCallback((messageId: string) => {
    channelRef.current?.push('suppress_embeds', { message_id: messageId })
  }, [])

  const editMessage = useCallback(
    (messageId: string, content: string) => {
      channelRef.current?.push('edit_message', { message_id: messageId, content }).receive('error', toastIfRefused)
    },
    []
  )

  const deleteMessage = useCallback(
    (messageId: string) => {
      // One that never reached the server (failed to send) only lives here.
      if (messageId.startsWith('temp-')) {
        if (channelId) useMessagingStore.getState().removeMessage(channelId, messageId)
        return
      }
      channelRef.current?.push('delete_message', { message_id: messageId })
    },
    [channelId]
  )

  const addReaction = useCallback(
    (messageId: string, emoji: string) => {
      channelRef.current?.push('add_reaction', { message_id: messageId, emoji }).receive('error', toastIfRefused)
    },
    []
  )

  const removeReaction = useCallback(
    (messageId: string, emoji: string) => {
      channelRef.current?.push('remove_reaction', { message_id: messageId, emoji }).receive('error', toastIfRefused)
    },
    []
  )

  const pinMessage = useCallback(
    (messageId: string) => {
      channelRef.current?.push('pin_message', { message_id: messageId })
    },
    []
  )

  const unpinMessage = useCallback(
    (messageId: string) => {
      channelRef.current?.push('unpin_message', { message_id: messageId })
    },
    []
  )

  const sendTyping = useCallback(() => {
    if (!channelRef.current) return
    channelRef.current.push('typing_start', {})
    // Auto-stop after 3 s
    if (typingTimeoutRef.current) clearTimeout(typingTimeoutRef.current)
    typingTimeoutRef.current = setTimeout(() => {
      channelRef.current?.push('typing_stop', {})
    }, 3000)
  }, [])

  const sendStopTyping = useCallback(() => {
    if (typingTimeoutRef.current) clearTimeout(typingTimeoutRef.current)
    channelRef.current?.push('typing_stop', {})
  }, [])

  const markRead = useCallback(
    (messageId: string) => {
      if (!channelId || !messageId || messageId.startsWith('temp-')) return
      channelRef.current?.push('mark_read', { message_id: messageId })
      const store = useMessagingStore.getState()
      store.setLastRead(channelId, messageId)
      store.clearUnread(channelId)
    },
    [channelId]
  )

  const messages = useMessagingStore(
    useCallback((s) => (channelId ? s.messages[channelId] : undefined) ?? EMPTY_MESSAGES, [channelId])
  )
  const unread = useMessagingStore(
    useCallback((s) => (channelId ? s.unread[channelId] : undefined) ?? 0, [channelId])
  )
  const typing = useMessagingStore(
    useCallback((s) => (channelId ? s.typing[channelId] : undefined) ?? EMPTY_TYPING, [channelId])
  )
  const loadingMore = useMessagingStore(
    useCallback((s) => (channelId ? s.loadingMore[channelId] : undefined) ?? false, [channelId])
  )
  const hasMore = useMessagingStore(
    useCallback((s) => (channelId ? s.hasMore[channelId] : undefined) ?? false, [channelId])
  )
  const olderHidden = useMessagingStore(
    useCallback((s) => (channelId ? s.olderHidden[channelId] : undefined) ?? false, [channelId])
  )

  return {
    messages,
    unread,
    typing,
    loadingMore,
    hasMore,
    olderHidden,
    sendMessage,
    editMessage,
    suppressEmbeds,
    deleteMessage,
    addReaction,
    removeReaction,
    pinMessage,
    unpinMessage,
    sendTyping,
    sendStopTyping,
    loadMore,
    markRead,
  }
}
