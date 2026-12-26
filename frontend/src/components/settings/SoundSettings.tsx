/**
 * Settings › Sounds: the pack, the overall volume, and every event's own sound, volume and
 * on/off, plus my own sound files. All of it is kept in the account (`soundSettingsStore`)
 * and follows me to every device; only "Sound effects" on/off is per device. The desktop app
 * draws the same tab (`desktop-native`, settings › sounds).
 */

import { useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Monitor, Play, RotateCcw, Trash2, Upload, Volume2 } from 'lucide-react'
import { VolumeSlider } from '@/components/ui/VolumeSlider'
import { SettingsBody, SettingsHeader, SETTINGS_CARD } from '@/components/settings/SettingsPage'
import { useAudioSettingsStore } from '@/stores/audioSettingsStore'
import { useSoundSettingsStore, type UploadProblem } from '@/stores/soundSettingsStore'
import { toast } from '@/stores/toastStore'
import { decodeSoundFile, previewEvent, previewRef } from '@/lib/soundEffects'
import { BUILTIN_SOUNDS, packSound, PACKS, soundLabel, SOURCES, type PackId } from '@/lib/sounds/catalog'
import { SOUND_GROUPS, type SoundEvent } from '@/lib/sounds/events'
import { clamp01, currentPack, eventEnabled } from '@/lib/sounds/resolve'
import { OWN_SOUND_MAX_SECONDS, type OwnSound } from '@/lib/sounds/types'

export const SOUNDS_COLOR = '#EB459E'

/** Events only the desktop app plays (the web has no push-to-talk). */
const DESKTOP_ONLY = new Set<SoundEvent>(['pttOn', 'pttOff'])

/** What a pack's play key plays: someone arriving, a message, a mention. */
const PACK_SAMPLE: SoundEvent[] = ['personJoin', 'message', 'mention']

const ICON_BUTTON =
  'w-8 h-8 shrink-0 rounded-lg flex items-center justify-center text-text-muted hover:text-text-primary hover:bg-bg-surface cursor-pointer disabled:opacity-40 disabled:cursor-default'

function Switch({ checked, label, onChange }: { checked: boolean; label: string; onChange: (value: boolean) => void }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
      className={`relative shrink-0 w-10 h-6 rounded-full transition-colors cursor-pointer ${checked ? 'bg-success' : 'bg-border'}`}
    >
      <span className={`absolute top-0.5 left-0.5 w-5 h-5 rounded-full bg-white transition-transform ${checked ? 'translate-x-4' : ''}`} />
    </button>
  )
}

