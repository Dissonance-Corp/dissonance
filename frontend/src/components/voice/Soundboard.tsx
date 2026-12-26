/**
 * Soundboard of the voice bar: a pad grid (drum-machine style) that plays short
 * sounds to everyone in the call, plus the dialog to add a sound.
 */

import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import * as Popover from '@radix-ui/react-popover'
import { Flame, Headphones, History, Music, Plus, Search, Trash2, User } from 'lucide-react'
import { useVoice } from '@/hooks/useVoice'
import { memberPermissions, useServerDetail } from '@/hooks/useServers'
import { hasOwnerPowers } from '@/lib/roleAccess'
import { useAuth } from '@/hooks/useAuth'
import { SOUNDBOARD_MAX, useDeleteSound, useSounds, type Sound } from '@/hooks/useSounds'
import { PERMISSIONS, hasPermission } from '@/lib/permissions'
import { SOUNDBOARD_COOLDOWN_MS, broadcastSound, playSoundLocally, usePlayingSounds } from '@/lib/soundboard'
import { useAudioSettingsStore } from '@/stores/audioSettingsStore'
import { AddSoundDialog } from '@/components/voice/AddSoundDialog'
import { SoundboardIcon } from '@/components/voice/SoundboardIcon'
import { translateApiError } from '@/lib/apiErrors'
import { VolumeSlider } from '@/components/ui/VolumeSlider'
import { toast } from '@/stores/toastStore'

type Filter = 'all' | 'popular' | 'recent' | 'mine'

const FILTERS: { id: Filter; label: 'sound.tab.all' | 'sound.tab.popular' | 'sound.tab.recent' | 'sound.tab.mine'; icon: ReactNode }[] = [
  { id: 'all', label: 'sound.tab.all', icon: <Music size={13} /> },
  { id: 'popular', label: 'sound.tab.popular', icon: <Flame size={13} /> },
  { id: 'recent', label: 'sound.tab.recent', icon: <History size={13} /> },
  { id: 'mine', label: 'sound.tab.mine', icon: <User size={13} /> },
]

function errorText(err: unknown, fallback: string) {
  return translateApiError(err instanceof Error ? err.message : null, fallback)
}

/** `className` sets the button's size and corners (the voice bar's grid cell by default). */
export function SoundboardButton({ className = 'w-full h-10 rounded-xl' }: { className?: string }) {
  const { t } = useTranslation()
  const { activeServerId } = useVoice()
  const [open, setOpen] = useState(false)
  // The add dialog lives outside the popover: a click in it would count as outside
  // and close the popover (and the dialog with it). The popover reopens after.
  const [adding, setAdding] = useState(false)
  // The icon beats while hovered, focused or open (adding counts as open).
  const [hovered, setHovered] = useState(false)
  return (
    <>
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button
          type="button"
          title={t('sound.title')}
          aria-label={t('sound.title')}
          onPointerEnter={() => setHovered(true)}
          onPointerLeave={() => setHovered(false)}
          onFocus={(e) => e.currentTarget.matches(':focus-visible') && setHovered(true)}
          onBlur={() => setHovered(false)}
          className={`flex items-center justify-center ${className} transition-colors cursor-pointer ${
            open ? 'bg-brand text-white' : 'bg-bg-surface hover:bg-bg-active text-text-secondary hover:text-text-primary'
          }`}
        >
          <SoundboardIcon size={22} active={hovered || open || adding} />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          side="top"
          align="start"
          sideOffset={10}
          collisionPadding={12}
          className="z-[55] w-[min(94vw,26rem)] outline-none"
        >
          <SoundboardPanel
            onAdd={() => {
              setOpen(false)
              setAdding(true)
            }}
          />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
    {adding && activeServerId && (
      <AddSoundDialog
        serverId={activeServerId}
        onClose={() => {
          setAdding(false)
          setOpen(true)
        }}
      />
    )}
    </>
  )
}

