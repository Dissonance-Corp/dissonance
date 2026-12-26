/**
 * Helpers for the server list icons: voice activity and unread seeding.
 */

import type { UserPresenceInfo } from '@/stores/presenceStore'

export interface ServerActivity {
  voiceChannels: { channelId: string; serverId: string }[]
  unread: { channelId: string; serverId: string; count: number }[]
}

/** serverId -> ids (lowercase) of its voice channels. */
export function voiceChannelsByServer(activity: ServerActivity | undefined): Record<string, Set<string>> {
  const map: Record<string, Set<string>> = {}
  for (const v of activity?.voiceChannels ?? []) {
    ;(map[v.serverId] ??= new Set()).add(v.channelId.toLowerCase())
  }
  return map
}

/** serverId -> true when at least one person is connected to one of its voice channels. */
export function serversWithVoiceActivity(
  voiceByServer: Record<string, Set<string>>,
  onlineUsers: Record<string, UserPresenceInfo>
): Record<string, boolean> {
  const inVoice = new Set<string>()
  for (const u of Object.values(onlineUsers)) {
    if (u.voiceChannelId) inVoice.add(String(u.voiceChannelId).toLowerCase())
  }

  const result: Record<string, boolean> = {}
  for (const [serverId, channels] of Object.entries(voiceByServer)) {
    for (const id of channels) {
      if (inVoice.has(id)) {
        result[serverId] = true
        break
      }
    }
  }
  return result
}
