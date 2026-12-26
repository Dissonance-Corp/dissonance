import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'
import type { Message } from '@/stores/messagingStore'
import type { E2ee, UpdatesListener } from './client'
import type { StoredMessage, Update } from './protocol'
import { decrypted, e2ee, onE2eeUpdates, openFile, showEncrypted, showOne, signOutE2ee, startE2ee, stopE2ee, useE2eeStore } from './session'

const settle = () => new Promise((resolve) => setTimeout(resolve, 0))

const kept: StoredMessage = {
  messageId: 'm1',
  conversationId: 'conv',
  seq: 3,
  author: 'ana',
  body: { type: 'text', text: 'até as 9', attachments: [], edited: false },
}

const message = (id: string): Message => ({
  id,
  content: 'Mensagem criptografada. Atualize o Dissonance para ler.',
  channelId: 'conv',
  authorId: 'ana',
  authorName: 'Ana',
  authorAvatar: null,
  replyToId: null,
  editedAt: null,
  deleted: false,
  reactions: [],
  insertedAt: '2026-11-15T10:00:00Z',
  encrypted: true,
})

/** The client, as this file uses it. */
function fakeClient(open: () => Promise<{ deviceId: string }> = async () => ({ deviceId: 'd1' })) {
  const listeners = new Set<UpdatesListener>()
  const client = {
    open,
    onUpdates: (listener: UpdatesListener) => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    check: vi.fn(async () => []),
    messages: vi.fn(async () => [kept]),
    notices: vi.fn(async () => []),
    message: vi.fn(async (id: string) => (id === 'm1' ? kept : undefined)),
    signOut: vi.fn(async () => undefined),
    close: vi.fn(),
  }
  const tell = (updates: Update[]) => listeners.forEach((listener) => listener('conv', updates))
  return { client, tell, as: client as unknown as E2ee }
}

beforeEach(() => i18n.changeLanguage('en'))
afterEach(() => {
  stopE2ee()
})

describe('end-to-end encryption for the signed-in account', () => {
  it('opens the device in the background and says when it is ready', async () => {
    expect(useE2eeStore.getState().status).toBe('off')
    const { as } = fakeClient()
    startE2ee('ana', () => as)
    expect(useE2eeStore.getState().status).toBe('starting')
    expect(e2ee()).toBe(as)
    await settle()
    expect(useE2eeStore.getState().status).toBe('ready')

    // The same account again changes nothing; another account starts over.
    const again = vi.fn(() => as)
    startE2ee('ana', again)
    expect(again).not.toHaveBeenCalled()
    const other = fakeClient()
    startE2ee('bruno', () => other.as)
    expect(e2ee()).toBe(other.as)
  })

  it('says so when encryption cannot run here, and still answers', async () => {
    const { as } = fakeClient(() => Promise.reject(Object.assign(new Error('old server'), { code: 'Unsupported' })))
    startE2ee('ana', () => as)
    await settle()
    expect(useE2eeStore.getState().status).toBe('unavailable')

    // No workers at all in this browser.
    stopE2ee()
    startE2ee('ana', () => {
      throw new ReferenceError('Worker is not defined')
    })
    expect(useE2eeStore.getState().status).toBe('unavailable')
    expect(e2ee()).toBeNull()
    expect(await decrypted('m1')).toBeUndefined()
    const [shown] = await showEncrypted('conv', [message('m1')], [], true)
    expect(shown).toMatchObject({ content: 'This message could not be decrypted on this device.', undecrypted: true })
  })

  it('shows a page through the engine: catches up first, only for the newest page', async () => {
    const { client, as } = fakeClient()
    startE2ee('ana', () => as)
    const page = await showEncrypted('conv', [message('m1'), message('m2')], [], true)
    expect(client.check).toHaveBeenCalledWith('conv')
    expect(page.map((m) => m.content)).toEqual(['até as 9', 'This message was sent before this device joined the encrypted conversation.'])

    await showEncrypted('conv', [message('m1')], [], false)
    expect(client.check).toHaveBeenCalledTimes(1)
    expect((await showOne(message('m1'))).content).toBe('até as 9')
    const plain = { ...message('m9'), encrypted: false, content: 'em claro' }
    expect(await showOne(plain)).toBe(plain)
  })

  it('still shows the page when catching up fails', async () => {
    const { client, as } = fakeClient()
    client.check.mockRejectedValueOnce(new Error('offline'))
    startE2ee('ana', () => as)
    expect((await showEncrypted('conv', [message('m1')], [], true))[0].content).toBe('até as 9')
  })

  it('passes on what changed, to whoever is listening, whichever client is running', async () => {
    const heard: string[] = []
    const stop = onE2eeUpdates((conversation, updates) => heard.push(`${conversation}:${updates.length}`))
    const first = fakeClient()
    startE2ee('ana', () => first.as)
    first.tell([{ kind: 'message', message: kept }])
    stop()
    first.tell([{ kind: 'message', message: kept }])
    expect(heard).toEqual(['conv:1'])
  })

  it('signs the device out before the session ends, without holding the sign-out back', async () => {
    const { client, as } = fakeClient()
    startE2ee('ana', () => as)
    await signOutE2ee()
    expect(client.signOut).toHaveBeenCalled()
    expect(client.close).toHaveBeenCalled()
    expect(e2ee()).toBeNull()
    expect(useE2eeStore.getState().status).toBe('off')

    // An engine that never answers does not keep the person signed in.
    const stuck = fakeClient()
    stuck.client.signOut.mockReturnValue(new Promise(() => {}))
    startE2ee('ana', () => stuck.as)
    await signOutE2ee(10)
    expect(e2ee()).toBeNull()
    // And with nothing running there is nothing to do.
    await signOutE2ee()
  })
})

