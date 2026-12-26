import i18n from '@/i18n'
import { useCallback } from 'react'
import {
  Room,
  RoomEvent,
  ConnectionState,
  DisconnectReason,
  ParticipantEvent,
  Track,
  TrackEvent,
  type RemoteParticipant,
  type RemoteTrackPublication,
  type RemoteTrack,
  type Participant,
  type LocalAudioTrack,
  type LocalVideoTrack,
  type LocalTrackPublication,
  createLocalTracks,
  createLocalScreenTracks,
  ExternalE2EEKeyProvider,
} from 'livekit-client'
// LiveKit's frame encryption runs in a worker of its own (encrypted voice channels).
import E2EEWorker from 'livekit-client/e2ee-worker?worker'
import { callKey, useCallKeys } from '@/lib/callKeys'
import { CallKeyProvider } from '@/lib/callKeyProvider'
import { e2ee, onE2eeUpdates } from '@/e2ee/session'
import { explain } from '@/e2ee/dm'
import type { CallKey } from '@/e2ee/protocol'
import { micCaptureOptions, useAudioSettingsStore } from '@/stores/audioSettingsStore'
import { applyOutputDevice } from '@/lib/audioDevices'
import { createNoiseGateProcessor } from '@/lib/noiseGate'
import { SOUNDBOARD_TOPIC, receiveSound, stopAllSounds } from '@/lib/soundboard'
import { LIVE_WATCH_TOPIC, announceWatchChanges, receiveLiveWatch } from '@/lib/liveWatch'
import { useVoiceStore, type VoiceParticipant } from '@/stores/voiceStore'
import { isCastingLive, stopCasting, useScreenCastStore } from '@/stores/screenCastStore'
import { updateGlobalVoiceChannel } from '@/hooks/usePresence'
import { toast } from '@/stores/toastStore'
import {
  classifyScreenShareError,
  isConstraintError,
  leaksOwnAudio,
  DISPLAY_MEDIA_EXTRAS,
  SCREEN_AUDIO,
} from '@/lib/screenShare'
import { playSound } from '@/lib/soundEffects'
import { startSpeakingMonitor, type SpeakingMonitor } from '@/lib/speakingDetector'
import { translateApiError, errorMessage } from '@/lib/apiErrors'
import { liveContentHint, liveDegradationPreference, liveEncoding, liveMaxBitrate, liveVideoConstraints } from '@/lib/liveSettings'
import { VIDEO_LANDSCAPE, VIDEO_LIMITS, capEncodings, videoDownscaleFactor } from '@/lib/videoLimits'
import { useLiveStore } from '@/stores/liveStore'
import { cameraCaptureOptions, cameraDevice } from '@/lib/cameraCapture'
import { syncCameraBlur } from '@/lib/cameraBlur'
import { startVoiceService, stopVoiceService } from '@/lib/voiceBackground'
import {
  APP_RECONNECT_WINDOW_MS,
  MAX_AUTO_REJOINS,
  REJOIN_RESET_MS,
  WEB_RECONNECT_WINDOW_MS,
  createReconnectPolicy,
  isAndroidApp,
  keepCallOnPageFreeze,
  rejoinDelayMs,
  shouldAutoRejoin,
} from '@/lib/voiceResilience'
import { setSocketBackgroundReconnect } from '@/lib/socket'
import { clearVoiceSession, loadVoiceSession, saveVoiceSession } from '@/lib/voiceSession'
import { conversationOfRoom, dmRoom, type DmCall } from '@/lib/dmCall'
import { useDmCallStore } from '@/stores/dmCallStore'
import {
  clearOverlay,
  dropOverlayAuthor,
  forwardDrawToOverlay,
  setOverlayEnabled,
  setOverlayPolicy,
  startAnnotationOverlay,
  stopAnnotationOverlay,
} from '@/lib/annotationOverlay'
import { drawPacket, parseDraw } from '@/lib/drawStrokes'
import { useDrawStore } from '@/stores/drawStore'
import { applyVoiceVolumes, livePlaybackVolume, playbackVolume } from '@/stores/voiceVolumeStore'
import { startLiveThumbnails } from '@/lib/liveThumbnails'

let currentRoom: Room | null = null
// Local voice activity per participant identity; the server's `isSpeaking` lags ~0.5-1s.
const speakingMonitors = new Map<string, SpeakingMonitor>()

// Right after (re)connecting, the people already in the room show up as "arriving": no sound for them.
const ARRIVAL_QUIET_MS = 1500
// A leave is confirmed a moment later: a full reconnect makes everyone "leave" and come back.
export const LEAVE_CONFIRM_MS = 400
// Several people at once (a room emptying) make one sound, not a burst.
const PRESENCE_SOUND_GAP_MS = 300
let presenceQuietUntil = 0
/** The call dropped and is coming back: "disconnected" played once, "reconnected" plays when it is back. */
let dropped = false

function callDropped() {
  if (dropped) return
  dropped = true
  playSound('disconnected')
}

function callBack() {
  if (!dropped) return
  dropped = false
  playSound('reconnected')
}
let lastPresenceSound = 0

/** Someone else joined or left my call: a short sound, unless it is not a real arrival or departure. */
function playPresenceSound(room: Room, kind: 'join' | 'leave') {
  if (room !== currentRoom || room.state !== ConnectionState.Connected) return
  const now = Date.now()
  if (now < presenceQuietUntil || now - lastPresenceSound < PRESENCE_SOUND_GAP_MS) return
  // Deafened: I hear nothing from the call, these sounds included.
  if (useVoiceStore.getState().isDeafened) return
  lastPresenceSound = now
  if (kind === 'join') playSound('personJoin')
  else playSound('personLeave')
}

function watchSpeaking(room: Room, p: Participant) {
  speakingMonitors.get(p.identity)?.stop()
  speakingMonitors.set(
    p.identity,
    startSpeakingMonitor(
      () => p.getTrackPublication(Track.Source.Microphone)?.track?.mediaStreamTrack,
      () => {
        if (currentRoom === room) syncRoomParticipants(room)
      }
    )
  )
}

function unwatchSpeaking(identity: string) {
  speakingMonitors.get(identity)?.stop()
  speakingMonitors.delete(identity)
}

/**
 * Reads the live spectrum of someone's microphone in the call (see `readSpectrum`).
 * Polled by the voice wave in the sidebar; false when there is nothing to read.
 */
export function readVoiceSpectrum(identity: string, out: Uint8Array<ArrayBuffer>) {
  return speakingMonitors.get(identity)?.readSpectrum(out) ?? false
}

// ---------------------------------------------------------------------------
// Live (screen share) controls, used by the live strip's menu
// ---------------------------------------------------------------------------

function liveVideoTrack() {
  return currentRoom?.localParticipant.getTrackPublication(Track.Source.ScreenShare)?.track
}

/**
 * Holds what a published video track sends to the 720p/30 fps limit (`VIDEO_LIMITS`), whatever
 * the capture really delivered: a browser may hand back a bigger picture than asked for, and
 * LiveKit sizes the layers from that. The layers are scaled down to fit and the frame rate is
 * capped. With `ceiling`, the top layer's bitrate also moves to it (smaller layers keep their
 * share). It only tightens, so it is safe to call again.
 */
async function limitVideoSender(video: LocalVideoTrack, ceiling?: number) {
  const sender = video.sender
  if (!sender) return
  try {
    const { width = 0, height = 0 } = video.mediaStreamTrack.getSettings()
    const params = sender.getParameters()
    const encodings = params.encodings ?? []
    let changed = capEncodings(encodings, videoDownscaleFactor(width, height))
    const top = Math.max(0, ...encodings.map((e) => e.maxBitrate ?? 0))
    if (ceiling && top > 0 && top !== ceiling) {
      const ratio = ceiling / top
      for (const encoding of encodings) {
        if (encoding.maxBitrate) encoding.maxBitrate = Math.round(encoding.maxBitrate * ratio)
      }
      changed = true
    }
    if (changed) await sender.setParameters(params)
  } catch (e) {
    console.warn('[Dissonance:Voice] Could not limit the video being sent:', e)
  }
}

/** Capture size for a new live: LiveKit's own default would ask for 1080p. */
function liveCaptureResolution() {
  return { ...VIDEO_LANDSCAPE, frameRate: Math.min(useLiveStore.getState().fps, VIDEO_LIMITS.frameRate) }
}

/** Applies the menu's frame rate and "optimise for" to the running live. */
export async function applyLiveSettings() {
  const live = liveVideoTrack()
  const track = live?.mediaStreamTrack
  if (!live || !track) return
  const settings = useLiveStore.getState()
  track.contentHint = liveContentHint(settings.hint)
  try {
    await track.applyConstraints(liveVideoConstraints(settings))
  } catch (e) {
    console.warn('[Dissonance:Voice] Could not apply the live settings:', e)
  }
  await limitVideoSender(live as LocalVideoTrack, liveMaxBitrate(settings))
  // "Motion" keeps the frames when the encoder can't keep up; "detail" keeps it sharp.
  if (live.kind === Track.Kind.Video && 'setDegradationPreference' in live) {
    try {
      await (live as LocalVideoTrack).setDegradationPreference(liveDegradationPreference(settings.hint))
    } catch (e) {
      console.warn('[Dissonance:Voice] Could not apply the live degradation preference:', e)
    }
  }
}

