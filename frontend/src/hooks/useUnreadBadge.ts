import { useEffect } from 'react'
import { getDesktopBridge } from '@/lib/gameActivity'
import { useFocusStore } from '@/stores/focusStore'
import { useMessagingStore } from '@/stores/messagingStore'

/** Sum of the unread counts, leaving out channels the user silenced (focus mode). */
export function totalUnread(unread: Record<string, number>, muted: Record<string, string>): number {
  let total = 0
  for (const [channelId, count] of Object.entries(unread)) {
    if (!muted[channelId] && count > 0) total += count
  }
  return total
}

/** Mirrors the unread count onto the desktop app icon. Does nothing in a regular browser. */
export function useUnreadBadge() {
  const unread = useMessagingStore((s) => s.unread)
  const muted = useFocusStore((s) => s.muted)
  const total = totalUnread(unread, muted)

  useEffect(() => {
    getDesktopBridge()?.setUnreadCount?.(total)
  }, [total])

  // Logging out or closing the app must not leave a stale badge behind.
  useEffect(() => () => getDesktopBridge()?.setUnreadCount?.(0), [])
}
