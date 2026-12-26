import { act, renderHook, waitFor } from '@testing-library/react'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const presence = vi.hoisted(() => ({
  updateGlobalStatus: vi.fn(),
  updateGlobalProfile: vi.fn(),
  onStatusPreference: vi.fn(),
}))
const stopPush = vi.hoisted(() => vi.fn(async () => {}))
const clearVoiceSession = vi.hoisted(() => vi.fn())

vi.mock('@/stores/presenceStore', () => presence)
vi.mock('@/lib/pushNotifications', () => ({ stopPush }))
vi.mock('@/lib/voiceSession', () => ({ clearVoiceSession }))

import { AuthProvider, useAuth } from './useAuth'

const ana = { id: 'u1', email: null, username: 'ana', displayName: 'Ana', avatarUrl: null, status: 'online', role: 'member' }

function respond(status: number, body: unknown = {}) {
  return { ok: status >= 200 && status < 300, status, json: async () => body }
}

let calls: { url: string; init?: RequestInit }[]
let meStatus: number

function start() {
  const client = new QueryClient()
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>
      <AuthProvider>{children}</AuthProvider>
    </QueryClientProvider>
  )
  return renderHook(() => useAuth(), { wrapper })
}

beforeEach(() => {
  calls = []
  meStatus = 200
  Object.values(presence).forEach((f) => f.mockReset())
  stopPush.mockClear()
  clearVoiceSession.mockClear()
  vi.stubGlobal(
    'fetch',
    vi.fn(async (url: string, init?: RequestInit) => {
      calls.push({ url, init })
      if (url === '/api/me' && (!init?.method || init.method === 'GET')) return respond(meStatus, { data: ana })
      return respond(204)
    })
  )
})

afterEach(() => vi.unstubAllGlobals())

describe('useAuth', () => {
  it('signed in: the user from /api/me', async () => {
    const { result } = start()
    expect(result.current.isLoading).toBe(true)
    await waitFor(() => expect(result.current.isLoading).toBe(false))
    expect(result.current.isAuthenticated).toBe(true)
    expect(result.current.currentUser?.displayName).toBe('Ana')
  })

  it('signed out (401) or the server failing: no user, no crash', async () => {
    for (const status of [401, 500]) {
      meStatus = status
      const { result, unmount } = start()
      await waitFor(() => expect(result.current.isLoading).toBe(false))
      expect(result.current.isAuthenticated).toBe(false)
      expect(result.current.currentUser).toBeNull()
      unmount()
    }
  })

  it('a status choice goes over the open connection, not HTTP', async () => {
    presence.updateGlobalStatus.mockReturnValue(true)
    const { result } = start()
    await waitFor(() => expect(result.current.isAuthenticated).toBe(true))

    await act(() => result.current.updateStatus('dnd'))
    expect(presence.updateGlobalStatus).toHaveBeenCalledWith('dnd')
    await waitFor(() => expect(result.current.currentUser?.status).toBe('dnd'))
    expect(calls.some((c) => c.init?.method === 'PATCH')).toBe(false)
  })

  it('without a connection it is saved over HTTP; "offline" means invisible', async () => {
    presence.updateGlobalStatus.mockReturnValue(false)
    const { result } = start()
    await waitFor(() => expect(result.current.isAuthenticated).toBe(true))

    await act(() => result.current.updateStatus('offline'))
    const patch = calls.find((c) => c.init?.method === 'PATCH')!
    expect(JSON.parse(String(patch.init!.body))).toEqual({ status: 'invisible' })
    await waitFor(() => expect(result.current.currentUser?.status).toBe('invisible'))
  })

  it('a new name shows at once, reaches presence and is saved', async () => {
    const { result } = start()
    await waitFor(() => expect(result.current.isAuthenticated).toBe(true))

    await act(() => result.current.updateUser({ displayName: 'Ana Clara' }))
    await waitFor(() => expect(result.current.currentUser?.displayName).toBe('Ana Clara'))
    expect(presence.updateGlobalProfile).toHaveBeenCalledWith('Ana Clara', null)
    expect(JSON.parse(String(calls.find((c) => c.init?.method === 'PATCH')!.init!.body))).toMatchObject({ displayName: 'Ana Clara' })
  })

  it('logout ends the call, unregisters push, then ends the session', async () => {
    const assign = vi.fn()
    vi.stubGlobal('location', { ...window.location, set href(v: string) { assign(v) } })
    const { result } = start()
    await waitFor(() => expect(result.current.isAuthenticated).toBe(true))

    await act(() => result.current.logout())
    expect(clearVoiceSession).toHaveBeenCalled()
    expect(stopPush).toHaveBeenCalled()
    expect(calls.at(-1)).toMatchObject({ url: '/auth/logout', init: { method: 'DELETE' } })
    expect(assign).toHaveBeenCalledWith('/app')
  })

  it('useAuth outside the provider is a programming error', () => {
    expect(() => renderHook(() => useAuth())).toThrow()
  })
})
