/**
 * Zustand store with the channels the current user silenced (focus mode) and the
 * notification level chosen for each channel, and the same for whole servers. All of it
 * lives on the server.
 *
 * `muted[channelId]` is the ISO timestamp of when it was silenced; a timed silence
 * also has `mutedUntil[channelId]` (ms). The server stops counting it once that
 * passes; here a watcher drops it from the list so the UI follows.
 */

import { create } from 'zustand'
import {
  fetchFocusState,
  muteChannel,
  muteServer,
  setNotificationLevel,
  unmuteChannel,
  unmuteServer,
  updateServerNotifications,
  type NotificationLevel,
  type ServerChoices,
  type ServerNotifications,
} from '@/lib/focus'
import { useMessagingStore } from '@/stores/messagingStore'

const WATCH_MS = 15_000
const MINUTE = 60_000

interface FocusState {
  muted: Record<string, string>
  /** When a timed silence ends (ms), by channel; channels silenced "sempre" are absent. */
  mutedUntil: Record<string, number>
  /** Channels with a level of their own; the others follow their server's. */
  levels: Record<string, NotificationLevel>
  /** Servers whose notifications were changed. */
  servers: Record<string, ServerNotifications>
  loaded: boolean

  /** Replaces the local state with the server's. */
  load: () => Promise<void>
  /** Silences a channel until turned back on. Returns false if the server refused. */
  mute: (channelId: string) => Promise<boolean>
  /** Silences a channel for `ms`, or until turned back on when null. */
  muteFor: (channelId: string, ms: number | null) => Promise<boolean>
  /** Re-enables a channel. Returns false if the server refused. */
  unmute: (channelId: string) => Promise<boolean>
  /** What to hear from a channel: every message, only @mentions, or nothing. */
  setLevel: (channelId: string, level: NotificationLevel) => Promise<boolean>
  /** A server's settings as the backend has them now (also when changed on another device). */
  applyServer: (settings: ServerNotifications) => void
  /** Silences a whole server for `ms`, or until turned back on when null. */
  muteServerFor: (serverId: string, ms: number | null) => Promise<boolean>
  unmuteServer: (serverId: string) => Promise<boolean>
  updateServer: (serverId: string, choices: Partial<ServerChoices>) => Promise<boolean>
  reset: () => void
}

const toMinutes = (ms: number | null) => (ms === null ? null : Math.max(1, Math.round(ms / MINUTE)))

function withoutKey<T>(map: Record<string, T>, key: string) {
  const { [key]: _removed, ...rest } = map
  return rest
}