/**
 * Screen share audio never carries this app's own output (the call's voices, notification
 * and interface sounds). The capture is asked to exclude it (`SCREEN_AUDIO`); if the
 * browser hands back an audio track that did not, it is stopped here and never published,
 * so the share goes out silent rather than echoing the Voice Chat.
 */
function withoutLeakingAudio<T extends { kind: Track.Kind; mediaStreamTrack: MediaStreamTrack; stop(): void }>(
  tracks: T[]
): T[] {
  return tracks.filter((t) => {
    if (t.kind !== Track.Kind.Audio || !leaksOwnAudio(t.mediaStreamTrack.getSettings())) return true
    console.warn('[Dissonance:Voice] Screen audio dropped: the capture would include the app\'s own sound')
    t.stop()
    return false
  })
}

/** Sends or holds back the screen's sound (only when the browser shared it). */
export async function setLiveAudio(on: boolean) {
  const publication = currentRoom?.localParticipant.getTrackPublication(Track.Source.ScreenShareAudio)
  if (!publication?.track) return
  if (on) await publication.unmute()
  else await publication.mute()
  useLiveStore.getState().setLive({ audioOn: on })
}

/**
 * Tells the room who may draw on my running live and how long pen strokes stay (and keeps it
 * here, for my own view of it).
 */
function announceDrawPolicy() {
  const room = currentRoom
  if (!room || !useVoiceStore.getState().isScreenSharing) return
  const me = room.localParticipant.identity
  const { liveDrawPolicy: policy, liveDrawFade: fade } = useLiveStore.getState()
  useDrawStore.getState().setPolicy(me, policy, fade)
  setOverlayPolicy(policy, fade)
  room.localParticipant
    .publishData(drawPacket(me, { type: 'policy', policy, fade }), { reliable: true })
    .catch((e) => console.warn('[Dissonance:Voice] Could not announce who may draw:', e))
}

/** The person sharing clears every drawing on their own live, for everyone. */
export function clearMyLiveDrawings() {
  const room = currentRoom
  if (!room) return
  const me = room.localParticipant.identity
  useDrawStore.getState().clear(me)
  clearOverlay()
  room.localParticipant
    .publishData(drawPacket(me, { type: 'clear' }), { reliable: true })
    .catch((e) => console.warn('[Dissonance:Voice] Could not clear the drawings:', e))
}

/** A drawing message from `sender`: who may draw on their live, and the overlay over mine. */
function receiveDraw(payload: Uint8Array, sender: string | undefined, me: string) {
  const draw = parseDraw(payload)
  if (draw?.message.type === 'policy' && sender && sender === draw.target) {
    useDrawStore.getState().setPolicy(sender, draw.message.policy, draw.message.fade)
  }
  forwardDrawToOverlay(payload, me, sender)
}

// The live's menu changes who may draw and for how long strokes stay; Settings turns the overlay over my screen on or off.
setOverlayEnabled(useLiveStore.getState().drawOverlay)
useLiveStore.subscribe((now, before) => {
  if (now.liveDrawPolicy !== before.liveDrawPolicy || now.liveDrawFade !== before.liveDrawFade) announceDrawPolicy()
  if (now.drawOverlay !== before.drawOverlay) setOverlayEnabled(now.drawOverlay)
})

/** Opens the browser's picker again and swaps what the live shows, without stopping it. */
export async function switchLiveSource() {
  const room = currentRoom
  const video = liveVideoTrack()
  if (!room || !video) return
  let stream: MediaStream
  try {
    stream = await navigator.mediaDevices.getDisplayMedia({
      video: liveVideoConstraints(useLiveStore.getState()),
      audio: SCREEN_AUDIO,
      ...DISPLAY_MEDIA_EXTRAS,
    } as DisplayMediaStreamOptions)
  } catch (e) {
    // Cancelling the picker keeps the live as it was.
    const failure = classifyScreenShareError(e)
    if (failure.kind !== 'cancelled') toast.error(failure.title, failure.description)
    return
  }

  const [newVideo] = stream.getVideoTracks()
  let [newAudio] = stream.getAudioTracks()
  if (newAudio && leaksOwnAudio(newAudio.getSettings())) {
    console.warn('[Dissonance:Voice] Screen audio dropped: the capture would include the app\'s own sound')
    newAudio.stop()
    // track-processors' ambient types narrow getAudioTracks(); follow them.
    newAudio = undefined as unknown as typeof newAudio
  }
  const local = room.localParticipant
  const before = useLiveStore.getState()
  try {
    const oldVideo = video.mediaStreamTrack
    await video.replaceTrack(newVideo, { userProvidedTrack: false })
    oldVideo.stop()

    const audio = local.getTrackPublication(Track.Source.ScreenShareAudio)?.track
    if (newAudio && audio) {
      const oldAudio = audio.mediaStreamTrack
      await audio.replaceTrack(newAudio, { userProvidedTrack: false })
      oldAudio.stop()
    } else if (newAudio) {
      await local.publishTrack(newAudio, { source: Track.Source.ScreenShareAudio })
    } else if (audio) {
      await local.unpublishTrack(audio)
    }
  } catch (e) {
    console.warn('[Dissonance:Voice] Could not switch the live source:', e)
    stream.getTracks().forEach((t) => t.stop())
    toast.error(i18n.t('voiceToast.switchFailed'), i18n.t('voiceToast.switchFailedHint'))
    return
  }

  useLiveStore.getState().setLive({ surface: newVideo.getSettings().displaySurface, hasAudio: Boolean(newAudio) })
  startAnnotationOverlay(newVideo)
  // Keep the sound as it was (off stays off); a live that had none gets it on.
  if (newAudio) await setLiveAudio(before.hasAudio ? before.audioOn : true)
  else useLiveStore.getState().setLive({ audioOn: false })
  await applyLiveSettings()
}

function unwatchAllSpeaking() {
  speakingMonitors.forEach((m) => m.stop())
  speakingMonitors.clear()
}

// The noise gate gets its own context: one the SDK creates is closed on disconnect.
let gateAudioContext: AudioContext | null = null

/** Sends the microphone through the noise gate ("Sensibilidade de entrada"). */
async function attachNoiseGate(track: LocalAudioTrack) {
  try {
    const Ctor = window.AudioContext ?? window.webkitAudioContext
    if (!Ctor || typeof AudioWorkletNode === 'undefined') return
    // 48 kHz: the AI noise suppression (GTCRN / RNNoise) works at that rate.
    gateAudioContext ??= new Ctor({ sampleRate: 48000 }) as AudioContext
    await track.setAudioContext(gateAudioContext)
    await track.setProcessor(createNoiseGateProcessor())
    // The new processor hands out a fresh outgoing track: a muted mic must stay silent.
    enforceMicSilence()
  } catch (e) {
    // Without the gate the raw microphone is sent, as before.
    console.warn('[Dissonance:Voice] Could not start the noise gate:', e)
  }
}

// Noise suppression mode / echo cancellation / auto gain (and the chosen mic) only apply
// when the mic is captured, so changing them during a call recaptures it. A new speaker
// takes the call's sound over at once.
useAudioSettingsStore.subscribe((now, before) => {
  // The AI mode lives in the processor, which the recapture rebuilds too.
  if (now.outputDeviceId !== before.outputDeviceId) {
    document.querySelectorAll<HTMLAudioElement>('audio[data-participant-id]').forEach(applyOutputDevice)
  }
  const changed =
    now.noiseSuppressionMode !== before.noiseSuppressionMode ||
    now.echoCancellation !== before.echoCancellation ||
    now.autoGainControl !== before.autoGainControl ||
    now.inputDeviceId !== before.inputDeviceId
  const track = currentRoom?.localParticipant.getTrackPublication(Track.Source.Microphone)?.track as
    | LocalAudioTrack
    | undefined
  if (!changed || !track) return
  track
    .restartTrack(micCaptureOptions())
    .then(() => {
      // The recaptured track starts enabled: keep a muted mic silent.
      track.mediaStreamTrack.enabled = !track.isMuted
      enforceMicSilence()
    })
    .catch((e) => console.warn('[Dissonance:Voice] Could not apply the new mic settings:', e))
})

// However the share ends (button, the system's own stop, leaving the call), the overlay goes too.
useVoiceStore.subscribe((now, before) => {
  if (before.isScreenSharing && !now.isScreenSharing) stopAnnotationOverlay()
})

// The camera going on or off (the button, a revoked permission, the device going away) is
// published to presence, so the room's list shows it to everyone, inside the call or not.
useVoiceStore.subscribe((now, before) => {
  if (now.activeChannelId && now.isVideoEnabled !== before.isVideoEnabled) publishVoicePresence()
})

// When video/streaming permission is revoked during an active call, stop screen share and camera immediately.
useVoiceStore.subscribe((now, before) => {
  if (before.canVideo && !now.canVideo) {
    if (now.isScreenSharing || now.isStartingScreenShare) {
      void stopScreenShareInternal(true)
    }
    if (now.isVideoEnabled || now.isStartingVideo) {
      void stopCameraInternal(true)
    }
  }
})

