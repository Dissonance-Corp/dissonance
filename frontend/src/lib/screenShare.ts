/**
 * Screen-share capture options and failure handling.
 *
 * The share's audio is its own track, never mixed with the Voice Chat: it carries the
 * shared screen or app only, and nothing this app plays.
 */
import i18n from '@/i18n'

/**
 * The screen's sound is raw (no voice processing) and must never carry this app's own
 * output (the call's voices, notification and interface sounds): otherwise the viewers
 * hear the Voice Chat through the share and the people talking hear themselves.
 * `restrictOwnAudio` keeps the app out of a system-audio capture.
 */
export const SCREEN_AUDIO = {
  autoGainControl: false,
  echoCancellation: false,
  noiseSuppression: false,
  restrictOwnAudio: true,
} as const

/**
 * Picker options shared by every `getDisplayMedia` call. `selfBrowserSurface: 'exclude'`
 * hides this app's own tab: its audio is the Voice Chat, and `restrictOwnAudio` does not
 * apply to a tab capture. Everything else the user can pick (screen, window, other tab).
 */
export const DISPLAY_MEDIA_EXTRAS = {
  systemAudio: 'include',
  selfBrowserSurface: 'exclude',
  surfaceSwitching: 'include',
} as const

/**
 * True when the browser delivered a screen audio track that did NOT exclude this app's own
 * sound (it reports `restrictOwnAudio: false`). Such a track must not be published.
 * A browser that does not report the setting is not judged here.
 */
export function leaksOwnAudio(settings: MediaTrackSettings): boolean {
  // `restrictOwnAudio` is not in the DOM typings yet.
  return (settings as { restrictOwnAudio?: boolean }).restrictOwnAudio === false
}

/**
 * `getDisplayMedia` reports very different situations with similar errors. This
 * maps them to something the user can act on. Sharing a browser tab needs no OS
 * permission, so "the tab works but screens/windows do not" almost always means
 * the operating system is blocking the browser (macOS: Screen Recording).
 */
export type ScreenShareFailure =
  | { kind: 'cancelled' }
  | { kind: 'os-permission'; title: string; description: string }
  | { kind: 'source-unavailable'; title: string; description: string }
  | { kind: 'unsupported'; title: string; description: string }
  | { kind: 'unknown'; title: string; description: string }

function errorInfo(err: unknown): { name: string; message: string } {
  if (err && typeof err === 'object') {
    const e = err as { name?: unknown; message?: unknown }
    return {
      name: typeof e.name === 'string' ? e.name : '',
      message: typeof e.message === 'string' ? e.message : '',
    }
  }
  return { name: '', message: '' }
}

/** True for constraint problems, which are thrown before the picker is shown. */
export function isConstraintError(err: unknown): boolean {
  const { name } = errorInfo(err)
  return name === 'TypeError' || name === 'OverconstrainedError'
}

export function classifyScreenShareError(err: unknown): ScreenShareFailure {
  const { name, message } = errorInfo(err)
  const text = message.toLowerCase()

  // Chrome: closing the picker is "Permission denied"; the OS blocking it is
  // "Permission denied by system".
  if (name === 'NotAllowedError' || name === 'AbortError') {
    if (text.includes('system')) {
      return {
        kind: 'os-permission',
        title: i18n.t('screenShare.blocked'),
        description: i18n.t('screenShare.blockedHint'),
      }
    }
    return { kind: 'cancelled' }
  }

  if (name === 'NotReadableError' || name === 'TrackStartError') {
    return {
      kind: 'source-unavailable',
      title: i18n.t('screenShare.unreadable'),
      description: i18n.t('screenShare.unreadableHint'),
    }
  }

  if (name === 'NotFoundError' || text.includes('not supported') || text.includes('unsupported')) {
    return {
      kind: 'unsupported',
      title: i18n.t('screenShare.unavailable'),
      description: i18n.t('screenShare.unavailableHint'),
    }
  }

  return {
    kind: 'unknown',
    title: i18n.t('screenShare.failed'),
    description: i18n.t('screenShare.failedHint'),
  }
}
