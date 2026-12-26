/**
 * Casting a call's shared screen to a TV: the browser's own device picker, then a launch token from the
 * server handed to the Receiver, which joins the call as a hidden spectator and plays the screen and its
 * sound. Nothing here touches the call the user is in.
 */

import { useCallback, useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { castSender, canTryCast, CastError, type CastState } from '@/lib/cast'
import { beginCasting, stopCasting, useScreenCastStore } from '@/stores/screenCastStore'
import { toast } from '@/stores/toastStore'

export interface ScreenCastControls {
  /** This browser can cast and the server is set up for it. */
  available: boolean
  /** A TV is connected and showing this call's live (this browser stopped receiving it). */
  casting: boolean
  /** Whose live the TV is playing. */
  castingSharerId: string | null
  busy: boolean
  deviceName: string | null
  /** `sharerId`: the LiveKit identity of the live to put on the TV. */
  start: (sharerId: string) => Promise<void>
  stop: () => void
}

const NOT_SET_UP: CastState = { status: 'unavailable', deviceName: null, volume: null, muted: null, resumed: false }

async function applicationIdFromServer(): Promise<string | null> {
  try {
    const res = await fetch('/api/screen-cast/config', { credentials: 'include' })
    if (!res.ok) return null
    const { data } = (await res.json()) as { data?: { enabled?: boolean; applicationId?: string } }
    return data?.enabled && data.applicationId ? data.applicationId : null
  } catch {
    return null
  }
}

async function requestLaunchToken(channelId: string, sharerId: string): Promise<string> {
  const res = await fetch(`/api/channels/${channelId}/screen-cast/launch`, {
    method: 'POST',
    credentials: 'include',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ sharer: sharerId }),
  })
  if (!res.ok) throw new Error('launch')
  const { data } = (await res.json()) as { data: { launchToken: string } }
  return data.launchToken
}

/** `enabled`: only while there is a live on the stage worth casting. */
export function useScreenCast(channelId: string, enabled: boolean): ScreenCastControls {
  const { t } = useTranslation()
  const [applicationId, setApplicationId] = useState<string | null>(null)
  const [supported, setSupported] = useState(false)
  const [sender, setSender] = useState<CastState>(NOT_SET_UP)
  const cast = useScreenCastStore((s) => s.casting)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    if (!enabled || applicationId || !canTryCast()) return
    let alive = true
    void applicationIdFromServer().then((id) => alive && setApplicationId(id))
    return () => {
      alive = false
    }
  }, [enabled, applicationId])

  useEffect(() => {
    if (!applicationId) return
    const adapter = castSender()
    let alive = true
    const off = adapter.subscribe((state) => alive && setSender(state))
    void adapter.initialize(applicationId).then((ok) => {
      if (!alive) return
      setSupported(ok)
      setSender(adapter.getState())
    })
    return () => {
      alive = false
      off()
    }
  }, [applicationId])

  // The TV going away (the TV's own stop, the browser's Cast menu) is noticed by the store itself.
  const start = useCallback(
    async (sharerId: string) => {
      if (!supported || busy) return
      const adapter = castSender()
      setBusy(true)
      try {
        // First: it must run inside the click, or the browser will not open its picker.
        if (adapter.getState().status !== 'connected') await adapter.requestSession()
        await adapter.sendScreenCast(await requestLaunchToken(channelId, sharerId))
        beginCasting({ channelId, sharerId, deviceName: adapter.getState().deviceName })
      } catch (error) {
        if (!(error instanceof CastError && error.code === 'cancelled')) {
          console.error('[Dissonance:ScreenCast] failed to cast', error)
          toast.error(t('screenCast.failed'))
        }
      } finally {
        setBusy(false)
      }
    },
    [supported, busy, channelId, t]
  )

  const stop = useCallback(() => stopCasting(), [])

  const castHere = cast?.channelId === channelId ? cast : null
  return {
    available: enabled && supported,
    casting: castHere !== null,
    castingSharerId: castHere?.sharerId ?? null,
    busy,
    deviceName: castHere?.deviceName ?? sender.deviceName,
    start,
    stop,
  }
}
