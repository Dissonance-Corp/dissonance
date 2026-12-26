/**
 * Voice processing in "Voz & Vídeo": noise suppression (AI, browser or off), echo
 * cancellation and auto gain, plus the input sensitivity (noise gate) with a live
 * mic meter. Saved in this browser and applied to calls right away. Also who may draw on
 * my lives (`DrawOnLiveSettings`).
 */

import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Mic, MicOff, Sparkles } from 'lucide-react'
import { micCaptureOptions, useAudioSettingsStore, type AudioSettings, type NoiseSuppressionMode } from '@/stores/audioSettingsStore'
import { createNoiseGate, type GateReading } from '@/lib/noiseGate'
import { cameraBlurSupported } from '@/lib/cameraBlur'
import { applyCameraBlurChoice } from '@/hooks/useVoice'
import { RangeSlider } from '@/components/ui/RangeSlider'
import { useLiveStore } from '@/stores/liveStore'
import { getDesktopBridge } from '@/lib/gameActivity'
import { DRAW_FADES, type DrawPolicy } from '@/lib/drawStrokes'
import { drawFadeHint, drawFadeLabel } from '@/lib/liveSettings'

const MIN_DB = -100

/** dBFS (-100..0) to a 0..100 position on the meter. */
function toPercent(db: number) {
  return Math.min(100, Math.max(0, ((db - MIN_DB) / -MIN_DB) * 100))
}

/** Captures the mic with the current settings and reports what the gate sees. */
function useMicTest(active: boolean) {
  const { noiseSuppressionMode, echoCancellation, autoGainControl, inputDeviceId } = useAudioSettingsStore()
  const [reading, setReading] = useState<GateReading | null>(null)
  const [failed, setFailed] = useState(false)

  useEffect(() => {
    if (!active) {
      setReading(null)
      return
    }
    let cancelled = false
    let stream: MediaStream | undefined
    let ctx: AudioContext | undefined
    let gate: Awaited<ReturnType<typeof createNoiseGate>> | undefined
    setFailed(false)
    ;(async () => {
      try {
        // The same mic and filters a call would capture.
        stream = await navigator.mediaDevices.getUserMedia({ audio: micCaptureOptions() })
        if (cancelled) return
        ctx = new AudioContext({ sampleRate: 48000 })
        gate = await createNoiseGate(ctx, stream.getAudioTracks()[0])
        if (cancelled) return
        gate.onReading((r) => setReading(r))
      } catch {
        if (!cancelled) setFailed(true)
      }
    })()
    return () => {
      cancelled = true
      gate?.destroy()
      stream?.getTracks().forEach((t) => t.stop())
      ctx?.close().catch(() => {})
    }
  }, [active, noiseSuppressionMode, echoCancellation, autoGainControl, inputDeviceId])

  return { reading, failed }
}

