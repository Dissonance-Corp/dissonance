import { isGroupLine, type GroupLineMeta } from '@/lib/groupDm'
import type { CallLineMeta } from '@/lib/dmCall'
import i18n from '@/i18n'
import { useEffect, useRef, useCallback } from 'react'
import type { Channel } from 'phoenix'
import { useQueryClient } from '@tanstack/react-query'
import { getSocket } from '@/lib/socket'
import { optimizeImage } from '@/lib/imageOptimize'
import { uploadFailureMessage } from '@/lib/uploadLimits'
import { toast } from '@/stores/toastStore'
import { useMessagingStore, type Message, type TypingUser, type Attachment, type LinkEmbed } from '@/stores/messagingStore'
import { type Conversation } from '@/hooks/useConversations'
import { usePollStore, type Poll } from '@/stores/pollStore'
import { useAuth, type CurrentUser } from '@/hooks/useAuth'
import { useComposerStore } from '@/stores/composerStore'
import { onSendRejected, toastIfRefused } from '@/lib/sendLimits'
import { applyUpdates, explain, files as filesOf, type Person } from '@/e2ee/dm'
import type { Attachment as EnvelopeFile } from '@/e2ee/protocol'
import { e2ee, onE2eeUpdates, showEncrypted, showOne } from '@/e2ee/session'
import { playSound } from '@/lib/soundEffects'

/** A direct message as the backend sends it (history and `new_message`). */
interface WireDm {
  id: string
  content: string | null
  authorId: string
  authorName?: string | null
  authorAvatar?: string | null
  replyToId?: string | null
  editedAt?: string | null
  deleted?: boolean
  pinned?: boolean
  attachments?: Attachment[]
  insertedAt: string
  /** "default", or a line about the group (`lib/groupDm`). */
  kind?: string
  meta?: GroupLineMeta & CallLineMeta
  /** End-to-end encrypted: `content` is a fixed line for apps that cannot decrypt. */
  encrypted?: boolean
}

/** A DM as the server sends it, in the store's shape. */
function fromWire(m: WireDm, conversationId: string): Message {
  return {
    id: m.id,
    // A line about the group has no text of its own.
    content: m.content ?? '',
    channelId: conversationId,
    authorId: m.authorId,
    authorName: m.authorName || i18n.t('friends.user'),
    authorAvatar: m.authorAvatar ?? null,
    replyToId: m.replyToId ?? null,
    editedAt: m.editedAt ?? null,
    deleted: m.deleted ?? false,
    pinned: m.pinned ?? false,
    reactions: [],
    attachments: m.attachments ?? [],
    insertedAt: m.insertedAt,
    ...(isGroupLine(m.kind) ? { kind: m.kind, meta: m.meta ?? {} } : {}),
    // What a call between the two left (lib/dmCall).
    ...(m.kind === 'call' ? { kind: 'call' as const, meta: m.meta ?? {} } : {}),
    ...(m.encrypted ? { encrypted: true } : {}),
  }
}

const HISTORY_LIMIT = 50
const EMPTY_MESSAGES: Message[] = []
const EMPTY_TYPING: TypingUser[] = []

interface SendMessageOpts {
  content: string
  replyToId?: string
  attachments?: Attachment[]
  files?: File[]
}

/** A file's bytes (`Blob.arrayBuffer`, or a FileReader where it is missing). */
export function bytesOf(file: Blob): Promise<ArrayBuffer> {
  if (typeof file.arrayBuffer === 'function') return file.arrayBuffer()
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(reader.result as ArrayBuffer)
    reader.onerror = () => reject(reader.error)
    reader.readAsArrayBuffer(file)
  })
}

/** The size of a picture, when the browser can read it. */
async function dimensions(file: File): Promise<{ width?: number; height?: number }> {
  if (!file.type.startsWith('image/') || typeof createImageBitmap !== 'function') return {}
  try {
    const bitmap = await createImageBitmap(file)
    const size = { width: bitmap.width, height: bitmap.height }
    bitmap.close()
    return size
  } catch {
    return {}
  }
}

