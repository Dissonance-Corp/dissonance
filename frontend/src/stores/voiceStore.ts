import { create } from 'zustand'
import type { Track } from 'livekit-client'

export interface VoiceParticipant {
  identity: string
  name: string
  isLocal: boolean
  isSpeaking: boolean
  isMuted: boolean
  isDeafened: boolean
  isVideoEnabled: boolean
  /** Live (sharing the screen), whether or not I am watching it. */
  isScreenSharing: boolean
  audioTrack?: Track
  videoTrack?: Track
  /** The live's video: only while I watch it (my own live always has it). */
  screenTrack?: Track
  screenAudioTrack?: Track
}

/**
 * The track a tile/preview should render. A camera that was switched off is only
 * muted (the SDK keeps the publication and stops the device), so its track must not
 * be rendered: it would show a black frame instead of the avatar.
 */
export function getActiveVideoTrack(p: Pick<VoiceParticipant, 'screenTrack' | 'videoTrack' | 'isVideoEnabled'>) {
  return p.screenTrack || (p.isVideoEnabled ? p.videoTrack : undefined)
}

interface VoiceState {
  activeChannelId: string | null
  activeServerId: string | null
  activeChannelName: string | null
  isConnected: boolean
  isConnecting: boolean
  isMuted: boolean
  isDeafened: boolean
  isVideoEnabled: boolean
  isScreenSharing: boolean
  /** True from the click until the camera / screen share is actually live (or failed or was cancelled). */
  isStartingVideo: boolean
  isStartingScreenShare: boolean
  /** From the voice token: the "Vídeo" permission (camera and screen sharing). */
  canVideo: boolean
  /** False while the microphone is not allowed: no "Falar" permission, or silenced by a moderator. */
  canSpeak: boolean
  /** Silenced by a moderator in this server's calls (shown to everyone with its own icon). */
  serverMuted: boolean
  error: string | null
  participants: VoiceParticipant[]
  /** Participant whose live the voice panel should focus once it is on screen. */
  focusSharerId: string | null
  /** People whose live I chose to watch ("Assistir live"). Other lives are not even received. */
  watchedLives: string[]

  // Actions
  setConnecting: (channelId: string, serverId: string, channelName: string) => void
  setConnected: () => void
  setDisconnected: () => void
  setMuted: (muted: boolean) => void
  setDeafened: (deafened: boolean) => void
  setVideoEnabled: (enabled: boolean) => void
  setScreenSharing: (sharing: boolean) => void
  setStartingVideo: (starting: boolean) => void
  setStartingScreenShare: (starting: boolean) => void
  setCanVideo: (canVideo: boolean) => void
  setCanSpeak: (canSpeak: boolean) => void
  setServerMuted: (serverMuted: boolean) => void
  setError: (err: string | null) => void
  setParticipants: (participants: VoiceParticipant[]) => void
  setFocusSharer: (identity: string | null) => void
  watchLive: (identity: string) => void
  stopWatchingLive: (identity: string) => void
  updateParticipant: (identity: string, patch: Partial<VoiceParticipant>) => void
}

export const useVoiceStore = create<VoiceState>((set) => ({
  activeChannelId: null,
  activeServerId: null,
  activeChannelName: null,
  isConnected: false,
  isConnecting: false,
  isMuted: false,
  isDeafened: false,
  isVideoEnabled: false,
  isScreenSharing: false,
  isStartingVideo: false,
  isStartingScreenShare: false,
  canVideo: true,
  canSpeak: true,
  serverMuted: false,
  error: null,
  participants: [],
  focusSharerId: null,
  watchedLives: [],

  setConnecting: (channelId, serverId, channelName) =>
    set({
      activeChannelId: channelId,
      activeServerId: serverId,
      activeChannelName: channelName,
      isConnecting: true,
      isConnected: false,
      isVideoEnabled: false,
      isScreenSharing: false,
      isStartingVideo: false,
      isStartingScreenShare: false,
      error: null,
      participants: [],
      focusSharerId: null,
      watchedLives: [],
    }),

  setConnected: () =>
    set({
      isConnecting: false,
      isConnected: true,
      error: null,
    }),

  setDisconnected: () =>
    set({
      activeChannelId: null,
      activeServerId: null,
      activeChannelName: null,
      isConnected: false,
      isConnecting: false,
      isMuted: false,
      isDeafened: false,
      isVideoEnabled: false,
      isScreenSharing: false,
      isStartingVideo: false,
      isStartingScreenShare: false,
      canSpeak: true,
      serverMuted: false,
      error: null,
      participants: [],
    }),

  // "Deafened but with the mic on" must never exist: deafening also mutes the mic,
  // and turning the mic back on also undeafens (like Discord).
  setMuted: (isMuted) => set(isMuted ? { isMuted } : { isMuted, isDeafened: false }),
  setDeafened: (isDeafened) => set(isDeafened ? { isDeafened, isMuted: true } : { isDeafened }),
  setVideoEnabled: (isVideoEnabled) => set({ isVideoEnabled }),
  setCanVideo: (canVideo) => set({ canVideo }),
  setCanSpeak: (canSpeak) => set({ canSpeak }),
  setServerMuted: (serverMuted) => set({ serverMuted }),
  setScreenSharing: (isScreenSharing) => set({ isScreenSharing }),
  setStartingVideo: (isStartingVideo) => set({ isStartingVideo }),
  setStartingScreenShare: (isStartingScreenShare) => set({ isStartingScreenShare }),
  setError: (error) => set({ error, isConnecting: false }),

  setParticipants: (participants) => set({ participants }),
  setFocusSharer: (focusSharerId) => set({ focusSharerId }),
  watchLive: (identity) =>
    set((state) => (state.watchedLives.includes(identity) ? {} : { watchedLives: [...state.watchedLives, identity] })),
  stopWatchingLive: (identity) =>
    set((state) =>
      state.watchedLives.includes(identity) ? { watchedLives: state.watchedLives.filter((id) => id !== identity) } : {}
    ),

  updateParticipant: (identity, patch) =>
    set((state) => ({
      participants: state.participants.map((p) =>
        p.identity === identity ? { ...p, ...patch } : p
      ),
    })),
}))
