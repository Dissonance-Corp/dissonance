import { useTranslation } from 'react-i18next'
import { conversationOfRoom } from '@/lib/dmCall'
import { useNavigate } from 'react-router-dom'
import * as Tooltip from '@radix-ui/react-tooltip'
import {
  Phone,
  Video,
  VideoOff,
  ScreenShare,
  ScreenShareOff,
  Loader2,
} from 'lucide-react'
import { useVoice } from '@/hooks/useVoice'
import { useServerDetail } from '@/hooks/useServers'
import { VoicePing } from '@/components/voice/VoicePing'
import { SoundboardButton } from '@/components/voice/Soundboard'
import { VoiceWave } from '@/components/voice/VoiceWave'
import { LiveStrip } from '@/components/voice/LiveStrip'
import { GameShareCard } from '@/components/voice/GameShareCard'
import { useGameShareSuggestion } from '@/hooks/useGameShareSuggestion'
import { useAudioSettingsStore } from '@/stores/audioSettingsStore'
import { PermissionContextPopup } from '@/components/ui/PermissionContextPopup'

/** The brand purple, faded: the voice track sits behind text and must not compete with it. */
const WAVE_COLOR = 'rgba(118, 103, 245, 0.3)'
const ACTION = 'flex items-center justify-center h-10 rounded-xl transition-colors cursor-pointer disabled:cursor-not-allowed disabled:opacity-40'

