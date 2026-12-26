import type { VoiceParticipant } from '@/stores/voiceStore'
import type { UserPresenceInfo } from '@/lib/presenceState'

/**
 * Who is in a voice room, for the screens that list it.
 *
 * Two sources know about the room and they must not take turns:
 *  - Presence (Phoenix) says WHO is in it. It is the same for everyone, inside or outside,
 *    and it already lists the person the moment they click "join".
 *  - LiveKit says what is happening in the media room (speaking, camera, live, tracks). It
 *    only exists once the connection is up, and is empty while connecting or re-joining.
 *
 * So the list is always presence's people, enriched with LiveKit's data for whoever LiveKit
 * already knows, plus anyone LiveKit sees that presence has not caught up with yet. Nobody
 * disappears while the media connection is being (re)built, and nobody is listed twice.
 * The order is stable: by when they entered the room, then by identity.
 */
export function mergeRoomRoster(
  participants: VoiceParticipant[],
  present: UserPresenceInfo[],
  /** Who is using this screen: they are the local participant even before LiveKit says so. */
  selfId?: string | null
): VoiceParticipant[] {
  const self = selfId?.toLowerCase()
  const byId = new Map<string, VoiceParticipant>()
  const joinedAt = new Map<string, number>()

  for (const u of present) {
    const id = u.userId.toLowerCase()
    if (u.voiceJoinedAt != null) joinedAt.set(id, u.voiceJoinedAt)
    byId.set(id, {
      identity: u.userId,
      name: u.displayName ?? '',
      isLocal: id === self,
      isSpeaking: false,
      isMuted: Boolean(u.isMuted),
      isDeafened: Boolean(u.isDeafened),
      isVideoEnabled: Boolean(u.isVideo),
      isScreenSharing: Boolean(u.isSharing),
    })
  }

  // LiveKit's view wins for whoever it knows: it has the live tracks.
  for (const p of participants) {
    const id = p.identity.toLowerCase()
    const fromPresence = byId.get(id)
    byId.set(id, fromPresence && !p.name ? { ...p, name: fromPresence.name } : p)
  }

  const order = (id: string) => joinedAt.get(id) ?? Number.MAX_SAFE_INTEGER
  return [...byId.entries()]
    .sort(([a], [b]) => order(a) - order(b) || a.localeCompare(b))
    .map(([, p]) => p)
}