// A sound for each thing that happens to the user's own live and camera, so they know
// what changed without looking. Here (not in the buttons) so it also covers the
// system ending the capture by itself. Leaving the call has its own sound.
useVoiceStore.subscribe((now, before) => {
  if (!now.isConnected) return
  if (!before.isScreenSharing && now.isScreenSharing) playSound('liveStart')
  if (before.isScreenSharing && !now.isScreenSharing) playSound('liveStop')
  if (!before.isVideoEnabled && now.isVideoEnabled) playSound('cameraOn')
  if (before.isVideoEnabled && !now.isVideoEnabled) playSound('cameraOff')
})

// In the Android app, a call keeps running with the screen off or another app in front
// (a foreground service with a notification). Here, on the store, so every way in and out
// of a call is covered: joining, leaving, a dropped connection, moving to another room.
useVoiceStore.subscribe((now, before) => {
  if (now.isConnected && (!before.isConnected || now.activeChannelName !== before.activeChannelName)) {
    startVoiceService(now.activeChannelName ?? '')
  } else if (!now.isConnected && before.isConnected) {
    stopVoiceService()
  }
})

// While in a call the page is often "hidden" (a tab in the background, the window minimized
// while playing, the Android app in the background), and Phoenix does not reconnect a hidden
// page: after a server restart the user would vanish from the room's list for everyone outside
// it although the audio is still running. During a call the socket keeps reconnecting.
useVoiceStore.subscribe((now, before) => {
  if (now.isConnected !== before.isConnected) setSocketBackgroundReconnect(now.isConnected)
})

// A page refresh (Ctrl+R) must put the user back in the call: the call is remembered for this
// tab while it lasts and forgotten when it really ends — the user leaves, is removed, or the
// join failed (all of which empty `activeChannelId`). Hanging up because the page is going
// away is not an ending (see voiceSession). Here, on the store, like the subscriptions above.
useVoiceStore.subscribe((now, before) => {
  // A call with a friend has no server (its room is `dm:<conversation>`).
  if (!now.activeChannelId || (!now.activeServerId && !conversationOfRoom(now.activeChannelId))) {
    if (before.activeChannelId) clearVoiceSession()
    return
  }
  if (
    now.activeChannelId !== before.activeChannelId ||
    now.activeServerId !== before.activeServerId ||
    now.activeChannelName !== before.activeChannelName ||
    now.isMuted !== before.isMuted ||
    now.isDeafened !== before.isDeafened
  ) {
    saveVoiceSession({
      channelId: now.activeChannelId,
      serverId: now.activeServerId ?? '',
      channelName: now.activeChannelName ?? '',
      isMuted: now.isMuted,
      isDeafened: now.isDeafened,
    })
  }
})

// The foreground service holds the call while the page is frozen: LiveKit must not hang up on it.
keepCallOnPageFreeze()

// Back on screen: wake what the system suspended while the app was away (the noise gate's
// audio context and any voice that stopped playing), so the sound does not stay lost.
function wakeAudioAfterBackground() {
  if (document.visibilityState !== 'visible' || !useVoiceStore.getState().isConnected) return
  void gateAudioContext?.resume().catch(() => {})
  document.querySelectorAll<HTMLAudioElement>('audio[data-participant-id]').forEach((el) => {
    if (el.paused) el.play().catch(() => {})
  })
  applyDeafenToAudio()
  enforceMicSilence()
}
if (typeof document !== 'undefined') document.addEventListener('visibilitychange', wakeAudioAfterBackground)

// Re-joins in a row after drops LiveKit could not recover from (see voiceResilience).
const autoRejoin = { count: 0, lastAt: 0 }

/** The number of this automatic re-join, or null when there were too many in a row. */
function claimAutoRejoin(): number | null {
  const now = Date.now()
  if (now - autoRejoin.lastAt > REJOIN_RESET_MS) autoRejoin.count = 0
  if (autoRejoin.count >= MAX_AUTO_REJOINS) {
    autoRejoin.count = 0
    return null
  }
  autoRejoin.lastAt = now
  return ++autoRejoin.count
}

/** Local reading when available, otherwise the server's (slower) flag. */
function isSpeakingNow(p: Participant) {
  return speakingMonitors.get(p.identity)?.isSpeaking() ?? p.isSpeaking
}
let isConnectingLock = false
// Bumped by every join and by leaving. A join (and its room) whose number is no longer the
// current one has been replaced or abandoned: its late events must not touch the store.
let joinGeneration = 0
let cameraToggleInFlight = false
// Which camera a phone is using; flipped by switchCamera. Desktops ignore it.
let cameraFacing: 'user' | 'environment' = 'user'
// A screen share is "starting" while the picker is open and the track is being published.
// A second click in that window would open a second picker and abort the first.
let screenShareStarting = false
// Mute/deafen toggles run one at a time: overlapping calls read a stale `isMuted`
// and could leave the mic open while the UI shows muted.
let micToggleQueue: Promise<unknown> = Promise.resolve()
// The user is opening the mic right now (the store still says muted until it's open): the
// silence check below must not close it again halfway.
let micOpening = false
function runMicToggle<T>(fn: () => Promise<T>): Promise<T> {
  const run = micToggleQueue.then(fn, fn)
  micToggleQueue = run.catch(() => {})
  return run
}

/**
 * Deafened means nothing from the call is heard. LiveKit re-attaches a remote track to its
 * element whenever that person mutes and unmutes, and that resets `element.muted` to false,
 * so the state is applied again at every moment it can be lost, not only when I deafen.
 */
function applyDeafenToAudio() {
  if (typeof document === 'undefined') return
  const deafened = useVoiceStore.getState().isDeafened
  document.querySelectorAll<HTMLAudioElement>('audio[data-participant-id]').forEach((el) => {
    if (el.muted !== deafened) el.muted = deafened
  })
}

/**
 * Muted or deafened means the microphone sends nothing. The track is muted again, and its
 * outgoing MediaStreamTrack disabled, if anything (a republish, a restart, a click that raced
 * the microphone opening) left it live while the UI shows me as muted.
 */
function enforceMicSilence() {
  const room = currentRoom
  if (!room || micOpening) return
  const { isMuted, isDeafened } = useVoiceStore.getState()
  if (!isMuted && !isDeafened) return
  const track = room.localParticipant.getTrackPublication(Track.Source.Microphone)?.track
  if (!track) return
  if (!track.isMuted) track.mute().catch((e) => console.warn('[Dissonance:Voice] Could not re-mute the mic:', e))
  track.mediaStreamTrack.enabled = false
}

// Deafening is applied to what is already playing; muting/deafening re-checks the microphone.
useVoiceStore.subscribe((now, before) => {
  if (now.isDeafened !== before.isDeafened) applyDeafenToAudio()
  if ((now.isMuted && !before.isMuted) || (now.isDeafened && !before.isDeafened)) enforceMicSilence()
})

/**
 * Shares the user's mute/deafen state through LiveKit participant metadata.
 * A rejection (e.g. a token without `canUpdateOwnMetadata`) must never break the
 * toggle itself, so it is only logged; presence still carries the state.
 */
function publishVoiceMetadata(room: Room, isMuted: boolean, isDeafened: boolean) {
  room.localParticipant
    .setMetadata(JSON.stringify({ isMuted, isDeafened }))
    .catch((e) => console.warn('[Dissonance:Voice] Could not publish voice metadata:', e))
}

// LiveKit's TrackSource.MICROPHONE (protocol enum, not exported by livekit-client).
const MICROPHONE_SOURCE = 2

/** Whether LiveKit lets `p` publish a microphone (an empty source list means every source). */
function canPublishMicrophone(p: Participant) {
  const perm = p.permissions
  if (!perm) return true
  const sources = (perm.canPublishSources ?? []) as (number | string)[]
  if (!perm.canPublish) return false
  if (sources.length === 0) return true
  return sources.some(
    (s) => s === 2 || s === MICROPHONE_SOURCE || s === 'MICROPHONE' || s === 'microphone' || s === Track.Source.Microphone
  )
}

/** Whether LiveKit lets `p` publish video/screen share. */
function canPublishVideo(p: Participant) {
  const perm = p.permissions
  if (!perm) return true
  const sources = (perm.canPublishSources ?? []) as (number | string)[]
  if (!perm.canPublish) return false
  if (sources.length === 0) return true
  return sources.some(
    (s) =>
      s === 1 ||
      s === 3 ||
      s === 4 ||
      s === 'CAMERA' ||
      s === 'camera' ||
      s === 'SCREEN_SHARE' ||
      s === 'screen_share' ||
      s === 'SCREEN_SHARE_AUDIO' ||
      s === 'screen_share_audio' ||
      s === Track.Source.Camera ||
      s === Track.Source.ScreenShare
  )
}

