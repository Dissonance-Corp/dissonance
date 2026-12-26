import { useState, useRef, useEffect, useMemo } from 'react'
import { useAuth } from '@/hooks/useAuth'
import { usersInVoiceChannel } from '@/lib/presenceState'
import { mergeRoomRoster } from '@/lib/voiceRoster'
import { useTranslation } from 'react-i18next'
import {
  Volume2,
  PhoneCall,
  PhoneOff,
  Mic,
  MicOff,
  Headphones,
  HeadphoneOff,
  Video,
  VideoOff,
  ScreenShare,
  MonitorCog,
  Maximize2,
  Minimize2,
  LayoutGrid,
  Tv,
  PencilLine,
  Scaling,
  Cast,
  Menu,
  Users,
  Loader2,
  SwitchCamera,
  Shrink,
  EyeOff,
  Clapperboard,
  Lock,
} from 'lucide-react'
import { useCallKeys } from '@/lib/callKeys'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import * as Tooltip from '@radix-ui/react-tooltip'
import { MembersToggleButton } from '@/components/messaging/ChannelHeaderButtons'
import { useVoice } from '@/hooks/useVoice'
import { usePresence } from '@/hooks/usePresence'
import { useServerDetail } from '@/hooks/useServers'
import { useUIStore } from '@/stores/uiStore'
import { useVoiceStore, getActiveVideoTrack } from '@/stores/voiceStore'
import { ParticipantTile } from '@/components/voice/ParticipantTile'
import { ScreenShareAnnotation, type DrawTool } from '@/components/voice/ScreenShareAnnotation'
import { ClipDialog } from '@/components/voice/LiveClip'
import { takeClip, useLiveReplay, type Clip } from '@/hooks/useLiveReplay'
import { useDrawStore } from '@/stores/drawStore'
import { LiveOptions } from '@/components/voice/LiveStrip'
import { useScreenCast } from '@/components/voice/useScreenCast'
import { ScreenCastNotice } from '@/components/voice/ScreenCastNotice'
import { VolumeSlider } from '@/components/ui/VolumeSlider'
import { PhoneStageControls } from '@/components/voice/PhoneStageControls'
import { VoicePing } from '@/components/voice/VoicePing'
import { VoiceRoomChip } from '@/components/voice/VoiceRoomChip'
import { SoundboardButton } from '@/components/voice/Soundboard'
import { roomOpenSince } from '@/lib/roomTime'
import { pickSpotlight } from '@/lib/voiceFocus'
import { isMobileDevice } from '@/lib/device'
import { enterScreenMode, exitScreenMode, onScreenModeExit } from '@/lib/screenMode'
import { ChannelTopic } from '@/components/layout/ChannelTopic'
import { LiveGridTile } from '@/components/voice/LiveGridTile'
import { focusLiveAudio, liveVolumeOf, useVoiceVolumeStore } from '@/stores/voiceVolumeStore'
import { PermissionContextPopup } from '@/components/ui/PermissionContextPopup'

interface Props {
  channelId: string
  serverId: string
  channelName: string
  /** Shown in the header after the name. */
  channelTopic?: string | null
  /**
   * `dm`: a call between two friends (DmCallStage), in its own room with no server: no
   * soundboard, clips or member list, and a hang-up key among the call keys.
   */
  variant?: 'channel' | 'dm'
  /** A call's state in the header instead of the topic ("Calling…", how long it has been going). */
  status?: React.ReactNode
}


// Keys of the bottom bar: square-ish 44px pads, red when something is off, purple when on.
// A phone has up to 7 keys in its bottom bar (with the camera on): 40 px wide fits 360 px screens.
const KEY = 'w-11 max-md:w-10 h-11 rounded-xl flex items-center justify-center transition-colors cursor-pointer'
const KEY_IDLE = 'bg-bg-surface hover:bg-bg-active text-text-secondary hover:text-text-primary'
const KEY_RED = 'bg-danger hover:bg-danger-hover text-white'
const KEY_ON = 'bg-brand hover:bg-brand-hover text-white'
// The same keys floating over a live: slightly smaller, glassy instead of grey.
const KEY_OVER = 'w-10 h-10 rounded-[11px] flex items-center justify-center transition-colors cursor-pointer'
const KEY_OVER_IDLE = 'bg-white/10 hover:bg-white/20 text-text-normal hover:text-white'
// Glass behind the controls drawn over the picture.
const GLASS =
  'bg-overlay/78 backdrop-blur-md shadow-[inset_0_0_0_1px_rgba(255,255,255,0.08),0_8px_24px_rgba(0,0,0,0.4)]'
const CORNER_KEY = `flex h-8 min-w-8 items-center justify-center gap-1.5 rounded-[10px] px-2 text-xs font-extrabold text-text-normal hover:text-white transition-colors cursor-pointer ${GLASS} hover:bg-[rgba(43,45,51,0.9)]`
/** How long the controls over the picture stay after the mouse stops moving. */
const STAGE_IDLE_MS = 2500

/** A dark label above a control drawn over the picture (same look as the header tooltips). */
function StageTip({ label, children, side = 'bottom' }: { label: string; children: React.ReactNode; side?: 'top' | 'bottom' }) {
  return (
    <Tooltip.Root>
      <Tooltip.Trigger asChild>{children}</Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content
          side={side}
          sideOffset={8}
          className="z-50 rounded-md border border-border bg-bg-rail px-2.5 py-1.5 text-xs font-bold text-text-primary shadow-lg"
        >
          {label}
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  )
}