export function SoundSettings() {
  const { t } = useTranslation()
  const uiSounds = useAudioSettingsStore((s) => s.uiSounds)
  const updateAudio = useAudioSettingsStore((s) => s.update)
  const settings = useSoundSettingsStore((s) => s.settings)
  const setVolume = useSoundSettingsStore((s) => s.setVolume)
  const reset = useSoundSettingsStore((s) => s.reset)
  const customized = Object.keys(settings.events ?? {}).length > 0

  return (
    <>
      <SettingsHeader icon={Volume2} color={SOUNDS_COLOR} title={t('settings.tabs.sounds')} subtitle={t('settings.sounds.subtitle')} />
      <SettingsBody>
        <div className="space-y-3.5" data-testid="sound-settings">
          <section className={`p-4 space-y-4 ${SETTINGS_CARD}`}>
            <div className="flex items-start justify-between gap-4">
              <div className="min-w-0">
                <p className="text-sm font-semibold text-text-primary">{t('settings.sounds.effects')}</p>
                <p className="mt-0.5 text-xs text-text-secondary leading-relaxed">{t('settings.sounds.effectsHint')}</p>
              </div>
              <Switch checked={uiSounds} label={t('settings.sounds.effects')} onChange={(v) => updateAudio({ uiSounds: v })} />
            </div>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="min-w-0">
                <p className="text-sm font-semibold text-text-primary">{t('settings.sounds.volume')}</p>
                <p className="mt-0.5 text-xs text-text-secondary">{t('settings.sounds.volumeHint')}</p>
              </div>
              <VolumeSlider
                value={Math.round(clamp01(settings.volume) * 100)}
                onValueChange={(v) => setVolume(v / 100)}
                label={t('settings.sounds.volume')}
                className="w-56"
              />
            </div>
          </section>

          <PackPicker />

          {SOUND_GROUPS.map((group) => (
            <section key={group.id} className={`p-4 ${SETTINGS_CARD}`} data-testid={`sound-group-${group.id}`}>
              <h3 className="mb-2 text-xs font-extrabold uppercase tracking-wider text-text-muted">{t(`settings.sounds.groups.${group.id}`)}</h3>
              <ul className="divide-y divide-line">
                {group.events.map((event) => (
                  <EventRow key={event} event={event} />
                ))}
              </ul>
            </section>
          ))}

          <OwnSounds />

          <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
            <p className="text-[11px] leading-relaxed text-text-muted max-w-2xl">{t('settings.sounds.credits')}</p>
            <button
              type="button"
              disabled={!customized}
              onClick={reset}
              className="inline-flex items-center gap-1.5 rounded-lg border border-line px-3 py-1.5 text-xs font-semibold text-text-secondary hover:bg-bg-surface cursor-pointer disabled:opacity-40 disabled:cursor-default"
            >
              <RotateCcw size={13} />
              {t('settings.sounds.resetAll')}
            </button>
          </div>
        </div>
      </SettingsBody>
    </>
  )
}

function PackPicker() {
  const { t } = useTranslation()
  const settings = useSoundSettingsStore((s) => s.settings)
  const setPack = useSoundSettingsStore((s) => s.setPack)
  const pack = currentPack(settings)

  function sample(id: PackId) {
    PACK_SAMPLE.forEach((event, i) => {
      const ref = `builtin:${packSound(id, event).id}`
      window.setTimeout(() => previewRef(ref, event), i * 700)
    })
  }

  return (
    <section className={`p-4 ${SETTINGS_CARD}`}>
      <p className="text-sm font-semibold text-text-primary">{t('settings.sounds.pack')}</p>
      <p className="mt-0.5 mb-3 text-xs text-text-secondary">{t('settings.sounds.packHint')}</p>
      <div role="radiogroup" aria-label={t('settings.sounds.pack')} className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
        {PACKS.map((id) => {
          const chosen = id === pack
          return (
            <div
              key={id}
              className={`flex items-start gap-2 rounded-lg border p-3 ${chosen ? 'border-brand bg-brand/10' : 'border-line hover:bg-bg-surface'}`}
            >
              <button
                type="button"
                role="radio"
                aria-checked={chosen}
                onClick={() => setPack(id)}
                className="min-w-0 flex-1 text-left cursor-pointer"
              >
                <span className="block text-sm font-semibold text-text-primary">{t(`settings.sounds.packs.${id}.name`)}</span>
                <span className="mt-0.5 block text-xs text-text-secondary leading-relaxed">{t(`settings.sounds.packs.${id}.description`)}</span>
              </button>
              <button
                type="button"
                onClick={() => sample(id)}
                aria-label={t('settings.sounds.packPreview', { name: t(`settings.sounds.packs.${id}.name`) })}
                title={t('settings.sounds.play')}
                className={ICON_BUTTON}
              >
                <Play size={15} />
              </button>
            </div>
          )
        })}
      </div>
    </section>
  )
}

