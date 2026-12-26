import { useQuery } from '@tanstack/react-query'
import type { WowCharacter } from '@/lib/wowCharacter'

export interface ProfileGame {
  name: string
  totalSeconds: number
  lastPlayedAt: string
  /** The character last seen in the game (World of Warcraft), when the user shared it. */
  character?: WowCharacter | null
  /** Their desktop app sent the game's icon (the one a voice channel shows). */
  icon?: boolean
}

/** A WoW character the player used; `key` picks it in the Armory endpoint. */
export interface ProfileWowCharacter {
  key: string
  character: WowCharacter
  lastPlayedAt: string
  /** Playing with this one right now (a heartbeat in the last minute and a half). */
  playingNow: boolean
}

export interface ProfilePerson {
  id: string
  displayName: string
  avatarUrl: string | null
}

export interface UserProfile {
  id: string
  displayName: string
  avatarUrl: string | null
  bio: string | null
  bannerColor: string | null
  memberSince: string
  isSelf: boolean
  isFriend: boolean
  friendsSince: string | null
  mutualFriends: ProfilePerson[]
  mutualServers: { id: string; name: string; iconUrl: string | null }[]
  showGameActivity: boolean
  playingNow: ProfileGame | null
  games: ProfileGame[]
  /** Every character the player used, most recent first. */
  wowCharacters?: ProfileWowCharacter[]
}

async function fetchProfile(userId: string): Promise<UserProfile> {
  const res = await fetch(`/api/users/${encodeURIComponent(userId)}/profile`, { credentials: 'include' })
  if (!res.ok) throw Object.assign(new Error(`HTTP ${res.status}`), { status: res.status })
  const body = await res.json()
  return body.data as UserProfile
}

export function useUserProfile(userId: string | null) {
  return useQuery({
    queryKey: ['profile', userId],
    queryFn: () => fetchProfile(userId as string),
    enabled: Boolean(userId),
    staleTime: 30_000,
    retry: false,
  })
}

export async function clearGameHistory(): Promise<void> {
  const res = await fetch('/api/me/games', { method: 'DELETE', credentials: 'include' })
  if (!res.ok) throw new Error(`HTTP ${res.status}`)
}