function SoundboardPanel({ onAdd }: { onAdd: () => void }) {
  const { t } = useTranslation()
  const { activeServerId, currentRoom } = useVoice()
  const { currentUser } = useAuth()
  const { data: server } = useServerDetail(activeServerId)
  const { data: sounds = [], isLoading } = useSounds(activeServerId)
  const deleteSound = useDeleteSound()
  const volume = useAudioSettingsStore((s) => s.soundboardVolume)
  const updateAudio = useAudioSettingsStore((s) => s.update)

  const [filter, setFilter] = useState<Filter>('all')
  const [query, setQuery] = useState('')
  const [fired, setFired] = useState<{ id: string; key: number } | null>(null)
  // My own minimum gap between plays (not drawn: the pad shows the sound's real progress).
  const lastFire = useRef(0)

  const me = server?.members?.find((m) => m.userId === currentUser?.id)
  // Adding and removing sounds needs "Gerenciar sons" (the owner has everything).
  const canManage =
    !!server && (hasOwnerPowers(server, currentUser?.id) || hasPermission(memberPermissions(server, me), PERMISSIONS.manageSounds))

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase()
    let list = q ? sounds.filter((s) => s.name.toLowerCase().includes(q)) : sounds
    if (filter === 'popular') list = [...list].filter((s) => s.plays > 0).sort((a, b) => b.plays - a.plays)
    if (filter === 'recent')
      list = [...list]
        .filter((s) => s.myLastPlayedAt)
        .sort((a, b) => (b.myLastPlayedAt ?? '').localeCompare(a.myLastPlayedAt ?? ''))
    if (filter === 'mine') list = list.filter((s) => s.uploadedById === currentUser?.id)
    return list
  }, [sounds, query, filter, currentUser?.id])

  async function fire(sound: Sound) {
    if (!currentRoom || !activeServerId || Date.now() - lastFire.current < SOUNDBOARD_COOLDOWN_MS) return
    lastFire.current = Date.now()
    setFired({ id: sound.id, key: Date.now() })
    try {
      await broadcastSound(currentRoom, activeServerId, sound)
    } catch (err) {
      toast.error(t('sound.playFailed'), errorText(err, t('common.tryAgainSentence')))
    }
  }

  async function remove(sound: Sound) {
    if (!activeServerId) return
    try {
      await deleteSound.mutateAsync({ serverId: activeServerId, soundId: sound.id })
      toast.success(t('sound.removed', { name: sound.name }))
    } catch (err) {
      toast.error(t('sound.removeFailed'), errorText(err, t('common.tryAgainSentence')))
    }
  }

  return (
    <div className="flex max-h-[min(70dvh,34rem)] flex-col overflow-hidden rounded-2xl border border-border bg-bg-primary text-text-primary shadow-[0_20px_60px_-15px_rgba(0,0,0,0.8)]">
      {/* Header */}
      <div className="relative shrink-0 overflow-hidden border-b border-border/60 px-4 pt-4 pb-3">
        <div className="pointer-events-none absolute -top-16 -right-10 size-40 rounded-full bg-brand/20 blur-3xl" />
        <div className="relative flex items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <span className="flex size-8 items-center justify-center rounded-lg bg-gradient-to-br from-brand to-brand shadow-[0_0_18px_-4px_#7667F5]">
              <span className="text-white"><SoundboardIcon size={18} /></span>
            </span>
            <div>
              <p className="text-sm font-bold leading-tight">{t('sound.title')}</p>
              <p className="text-[11px] text-text-muted leading-tight">
                {t('sound.count', { n: sounds.length, limit: SOUNDBOARD_MAX })}
                {server?.name ? ` · ${server.name}` : ''}
              </p>
            </div>
          </div>
          {canManage && (
            <button
              type="button"
              onClick={onAdd}
              disabled={sounds.length >= SOUNDBOARD_MAX}
              className="flex h-8 items-center gap-1.5 rounded-lg bg-brand px-3 text-xs font-bold text-white transition-colors hover:bg-brand-hover cursor-pointer disabled:cursor-not-allowed disabled:opacity-40"
            >
              <Plus size={14} />
              {t('sound.new')}
            </button>
          )}
        </div>

        <div className="relative mt-3">
          <Search size={14} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-text-muted" />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t('sound.search')}
            aria-label={t('sound.search')}
            className="h-9 w-full rounded-lg border border-border/60 bg-bg-column pl-9 pr-3 text-[13px] text-text-primary placeholder-text-muted outline-none transition-colors focus:border-brand"
          />
        </div>

        <div role="tablist" aria-label={t('sound.filter')} className="mt-2.5 flex gap-1.5 overflow-x-auto">
          {FILTERS.map((f) => (
            <button
              key={f.id}
              type="button"
              role="tab"
              aria-selected={filter === f.id}
              onClick={() => setFilter(f.id)}
              className={`flex h-7 shrink-0 items-center gap-1.5 rounded-full border px-2.5 text-[11px] font-semibold transition-colors cursor-pointer ${
                filter === f.id
                  ? 'border-brand bg-brand/15 text-white'
                  : 'border-border/60 text-text-secondary hover:border-border hover:text-white'
              }`}
            >
              {f.icon}
              {t(f.label)}
            </button>
          ))}
        </div>
      </div>

      {/* Pads */}
      <div className="min-h-0 flex-1 overflow-y-auto p-3">
        {isLoading ? (
          <p className="py-10 text-center text-sm text-text-muted">{t('common.loading')}</p>
        ) : visible.length === 0 ? (
          <EmptyState filter={filter} searching={!!query.trim()} onAdd={canManage ? onAdd : undefined} />
        ) : (
          <ul className="grid grid-cols-4 gap-2">
            {visible.map((sound) => (
              <li key={sound.id}>
                <SoundPad
                  sound={sound}
                  fireKey={fired?.id === sound.id ? fired.key : null}
                  showPlays={filter === 'popular'}
                  canDelete={canManage}
                  onFire={() => fire(sound)}
                  onDelete={() => remove(sound)}
                />
              </li>
            ))}
          </ul>
        )}
      </div>

      {/* Footer: my soundboard volume */}
      <div className="shrink-0 border-t border-border/60 px-4 py-2.5">
        <VolumeSlider
          value={Math.round(volume * 100)}
          onValueChange={(v) => updateAudio({ soundboardVolume: v / 100 })}
          label={t('sound.myVolume')}
        />
      </div>

    </div>
  )
}

