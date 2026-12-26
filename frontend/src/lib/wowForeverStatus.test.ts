import { describe, expect, it } from 'vitest'
import { cameBack, parseWowForeverStatus } from './wowForeverStatus'

describe('cameBack', () => {
  it('only from down to online', () => {
    expect(cameBack('offline', 'online')).toBe(true)
    expect(cameBack('degraded', 'online')).toBe(true)
    expect(cameBack(undefined, 'online')).toBe(false)
    expect(cameBack('unknown', 'online')).toBe(false)
    expect(cameBack('online', 'online')).toBe(false)
    expect(cameBack('offline', 'degraded')).toBe(false)
  })
})

describe('parseWowForeverStatus', () => {
  it('keeps the known fields', () => {
    const s = parseWowForeverStatus({
      status: 'online',
      checkedAt: '2026-12-08T15:33:51Z',
      rulesets: [
        { id: 'normal', name: 'Normal', status: 'online' },
        { id: 'pvp', name: 'PvP', status: 'weird' },
        { id: 'x' },
      ],
      trackerUrl: 'https://worldofwarcraft.blizzard.com/en-us/forever/us/server-status',
    })
    expect(s?.status).toBe('online')
    expect(s?.rulesets).toEqual([
      { id: 'normal', name: 'Normal', status: 'online' },
      { id: 'pvp', name: 'PvP', status: 'unknown' },
    ])
    expect(s?.checkedAt?.toISOString()).toBe('2026-12-08T15:33:51.000Z')
  })

  it('never links outside Blizzard', () => {
    expect(parseWowForeverStatus({ status: 'offline', trackerUrl: 'https://evil.example' })?.trackerUrl).toMatch(
      /^https:\/\/worldofwarcraft\.blizzard\.com\//,
    )
  })

  it('unknown for anything else', () => {
    expect(parseWowForeverStatus({})?.status).toBe('unknown')
    expect(parseWowForeverStatus(null)).toBeNull()
  })
})