export function VoiceChannelPanel({ channelId, serverId, channelName, channelTopic, variant = 'channel', status }: Props) {
  const { t } = useTranslation()
  const dm = variant === 'dm'
  const NO_VIDEO = t('call.noVideo')
  const {
    activeChannelId,
    isConnected,
    isConnecting,
    participants: livekitParticipants,
    error,
    currentRoom,
    joinVoice,
    leaveVoice,
    toggleMute,
    toggleDeafen,
    toggleVideo,
    switchCamera,
    toggleScreenShare,
    isMuted,
    isDeafened,
    isVideoEnabled,
    isScreenSharing,
    isStartingVideo,
    isStartingScreenShare,
    canVideo,
  } = useVoice()

  const { currentUser } = useAuth()
  const { onlineUsers } = usePresence()
  const { data: serverDetail } = useServerDetail(serverId)
  const connectedPresenceUsers = useMemo(() => usersInVoiceChannel(onlineUsers, channelId), [onlineUsers, channelId])
  // Since when the room has had people: the earliest join among those in it.
  const roomSince = roomOpenSince(connectedPresenceUsers.map((u) => u.voiceJoinedAt))

  const membersMap = useMemo(() => {
    const map: Record<string, { displayName: string; avatarUrl: string | null }> = {}
    if (serverDetail?.members) {
      serverDetail.members.forEach((m) => {
        if (m.userId) {
          map[m.userId.toLowerCase()] = {
            displayName: m.displayName,
            avatarUrl: m.avatarUrl,
          }
        }
      })
    }
    return map
  }, [serverDetail?.members])

  const inThisChannel = activeChannelId === channelId && (isConnected || isConnecting)
  // This browser joined it with the channel's passphrase (docs/e2ee.md §2, "Calls").
  const encryptedCall = useCallKeys((st) => st.inCall === channelId || (variant !== 'dm' && st.channels.has(channelId)))

  // Who is in the room is presence's list; LiveKit adds the media (tracks, speaking) once it is up.
  // The stage never empties while the call connects or re-joins.
  const participants = useMemo(
    () =>
      inThisChannel && isConnected
        ? mergeRoomRoster(livekitParticipants, connectedPresenceUsers, currentUser?.id)
        : mergeRoomRoster([], connectedPresenceUsers, currentUser?.id),
    [inThisChannel, isConnected, livekitParticipants, connectedPresenceUsers, currentUser?.id]
  )

  // In-app fullscreen theater mode & layout options
  const [isInAppFullscreen, setIsInAppFullscreen] = useState(false)
  const [screenFocusMode, setScreenFocusMode] = useState<'exclusive' | 'stage'>('exclusive')
  const [fitMode, setFitMode] = useState<'contain' | 'cover'>('contain')
  // Drawing over the live: 'off' = watching; the toolbar shows while a tool is in hand.
  const [drawTool, setDrawTool] = useState<DrawTool>('off')
  // The user asked for the grid instead of the automatic spotlight (a double click on the
  // live on a computer, the grid key on a phone), and on a phone whether the controls drawn
  // over the picture are showing (a tap on the picture shows/hides them).
  const [forceGrid, setForceGrid] = useState(false)
  const [controlsShown, setControlsShown] = useState(true)
  const phone = isMobileDevice()

  // Multi-stream focus selection
  const [selectedSharerId, setSelectedSharerId] = useState<string | null>(null)

  // A live clicked in the sidebar ("AO VIVO"): focus it once, then clear the request.
  const focusSharerId = useVoiceStore((s) => s.focusSharerId)
  const setFocusSharer = useVoiceStore((s) => s.setFocusSharer)

  const panelRef = useRef<HTMLDivElement>(null)

  // Lives I receive (watching, or my own) vs. everyone live: a live I don't watch is only its
  // still picture, in the grid.
  const allScreenSharers = participants.filter((p) => p.screenTrack)
  const liveSharers = participants.filter((p) => p.isScreenSharing)
  const watchLive = useVoiceStore((s) => s.watchLive)
  const screenCast = useScreenCast(channelId, inThisChannel)
  const stopWatchingLive = useVoiceStore((s) => s.stopWatchingLive)

  useEffect(() => {
    if (!focusSharerId) return
    // Wait until the stream has arrived; if the sharer stopped, drop the request.
    if (participants.some((p) => p.identity === focusSharerId && p.screenTrack)) {
      setSelectedSharerId(focusSharerId)
      setFocusSharer(null)
    } else if (inThisChannel && isConnected && !participants.some((p) => p.identity === focusSharerId)) {
      setFocusSharer(null)
    }
  }, [focusSharerId, participants, inThisChannel, isConnected, setFocusSharer])

  // Who is big on screen: a picked camera or live, else the first live. `activeSharer` is
  // the spotlight only when it is a screen share (annotations, live volume, "AO VIVO").
  const spotlight = pickSpotlight(participants, selectedSharerId, { autoCamera: phone, forceGrid })
  const activeSharer = spotlight?.screenTrack ? spotlight : null
  // Who may draw on that live, as the person sharing chose: nobody hides "Draw", laser only
  // opens it on the laser.
  const drawPolicy = useDrawStore((s) => (activeSharer ? s.policies[activeSharer.identity] : undefined) ?? 'all')
  const drawFirstTool: DrawTool = drawPolicy === 'laser' ? 'laser' : 'pen'
  // The last 30 s of the live on the stage, ready for "Clipar".
  const replay = useLiveReplay(currentRoom ?? null, activeSharer?.identity, activeSharer?.screenTrack)
  const [clip, setClip] = useState<Clip | null>(null)
  const [clipping, setClipping] = useState(false)
  async function clipLive() {
    if (!replay || !activeSharer || clipping) return
    setClipping(true)
    const taken = await takeClip(replay, nameAndAvatar(activeSharer).displayName, t)
    setClipping(false)
    if (taken) setClip(taken)
  }
  // The TV is playing a live of this call: this browser does not receive it, so the message
  // takes the place of its picture (on the stage, or as a tile when the user chose the grid).
  const castSharer = participants.find((p) => p.identity === screenCast.castingSharerId && p.isScreenSharing) ?? null
  const castOnStage = Boolean(castSharer) && !spotlight && !forceGrid
  // Phone call screen: the picture takes the whole screen, controls over it (WhatsApp / Discord).
  const overlayControls = phone && inThisChannel && Boolean(spotlight)
  const controlsVisible = !overlayControls || controlsShown
  // Computer, something big on the stage: every control (the call keys too) floats over the
  // picture while the mouse is on it, and the bottom bar goes away.
  const stageOverlay = !phone && inThisChannel && Boolean(spotlight)
  const [stageHover, setStageHover] = useState(false)
  const stageIdle = useRef<number | undefined>(undefined)
  useEffect(() => () => window.clearTimeout(stageIdle.current), [])

  // A new live (or none): drawing starts over with the tool put away.
  const sharerId = activeSharer?.identity ?? null
  useEffect(() => {
    setDrawTool('off')
  }, [sharerId])

  // Watching two or more lives, only the one on the stage is heard; with none on the stage
  // (the grid, a camera in focus) the one heard last keeps playing.
  const stageLiveId = inThisChannel && activeSharer && !activeSharer.isLocal ? activeSharer.identity : null
  useEffect(() => {
    focusLiveAudio(stageLiveId)
  }, [stageLiveId])

  function wakeStage(e: React.MouseEvent) {
    setStageHover(true)
    window.clearTimeout(stageIdle.current)
    // Resting on a control keeps them all up; resting on the picture hides them after a moment.
    if ((e.target as HTMLElement).closest('[data-stage-controls]')) return
    stageIdle.current = window.setTimeout(() => setStageHover(false), STAGE_IDLE_MS)
  }

  function leaveStage() {
    window.clearTimeout(stageIdle.current)
    setStageHover(false)
  }

  /** Double click on the big picture: it shrinks into a tile next to the people in the room. */
  function shrinkStage(e: React.MouseEvent) {
    if (drawTool !== 'off') return
    if ((e.target as HTMLElement).closest('button, input, [data-stage-controls]')) return
    setSelectedSharerId(null)
    setForceGrid(true)
  }

  /** Double click on a live tile in the grid: it takes the whole stage again. */
  function growLive(identity: string) {
    setForceGrid(false)
    setSelectedSharerId(identity)
  }

  /** "Assistir live" on a live in the grid: receive it and put it on the stage once it arrives. */
  function startWatching(identity: string) {
    watchLive(identity)
    setForceGrid(false)
    setFocusSharer(identity)
  }

  /** "Parar de assistir": stop receiving it; the room goes back to the grid. */
  function stopWatching(identity: string) {
    stopWatchingLive(identity)
    setSelectedSharerId(null)
  }
  const localCamera = participants.find((p) => p.isLocal && p.isVideoEnabled && p.videoTrack) ?? null
  const hasAnyVideo = participants.some((p) => getActiveVideoTrack(p))
  // People in the grid besides their live: someone who is live is shown by the live's tile
  // alone, unless their camera is on too (then the camera gets a tile of its own).
  const gridPeople = participants.filter((p) => !p.isScreenSharing || (p.isVideoEnabled && p.videoTrack))
  const tileCount = gridPeople.length + liveSharers.length

  function liveSubtitle(identity: string) {
    const presenceInfo = onlineUsers[identity.toLowerCase()] || onlineUsers[identity]
    return presenceInfo?.game?.game ?? t('watch.streamingNow')
  }

  function nameAndAvatar(p: (typeof participants)[number]) {
    const idLower = p.identity.toLowerCase()
    const member = membersMap[idLower]
    const presenceInfo = onlineUsers[idLower] || onlineUsers[p.identity]
    return {
      displayName: member?.displayName || presenceInfo?.displayName || p.name,
      avatarUrl: member?.avatarUrl ?? presenceInfo?.avatarUrl ?? null,
    }
  }

  // The sound of the live on the stage: kept per person (and on this device), applied to its
  // audio right away and again whenever it arrives (watching it again, a reconnection).
  const streamVolume = useVoiceVolumeStore((s) => (activeSharer ? liveVolumeOf(activeSharer.identity, s) : 100))
  const setLiveVolume = useVoiceVolumeStore((s) => s.setLiveVolume)
  function handleStreamVolumeChange(val: number) {
    if (activeSharer) setLiveVolume(activeSharer.identity, val)
  }

  // Handle ESC key to exit in-app fullscreen
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      // While drawing, Esc puts the tool away first (ScreenShareAnnotation handles it).
      if (e.key === 'Escape' && isInAppFullscreen && drawTool === 'off') {
        setIsInAppFullscreen(false)
      }
    }
    window.addEventListener('keydown', handleKeyDown)
    return () => window.removeEventListener('keydown', handleKeyDown)
  }, [isInAppFullscreen, drawTool])

  // Nothing left to watch (the live ended, the call was left): fullscreen has no way out
  // on a phone, so leave it.
  const hasSpotlight = Boolean(spotlight)
  useEffect(() => {
    if (isInAppFullscreen && !hasSpotlight) setIsInAppFullscreen(false)
  }, [isInAppFullscreen, hasSpotlight])

  // A new live deserves attention: it takes the spotlight back from the grid the user chose.
  const liveCount = allScreenSharers.length
  const previousLiveCount = useRef(liveCount)
  useEffect(() => {
    if (liveCount > previousLiveCount.current) setForceGrid(false)
    previousLiveCount.current = liveCount
  }, [liveCount])

  // Phone: real fullscreen. A live is wide, so it turns the phone to landscape; a camera
  // stays free to rotate. Closing (button, back, end of the live) gives the orientation back.
  useEffect(() => {
    if (!isInAppFullscreen || !phone) return
    const video = panelRef.current?.querySelector('video')
    const isLive = Boolean(activeSharer)
    const tallPicture = Boolean(video && video.videoHeight > video.videoWidth)
    void enterScreenMode(panelRef.current, { landscape: isLive && !tallPicture })
    const stopListening = onScreenModeExit(() => setIsInAppFullscreen(false))
    return () => {
      stopListening()
      void exitScreenMode()
    }
    // The orientation is decided once, when fullscreen opens: a live that changes later keeps it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isInAppFullscreen, phone])

  // The controls over the picture fade after a few seconds, like a video player.
  useEffect(() => {
    if (!overlayControls) return
    setControlsShown(true)
  }, [overlayControls, spotlight?.identity])
  useEffect(() => {
    if (!overlayControls || !controlsShown) return
    const timer = setTimeout(() => setControlsShown(false), 5000)
    return () => clearTimeout(timer)
  }, [overlayControls, controlsShown])

  function toggleControls(e: React.MouseEvent) {
    // Taps on the picture's own buttons (volume, focus) are not "tap the picture".
    if ((e.target as HTMLElement).closest('button, [role="dialog"], input')) return
    setControlsShown((shown) => !shown)
  }

  /**
   * Microphone, headphones, camera, live and soundboard: the bottom bar, or over the picture.
   * `viewerKeys`: also cast and "Stop watching" for someone else's live (a phone has them at the
   * top, `PhoneStageControls`: nine keys do not fit its width).
   */
  function callKeys(over: boolean, viewerKeys = true) {
    const key = over ? KEY_OVER : KEY
    const idle = over ? KEY_OVER_IDLE : KEY_IDLE
    const iconSize = over ? 18 : 20
    return (
      <>
            <button
              onClick={toggleMute}
              className={`${key} ${isMuted ? KEY_RED : idle}`}
              title={t(isMuted ? 'userbar.unmute' : 'userbar.mute')}
            >
              {isMuted ? <MicOff size={iconSize} /> : <Mic size={iconSize} />}
            </button>

            <button
              onClick={toggleDeafen}
              className={`${key} ${isDeafened ? KEY_RED : idle}`}
              title={t(isDeafened ? 'call.audioOn' : 'call.audioOff')}
            >
              {isDeafened ? <HeadphoneOff size={iconSize} /> : <Headphones size={iconSize} />}
            </button>

            <PermissionContextPopup serverId={serverId} featureKey="video" side="top">
              <button
                onClick={toggleVideo}
                disabled={(!canVideo && !isVideoEnabled) || isStartingVideo}
                aria-busy={isStartingVideo}
                className={`${key} ${isVideoEnabled || isStartingVideo ? KEY_ON : idle} disabled:cursor-not-allowed ${
                  isStartingVideo ? 'disabled:opacity-100' : 'disabled:opacity-40'
                }`}
                title={
                  isStartingVideo
                    ? t('call.cameraStarting')
                    : !canVideo && !isVideoEnabled
                      ? NO_VIDEO
                      : isVideoEnabled
                        ? t('call.cameraOff')
                        : t('call.cameraOn')
                }
              >
                {isStartingVideo ? (
                  <Loader2 size={iconSize} className="animate-spin" />
                ) : isVideoEnabled ? (
                  <Video size={iconSize} />
                ) : (
                  <VideoOff size={iconSize} />
                )}
              </button>
            </PermissionContextPopup>

            {isVideoEnabled && isMobileDevice() && (
              <button
                onClick={switchCamera}
                className={`${key} ${idle}`}
                title={t('call.flipCamera')}
                aria-label={t('call.flipCameraShort')}
              >
                <SwitchCamera size={iconSize} />
              </button>
            )}

            {isScreenSharing ? (
              // While I'm live the key opens the live's options: quality, switch screen, stop…
              <LiveOptions
                onStop={toggleScreenShare}
                align="center"
                sideOffset={10}
                trigger={(open) => (
                  <button
                    type="button"
                    aria-label={t('share.options')}
                    title={t('share.options')}
                    data-testid="live-options-key"
                    className={`${key} ${
                      open
                        ? 'bg-brand text-white'
                        : // Purple, not red: it opens settings, it does not cancel anything.
                          'bg-brand/20 text-text-brand ring-1 ring-inset ring-brand/60 hover:bg-brand/30 hover:text-white'
                    }`}
                  >
                    <MonitorCog size={iconSize} />
                  </button>
                )}
              />
            ) : (
              <PermissionContextPopup serverId={serverId} featureKey="live" side="top">
                <button
                  onClick={toggleScreenShare}
                  disabled={!canVideo || isStartingScreenShare}
                  aria-busy={isStartingScreenShare}
                  className={`${key} ${isStartingScreenShare ? KEY_ON : idle} disabled:cursor-not-allowed ${
                    isStartingScreenShare ? 'disabled:opacity-100' : 'disabled:opacity-40'
                  }`}
                  title={isStartingScreenShare ? t('call.shareStarting') : !canVideo ? NO_VIDEO : t('call.shareScreen')}
                >
                  {isStartingScreenShare ? <Loader2 size={iconSize} className="animate-spin" /> : <ScreenShare size={iconSize} />}
                </button>
              </PermissionContextPopup>
            )}

            {dm ? (
              // A call with a friend: hanging up is one of the call keys (no sidebar room panel to leave from).
              <button
                type="button"
                onClick={leaveVoice}
                className={`${key} ${KEY_RED}`}
                title={t('dmCall.hangUp')}
                aria-label={t('dmCall.hangUp')}
                data-testid="dm-call-hang-up"
              >
                <PhoneOff size={iconSize} strokeWidth={2.2} />
              </button>
            ) : (
              <PermissionContextPopup serverId={serverId} featureKey="manageSounds" side="top">
                <SoundboardButton
                  className={
                    over
                      ? 'w-10 h-10 rounded-[11px] bg-white/10! hover:bg-white/20! text-text-normal! data-[state=open]:bg-brand! data-[state=open]:text-white!'
                      : 'w-11 max-md:w-10 h-11 rounded-xl'
                  }
                />
              </PermissionContextPopup>
            )}

            {/* Someone else's live: cast it to a TV, or stop watching it, apart from the call keys.
                While the TV plays it this browser does not receive it, so only the cast key is left. */}
            {viewerKeys && ((activeSharer && !activeSharer.isLocal) || castSharer) && (
              <>
                <span aria-hidden className={`mx-0.5 w-px self-stretch ${over ? 'bg-white/15' : 'bg-border'}`} />
                {screenCast.available && (
                  <button
                    type="button"
                    onClick={() =>
                      screenCast.casting
                        ? screenCast.stop()
                        : activeSharer && void screenCast.start(activeSharer.identity)
                    }
                    disabled={screenCast.busy}
                    aria-pressed={screenCast.casting}
                    className={`${key} ${screenCast.casting ? KEY_ON : idle} disabled:cursor-not-allowed disabled:opacity-40`}
                    title={t(screenCast.casting ? 'screenCast.stop' : 'screenCast.start')}
                    aria-label={t(screenCast.casting ? 'screenCast.stop' : 'screenCast.start')}
                    data-testid="screen-cast"
                  >
                    {screenCast.busy ? <Loader2 size={iconSize} className="animate-spin" /> : <Cast size={iconSize} />}
                  </button>
                )}
                {activeSharer && !activeSharer.isLocal && (
                  <button
                    type="button"
                    onClick={() => stopWatching(activeSharer.identity)}
                    className={`${key} ${KEY_RED}`}
                    title={t('watch.stop')}
                    aria-label={t('watch.stop')}
                    data-testid="stop-watching-key"
                  >
                    <EyeOff size={iconSize} />
                  </button>
                )}
              </>
            )}
      </>
    )
  }

  return (
    <div
      ref={panelRef}
      className={`flex flex-col select-none transition-all duration-150 max-md:bg-black! ${
        isInAppFullscreen
          ? 'fixed inset-0 z-50 bg-bg-rail'
          : 'relative h-full overflow-hidden'
      } ${overlayControls ? 'bg-black!' : ''}`}
      style={{ background: isInAppFullscreen ? '#111214' : 'var(--color-bg-tertiary)' }}
    >
      {/* Top Header (over the picture on a phone call screen) */}
      <header
        className={
          overlayControls
            ? `absolute inset-x-0 top-0 h-12 px-3 flex items-center justify-between gap-3 z-30 bg-linear-to-b from-black/80 to-transparent transition-opacity duration-200 ${
                controlsVisible ? 'opacity-100' : 'opacity-0 pointer-events-none'
              }`
            : 'h-12 px-3 sm:px-5 flex items-center justify-between gap-3 border-b border-line shrink-0 z-30 bg-bg-column max-md:bg-black max-md:border-transparent'
        }
      >
        {/* Over the picture on a phone only the channel stays here: the room's time and size, the
            topic and the live tags did not fit beside the keys and slid under them (the live's
            name is on the picture, and the grid, from "More options", lists every live). */}
        <div className="flex min-w-0 flex-1 items-center gap-2.5 overflow-hidden">
          <button
            onClick={useUIStore.getState().openMobileNav}
            className="p-1 -ml-1 text-text-muted hover:text-text-primary md:hidden cursor-pointer shrink-0"
            title={t('friends.openMenu')}
          >
            <Menu size={20} />
          </button>
          <svg width="18" height="18" viewBox="0 0 120 120" className="shrink-0 fill-text-success" aria-hidden="true">
            <rect x="14" y="44" width="12" height="32" rx="6" />
            <rect x="38" y="20" width="12" height="80" rx="6" />
            <rect x="62" y="36" width="12" height="48" rx="6" />
            <rect x="86" y="28" width="12" height="64" rx="6" />
          </svg>
          <span className="min-w-0 text-[15px] font-extrabold truncate text-text-primary">
            {channelName}
          </span>
          {connectedPresenceUsers.length > 0 && !overlayControls && (
            <VoiceRoomChip since={roomSince} count={connectedPresenceUsers.length} />
          )}
          {!overlayControls && (dm ? status : <ChannelTopic topic={channelTopic} />)}
          {inThisChannel && isConnecting && (
            <span className="text-xs font-semibold text-text-muted shrink-0">{t('call.connecting')}</span>
          )}
          {inThisChannel && encryptedCall && (
            <span
              title={t(variant === 'dm' ? 'call.e2eeConversationHint' : 'call.e2eeHint')}
              className="flex items-center gap-1 rounded-md bg-bg-surface px-2 py-0.5 text-[11px] font-bold text-text-success shrink-0"
              data-testid="call-encrypted"
            >
              <Lock size={12} aria-hidden /> {t('call.e2ee')}
            </span>
          )}

          {/* Single Stream or Multi-Stream Selector */}
          {/* On a computer the live's name is drawn over the picture instead */}
          {allScreenSharers.length === 1 && activeSharer && !stageOverlay && !overlayControls && (
            <span className="ml-2 px-2 py-0.5 rounded text-[11px] font-bold bg-danger text-white flex items-center gap-1 animate-pulse shrink-0">
              <Tv size={12} /> {t('call.liveName', { name: activeSharer.name })}
            </span>
          )}

          {/* Also shown for a single live while a camera has the focus, to get back to it */}
          {!overlayControls && (allScreenSharers.length > 1 || (allScreenSharers.length === 1 && !activeSharer)) && (
            <div className="flex items-center gap-1 ml-2 bg-bg-primary p-0.5 rounded-lg border border-bg-surface shrink-0">
              <span className="text-[10px] font-bold text-text-muted px-1.5 uppercase">{t('call.livesLabel')}</span>
              {allScreenSharers.map((s) => {
                const isSelected = activeSharer?.identity === s.identity
                return (
                  <button
                    key={s.identity}
                    type="button"
                    onClick={() => setSelectedSharerId(s.identity)}
                    className={`flex items-center gap-1 px-2 py-0.5 rounded text-xs font-semibold transition-all cursor-pointer ${
                      isSelected
                        ? 'bg-brand text-white shadow'
                        : 'text-text-muted hover:text-text-primary hover:bg-bg-surface'
                    }`}
                    title={t('call.focusOn', { name: s.name })}
                  >
                    <Tv size={11} className={isSelected ? 'text-danger' : ''} />
                    <span className="truncate max-w-[90px]">{s.name}</span>
                    {isSelected && <span className="text-[10px] font-normal opacity-80">{t('call.focusTag')}</span>}
                  </button>
                )
              })}
            </div>
          )}
        </div>

        {/* Action Controls in Header */}
        <div className="flex items-center gap-2 shrink-0">
          <button
            onClick={useUIStore.getState().toggleMobileMembers}
            className={`p-1 text-text-muted hover:text-text-primary md:hidden cursor-pointer ${overlayControls || dm ? 'hidden' : ''}`}
            title={t('serverSettings.tabs.members')}
          >
            <Users size={20} />
          </button>
          {/* Phone, something big on the screen: the few keys used while watching, the rest in
              "More options" (on a computer these controls float over the picture). */}
          {overlayControls && spotlight && (
            <PhoneStageControls
              cast={
                screenCast.available && ((activeSharer && !activeSharer.isLocal) || castSharer)
                  ? {
                      casting: screenCast.casting,
                      busy: screenCast.busy,
                      onToggle: () =>
                        screenCast.casting
                          ? screenCast.stop()
                          : activeSharer && void screenCast.start(activeSharer.identity),
                    }
                  : null
              }
              fullscreen={isInAppFullscreen}
              onToggleFullscreen={() => setIsInAppFullscreen(!isInAppFullscreen)}
              live={Boolean(spotlight.screenTrack)}
              onGrid={() => {
                setSelectedSharerId(null)
                setForceGrid(true)
              }}
              streamVolume={
                activeSharer && !activeSharer.isLocal ? { value: streamVolume, onChange: handleStreamVolumeChange } : null
              }
              fitMode={fitMode}
              onToggleFit={() => setFitMode(fitMode === 'contain' ? 'cover' : 'contain')}
              draw={
                activeSharer && drawPolicy !== 'off'
                  ? { on: drawTool !== 'off', onToggle: () => setDrawTool(drawTool === 'off' ? drawFirstTool : 'off') }
                  : null
              }
              onMembers={useUIStore.getState().toggleMobileMembers}
              onStopWatching={activeSharer && !activeSharer.isLocal ? () => stopWatching(activeSharer.identity) : null}
            />
          )}

          {/* Phone, grid chosen by the user: back to the big picture */}
          {inThisChannel && !spotlight && phone && forceGrid && hasAnyVideo && (
            <button
              type="button"
              onClick={() => setForceGrid(false)}
              className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-md text-xs font-semibold bg-bg-surface hover:bg-bg-active text-text-normal transition-colors cursor-pointer"
              title={t('call.backToFeatured')}
              aria-label={t('call.featured')}
            >
              <Maximize2 size={14} />
            </button>
          )}

          {!inThisChannel ? (
            !dm && <button
              onClick={() => joinVoice(channelId, serverId, channelName)}
              className="max-md:hidden flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-semibold transition-opacity hover:opacity-90 cursor-pointer"
              style={{ background: 'var(--color-online)', color: '#fff' }}
            >
              <PhoneCall size={14} />
              {t('sidebar.joinVoice')}
            </button>
          ) : (
            // Leaving lives in the bottom bar; the header shows the connection's ping.
            isConnected && <VoicePing room={currentRoom} />
          )}
          {/* Show / hide the member list, as in a text channel's header (from the xl breakpoint) */}
          {!dm && <MembersToggleButton />}
        </div>
      </header>

      {/* Main Stage View */}
      <div
        className={`flex-1 overflow-hidden flex flex-col items-center justify-center relative min-h-0 ${
          overlayControls ? 'p-0' : stageOverlay ? 'p-0 bg-black' : 'p-3 sm:p-4'
        }`}
      >
        {error && (
          <div
            className="mb-4 px-4 py-2 rounded-lg text-xs font-semibold z-20"
            style={{ background: 'rgba(239, 68, 68, 0.15)', color: 'var(--color-danger)' }}
          >
            {error}
          </div>
        )}

        {inThisChannel ? (
          <div className="flex h-full w-full min-h-0 flex-col md:flex-row md:gap-3">
          <div className="w-full h-full flex flex-col justify-center min-h-0 min-w-0 md:flex-1">
            {spotlight ? (
              <div className="flex-1 flex flex-col lg:flex-row gap-3 min-h-0 h-full w-full">
                {/* Spotlight (screen share or camera) with Slack-style Annotation Overlay for screens */}
                <div
                  className={`flex-1 overflow-hidden bg-black flex items-center justify-center relative min-h-0 h-full w-full group ${
                    overlayControls || stageOverlay ? '' : 'rounded-2xl shadow-2xl border border-line'
                  } ${stageOverlay && !stageHover ? 'cursor-none' : ''}`}
                  onMouseMove={stageOverlay ? wakeStage : undefined}
                  onMouseLeave={stageOverlay ? leaveStage : undefined}
                  onDoubleClick={stageOverlay ? shrinkStage : undefined}
                  data-testid="voice-stage"
                  data-draw-stage
                >
                  <div
                    className="w-full h-full flex-1 flex items-center justify-center relative"
                    onClick={overlayControls ? toggleControls : undefined}
                  >
                    <ParticipantTile
                      key={`spotlight-${spotlight.identity}`}
                      participant={spotlight}
                      {...nameAndAvatar(spotlight)}
                      isSpotlight={true}
                      fitMode={fitMode}
                      edgeToEdge={overlayControls}
                      chromeHidden={overlayControls && !controlsVisible}
                      bare={stageOverlay}
                    />

                    {/* Your own camera, small, while someone else (or a live) is the big picture */}
                    {overlayControls && localCamera && spotlight.identity !== localCamera.identity && (
                      <button
                        type="button"
                        onClick={() => setSelectedSharerId(localCamera.identity)}
                        className="absolute right-3 bottom-28 landscape:bottom-20 z-20 w-24 aspect-[3/4] landscape:w-28 landscape:aspect-video rounded-xl shadow-lg cursor-pointer"
                        aria-label={t('call.myCameraFeatured')}
                        title={t('call.myCameraFeatured')}
                      >
                        <ParticipantTile
                          key={`self-${localCamera.identity}`}
                          participant={localCamera}
                          {...nameAndAvatar(localCamera)}
                          isSpotlight={true}
                          fitMode="cover"
                          compact
                        />
                      </button>
                    )}

                    {/* Live Screen Annotation Canvas */}
                    {activeSharer && (
                      <ScreenShareAnnotation
                        key={`annotation-${activeSharer.identity}`}
                        room={currentRoom}
                        targetSharerId={activeSharer.identity}
                        tool={drawTool}
                        onToolChange={setDrawTool}
                      />
                    )}
                  </div>

                  {/* Computer: every control over the picture, shown while the mouse is on it */}
                  {stageOverlay && (
                    <Tooltip.Provider delayDuration={200}>
                      <div
                        data-fixed-dark
                        className={`pointer-events-none absolute inset-0 z-30 transition-opacity duration-200 has-[[data-state=open]]:opacity-100 focus-within:opacity-100 ${
                          stageHover ? 'opacity-100' : 'opacity-0'
                        }`}
                        data-testid="stage-controls"
                      >
                        {/* Who is on the stage (the tile's own name tag is hidden) */}
                        <div
                          data-fixed-dark
                          className={`absolute left-3 top-3 flex h-[30px] max-w-[40%] items-center gap-2 rounded-[10px] pl-1 pr-2.5 text-xs font-extrabold text-text-primary ${GLASS}`}
                        >
                          <Avatar.Root className="size-5 shrink-0 overflow-hidden rounded-md bg-brand">
                            <PersonImage src={nameAndAvatar(spotlight).avatarUrl ?? undefined} alt="" className="size-full object-cover" />
                            <Avatar.Fallback className="flex size-full items-center justify-center text-[10px] font-bold text-white">
                              {nameAndAvatar(spotlight).displayName[0]?.toUpperCase() ?? '?'}
                            </Avatar.Fallback>
                          </Avatar.Root>
                          <span className="truncate">{nameAndAvatar(spotlight).displayName}</span>
                          {spotlight.isLocal && <span className="shrink-0 text-[11px] font-semibold text-text-muted">{t('call.youTag')}</span>}
                          {activeSharer ? (
                            <span className="shrink-0 rounded-[4px] bg-danger px-1.5 text-[9.5px] font-black leading-[17px] tracking-[0.06em] text-white">
                              {t('sidebar.live')}
                            </span>
                          ) : (
                            spotlight.isMuted && <MicOff size={13} strokeWidth={2.2} className="shrink-0 text-danger" />
                          )}
                        </div>

                        {/* Corner keys: draw, fit, others, shrink, fullscreen */}
                        <div
                          data-stage-controls
                          className={`absolute right-3 top-3 flex gap-1.5 ${stageHover ? 'pointer-events-auto' : ''}`}
                        >
                          {activeSharer && !activeSharer.isLocal && (
                            <button
                              type="button"
                              onClick={() => stopWatching(activeSharer.identity)}
                              className={`${CORNER_KEY} px-3`}
                              data-testid="stop-watching"
                            >
                              <EyeOff size={15} className="text-text-danger" />
                              {t('watch.stop')}
                            </button>
                          )}
                          {activeSharer && replay && !dm && (
                            <StageTip label={t('call.clipTip')}>
                              <button
                                type="button"
                                onClick={clipLive}
                                disabled={clipping}
                                className={`${CORNER_KEY} px-2.5 disabled:opacity-60`}
                                data-testid="clip-live"
                              >
                                {clipping ? <Loader2 size={16} className="animate-spin" /> : <Clapperboard size={16} />}
                                {t('call.clip')}
                              </button>
                            </StageTip>
                          )}
                          {activeSharer && drawPolicy !== 'off' && (
                            <StageTip label={t('call.drawTip')}>
                              <button
                                type="button"
                                onClick={() => setDrawTool(drawTool === 'off' ? drawFirstTool : 'off')}
                                aria-pressed={drawTool !== 'off'}
                                data-draw-key
                                className={`${CORNER_KEY} px-2.5 ${drawTool !== 'off' ? 'bg-brand! text-white' : ''}`}
                              >
                                <PencilLine size={16} />
                                {t('call.draw')}
                              </button>
                            </StageTip>
                          )}
                          <StageTip label={t(fitMode === 'contain' ? 'call.fillTitle' : 'call.fitTitle')}>
                            <button
                              type="button"
                              onClick={() => setFitMode(fitMode === 'contain' ? 'cover' : 'contain')}
                              aria-label={t(fitMode === 'contain' ? 'call.fill' : 'call.fit')}
                              className={CORNER_KEY}
                            >
                              <Scaling size={16} />
                            </button>
                          </StageTip>
                          <StageTip label={t(screenFocusMode === 'exclusive' ? 'call.showOthersSide' : 'call.hideOthers')}>
                            <button
                              type="button"
                              onClick={() => setScreenFocusMode(screenFocusMode === 'exclusive' ? 'stage' : 'exclusive')}
                              aria-label={t(screenFocusMode === 'exclusive' ? 'call.showOthersSide' : 'call.hideOthers')}
                              aria-pressed={screenFocusMode === 'stage'}
                              className={`${CORNER_KEY} ${screenFocusMode === 'stage' ? 'bg-brand! text-white' : ''}`}
                            >
                              <LayoutGrid size={16} />
                            </button>
                          </StageTip>
                          <StageTip label={t('call.shrinkTip')}>
                            <button
                              type="button"
                              onClick={() => {
                                setSelectedSharerId(null)
                                setForceGrid(true)
                              }}
                              aria-label={t('call.shrink')}
                              className={CORNER_KEY}
                            >
                              <Shrink size={16} />
                            </button>
                          </StageTip>
                          <StageTip label={t(isInAppFullscreen ? 'call.exitFullscreen' : 'call.fullscreen')}>
                            <button
                              type="button"
                              onClick={() => setIsInAppFullscreen(!isInAppFullscreen)}
                              aria-label={t(isInAppFullscreen ? 'call.exitFullscreen' : 'call.fullscreen')}
                              className={CORNER_KEY}
                            >
                              {isInAppFullscreen ? <Minimize2 size={16} /> : <Maximize2 size={16} />}
                            </button>
                          </StageTip>
                        </div>

                        {/* The live's own sound (viewers only) */}
                        {activeSharer && !activeSharer.isLocal && (
                          <div
                            data-stage-controls
                            className={`absolute bottom-3 left-3 w-44 rounded-xl p-1.5 ${GLASS} ${stageHover ? 'pointer-events-auto' : ''}`}
                          >
                            <VolumeSlider value={streamVolume} onValueChange={handleStreamVolumeChange} label={t('call.streamSound')} kind="stream" />
                          </div>
                        )}

                        {/* The call keys, the same as the bottom bar */}
                        <div
                          data-stage-controls
                          className={`absolute bottom-3 left-1/2 flex -translate-x-1/2 gap-1.5 rounded-[15px] p-1.5 ${GLASS} ${stageHover ? 'pointer-events-auto' : ''}`}
                        >
                          {callKeys(true)}
                        </div>
                      </div>
                    </Tooltip.Provider>
                  )}
                </div>

                {/* Thumbnails Strip (shown if not in exclusive mode) */}
                {screenFocusMode === 'stage' && !overlayControls && (
                  <div className="lg:w-60 flex lg:flex-col gap-2.5 overflow-x-auto lg:overflow-y-auto shrink-0 max-h-[160px] lg:max-h-full py-1">
                    {participants
                      .filter((p) => p.identity !== spotlight.identity)
                      .map((p) => (
                        <div
                          key={p.identity}
                          onClick={() => {
                            // A live I don't receive yet: watch it, and it takes the stage once it arrives.
                            if (p.isScreenSharing && !p.screenTrack && !p.isLocal) startWatching(p.identity)
                            else if (getActiveVideoTrack(p)) setSelectedSharerId(p.identity)
                          }}
                          data-testid="stage-strip-tile"
                          className={`w-44 lg:w-full shrink-0 aspect-video relative rounded-xl overflow-hidden transition-all ${
                            getActiveVideoTrack(p) || (p.isScreenSharing && !p.isLocal)
                              ? 'cursor-pointer ring-2 ring-brand hover:scale-[1.02]'
                              : ''
                          }`}
                        >
                          <ParticipantTile participant={p} {...nameAndAvatar(p)} />
                          {p.isScreenSharing && (
                            <div className="absolute top-2 left-2 z-10 px-2 py-0.5 rounded text-[10px] font-bold bg-danger text-white flex items-center gap-1 shadow">
                              <Cast size={10} /> {t('call.liveClickToFocus')}
                            </div>
                          )}
                        </div>
                      ))}
                  </div>
                )}
              </div>
            ) : castOnStage ? (
              <div className="flex h-full w-full min-h-0 flex-1" data-testid="voice-stage-cast">
                <ScreenCastNotice deviceName={screenCast.deviceName} onStop={screenCast.stop} />
              </div>
            ) : (
              <div
                className={`w-full h-full max-w-6xl mx-auto flex items-center justify-center p-2`}
              >
                <div
                  className={`w-full grid gap-3 max-h-full overflow-y-auto max-md:flex max-md:flex-wrap max-md:justify-center max-md:content-start ${
                    tileCount <= 1
                      ? 'grid-cols-1 max-w-xl mx-auto'
                      : tileCount === 2
                      ? 'grid-cols-1 md:grid-cols-2 max-w-3xl mx-auto'
                      : tileCount <= 4
                      ? 'grid-cols-2 max-w-4xl mx-auto'
                      : 'grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4'
                  }`}
                >
                  {liveSharers.map((p) =>
                    // A live I receive (one I'm watching, or my own) keeps playing, small; the
                    // others are only their still picture with "Assistir live".
                    p.screenTrack ? (
                      <div
                        key={`live-${p.identity}`}
                        className="max-md:w-[calc(50%-0.375rem)]"
                        onDoubleClick={() => growLive(p.identity)}
                        title={t('call.doubleClickZoom')}
                        data-testid="live-tile-playing"
                      >
                        <ParticipantTile participant={p} {...nameAndAvatar(p)} show="screen" onFocus={() => growLive(p.identity)} />
                      </div>
                    ) : p.identity === castSharer?.identity ? (
                    <div key={`live-${p.identity}`} className="max-md:w-[calc(50%-0.375rem)]">
                      <ScreenCastNotice compact deviceName={screenCast.deviceName} onStop={screenCast.stop} />
                    </div>
                    ) : (
                    <div key={`live-${p.identity}`} className="max-md:w-[calc(50%-0.375rem)]">
                      <LiveGridTile
                        channelId={channelId}
                        userId={p.identity}
                        name={nameAndAvatar(p).displayName}
                        avatarUrl={nameAndAvatar(p).avatarUrl}
                        subtitle={liveSubtitle(p.identity)}
                        onWatch={() => startWatching(p.identity)}
                      />
                    </div>
                    )
                  )}
                  {gridPeople.map((p) => (
                    <div key={p.identity} className="max-md:w-[calc(50%-0.375rem)]">
                      <ParticipantTile
                        participant={p}
                        {...nameAndAvatar(p)}
                        // Their live has a tile of its own: here, their camera.
                        show={p.isScreenSharing ? 'camera' : undefined}
                        onFocus={p.isScreenSharing ? undefined : () => setSelectedSharerId(p.identity)}
                      />
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
          </div>
        ) : (
          <div className="text-center max-w-sm w-full px-6">
            {connectedPresenceUsers.length > 0 ? (
              <div className="flex flex-col items-center gap-6">
                <div className="flex items-center justify-center -space-x-3 overflow-hidden py-1">
                  {connectedPresenceUsers.map((u) => {
                    const member = membersMap[u.userId.toLowerCase()]
                    const displayName = member?.displayName || u.displayName || t('friends.user')
                    const avatarUrl = member?.avatarUrl ?? u.avatarUrl

                    return (
                      <Avatar.Root
                        key={u.userId}
                        className="w-16 h-16 rounded-full border-4 border-bg-primary overflow-hidden bg-bg-primary shadow-lg"
                      >
                        <PersonImage
                          src={avatarUrl ?? undefined}
                          alt={displayName}
                          className="w-full h-full object-cover"
                        />
                        <Avatar.Fallback className="w-full h-full flex items-center justify-center font-bold text-white bg-brand text-lg">
                          {displayName[0]?.toUpperCase() ?? '?'}
                        </Avatar.Fallback>
                      </Avatar.Root>
                    )
                  })}
                </div>

                <div className="space-y-1.5">
                  <h3 className="text-xl font-bold text-text-primary">{channelName}</h3>
                  <p className="text-sm text-text-muted">
                    {connectedPresenceUsers.length === 1
                      ? connectedPresenceUsers[0].displayName
                        ? t('call.onePresent', { name: connectedPresenceUsers[0].displayName })
                        : t('call.manyPresent', { count: 1 })
                      : t('call.manyPresent', { count: connectedPresenceUsers.length })}
                  </p>
                </div>

                <button
                  onClick={() => joinVoice(channelId, serverId, channelName)}
                  className="flex items-center justify-center gap-2 px-8 py-3 rounded-full text-sm font-bold bg-success hover:bg-success-hover text-white transition-colors cursor-pointer"
                >
                  <PhoneCall size={18} />
                  <span>{t('call.joinRoom')}</span>
                </button>
              </div>
            ) : (
              <div className="flex flex-col items-center gap-6">
                <div className="w-24 h-24 rounded-full bg-success/10 ring-1 ring-success/25 flex items-center justify-center">
                  <Volume2 size={40} className="text-text-success" />
                </div>
                <div className="space-y-1.5">
                  <h3 className="text-xl font-bold text-text-primary">{channelName}</h3>
                  <p className="text-sm text-text-muted">
                    {t('call.emptyRoom')}
                  </p>
                </div>
                <button
                  onClick={() => joinVoice(channelId, serverId, channelName)}
                  className="flex items-center justify-center gap-2 px-8 py-3 rounded-full text-sm font-bold bg-success hover:bg-success-hover text-white transition-colors cursor-pointer"
                >
                  <PhoneCall size={18} />
                  <span>{t('call.connectVoice')}</span>
                </button>
              </div>
            )}
          </div>
        )}
      </div>

      {/* Bottom bar with the call keys (on a computer they float over a live or camera instead) */}
      {inThisChannel && !stageOverlay && (
        <div
          // Desktop: 74px tall, the same line as the user card on the left (66px + 8px margin).
          // Phone call screen: over the picture, fading with it; compact when the phone is sideways.
          className={
            overlayControls
              ? `absolute inset-x-0 bottom-0 z-30 flex items-center justify-center gap-3 px-3 pt-8 pb-[max(1rem,env(safe-area-inset-bottom))] landscape:pt-4 landscape:pb-2 bg-linear-to-t from-black/85 to-transparent transition-opacity duration-200 ${
                  controlsVisible ? 'opacity-100' : 'opacity-0 pointer-events-none'
                }`
              : 'p-3.5 md:h-[74px] md:py-0 flex items-center justify-center gap-3 border-t border-line bg-bg-column shrink-0 z-30 max-md:bg-black! max-md:border-transparent max-md:px-3 max-md:pt-2 max-md:pb-[max(1rem,env(safe-area-inset-bottom))]'
          }
        >
          <div className="flex items-center gap-1.5 max-md:gap-1 p-1.5 rounded-2xl bg-bg-primary border border-bg-surface max-md:flex-1 max-md:justify-between">
          {callKeys(false, !phone)}

          {/* On a computer you leave from the voice panel in the sidebar; on a phone the
              sidebar is hidden, so this is the only way out of the call. */}
          {!dm && <button
            onClick={leaveVoice}
            className="md:hidden h-11 px-3 rounded-xl flex items-center gap-2 text-[13px] font-bold bg-danger hover:bg-danger-hover text-white transition-colors cursor-pointer"
            title={t('sidebar.disconnect')}
            aria-label={t('sidebar.disconnect')}
          >
            <PhoneOff size={18} strokeWidth={2.2} />
          </button>}
          </div>
        </div>
      )}
      {clip && <ClipDialog clip={clip} serverId={serverId} onClose={() => setClip(null)} />}
    </div>
  )
}