async function stopScreenShareInternal(revoked = false) {
  useVoiceStore.getState().setScreenSharing(false)
  useVoiceStore.getState().setStartingScreenShare(false)
  publishVoicePresence(false)

  if (currentRoom) {
    const local = currentRoom.localParticipant
    const tracks = [
      local.getTrackPublication(Track.Source.ScreenShare)?.track,
      local.getTrackPublication(Track.Source.ScreenShareAudio)?.track,
    ].filter((t): t is NonNullable<typeof t> => Boolean(t))
    try {
      for (const track of tracks) {
        await local.unpublishTrack(track)
      }
    } catch (e) {
      console.warn('Failed to unpublish screen share:', e)
      tracks.forEach((t) => t.stop())
    }
  }

  if (currentRoom) syncRoomParticipants(currentRoom)

  if (revoked) {
    toast.error(i18n.t('voiceToast.noVideo'), i18n.t('voiceToast.noShareHint'))
  }
}

async function stopCameraInternal(revoked = false) {
  useVoiceStore.getState().setVideoEnabled(false)
  useVoiceStore.getState().setStartingVideo(false)

  if (currentRoom) {
    try {
      await currentRoom.localParticipant.setCameraEnabled(false)
    } catch (e) {
      console.warn('Failed to disable camera:', e)
    }
  }

  if (currentRoom) syncRoomParticipants(currentRoom)

  if (revoked) {
    toast.error(i18n.t('voiceToast.noVideo'), i18n.t('voiceToast.noCameraHint'))
  }
}

/**
 * A moderator silenced me (LiveKit already took my microphone away) or lifted it. Silenced, I
 * show as muted to everyone; lifted, the microphone stays off until I turn it on.
 */
function applySpeakPermission(room: Room) {
  const allowed = canPublishMicrophone(room.localParticipant)
  const store = useVoiceStore.getState()
  if (allowed === store.canSpeak) return
  store.setCanSpeak(allowed)
  // Changed during the call: only a moderator does that.
  store.setServerMuted(!allowed)
  if (allowed) {
    publishVoicePresence()
    toast.info(i18n.t('voiceToast.unmuted'), i18n.t('voiceToast.unmutedHint'))
    return
  }
  const mic = room.localParticipant.getTrackPublication(Track.Source.Microphone)
  if (mic?.track) mic.track.mediaStreamTrack.enabled = false
  const wasMuted = store.isMuted
  store.setMuted(true)
  publishVoiceMetadata(room, true, store.isDeafened)
  publishVoicePresence()
  syncRoomParticipants(room)
  if (!wasMuted) playSound('mute')
  toast.info(i18n.t('voiceToast.mutedByMod'), i18n.t('voiceToast.mutedByModHint'))
}

function applyVideoPermission(room: Room) {
  const allowed = canPublishVideo(room.localParticipant)
  const store = useVoiceStore.getState()
  if (allowed === store.canVideo) return
  store.setCanVideo(allowed)
  if (!allowed) {
    if (store.isScreenSharing || store.isStartingScreenShare) {
      void stopScreenShareInternal(true)
    }
    if (store.isVideoEnabled || store.isStartingVideo) {
      void stopCameraInternal(true)
    }
  }
}

/** Pushes the current mute/deafen/sharing state to presence (the sidebar's source of truth). */
function publishVoicePresence(isSharing?: boolean) {
  const s = useVoiceStore.getState()
  updateGlobalVoiceChannel(s.activeChannelId, s.isMuted, s.isDeafened, isSharing ?? s.isScreenSharing, s.isVideoEnabled)
}

/**
 * What this client receives from the call. The room is joined with autoSubscribe off and every
 * track is asked for here: microphones and cameras always, a live (its picture and its sound)
 * only while I chose to watch it ("Assistir live") and no TV is playing it for me, so a live
 * nobody here watches costs nothing.
 */
function applySubscriptions(room: Room) {
  const { watchedLives: watched, activeChannelId } = useVoiceStore.getState()
  room.remoteParticipants.forEach((p) => {
    p.trackPublications.forEach((pub) => {
      const isLive = pub.source === Track.Source.ScreenShare || pub.source === Track.Source.ScreenShareAudio
      // A live the TV is playing is not downloaded here too (it would only cost data twice).
      const wanted = isLive ? watched.includes(p.identity) && !isCastingLive(activeChannelId, p.identity) : true
      if (pub.isDesired !== wanted) pub.setSubscribed(wanted)
    })
  })
}

function syncRoomParticipants(room: Room) {
  // Events of a room we already left (or replaced) would bring its people back.
  if (room !== currentRoom) return
  const store = useVoiceStore.getState()
  const list: VoiceParticipant[] = []

  // Local participant
  const local = room.localParticipant
  if (local) {
    const camPub = local.getTrackPublication(Track.Source.Camera)
    const micPub = local.getTrackPublication(Track.Source.Microphone)
    const screenPub = local.getTrackPublication(Track.Source.ScreenShare)
    const screenAudioPub = local.getTrackPublication(Track.Source.ScreenShareAudio)

    const isLocalMuted = micPub ? micPub.isMuted : store.isMuted
    const isLocalDeafened = store.isDeafened

    list.push({
      identity: local.identity,
      name: local.name || i18n.t('voiceToast.you'),
      isLocal: true,
      isSpeaking: isSpeakingNow(local) && !isLocalMuted && !isLocalDeafened,
      isMuted: isLocalMuted || isLocalDeafened,
      isDeafened: isLocalDeafened,
      isVideoEnabled: camPub ? !camPub.isMuted : false,
      isScreenSharing: screenPub ? !screenPub.isMuted : false,
      videoTrack: camPub?.track,
      screenTrack: screenPub?.track,
      screenAudioTrack: screenAudioPub?.track,
    })
  }

  // Remote participants
  room.remoteParticipants.forEach((p: RemoteParticipant) => {
    const camPub = p.getTrackPublication(Track.Source.Camera)
    const micPub = p.getTrackPublication(Track.Source.Microphone)
    const screenPub = p.getTrackPublication(Track.Source.ScreenShare)
    const screenAudioPub = p.getTrackPublication(Track.Source.ScreenShareAudio)

    let remoteDeafened = false
    let remoteMuted = micPub ? micPub.isMuted : true

    try {
      if (p.metadata) {
        const meta = JSON.parse(p.metadata)
        if (typeof meta.isDeafened === 'boolean') remoteDeafened = meta.isDeafened
        if (typeof meta.isMuted === 'boolean') remoteMuted = meta.isMuted || remoteMuted
      }
    } catch {
      // Unreadable metadata: keep the defaults above.
    }

    if (remoteDeafened) {
      remoteMuted = true
    }

    list.push({
      identity: p.identity,
      name: p.name || i18n.t('voiceToast.participant'),
      isLocal: false,
      // Deafened, I hear no one: no talking cue for anyone else either.
      isSpeaking: isSpeakingNow(p) && !remoteMuted && !remoteDeafened && !store.isDeafened,
      isMuted: remoteMuted,
      isDeafened: remoteDeafened,
      isVideoEnabled: camPub ? !camPub.isMuted && camPub.isSubscribed : false,
      isScreenSharing: screenPub ? !screenPub.isMuted : false,
      videoTrack: camPub?.track,
      screenTrack: screenPub?.track,
      screenAudioTrack: screenAudioPub?.track,
    })
  })

  store.setParticipants(list)
}

/**
 * How the room of a call with a friend is entered (`/api/dm/:id/call…`): calling them, answering,
 * or going back into a call already going on (also what a re-join after a drop does).
 */
type DmCallAction = 'start' | 'accept' | 'join'

/** Stops following an encrypted conversation's group for the call's key (see `joinVoiceRoom`). */
let stopFollowingCallKey: (() => void) | null = null

async function requestCallToken(conversationId: string, action: DmCallAction, video: boolean): Promise<Response> {
  const path = action === 'start' ? 'call' : `call/${action}`
  return fetch(`/api/dm/${conversationId}/${path}`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    credentials: 'include',
    // This browser encrypts calls in encrypted conversations (docs/e2ee.md §16) when its
    // encryption runs; without it, the server refuses it a token for such a call.
    body: JSON.stringify(e2ee() ? { video, e2ee: 'mls1' } : { video }),
  })
}