export function VoiceControlsBar() {
  const { t } = useTranslation()
  const NO_VIDEO = t('call.noVideo')
  const navigate = useNavigate()
  const {
    isConnected,
    isConnecting,
    activeChannelId,
    activeServerId,
    activeChannelName,
    isVideoEnabled,
    isScreenSharing,
    isStartingVideo,
    isStartingScreenShare,
    canVideo,
    currentRoom,
    leaveVoice,
    toggleVideo,
    toggleScreenShare,
  } = useVoice()

  const { suggestion: gameToShare, dismiss: dismissGame } = useGameShareSuggestion(
    isConnected && canVideo && !isScreenSharing,
  )
  const { data: server } = useServerDetail(activeServerId)
  const showVoiceWave = useAudioSettingsStore((s) => s.showVoiceWave)

  if (!isConnected && !isConnecting) return null

  return (
    <div className="flex flex-col select-none">
      {/* While I'm live: elapsed time, what is shared, and the live's options */}
      {isScreenSharing && <LiveStrip onStop={toggleScreenShare} />}

      {/* Status: your own voice runs as an audio track behind the room name */}
      <div className="relative flex items-center gap-2.5 pl-3.5 pr-2.5 py-2.5">
        {showVoiceWave && (
          <VoiceWave
            identity={currentRoom?.localParticipant.identity ?? null}
            color={WAVE_COLOR}
            className="absolute inset-0 w-full h-full pointer-events-none"
          />
        )}
        <button
          onClick={() => {
            // A call with a friend lives in our conversation.
            const conversation = conversationOfRoom(activeChannelId)
            if (conversation) navigate(`/app/dm/${conversation}`)
            else if (activeServerId && activeChannelId) {
              navigate(`/app/servers/${activeServerId}/channels/${activeChannelId}`)
            }
          }}
          className="group relative min-w-0 flex-1 text-left cursor-pointer"
        >
          {/* Status like a mixing desk: a glowing LED, "AO VIVO" and the signal */}
          <span className="flex h-4 items-center gap-1.5">
            <span
              className={`size-2 shrink-0 rounded-full ${
                isConnecting ? 'bg-warning animate-pulse' : 'bg-success shadow-[0_0_8px_#35C98A]'
              }`}
            />
            <span
              className={`text-xs font-extrabold leading-none tracking-[0.1em] ${
                isConnecting ? 'text-text-warning' : 'text-text-success'
              }`}
            >
              {t(isConnecting ? 'voicePanel.connecting' : 'sidebar.live')}
            </span>
            {!isConnecting && <VoicePing room={currentRoom} />}
          </span>
          <span className="mt-1 block truncate text-[15px] font-extrabold leading-tight text-text-primary">
            {activeChannelName || t('call.voiceChannel')}
            {server?.name && <span className="text-xs font-semibold text-text-muted"> em {server.name}</span>}
          </span>
        </button>

        {/* Discreet but unlike the other keys: a handset laid down (hang up), only red on hover */}
        <Tooltip.Provider delayDuration={200}>
          <Tooltip.Root>
            <Tooltip.Trigger asChild>
              <button
                onClick={leaveVoice}
                aria-label={t('sidebar.disconnect')}
                data-testid="voice-hang-up"
                className="relative flex items-center justify-center size-8 shrink-0 rounded-lg bg-bg-field text-text-secondary hover:bg-danger hover:text-white transition-colors cursor-pointer"
              >
                <Phone size={16} strokeWidth={1.8} fill="currentColor" className="rotate-[135deg]" />
              </button>
            </Tooltip.Trigger>
            <Tooltip.Portal>
              <Tooltip.Content
                side="top"
                align="center"
                // Clears the panel's top edge, so the label sits above the panel, not on it.
                sideOffset={20}
                className="z-50 rounded-md border border-border bg-bg-rail px-2.5 py-1.5 text-xs font-bold text-text-primary shadow-lg"
              >
                {t('sidebar.disconnect')}
                <Tooltip.Arrow width={10} height={5} className="fill-border" />
              </Tooltip.Content>
            </Tooltip.Portal>
          </Tooltip.Root>
        </Tooltip.Provider>
      </div>

      {/* A game is running and nobody sees it yet: offer to share its window */}
      {gameToShare && !isStartingScreenShare && (
        <GameShareCard
          game={gameToShare}
          onShare={toggleScreenShare}
          onDismiss={dismissGame}
        />
      )}

      {/* Actions */}
      <div className="grid grid-cols-4 gap-1.5 px-2.5 pb-2.5">
        <PermissionContextPopup serverId={activeServerId} featureKey="video" side="top" className="flex w-full">
          <button
            onClick={toggleVideo}
            disabled={(!canVideo && !isVideoEnabled) || isStartingVideo}
            aria-busy={isStartingVideo}
            title={
              isStartingVideo
                ? t('call.cameraStarting')
                : !canVideo && !isVideoEnabled
                  ? NO_VIDEO
                  : isVideoEnabled
                    ? t('call.cameraOff')
                    : t('call.cameraOn')
            }
            aria-label={t(isStartingVideo ? 'call.cameraStartingAria' : isVideoEnabled ? 'call.cameraOff' : 'call.cameraOn')}
            className={`w-full ${ACTION} ${isStartingVideo ? 'disabled:opacity-100' : ''} ${
              isVideoEnabled || isStartingVideo
                ? 'bg-success text-white hover:bg-success-hover'
                : 'bg-bg-surface hover:bg-bg-active text-text-secondary hover:text-text-primary'
            }`}
          >
            {isStartingVideo ? (
              <Loader2 size={19} className="animate-spin" />
            ) : isVideoEnabled ? (
              <Video size={19} />
            ) : (
              <VideoOff size={19} />
            )}
          </button>
        </PermissionContextPopup>

        <PermissionContextPopup serverId={activeServerId} featureKey="live" side="top" className="flex w-full">
          <button
            onClick={toggleScreenShare}
            disabled={(!canVideo && !isScreenSharing) || isStartingScreenShare}
            aria-busy={isStartingScreenShare}
            title={
              isStartingScreenShare
                ? t('call.shareStarting')
                : !canVideo && !isScreenSharing
                  ? NO_VIDEO
                  : isScreenSharing
                    ? t('call.stopShare')
                    : t('call.shareScreen')
            }
            aria-label={
              isStartingScreenShare
                ? t('call.shareStartingAria')
                : isScreenSharing
                  ? t('call.stopShare')
                  : t('call.shareScreen')
            }
            className={`w-full ${ACTION} ${isStartingScreenShare ? 'disabled:opacity-100' : ''} ${
              isScreenSharing
                ? 'bg-danger/15 text-text-danger ring-1 ring-inset ring-danger/60 hover:bg-danger/25'
                : isStartingScreenShare
                  ? 'bg-brand text-white'
                  : 'bg-bg-surface hover:bg-bg-active text-text-secondary hover:text-text-primary'
            }`}
          >
            {isStartingScreenShare ? (
              <Loader2 size={19} className="animate-spin" />
            ) : isScreenSharing ? (
              // While live the key stops it: crossed-out screen.
              <ScreenShareOff size={19} data-testid="stop-live-icon" />
            ) : (
              <ScreenShare size={19} />
            )}
          </button>
        </PermissionContextPopup>

        {/* The soundboard is a server's: none in a call with a friend. */}
        {!conversationOfRoom(activeChannelId) && (
          <PermissionContextPopup serverId={activeServerId} featureKey="manageSounds" side="top" className="flex w-full">
            <SoundboardButton className="w-full h-10 rounded-xl" />
          </PermissionContextPopup>
        )}
      </div>
    </div>
  )
}