// A decrypted file becomes a `blob:` of the app's own origin: its type decides whether a
// browser runs it as a page.
describe('opening a file of an encrypted message', () => {
  const sealed = (n: number) => ({ key: new Uint8Array(32).fill(n), sha256: new Uint8Array(32).fill(n) })
  const file = (n: number, contentType: string) => ({ id: `f${n}`, url: `/uploads/a/${n}.bin`, filename: 'x', size: 3, contentType, sealed: sealed(n) })

  // jsdom has no object URLs: the blobs are kept here instead.
  const real = { create: URL.createObjectURL, revoke: URL.revokeObjectURL }
  let made: Blob[]
  beforeEach(() => {
    made = []
    URL.createObjectURL = (blob: Blob | MediaSource) => `blob:test/${made.push(blob as Blob)}`
    URL.revokeObjectURL = () => undefined
    const { client, as } = fakeClient()
    Object.assign(client, { openFile: vi.fn(async () => new Uint8Array([1, 2, 3])) })
    startE2ee('ana', () => as)
  })
  afterEach(() => {
    stopE2ee()
    URL.createObjectURL = real.create
    URL.revokeObjectURL = real.revoke
  })

  it('never gives the blob a type that can carry scripts, whatever the sender called the file', async () => {
    const types = ['image/svg+xml', 'text/html', 'application/xhtml+xml', 'IMAGE/SVG+XML;charset=utf-8', '']
    for (const [n, type] of types.entries()) await openFile(file(n + 1, type), '/uploads/a/x.bin')
    expect(made.map((blob) => blob.type)).toEqual(types.map(() => 'application/octet-stream'))
  })

  it('keeps the type of a picture, audio or video', async () => {
    await openFile(file(1, 'image/png'), '/uploads/a/x.bin')
    await openFile(file(2, 'audio/webm;codecs=opus'), '/uploads/a/x.bin')
    expect(made.map((blob) => blob.type)).toEqual(['image/png', 'audio/webm'])
  })
})