async function joinVoiceRoom(
  channelId: string,
  serverId: string,
  channelName: string,
  options: { rejoin?: boolean; dmAction?: DmCallAction; video?: boolean } = {}
) {
    const currentStore = useVoiceStore.getState()

    if (isConnectingLock) return

    // If already connected to this channel, no-op
    if (currentRoom && currentStore.activeChannelId === channelId && (currentStore.isConnected || currentStore.isConnecting)) {
      return
    }

    isConnectingLock = true
    const gen = ++joinGeneration
    const stale = () => gen !== joinGeneration

    // If connected to another channel, disconnect first. Its events are ignored from here on
    // (the generation changed), so they cannot reset the store while we join the new room.
    if (currentRoom) {
      const previous = currentRoom
      currentRoom = null
      previous.disconnect()
      stopCasting()
    }
    unwatchAllSpeaking()

    // The call dropped and LiveKit could not bring it back: try again, with a new session,
    // a few times. Bumping the generation silences the old room's late events, and leaving the
    // call (which bumps it again) cancels the wait. Offline, it just waits for the network
    // without using up the attempts.
    const retryLater = (): boolean => {
      const offline = navigator.onLine === false
      const attempt = offline ? 0 : claimAutoRejoin()
      if (attempt === null) return false
      const waiting = ++joinGeneration
      setTimeout(() => {
        if (waiting === joinGeneration) void joinVoiceRoom(channelId, serverId, channelName, { rejoin: true })
      }, offline ? 3000 : rejoinDelayMs(attempt))
      return true
    }

    // Re-joining after a drop keeps "connected" as it is: the background service must not
    // be stopped and started again (Android refuses to start one from the background).
    if (options.rejoin) useVoiceStore.setState({ isConnecting: true, error: null })
    else currentStore.setConnecting(channelId, serverId, channelName)
    updateGlobalVoiceChannel(channelId, currentStore.isMuted, currentStore.isDeafened, false)
    console.info(`[Dissonance:Voice] Connecting to voice channel ${channelId} (${channelName})`)

    // A call with a friend: its own room, entered through the call's routes.
    const dmConversation = conversationOfRoom(channelId)
    stopFollowingCallKey?.()
    stopFollowingCallKey = null
    useCallKeys.setState({ inCall: null })
    try {
      // In an encrypted conversation the call is encrypted with a key from its group
      // (docs/e2ee.md §16), taken before anything rings: without one, no joining.
      const client = dmConversation ? e2ee() : null
      let conversationKey: CallKey | null = null
      if (client && dmConversation) {
        try {
          conversationKey = await client.callKey(dmConversation)
        } catch (error) {
          const code = (error as { code?: string }).code
          throw new Error(code === 'NotSigned' ? explain(i18n.t, { code }, []) : i18n.t('e2ee.call.noKey'))
        }
      }
      const res = dmConversation
        ? await requestCallToken(dmConversation, options.rejoin ? 'join' : (options.dmAction ?? 'join'), options.video === true)
        : await fetch(`/api/channels/${channelId}/voice/token`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            credentials: 'include',
          })

      if (!res.ok) {
        const err = await res.json().catch(() => ({}))
        console.error(`[Dissonance:Voice] Failed to get voice token status=${res.status}:`, err)
        updateGlobalVoiceChannel(null)
        throw new Error(translateApiError(err.error, i18n.t('apiError.voiceAccess')))
      }

      const body = await res.json()
      // A call's answer is the call and, like a voice channel's, the token (`voice`).
      if (dmConversation && body.data?.call) useDmCallStore.getState().put(body.data.call as DmCall)
      const data = dmConversation ? body.data.voice : body.data
      // Left (or went to another room) while the token was on its way.
      if (stale()) return
      const token = data.token
      // Camera and screen sharing need the "Vídeo" permission; LiveKit enforces it too.
      useVoiceStore.getState().setCanVideo(data.canVideo !== false)
      // Silenced by a moderator (or no "Falar"): joins muted and never opens the microphone.
      const canSpeak = data.canSpeak !== false
      useVoiceStore.getState().setCanSpeak(canSpeak)
      useVoiceStore.getState().setServerMuted(data.serverMuted === true)
      if (!canSpeak) useVoiceStore.getState().setMuted(true)

      // If backend returns a remote LiveKit Cloud URL (wss://...), use it directly;
      // otherwise use the current origin through the Vite / Cloudflare proxy.
      let wsUrl = data.url
      if (!wsUrl || wsUrl.includes('localhost') || wsUrl.includes('127.0.0.1') || wsUrl.includes('livekit:7880')) {
        const protocol = window.location.protocol === 'https:' ? 'wss:' : 'ws:'
        wsUrl = `${protocol}//${window.location.host}`
      }
      console.info(`[Dissonance:Voice] Connecting LiveKit wsUrl=${wsUrl} room=${data.room}`)

      // In the Android app a call outlives the page: LiveKit must not hang up when the page
      // goes away, and it keeps trying to resume the same session for longer.
      const inApp = isAndroidApp()
      // An encrypted voice channel (docs/e2ee.md §2, "Calls"): the passphrase typed in this
      // browser. LiveKit stretches it with PBKDF2, as the native app does, so both join the
      // same encrypted call; audio, video, screen shares and call chat are encrypted here.
      const passphrase = dmConversation ? undefined : await callKey(channelId)
      let encryption: { keyProvider: ExternalE2EEKeyProvider | CallKeyProvider; worker: Worker } | undefined
      if (passphrase) {
        const keyProvider = new ExternalE2EEKeyProvider()
        await keyProvider.setKey(passphrase)
        encryption = { keyProvider, worker: new E2EEWorker() }
      } else if (conversationKey && client && dmConversation) {
        const keyProvider = new CallKeyProvider()
        await keyProvider.use(conversationKey.key, conversationKey.index)
        encryption = { keyProvider, worker: new E2EEWorker() }
        // The group moved to another epoch (a device joined or left): the call takes that
        // epoch's key, at its own slot.
        let current = conversationKey.key
        const stop = onE2eeUpdates((changed) => {
          if (changed !== dmConversation || stale()) return
          void client.callKey(dmConversation).then(
            (next) => {
              if (!next || next.key === current || stale()) return
              current = next.key
              void keyProvider.use(next.key, next.index)
            },
            () => undefined,
          )
        })
        stopFollowingCallKey = () => stop()
      }
      if (encryption) useCallKeys.setState({ inCall: channelId })
      const room = new Room({
        ...(encryption ? { encryption } : {}),
        adaptiveStream: true,
        dynacast: true,
        audioCaptureDefaults: micCaptureOptions(),
        // The camera never opens above 720p/30 fps, even on a path that passes no options.
        videoCaptureDefaults: cameraCaptureOptions('computer'),
        disconnectOnPageLeave: !inApp,
        reconnectPolicy: createReconnectPolicy(inApp ? APP_RECONNECT_WINDOW_MS : WEB_RECONNECT_WINDOW_MS),
      })

      currentRoom = room

      // Set up event listeners
      room.on(RoomEvent.Connected, () => {
        if (stale()) return
        console.info(`[Dissonance:Voice] Connected to room ${data.room} successfully`)
        useVoiceStore.getState().setConnected()
        presenceQuietUntil = Date.now() + ARRIVAL_QUIET_MS
        watchSpeaking(room, room.localParticipant)
        room.remoteParticipants.forEach((p) => watchSpeaking(room, p))
        applySubscriptions(room)
        syncRoomParticipants(room)
        // With the mute/deafen state the user already had (e.g. muted before joining).
        publishVoicePresence()
        if (!options.rejoin) playSound('voiceJoin')
        else callBack()
      })

      // Lost the connection and LiveKit is trying again: shown as "connecting" until it is back.
      room.on(RoomEvent.Reconnecting, () => {
        if (stale()) return
        console.info(`[Dissonance:Voice] Reconnecting to room ${data.room}`)
        useVoiceStore.setState({ isConnecting: true })
        callDropped()
      })
      room.on(RoomEvent.Reconnected, () => {
        if (stale()) return
        console.info(`[Dissonance:Voice] Reconnected to room ${data.room}`)
        presenceQuietUntil = Date.now() + ARRIVAL_QUIET_MS
        useVoiceStore.setState({ isConnecting: false })
        callBack()
        // A reconnect can republish the microphone and re-attach the voices.
        applyDeafenToAudio()
        enforceMicSilence()
      })

      room.on(RoomEvent.ParticipantPermissionsChanged, (_previous, participant) => {
        if (stale() || participant !== room.localParticipant) return
        applySpeakPermission(room)
        applyVideoPermission(room)
      })

      room.on(RoomEvent.Disconnected, (reason?: DisconnectReason) => {
        console.info(`[Dissonance:Voice] Disconnected from room ${data.room} (reason ${reason ?? 'unknown'})`)
        // Replaced by another room, or left on purpose (leaveVoice already cleaned up).
        if (stale()) return
        // Taken out by a moderator: a final reason, so it never rejoins on its own.
        if (reason === DisconnectReason.PARTICIPANT_REMOVED) {
          toast.info(i18n.t('voiceToast.kicked'), i18n.t('voiceToast.kickedHint'))
        }
        // Not the user's doing and not the server's decision: come back instead of ending the call.
        if (shouldAutoRejoin(reason) && retryLater()) {
          console.warn('[Dissonance:Voice] Call dropped, rejoining')
          callDropped()
          currentRoom = null
          isConnectingLock = false
          unwatchAllSpeaking()
          document.querySelectorAll('audio[data-participant-id]').forEach((el) => el.remove())
          // The camera and the live do not survive the new session; the call and its service do.
          useVoiceStore.setState({
            isConnecting: true,
            isVideoEnabled: false,
            isScreenSharing: false,
            isStartingVideo: false,
            isStartingScreenShare: false,
            participants: [],
          })
          return
        }
        // Dropped by the server or the network: back to "not in a call".
        joinGeneration++
        useVoiceStore.getState().setDisconnected()
        updateGlobalVoiceChannel(null)
        unwatchAllSpeaking()
        currentRoom = null
        isConnectingLock = false
        dropped = false
        playSound('voiceLeave')
      })

      const attachParticipantEvents = (p: Participant) => {
        p.off(ParticipantEvent.IsSpeakingChanged, handleSpeakingChanged)
        p.on(ParticipantEvent.IsSpeakingChanged, handleSpeakingChanged)
      }

      const handleSpeakingChanged = () => {
        syncRoomParticipants(room)
      }

      room.on(RoomEvent.ParticipantConnected, (p: RemoteParticipant) => {
        applySubscriptions(room)
        attachParticipantEvents(p)
        watchSpeaking(room, p)
        syncRoomParticipants(room)
        playPresenceSound(room, 'join')
      })
      // Someone else's live or camera starting or stopping: the same sounds
      // as my own (not while deafened — nothing from the call is heard).
      room.on(RoomEvent.TrackPublished, (pub: RemoteTrackPublication) => {
        if (room !== currentRoom) return
        applySubscriptions(room)
        syncRoomParticipants(room)
        if (useVoiceStore.getState().isDeafened) return
        if (pub.source === Track.Source.ScreenShare) playSound('liveStart')
        else if (pub.source === Track.Source.Camera) playSound('cameraOn')
      })
      room.on(RoomEvent.TrackUnpublished, (pub: RemoteTrackPublication, participant: RemoteParticipant) => {
        if (room !== currentRoom) return
        // Their live ended: watching it ends too (a new live starts unwatched).
        if (pub.source === Track.Source.ScreenShare) {
          useVoiceStore.getState().stopWatchingLive(participant.identity)
          // Nothing left for the TV to play: it goes back to its home screen.
          if (isCastingLive(useVoiceStore.getState().activeChannelId, participant.identity)) stopCasting()
        }
        syncRoomParticipants(room)
        if (useVoiceStore.getState().isDeafened) return
        if (pub.source === Track.Source.ScreenShare) playSound('liveStop')
        else if (pub.source === Track.Source.Camera) playSound('cameraOff')
      })
      room.on(RoomEvent.ParticipantDisconnected, (p: RemoteParticipant) => {
        unwatchSpeaking(p.identity)
        useVoiceStore.getState().stopWatchingLive(p.identity)
        if (isCastingLive(useVoiceStore.getState().activeChannelId, p.identity)) stopCasting()
        syncRoomParticipants(room)
        window.setTimeout(() => {
          if (!room.remoteParticipants.has(p.identity)) playPresenceSound(room, 'leave')
        }, LEAVE_CONFIRM_MS)
      })

      room.on(
        RoomEvent.TrackSubscribed,
        (track: RemoteTrack, publication: RemoteTrackPublication, participant: RemoteParticipant) => {
          if (track.kind === Track.Kind.Audio) {
            const el = track.attach() as HTMLAudioElement
            el.id = `audio-${participant.identity}-${publication.source}`
            el.dataset.participantId = participant.identity
            el.dataset.trackSource = publication.source
            el.autoplay = true
            applyOutputDevice(el)
            // The microphone plays at the volume I chose for this person; a live's sound at the one
            // I chose for their live ("Som da transmissão"), also when I come back to watch it.
            el.volume =
              publication.source === Track.Source.Microphone
                ? playbackVolume(participant.identity)
                : publication.source === Track.Source.ScreenShareAudio
                  ? livePlaybackVolume(participant.identity)
                  : 1.0

            // Deafened: new incoming audio starts muted, and stays muted if LiveKit re-attaches
            // the track (which resets `muted`) when that person mutes and unmutes.
            if (useVoiceStore.getState().isDeafened) el.muted = true
            el.addEventListener('volumechange', () => {
              if (useVoiceStore.getState().isDeafened && !el.muted) el.muted = true
            })

            document.body.appendChild(el)
            // A second live's sound: only the one in focus plays (voiceVolumeStore).
            if (publication.source === Track.Source.ScreenShareAudio) applyVoiceVolumes()

            // Ensure playback starts immediately or on first user click if browser policy blocks autoplay
            el.play().catch((err) => {
              console.warn('[Dissonance:Voice] Audio playback blocked, waiting for user click:', err)
              const unlock = () => {
                el.play()
                window.removeEventListener('click', unlock)
              }
              window.addEventListener('click', unlock)
            })
          }
          attachParticipantEvents(participant)
          syncRoomParticipants(room)
        }
      )

      room.on(RoomEvent.TrackUnsubscribed, (track: RemoteTrack, publication: RemoteTrackPublication) => {
        track.detach().forEach((el: HTMLElement) => el.remove())
        // The live in focus ended: the ones left are heard again.
        if (publication.source === Track.Source.ScreenShareAudio) applyVoiceVolumes()
        syncRoomParticipants(room)
      })

      room.on(RoomEvent.TrackMuted, () => {
        applyDeafenToAudio()
        syncRoomParticipants(room)
      })
      room.on(RoomEvent.TrackUnmuted, () => {
        applyDeafenToAudio()
        syncRoomParticipants(room)
      })
      room.on(RoomEvent.ParticipantMetadataChanged, () => syncRoomParticipants(room))
      // A device came or went, or the connection came back: check the mic is still silent.
      room.on(RoomEvent.MediaDevicesChanged, enforceMicSilence)
      room.on(RoomEvent.ActiveDeviceChanged, enforceMicSilence)
      room.on(RoomEvent.Reconnected, enforceMicSilence)
      room.on(RoomEvent.LocalTrackPublished, (pub: LocalTrackPublication) => {
        if (pub.source === Track.Source.Microphone && pub.track) {
          // LiveKit captures the mic again by itself (a headset plugged in or out, the system's
          // default device changing): the new capture must stay silent while I'm muted.
          pub.track.on(TrackEvent.Restarted, enforceMicSilence)
          enforceMicSilence()
          attachNoiseGate(pub.track as LocalAudioTrack)
        }
        if (pub.source === Track.Source.Camera && pub.track) void limitVideoSender(pub.track as LocalVideoTrack)
        syncRoomParticipants(room)
      })
      room.on(RoomEvent.LocalTrackUnpublished, (pub: LocalTrackPublication) => {
        if (pub.source === Track.Source.ScreenShare) {
          if (useVoiceStore.getState().isScreenSharing) {
            useVoiceStore.getState().setScreenSharing(false)
            publishVoicePresence(false)
          }
        } else if (pub.source === Track.Source.Camera) {
          if (useVoiceStore.getState().isVideoEnabled) {
            useVoiceStore.getState().setVideoEnabled(false)
          }
        }
        syncRoomParticipants(room)
      })

      room.on(RoomEvent.DataReceived, (payload, participant, _kind, topic) => {
        if (topic === SOUNDBOARD_TOPIC) receiveSound(payload, participant?.identity, participant?.permissions)
        else if (topic === LIVE_WATCH_TOPIC) receiveLiveWatch(payload)
        else receiveDraw(payload, participant?.identity, room.localParticipant.identity)
      })
      // Whoever leaves takes their drawings off my screen; whoever arrives learns who may draw
      // on my live.
      room.on(RoomEvent.ParticipantDisconnected, (p) => {
        dropOverlayAuthor(p.identity)
        useDrawStore.getState().forget(p.identity)
      })
      room.on(RoomEvent.ParticipantConnected, () => announceDrawPolicy())

      room.on(RoomEvent.ActiveSpeakersChanged, () => {
        syncRoomParticipants(room)
      })

      // "Assistir" / "Parar de assistir" change what this room sends me; a room that is no longer
      // the current one stops listening.
      const stopFollowingWatched = useVoiceStore.subscribe((now, before) => {
        if (room !== currentRoom) {
          stopFollowingWatched()
          return
        }
        if (now.watchedLives !== before.watchedLives) {
          applySubscriptions(room)
          // The streamer hears that someone came in to watch (or left).
          announceWatchChanges(room, before.watchedLives, now.watchedLives)
        }
      })

      // The TV starting or stopping a cast changes what this room sends me, just like "Assistir".
      const stopFollowingCast = useScreenCastStore.subscribe((now, before) => {
        if (room !== currentRoom) {
          stopFollowingCast()
          return
        }
        if (now.casting !== before.casting) applySubscriptions(room)
      })

      if (encryption) {
        await room.setE2EEEnabled(true)
        // Someone's media does not decrypt: most likely another passphrase. Said once per call.
        let told = false
        room.on(RoomEvent.EncryptionError, () => {
          if (told || stale()) return
          told = true
          toast.error(i18n.t('call.encryptionError'))
        })
      }
      await room.connect(wsUrl, token, { autoSubscribe: false })
      if (stale()) {
        room.disconnect()
        return
      }

      // Publish local mic audio track by default, muted if the user already was
      // (muted before joining, or coming from another room muted).
      try {
        // Not allowed to speak: the microphone is not even opened (LiveKit would refuse it).
        const tracks = canSpeak ? await createLocalTracks({ audio: micCaptureOptions(), video: false }) : []
        const { isMuted, isDeafened } = useVoiceStore.getState()
        for (const track of tracks) {
          // A click on the mic button while it was still opening already published one.
          if (stale() || room.localParticipant.getTrackPublication(Track.Source.Microphone)) {
            track.stop()
            continue
          }
          if (isMuted || isDeafened) await track.mute()
          await room.localParticipant.publishTrack(track)
          // Muted/deafened while it was being published: the state read above is old.
          const latest = useVoiceStore.getState()
          if (!stale() && (latest.isMuted || latest.isDeafened) && !track.isMuted) await track.mute()
        }
        const finalState = useVoiceStore.getState()
        if (!stale() && (finalState.isMuted || finalState.isDeafened)) {
          publishVoiceMetadata(room, finalState.isMuted, finalState.isDeafened)
        }
        // The service needs the microphone permission, which a first-time user grants only
        // now (the store started it at "connected", before the prompt). Safe to call twice.
        if (!stale() && tracks.length > 0) startVoiceService(useVoiceStore.getState().activeChannelName ?? '')
      } catch (micErr) {
        console.warn('Microphone permission not granted or device unavailable:', micErr)
      }

      syncRoomParticipants(room)
    } catch (err) {
      if (stale()) return
      console.error('[Dissonance:Voice] Failed to connect to voice room:', err)
      // An automatic re-join that failed (e.g. still no network) tries again.
      if (options.rejoin && retryLater()) {
        const failedRejoin = currentRoom
        currentRoom = null
        failedRejoin?.disconnect()
        unwatchAllSpeaking()
        return
      }
      // Undo the half-made join: otherwise the app stays on "Conectando…" forever, others keep
      // seeing us in the room, and clicking the same room again does nothing.
      joinGeneration++
      const failed = currentRoom
      currentRoom = null
      failed?.disconnect()
      unwatchAllSpeaking()
      updateGlobalVoiceChannel(null)
      // A call with a friend I could not get into: the server must not keep me in it.
      if (dmConversation) {
        fetch(`/api/dm/${dmConversation}/call/leave`, { method: 'POST', credentials: 'include' }).catch(() => {})
      }
      // Not setDisconnected(): it would also forget that the user muted before joining.
      useVoiceStore.setState({
        activeChannelId: null,
        activeServerId: null,
        activeChannelName: null,
        isConnecting: false,
        isConnected: false,
        participants: [],
      })
      useVoiceStore.getState().setError(translateApiError(errorMessage(err), i18n.t('apiError.voiceConnect')))
    } finally {
      isConnectingLock = false
    }
}

