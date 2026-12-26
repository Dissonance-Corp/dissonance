/**
 * MediaPlayers — audio and video attachments play in the chat.
 *
 * Audio: a card like the file card (name, size, download) with play/pause, the clock,
 * a progress bar to seek and the volume. Video: the browser's own controls (fullscreen
 * included), at most 512×380 like images. Starting one player pauses any other, and the
 * volume is remembered on this device.
 */

import { useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Clapperboard, Download, FileAudio, Pause, Play, Volume2, VolumeX } from 'lucide-react'
import type { Attachment } from '@/stores/messagingStore'
import { formatMediaTime } from '@/lib/mediaTime'
import { useAttachmentUrl } from '@/lib/attachmentLinks'
import { clipUntil } from '@/lib/clipExpiry'

const VOLUME_KEY = 'dissonance.mediaVolume'

/** The player that is playing now: another one starting pauses it. */
let playing: HTMLMediaElement | null = null

function takeOver(el: HTMLMediaElement) {
  if (playing && playing !== el && !playing.paused) playing.pause()
  playing = el
}

function savedVolume(): number {
  try {
    const v = Number(localStorage.getItem(VOLUME_KEY))
    return localStorage.getItem(VOLUME_KEY) !== null && v >= 0 && v <= 1 ? v : 1
  } catch {
    return 1
  }
}

function saveVolume(v: number) {
  try {
    localStorage.setItem(VOLUME_KEY, String(v))
  } catch {
    /* private window: the volume just isn't remembered */
  }
}

export function AudioPlayer({ attachment, size }: { attachment: Attachment; size: string }) {
  const { t } = useTranslation()
  // A private attachment's signed link, renewed when it expires (lib/attachmentLinks).
  const { src, onError } = useAttachmentUrl(attachment.url)
  const ref = useRef<HTMLAudioElement>(null)
  const [paused, setPaused] = useState(true)
  const [time, setTime] = useState(0)
  const [duration, setDuration] = useState(0)
  const [volume, setVolume] = useState(savedVolume)
  const [muted, setMuted] = useState(false)
  const known = Number.isFinite(duration) && duration > 0

  const toggle = () => {
    const el = ref.current
    if (!el) return
    if (el.paused) void el.play().catch(() => setPaused(true))
    else el.pause()
  }

  const changeVolume = (v: number) => {
    setVolume(v)
    setMuted(v === 0)
    saveVolume(v)
    if (ref.current) {
      ref.current.volume = v
      ref.current.muted = v === 0
    }
  }

  const toggleMute = () => {
    const el = ref.current
    const next = !muted
    setMuted(next)
    if (el) el.muted = next
    // Unmuting from zero brings the sound back at a usable level.
    if (!next && volume === 0) changeVolume(0.5)
  }

  return (
    <div className="w-full max-w-[400px] rounded-lg border border-bg-primary bg-bg-surface p-3" data-testid="audio-player">
      <div className="flex items-center gap-3">
        <div className="rounded bg-bg-primary p-2 text-text-muted">
          <FileAudio size={24} />
        </div>
        <div className="min-w-0 flex-1">
          <a
            href={src}
            target="_blank"
            rel="noreferrer"
            download={attachment.filename}
            className="block truncate text-xs font-semibold text-text-link hover:underline"
          >
            {attachment.filename}
          </a>
          <span className="text-[11px] text-text-muted">{size}</span>
        </div>
        <a
          href={src}
          target="_blank"
          rel="noreferrer"
          download={attachment.filename}
          className="ml-2 rounded p-1.5 text-text-secondary transition-colors hover:bg-bg-active hover:text-white"
          title={t('settings.about.download')}
        >
          <Download size={18} />
        </a>
      </div>

      <div className="mt-2.5 flex items-center gap-2.5">
        <button
          type="button"
          onClick={toggle}
          title={paused ? t('chat.player.play') : t('chat.player.pause')}
          aria-label={paused ? t('chat.player.play') : t('chat.player.pause')}
          className="flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-full bg-brand text-white hover:bg-brand-hover"
        >
          {paused ? <Play size={16} className="ml-0.5 fill-current" /> : <Pause size={16} className="fill-current" />}
        </button>
        <span className="shrink-0 text-[11px] tabular-nums text-text-muted">
          {formatMediaTime(time)}
          {known && ` / ${formatMediaTime(duration)}`}
        </span>
        <input
          type="range"
          min={0}
          max={known ? duration : 0}
          step="any"
          value={known ? Math.min(time, duration) : 0}
          disabled={!known}
          onChange={(e) => {
            const v = Number(e.target.value)
            setTime(v)
            if (ref.current) ref.current.currentTime = v
          }}
          aria-label={t('chat.player.seek')}
          className="h-1 min-w-0 flex-1 cursor-pointer accent-brand disabled:cursor-default"
        />
        <button
          type="button"
          onClick={toggleMute}
          title={muted ? t('chat.player.unmute') : t('chat.player.mute')}
          aria-label={muted ? t('chat.player.unmute') : t('chat.player.mute')}
          className="shrink-0 cursor-pointer rounded p-1 text-text-secondary hover:bg-bg-active hover:text-text-primary"
        >
          {muted ? <VolumeX size={18} /> : <Volume2 size={18} />}
        </button>
        <input
          type="range"
          min={0}
          max={1}
          step={0.05}
          value={muted ? 0 : volume}
          onChange={(e) => changeVolume(Number(e.target.value))}
          aria-label={t('chat.player.volume')}
          className="h-1 w-16 shrink-0 cursor-pointer accent-brand"
        />
      </div>

      <audio
        ref={ref}
        src={src}
        preload="metadata"
        onError={onError}
        onLoadedMetadata={(e) => {
          e.currentTarget.volume = volume
          setDuration(e.currentTarget.duration)
        }}
        onDurationChange={(e) => setDuration(e.currentTarget.duration)}
        onTimeUpdate={(e) => setTime(e.currentTarget.currentTime)}
        onPlay={(e) => {
          takeOver(e.currentTarget)
          setPaused(false)
        }}
        onPause={() => setPaused(true)}
        onEnded={() => setPaused(true)}
      />
    </div>
  )
}

