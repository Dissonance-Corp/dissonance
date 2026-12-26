import { describe, expect, it, vi } from 'vitest'
import type { QueryClient } from '@tanstack/react-query'
import { forgetServer, isOnServer, refreshServer, removedNoticeKey } from './serverChanged'

/** `listed`: the ids in the cached server list (undefined = the list was never loaded). */
function fakeClient(listed?: string[]) {
  const invalidateQueries = vi.fn()
  const getQueryData = vi.fn(() => listed?.map((id) => ({ id })))
  return { client: { invalidateQueries, getQueryData } as unknown as QueryClient, invalidateQueries }
}

const keys = (spy: ReturnType<typeof vi.fn>) => spy.mock.calls.map(([arg]) => arg.queryKey)

describe('refreshServer', () => {
  it('refreshes the channel list, server detail and roles of that server only', () => {
    const t = fakeClient()
    refreshServer(t.client, { serverId: 's1' })

    expect(keys(t.invalidateQueries)).toEqual(
      expect.arrayContaining([
        ['channels', 's1'],
        ['server', 's1'],
        ['roles', 's1'],
        ['memberOverview', 's1'],
        ['server-activity'],
      ])
    )
    expect(keys(t.invalidateQueries)).not.toContainEqual(['channels'])
  })

  it('refreshes every server when the event carries no server id', () => {
    const t = fakeClient()
    refreshServer(t.client, {})

    expect(keys(t.invalidateQueries)).toEqual(expect.arrayContaining([['channels'], ['server'], ['roles']]))
  })

  it('refetches the server list when the server is not in it (joined on another device)', () => {
    const t = fakeClient(['s1'])
    refreshServer(t.client, { serverId: 's2' })

    expect(keys(t.invalidateQueries)).toContainEqual(['servers'])
  })

  it('leaves the server list alone when the server is already in it, or the list was never loaded', () => {
    const known = fakeClient(['s1'])
    refreshServer(known.client, { serverId: 's1' })
    expect(keys(known.invalidateQueries)).not.toContainEqual(['servers'])

    const unloaded = fakeClient()
    refreshServer(unloaded.client, { serverId: 's1' })
    expect(keys(unloaded.invalidateQueries)).not.toContainEqual(['servers'])
  })
})

describe('server_removed', () => {
  it('drops what was cached about the server and refetches the list', () => {
    const invalidateQueries = vi.fn()
    const removeQueries = vi.fn()
    forgetServer({ invalidateQueries, removeQueries } as unknown as QueryClient, 's1')

    expect(keys(removeQueries)).toEqual(
      expect.arrayContaining([
        ['server', 's1'],
        ['channels', 's1'],
        ['roles', 's1'],
      ])
    )
    expect(keys(invalidateQueries)).toContainEqual(['servers'])
  })

  it('says why, except when I left on my own', () => {
    expect(removedNoticeKey('kicked')).toBe('serverRemoved.kicked')
    expect(removedNoticeKey('banned')).toBe('serverRemoved.banned')
    expect(removedNoticeKey('deleted')).toBe('serverRemoved.deleted')
    expect(removedNoticeKey('left')).toBeNull()
    expect(removedNoticeKey(undefined)).toBeNull()
  })

  it('knows when the screen shows that server', () => {
    expect(isOnServer('/app/servers/s1', 's1')).toBe(true)
    expect(isOnServer('/app/servers/s1/channels/c2', 's1')).toBe(true)
    expect(isOnServer('/app/servers/s10/channels/c2', 's1')).toBe(false)
    expect(isOnServer('/app/dm', 's1')).toBe(false)
  })
})