let resumeTried = false

/** Test helper: a freshly loaded page, which may resume a call once. */
export function resetVoiceResumeForTests() {
  resumeTried = false
}

/**
 * After a page refresh: goes back into the call the user was in. Meant to be called once the
 * user is signed in; it tries only once per page load and does nothing if there is no recent
 * call to resume or the user is already in one. It is a re-join (no join sound, and a flaky
 * network is retried), keeping the mute/deafen the user had.
 */
export function resumeVoiceSession() {
  if (resumeTried) return
  resumeTried = true
  const session = loadVoiceSession()
  if (!session) return
  const store = useVoiceStore.getState()
  if (store.activeChannelId || store.isConnecting || store.isConnected) return
  console.info(`[Dissonance:Voice] Resuming voice channel ${session.channelId} after reload`)
  store.setConnecting(session.channelId, session.serverId, session.channelName)
  if (session.isDeafened) store.setDeafened(true)
  else if (session.isMuted) store.setMuted(true)
  void joinVoiceRoom(session.channelId, session.serverId, session.channelName, { rejoin: true })
}

/** Leaves the call (a voice channel's or a friend's): what the hang-up keys do. */
/**
 * The passphrase of a voice channel changed in this browser: if that call is on here, it is
 * joined again so the new passphrase takes effect (the native app does the same).
 */
