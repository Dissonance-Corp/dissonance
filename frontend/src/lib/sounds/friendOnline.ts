import { usePresenceStore } from '@/stores/presenceStore'
import { playSound } from '@/lib/soundEffects'

/** At most one "friend online" sound in this long (several friends at once make one). */
const QUIET_MS = 3000

/**
 * Plays `friendOnline` when a friend comes online: someone who wasn't in the presence list and
 * now is. The whole list arriving at once (the first sync, or after a reconnect, which starts
 * from empty) says nothing. Returns the function that stops listening.
 */
export function watchFriendsOnline(isFriend: (userId: string) => boolean, myId: string): () => void {
  let last = 0
  return usePresenceStore.subscribe((now, before) => {
    if (now.onlineUsers === before.onlineUsers) return
    const was = before.onlineUsers
    if (!Object.keys(was).length) return
    const arrived = Object.keys(now.onlineUsers).some((id) => !(id in was) && id !== myId && isFriend(id))
    if (!arrived || Date.now() - last < QUIET_MS) return
    last = Date.now()
    playSound('friendOnline')
  })
}