/**
 * Encrypts each file with a key of its own and uploads the encrypted bytes, in order
 * (docs/e2ee.md §7). A picture is made smaller first, as for any message: the server
 * cannot do it for bytes it cannot read. What the message carries for each file: where it
 * is, its key and hash, and its name, type, size and dimensions, which the server never
 * sees. `progress` is told how many are up.
 */
async function sealAndUpload(
  client: { sealFile(bytes: Uint8Array): Promise<{ bytes: Uint8Array; key: Uint8Array; sha256: Uint8Array }> },
  files: File[],
  progress: (done: number) => void
): Promise<EnvelopeFile[]> {
  const out: EnvelopeFile[] = []
  for (const original of files) {
    const file = await optimizeImage(original)
    const [bytes, size] = await Promise.all([bytesOf(file), dimensions(file)])
    const sealed = await client.sealFile(new Uint8Array(bytes))
    const form = new FormData()
    form.append('file', new File([sealed.bytes as Uint8Array<ArrayBuffer>], 'file.bin', { type: 'application/octet-stream' }))
    const res = await fetch('/api/upload', { method: 'POST', body: form, credentials: 'include' })
    const text = await res.text()
    if (!res.ok) throw new Error(uploadFailureMessage(res.status, text, original.name))
    const { attachment } = JSON.parse(text) as { attachment: { url: string } }
    out.push({
      url: attachment.url,
      key: sealed.key,
      sha256: sealed.sha256,
      // The envelope takes a name of at most 255 characters, none of them a control one.
      // eslint-disable-next-line no-control-regex
      name: file.name.replace(/[\u0000-\u001f\u007f]/g, '').slice(0, 255) || 'file',
      contentType: file.type || 'application/octet-stream',
      size: file.size,
      ...size,
    })
    progress(out.length)
  }
  return out
}

function useSafeQueryClient() {
  try {
    return useQueryClient()
  } catch {
    return undefined
  }
}

/** The people of a conversation, for the names in its lines (from what is already loaded). */
function peopleOf(queryClient: ReturnType<typeof useSafeQueryClient>, conversationId: string): Person[] {
  const one = queryClient?.getQueryData<Conversation>(['conversations', conversationId])
  const listed = queryClient?.getQueryData<Conversation[]>(['conversations'])?.find((c) => c.id === conversationId)
  return (one ?? listed)?.members ?? []
}

const t = (key: string, options?: Record<string, unknown>) => i18n.t(key, options)

/**
 * `encrypted`: the conversation is end-to-end encrypted (docs/e2ee.md). Its messages then
 * go and come through the encryption engine; everything else works as in any conversation.
 */