export function rejoinWithNewKey(channelId: string) {
  const { activeChannelId, activeServerId, activeChannelName, isConnected, isConnecting } = useVoiceStore.getState()
  if (activeChannelId !== channelId || !(isConnected || isConnecting)) return
  leaveVoiceRoom()
  void joinVoiceRoom(channelId, activeServerId ?? '', activeChannelName ?? '')
}

export function leaveVoiceRoom() {
  const currentStore = useVoiceStore.getState()
  stopFollowingCallKey?.()
  stopFollowingCallKey = null
  useCallKeys.setState({ inCall: null })
  console.info(`[Dissonance:Voice] Leaving voice channel ${currentStore.activeChannelId}`)
  stopAllSounds()
  // Abandons a join still on its way and makes this room's late events harmless.
  joinGeneration++
  dropped = false
  if (currentRoom) {
    playSound('voiceLeave')
    if (currentStore.activeChannelId) {
      // A call with a friend ends (or goes on without me) on the server too.
      const conversation = conversationOfRoom(currentStore.activeChannelId)
      fetch(conversation ? `/api/dm/${conversation}/call/leave` : `/api/channels/${currentStore.activeChannelId}/voice/leave`, {
        method: 'POST',
        credentials: 'include',
      }).catch(() => {})
    }
    currentRoom.disconnect()
    currentRoom = null
  }
  stopCasting()
  unwatchAllSpeaking()
  updateGlobalVoiceChannel(null)
  currentStore.setFocusSharer(null)
  useVoiceStore.setState({ watchedLives: [] })
  currentStore.setDisconnected()
}

/**
 * Calls a friend from our conversation (`name` is theirs, shown where the room's name goes),
 * or answers their call. With `video`, the camera turns on once the call is up.
 */
export function callFriend(conversationId: string, name: string, video: boolean, answer = false) {
  useDmCallStore.getState().setCameraOnJoin(video ? conversationId : null)
  return joinVoiceRoom(dmRoom(conversationId), '', name, { dmAction: answer ? 'accept' : 'start', video })
}

/** Says no to a call ringing for me. */
export function declineCall(conversationId: string) {
  return fetch(`/api/dm/${conversationId}/call/decline`, { method: 'POST', credentials: 'include' }).catch(() => {})
}

/** `voice_move` on `user:<id>`: a moderator moved me to another room of the same server. */
export interface VoiceMove {
  serverId: string
  channelId: string
  channelName: string
  fromChannelId: string
  /** Who moved me (their display name). */
  by?: string | null
  /** The Dissonance team moved me: shown as "Equipe Dissonance", never by name. */
  byTeam?: boolean
}

/**
 * Follows a `voice_move`: only the tab (or app) that is in that call goes, and it joins the new
 * room as a click on it would. Returns whether this tab moved.
 */
export function followVoiceMove(move: VoiceMove): boolean {
  const state = useVoiceStore.getState()
  const here = state.activeChannelId?.toLowerCase()
  if (!here || here !== move.fromChannelId.toLowerCase() || !(state.isConnected || state.isConnecting)) return false
  void joinVoiceRoom(move.channelId, move.serverId, move.channelName)
  return true
}

