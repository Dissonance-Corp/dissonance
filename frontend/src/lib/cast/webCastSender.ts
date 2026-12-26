/**
 * The Web Sender: Google's Cast SDK for Chrome, behind `CastAdapter`.
 *
 * Every name used here was checked against developers.google.com/cast/docs/reference/web_sender.
 * There is no installed typing package, so the slice of the SDK used is declared below.
 */

import {
  CastError,
  type CastAdapter,
  type CastLinkStatus,
  type CastState,
} from './types'

export const SENDER_SCRIPT_URL = 'https://www.gstatic.com/cv/js/sender/v1/cast_sender.js?loadCastFramework=1'
const LOAD_TIMEOUT_MS = 10_000
/** The custom channel the Receiver listens on (see cast-receiver/receiver/js/screencast.js). */
export const SCREEN_CAST_NAMESPACE = 'urn:x-cast:com.dissonance.screencast'

// ---- the part of the SDK this file uses ---------------------------------------------------------

interface SdkSession {
  getCastDevice(): { friendlyName: string }
  getVolume(): number | null
  isMute(): boolean | null
  setVolume(level: number): Promise<unknown>
  setMute(muted: boolean): Promise<unknown>
  sendMessage(namespace: string, message: unknown): Promise<unknown>
  addEventListener(type: string, handler: () => void): void
  removeEventListener(type: string, handler: () => void): void
}
interface SdkContext {
  setOptions(options: { receiverApplicationId: string; autoJoinPolicy: string }): void
  getCastState(): string
  getCurrentSession(): SdkSession | null
  requestSession(): Promise<unknown>
  endCurrentSession(stopCasting: boolean): void
  addEventListener(type: string, handler: (event: { sessionState?: string; castState?: string }) => void): void
}
interface SdkWindow {
  __onGCastApiAvailable?: (available: boolean) => void
  cast?: {
    framework: {
      CastContext: { getInstance(): SdkContext }
      CastContextEventType: { SESSION_STATE_CHANGED: string; CAST_STATE_CHANGED: string }
      SessionEventType: { VOLUME_CHANGED: string }
      SessionState: { SESSION_STARTED: string; SESSION_RESUMED: string; SESSION_ENDED: string }
      CastState: { NO_DEVICES_AVAILABLE: string; NOT_CONNECTED: string; CONNECTING: string; CONNECTED: string }
    }
  }
  chrome?: {
    cast?: {
      isAvailable: boolean
      AutoJoinPolicy: { ORIGIN_SCOPED: string }
      ErrorCode: { CANCEL: string }
    }
  }
}

export interface SenderEnv {
  win: SdkWindow
  /** Adds the SDK's script to the page. */
  loadScript: (src: string) => void
}

function defaultEnv(): SenderEnv {
  return {
    win: window as unknown as SdkWindow,
    loadScript: (src) => {
      const script = document.createElement('script')
      script.src = src
      script.async = true
      document.head.appendChild(script)
    },
  }
}

/**
 * Where the Web Sender is worth offering: Chrome and its relatives (the SDK says for sure once loaded),
 * never the Capacitor app, the desktop app (not validated there) or an iOS browser.
 */
export function canTryWebSender(
  win: { Capacitor?: { isNativePlatform?: () => boolean }; dissonanceDesktop?: unknown } = window,
  userAgent: string = navigator.userAgent,
): boolean {
  if (win.Capacitor?.isNativePlatform?.() === true) return false
  if (win.dissonanceDesktop) return false
  if (/\b(iPhone|iPad|iPod)\b|CriOS/.test(userAgent)) return false
  return /\bChrome\/\d+/.test(userAgent)
}

const INITIAL: CastState = { status: 'unavailable', deviceName: null, volume: null, muted: null, resumed: false }

export class WebCastSender implements CastAdapter {
  private state: CastState = INITIAL
  private readonly listeners = new Set<(state: CastState) => void>()
  private context: SdkContext | null = null
  private ready: Promise<boolean> | null = null
  private watched: SdkSession | null = null
  private readonly onVolume = () => this.refresh()

  constructor(private readonly env: SenderEnv = defaultEnv()) {}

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

  private load(applicationId: string): Promise<boolean> {
    const { win } = this.env
    return new Promise<boolean>((resolve) => {
      let done = false
      const finish = (available: boolean) => {
        if (done) return
        done = true
        clearTimeout(timer)
        resolve(available && this.setUp(applicationId))
      }
      const timer = setTimeout(() => finish(false), LOAD_TIMEOUT_MS)

      if (win.cast?.framework && win.chrome?.cast?.isAvailable) return finish(true)
      win.__onGCastApiAvailable = finish
      this.env.loadScript(SENDER_SCRIPT_URL)
    })
  }

