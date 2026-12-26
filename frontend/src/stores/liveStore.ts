import { create } from 'zustand'
import { sanitizeLiveSettings, type LiveSettings } from '@/lib/liveSettings'
import type { DrawFade, DrawPolicy } from '@/lib/drawStrokes'
import { useVoiceStore } from '@/stores/voiceStore'

/**
 * My live (screen share): the options chosen in the strip's menu, kept in this
 * browser for the next live, and what the running live looks like right now.
 */
interface LiveState extends LiveSettings {
  /** When the current live started (ms), or null when not live. */
  startedAt: number | null
  /** The track's `displaySurface`: monitor, window or browser. */
  surface: string | undefined
  /** Whether the browser handed over the screen's sound at all. */
  hasAudio: boolean
  /** Whether that sound is being sent. */
  audioOn: boolean
  /** Who may draw on the running live: the saved choice when it started, changed from its menu. */
  liveDrawPolicy: DrawPolicy
  setLiveDrawPolicy: (policy: DrawPolicy) => void
  /** How long pen strokes stay on the running live, the same way. */
  liveDrawFade: DrawFade
  setLiveDrawFade: (fade: DrawFade) => void
  updateSettings: (patch: Partial<LiveSettings>) => void
  setLive: (patch: Partial<Pick<LiveState, 'startedAt' | 'surface' | 'hasAudio' | 'audioOn'>>) => void
}

const STORAGE_KEY = 'dissonance-live-settings'

function load(): LiveSettings {
  try {
    // Older versions saved qualities and frame rates that are no longer allowed.
    return sanitizeLiveSettings(JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '{}'))
  } catch {
    return sanitizeLiveSettings(null)
  }
}

export const useLiveStore = create<LiveState>((set, get) => ({
  ...load(),
  startedAt: null,
  surface: undefined,
  hasAudio: false,
  audioOn: false,
  liveDrawPolicy: 'all',
  setLiveDrawPolicy: (liveDrawPolicy) => set({ liveDrawPolicy }),
  liveDrawFade: 0,
  setLiveDrawFade: (liveDrawFade) => set({ liveDrawFade }),
  updateSettings: (patch) => {
    set(patch)
    const { fps, hint, drawPolicy, drawFade, drawOverlay } = get()
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify({ fps, hint, drawPolicy, drawFade, drawOverlay }))
    } catch {
      // Private mode or full storage: the setting still applies to this live.
    }
  },
  // A live that starts takes the saved choices of who may draw on it and for how long.
  setLive: (patch) =>
    set((s) =>
      s.startedAt === null && typeof patch.startedAt === 'number'
        ? { ...patch, liveDrawPolicy: s.drawPolicy, liveDrawFade: s.drawFade }
        : patch,
    ),
}))

// However the live ends (stop button, the browser's own "stop sharing", leaving the
// call), the running state goes with it.
useVoiceStore.subscribe((now, before) => {
  if (before.isScreenSharing && !now.isScreenSharing) {
    useLiveStore.getState().setLive({ startedAt: null, surface: undefined, hasAudio: false, audioOn: false })
  }
})