export function VideoPlayer({ attachment }: { attachment: Attachment }) {
  const { t, i18n } = useTranslation()
  const { src, onError } = useAttachmentUrl(attachment.url)
  // A clip of a live is kept for a day: then the server deletes it.
  if (attachment.expiresAt && new Date(attachment.expiresAt) <= new Date()) {
    return (
      <div
        className="flex w-fit items-center gap-2 rounded-lg border border-line bg-bg-surface px-3 py-2.5 text-sm text-text-muted"
        data-testid="clip-expired"
      >
        <Clapperboard size={16} />
        {t('chat.clipExpired')}
      </div>
    )
  }
  const player = (
    <div className="w-fit max-w-full overflow-hidden rounded-lg bg-black" data-testid="video-player">
      <video
        src={src}
        onError={onError}
        controls
        preload="metadata"
        playsInline
        title={attachment.filename}
        onLoadedMetadata={(e) => {
          e.currentTarget.volume = savedVolume()
        }}
        onVolumeChange={(e) => saveVolume(e.currentTarget.muted ? 0 : e.currentTarget.volume)}
        onPlay={(e) => takeOver(e.currentTarget)}
        className="block max-h-[380px] max-w-[min(512px,100%)]"
      />
    </div>
  )
  if (!attachment.expiresAt) return player
  // A clip: until when it stays, and the download for anyone in the channel.
  return (
    <div className="w-fit max-w-full">
      {player}
      <div className="mt-1 flex items-center gap-2 text-xs text-text-muted" data-testid="clip-until">
        <Clapperboard size={13} />
        <span>{clipUntil(attachment.expiresAt, new Date(), i18n.language, t)}</span>
        <span aria-hidden>·</span>
        <a href={src} download={attachment.filename} className="inline-flex items-center gap-1 font-semibold text-text-link hover:underline">
          <Download size={13} />
          {t('call.clipDownload')}
        </a>
      </div>
    </div>
  )
}