/** 0..1 while this sound plays here (by me, someone in the call or the preview), else null. */
function usePlaybackProgress(soundId: string) {
  const el = usePlayingSounds((s) => s.bySound[soundId])
  const [progress, setProgress] = useState(0)

  useEffect(() => {
    if (!el) return
    let frame = 0
    const tick = () => {
      const { duration, currentTime } = el
      setProgress(Number.isFinite(duration) && duration > 0 ? Math.min(1, currentTime / duration) : 0)
      frame = requestAnimationFrame(tick)
    }
    tick()
    return () => cancelAnimationFrame(frame)
  }, [el])

  return el ? progress : null
}

function SoundPad({
  sound,
  fireKey,
  showPlays,
  canDelete,
  onFire,
  onDelete,
}: {
  sound: Sound
  fireKey: number | null
  showPlays: boolean
  canDelete: boolean
  onFire: () => void
  onDelete: () => void
}) {
  const { t } = useTranslation()
  const progress = usePlaybackProgress(sound.id)
  return (
    <div className="group relative">
      <button
        type="button"
        onClick={onFire}
        aria-label={t('sound.play', { name: sound.name })}
        data-fixed-dark
        className="relative flex aspect-square w-full flex-col items-center justify-center gap-1 overflow-hidden rounded-xl border border-border/60 bg-gradient-to-b from-bg-surface to-bg-column px-1 transition-all duration-150 hover:-translate-y-0.5 hover:border-brand hover:shadow-[0_6px_20px_-6px_#7667F5] active:translate-y-0 active:scale-95 cursor-pointer"
      >
        {fireKey !== null && (
          <span
            key={fireKey}
            className="pointer-events-none absolute inset-0 animate-ping rounded-xl bg-brand/30 [animation-iteration-count:1]"
          />
        )}
        <span className="text-[26px] leading-none drop-shadow">{sound.emoji || '🔊'}</span>
        <span className="w-full truncate text-center text-[11px] font-semibold text-text-normal">{sound.name}</span>
        {showPlays && sound.plays > 0 && (
          <span className="absolute left-1.5 top-1.5 rounded-full bg-warning/15 px-1.5 text-[9px] font-bold text-text-warning">
            {sound.plays}×
          </span>
        )}
        {/* Playback: fills with the sound's real time and ends with it. */}
        {progress !== null && (
          <span
            role="progressbar"
            aria-label={t('sound.playing', { name: sound.name })}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={Math.round(progress * 100)}
            className="absolute bottom-0 left-0 h-[3px] bg-brand"
            style={{ width: `${progress * 100}%` }}
          />
        )}
      </button>

      {/* Hover actions */}
      <div className="absolute right-1 top-1 flex gap-0.5 opacity-0 transition-opacity group-hover:opacity-100 group-focus-within:opacity-100">
        <PadAction label={t('sound.hearLocal', { name: sound.name })} onClick={() => playSoundLocally(sound.url, sound.volume, { ignoreDeafen: true, soundId: sound.id })}>
          <Headphones size={11} />
        </PadAction>
        {canDelete && (
          <PadAction label={t('sound.removeNamed', { name: sound.name })} danger onClick={onDelete}>
            <Trash2 size={11} />
          </PadAction>
        )}
      </div>
    </div>
  )
}

function PadAction({
  label,
  danger,
  onClick,
  children,
}: {
  label: string
  danger?: boolean
  onClick: () => void
  children: ReactNode
}) {
  return (
    <button
      type="button"
      onClick={(e) => {
        e.stopPropagation()
        onClick()
      }}
      aria-label={label}
      title={label}
      className={`flex size-5 items-center justify-center rounded-md bg-bg-rail/90 text-text-secondary transition-colors cursor-pointer ${
        danger ? 'hover:bg-danger hover:text-white' : 'hover:bg-brand hover:text-white'
      }`}
    >
      {children}
    </button>
  )
}

function EmptyState({ filter, searching, onAdd }: { filter: Filter; searching: boolean; onAdd?: () => void }) {
  const { t } = useTranslation()
  const text = t(
    searching
      ? 'sound.empty.search'
      : filter === 'popular'
        ? 'sound.empty.popular'
        : filter === 'recent'
          ? 'sound.empty.recent'
          : filter === 'mine'
            ? 'sound.empty.mine'
            : 'sound.empty.all',
  )
  return (
    <div className="flex flex-col items-center py-8 text-center">
      <span className="text-4xl">🎛️</span>
      <p className="mt-2 text-sm text-text-secondary">{text}</p>
      {onAdd && (filter === 'all' || filter === 'mine') && !searching && (
        <button
          type="button"
          onClick={onAdd}
          className="mt-3 flex h-8 items-center gap-1.5 rounded-lg border border-dashed border-brand px-3 text-xs font-semibold text-text-brand transition-colors hover:bg-brand/15 cursor-pointer"
        >
          <Plus size={14} />
          {t('sound.addSound')}
        </button>
      )}
    </div>
  )
}
