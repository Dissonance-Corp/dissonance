import { describe, expect, it, vi } from 'vitest'
import { canTryWebSender, SCREEN_CAST_NAMESPACE, SENDER_SCRIPT_URL, WebCastSender, type SenderEnv } from './webCastSender'

const SESSION_STATES = { SESSION_STARTED: 'SESSION_STARTED', SESSION_RESUMED: 'SESSION_RESUMED', SESSION_ENDED: 'SESSION_ENDED' }
const CAST_STATES = {
  NO_DEVICES_AVAILABLE: 'NO_DEVICES_AVAILABLE',
  NOT_CONNECTED: 'NOT_CONNECTED',
  CONNECTING: 'CONNECTING',
  CONNECTED: 'CONNECTED',
}

/** A stand-in for the slice of Google's SDK the sender uses. */
function fakeSdk() {
  const handlers = new Map<string, ((e: { sessionState?: string }) => void)[]>()
  const sessionHandlers = new Map<string, (() => void)[]>()
  const session = {
    friendlyName: 'Sala%20da%20TV',
    volume: 0.4 as number | null,
    muted: false as boolean | null,
    sent: [] as { namespace: string; message: unknown }[],
    sendResult: undefined as unknown,
    getCastDevice: () => ({ friendlyName: session.friendlyName }),
    getVolume: () => session.volume,
    isMute: () => session.muted,
    setVolume: vi.fn(async (v: number) => void (session.volume = v)),
    setMute: vi.fn(async (m: boolean) => void (session.muted = m)),
    sendMessage: vi.fn(async (namespace: string, message: unknown) => {
      session.sent.push({ namespace, message })
      return session.sendResult
    }),
    addEventListener: (type: string, h: () => void) => sessionHandlers.set(type, [...(sessionHandlers.get(type) ?? []), h]),
    removeEventListener: (type: string, h: () => void) =>
      sessionHandlers.set(type, (sessionHandlers.get(type) ?? []).filter((x) => x !== h)),
  }

  let castState = CAST_STATES.NO_DEVICES_AVAILABLE
  let current: typeof session | null = null
  const context = {
    options: undefined as { receiverApplicationId: string; autoJoinPolicy: string } | undefined,
    setOptions(o: { receiverApplicationId: string; autoJoinPolicy: string }) {
      context.options = o
    },
    getCastState: () => castState,
    getCurrentSession: () => current,
    requestSession: vi.fn(async (): Promise<unknown> => {
      castState = CAST_STATES.CONNECTED
      current = session
      return undefined
    }),
    endCurrentSession: vi.fn((_stop: boolean) => {
      castState = CAST_STATES.NOT_CONNECTED
      current = null
      emit('SESSION_STATE_CHANGED', { sessionState: SESSION_STATES.SESSION_ENDED })
    }),
    addEventListener: (type: string, h: (e: { sessionState?: string }) => void) => handlers.set(type, [...(handlers.get(type) ?? []), h]),
  }
  const emit = (type: string, e: { sessionState?: string } = {}) => {
    for (const h of handlers.get(type) ?? []) h(e)
  }

  const win = {
    __onGCastApiAvailable: undefined as ((available: boolean) => void) | undefined,
    cast: {
      framework: {
        CastContext: { getInstance: () => context },
        CastContextEventType: { SESSION_STATE_CHANGED: 'SESSION_STATE_CHANGED', CAST_STATE_CHANGED: 'CAST_STATE_CHANGED' },
        SessionEventType: { VOLUME_CHANGED: 'VOLUME_CHANGED' },
        SessionState: SESSION_STATES,
        CastState: CAST_STATES,
      },
    },
    chrome: {
      cast: {
        isAvailable: false,
        AutoJoinPolicy: { ORIGIN_SCOPED: 'origin_scoped' },
        ErrorCode: { CANCEL: 'cancel' },
      },
    },
  }
  const loadScript = vi.fn((_src: string) => win.__onGCastApiAvailable?.(true))
  const env = { win, loadScript } as unknown as SenderEnv
  return { env, win, context, session, loadScript, setCastState: (s: string) => void (castState = s), emit }
}

describe('canTryWebSender', () => {
  const CHROME = 'Mozilla/5.0 (Windows NT 10.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36'
  it('is offered in Chrome', () => expect(canTryWebSender({}, CHROME)).toBe(true))
  it('is not offered in Firefox or Safari', () => {
    expect(canTryWebSender({}, 'Mozilla/5.0 (X11; Linux) Gecko/20100101 Firefox/127.0')).toBe(false)
    expect(canTryWebSender({}, 'Mozilla/5.0 (Macintosh) AppleWebKit/605.1.15 Version/17.0 Safari/605.1.15')).toBe(false)
  })
  it('is not offered on iOS, even in Chrome', () => {
    expect(canTryWebSender({}, 'Mozilla/5.0 (iPhone) AppleWebKit/605.1.15 CriOS/126.0 Mobile/15E148 Safari/604.1')).toBe(false)
  })
  it('is not offered in the Capacitor app or the desktop app', () => {
    expect(canTryWebSender({ Capacitor: { isNativePlatform: () => true } }, CHROME)).toBe(false)
    expect(canTryWebSender({ dissonanceDesktop: { isDesktop: true } }, CHROME)).toBe(false)
  })
})

