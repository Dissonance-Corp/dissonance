import { act, renderHook, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useMessagingStore } from '@/stores/messagingStore'
import { useComposerStore } from '@/stores/composerStore'
import { fakeSocket, resetFakeSocket } from '@/test/fakeSocket'
import type { E2ee, UpdatesListener } from '@/e2ee/client'
import type { Body, Notice, StoredMessage, Update } from '@/e2ee/protocol'
import { startE2ee, stopE2ee } from '@/e2ee/session'
import i18n from '@/i18n'

const me = { id: 'u1', displayName: 'Ana', avatarUrl: null }

vi.mock('@/lib/socket', () => ({ getSocket: () => fakeSocket }))
vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: me }) }))
// Pictures are made smaller before they are encrypted; here they go as they are.
vi.mock('@/lib/imageOptimize', () => ({ optimizeImage: async (file: File) => file }))

import { bytesOf, useDmChannel } from './useDmChannel'

const PLACEHOLDER = 'Mensagem criptografada. Atualize o Dissonance para ler.'

// What the server keeps of an encrypted message: everything but its text.
const wire = (id: string, extra: Record<string, unknown> = {}) => ({
  id,
  content: PLACEHOLDER,
  encrypted: true,
  conversationId: 'd1',
  authorId: 'u2',
  authorName: 'Bia',
  authorAvatar: null,
  attachments: [],
  replyToId: null,
  editedAt: null,
  deleted: false,
  pinned: false,
  insertedAt: '2026-11-15T10:00:00Z',
  ...extra,
})

const text = (value: string, edited = false): Body => ({ type: 'text', text: value, attachments: [], edited })
const stored = (messageId: string, seq: number, body: Body, author = 'u2'): StoredMessage => ({ messageId, conversationId: 'd1', seq, author, body })

/** The encryption engine, as the hook sees it: what it keeps, and what it was asked. */
class FakeEngine {
  kept = new Map<string, StoredMessage>()
  told: Notice[] = []
  asked: string[] = []
  listeners = new Set<UpdatesListener>()
  failSend: unknown = null

  open = async () => ({ deviceId: 'dev1' })
  onUpdates = (listener: UpdatesListener) => {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }
  tell(updates: Update[]) {
    for (const listener of this.listeners) listener('d1', updates)
  }
  check = async (conversation: string) => (this.asked.push(`check ${conversation}`), [])
  sync = async () => []
  messages = async () => [...this.kept.values()].sort((a, b) => a.seq - b.seq)
  notices = async () => this.told
  message = async (id: string) => (this.asked.push(`message ${id}`), this.kept.get(id))
  // Reading an item is what makes its message readable.
  ingest = async (_conversation: string, event: { messageId: string; seq: number; says: string }) => {
    this.asked.push(`ingest ${event.messageId}`)
    await Promise.resolve()
    this.kept.set(event.messageId, stored(event.messageId, event.seq, text(event.says)))
    return []
  }
  sealed: Uint8Array[] = []
  sealFile = async (bytes: Uint8Array) => {
    this.sealed.push(bytes)
    // Not the real thing (the crate is tested on its own): something that is not the file.
    return { bytes: bytes.map((b) => b ^ 0xff), key: new Uint8Array(32).fill(this.sealed.length), sha256: new Uint8Array(32).fill(100 + this.sealed.length) }
  }
  envelopes: unknown[] = []
  send = async (_conversation: string, envelope: { type: string; text: string; target?: string; attachments?: { url: string }[] }, replyTo?: string) => {
    this.envelopes.push(envelope)
    this.asked.push(`send ${envelope.type} ${envelope.text}${replyTo ? ` re ${replyTo}` : ''}`)
    if (this.failSend) throw this.failSend
    if (envelope.type === 'edit') {
      const update: Update = { kind: 'message', message: stored(envelope.target ?? '', 1, text(envelope.text, true), 'u1') }
      this.tell([update])
      return { updates: [update], event: { seq: 9, generation: 0, kind: 'edit', epoch: 1 } }
    }
    this.kept.set('z', stored('z', 9, text(envelope.text), 'u1'))
    // The server lists the files the message holds, as it serves them.
    const served = (envelope.attachments ?? []).map((a, i) => ({
      id: `f${i}`,
      url: a.url.replace('/uploads/', '/uploads/a/') + '?e=1&s=x',
      filename: 'encrypted.bin',
      size: 9,
      contentType: 'application/octet-stream',
    }))
    const message = wire('z', { authorId: 'u1', authorName: 'Ana', replyToId: replyTo ?? null, attachments: served })
    return { updates: [], event: { seq: 9, generation: 0, kind: 'message', epoch: 1, messageId: 'z', message } }
  }
  close() {}
  signOut = async () => undefined
}

const messages = () => useMessagingStore.getState().messages.d1 ?? []
const shown = () => messages().map((m) => m.content)
let engine: FakeEngine