export function useVoice() {
  const store = useVoiceStore()

  const joinVoice = useCallback(
    (channelId: string, serverId: string, channelName: string) => joinVoiceRoom(channelId, serverId, channelName),
    []
  )

  const leaveVoice = useCallback(() => leaveVoiceRoom(), [])

  const toggleMute = useCallback(() => runMicToggle(async () => {
    if (!currentRoom) {
      const current = useVoiceStore.getState().isMuted
      const next = !current
      console.info(`[Dissonance:Voice] Toggling local mute without room: ${next}`)
      useVoiceStore.getState().setMuted(next)
      playSound(next ? 'mute' : 'unmute')
      return
    }

    const room = currentRoom
    const local = room.localParticipant
    const mic = local.getTrackPublication(Track.Source.Microphone)
    const wasMuted = useVoiceStore.getState().isMuted

    if (wasMuted && !useVoiceStore.getState().canSpeak) {
      toast.error(i18n.t('voiceToast.youAreMuted'), i18n.t('voiceToast.youAreMutedHint'))
      return
    }

    // Unmuting the mic while deafened would transmit audio while the UI still shows the
    // user as muted/deafened. Like Discord, unmuting implies undeafening.
    if (useVoiceStore.getState().isDeafened && (mic?.isMuted ?? true)) {
      useVoiceStore.getState().setDeafened(false)
      document.querySelectorAll('audio').forEach((el) => {
        el.muted = false
      })
    }

    try {
      if (mic && mic.track) {
        console.info(`[Dissonance:Voice] Toggling mic mute -> ${!mic.isMuted}`)
        if (mic.isMuted) {
          micOpening = true
          await mic.track.unmute()
        } else await mic.track.mute()
        // Make sure the underlying MediaStreamTrack really stopped sending audio.
        mic.track.mediaStreamTrack.enabled = !mic.track.isMuted
      } else if (wasMuted) {
        console.info('[Dissonance:Voice] Enabling microphone track on localParticipant')
        micOpening = true
        await local.setMicrophoneEnabled(true)
      }
      // Else: muting before the microphone exists. Nothing to close; opening it here would
      // transmit while the UI shows muted, and the join would publish a second one.
    } catch (e) {
      // Fall through: we still publish what actually happened, so lists never drift.
      console.warn('[Dissonance:Voice] Could not toggle microphone:', e)
    } finally {
      micOpening = false
    }

    const after = local.getTrackPublication(Track.Source.Microphone)
    const nowMuted = after ? after.isMuted : true
    useVoiceStore.getState().setMuted(nowMuted)
    publishVoiceMetadata(room, nowMuted, useVoiceStore.getState().isDeafened)
    publishVoicePresence()
    if (nowMuted !== wasMuted) playSound(nowMuted ? 'mute' : 'unmute')
    syncRoomParticipants(room)
  }), [])

  const toggleDeafen = useCallback(() => runMicToggle(async () => {
    const currentStore = useVoiceStore.getState()
    const willDeafen = !currentStore.isDeafened
    currentStore.setDeafened(willDeafen)
    playSound(willDeafen ? 'deafen' : 'undeafen')

    const willMute = willDeafen ? true : currentStore.isMuted
    if (willDeafen) {
      currentStore.setMuted(true)
      if (currentRoom) {
        const local = currentRoom.localParticipant
        const mic = local.getTrackPublication(Track.Source.Microphone)
        if (mic && mic.track) {
          try {
            await mic.track.mute()
            mic.track.mediaStreamTrack.enabled = false
          } catch (e) {
            console.warn('[Dissonance:Voice] Could not mute mic on deafen:', e)
          }
        }
      }
    }

    // Mute or unmute all currently attached remote audio elements
    document.querySelectorAll('audio').forEach((el) => {
      el.muted = willDeafen
    })

    if (currentRoom) {
      publishVoiceMetadata(currentRoom, willMute, willDeafen)
      syncRoomParticipants(currentRoom)
    }

    updateGlobalVoiceChannel(currentStore.activeChannelId, willMute, willDeafen)
  }), [])

  const toggleVideo = useCallback(async () => {
    // Rapid clicks used to start overlapping enable/disable cycles that left the
    // camera track and the UI state out of step. One toggle at a time.
    if (!currentRoom || cameraToggleInFlight) return
    cameraToggleInFlight = true
    const room = currentRoom
    const local = room.localParticipant
    const camPub = local.getTrackPublication(Track.Source.Camera)
    const isVideo = Boolean(camPub?.track) && !camPub?.isMuted

    if (!isVideo && !useVoiceStore.getState().canVideo) {
      cameraToggleInFlight = false
      toast.error(i18n.t('voiceToast.noVideo'), i18n.t('voiceToast.noCameraHint'))
      return
    }

    // Turning the camera on takes a moment (permission, device, publishing): show it.
    if (!isVideo) useVoiceStore.getState().setStartingVideo(true)
    try {
      // A new capture starts on the default (front) camera, upright on a phone.
      cameraFacing = 'user'
      await local.setCameraEnabled(!isVideo, isVideo ? undefined : cameraCaptureOptions(cameraDevice()))
    } catch (e) {
      console.warn('Could not toggle camera:', e)
    } finally {
      cameraToggleInFlight = false
      useVoiceStore.getState().setStartingVideo(false)
      // Reflect what actually happened, not what was requested.
      const after = local.getTrackPublication(Track.Source.Camera)
      useVoiceStore.getState().setVideoEnabled(Boolean(after?.track) && !after?.isMuted)
      if (after?.track && useAudioSettingsStore.getState().cameraBlur) {
        // The blur attaches after publishing; a failure keeps the plain camera.
        syncCameraBlur(after.track as LocalVideoTrack, true).catch((e) =>
          console.warn('[Dissonance:Voice] Could not blur the camera:', e)
        )
      }
      syncRoomParticipants(room)
    }
  }, [])

  /** Flips a phone between its front and back camera while the camera is on. */
  const switchCamera = useCallback(async () => {
    if (!currentRoom || cameraToggleInFlight) return
    const room = currentRoom
    const track = room.localParticipant.getTrackPublication(Track.Source.Camera)?.track as
      | LocalVideoTrack
      | undefined
    if (!track) return
    cameraToggleInFlight = true
    const next = cameraFacing === 'user' ? 'environment' : 'user'
    try {
      await track.restartTrack(cameraCaptureOptions(cameraDevice(), next))
      await limitVideoSender(track)
      cameraFacing = next
    } catch (e) {
      console.warn('Could not switch camera:', e)
      toast.error(i18n.t('voiceToast.flipFailed'), i18n.t('voiceToast.flipFailedHint'))
    } finally {
      cameraToggleInFlight = false
      syncRoomParticipants(room)
    }
  }, [])

  const toggleScreenShare = useCallback(async () => {
    if (!currentRoom) return
    const local = currentRoom.localParticipant
    const isSharing = useVoiceStore.getState().isScreenSharing

    if (isSharing) {
      await stopScreenShareInternal(false)
    } else if (!useVoiceStore.getState().canVideo) {
      toast.error(i18n.t('voiceToast.noVideo'), i18n.t('voiceToast.noShareHint'))
    } else if (screenShareStarting) {
      return
    } else {
      let tracks: Awaited<ReturnType<typeof createLocalScreenTracks>> = []
      screenShareStarting = true
      useVoiceStore.getState().setStartingScreenShare(true)
      try {
        try {
          tracks = await createLocalScreenTracks({
            audio: { ...SCREEN_AUDIO, channelCount: 2 },
            ...DISPLAY_MEDIA_EXTRAS,
            suppressLocalAudioPlayback: false,
            resolution: liveCaptureResolution(),
          })
        } catch (e) {
          // Some browsers reject the advanced options before showing the picker.
          // Retry with the plain request (screen/window/tab picker, no audio).
          if (!isConstraintError(e)) throw e
          console.warn('Screen share rejected advanced options, retrying with defaults:', e)
          tracks = await createLocalScreenTracks({
            audio: false,
            selfBrowserSurface: 'exclude',
            resolution: liveCaptureResolution(),
          })
        }
        tracks = withoutLeakingAudio(tracks)

        for (const track of tracks) {
          // Listen before publishing: the capture can end while publishTrack is awaited,
          // and a late listener would miss it and leave the UI showing "sharing".
          track.on('ended', () => {
            useVoiceStore.getState().setScreenSharing(false)
            publishVoicePresence(false)
            if (currentRoom) syncRoomParticipants(currentRoom)
          })
          // The default screen preset caps the encoder at 15 fps: open it up so the
          // live menu's frame rate and quality (applied to the capture) get through.
          // "Optimise for" is set before the first frame: LiveKit's default for a screen
          // share keeps the resolution and drops frames, which made game lives choppy.
          const hint = useLiveStore.getState().hint
          if (track.kind === Track.Kind.Video) track.mediaStreamTrack.contentHint = liveContentHint(hint)
          await local.publishTrack(
            track,
            track.kind === Track.Kind.Video
              ? {
                  screenShareEncoding: liveEncoding(useLiveStore.getState()),
                  degradationPreference: liveDegradationPreference(hint),
                }
              : undefined
          )
        }

        // Trust the actual publication, not the click: if the SDK already dropped
        // the screen track (capture ended during publish) there is nothing to show.
        const published = local.getTrackPublication(Track.Source.ScreenShare)

        if (published?.track) {
          useVoiceStore.getState().setScreenSharing(true)
          publishVoicePresence(true)
          const audio = local.getTrackPublication(Track.Source.ScreenShareAudio)?.track
          useLiveStore.getState().setLive({
            startedAt: Date.now(),
            surface: published.track.mediaStreamTrack.getSettings().displaySurface,
            hasAudio: Boolean(audio),
            audioOn: Boolean(audio),
          })
          await applyLiveSettings()
          startAnnotationOverlay(published.track.mediaStreamTrack)
          announceDrawPolicy()
          const liveChannel = useVoiceStore.getState().activeChannelId
          if (liveChannel) startLiveThumbnails(liveChannel, () => liveVideoTrack()?.mediaStreamTrack)
        } else {
          tracks.forEach((t) => t.stop())
          useVoiceStore.getState().setScreenSharing(false)
          publishVoicePresence(false)
          toast.error(
            i18n.t('voiceToast.shareEnded'),
            i18n.t('voiceToast.shareEndedHint')
          )
        }
        syncRoomParticipants(currentRoom)
      } catch (e) {
        // Release the capture (and the browser's "sharing" indicator) if we got
        // as far as capturing but could not publish.
        tracks.forEach((t) => t.stop())

        const failure = classifyScreenShareError(e)
        console.warn('Screen share failed:', e)
        if (failure.kind !== 'cancelled') toast.error(failure.title, failure.description)
      } finally {
        screenShareStarting = false
        useVoiceStore.getState().setStartingScreenShare(false)
      }
    }
  }, [])

  return {
    ...store,
    currentRoom,
    joinVoice,
    leaveVoice,
    toggleMute,
    toggleDeafen,
    toggleVideo,
    switchCamera,
    toggleScreenShare,
  }
}

/**
 * Applies the "blur my background" choice to the camera that is already on
 * (the settings page flips it mid-call); without a camera it does nothing.
 */
export async function applyCameraBlurChoice(enabled: boolean): Promise<void> {
  const track = currentRoom?.localParticipant.getTrackPublication(Track.Source.Camera)?.track
  if (!track) return
  try {
    await syncCameraBlur(track as LocalVideoTrack, enabled)
  } catch (e) {
    console.warn('[Dissonance:Voice] Could not change the camera blur:', e)
  }
}