describe('WebCastSender', () => {
  it('loads Google’s script, sets the application id and joins the session of this origin', async () => {
    const sdk = fakeSdk()
    const sender = new WebCastSender(sdk.env)
    expect(await sender.initialize('ABCD1234')).toBe(true)
    expect(sdk.loadScript).toHaveBeenCalledWith(SENDER_SCRIPT_URL)
    expect(sdk.context.options).toEqual({ receiverApplicationId: 'ABCD1234', autoJoinPolicy: 'origin_scoped' })
  })

  it('does not load the script twice, nor when the SDK is already there', async () => {
    const sdk = fakeSdk()
    sdk.win.chrome.cast.isAvailable = true
    const sender = new WebCastSender(sdk.env)
    await Promise.all([sender.initialize('A'), sender.initialize('A')])
    expect(sdk.loadScript).not.toHaveBeenCalled()
  })

  it('says it is unavailable when the SDK reports so', async () => {
    const sdk = fakeSdk()
    sdk.loadScript.mockImplementation(() => sdk.win.__onGCastApiAvailable?.(false))
    expect(await new WebCastSender(sdk.env).initialize('A')).toBe(false)
  })

  it('follows the cast state: no devices, ready, connected with a decoded name', async () => {
    const sdk = fakeSdk()
    const sender = new WebCastSender(sdk.env)
    await sender.initialize('A')
    expect(sender.getState().status).toBe('no_devices')

    sdk.setCastState(CAST_STATES.NOT_CONNECTED)
    sdk.emit('CAST_STATE_CHANGED')
    expect(sender.getState().status).toBe('ready')

    const state = await sender.requestSession()
    expect(state).toMatchObject({ status: 'connected', deviceName: 'Sala da TV', volume: 0.4, muted: false })
  })

  it('shows a TV name that arrives HTML-escaped as the TV spells it', async () => {
    const sdk = fakeSdk()
    sdk.session.friendlyName = '55&quot; QLED'
    const sender = new WebCastSender(sdk.env)
    await sender.initialize('A')
    const state = await sender.requestSession()
    expect(state.deviceName).toBe('55" QLED')
  })

  it('has no volume or mute to offer when the TV did not report them', async () => {
    const sdk = fakeSdk()
    sdk.session.volume = null
    sdk.session.muted = null
    const sender = new WebCastSender(sdk.env)
    await sender.initialize('A')
    const state = await sender.requestSession()
    expect(state).toMatchObject({ volume: null, muted: null })
  })

  it('tells a cancelled picker from a failure', async () => {
    const sdk = fakeSdk()
    const sender = new WebCastSender(sdk.env)
    await sender.initialize('A')

    sdk.context.requestSession.mockRejectedValueOnce('cancel')
    await expect(sender.requestSession()).rejects.toMatchObject({ code: 'cancelled' })

    sdk.context.requestSession.mockRejectedValueOnce('receiver_unavailable')
    await expect(sender.requestSession()).rejects.toMatchObject({ code: 'failed' })
  })

  it('tells the Receiver to join the call with the launch token, never with an address', async () => {
    const sdk = fakeSdk()
    const sender = new WebCastSender(sdk.env)
    await sender.initialize('A')
    await sender.requestSession()
    await sender.sendScreenCast('launch-token')

    expect(sdk.session.sent).toEqual([
      { namespace: SCREEN_CAST_NAMESPACE, message: { type: 'launch', launchToken: 'launch-token' } },
    ])
    expect(JSON.stringify(sdk.session.sent)).not.toMatch(/https?:/)
  })

  it('refuses to send without a session, and reports a message the TV rejected', async () => {
    const sdk = fakeSdk()
    const sender = new WebCastSender(sdk.env)
    await sender.initialize('A')
    await expect(sender.sendScreenCast('t')).rejects.toMatchObject({ code: 'no_session' })

    await sender.requestSession()
    sdk.session.sendResult = 'session_error'
    await expect(sender.sendScreenCast('t')).rejects.toMatchObject({ code: 'failed' })
  })

  it('clamps the volume and sets mute', async () => {
    const sdk = fakeSdk()
    const sender = new WebCastSender(sdk.env)
    await sender.initialize('A')
    await sender.requestSession()
    await sender.setVolume(3)
    expect(sdk.session.setVolume).toHaveBeenCalledWith(1)
    await sender.setVolume(-1)
    expect(sdk.session.setVolume).toHaveBeenLastCalledWith(0)
    await sender.setMuted(true)
    expect(sdk.session.setMute).toHaveBeenCalledWith(true)
  })

  it('ending the session tells the SDK what to do with the TV', async () => {
    const sdk = fakeSdk()
    const sender = new WebCastSender(sdk.env)
    await sender.initialize('A')
    await sender.requestSession()
    sender.endSession(true)
    expect(sdk.context.endCurrentSession).toHaveBeenCalledWith(true)
    expect(sender.getState()).toMatchObject({ status: 'ready', deviceName: null })
  })

  it('marks a session joined again after a reload as resumed', async () => {
    const sdk = fakeSdk()
    const sender = new WebCastSender(sdk.env)
    await sender.initialize('A')
    sdk.setCastState(CAST_STATES.CONNECTED)
    await sender.requestSession()
    sdk.emit('SESSION_STATE_CHANGED', { sessionState: SESSION_STATES.SESSION_RESUMED })
    expect(sender.getState().resumed).toBe(true)
  })

  it('refuses everything before it is initialized', async () => {
    const sender = new WebCastSender(fakeSdk().env)
    await expect(sender.requestSession()).rejects.toMatchObject({ code: 'unavailable' })
  })
})
