import { useEffect, useMemo } from 'react'
import { useTranslation } from 'react-i18next'
import { useNavigate } from 'react-router-dom'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import { Phone, PhoneOff, Video } from 'lucide-react'
import { useAuth } from '@/hooks/useAuth'
import { callFriend, declineCall, leaveVoiceRoom } from '@/hooks/useVoice'
import { useDmCallStore } from '@/stores/dmCallStore'
import { useVoiceStore } from '@/stores/voiceStore'
import { dmRoom, ringsForMe, type DmCall } from '@/lib/dmCall'
import { loopSound, playSound } from '@/lib/soundEffects'
import { toast } from '@/stores/toastStore'
import i18n from '@/i18n'

/** Silence between two rings while a call waits for an answer (a ringtone plays whole each time). */
const RING_GAP_MS = 1200
/** Silence between two "calling" beeps on my side. */
const CALLING_GAP_MS = 2000

/**
 * My side of the calls I make: a soft beep while it rings for them, and when they said no or
 * nobody answered, I leave the room I was waiting in (with a word about why).
 */
function useFollowMyCalls(myId: string | undefined) {
  const ringingOut = useDmCallStore((s) =>
    Object.values(s.calls).find((c) => c.state === 'ringing' && c.callerId === myId)?.conversationId ?? null
  )
  useEffect(() => {
    if (!ringingOut) return
    return loopSound('calling', CALLING_GAP_MS)
  }, [ringingOut])

  useEffect(
    () =>
      useDmCallStore.subscribe((now, before) => {
        const room = useVoiceStore.getState().activeChannelId
        for (const old of Object.values(before.calls) as DmCall[]) {
          if (now.calls[old.conversationId] || room !== dmRoom(old.conversationId)) continue
          // A call I was in ended (the other side hung up).
          if (old.state === 'active') playSound('callEnded')
          // Gone while I was in its room: it ended. Waiting alone for an answer makes no sense.
          if (old.state === 'ringing' && old.callerId === myId) {
            leaveVoiceRoom()
            const declined = now.lastEnded?.conversationId === old.conversationId && now.lastEnded.reason === 'declined'
            toast.info(i18n.t(declined ? 'dmCall.declined' : 'dmCall.noAnswer'))
          }
        }
      }),
    [myId]
  )
}

/**
 * A friend is calling: a card over everything, wherever I am in the app, with "Decline",
 * "Answer" and "Answer with video". It rings until answered, declined, or the call stops
 * (it gave up, or was answered on another of my devices).
 */
export function IncomingCall() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const { currentUser } = useAuth()
  const calls = useDmCallStore((s) => s.calls)
  const inRoom = useVoiceStore((s) => (s.isConnected || s.isConnecting ? s.activeChannelId : null))
  const call = useMemo(
    () => Object.values(calls).find((c) => ringsForMe(c, currentUser?.id) && inRoom !== dmRoom(c.conversationId)) ?? null,
    [calls, currentUser?.id, inRoom]
  )
  const quiet = currentUser?.status === 'dnd'
  useFollowMyCalls(currentUser?.id)

  const conversationId = call?.conversationId
  useEffect(() => {
    if (!conversationId) return
    const stopRinging = quiet ? undefined : loopSound('ring', RING_GAP_MS)
    if (typeof window !== 'undefined' && 'Notification' in window && Notification.permission === 'granted' && document.hidden) {
      const name = useDmCallStore.getState().calls[conversationId]?.callerName ?? ''
      new Notification(`Dissonance — ${name}`, { body: t('dmCall.incoming'), tag: `call:${conversationId}` })
    }
    return () => stopRinging?.()
  }, [conversationId, quiet, t])

  if (!call) return null
  const name = call.callerName ?? t('chat.unknownUser')

  function answer(video: boolean) {
    if (!call) return
    navigate(`/app/dm/${call.conversationId}`)
    void callFriend(call.conversationId, name, video, true)
  }

  return (
    <div
      role="alertdialog"
      aria-label={t('dmCall.incomingFrom', { name })}
      className="fixed left-1/2 top-[max(1rem,env(safe-area-inset-top))] z-[70] w-[min(22rem,calc(100vw-2rem))] -translate-x-1/2 rounded-2xl border border-border bg-bg-surface p-4 shadow-2xl"
      data-testid="incoming-call"
    >
      <div className="flex items-center gap-3">
        <span className="relative shrink-0">
          <span aria-hidden className="absolute inset-0 rounded-full bg-success/40 animate-ping" />
          <Avatar.Root className="relative w-12 h-12 rounded-full overflow-hidden flex items-center justify-center bg-bg-primary">
            <PersonImage src={call.callerAvatar ?? undefined} alt={name} className="w-full h-full object-cover" />
            <Avatar.Fallback className="w-full h-full flex items-center justify-center font-bold text-white bg-brand">
              {name[0]?.toUpperCase() ?? '?'}
            </Avatar.Fallback>
          </Avatar.Root>
        </span>
        <div className="min-w-0 flex-1">
          <p className="truncate text-[15px] font-extrabold text-text-primary">{name}</p>
          <p className="text-xs text-text-muted">{call.video ? t('dmCall.incomingVideo') : t('dmCall.incomingVoice')}</p>
        </div>
      </div>
      <div className="mt-4 flex items-center justify-end gap-2">
        <button
          type="button"
          onClick={() => void declineCall(call.conversationId)}
          className="h-10 w-10 rounded-full flex items-center justify-center bg-danger hover:bg-danger-hover text-white transition-colors cursor-pointer"
          title={t('dmCall.decline')}
          aria-label={t('dmCall.decline')}
        >
          <PhoneOff size={18} />
        </button>
        <button
          type="button"
          onClick={() => answer(true)}
          className="h-10 w-10 rounded-full flex items-center justify-center bg-bg-active hover:bg-bg-hover text-text-primary transition-colors cursor-pointer"
          title={t('dmCall.answerVideo')}
          aria-label={t('dmCall.answerVideo')}
        >
          <Video size={18} />
        </button>
        <button
          type="button"
          onClick={() => answer(false)}
          className="h-10 px-4 rounded-full flex items-center gap-2 bg-success hover:bg-success-hover text-white text-sm font-bold transition-colors cursor-pointer"
          aria-label={t('dmCall.answer')}
        >
          <Phone size={16} />
          {t('dmCall.answer')}
        </button>
      </div>
    </div>
  )
}
