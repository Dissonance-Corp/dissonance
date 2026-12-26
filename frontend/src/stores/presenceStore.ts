import { create } from 'zustand'
import { Presence, type Channel } from 'phoenix'
import { getSocket } from '@/lib/socket'
import { isMobileDevice } from '@/lib/device'
import { createActivityDetector, type ActivityDetector } from '@/lib/activityDetector'
import { useVoiceStore } from '@/stores/voiceStore'
import i18n from '@/i18n'
import type { WowCharacter } from '@/lib/wowCharacter'
import {
  presenceInfoFromMetas,
  reconcileOnlineUsers,
  usersInVoiceChannel,
  type PresenceMeta,
  type UserPresenceInfo,
} from '@/lib/presenceState'

export type { UserPresenceInfo } from '@/lib/presenceState'

interface PresenceState {
  onlineUsers: Record<string, UserPresenceInfo>
  setOnlineUsers: (users: Record<string, UserPresenceInfo>) => void
  isUserOnline: (userId: string) => boolean
  getUserStatus: (userId: string) => string
  getUsersInVoiceChannel: (channelId: string) => UserPresenceInfo[]
}

export function getStatusLabel(status: string | undefined | null): string {
  switch (status) {
    case 'online':
    case 'away':
    case 'dnd':
    case 'invisible':
      return i18n.t(`status.${status}`)
    default:
      return i18n.t('status.offline')
  }
}

export function getStatusColor(status: string | undefined | null): string {
  switch (status) {
    case 'online':
      return '#35C98A'
    case 'away':
      return '#F4B942'
    case 'dnd':
      return '#F04747'
    case 'invisible':
    case 'offline':
    default:
      return '#858B98'
  }
}

/** The status the user chose by hand. Stored on the server; idle is never one of them. */
export type StatusPreference = 'online' | 'away' | 'dnd' | 'invisible'

function asPreference(status: unknown): StatusPreference | null {
  return status === 'online' || status === 'away' || status === 'dnd' || status === 'invisible' ? status : null
}

let activeChannel: Channel | null = null
let currentUser: string | null = null
let detector: ActivityDetector | null = null
/** Idle flag of this device, sent in every (re)join so the server never starts from a stale one. */
let currentIdle = false
/** Told whenever the server says what the stored preference is (join, another session changed it). */
let preferenceListener: ((status: StatusPreference) => void) | null = null

/**
 * Registers who wants to know the stored status preference: the server answers the join with
 * it and pushes `status_preference` when another session of the same user changes it.
 */
export function onStatusPreference(listener: ((status: StatusPreference) => void) | null) {
  preferenceListener = listener
}

function stopActivityDetection() {
  detector?.stop()
  detector = null
  currentIdle = false
}

function startActivityDetection() {
  if (detector) return
  detector = createActivityDetector({
    onChange: (idle) => {
      currentIdle = idle
      // Only the idle flag of this device goes out; the server decides what it means for
      // the status (it ignores it unless the preference is "online").
      if (activeChannel) activeChannel.push('set_idle', { idle })
    },
  })
  detector.start()
}

export const usePresenceStore = create<PresenceState>((set, get) => ({
  onlineUsers: {},

  setOnlineUsers: (onlineUsers) => set({ onlineUsers }),

  isUserOnline: (userId) => {
    if (!userId) return false
    const id = userId.toLowerCase()
    const user = get().onlineUsers[id] || get().onlineUsers[userId]
    return !!user && user.status !== 'offline' && user.status !== 'invisible'
  },

  getUserStatus: (userId) => {
    if (!userId) return 'offline'
    const id = userId.toLowerCase()
    const user = get().onlineUsers[id] || get().onlineUsers[userId]
    if (!user) return 'offline'
    return user.status || 'online'
  },

  getUsersInVoiceChannel: (channelId) => usersInVoiceChannel(get().onlineUsers, channelId),
}))

/** True when the person is online and at least one of their connections is a phone or tablet. */
export function useUserIsMobile(userId: string | null | undefined): boolean {
  return usePresenceStore((s) => {
    if (!userId) return false
    const user = s.onlineUsers[userId.toLowerCase()] || s.onlineUsers[userId]
    return !!user && user.isMobile === true && user.status !== 'offline' && user.status !== 'invisible'
  })
}