export const useFocusStore = create<FocusState>((set, get) => ({
  muted: {},
  mutedUntil: {},
  levels: {},
  servers: {},
  loaded: false,

  load: async () => {
    const { muted, levels, servers } = await fetchFocusState()
    set({
      muted: Object.fromEntries(muted.map((m) => [m.channelId, m.mutedAt])),
      mutedUntil: Object.fromEntries(
        muted.filter((m) => m.mutedUntil).map((m) => [m.channelId, Date.parse(m.mutedUntil as string)])
      ),
      levels: Object.fromEntries(levels.map((l) => [l.channelId, l.level])),
      servers: Object.fromEntries(servers.map((s) => [s.serverId, s])),
      loaded: true,
    })
  },

  mute: (channelId) => get().muteFor(channelId, null),

  muteFor: async (channelId, ms) => {
    const result = await muteChannel(channelId, toMinutes(ms))
    if (!result) return false
    set((s) => ({
      muted: { ...s.muted, [channelId]: result.mutedAt },
      mutedUntil: result.mutedUntil
        ? { ...s.mutedUntil, [channelId]: Date.parse(result.mutedUntil) }
        : withoutKey(s.mutedUntil, channelId),
    }))
    // A silenced channel never shows a badge.
    useMessagingStore.getState().clearUnread(channelId)
    return true
  },

  unmute: async (channelId) => {
    const ok = await unmuteChannel(channelId)
    if (!ok) return false
    set((s) => ({ muted: withoutKey(s.muted, channelId), mutedUntil: withoutKey(s.mutedUntil, channelId) }))
    return true
  },

  setLevel: async (channelId, level) => {
    const ok = await setNotificationLevel(channelId, level)
    if (!ok) return false
    // "all" is only a choice of its own where the server's is another (as the backend keeps it).
    const follows = level === 'all' && serverLevel(get().servers, channelId) === 'all'
    set((s) => ({ levels: follows ? withoutKey(s.levels, channelId) : { ...s.levels, [channelId]: level } }))
    // Quieter than "all": what was counted so far is not worth a badge any more.
    if (level !== 'all') useMessagingStore.getState().clearUnread(channelId)
    return true
  },

  applyServer: (settings) => {
    set((s) => ({ servers: { ...s.servers, [settings.serverId]: settings } }))
    // Where nothing is told, nothing is counted.
    const { channelToServer, unread, clearUnread } = useMessagingStore.getState()
    for (const channelId of Object.keys(unread)) {
      if (channelToServer[channelId] !== settings.serverId || !unread[channelId]) continue
      if (settings.muted || (get().levels[channelId] ?? settings.level) !== 'all') clearUnread(channelId)
    }
  },

  muteServerFor: async (serverId, ms) => {
    const settings = await muteServer(serverId, toMinutes(ms))
    if (settings) get().applyServer(settings)
    return settings !== null
  },

  unmuteServer: async (serverId) => {
    const settings = await unmuteServer(serverId)
    if (settings) get().applyServer(settings)
    return settings !== null
  },

  updateServer: async (serverId, choices) => {
    const settings = await updateServerNotifications(serverId, choices)
    if (settings) get().applyServer(settings)
    return settings !== null
  },

  reset: () => set({ muted: {}, mutedUntil: {}, levels: {}, servers: {}, loaded: false }),
}))

/** The level of the server a channel is in ("all" when it isn't known here). */
function serverLevel(servers: Record<string, ServerNotifications>, channelId: string): NotificationLevel {
  return servers[useMessagingStore.getState().channelToServer[channelId]]?.level ?? 'all'
}

/** What a channel notifies of: its own level, or its server's. */
export function useChannelLevel(channelId: string): NotificationLevel {
  const serverId = useMessagingStore((s) => s.channelToServer[channelId])
  return useFocusStore((s) => s.levels[channelId] ?? s.servers[serverId]?.level ?? 'all')
}

/** Drops timed silences that already ended (the server no longer counts them). */
function dropEndedMutes() {
  const { muted, mutedUntil, servers } = useFocusStore.getState()
  const now = Date.now()
  const over = Object.values(servers).filter((s) => s.muted && s.mutedUntil && Date.parse(s.mutedUntil) <= now)
  if (over.length > 0) {
    const ended = Object.fromEntries(over.map((s) => [s.serverId, { ...s, muted: false, mutedUntil: null }]))
    useFocusStore.setState({ servers: { ...servers, ...ended } })
  }
  const ended = Object.keys(mutedUntil).filter((id) => mutedUntil[id] <= now)
  if (ended.length === 0) return
  useFocusStore.setState({
    muted: Object.fromEntries(Object.entries(muted).filter(([id]) => !ended.includes(id))),
    mutedUntil: Object.fromEntries(Object.entries(mutedUntil).filter(([id]) => !ended.includes(id))),
  })
}

if (typeof window !== 'undefined') setInterval(dropEndedMutes, WATCH_MS)

/** Non-hook check for event handlers. */
export function isServerMuted(serverId: string | undefined): boolean {
  return Boolean(serverId && useFocusStore.getState().servers[serverId]?.muted)
}

/** Non-hook check for event handlers. */
export function isChannelMuted(channelId: string | undefined): boolean {
  return Boolean(channelId && useFocusStore.getState().muted[channelId])
}