function EventRow({ event }: { event: SoundEvent }) {
  const { t } = useTranslation()
  const settings = useSoundSettingsStore((s) => s.settings)
  const sounds = useSoundSettingsStore((s) => s.sounds)
  const setEvent = useSoundSettingsStore((s) => s.setEvent)
  const own = settings.events?.[event]
  const name = t(`settings.sounds.events.${event}`)
  const enabled = eventEnabled(settings, event)
  const packDefault = packSound(currentPack(settings), event).id
  const picked = own?.sound && (own.sound.startsWith('builtin:') || sounds.some((s) => `custom:${s.id}` === own.sound)) ? own.sound : ''

  return (
    <li className="flex flex-wrap items-center gap-x-3 gap-y-2 py-2.5" data-testid={`sound-event-${event}`}>
      <Switch
        checked={enabled}
        label={t('settings.sounds.toggle', { name })}
        onChange={(v) => setEvent(event, { enabled: v })}
      />
      <span className={`min-w-0 flex-1 basis-40 text-sm ${enabled ? 'text-text-primary' : 'text-text-muted'}`}>
        {name}
        {DESKTOP_ONLY.has(event) && (
          <span className="ml-2 inline-flex items-center gap-1 rounded-md bg-bg-surface px-1.5 py-0.5 align-middle text-[10px] font-semibold text-text-muted">
            <Monitor size={10} />
            {t('settings.sounds.desktopOnly')}
          </span>
        )}
      </span>
      <select
        value={picked}
        onChange={(e) => setEvent(event, { sound: e.target.value || undefined })}
        aria-label={t('settings.sounds.soundOf', { name })}
        className="h-8 w-52 max-w-full rounded-lg border border-line bg-bg-field px-2 text-xs text-text-primary"
      >
        <option value="">{t('settings.sounds.packDefault', { sound: soundLabel(packDefault, t) })}</option>
        {sounds.length > 0 && (
          <optgroup label={t('settings.sounds.own.title')}>
            {sounds.map((s) => (
              <option key={s.id} value={`custom:${s.id}`}>
                {s.name}
              </option>
            ))}
          </optgroup>
        )}
        {SOURCES.map((source) => (
          <optgroup key={source} label={t(`settings.sounds.sources.${source}`)}>
            {BUILTIN_SOUNDS.filter((s) => s.source === source).map((s) => (
              <option key={s.id} value={`builtin:${s.id}`}>
                {soundLabel(s.id, t)}
              </option>
            ))}
          </optgroup>
        ))}
      </select>
      <VolumeSlider
        value={Math.round(clamp01(own?.volume) * 100)}
        onValueChange={(v) => setEvent(event, { volume: v / 100 })}
        label={t('settings.sounds.volumeOf', { name })}
        className="w-40"
      />
      <button type="button" onClick={() => previewEvent(event)} aria-label={`${t('settings.sounds.play')}: ${name}`} title={t('settings.sounds.play')} className={ICON_BUTTON}>
        <Play size={15} />
      </button>
      <button
        type="button"
        disabled={!own}
        onClick={() => setEvent(event, null)}
        aria-label={t('settings.sounds.resetOf', { name })}
        title={t('settings.sounds.reset')}
        className={ICON_BUTTON}
      >
        <RotateCcw size={15} />
      </button>
    </li>
  )
}

