/**
 * Server settings → Soundboard: every sound of the server in one place. Add
 * (the same trim dialog as the call's soundboard), hear it, change emoji,
 * name (saved on blur / Enter) and volume, see who plays it, remove. Up to 100 (`SOUNDBOARD_MAX`).
 */

import { useEffect, useRef, useState } from 'react'
import { AudioWaveform, Play, Plus, Square, Trash2 } from 'lucide-react'
import { useDeleteSound, useSounds, useUpdateSound, type Sound, SOUNDBOARD_MAX } from '@/hooks/useSounds'
import { AddSoundDialog, EmojiSelect } from '@/components/voice/AddSoundDialog'
import { VolumeSlider } from '@/components/ui/VolumeSlider'
import { SettingsBody, SettingsHeader, SETTINGS_CARD } from '@/components/settings/SettingsPage'
import { translateApiError } from '@/lib/apiErrors'
import { toast } from '@/stores/toastStore'
import { useTranslation } from 'react-i18next'

const MAX = SOUNDBOARD_MAX

export function SoundboardSettings({ serverId }: { serverId: string }) {
  const { t } = useTranslation()
  const { data: sounds = [], isLoading } = useSounds(serverId)
  const [adding, setAdding] = useState(false)
  const [playing, setPlaying] = useState<string | null>(null)
  const audio = useRef<HTMLAudioElement | null>(null)
  const full = sounds.length >= MAX

  // One player for the whole list; a second play stops the first.
  function toggle(sound: Sound) {
    audio.current?.pause()
    if (playing === sound.id) return setPlaying(null)
    const el = new Audio(sound.url)
    el.volume = sound.volume
    el.onended = () => setPlaying((p) => (p === sound.id ? null : p))
    void el.play()
    audio.current = el
    setPlaying(sound.id)
  }

  useEffect(() => () => audio.current?.pause(), [])

  return (
    <>
      <SettingsHeader
        icon={AudioWaveform}
        color="#35C98A"
        title={t('serverSettings.tabs.soundboard')}
        subtitle={t('serverSettings.sub.soundboard')}
      />
      <SettingsBody>
        <div className={`p-4 ${SETTINGS_CARD}`}>
          <div className="flex items-center gap-3">
            <div className="min-w-0 flex-1">
              <p className="text-sm font-extrabold text-text-primary">{t('serverSettings.sounds.add')}</p>
              <p className="mt-0.5 text-xs text-text-muted">{t('serverSettings.sounds.addHint')}</p>
            </div>
            <button
              type="button"
              disabled={full}
              onClick={() => setAdding(true)}
              className="flex h-9 shrink-0 items-center gap-2 rounded-lg bg-brand px-4 text-[13px] font-bold text-white hover:bg-brand-hover disabled:opacity-45 disabled:cursor-not-allowed cursor-pointer"
            >
              <Plus size={16} />
              {t('serverSettings.sounds.add')}
            </button>
          </div>
        </div>

        <div className={`mt-3 ${SETTINGS_CARD}`}>
          <div className="flex items-center justify-between border-b border-line px-4 py-3">
            <p className="text-[11px] font-extrabold uppercase tracking-wider text-text-muted">{t('serverSettings.sounds.list')}</p>
            <p className={`text-xs font-bold ${full ? 'text-danger' : 'text-text-muted'}`}>
              {sounds.length}/{MAX}
            </p>
          </div>
          {isLoading && <p className="px-4 py-6 text-center text-xs text-text-muted">{t('common.loading')}</p>}
          {!isLoading && sounds.length === 0 && (
            <p className="px-4 py-8 text-center text-sm text-text-muted">{t('serverSettings.sounds.empty')}</p>
          )}
          <ul>
            {sounds.map((s) => (
              <SoundRow key={s.id} serverId={serverId} sound={s} playing={playing === s.id} onToggle={() => toggle(s)} />
            ))}
          </ul>
        </div>
      </SettingsBody>
      {adding && <AddSoundDialog serverId={serverId} onClose={() => setAdding(false)} />}
    </>
  )
}

