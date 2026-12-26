import { create } from 'zustand'
import { PERMISSIONS, hasPermission } from '@/lib/permissions'
import { useVoiceStore } from '@/stores/voiceStore'

export type FeatureKey =
  | 'video'
  | 'live'
  | 'speakVoice'
  | 'manageChannels'
  | 'manageRoles'
  | 'manageSounds'
  | 'manageEmojis'
  | 'manageServer'

export interface FeaturePermissionMapping {
  key: FeatureKey
  bit: number
  titleKey: string
  hintKey: string
}

export const FEATURE_PERMISSIONS: readonly FeaturePermissionMapping[] = [
  { key: 'video', bit: PERMISSIONS.video, titleKey: 'permissionNotice.videoTitle', hintKey: 'permissionNotice.videoHint' },
  { key: 'live', bit: PERMISSIONS.video, titleKey: 'permissionNotice.liveTitle', hintKey: 'permissionNotice.liveHint' },
  { key: 'speakVoice', bit: PERMISSIONS.speakVoice, titleKey: 'permissionNotice.speakVoiceTitle', hintKey: 'permissionNotice.speakVoiceHint' },
  { key: 'manageChannels', bit: PERMISSIONS.manageChannels, titleKey: 'permissionNotice.manageChannelsTitle', hintKey: 'permissionNotice.manageChannelsHint' },
  { key: 'manageRoles', bit: PERMISSIONS.manageRoles, titleKey: 'permissionNotice.manageRolesTitle', hintKey: 'permissionNotice.manageRolesHint' },
  { key: 'manageSounds', bit: PERMISSIONS.manageSounds, titleKey: 'permissionNotice.manageSoundsTitle', hintKey: 'permissionNotice.manageSoundsHint' },
  { key: 'manageEmojis', bit: PERMISSIONS.manageEmojis, titleKey: 'permissionNotice.manageEmojisTitle', hintKey: 'permissionNotice.manageEmojisHint' },
  { key: 'manageServer', bit: PERMISSIONS.manageServer, titleKey: 'permissionNotice.manageServerTitle', hintKey: 'permissionNotice.manageServerHint' },
] as const

export interface PermissionUnlockNotice {
  id: string
  serverId: string
  permissionBit: number
  featureKey: FeatureKey
  titleKey: string
  hintKey: string
  timestamp: number
}

interface PermissionState {
  /** Effective permission bitmasks keyed by serverId */
  serverPermissions: Record<string, number>
  /** Active contextual notices for newly unlocked features */
  unlockedNotices: PermissionUnlockNotice[]
  /** Notice IDs already dismissed in this session */
  dismissedNoticeIds: Set<string>

  setServerPermissions: (
    serverId: string,
    permissions: number,
    options?: { skipNotices?: boolean }
  ) => void
  getServerPermissions: (serverId: string) => number
  hasServerPermission: (serverId: string, bit: number) => boolean
  dismissNotice: (id: string) => void
  clearNoticesForServer: (serverId: string) => void
  reset: () => void
}

export const usePermissionStore = create<PermissionState>((set, get) => ({
  serverPermissions: {},
  unlockedNotices: [],
  dismissedNoticeIds: new Set<string>(),

  setServerPermissions: (serverId, permissions, options) => {
    const prevPerms = get().serverPermissions[serverId]
    const dismissed = get().dismissedNoticeIds
    const newNotices: PermissionUnlockNotice[] = []

    // If permissions are updated (and wasn't initial/skipped), compute newly gained permissions
    if (prevPerms !== undefined && !options?.skipNotices) {
      const gainedBits = permissions & ~prevPerms
      const now = Date.now()

      for (const feature of FEATURE_PERMISSIONS) {
        if ((gainedBits & feature.bit) === feature.bit) {
          const noticeId = `${serverId}:${feature.key}`
          if (!dismissed.has(noticeId)) {
            newNotices.push({
              id: noticeId,
              serverId,
              permissionBit: feature.bit,
              featureKey: feature.key,
              titleKey: feature.titleKey,
              hintKey: feature.hintKey,
              timestamp: now,
            })
          }
        }
      }
    }

    set((state) => {
      // Merge notices without duplicates
      const existingFiltered = state.unlockedNotices.filter(
        (n) => !newNotices.some((added) => added.id === n.id)
      )
      return {
        serverPermissions: {
          ...state.serverPermissions,
          [serverId]: permissions,
        },
        unlockedNotices: [...existingFiltered, ...newNotices],
      }
    })

    // Sync with voice store if current voice call is in this server
    const voiceState = useVoiceStore.getState()
    if (voiceState.activeServerId === serverId) {
      const canVideo = hasPermission(permissions, PERMISSIONS.video)
      const canSpeak = hasPermission(permissions, PERMISSIONS.speakVoice) && !voiceState.serverMuted
      voiceState.setCanVideo(canVideo)
      voiceState.setCanSpeak(canSpeak)
    }
  },

  getServerPermissions: (serverId) => {
    return get().serverPermissions[serverId] ?? 0
  },

  hasServerPermission: (serverId, bit) => {
    const perms = get().serverPermissions[serverId] ?? 0
    return hasPermission(perms, bit)
  },

  dismissNotice: (id) => {
    set((state) => {
      const newDismissed = new Set(state.dismissedNoticeIds)
      newDismissed.add(id)
      return {
        unlockedNotices: state.unlockedNotices.filter((n) => n.id !== id),
        dismissedNoticeIds: newDismissed,
      }
    })
  },

  clearNoticesForServer: (serverId) => {
    set((state) => ({
      unlockedNotices: state.unlockedNotices.filter((n) => n.serverId !== serverId),
    }))
  },

  reset: () => {
    set({
      serverPermissions: {},
      unlockedNotices: [],
      dismissedNoticeIds: new Set<string>(),
    })
  },
}))