export function useDmChannel(conversationId: string | undefined, encrypted = false, waiting = false) {
  // Encrypted from the start, and not yet (docs/federation.md 9.1): a message waits.
  const waitingRef = useRef(waiting)
  waitingRef.current = waiting
  const { currentUser: user } = useAuth()
  const queryClient = useSafeQueryClient()
  const channelRef = useRef<Channel | null>(null)
  const typingTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  // Also true once anything encrypted was seen here, before the conversation's data says so.
  const encryptedRef = useRef(encrypted)
  if (encrypted) encryptedRef.current = true
  // What has to happen in order in an encrypted conversation: an item of its sequence is
  // read before the message it carries is shown, a message is sent before its echo is.
  const queueRef = useRef<Promise<unknown>>(Promise.resolve())
  const inOrder = useCallback(<T,>(work: () => Promise<T> | T): Promise<T> => {
    const next = queueRef.current.then(work, work)
    queueRef.current = next.catch(() => undefined)
    return next
  }, [])

  const messages = useMessagingStore(
    (s) => (conversationId ? s.messages[conversationId] ?? EMPTY_MESSAGES : EMPTY_MESSAGES)
  )
  const typing = useMessagingStore(
    (s) => (conversationId ? s.typing[conversationId] ?? EMPTY_TYPING : EMPTY_TYPING)
  )
  const loadingMore = useMessagingStore(
    (s) => (conversationId ? s.loadingMore[conversationId] ?? false : false)
  )
  const hasMore = useMessagingStore(
    (s) => (conversationId ? s.hasMore[conversationId] ?? false : false)
  )

  // ---------------------------------------------------------------------------
  // Load initial history via REST
  // ---------------------------------------------------------------------------
  const loadHistory = useCallback(
    async (targetConversationId: string, beforeId?: string) => {
      const store = useMessagingStore.getState()
      if (!beforeId) {
        store.setLoadingMore(targetConversationId, false)
      } else {
        store.setLoadingMore(targetConversationId, true)
      }

      try {
        const params = new URLSearchParams()
        params.set('limit', String(HISTORY_LIMIT))
        if (beforeId) params.set('before', beforeId)

        const res = await fetch(`/api/dm/${targetConversationId}/messages?${params}`, {
          credentials: 'include',
        })
        if (!res.ok) return

        const data = await res.json()
        let msgs: Message[] = (data.messages || []).map((m: WireDm) => fromWire(m, targetConversationId))
        if (encryptedRef.current || msgs.some((m) => m.encrypted)) {
          encryptedRef.current = true
          const people = peopleOf(queryClient, targetConversationId)
          msgs = await inOrder(() => showEncrypted(targetConversationId, msgs, people, !beforeId))
        }

        if (beforeId) {
          store.prependMessages(targetConversationId, msgs)
        } else {
          store.setMessages(targetConversationId, msgs)
        }
        store.setHasMore(targetConversationId, data.has_more ?? false)
      } finally {
        store.setLoadingMore(targetConversationId, false)
      }
    },
    [queryClient, inOrder]
  )

  const loadMore = useCallback(() => {
    if (!conversationId) return
    const currentMsgs = useMessagingStore.getState().messages[conversationId]
    const oldest = currentMsgs?.[0]
    if (oldest) {
      loadHistory(conversationId, oldest.id)
    }
  }, [conversationId, loadHistory])

  // ---------------------------------------------------------------------------
  // Join Phoenix channel
  // ---------------------------------------------------------------------------
  useEffect(() => {
    if (!conversationId || !user) return

    const socket = getSocket(user.id)
    socket.connect()

    const channel = socket.channel(`dm:${conversationId}`, {})
    channelRef.current = channel

    channel
      .join()
      .receive('ok', () => {
        console.info(`[Dissonance:DM] Joined dm:${conversationId} successfully`)
        loadHistory(conversationId)
        useMessagingStore.getState().clearUnread(conversationId)
      })
      .receive('error', (err: unknown) => {
        console.error(`[Dissonance:DM] Failed to join dm:${conversationId}:`, err)
      })

    // ---- incoming events ----
    // An item of an encrypted conversation's sequence: a message, an edit, or a change
    // to its devices. The engine reads it; what changed comes back through `onE2eeUpdates`.
    channel.on('e2ee_event', (payload: unknown) => {
      encryptedRef.current = true
      void inOrder(() => e2ee()?.ingest(conversationId, payload)).catch(() => undefined)
    })

    // What the engine read: an edit, a text that arrived late, a line about a device.
    const stopUpdates = onE2eeUpdates((changed, updates) => {
      if (changed !== conversationId) return
      const shown = useMessagingStore.getState().messages[conversationId] ?? []
      const next = applyUpdates(t, shown, updates, peopleOf(queryClient, conversationId))
      if (next !== shown) useMessagingStore.setState((s) => ({ messages: { ...s.messages, [conversationId]: next } }))
    })

    channel.on('new_message', (payload: WireDm) => {
      // An encrypted message: its text is what the engine decrypted from the item that
      // came just before it on this channel.
      if (payload.encrypted) {
        encryptedRef.current = true
        void inOrder(async () => deliver(await showOne(fromWire(payload, conversationId))))
        return
      }
      deliver(fromWire(payload, conversationId))
    })

    const deliver = (msg: Message) => {
      useMessagingStore.getState().appendMessage(conversationId, msg)
      useMessagingStore.getState().clearUnread(conversationId)

      queryClient?.setQueryData<Conversation[]>(['conversations'], (old) => {
        if (!old) return old
        const target = old.find((c) => c.id === conversationId)
        if (!target) {
          queryClient.invalidateQueries({ queryKey: ['conversations'] })
          return old
        }
        const updated: Conversation = {
          ...target,
          lastMessage: {
            id: msg.id,
            content: msg.content,
            authorId: msg.authorId,
            insertedAt: msg.insertedAt,
          },
        }
        const remaining = old.filter((c) => c.id !== conversationId)
        return [updated, ...remaining]
      })
    }

    // The server's word on a message: never on an encrypted one, whose edits come through
    // `e2ee_event` from its author's device; its text or previews would be the server's.
    const serverMayChange = (id: string) =>
      !(useMessagingStore.getState().messages[conversationId] ?? []).some((m) => m.id === id && m.encrypted)

    channel.on('message_edited', (payload: { id: string; content: string; editedAt: string; images?: Record<string, string> }) => {
      if (!serverMayChange(payload.id)) return
      useMessagingStore.getState().updateMessage(conversationId, payload.id, {
        content: payload.content,
        editedAt: payload.editedAt,
        images: payload.images,
      })
    })

    // Link previews arrive after the message (the server fetches them), or go away.
    channel.on('message_embeds', (payload: { id: string; embeds: LinkEmbed[] }) => {
      if (!serverMayChange(payload.id)) return
      useMessagingStore.getState().updateMessage(conversationId, payload.id, { embeds: payload.embeds })
    })

    channel.on('message_deleted', (payload: { id: string }) => {
      useMessagingStore.getState().updateMessage(conversationId, payload.id, {
        deleted: true,
        content: '[deleted]',
      })
    })

    channel.on('poll_updated', (poll: Poll) => {
      usePollStore.getState().upsertPoll(poll)
    })

    channel.on('poll_deleted', (payload: { id: string }) => {
      usePollStore.getState().removePoll(payload.id)
    })

    channel.on('message_pinned', (payload: { id: string; pinned: boolean }) => {
      useMessagingStore.getState().updateMessage(conversationId, payload.id, {
        pinned: payload.pinned ?? true,
      })
    })

    channel.on('message_unpinned', (payload: { id: string; pinned: boolean }) => {
      useMessagingStore.getState().updateMessage(conversationId, payload.id, {
        pinned: payload.pinned ?? false,
      })
    })

    channel.on(
      'typing',
      (payload: { userId: string; displayName: string; typing: boolean }) => {
        useMessagingStore.getState().setTyping(conversationId, payload.userId, payload.displayName, payload.typing)
      }
    )

    return () => {
      stopUpdates()
      channel.leave()
      channelRef.current = null
      useMessagingStore.getState().clearTyping(conversationId)
    }
    // By user id: a profile edit (new `user` object) must not rejoin the channel.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [conversationId, user?.id, loadHistory])

  // The conversation turned out to be encrypted after its history was loaded (someone
  // just turned it on, or its data arrived late): load it again, through the engine.
  const wasEncrypted = useRef(encrypted)
  useEffect(() => {
    if (!conversationId || !encrypted || wasEncrypted.current) return
    wasEncrypted.current = true
    if (channelRef.current) void loadHistory(conversationId)
  }, [conversationId, encrypted, loadHistory])

  // ---------------------------------------------------------------------------
  // Actions
  // ---------------------------------------------------------------------------
  /**
   * A message to an encrypted conversation, encrypted here: its text, and its files, each
   * encrypted with a key of its own before it is uploaded (docs/e2ee.md §7).
   */
  const sendEncrypted = useCallback(
    async ({ content, replyToId, files }: SendMessageOpts) => {
      if (!conversationId || !user) return
      const store = useMessagingStore.getState()
      const client = e2ee()
      if (!client) {
        toast.error(i18n.t('e2ee.error.unavailable'))
        useComposerStore.getState().giveBack(conversationId, content)
        return
      }

      const tempId = `temp-${Date.now()}`
      store.appendMessage(conversationId, {
        id: tempId,
        content,
        channelId: conversationId,
        authorId: user.id,
        authorName: (user as CurrentUser).displayName,
        authorAvatar: (user as CurrentUser).avatarUrl ?? null,
        replyToId: replyToId ?? null,
        editedAt: null,
        deleted: false,
        reactions: [],
        // While the files go up, the usual cards with their progress.
        attachments: (files ?? []).map((file, i) => ({
          id: `temp-att-${Date.now()}-${i}`,
          url: '',
          filename: file.name,
          size: file.size,
          contentType: file.type,
          progress: 10,
        })),
        insertedAt: new Date().toISOString(),
        pending: true,
        encrypted: true,
      })

      let sealed: EnvelopeFile[]
      try {
        sealed = await sealAndUpload(client, files ?? [], (done) => {
          const current = useMessagingStore.getState().messages[conversationId]?.find((m) => m.id === tempId)
          const attachments = current?.attachments?.map((a, i) => (i < done ? { ...a, progress: 98 } : a))
          if (attachments) store.updateMessage(conversationId, tempId, { attachments })
        })
      } catch (err) {
        store.failMessage(conversationId, tempId)
        toast.error(i18n.t('upload.failedTitle'), err instanceof Error ? err.message : undefined)
        return
      }

      try {
        const sent = await inOrder(() => client.send(conversationId, { type: 'text', text: content, attachments: sealed }, replyToId))
        // The message as the server keeps it (who, when, what it answers), with my text and files.
        const kept = sent.event.message as WireDm | undefined
        const confirmed = kept
          ? { ...fromWire(kept, conversationId), content, undecrypted: false, attachments: filesOf(fromWire(kept, conversationId).attachments ?? [], sealed) }
          : null
        const list = useMessagingStore.getState().messages[conversationId] ?? []
        if (confirmed && list.some((m) => m.id === confirmed.id && !m.pending)) {
          store.removeMessage(conversationId, tempId)
        } else {
          store.updateMessage(conversationId, tempId, confirmed ? { ...confirmed, pending: false } : { pending: false })
        }
      } catch (error) {
        store.failMessage(conversationId, tempId)
        toast.error(explain(t, error as { code?: string }, peopleOf(queryClient, conversationId)))
      }
    },
    [conversationId, user, queryClient, inOrder]
  )

  const sendMessage = useCallback(
    async ({ content, replyToId, attachments, files }: SendMessageOpts) => {
      const channel = channelRef.current
      if (!channel || !conversationId || !user) return
      if (waitingRef.current && !encryptedRef.current) {
        toast.error(i18n.t('e2ee.across.notReady'))
        useComposerStore.getState().giveBack(conversationId, content)
        return
      }
      if (encryptedRef.current) return sendEncrypted({ content, replyToId, files })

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
          channelId: conversationId,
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
        store.appendMessage(conversationId, optimistic)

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
                  const currentMsg = useMessagingStore.getState().messages[conversationId]?.find((m) => m.id === tempId)
                  if (currentMsg?.attachments) {
                    const updatedAtts = [...currentMsg.attachments]
                    if (updatedAtts[i]) {
                      updatedAtts[i] = { ...updatedAtts[i], progress: percent }
                      useMessagingStore.getState().updateMessage(conversationId, tempId, { attachments: updatedAtts })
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

          store.updateMessage(conversationId, tempId, { attachments: serializedAttachments })

          channel
            .push('new_message', { content, reply_to_id: replyToId ?? undefined, attachments: serializedAttachments })
            .receive('ok', (resp: { id: string }) => {
              playSound('sent')
              console.info(`[Dissonance:DM] new_message ACK received from dm:${conversationId}: id=${resp.id}`)
              const currentList = useMessagingStore.getState().messages[conversationId] ?? []
              const hasConfirmed = currentList.some((m) => m.id === resp.id && !m.pending)
              if (hasConfirmed) {
                store.removeMessage(conversationId, tempId)
              } else {
                store.updateMessage(conversationId, tempId, { id: resp.id, pending: false })
              }
            })
            .receive('error', (err: unknown) => {
              console.error(`[Dissonance:DM] new_message rejected by dm:${conversationId}:`, err)
              onSendRejected(conversationId, tempId, content, err, true)
            })
        } catch (err) {
          console.error(`[Dissonance:DM] Upload failed:`, err)
          toast.error(i18n.t('upload.failedTitle'), err instanceof Error ? err.message : undefined)
          store.failMessage(conversationId, tempId)
        }
        return
      }

      // Optimistic insert for text-only or pre-attached messages
      const optimistic: Message = {
        id: tempId,
        content,
        channelId: conversationId,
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

      store.appendMessage(conversationId, optimistic)

      queryClient?.setQueryData<Conversation[]>(['conversations'], (old) => {
        if (!old) return old
        const target = old.find((c) => c.id === conversationId)
        if (!target) {
          queryClient.invalidateQueries({ queryKey: ['conversations'] })
          return old
        }
        const updated: Conversation = {
          ...target,
          lastMessage: {
            id: tempId,
            content,
            authorId: user.id,
            insertedAt: optimistic.insertedAt,
          },
        }
        const remaining = old.filter((c) => c.id !== conversationId)
        return [updated, ...remaining]
      })

      const payload: Record<string, unknown> = { content }
      if (replyToId) {
        payload.reply_to_id = replyToId
      }
      if (attachments && attachments.length > 0) {
        payload.attachments = attachments
      }

      channel
        .push('new_message', payload)
        .receive('ok', (resp: { id: string }) => {
          playSound('sent')
          const currentList = useMessagingStore.getState().messages[conversationId] ?? []
          const hasConfirmed = currentList.some((m) => m.id === resp.id && !m.pending)
          if (hasConfirmed) {
            store.removeMessage(conversationId, tempId)
          } else {
            store.updateMessage(conversationId, tempId, {
              id: resp.id,
              pending: false,
            })
          }
        })
        .receive('error', (err: unknown) => {
          onSendRejected(conversationId, tempId, content, err, (attachments ?? []).length > 0)
        })
    },
    [conversationId, user, queryClient, sendEncrypted]
  )

  /** The author removes the link previews of their message. */
  const suppressEmbeds = useCallback((messageId: string) => {
    channelRef.current?.push('suppress_embeds', { message_id: messageId })
  }, [])

  const editMessage = useCallback(
    (messageId: string, content: string) => {
      const channel = channelRef.current
      if (!channel) return

      // An encrypted message: the new text goes encrypted, through the conversation's
      // sequence, and comes back to every device as an edit of that message.
      const current = conversationId ? useMessagingStore.getState().messages[conversationId]?.find((m) => m.id === messageId) : undefined
      if (conversationId && current?.encrypted) {
        const client = e2ee()
        if (!client) return toast.error(i18n.t('e2ee.error.unavailable'))
        inOrder(() => client.send(conversationId, { type: 'edit', target: messageId, text: content })).catch((error) =>
          toast.error(explain(t, error as { code?: string }, peopleOf(queryClient, conversationId)))
        )
        return
      }

      channel.push('edit_message', { message_id: messageId, content }).receive('error', toastIfRefused)
    },
    [conversationId, queryClient, inOrder]
  )

  const deleteMessage = useCallback(
    (messageId: string) => {
      // One that never reached the server (failed to send) only lives here.
      if (messageId.startsWith('temp-')) {
        if (conversationId) useMessagingStore.getState().removeMessage(conversationId, messageId)
        return
      }
      const channel = channelRef.current
      if (!channel) return

      channel.push('delete_message', { message_id: messageId })
    },
    [conversationId]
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
    const channel = channelRef.current
    if (!channel) return

    channel.push('typing_start', {})

    if (typingTimeoutRef.current) clearTimeout(typingTimeoutRef.current)
    typingTimeoutRef.current = setTimeout(() => {
      channel.push('typing_stop', {})
    }, 3000)
  }, [])

  const sendStopTyping = useCallback(() => {
    const channel = channelRef.current
    if (!channel) return

    if (typingTimeoutRef.current) {
      clearTimeout(typingTimeoutRef.current)
      typingTimeoutRef.current = null
    }
    channel.push('typing_stop', {})
  }, [])

  return {
    messages,
    typing,
    loadingMore,
    hasMore,
    loadMore,
    sendMessage,
    editMessage,
    suppressEmbeds,
    deleteMessage,
    pinMessage,
    unpinMessage,
    sendTyping,
    sendStopTyping,
  }
}