export function VoiceProcessingSettings() {
  const { t } = useTranslation()
  const settings = useAudioSettingsStore()
  const [testing, setTesting] = useState(false)
  const { reading, failed } = useMicTest(testing)
  const threshold = settings.autoSensitivity ? reading?.threshold : settings.sensitivityDb

  return (
    <>
      <div className="rounded-xl border border-line bg-bg-column p-4 space-y-4">
        <div className="flex items-start justify-between gap-4">
          <div className="min-w-0">
            <p className="text-xs font-extrabold uppercase tracking-wider text-text-muted">{t('settings.voice.sensitivity')}</p>
            <p className="mt-1 text-xs text-text-secondary leading-relaxed">{t('settings.voice.sensitivityIntro')}</p>
          </div>
          <button
            type="button"
            onClick={() => setTesting((on) => !on)}
            className={`flex h-8 shrink-0 items-center gap-1.5 rounded-md px-3 text-xs font-semibold transition-colors cursor-pointer ${
              testing ? 'bg-danger text-white hover:bg-danger-hover' : 'bg-brand text-white hover:bg-brand-hover'
            }`}
          >
            {testing ? <MicOff size={14} /> : <Mic size={14} />}
            {t(testing ? 'settings.voice.stopTest' : 'settings.voice.testMic')}
          </button>
        </div>

        <Toggle
          label={t('settings.voice.autoSensitivity')}
          description={t('settings.voice.autoSensitivityHint')}
          checked={settings.autoSensitivity}
          onChange={(v) => settings.update({ autoSensitivity: v })}
        />

        <div>
          {/* Live meter: green while the voice passes, gray while it is cut. Inset by half
              the fader handle (9px) so its scale, and the yellow line, match the handle's centre. */}
          <div
            className="relative mx-[9px] h-2.5 overflow-hidden rounded-full bg-bg-rail"
            role="meter"
            aria-label={t('settings.voice.micLevel')}
            aria-valuemin={MIN_DB}
            aria-valuemax={0}
            aria-valuenow={reading ? Math.round(reading.level) : MIN_DB}
          >
            <div
              className={`absolute inset-y-0 left-0 transition-[width] duration-75 ${
                reading?.open ? 'bg-success' : 'bg-text-muted'
              }`}
              style={{ width: `${reading ? toPercent(reading.level) : 0}%` }}
            />
            {threshold !== undefined && (
              <div
                className="absolute inset-y-0 w-0.5 bg-warning"
                style={{ left: `calc(${toPercent(threshold)}% - 1px)` }}
              />
            )}
          </div>
          <RangeSlider
            min={MIN_DB}
            max={0}
            step={1}
            value={settings.sensitivityDb}
            disabled={settings.autoSensitivity}
            onChange={(e) => settings.update({ sensitivityDb: Number(e.target.value) })}
            aria-label={t('settings.voice.sensitivity')}
            ticks={10}
            className="mt-1 w-full"
          />
          <p className="mt-1 text-xs text-text-muted">
            {failed
              ? t('settings.voice.micDenied')
              : settings.autoSensitivity
                ? t('settings.voice.autoMeterHint')
                : t('settings.voice.manualMeterHint', { db: settings.sensitivityDb })}
          </p>
        </div>
      </div>

      <div className="rounded-xl border border-line bg-bg-column p-4 space-y-4">
        <p className="text-xs font-extrabold uppercase tracking-wider text-text-muted">{t('settings.voice.processing')}</p>
        <NoiseSuppressionPicker />
        <SettingToggle
          setting="echoCancellation"
          label={t('settings.voice.echo')}
          description={t('settings.voice.echoHint')}
        />
        <SettingToggle
          setting="autoGainControl"
          label={t('settings.voice.agc')}
          description={t('settings.voice.agcHint')}
        />
        <p className="text-xs text-text-muted">{t('settings.voice.appliesNow')}</p>
      </div>

      <div className="rounded-xl border border-line bg-bg-column p-4 space-y-4">
        <p className="text-xs font-extrabold uppercase tracking-wider text-text-muted">{t('settings.voice.camera')}</p>
        <CameraBlurToggle />
      </div>

      <div className="rounded-xl border border-line bg-bg-column p-4 space-y-4">
        <p className="text-xs font-extrabold uppercase tracking-wider text-text-muted">{t('settings.voice.callPanel')}</p>
        <SettingToggle
          setting="showVoiceWave"
          label={t('settings.voice.voiceStrip')}
          description={t('settings.voice.voiceStripHint')}
        />
      </div>
    </>
  )
}

// Translation keys (settings.voice.noise.*).
const SUPPRESSION_OPTIONS: { value: NoiseSuppressionMode; label: string; description: string }[] = [
  { value: 'ai', label: 'settings.voice.noise.ai', description: 'settings.voice.noise.aiHint' },
  { value: 'browser', label: 'settings.voice.noise.standard', description: 'settings.voice.noise.standardHint' },
  { value: 'off', label: 'settings.voice.noise.off', description: 'settings.voice.noise.offHint' },
]

function NoiseSuppressionPicker() {
  const { t } = useTranslation()
  const mode = useAudioSettingsStore((s) => s.noiseSuppressionMode)
  const update = useAudioSettingsStore((s) => s.update)
  const current = SUPPRESSION_OPTIONS.find((o) => o.value === mode) ?? SUPPRESSION_OPTIONS[0]
  return (
    <div>
      <p id="noise-suppression-label" className="text-sm font-semibold text-text-primary">
        {t('settings.voice.noiseSuppression')}
      </p>
      <div
        role="radiogroup"
        aria-labelledby="noise-suppression-label"
        className="mt-2 grid grid-cols-3 gap-1 rounded-lg bg-bg-rail p-1"
      >
        {SUPPRESSION_OPTIONS.map((o) => (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={mode === o.value}
            onClick={() => update({ noiseSuppressionMode: o.value })}
            className={`flex h-8 items-center justify-center gap-1.5 rounded-md text-xs font-semibold transition-colors cursor-pointer ${
              mode === o.value ? 'bg-brand text-white' : 'text-text-secondary hover:bg-bg-surface hover:text-white'
            }`}
          >
            {o.value === 'ai' && <Sparkles size={13} />}
            {t(o.label)}
          </button>
        ))}
      </div>
      <p className="mt-1.5 text-xs text-text-secondary leading-relaxed">{t(current.description)}</p>
    </div>
  )
}

const DRAW_OPTIONS: { value: DrawPolicy; label: string; description: string }[] = [
  { value: 'all', label: 'settings.voice.drawAll', description: 'settings.voice.drawAllHint' },
  { value: 'laser', label: 'settings.voice.drawLaser', description: 'settings.voice.drawLaserHint' },
  { value: 'off', label: 'settings.voice.drawOff', description: 'settings.voice.drawOffHint' },
]

/**
 * Who may draw on my lives, from the start of each one (the live's own menu changes it while
 * it runs), and, in the desktop app, whether the drawings show over the screen I share.
 */
