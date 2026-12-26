/**
 * What the app knows about casting a call's shared screen to a TV, and nothing of Google's SDK: the
 * rest of the app talks to a `CastAdapter`, so each platform's own sender (the Web Sender in Chrome, the
 * `Cast` plugin in the Android app) stays in one file.
 *
 * Only what the SDK really offers is here. The Web Sender cannot list devices (Chrome draws its own
 * picker), so there is no `discoverDevices` (see docs/cast.md).
 */

export type CastLinkStatus = 'unavailable' | 'no_devices' | 'ready' | 'connecting' | 'connected'

export interface CastState {
  status: CastLinkStatus
  /** The TV's name, as its owner gave it, while a session is open. */
  deviceName: string | null
  /** Receiver volume (0..1) and mute; null when the Receiver did not report them, so there is no control. */
  volume: number | null
  muted: boolean | null
  /** True when the SDK joined a session that was already running (after a reload of the page). */
  resumed: boolean
}

export type CastErrorCode = 'cancelled' | 'unavailable' | 'no_session' | 'failed'

export class CastError extends Error {
  constructor(
    readonly code: CastErrorCode,
    detail?: string,
  ) {
    super(detail ? `${code}: ${detail}` : code)
    this.name = 'CastError'
  }
}

export interface CastAdapter {
  /** Loads the SDK and sets it up; false when this browser cannot cast. Safe to call again. */
  initialize(applicationId: string): Promise<boolean>
  getState(): CastState
  subscribe(listener: (state: CastState) => void): () => void
  /** Opens the browser's own device picker; resolves once a TV is connected. */
  requestSession(): Promise<CastState>
  /** Tells the Receiver to join the call and show its shared screen, with a one-use launch token. */
  sendScreenCast(launchToken: string): Promise<void>
  setVolume(level: number): Promise<void>
  setMuted(muted: boolean): Promise<void>
  /** Ends the session; `stopCasting` also closes the Receiver app on the TV. */
  endSession(stopCasting: boolean): void
}
