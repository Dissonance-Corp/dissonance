import type { PresenceGame } from '@/lib/wowCharacter'

/** One connection's entry in the Phoenix presence list (the backend's meta). */
export interface PresenceMeta {
  display_name?: string
  avatar_url?: string | null
  status?: string
  voice_channel_id?: string | null
  voice_muted?: boolean
  voice_deafened?: boolean
  voice_sharing?: boolean
  /** Their camera is on in the call. */
  voice_video?: boolean
  /** Silenced by a moderator in this server's calls. */
  voice_server_muted?: boolean
  voice_joined_at?: number | null
  /** The game being played and, for WoW, the character (the server checks it). */
  game?: {
    game: string
    name?: string
    race?: string
    race_file?: string
    class_file?: string
    level?: number
    faction?: string
    zone?: string
    since?: number
    updated_at?: number
    steam_app_id?: number
    icon?: boolean
  } | null
  mobile?: boolean
  online_at?: number
}

export interface UserPresenceInfo {
  userId: string
  displayName?: string
  avatarUrl?: string | null
  status: string
  voiceChannelId?: string | null
  isMuted?: boolean
  isDeafened?: boolean
  /** Sharing their screen inside `voiceChannelId`. */
  isSharing?: boolean
  /** Their camera is on inside `voiceChannelId`. */
  isVideo?: boolean
  /** Silenced by a moderator: the microphone stays off until a moderator lifts it. */
  isServerMuted?: boolean
  /** When they entered `voiceChannelId` (Unix seconds); null when not in voice. */
  voiceJoinedAt?: number | null
  /** The game they are playing (with class and level for WoW), when they chose to share it. */
  game?: PresenceGame | null
  /** At least one of their connections is a phone or tablet. */
  isMobile?: boolean
  onlineAt?: number
}

export function gameFromMeta(meta: PresenceMeta['game']): PresenceGame | null {
  if (!meta || typeof meta.game !== 'string' || meta.game === '') return null
  const text = (v: unknown) => (typeof v === 'string' && v !== '' ? v : undefined)
  return {
    game: meta.game,
    name: text(meta.name),
    race: text(meta.race),
    raceFile: text(meta.race_file),
    classFile: text(meta.class_file),
    level: typeof meta.level === 'number' ? meta.level : undefined,
    faction: text(meta.faction),
    zone: text(meta.zone),
    since: typeof meta.since === 'number' ? meta.since : undefined,
    updatedAt: typeof meta.updated_at === 'number' ? meta.updated_at : undefined,
    steamAppId:
      typeof meta.steam_app_id === 'number' && Number.isInteger(meta.steam_app_id) && meta.steam_app_id > 0
        ? meta.steam_app_id
        : undefined,
    icon: meta.icon === true ? true : undefined,
  }
}

/**
 * One person from all their connections (tabs, phone + computer). The call they are in
 * comes from whichever connection is in one; the rest from the most recent connection.
 */
export function presenceInfoFromMetas(userId: string, metas: PresenceMeta[]): UserPresenceInfo | null {
  const voiceMeta = metas.find((m) => Boolean(m.voice_channel_id))
  const primaryMeta = voiceMeta || metas[metas.length - 1] || metas[0]
  if (!primaryMeta) return null

  const idLower = userId.toLowerCase()
  return {
    userId: idLower,
    displayName: primaryMeta.display_name,
    avatarUrl: primaryMeta.avatar_url,
    status: primaryMeta.status || 'online',
    voiceChannelId: voiceMeta ? voiceMeta.voice_channel_id : (primaryMeta.voice_channel_id ?? null),
    isMuted: Boolean(voiceMeta ? voiceMeta.voice_muted : primaryMeta.voice_muted),
    isDeafened: Boolean(voiceMeta ? voiceMeta.voice_deafened : primaryMeta.voice_deafened),
    isSharing: Boolean(voiceMeta ? voiceMeta.voice_sharing : primaryMeta.voice_sharing),
    isVideo: Boolean(voiceMeta?.voice_video),
    isServerMuted: Boolean(voiceMeta?.voice_server_muted),
    voiceJoinedAt: (voiceMeta ?? primaryMeta).voice_joined_at ?? null,
    game: gameFromMeta(metas.find((m) => m.game)?.game),
    isMobile: metas.some((m) => m.mobile === true),
    onlineAt: primaryMeta.online_at,
  }
}

function sameInfo(a: UserPresenceInfo, b: UserPresenceInfo): boolean {
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]) as Set<keyof UserPresenceInfo>
  for (const key of keys) {
    if (key === 'game') {
      if (JSON.stringify(a.game ?? null) !== JSON.stringify(b.game ?? null)) return false
    } else if (a[key] !== b[key]) {
      return false
    }
  }
  return true
}

/**
 * Applies a freshly computed presence map on top of the current one without disturbing
 * what did not change: a person who is the same keeps the very same object (so the rows
 * that show them do not re-render), and when nothing changed the previous map itself is
 * returned. Only the people who joined, left or changed get a new entry.
 */
export function reconcileOnlineUsers(
  previous: Record<string, UserPresenceInfo>,
  next: Record<string, UserPresenceInfo>
): Record<string, UserPresenceInfo> {
  let changed = Object.keys(previous).length !== Object.keys(next).length
  const result: Record<string, UserPresenceInfo> = {}

  for (const [id, info] of Object.entries(next)) {
    const before = previous[id]
    if (before && sameInfo(before, info)) {
      result[id] = before
    } else {
      result[id] = info
      changed = true
    }
  }

  return changed ? result : previous
}

/** Who is in a voice channel, in a stable order: by when they entered, then by id. */
export function usersInVoiceChannel(
  onlineUsers: Record<string, UserPresenceInfo>,
  channelId: string | null | undefined
): UserPresenceInfo[] {
  if (!channelId) return []
  const target = String(channelId).toLowerCase()
  return Object.values(onlineUsers)
    .filter((u) => Boolean(u.voiceChannelId) && String(u.voiceChannelId).toLowerCase() === target)
    .sort(
      (a, b) =>
        (a.voiceJoinedAt ?? Number.MAX_SAFE_INTEGER) - (b.voiceJoinedAt ?? Number.MAX_SAFE_INTEGER) ||
        a.userId.localeCompare(b.userId)
    )
}