/** One sound: preview, emoji, editable name, volume, plays, remove. */
function SoundRow({
  serverId,
  sound,
  playing,
  onToggle,
}: {
  serverId: string
  sound: Sound
  playing: boolean
  onToggle: () => void
}) {
  const { t } = useTranslation()
  const update = useUpdateSound()
  const remove = useDeleteSound()
  const [name, setName] = useState(sound.name)
  const [volume, setVolume] = useState(Math.round(sound.volume * 100))
  const volumeTimer = useRef<ReturnType<typeof setTimeout> | null>(null)

  async function save(attrs: { name?: string; emoji?: string | null; volume?: number }) {
    try {
      await update.mutateAsync({ serverId, soundId: sound.id, attrs })
    } catch (err) {
      toast.error(
        t('serverSettings.sounds.saveFailed'),
        translateApiError(err instanceof Error ? err.message : null, t('common.tryAgainSentence'))
      )
      setName(sound.name)
      setVolume(Math.round(sound.volume * 100))
    }
  }

  function saveName() {
    const next = name.trim()
    if (!next || next === sound.name) return setName(sound.name)
    void save({ name: next })
  }

  /** The slider fires on every pixel; the server hears about the last one. */
  function saveVolume(value: number) {
    setVolume(value)
    if (volumeTimer.current) clearTimeout(volumeTimer.current)
    volumeTimer.current = setTimeout(() => void save({ volume: value / 100 }), 500)
  }

  return (
    <li className="group flex items-center gap-3 border-b border-line px-4 py-2 last:border-b-0 hover:bg-bg-primary">
      <button
        type="button"
        onClick={onToggle}
        title={t(playing ? 'common.stop' : 'serverSettings.sounds.play')}
        aria-label={t(playing ? 'serverSettings.sounds.stopNamed' : 'serverSettings.sounds.playNamed', { name: sound.name })}
        className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-line text-text-secondary hover:bg-brand hover:text-white cursor-pointer"
      >
        {playing ? <Square size={13} /> : <Play size={14} />}
      </button>
      <div className="w-14 shrink-0">
        <EmojiSelect value={sound.emoji} onChange={(emoji) => void save({ emoji })} />
      </div>
      <div className="flex min-w-0 items-center rounded-lg border border-transparent px-2 focus-within:border-brand hover:border-line">
        {/* Sized by an invisible copy of the name (same cell of a grid). */}
        <span className="inline-grid">
          <span aria-hidden className="invisible col-start-1 row-start-1 whitespace-pre text-sm font-semibold">
            {name || '  '}
          </span>
          <input
            value={name}
            onChange={(e) => setName(e.target.value)}
            onBlur={saveName}
            onKeyDown={(e) => e.key === 'Enter' && (e.currentTarget as HTMLInputElement).blur()}
            maxLength={32}
            size={1}
            aria-label={t('serverSettings.sounds.nameOf', { name: sound.name })}
            className="col-start-1 row-start-1 h-8 w-full min-w-0 bg-transparent text-sm font-semibold text-text-primary outline-none"
          />
        </span>
      </div>
      <span className="flex-1" />
      <span className="shrink-0 text-[11px] tabular-nums text-text-muted" title={t('serverSettings.sounds.playsTitle')}>
        {t('serverSettings.sounds.plays', { count: sound.plays })}
      </span>
      <VolumeSlider min={10} value={volume} onValueChange={saveVolume} label={t('serverSettings.sounds.volumeOf', { name: sound.name })} className="w-28 shrink-0" />
      <button
        type="button"
        onClick={() => void remove.mutateAsync({ serverId, soundId: sound.id }).catch(() => toast.error(t('serverSettings.sounds.removeFailed')))}
        title={t('serverSettings.sounds.remove')}
        aria-label={t('common.removeNamed', { name: sound.name })}
        className="flex size-8 shrink-0 items-center justify-center rounded-lg text-text-muted opacity-0 hover:bg-danger/15 hover:text-danger group-hover:opacity-100 focus:opacity-100 cursor-pointer"
      >
        <Trash2 size={16} />
      </button>
    </li>
  )
}
