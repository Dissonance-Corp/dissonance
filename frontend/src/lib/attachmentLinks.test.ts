import { act, renderHook, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  expiresAt,
  isPrivateUpload,
  pathOf,
  requestFreshLink,
  resetAttachmentLinksForTests,
  useAttachmentUrl,
} from './attachmentLinks'

const FILE = '/uploads/a/6d0b8f8e-0000-4000-8000-000000000001.png'
const inHours = (h: number) => Math.floor(Date.now() / 1000) + h * 3600
const link = (e: number, s = 'sig') => `${FILE}?e=${e}&s=${s}`

function mockServer(fresh: (url: string) => string | undefined) {
  const fn = vi.fn(async (_input: RequestInfo | URL, init?: RequestInit) => {
    const { urls } = JSON.parse(String(init?.body)) as { urls: string[] }
    const links: Record<string, string> = {}
    for (const u of urls) {
      const f = fresh(u)
      if (f) links[u] = f
    }
    return new Response(JSON.stringify({ links }), { status: 200, headers: { 'Content-Type': 'application/json' } })
  })
  vi.stubGlobal('fetch', fn)
  return fn
}

beforeEach(() => resetAttachmentLinksForTests())
afterEach(() => {
  vi.unstubAllGlobals()
  vi.useRealTimers()
})

describe('attachment links', () => {
  it('tells private attachments from everything else', () => {
    expect(isPrivateUpload(FILE)).toBe(true)
    expect(isPrivateUpload(link(inHours(30)))).toBe(true)
    expect(isPrivateUpload(`https://chat.example.com${FILE}?e=1&s=x`)).toBe(true)
    expect(isPrivateUpload('/uploads/old.png')).toBe(false)
    expect(isPrivateUpload('https://example.com/x.png')).toBe(false)
    expect(isPrivateUpload(null)).toBe(false)
    expect(pathOf(`https://chat.example.com${FILE}?e=1#x`)).toBe(FILE)
    expect(expiresAt(link(1_800_000_000))).toBe(1_800_000_000_000)
    expect(expiresAt(FILE)).toBeNull()
  })

  it('renews a refused link once, in one batched request, and every user of the file updates', async () => {
    const fresh = link(inHours(40), 'new')
    const server = mockServer(() => fresh)
    const stale = link(inHours(20))

    const a = renderHook(() => useAttachmentUrl(stale))
    const b = renderHook(() => useAttachmentUrl(`https://chat.example.com${stale}`))
    expect(a.result.current.src).toBe(stale)

    act(() => {
      a.result.current.onError()
      a.result.current.onError()
      b.result.current.onError()
    })

    await waitFor(() => expect(a.result.current.src).toBe(fresh))
    expect(b.result.current.src).toBe(fresh)
    expect(server).toHaveBeenCalledTimes(1)
    const body = JSON.parse(String(server.mock.calls[0][1]?.body)) as { urls: string[] }
    expect(body.urls).toHaveLength(2)
  })

  it('renews a link that is about to expire without waiting for an error', async () => {
    const fresh = link(inHours(40), 'new')
    const server = mockServer(() => fresh)
    const { result } = renderHook(() => useAttachmentUrl(link(Math.floor(Date.now() / 1000) + 60)))

    await waitFor(() => expect(result.current.src).toBe(fresh))
    expect(server).toHaveBeenCalledTimes(1)
  })

  it('leaves public files alone and never loops on a file the server keeps refusing', async () => {
    const server = mockServer(() => undefined)
    const pub = renderHook(() => useAttachmentUrl('/uploads/old.png'))
    act(() => pub.result.current.onError())
    expect(pub.result.current.src).toBe('/uploads/old.png')

    const denied = link(inHours(20))
    const { result } = renderHook(() => useAttachmentUrl(denied))
    act(() => result.current.onError())
    await waitFor(() => expect(server).toHaveBeenCalledTimes(1))
    act(() => result.current.onError())
    requestFreshLink(denied)
    await new Promise((r) => setTimeout(r, 80))
    expect(server).toHaveBeenCalledTimes(1)
    expect(result.current.src).toBe(denied)
  })

  it('never swaps a fresher link for an older one', async () => {
    const older = link(inHours(25), 'older')
    mockServer(() => older)
    const current = link(inHours(40))
    const { result } = renderHook(() => useAttachmentUrl(current))
    act(() => result.current.onError())
    await new Promise((r) => setTimeout(r, 80))
    expect(result.current.src).toBe(current)
  })
})