  private setUp(applicationId: string): boolean {
    const { cast, chrome } = this.env.win
    if (!cast?.framework || !chrome?.cast) return false

    const context = cast.framework.CastContext.getInstance()
    context.setOptions({
      receiverApplicationId: applicationId,
      autoJoinPolicy: chrome.cast.AutoJoinPolicy.ORIGIN_SCOPED,
    })
    context.addEventListener(cast.framework.CastContextEventType.CAST_STATE_CHANGED, () => this.refresh())
    context.addEventListener(cast.framework.CastContextEventType.SESSION_STATE_CHANGED, (event) => {
      const states = cast.framework.SessionState
      this.refresh(event.sessionState === states.SESSION_RESUMED)
    })
    this.context = context
    this.refresh()
    return true
  }

  /** Recomputes the state from the SDK, the one source of truth for it. */
  private refresh(resumed = this.state.resumed): void {
    const { context } = this
    const { cast } = this.env.win
    if (!context || !cast) return

    const session = context.getCurrentSession()
    this.watchVolume(session)

    const states = cast.framework.CastState
    const byCastState: Record<string, CastLinkStatus> = {
      [states.NO_DEVICES_AVAILABLE]: 'no_devices',
      [states.NOT_CONNECTED]: 'ready',
      [states.CONNECTING]: 'connecting',
      [states.CONNECTED]: 'connected',
    }
    const status = byCastState[context.getCastState()] ?? 'unavailable'
    const connected = status === 'connected' && session !== null

    this.state = {
      status,
      deviceName: connected ? deviceName(session) : null,
      volume: connected ? numberOrNull(session.getVolume()) : null,
      muted: connected && typeof session.isMute() === 'boolean' ? session.isMute() : null,
      resumed: connected && resumed,
    }
    for (const listener of this.listeners) listener(this.state)
  }

  private watchVolume(session: SdkSession | null): void {
    const { cast } = this.env.win
    if (!cast || session === this.watched) return
    const type = cast.framework.SessionEventType.VOLUME_CHANGED
    this.watched?.removeEventListener(type, this.onVolume)
    session?.addEventListener(type, this.onVolume)
    this.watched = session
  }

  async requestSession(): Promise<CastState> {
    const context = this.requireContext()
    try {
      const result = await context.requestSession()
      // The SDK says "promise containing a nullable error code": nothing means it worked.
      if (result) throw result
    } catch (error) {
      throw toCastError(error, this.env.win.chrome?.cast?.ErrorCode.CANCEL)
    }
    this.refresh(false)
    return this.state
  }

  async sendScreenCast(launchToken: string): Promise<void> {
    const session = this.requireContext().getCurrentSession()
    if (!session) throw new CastError('no_session')
    try {
      const result = await session.sendMessage(SCREEN_CAST_NAMESPACE, { type: 'launch', launchToken })
      if (result) throw result
    } catch (error) {
      throw toCastError(error, this.env.win.chrome?.cast?.ErrorCode.CANCEL)
    }
  }

  async setVolume(level: number): Promise<void> {
    const session = this.requireContext().getCurrentSession()
    if (!session) throw new CastError('no_session')
    await session.setVolume(Math.min(Math.max(level, 0), 1))
  }

  async setMuted(muted: boolean): Promise<void> {
    const session = this.requireContext().getCurrentSession()
    if (!session) throw new CastError('no_session')
    await session.setMute(muted)
  }

  endSession(stopCasting: boolean): void {
    this.context?.endCurrentSession(stopCasting)
  }

  private requireContext(): SdkContext {
    if (!this.context) throw new CastError('unavailable')
    return this.context
  }
}

const HTML_ENTITIES: Record<string, string> = { '&quot;': '"', '&amp;': '&', '&lt;': '<', '&gt;': '>', '&#39;': "'" }

/** The SDK gives the name URI-escaped, and some TVs report it HTML-escaped too (`55&quot; QLED`). */
function deviceName(session: SdkSession): string | null {
  const raw = session.getCastDevice()?.friendlyName
  if (!raw) return null
  let name = raw
  try {
    name = decodeURIComponent(raw)
  } catch {
    // keep the raw name
  }
  return name.replace(/&(quot|amp|lt|gt|#39);/g, (entity) => HTML_ENTITIES[entity] ?? entity)
}

function numberOrNull(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null
}

function toCastError(error: unknown, cancelCode: string | undefined): CastError {
  if (error instanceof CastError) return error
  if (typeof error === 'string') return new CastError(error === cancelCode ? 'cancelled' : 'failed', error)
  return new CastError('failed', error instanceof Error ? error.message : undefined)
}
