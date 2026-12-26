// @vitest-environment node
import { describe, expect, it } from 'vitest'
import { E2ee, E2eeError, type WorkerLike } from './client'
import type { Answer, FromPage, ToPage, Update } from './protocol'

const update: Update = { kind: 'notice', notice: { conversationId: 'conv', seq: 3, kind: 'rejoined' } }

/** A worker that answers what the test tells it to. */
class FakeWorker implements WorkerLike {
  heard: (message: ToPage) => void = () => {}
  failed: () => void = () => {}
  received: FromPage[] = []
  terminated = false
  answer: (op: string, args: unknown[]) => Answer | undefined = () => ({ ok: [] })

  listen(heard: (message: ToPage) => void, failed: () => void) {
    this.heard = heard
    this.failed = failed
  }
  postMessage(message: FromPage) {
    this.received.push(message)
    if (message.type !== 'call') return
    const answer = this.answer(message.op, message.args)
    if (answer) queueMicrotask(() => this.heard({ type: 'answer', id: message.id, ...answer }))
  }
  terminate() {
    this.terminated = true
  }
}

describe('the page side of end-to-end encryption', () => {
  it('starts the worker for the account and passes calls through', async () => {
    const worker = new FakeWorker()
    const e2ee = new E2ee('ana', worker)
    worker.answer = (op) => (op === 'open' ? { ok: { deviceId: 'd1' } } : { ok: [update] })

    expect(await e2ee.open()).toEqual({ deviceId: 'd1' })
    expect(await e2ee.enable('conv')).toEqual([update])
    await e2ee.send('conv', { type: 'text', text: 'oi' }, 'm0')
    expect(worker.received).toEqual([
      { type: 'start', userId: 'ana' },
      { type: 'call', id: 1, op: 'open', args: [] },
      { type: 'call', id: 2, op: 'enable', args: ['conv', false] },
      { type: 'call', id: 3, op: 'send', args: ['conv', { type: 'text', text: 'oi' }, 'm0'] },
    ])
  })

  it('rejects with the reason the engine gave', async () => {
    const worker = new FakeWorker()
    const e2ee = new E2ee('ana', worker)
    worker.answer = () => ({ error: { code: 'MembersWithoutDevices', message: 'someone has no device', users: ['bruno'] } })
    const failure = await e2ee.enable('conv').catch((e) => e)
    expect(failure).toBeInstanceOf(E2eeError)
    expect(failure).toMatchObject({ code: 'MembersWithoutDevices', message: 'someone has no device', users: ['bruno'] })
  })

  it('tells listeners what changed, until they stop listening', () => {
    const worker = new FakeWorker()
    const e2ee = new E2ee('ana', worker)
    const heard: string[] = []
    const stop = e2ee.onUpdates((conversationId, updates) => heard.push(`${conversationId}:${updates.length}`))
    worker.heard({ type: 'updates', conversationId: 'conv', updates: [update] })
    stop()
    worker.heard({ type: 'updates', conversationId: 'conv', updates: [update, update] })
    expect(heard).toEqual(['conv:1'])
  })

  it('fails what is waiting when the worker cannot run', async () => {
    const worker = new FakeWorker()
    const e2ee = new E2ee('ana', worker)
    worker.answer = () => undefined
    const waiting = e2ee.check('conv')
    worker.failed()
    await expect(waiting).rejects.toMatchObject({ code: 'Unavailable' })
    await expect(e2ee.open()).rejects.toMatchObject({ code: 'Unavailable' })
  })

  it('stops with the page', async () => {
    const worker = new FakeWorker()
    const e2ee = new E2ee('ana', worker)
    worker.answer = () => undefined
    const waiting = e2ee.messages('conv')
    e2ee.close()
    await expect(waiting).rejects.toMatchObject({ code: 'Closed' })
    await expect(e2ee.sync('conv')).rejects.toMatchObject({ code: 'Closed' })
    expect(worker.terminated).toBe(true)
  })

  it('has the worker seal and open files itself, and passes their bytes both ways', async () => {
    const worker = new FakeWorker()
    const e2ee = new E2ee('ana', worker)
    const sent: FromPage[] = []
    worker.postMessage = (message: FromPage) => {
      sent.push(message)
      if (message.type === 'seal') {
        const ok = { bytes: message.bytes, key: new Uint8Array(32), sha256: new Uint8Array(32) }
        queueMicrotask(() => worker.heard({ type: 'answer', id: message.id, ok }))
      }
      if (message.type === 'open') {
        queueMicrotask(() => worker.heard({ type: 'answer', id: message.id, error: { code: 'Unreadable', message: 'not the file' } }))
      }
    }
    const sealed = await e2ee.sealFile(new Uint8Array([1, 2]))
    expect(Array.from(sealed.bytes)).toEqual([1, 2])
    await expect(e2ee.openFile('/uploads/a/x.bin', new Uint8Array(32), new Uint8Array(32))).rejects.toMatchObject({ code: 'Unreadable' })
    expect(sent.map((m) => m.type)).toEqual(['seal', 'open'])
    expect(sent[1]).toMatchObject({ url: '/uploads/a/x.bin' })
  })
})