export function initGlobalPresence(userId: string | null) {
  if (!userId) {
    stopActivityDetection()
    if (activeChannel) {
      activeChannel.leave()
      activeChannel = null
      currentUser = null
      usePresenceStore.getState().setOnlineUsers({})
    }
    return
  }

  if (activeChannel && currentUser === userId) {
    return
  }

  if (activeChannel) {
    activeChannel.leave()
  }

  currentUser = userId
  const socket = getSocket(userId)
  socket.connect()

  // The join params are a function: Phoenix calls it on every (re)join, so a reconnecting
  // client announces the call it is in together with its connection, never "out of the room"
  // first. A phone/tablet says so too, so the others see it on the avatar.
  const channel = socket.channel('presence:global', () => ({
    mobile: isMobileDevice(),
    idle: currentIdle,
    ...(currentVoiceChannelId ? { voice: voiceStatePayload() } : {}),
  }))
  activeChannel = channel
  // Another session of this user changed the stored preference.
  channel.on('status_preference', (payload: { status?: unknown }) => {
    const status = asPreference(payload?.status)
    if (status) preferenceListener?.(status)
  })
  const presence = new Presence(channel)

  // `presence_state` replaces the local state (Phoenix reconciles it by connection) and each
  // `presence_diff` adds or removes only who joined or left. The store gets the same: only
  // the people who changed get a new entry, everyone else keeps their object.
  function syncState() {
    const state: Record<string, UserPresenceInfo> = {}
    presence.list((userId, { metas }) => {
      const info = presenceInfoFromMetas(userId, (metas || []) as PresenceMeta[])
      if (info) state[info.userId] = info
    })
    const store = usePresenceStore.getState()
    store.setOnlineUsers(reconcileOnlineUsers(store.onlineUsers, state))
  }

  presence.onSync(() => {
    syncState()
  })

  channel
    .join()
    .receive('ok', (reply: { status?: unknown } | undefined) => {
      console.info('[Dissonance:Presence] Successfully joined presence:global channel')
      // The stored preference is the truth after a (re)connect, whatever the page remembered.
      const status = asPreference(reply?.status)
      if (status) preferenceListener?.(status)
      startActivityDetection()
      // A rejoin while the app is in the background must not look like "in use".
      if (!appActive && activeChannel) activeChannel.push('set_active', { active: false })
      if (currentGame && activeChannel) activeChannel.push('update_game', currentGame)
      // The call state was sent in the join itself; nothing else to repeat.
    })
    .receive('error', (err) => {
      console.warn('[Dissonance:Presence] Failed to join presence:global channel:', err)
    })
}

let appActive = true

/**
 * Phone app only: tells the server whether the app is in the foreground. In the
 * background the server sends push notifications even though the socket is still open.
 */
export function setPresenceActive(active: boolean) {
  appActive = active
  if (activeChannel) activeChannel.push('set_active', { active })
}

/** The game's pictures: its Steam app id and whether its icon was sent (`PUT /api/me/game-icon`). */
export interface GameArt {
  steamAppId?: number | null
  hasIcon?: boolean
}

let currentGame: {
  game: string | null
  character: WowCharacter | null
  steam_app_id?: number
  has_icon?: boolean
} | null = null

/**
 * Tells everyone which game is being played (and, for WoW, the character's class and level),
 * to show next to the name in voice channels. `null` clears it. The server only publishes it
 * while the user keeps "game activity" on, and sends only the class and the level. `art` adds
 * the game's Steam cover and icon (the server checks that it really has the icon).
 */