export function DrawOnLiveSettings() {
  const { t } = useTranslation()
  const policy = useLiveStore((s) => s.drawPolicy)
  const fade = useLiveStore((s) => s.drawFade)
  const overlay = useLiveStore((s) => s.drawOverlay)
  const update = useLiveStore((s) => s.updateSettings)
  const current = DRAW_OPTIONS.find((o) => o.value === policy) ?? DRAW_OPTIONS[0]
  const desktop = typeof getDesktopBridge()?.startAnnotationOverlay === 'function'
  return (
    <div className="rounded-xl border border-line bg-bg-column p-4 space-y-4" data-testid="draw-on-live-settings">
      <div>
        <p id="draw-policy-label" className="text-xs font-extrabold uppercase tracking-wider text-text-muted">
          {t('settings.voice.drawTitle')}
        </p>
        <p className="mt-1 text-xs text-text-secondary leading-relaxed">{t('settings.voice.drawIntro')}</p>
        <div role="radiogroup" aria-labelledby="draw-policy-label" className="mt-3 grid grid-cols-3 gap-1 rounded-lg bg-bg-rail p-1">
          {DRAW_OPTIONS.map((o) => (
            <button
              key={o.value}
              type="button"
              role="radio"
              aria-checked={policy === o.value}
              onClick={() => update({ drawPolicy: o.value })}
              className={`flex h-8 items-center justify-center rounded-md text-xs font-semibold transition-colors cursor-pointer ${
                policy === o.value ? 'bg-brand text-white' : 'text-text-secondary hover:bg-bg-surface hover:text-white'
              }`}
            >
              {t(o.label)}
            </button>
          ))}
        </div>
        <p className="mt-1.5 text-xs text-text-secondary leading-relaxed">{t(current.description)}</p>
      </div>
      {/* Only the pen leaves ink that stays: with "laser only" or "nobody" there is nothing to time */}
      {policy === 'all' && (
        <div>
          <p id="draw-fade-label" className="text-xs font-extrabold uppercase tracking-wider text-text-muted">
            {t('settings.voice.drawFade')}
          </p>
          <div role="radiogroup" aria-labelledby="draw-fade-label" className="mt-3 grid grid-cols-5 gap-1 rounded-lg bg-bg-rail p-1">
            {DRAW_FADES.map((f) => (
              <button
                key={f}
                type="button"
                role="radio"
                aria-checked={fade === f}
                onClick={() => update({ drawFade: f })}
                className={`flex h-8 items-center justify-center rounded-md text-xs font-semibold transition-colors cursor-pointer ${
                  fade === f ? 'bg-brand text-white' : 'text-text-secondary hover:bg-bg-surface hover:text-white'
                }`}
              >
                {drawFadeLabel(f)}
              </button>
            ))}
          </div>
          <p className="mt-1.5 text-xs text-text-secondary leading-relaxed">{drawFadeHint(fade)}</p>
        </div>
      )}
      {desktop && (
        <Toggle
          label={t('settings.voice.drawOverlay')}
          description={t('settings.voice.drawOverlayHint')}
          checked={overlay}
          onChange={(v) => update({ drawOverlay: v })}
        />
      )}
    </div>
  )
}

function CameraBlurToggle() {
  const { t } = useTranslation()
  const value = useAudioSettingsStore((s) => s.cameraBlur)
  const update = useAudioSettingsStore((s) => s.update)
  if (!cameraBlurSupported()) {
    return (
      <p className="text-xs text-text-muted">{t('settings.voice.blurUnsupported')}</p>
    )
  }
  return (
    <Toggle
      label={t('settings.voice.blur')}
      description={t('settings.voice.blurHint')}
      checked={value}
      onChange={(v) => {
        update({ cameraBlur: v })
        void applyCameraBlurChoice(v)
      }}
    />
  )
}

function SettingToggle({
  setting,
  label,
  description,
}: {
  setting: keyof Pick<AudioSettings, 'echoCancellation' | 'autoGainControl' | 'showVoiceWave'>
  label: string
  description: string
}) {
  const value = useAudioSettingsStore((s) => s[setting])
  const update = useAudioSettingsStore((s) => s.update)
  return <Toggle label={label} description={description} checked={value} onChange={(v) => update({ [setting]: v })} />
}

function Toggle({
  label,
  description,
  checked,
  onChange,
}: {
  label: string
  description: string
  checked: boolean
  onChange: (value: boolean) => void
}) {
  return (
    <div className="flex items-start justify-between gap-4">
      <div className="min-w-0">
        <p className="text-sm font-semibold text-text-primary">{label}</p>
        <p className="mt-0.5 text-xs text-text-secondary leading-relaxed">{description}</p>
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={label}
        onClick={() => onChange(!checked)}
        className={`relative shrink-0 w-10 h-6 rounded-full transition-colors cursor-pointer ${
          checked ? 'bg-success' : 'bg-border'
        }`}
      >
        <span
          className={`absolute top-0.5 left-0.5 w-5 h-5 rounded-full bg-white transition-transform ${
            checked ? 'translate-x-4' : ''
          }`}
        />
      </button>
    </div>
  )
}
