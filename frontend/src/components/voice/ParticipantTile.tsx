import { useTranslation } from 'react-i18next'
import { useEffect, useRef, useState } from 'react'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import * as Popover from '@radix-ui/react-popover'
import { MicOff, HeadphoneOff, Sliders, Maximize2 } from 'lucide-react'
import { getActiveVideoTrack, useVoiceStore, type VoiceParticipant } from '@/stores/voiceStore'
import { useAvatarColor } from '@/hooks/useAvatarColor'
import { rgbToCss } from '@/lib/avatarColor'
import { isPortrait } from '@/lib/cameraCapture'
import { useSoundboardActivity } from '@/lib/soundboard'
import { VolumeSlider } from '@/components/ui/VolumeSlider'
import { useVoiceVolumeStore, volumeOf } from '@/stores/voiceVolumeStore'
import { SpeakingBars } from '@/components/voice/SpeakingBars'
import { useProfileModalStore } from '@/stores/profileModalStore'

/**
 * The shape of a tile in the room grid: square on a phone (two per row), 16:9 from `sm` on.
 * Lives (`LiveGridTile`, `ScreenCastNotice`) use it too, so they are as big as the people.
 */
export const GRID_TILE_SHAPE = 'aspect-square sm:aspect-video'

export function ParticipantTile({
  participant,
  displayName,
  avatarUrl,
  isSpotlight = false,
  fitMode = 'contain',
  edgeToEdge = false,
  compact = false,
  show,
  bare = false,
  onFocus,
  chromeHidden = false,
}: {
  participant: VoiceParticipant
  displayName?: string
  avatarUrl?: string | null
  isSpotlight?: boolean
  fitMode?: 'contain' | 'cover'
  /** Phone call screen: the picture fills the whole screen, with the controls drawn over it. */
  edgeToEdge?: boolean
  /**
   * Phone call screen with its controls put away (a tap on the picture): the name and the
   * volume key go with them, so nothing is left floating over the picture.
   */
  chromeHidden?: boolean
  /** A small floating preview (e.g. your own camera while someone else is in the spotlight). */
  compact?: boolean
  /**
   * Which picture: 'screen' = only their live (with the AO VIVO tag), 'camera' = only their
   * camera (an avatar without one). Default: the live if any, else the camera.
   */
  show?: 'screen' | 'camera'
  /** The panel draws its own name and controls over this tile (big live on a computer). */
  bare?: boolean
  /** Puts this tile's video in the big spotlight. Only offered while it has video. */
  onFocus?: () => void
}) {
  const videoRef = useRef<HTMLVideoElement>(null)
  const volume = useVoiceVolumeStore((s) => volumeOf(participant.identity, s))
  const setPersonVolume = useVoiceVolumeStore((s) => s.setVolume)
  const { t } = useTranslation()
  const nameToDisplay = displayName || participant.name || t('friends.user')
  // A click on their photo or name opens their profile (not on the phone's tap-to-hide).
  const openProfile = useProfileModalStore((s) => s.openProfile)
  const profileProps = {
    role: 'button' as const,
    tabIndex: 0,
    title: t('profile.title'),
    onClick: (e: React.MouseEvent) => {
      e.stopPropagation()
      openProfile(participant.identity)
    },
    onKeyDown: (e: React.KeyboardEvent) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault()
        e.stopPropagation()
        openProfile(participant.identity)
      }
    },
  }
  // Card colour = dominant colour of the user's photo (like Discord mobile).
  const tileColor = useAvatarColor(avatarUrl)

  const iAmDeafened = useVoiceStore((s) => s.isDeafened)
  // Deafened, I hear no one: nobody else shows as talking, nor with the sound ring.
  const hearsThem = participant.isLocal || !iAmDeafened
  const isSpeaking = hearsThem && participant.isSpeaking && !participant.isMuted && !participant.isDeafened
  // Their soundboard sound is playing: purple ring instead of the green one.
  const playingSound = useSoundboardActivity((s) => Boolean(s.activity[participant.identity])) && hearsThem
  const activeVideoTrack =
    show === 'screen'
      ? participant.screenTrack
      : show === 'camera'
        ? participant.isVideoEnabled
          ? participant.videoTrack
          : undefined
        : getActiveVideoTrack(participant)
  const isLive = show === 'screen'

  // A phone's camera is a tall picture: the tile follows its shape instead of cropping it.
  const [portrait, setPortrait] = useState(false)

  useEffect(() => {
    const el = videoRef.current
    if (el && activeVideoTrack) {
      const measure = () => setPortrait(isPortrait(el.videoWidth, el.videoHeight))
      activeVideoTrack.attach(el)
      el.addEventListener('loadedmetadata', measure)
      el.addEventListener('resize', measure)
      measure()
      return () => {
        el.removeEventListener('loadedmetadata', measure)
        el.removeEventListener('resize', measure)
        activeVideoTrack.detach(el)
      }
    }
  }, [activeVideoTrack])
  // Only meaningful while a camera is showing (the flag is stale, and unused, without one).
  const tallCamera = Boolean(activeVideoTrack) && portrait && (show === 'camera' || !participant.screenTrack)

  // The share's sound is NOT attached here: useVoice already plays every subscribed audio
  // track (voice and screen share) once, in its own element. A second attach would play
  // the stream twice.

  // Same per-person volume as the right-click menu (microphone only; the share's sound has its
  // own control in VoiceChannelPanel). The store applies it to the audio elements.
  function handleVolumeChange(val: number) {
    setPersonVolume(participant.identity, val)
  }

  // Over the picture the name sits below the top controls; in a preview it is kept small.
  const fade = `transition-opacity duration-200 ${chromeHidden ? 'opacity-0 pointer-events-none' : ''}`
  const nameClass = edgeToEdge
    ? `absolute top-14 left-3 max-w-[calc(100%-24px)] flex items-center gap-2 h-7 px-2.5 rounded-[7px] text-[13px] font-bold text-white bg-[rgba(14,15,17,0.8)] backdrop-blur-md ${fade}`
    : compact
      ? 'absolute bottom-1 left-1 right-1 flex items-center justify-center gap-1 h-5 px-1.5 rounded-[6px] text-[10px] font-bold text-white bg-[rgba(14,15,17,0.8)]'
      : 'absolute bottom-3 left-3 max-sm:bottom-2 max-sm:left-1/2 max-sm:-translate-x-1/2 max-w-[calc(100%-24px)] flex items-center gap-2 h-7 px-2.5 rounded-[7px] text-[13px] font-bold text-white bg-[rgba(14,15,17,0.8)] backdrop-blur-md'

  return (
    <div
      className={`relative flex flex-col items-center justify-center overflow-hidden transition-[border-color,box-shadow] duration-75 group select-none ${
        edgeToEdge || bare ? 'rounded-none border-0' : compact ? 'rounded-xl border' : 'rounded-[14px] border-2'
      } ${
        isSpotlight
          ? 'w-full h-full flex-1 min-h-0'
          : tallCamera
            ? 'aspect-[3/4] sm:aspect-video w-full'
            : `${GRID_TILE_SHAPE} w-full`
      } ${
        isLive
          ? 'border-brand/70'
          : isSpeaking
            ? 'border-brand shadow-[0_0_0_4px_rgba(118,103,245,0.18)]'
            : 'border-line'
      } ${activeVideoTrack ? '' : 'bg-bg-column'}`}
      // Behind a big live on a computer the bars around the picture are plain black.
      style={activeVideoTrack ? { background: bare ? '#000' : 'var(--color-bg-secondary)' } : undefined}
    >
      {activeVideoTrack ? (
        <video
          ref={videoRef}
          autoPlay
          playsInline
          className={`w-full h-full ${
            isLive || (show !== 'camera' && participant.screenTrack) || isSpotlight
              ? fitMode === 'cover'
                ? 'object-cover'
                : 'object-contain'
              : tallCamera
                ? 'object-contain'
                : 'object-cover'
          }`}
        />
      ) : (
        <>
          {/* A wash of the photo's colour over the dark card. */}
          <div className="absolute inset-0" style={{ background: rgbToCss(tileColor, 0.18) }} />
          <Avatar.Root
            {...profileProps}
            data-testid="tile-profile"
            className={`relative w-24 h-24 max-sm:w-[42%] max-sm:h-auto max-sm:aspect-square rounded-[22px] overflow-hidden flex items-center justify-center cursor-pointer transition-all duration-75 ${
              playingSound ? 'ring-4 ring-brand shadow-[0_0_16px_rgba(118,103,245,0.8)] scale-105' : ''
            }`}
            style={{ background: rgbToCss(tileColor) }}
          >
            <PersonImage src={avatarUrl} alt={nameToDisplay} playing={isSpeaking} className="w-full h-full object-cover" />
            <Avatar.Fallback className="w-full h-full flex items-center justify-center text-[34px] font-extrabold text-white">
              {nameToDisplay[0]?.toUpperCase() ?? '?'}
            </Avatar.Fallback>
          </Avatar.Root>
        </>
      )}

      {/* Participant name and status badges */}
      {!bare && (
        <div data-fixed-dark className={nameClass}>
          {isLive && (
            <span className="shrink-0 rounded-[4px] bg-danger px-1.5 py-px text-[9.5px] font-black tracking-[0.06em]">
              {t('sidebar.live')}
            </span>
          )}
          <span {...profileProps} className="truncate cursor-pointer hover:underline">{nameToDisplay}</span>
          {participant.isLocal && !compact && (
            <span className="shrink-0 text-[11px] font-semibold text-text-muted">{t('call.youTag')}</span>
          )}
          {isSpeaking && !compact && <SpeakingBars className="shrink-0" />}
          {participant.isMuted && (
            <MicOff size={compact ? 11 : 14} strokeWidth={2.2} className="shrink-0 text-danger" />
          )}
          {participant.isDeafened && !compact && (
            <HeadphoneOff size={14} strokeWidth={2.2} className="shrink-0 text-danger" />
          )}
        </div>
      )}

      {/* Focus: make this video big (camera or screen) */}
      {onFocus && activeVideoTrack && !bare && (
        <button
          type="button"
          onClick={onFocus}
          className="absolute top-2 left-2 p-1.5 rounded-full bg-black/60 hover:bg-black/80 text-white transition-[opacity,background-color] opacity-0 group-hover:opacity-100 focus-visible:opacity-100 max-sm:opacity-100 cursor-pointer backdrop-blur-md"
          title={t('call.focusOnVideo', { name: nameToDisplay })}
          aria-label={t('call.focusOnVideo', { name: nameToDisplay })}
        >
          <Maximize2 size={14} />
        </button>
      )}

      {/* Volume slider control popover for remote participants */}
      {!participant.isLocal && !compact && !bare && !isLive && (
        <div
          className={`absolute ${
            edgeToEdge ? 'top-14 right-3' : 'top-2 right-2'
          } ${edgeToEdge ? fade : 'opacity-0 group-hover:opacity-100 max-sm:opacity-100 transition-opacity'}`}
        >
          <Popover.Root>
            <Popover.Trigger asChild>
              <button
                type="button"
                className="p-1.5 rounded-full bg-black/60 hover:bg-black/80 text-white transition-colors cursor-pointer backdrop-blur-md"
                title={t('call.adjustVolume')}
              >
                <Sliders size={14} />
              </button>
            </Popover.Trigger>
            <Popover.Portal>
              <Popover.Content
                side="bottom"
                align="end"
                className="w-48 bg-bg-primary border border-bg-surface p-3 rounded-lg shadow-xl text-xs space-y-2 z-50 text-text-normal"
              >
                <p className="font-semibold text-text-primary">{t('call.userVolume')}</p>
                <VolumeSlider max={100} value={volume} onValueChange={handleVolumeChange} label={t('call.volumeOf', { name: nameToDisplay })} kind="voice" />
              </Popover.Content>
            </Popover.Portal>
          </Popover.Root>
        </div>
      )}
    </div>
  )
}
