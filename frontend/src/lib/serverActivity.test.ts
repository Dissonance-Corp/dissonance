import { describe, it, expect } from 'vitest'
import { serversWithVoiceActivity, voiceChannelsByServer, type ServerActivity } from './serverActivity'
import type { UserPresenceInfo } from '@/stores/presenceStore'

const activity: ServerActivity = {
  voiceChannels: [
    { channelId: 'AAA-voice', serverId: 's1' },
    { channelId: 'bbb-voice', serverId: 's2' },
    { channelId: 'ccc-voice', serverId: 's2' },
  ],
  unread: [],
}

function user(id: string, voiceChannelId?: string | null): UserPresenceInfo {
  return { userId: id, status: 'online', voiceChannelId }
}

describe('voiceChannelsByServer', () => {
  it('groups voice channels by server, lowercased', () => {
    const map = voiceChannelsByServer(activity)
    expect([...map.s1]).toEqual(['aaa-voice'])
    expect([...map.s2].sort()).toEqual(['bbb-voice', 'ccc-voice'])
  })

  it('handles missing data', () => {
    expect(voiceChannelsByServer(undefined)).toEqual({})
  })
})

describe('serversWithVoiceActivity', () => {
  const byServer = voiceChannelsByServer(activity)

  it('is true only for servers that have someone in a voice channel', () => {
    const result = serversWithVoiceActivity(byServer, {
      u1: user('u1', 'ccc-voice'),
      u2: user('u2', null),
      u3: user('u3'),
    })
    expect(result).toEqual({ s2: true })
  })

  it('matches channel ids regardless of case', () => {
    expect(serversWithVoiceActivity(byServer, { u1: user('u1', 'aaa-VOICE') })).toEqual({ s1: true })
  })

  it('ignores people connected to channels of unknown servers', () => {
    expect(serversWithVoiceActivity(byServer, { u1: user('u1', 'other-voice') })).toEqual({})
  })

  it('is empty when nobody is in voice', () => {
    expect(serversWithVoiceActivity(byServer, {})).toEqual({})
  })
})