function OwnSounds() {
  const { t } = useTranslation()
  const sounds = useSoundSettingsStore((s) => s.sounds)
  const limits = useSoundSettingsStore((s) => s.limits)
  const upload = useSoundSettingsStore((s) => s.upload)
  const file = useRef<HTMLInputElement>(null)
  const [busy, setBusy] = useState(false)
  const full = sounds.length >= limits.maxSounds

  async function add(chosen: File) {
    const fail = (problem: UploadProblem | 'tooLong' | 'unreadable') =>
      toast.error(t('settings.sounds.own.uploadFailed'), t(`settings.sounds.own.errors.${problem}`, { seconds: OWN_SOUND_MAX_SECONDS }))
    if (chosen.size > limits.maxBytes) return fail('sound_too_large')
    setBusy(true)
    try {
      const duration = await chosen
        .arrayBuffer()
        .then((data) => decodeSoundFile(data))
        .then((buffer) => buffer.duration)
        .catch(() => null)
      if (duration === null) return fail('unreadable')
      if (duration > OWN_SOUND_MAX_SECONDS + 0.05) return fail('tooLong')
      const name = chosen.name.replace(/\.[a-z0-9]+$/i, '').slice(0, 32).trim() || t('settings.sounds.own.defaultName')
      const { problem } = await upload(chosen, name)
      if (problem) fail(problem)
    } finally {
      setBusy(false)
    }
  }

  return (
    <section className={`p-4 ${SETTINGS_CARD}`} data-testid="own-sounds">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <p className="text-sm font-semibold text-text-primary">{t('settings.sounds.own.title')}</p>
          <p className="mt-0.5 text-xs text-text-secondary leading-relaxed">
            {t('settings.sounds.own.hint', { seconds: OWN_SOUND_MAX_SECONDS })}
          </p>
        </div>
        <button
          type="button"
          disabled={busy || full}
          onClick={() => file.current?.click()}
          className="inline-flex items-center gap-1.5 rounded-lg bg-brand px-3 py-1.5 text-xs font-semibold text-white hover:bg-brand-hover cursor-pointer disabled:opacity-50 disabled:cursor-default"
        >
          <Upload size={13} />
          {t('settings.sounds.own.add')}
        </button>
      </div>
      <input
        ref={file}
        type="file"
        accept="audio/mpeg,audio/ogg,audio/wav,audio/x-wav,.mp3,.ogg,.wav"
        className="hidden"
        data-testid="own-sound-file"
        onChange={(e) => {
          const chosen = e.target.files?.[0]
          e.target.value = ''
          if (chosen) void add(chosen)
        }}
      />
      {sounds.length === 0 ? (
        <p className="mt-3 text-xs text-text-muted">{t('settings.sounds.own.empty')}</p>
      ) : (
        <ul className="mt-3 divide-y divide-line">
          {sounds.map((sound) => (
            <OwnSoundRow key={sound.id} sound={sound} />
          ))}
        </ul>
      )}
      <p className="mt-2 text-[11px] text-text-muted">{t('settings.sounds.own.count', { used: sounds.length, max: limits.maxSounds })}</p>
    </section>
  )
}

function OwnSoundRow({ sound }: { sound: OwnSound }) {
  const { t } = useTranslation()
  const rename = useSoundSettingsStore((s) => s.rename)
  const remove = useSoundSettingsStore((s) => s.remove)
  const [name, setName] = useState(sound.name)

  async function save() {
    const next = name.trim()
    if (!next || next === sound.name) return setName(sound.name)
    if (!(await rename(sound.id, next))) {
      setName(sound.name)
      toast.error(t('settings.sounds.saveFailed'))
    }
  }

  return (
    <li className="flex items-center gap-2 py-2">
      <button
        type="button"
        onClick={() => previewRef(`custom:${sound.id}`, 'message')}
        aria-label={`${t('settings.sounds.play')}: ${sound.name}`}
        title={t('settings.sounds.play')}
        className={ICON_BUTTON}
      >
        <Play size={15} />
      </button>
      <input
        value={name}
        maxLength={32}
        onChange={(e) => setName(e.target.value)}
        onBlur={() => void save()}
        onKeyDown={(e) => {
          if (e.key === 'Enter') e.currentTarget.blur()
        }}
        aria-label={t('settings.sounds.own.name')}
        className="min-w-0 flex-1 rounded-md bg-transparent px-2 py-1 text-sm text-text-primary hover:bg-bg-surface focus:bg-bg-field focus:outline-none"
      />
      <span className="text-[11px] text-text-muted tabular-nums">{Math.max(1, Math.round(sound.size / 1024))} KB</span>
      <button
        type="button"
        onClick={() => void remove(sound.id).then((ok) => !ok && toast.error(t('settings.sounds.saveFailed')))}
        aria-label={t('settings.sounds.own.delete', { name: sound.name })}
        title={t('settings.sounds.own.delete', { name: sound.name })}
        className={`${ICON_BUTTON} hover:text-text-danger`}
      >
        <Trash2 size={15} />
      </button>
    </li>
  )
}