export function updateGlobalGame(game: string | null, character: WowCharacter | null = null, art: GameArt = {}) {
  const steamAppId = game && art.steamAppId ? art.steamAppId : undefined
  const hasIcon = game && art.hasIcon ? true : undefined
  const same =
    (currentGame?.game ?? null) === game &&
    currentGame?.steam_app_id === steamAppId &&
    currentGame?.has_icon === hasIcon &&
    (['name', 'raceFile', 'classFile', 'level', 'faction', 'zone', 'at'] as const).every(
      (key) => (currentGame?.character?.[key] ?? null) === (character?.[key] ?? null)
    )
  currentGame = game
    ? {
        game,
        character,
        ...(steamAppId ? { steam_app_id: steamAppId } : {}),
        ...(hasIcon ? { has_icon: true } : {}),
      }
    : null
  if (same || !activeChannel) return
  activeChannel.push('update_game', currentGame ?? { game: null, character: null })
}

let currentVoiceChannelId: string | null = null
let currentVoiceMuted = false
let currentVoiceDeafened = false
let currentVoiceSharing = false
let currentVoiceVideo = false
/** When this tab entered the current voice room (unix seconds): sent again after a
 *  reconnect, so the room's "since when" doesn't restart with the connection. */
let currentVoiceJoinedAt: number | null = null

/** The call this connection is in, as the server takes it (join params and `update_voice_channel`). */
function voiceStatePayload() {
  return {
    voice_channel_id: currentVoiceChannelId,
    is_muted: currentVoiceMuted,
    is_deafened: currentVoiceDeafened,
    is_sharing: currentVoiceSharing,
    is_video: currentVoiceVideo,
    voice_joined_at: currentVoiceJoinedAt,
    // Silenced by a moderator (the voice store knows it from the token and LiveKit).
    is_server_muted: currentVoiceChannelId ? useVoiceStore.getState().serverMuted : false,
  }
}

/**
 * Publishes the user's voice state to everyone via presence.
 * `isSharing` is optional: omitting it keeps the last known value within the same channel,
 * so mute/deafen updates never clear an ongoing screen share. Switching or entering a channel
 * always resets sharing unless explicitly provided. `isVideo` (the camera) works the same way.
 */
export function updateGlobalVoiceChannel(
  voiceChannelId: string | null,
  isMuted: boolean = false,
  isDeafened: boolean = false,
  isSharing?: boolean,
  isVideo?: boolean
) {
  // A call with a friend (`dm:<conversation>`) is not a server's voice channel: nobody sees it
  // in a server's list (the server would refuse it anyway).
  if (voiceChannelId?.startsWith('dm:')) voiceChannelId = null
  const isChangingChannel = voiceChannelId !== currentVoiceChannelId
  currentVoiceChannelId = voiceChannelId
  if (isChangingChannel) currentVoiceJoinedAt = voiceChannelId ? Math.floor(Date.now() / 1000) : null
  currentVoiceMuted = isMuted
  currentVoiceDeafened = isDeafened
  currentVoiceSharing = voiceChannelId ? (isSharing ?? (isChangingChannel ? false : currentVoiceSharing)) : false
  currentVoiceVideo = voiceChannelId ? (isVideo ?? (isChangingChannel ? false : currentVoiceVideo)) : false
  console.info('[Dissonance:Presence] Updating global voice channel ->', voiceChannelId, {
    isMuted,
    isDeafened,
    isSharing: currentVoiceSharing,
    isVideo: currentVoiceVideo,
  })
  if (activeChannel) activeChannel.push('update_voice_channel', voiceStatePayload())
}

export function updateGlobalProfile(displayName?: string, avatarUrl?: string | null) {
  console.info('[Dissonance:Presence] Updating global user profile ->', displayName, avatarUrl)
  if (activeChannel) {
    activeChannel.push('update_profile', {
      display_name: displayName,
      avatar_url: avatarUrl,
    })
  }
}

/**
 * Sends the status the user just chose to the server, which stores it and publishes the
 * result to everyone (and to the user's other sessions). Nothing is guessed locally: the
 * presence diff that comes back is what updates the lists. Returns false when there is no
 * open connection, so the caller saves it over HTTP instead.
 */
export function updateGlobalStatus(status: StatusPreference): boolean {
  if (!activeChannel || activeChannel.state !== 'joined') return false
  console.info('[Dissonance:Presence] Updating global user status ->', status)
  activeChannel.push('update_status', { status })
  return true
}