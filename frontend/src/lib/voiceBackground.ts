/**
 * Keeps a voice call alive while the Android app is in the background (like Discord).
 *
 * Without help, Android silences the microphone of an app that is not on screen and may
 * freeze its process. The native `VoiceCall` plugin runs a foreground service (with an
 * ongoing notification) for as long as the call lasts. It exists in the Android app from
 * build 3 on; an older app, the browser and the desktop do nothing here.
 *
 * Like the push plugin, it is reached through `window.Capacitor`: the site is loaded from
 * the server, so nothing from `@capacitor/*` is bundled.
 */

interface VoiceCallPlugin {
  start: (options: { channelName: string }) => Promise<void>
  stop: () => Promise<void>
}

interface VoiceBridge {
  isNativePlatform?: () => boolean
  getPlatform?: () => string
  Plugins?: { VoiceCall?: VoiceCallPlugin }
}

function plugin(win: { Capacitor?: unknown } = window): VoiceCallPlugin | null {
  const cap = win.Capacitor as VoiceBridge | undefined
  if (cap?.isNativePlatform?.() !== true || cap.getPlatform?.() !== 'android') return null
  return cap.Plugins?.VoiceCall ?? null
}

/** Starts (or renames) the "in a call" service. Never throws: the call works without it. */
export function startVoiceService(channelName: string, win: { Capacitor?: unknown } = window): void {
  plugin(win)
    ?.start({ channelName })
    .catch((err: unknown) => console.warn('[Dissonance:Voice] Background service did not start:', err))
}

/** Stops the service when the call ends. */
export function stopVoiceService(win: { Capacitor?: unknown } = window): void {
  plugin(win)
    ?.stop()
    .catch((err: unknown) => console.warn('[Dissonance:Voice] Background service did not stop:', err))
}