beforeEach(() => {
  resetFakeSocket()
  useMessagingStore.setState({ messages: {}, unread: {}, typing: {}, hasMore: {} })
  engine = new FakeEngine()
  engine.kept.set('b', stored('b', 5, text('até as 9 ☕')))
  startE2ee('u1', () => engine as unknown as E2ee)
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => ({ ok: true, json: async () => ({ messages: [wire('a'), wire('b'), wire('p', { encrypted: false, content: 'em claro' })], has_more: false }) }))
  )
})

afterEach(() => {
  stopE2ee()
  vi.unstubAllGlobals()
})

async function joined(encrypted = true) {
  const hook = renderHook(({ on }) => useDmChannel('d1', on), { initialProps: { on: encrypted } })
  const ch = fakeSocket.channels['dm:d1']
  act(() => ch.joinPush.reply('ok', {}))
  await waitFor(() => expect(messages()).toHaveLength(3))
  return { hook, ch }
}

describe('useDmChannel in an encrypted conversation', () => {
  it('shows what this browser decrypted, and says why where it has nothing', async () => {
    await joined()
    // Opening the conversation catches up with it first.
    expect(engine.asked[0]).toBe('check d1')
    expect(messages().map((m) => [m.id, m.content, m.undecrypted ?? false])).toEqual([
      ['a', i18n.t('e2ee.beforeJoin'), true],
      ['b', 'até as 9 ☕', false],
      // From before encryption was turned on: as it always was.
      ['p', 'em claro', false],
    ])
    expect(shown().join(' ')).not.toContain(PLACEHOLDER)
  })

  it('puts the lines about devices where they happened', async () => {
    engine.told = [{ conversationId: 'd1', seq: 7, kind: 'deviceAdded', user: 'u2', device: 'dev2', by: 'u2/dev2' }]
    const hook = renderHook(() => useDmChannel('d1', true))
    act(() => fakeSocket.channels['dm:d1'].joinPush.reply('ok', {}))
    await waitFor(() => expect(messages()).toHaveLength(4))
    expect(messages().at(-1)).toMatchObject({ kind: 'e2ee_device_added', authorId: 'u2' })
    hook.unmount()
  })

  it('reads an item before showing the message it carries', async () => {
    const { ch } = await joined()
    // The server sends both, in this order; the hook must not look the text up too early.
    act(() => {
      ch.emit('e2ee_event', { messageId: 'c', seq: 6, says: 'combinado' })
      ch.emit('new_message', wire('c'))
    })
    await waitFor(() => expect(messages()).toHaveLength(4))
    expect(messages().at(-1)).toMatchObject({ id: 'c', content: 'combinado', undecrypted: false, encrypted: true })
    expect(engine.asked.slice(-2)).toEqual(['ingest c', 'message c'])
  })

  it('sends through the engine, never as plain text', async () => {
    const { hook, ch } = await joined()
    await act(() => hook.result.current.sendMessage({ content: 'segredo', replyToId: 'b' }))
    await waitFor(() => expect(messages().at(-1)).toMatchObject({ id: 'z', content: 'segredo', pending: false, encrypted: true, replyToId: 'b' }))
    expect(engine.asked).toContain('send text segredo re b')
    expect(ch.pushes.some((p) => p.event === 'new_message')).toBe(false)

    // Its echo from the server does not show it twice.
    act(() => ch.emit('new_message', wire('z', { authorId: 'u1', authorName: 'Ana' })))
    await waitFor(() => expect(engine.asked).toContain('message z'))
    expect(messages().filter((m) => m.content === 'segredo')).toHaveLength(1)
  })

  it('says so when a message could not be sent, and keeps it as failed', async () => {
    const { hook } = await joined()
    engine.failSend = Object.assign(new Error('rate_limited'), { code: 'Server' })
    await act(() => hook.result.current.sendMessage({ content: 'rápido demais' }))
    await waitFor(() => expect(messages().at(-1)).toMatchObject({ content: 'rápido demais', failed: true }))
  })

  it('encrypts each file before it is uploaded, and shows the message with them', async () => {
    const { hook, ch } = await joined()
    const uploads: Array<{ name: string; type: string; bytes: number[] }> = []
    const history = fetch as unknown as (...args: unknown[]) => Promise<unknown>
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string, init?: RequestInit) => {
        if (url !== '/api/upload') return history(url, init)
        const file = (init?.body as FormData).get('file') as File
        uploads.push({ name: file.name, type: file.type, bytes: Array.from(new Uint8Array(await bytesOf(file))) })
        const path = `/uploads/00000000-0000-4000-8000-${String(uploads.length).padStart(12, '0')}.bin`
        return { ok: true, status: 200, text: async () => JSON.stringify({ attachment: { url: path } }) }
      })
    )
    const photo = new File([new Uint8Array([1, 2, 3])], 'praia.png', { type: 'image/png' })
    const notes = new File(['notas'], 'notas.txt', { type: 'text/plain' })
    await act(() => hook.result.current.sendMessage({ content: 'olha', files: [photo, notes] }))
    await waitFor(() => expect(messages().at(-1)).toMatchObject({ id: 'z', pending: false }))

    // What went up: encrypted bytes, under a name and type that say nothing.
    expect(uploads.map((u) => [u.name, u.type])).toEqual([
      ['file.bin', 'application/octet-stream'],
      ['file.bin', 'application/octet-stream'],
    ])
    expect(uploads[0].bytes).toEqual([254, 253, 252])
    expect(engine.sealed.map((b) => Array.from(b))).toEqual([[1, 2, 3], Array.from(new TextEncoder().encode('notas'))])
    // What the message carries: where each one is, how to open it, and what it is.
    expect(engine.envelopes.at(-1)).toMatchObject({
      type: 'text',
      text: 'olha',
      attachments: [
        { url: expect.stringMatching(/1\.bin$/), name: 'praia.png', contentType: 'image/png', size: 3, key: new Uint8Array(32).fill(1) },
        { url: expect.stringMatching(/2\.bin$/), name: 'notas.txt', contentType: 'text/plain', size: 5 },
      ],
    })
    // Shown with the names from the envelope, downloaded through the server's links. A type is
    // kept only for what the app shows by itself; any other file is an opaque download
    // (`shownType`: the type is the sender's word, and a `blob:` of it would be of this origin).
    expect(messages().at(-1)?.attachments?.map((a) => [a.filename, a.contentType, a.url.includes('/uploads/a/'), Boolean(a.sealed)])).toEqual([
      ['praia.png', 'image/png', true, true],
      ['notas.txt', 'application/octet-stream', true, true],
    ])
    expect(ch.pushes.some((p) => p.event === 'new_message')).toBe(false)
  })

  it('keeps the message as failed when a file could not be uploaded, and sends nothing', async () => {
    const { hook } = await joined()
    const refusal = JSON.stringify({ error: 'File exceeds maximum upload size', maxBytes: 1, kind: 'file' })
    vi.stubGlobal('fetch', vi.fn(async () => ({ ok: false, status: 413, text: async () => refusal })))
    await act(() => hook.result.current.sendMessage({ content: 'grande', files: [new File(['x'], 'big.zip', { type: 'application/zip' })] }))
    await waitFor(() => expect(messages().at(-1)).toMatchObject({ content: 'grande', failed: true }))
    expect(engine.asked.some((a) => a.startsWith('send'))).toBe(false)
  })

  it('edits an encrypted message through the engine, and a plain one as before', async () => {
    const { hook, ch } = await joined()
    act(() => {
      hook.result.current.editMessage('b', 'até as 10')
      hook.result.current.editMessage('p', 'ainda em claro')
    })
    await waitFor(() => expect(messages().find((m) => m.id === 'b')?.content).toBe('até as 10'))
    expect(messages().find((m) => m.id === 'b')?.editedAt).toBeTruthy()
    expect(engine.asked).toContain('send edit até as 10')
    expect(ch.pushes.filter((p) => p.event === 'edit_message').map((p) => p.payload)).toEqual([{ message_id: 'p', content: 'ainda em claro' }])
  })

  it('takes no text or link previews from the server for an encrypted message', async () => {
    const { ch } = await joined()
    const embeds = [{ url: 'https://evil.example', title: 'x' }]
    act(() => {
      ch.emit('message_edited', { id: 'b', content: 'phishing', editedAt: '2026-11-15T11:00:00Z', images: { 'https://a': 'https://evil.example/i.png' } })
      ch.emit('message_embeds', { id: 'b', embeds })
      // A plain message from before the encryption: as always.
      ch.emit('message_edited', { id: 'p', content: 'editada', editedAt: '2026-11-15T11:00:00Z' })
      ch.emit('message_embeds', { id: 'p', embeds })
    })
    const b = messages().find((m) => m.id === 'b')
    expect([b?.content, b?.editedAt, b?.embeds, b?.images]).toEqual(['até as 9 ☕', null, undefined, undefined])
    expect(messages().find((m) => m.id === 'p')).toMatchObject({ content: 'editada', embeds })
  })

  it('shows a line when the engine reports a change of devices', async () => {
    await joined()
    act(() => engine.tell([{ kind: 'notice', notice: { conversationId: 'd1', seq: 8, kind: 'rejoined' } }]))
    expect(messages().at(-1)).toMatchObject({ kind: 'e2ee_rejoined' })
  })

  it('loads the conversation again when encryption is turned on while it is open', async () => {
    const { hook } = await joined(false)
    // Its messages were already encrypted in the history, so they were read through the engine.
    expect(shown()).toContain('até as 9 ☕')
    const before = (fetch as unknown as { mock: { calls: unknown[] } }).mock.calls.length
    hook.rerender({ on: true })
    await waitFor(() => expect((fetch as unknown as { mock: { calls: unknown[] } }).mock.calls.length).toBe(before + 1))
  })

  it('says the messages cannot be read here when the engine is not running', async () => {
    stopE2ee()
    const { hook } = await joined()
    expect(messages().slice(0, 2).map((m) => [m.content, m.undecrypted])).toEqual(
      Array(2).fill([i18n.t('e2ee.unreadable'), true])
    )
    await act(() => hook.result.current.sendMessage({ content: 'não vai' }))
    expect(messages()).toHaveLength(3)
    expect(useComposerStore.getState().take('d1')).toBe('não vai')
  })
})
