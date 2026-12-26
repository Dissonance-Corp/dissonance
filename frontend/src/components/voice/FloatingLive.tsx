import { useTranslation } from 'react-i18next'
import { useEffect, useRef, useState } from 'react'
import { useMatch, useNavigate } from 'react-router-dom'
import { ArrowLeft, PictureInPicture2, Users, X } from 'lucide-react'
import { useVoiceStore } from '@/stores/voiceStore'
import { clampPosition } from '@/lib/floatingPosition'
import { conversationOfRoom } from '@/lib/dmCall'

/**
 * Floating live, like Discord's: while someone else shares their screen in the call you are
 * in and you are looking at anything but that voice channel, the live stays on top of the
 * screen. Hover (or tap) shows the controls; drag it anywhere (it stays inside the screen).
 * A click on the live itself goes back to it in the call.
 * The live's sound is already played by useVoice, so the video here is muted.
 */
export function FloatingLive() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const matchChannel = useMatch('/app/servers/:serverId/channels/:channelId')
  const matchConversation = useMatch('/app/dm/:conversationId')
  const { isConnected, activeChannelId, activeServerId, activeChannelName, participants } = useVoiceStore()
  const setFocusSharer = useVoiceStore((s) => s.setFocusSharer)

  const [dismissedId, setDismissedId] = useState<string | null>(null)
  // null = the default spot (top right) until the user drags it somewhere else.
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null)
  const [dragging, setDragging] = useState(false)
  const [tapped, setTapped] = useState(false)
  const boxRef = useRef<HTMLDivElement>(null)
  const videoRef = useRef<HTMLVideoElement>(null)
  const dragStart = useRef<{ px: number; py: number; left: number; top: number; moved: boolean } | null>(null)
  // The click that ends a drag, or a tap (which shows the controls), doesn't go back.
  const skipClick = useRef(false)

  // Only other people's lives: previewing your own screen inside the window you are sharing
  // would show it inside itself.
  const sharer = participants.find((p) => !p.isLocal && p.screenTrack) ?? null
  const sharerId = sharer?.identity ?? null
  const track = sharer?.screenTrack

  // A dismissed live stays dismissed only until that person stops sharing.
  useEffect(() => {
    if (dismissedId && dismissedId !== sharerId) setDismissedId(null)
  }, [dismissedId, sharerId])

  // On the call's own page (a voice channel, or the conversation of a call with a friend).
  const callConversation = conversationOfRoom(activeChannelId)
  const inVoiceChannel = callConversation
    ? matchConversation?.params.conversationId?.toLowerCase() === callConversation.toLowerCase()
    : Boolean(matchChannel) && matchChannel?.params.channelId?.toLowerCase() === activeChannelId?.toLowerCase()
  const visible = isConnected && Boolean(sharer) && !inVoiceChannel && dismissedId !== sharerId

  useEffect(() => {
    const el = videoRef.current
    if (!visible || !el || !track) return
    track.attach(el)
    return () => {
      track.detach(el)
    }
  }, [visible, track])

  // A smaller window must not leave the dragged live outside the screen.
  const placed = pos !== null
  useEffect(() => {
    if (!placed) return
    function keepInside() {
      const box = boxRef.current
      if (!box) return
      setPos((p) => (p ? clampPosition(p.left, p.top, box.offsetWidth, box.offsetHeight, window.innerWidth, window.innerHeight) : p))
    }
    window.addEventListener('resize', keepInside)
    return () => window.removeEventListener('resize', keepInside)
  }, [placed])

  if (!visible || !sharer) return null

  function goBack() {
    if (callConversation) {
      setFocusSharer(sharerId)
      navigate(`/app/dm/${callConversation}`)
      return
    }
    if (!activeServerId || !activeChannelId) return
    setFocusSharer(sharerId)
    navigate(`/app/servers/${activeServerId}/channels/${activeChannelId}`)
  }

  function popOut() {
    const el = videoRef.current
    if (el && document.pictureInPictureEnabled) {
      el.requestPictureInPicture().catch((e) => console.warn('Picture-in-picture failed:', e))
    }
  }

  function onPointerDown(e: React.PointerEvent) {
    if ((e.target as HTMLElement).closest('button')) return
    skipClick.current = false
    const rect = e.currentTarget.getBoundingClientRect()
    dragStart.current = { px: e.clientX, py: e.clientY, left: rect.left, top: rect.top, moved: false }
    e.currentTarget.setPointerCapture?.(e.pointerId)
  }

  function onPointerMove(e: React.PointerEvent) {
    const start = dragStart.current
    if (!start) return
    const x = e.clientX - start.px
    const y = e.clientY - start.py
    if (!start.moved && Math.abs(x) + Math.abs(y) < 6) return
    start.moved = true
    setDragging(true)
    const box = e.currentTarget as HTMLElement
    setPos(clampPosition(start.left + x, start.top + y, box.offsetWidth, box.offsetHeight, window.innerWidth, window.innerHeight))
  }

  function onPointerUp(e: React.PointerEvent) {
    const start = dragStart.current
    dragStart.current = null
    if (!start) return
    setDragging(false)
    skipClick.current = start.moved || e.pointerType === 'touch'
    if (!start.moved && e.pointerType === 'touch') setTapped((t) => !t)
  }

  function onClick(e: React.MouseEvent) {
    if ((e.target as HTMLElement).closest('button')) return
    if (skipClick.current) {
      skipClick.current = false
      return
    }
    goBack()
  }

  const controls = `transition-opacity group-hover:opacity-100 group-focus-within:opacity-100 ${
    tapped ? 'opacity-100' : 'opacity-0'
  }`
  const BTN =
    'flex size-7 items-center justify-center rounded-lg bg-black/60 text-text-primary hover:bg-black/80 cursor-pointer'

  return (
    <div
      ref={boxRef}
      data-testid="floating-live"
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerUp}
      onClick={onClick}
      style={pos ? { left: pos.left, top: pos.top } : undefined}
      className={`group fixed z-[55] aspect-video w-72 max-w-[calc(100vw-1rem)] touch-none select-none overflow-hidden rounded-xl border border-bg-surface bg-black shadow-2xl md:w-[28rem] ${
        pos ? '' : 'top-4 right-4'
      } ${dragging ? 'cursor-grabbing' : 'cursor-grab'}`}
    >
      <video ref={videoRef} autoPlay playsInline muted className="size-full object-contain" />

      <div className={`absolute inset-x-0 top-0 flex items-start gap-2 bg-linear-to-b from-black/80 to-transparent p-2 ${controls}`}>
        <div className="min-w-0 flex-1">
          <p className="truncate text-xs font-bold text-white">{sharer.name || t('friends.user')}</p>
          <p className="truncate text-[11px] text-text-secondary">{activeChannelName}</p>
        </div>
        <button type="button" onClick={() => setDismissedId(sharerId)} className={BTN} title={t('call.closeLive')} aria-label={t('call.closeLive')}>
          <X size={16} />
        </button>
      </div>

      <div className={`absolute inset-x-0 bottom-0 flex items-center gap-1.5 bg-linear-to-t from-black/80 to-transparent p-2 ${controls}`}>
        <button type="button" onClick={goBack} className={BTN} title={t('call.backToCall')} aria-label={t('call.backToCall')}>
          <ArrowLeft size={16} />
        </button>
        <span
          className="flex h-7 items-center gap-1 rounded-lg bg-black/60 px-2 text-xs font-bold text-white"
          title={t('call.peopleInCall')}
        >
          <Users size={14} aria-hidden="true" />
          {participants.length}
        </span>
        <span className="flex-1" />
        {typeof document !== 'undefined' && document.pictureInPictureEnabled && (
          <button type="button" onClick={popOut} className={BTN} title={t('call.pip')} aria-label={t('call.pipAria')}>
            <PictureInPicture2 size={16} />
          </button>
        )}
      </div>
    </div>
  )
}
