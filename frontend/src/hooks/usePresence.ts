import { useEffect } from 'react'
import { useAuth } from '@/hooks/useAuth'
import {
  usePresenceStore,
  initGlobalPresence,
  updateGlobalVoiceChannel,
  updateGlobalStatus,
  getStatusLabel,
  getStatusColor,
  type UserPresenceInfo,
} from '@/stores/presenceStore'

export {
  updateGlobalVoiceChannel,
  updateGlobalStatus,
  getStatusLabel,
  getStatusColor,
  type UserPresenceInfo,
}

export function usePresence() {
  const { currentUser: user } = useAuth()
  const onlineUsers = usePresenceStore((state) => state.onlineUsers)
  const isUserOnline = usePresenceStore((state) => state.isUserOnline)
  const getUserStatus = usePresenceStore((state) => state.getUserStatus)
  const getUsersInVoiceChannel = usePresenceStore((state) => state.getUsersInVoiceChannel)

  useEffect(() => {
    initGlobalPresence(user?.id ?? null)
    // Reconnect only when the signed-in user changes; a status change is pushed over
    // the open connection instead.
  }, [user?.id])

  return {
    onlineUsers,
    isUserOnline,
    getUserStatus,
    getUsersInVoiceChannel,
  }
}
