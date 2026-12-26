import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { PhoneCall } from 'lucide-react'
import { VoiceChannelPanel } from '@/components/voice/VoiceChannelPanel'
import { callFriend, useVoice } from '@/hooks/useVoice'
import { useDmCallStore } from '@/stores/dmCallStore'
import { useVoiceStore } from '@/stores/voiceStore'
import { callClock, dmRoom } from '@/lib/dmCall'

/** How long the call has been going, ticking every second. */
function CallClock({ since }: { since: string }) {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 1000)
    return () => window.clearInterval(timer)
  }, [])
  return <span className="text-xs font-semibold tabular-nums text-text-success shrink-0">{callClock((now - Date.parse(since)) / 1000)}</span>
}

/**
 * The call with the friend of this conversation, above the messages: the same stage as a voice
 * channel's (cameras, lives, drawing, the call keys), in the call's own room. While I am not in
 * it but it goes on (I hung up, or answered on another device), a bar to go back in.
 */
export function DmCallStage({ conversationId, peerName }: { conversationId: string; peerName: string }) {
  const { t } = useTranslation()
  const call = useDmCallStore((s) => s.calls[conversationId])
  const cameraOnJoin = useDmCallStore((s) => s.cameraOnJoin)
  const room = dmRoom(conversationId)
  const here = useVoiceStore((s) => s.activeChannelId === room && (s.isConnected || s.isConnecting))
  const { isConnected, isVideoEnabled, isStartingVideo, toggleVideo } = useVoice()

  // A video call: the camera turns on once the room is up (asked for when calling or answering).
  useEffect(() => {
    if (!here || !isConnected || cameraOnJoin !== conversationId) return
    useDmCallStore.getState().setCameraOnJoin(null)
    if (!isVideoEnabled && !isStartingVideo) void toggleVideo()
  }, [here, isConnected, cameraOnJoin, conversationId, isVideoEnabled, isStartingVideo, toggleVideo])

  if (!here) {
    if (call?.state !== 'active') return null
    return (
      <div className="flex items-center gap-3 px-4 py-2.5 border-b border-line bg-success/10 shrink-0" data-testid="dm-call-rejoin">
        <PhoneCall size={16} className="text-text-success shrink-0" />
        <span className="min-w-0 flex-1 truncate text-sm font-semibold text-text-primary">{t('dmCall.ongoing')}</span>
        {call.answeredAt && <CallClock since={call.answeredAt} />}
        <button
          type="button"
          onClick={() => void callFriend(conversationId, peerName, false)}
          className="h-8 px-3.5 rounded-full text-xs font-bold bg-success hover:bg-success-hover text-white transition-colors cursor-pointer"
        >
          {t('dmCall.rejoin')}
        </button>
      </div>
    )
  }

  const status =
    call?.state === 'ringing' ? (
      <span className="text-xs font-semibold text-text-muted shrink-0 animate-pulse">{t('dmCall.calling')}</span>
    ) : call?.answeredAt ? (
      <CallClock since={call.answeredAt} />
    ) : null

  return (
    <div className="h-[52%] min-h-[280px] max-md:h-[60%] shrink-0 border-b border-line" data-testid="dm-call-stage">
      <VoiceChannelPanel channelId={room} serverId="" channelName={peerName} variant="dm" status={status} />
    </div>
  )
}
