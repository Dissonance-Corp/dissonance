/**
 * The Android app's sender: the native `Cast` plugin (mobile/android, `CastPlugin.java`), which uses
 * Google's Cast SDK for Android behind `CastAdapter`. The Web Sender cannot run there: the WebView has
 * no `chrome.cast`.
 *
 * The device picker is Android's own, as Chrome's is on the web. The plugin sends only the launch
 * token, on the Dissonance namespace; nothing else from this page reaches the TV.
 *
 * Like the other plugins it is reached through `window.Capacitor` (the site is loaded from the server,
 * so nothing from `@capacitor/*` is bundled). An app built before the plugin existed simply has no
 * `Cast`, and casting is not offered there.
 */

import { isAndroidApp } from '@/lib/voiceResilience'
import { CastError, type CastAdapter, type CastErrorCode, type CastLinkStatus, type CastState } from './types'

interface ListenerHandle {
  remove: () => Promise<void> | void
}

/** What the plugin reports; volume, mute and name are left out when the TV did not give them. */
interface NativeState {
  status?: string
  deviceName?: string
  volume?: number
  muted?: boolean
  resumed?: boolean
}

export interface CastPlugin {
  initialize: (options: { applicationId: string }) => Promise<{ available?: boolean }>
  getState: () => Promise<NativeState>
  requestSession: () => Promise<NativeState>
  sendScreenCast: (options: { launchToken: string }) => Promise<unknown>
  setVolume: (options: { level: number }) => Promise<unknown>
  setMuted: (options: { muted: boolean }) => Promise<unknown>
  endSession: (options: { stopCasting: boolean }) => Promise<unknown>
  addListener: (event: 'state', cb: (state: NativeState) => void) => Promise<ListenerHandle> | ListenerHandle
}

type Win = { Capacitor?: unknown }

/** The app's `Cast` plugin, or null outside the Android app or in an app built before it. */
export function nativeCastPlugin(win: Win = window): CastPlugin | null {
  if (!isAndroidApp(win)) return null
  const cap = win.Capacitor as { Plugins?: { Cast?: CastPlugin } }
  return cap.Plugins?.Cast ?? null
}

const STATUSES: readonly CastLinkStatus[] = ['unavailable', 'no_devices', 'ready', 'connecting', 'connected']
const ERROR_CODES: readonly CastErrorCode[] = ['cancelled', 'unavailable', 'no_session', 'failed']

const INITIAL: CastState = { status: 'unavailable', deviceName: null, volume: null, muted: null, resumed: false }

function toState(raw: NativeState | null | undefined): CastState {
  const status = STATUSES.find((s) => s === raw?.status) ?? 'unavailable'
  const connected = status === 'connected'
  return {
    status,
    deviceName: connected && typeof raw?.deviceName === 'string' && raw.deviceName !== '' ? raw.deviceName : null,
    volume: connected && typeof raw?.volume === 'number' && Number.isFinite(raw.volume) ? raw.volume : null,
    muted: connected && typeof raw?.muted === 'boolean' ? raw.muted : null,
    resumed: connected && raw?.resumed === true,
  }
}

/** Capacitor rejects with an Error carrying the plugin's `code`. */
function toCastError(error: unknown): CastError {
  if (error instanceof CastError) return error
  const code = (error as { code?: unknown } | null)?.code
  const known = ERROR_CODES.find((c) => c === code) ?? 'failed'
  return new CastError(known, error instanceof Error ? error.message : undefined)
}

export class CapacitorCastSender implements CastAdapter {
  private state: CastState = INITIAL
  private readonly listeners = new Set<(state: CastState) => void>()
  private ready: Promise<boolean> | null = null

  constructor(private readonly plugin: CastPlugin) {}

  getState(): CastState {
    return this.state
  }

  subscribe(listener: (state: CastState) => void): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  initialize(applicationId: string): Promise<boolean> {
    this.ready ??= this.load(applicationId)
    return this.ready
  }

  private async load(applicationId: string): Promise<boolean> {
    try {
      await this.plugin.addListener('state', (raw) => this.set(toState(raw)))
      const { available } = await this.plugin.initialize({ applicationId })
      if (available !== true) return false
      this.set(toState(await this.plugin.getState()))
      return true
    } catch (error) {
      console.warn('[Dissonance:ScreenCast] Cast plugin did not start:', error)
      return false
    }
  }

  private set(state: CastState): void {
    this.state = state
    for (const listener of this.listeners) listener(state)
  }

  async requestSession(): Promise<CastState> {
    try {
      this.set(toState(await this.plugin.requestSession()))
    } catch (error) {
      throw toCastError(error)
    }
    if (this.state.status !== 'connected') throw new CastError('failed', 'not connected')
    return this.state
  }

  async sendScreenCast(launchToken: string): Promise<void> {
    try {
      await this.plugin.sendScreenCast({ launchToken })
    } catch (error) {
      throw toCastError(error)
    }
  }

  async setVolume(level: number): Promise<void> {
    try {
      await this.plugin.setVolume({ level: Math.min(Math.max(level, 0), 1) })
    } catch (error) {
      throw toCastError(error)
    }
  }

  async setMuted(muted: boolean): Promise<void> {
    try {
      await this.plugin.setMuted({ muted })
    } catch (error) {
      throw toCastError(error)
    }
  }

  endSession(stopCasting: boolean): void {
    this.plugin.endSession({ stopCasting }).catch((error: unknown) => {
      console.warn('[Dissonance:ScreenCast] Could not end the Cast session:', error)
    })
  }
}
