/**
 * Server permission bits — must match backend/lib/dissonance/servers/permissions.ex.
 */

export const PERMISSIONS = {
  manageServer: 1 << 0,
  manageChannels: 1 << 1,
  manageInvites: 1 << 2,
  manageMembers: 1 << 3,
  deleteMessages: 1 << 4,
  sendMessages: 1 << 5,
  attachFiles: 1 << 6,
  connectVoice: 1 << 7,
  speakVoice: 1 << 8,
  video: 1 << 9,
  manageRoles: 1 << 10,
  manageSounds: 1 << 11,
  manageEmojis: 1 << 12,
  muteMembers: 1 << 13,
  moveMembers: 1 << 14,
} as const

/**
 * Acting on other people: never on @everyone (R8), whose holders rank below everyone. Same
 * as the backend's `Permissions.moderation_permissions`.
 */
export const MODERATION_PERMISSIONS =
  PERMISSIONS.manageMembers | PERMISSIONS.deleteMessages | PERMISSIONS.muteMembers | PERMISSIONS.moveMembers

export function hasPermission(perms: number, bit: number) {
  return (perms & bit) === bit
}

export interface PermissionInfo {
  bit: number
  /** Translation key of the name; its description is `${label}Hint`. */
  label: string
  /** Shown but not enforced by the backend yet. */
  comingSoon?: boolean
}

/** Grouped like the native app's `permissions::GENERAL / TEXT / VOICE`; titles are translation keys. */
export const PERMISSION_GROUPS: { title: string; permissions: PermissionInfo[] }[] = [
  {
    title: 'permissions.groups.general',
    permissions: [
      { bit: PERMISSIONS.manageServer, label: 'permissions.manageServer' },
      { bit: PERMISSIONS.manageRoles, label: 'permissions.manageRoles' },
      { bit: PERMISSIONS.manageChannels, label: 'permissions.manageChannels' },
      { bit: PERMISSIONS.manageInvites, label: 'permissions.manageInvites' },
      // Kick, ban, timeouts and the list of bans (native shows no "soon" badge here either).
      { bit: PERMISSIONS.manageMembers, label: 'permissions.manageMembers' },
    ],
  },
  {
    title: 'permissions.groups.text',
    permissions: [
      { bit: PERMISSIONS.sendMessages, label: 'permissions.sendMessages' },
      { bit: PERMISSIONS.attachFiles, label: 'permissions.attachFiles', comingSoon: true },
      { bit: PERMISSIONS.deleteMessages, label: 'permissions.deleteMessages' },
    ],
  },
  {
    title: 'permissions.groups.voice',
    permissions: [
      { bit: PERMISSIONS.connectVoice, label: 'permissions.connectVoice' },
      { bit: PERMISSIONS.speakVoice, label: 'permissions.speakVoice' },
      { bit: PERMISSIONS.muteMembers, label: 'permissions.muteMembers' },
      { bit: PERMISSIONS.moveMembers, label: 'permissions.moveMembers' },
      { bit: PERMISSIONS.video, label: 'permissions.video' },
      { bit: PERMISSIONS.manageSounds, label: 'permissions.manageSounds' },
      { bit: PERMISSIONS.manageEmojis, label: 'permissions.manageEmojis' },
    ],
  },
]

const ALL_PERMISSIONS = Object.values(PERMISSIONS).reduce((a, b) => a | b, 0)

export interface RoleSuggestion {
  key: 'admin' | 'moderator'
  /** Translation key of the role's name (created in the viewer's language) and, with `Hint`, of what it can do. */
  label: string
  /** English name: a server created before R7 already has this role. */
  englishName: string
  color: string
  permissions: number
}

/**
 * Roles the roles screen suggests (R7): new servers only get @everyone, and the owner creates
 * these with one click if they want. Same permissions the backend used to seed.
 */
export const ROLE_SUGGESTIONS: RoleSuggestion[] = [
  {
    key: 'admin',
    label: 'serverSettings.roles.suggest.admin',
    englishName: 'Admin',
    color: '#E74C3C',
    permissions: ALL_PERMISSIONS & ~PERMISSIONS.manageServer,
  },
  {
    key: 'moderator',
    label: 'serverSettings.roles.suggest.moderator',
    englishName: 'Moderator',
    color: '#3498DB',
    permissions:
      PERMISSIONS.deleteMessages |
      PERMISSIONS.manageInvites |
      PERMISSIONS.sendMessages |
      PERMISSIONS.attachFiles |
      PERMISSIONS.connectVoice |
      PERMISSIONS.speakVoice |
      PERMISSIONS.muteMembers |
      PERMISSIONS.moveMembers,
  },
]

/** Swatches offered in the role editor (Discord's palette). */
export const ROLE_COLORS = [
  '#1ABC9C', '#2ECC71', '#3498DB', '#9B59B6', '#E91E63',
  '#F1C40F', '#E67E22', '#E74C3C', '#95A5A6', '#607D8B',
  '#11806A', '#1F8B4C', '#206694', '#71368A', '#AD1457',
  '#C27C0E', '#A84300', '#992D22', '#979C9F', '#546E7A',
]
